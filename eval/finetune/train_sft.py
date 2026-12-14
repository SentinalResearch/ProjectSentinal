#!/usr/bin/env python3
"""Supervised fine-tuning of a small model on the Sentinal translator dataset.

Runs on the GPU machine (needs torch, transformers, trl, datasets):

    python3 eval/finetune/train_sft.py --model Qwen/Qwen3-0.6B \\
        --train eval/data/train.jsonl --dev eval/data/dev.jsonl --output runs/qwen3-0.6b-sft

    python3 eval/finetune/train_sft.py --format functiongemma --model google/functiongemma-270m-it \\
        --train eval/data/train.jsonl --dev eval/data/dev.jsonl --output runs/functiongemma-270m-sft

The prompt is rendered with the model's own chat template exactly as vLLM
renders it at evaluation time (thinking disabled), and loss is computed on the
answer only. The test split is never read here.

`--format functiongemma` declares the functions through the template's
`tools` argument and renders the answer with the template too; every row is
checked to parse back to the expected calls before training starts (see
`eval/functiongemma.py`).
"""

import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import compact  # noqa: E402
import functiongemma  # noqa: E402


def load(path):
    return [json.loads(line) for line in Path(path).read_text(encoding="utf-8").splitlines() if line.strip()]


def to_prompt_completion(records, tokenizer, prompt_format="compact"):
    """Template-rendered prompt and answer strings, as the model will see them when served."""
    if prompt_format == "functiongemma":
        rows = [functiongemma.training_row(record, tokenizer) for record in records]
        # The template writes <bos>; the trainer's tokenizer adds it again, so drop the template's copy.
        bos = tokenizer.bos_token or ""
        return [{**row, "prompt": row["prompt"][len(bos):] if bos and row["prompt"].startswith(bos) else row["prompt"]} for row in rows]
    rows = []
    for record in records:
        if record.get("split") == "test":
            raise SystemExit(f"refusing to train on a test record: {record['id']}")
        prompt = tokenizer.apply_chat_template(
            compact.messages(record), tokenize=False, add_generation_prompt=True, enable_thinking=False
        )
        rows.append({"prompt": prompt, "completion": compact.render_target(record) + tokenizer.eos_token})
    return rows


def match_vocab_size(directory):
    """Make a saved config's vocab_size match its embedding's rows (FunctionGemma came back as
    262,244 against 262,144 rows: the GGUF converter then writes a header llama.cpp rejects,
    and a reload silently re-initialises the embedding). Reads the safetensors header only."""
    directory = Path(directory)
    rows = None
    for weights in sorted(directory.glob("*.safetensors")):
        with open(weights, "rb") as f:
            header = json.loads(f.read(int.from_bytes(f.read(8), "little")))
        for name, tensor in header.items():
            if name.endswith("embed_tokens.weight"):
                rows = tensor["shape"][0]
    config_path = directory / "config.json"
    if rows is None or not config_path.exists():
        return None
    config = json.loads(config_path.read_text(encoding="utf-8"))
    target = config.get("text_config", config) if "vocab_size" not in config else config
    if target.get("vocab_size") != rows:
        print(f"config vocab_size {target.get('vocab_size')} -> {rows} (embedding rows)", flush=True)
        target["vocab_size"] = rows
        config_path.write_text(json.dumps(config, indent=2) + "\n", encoding="utf-8")
    return rows


def warmup(config_class, ratio):
    """Warmup as a share of all steps: `warmup_ratio` before transformers 5, a float `warmup_steps` since."""
    import inspect

    if "warmup_ratio" in inspect.signature(config_class).parameters:
        return {"warmup_ratio": ratio}
    return {"warmup_steps": ratio}


def training_precision(requested, torch):
    """`fp32` or `bf16`; `auto` picks bf16 only where the GPU has it. fp16 is never used."""
    if requested == "bf16" and not bf16_supported(torch):
        raise SystemExit("--precision bf16: this GPU has no bf16; use --precision fp32")
    if requested == "auto":
        return "bf16" if bf16_supported(torch) else "fp32"
    return requested


def bf16_supported(torch):
    """Whether training can use bf16: a CUDA GPU that has it, or an Apple GPU (MPS)."""
    if torch.cuda.is_available():
        return bool(torch.cuda.is_bf16_supported())
    mps = getattr(getattr(torch, "backends", None), "mps", None)
    return bool(mps and mps.is_available())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--format", choices=["compact", "functiongemma"], default="compact")
    parser.add_argument("--model", default=None, help="default: Qwen/Qwen3-0.6B, or google/functiongemma-270m-it with --format functiongemma")
    parser.add_argument("--train", type=Path, required=True)
    parser.add_argument("--dev", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--epochs", type=float, default=3)
    parser.add_argument("--learning-rate", type=float, default=None, help="default 2e-5 (compact) or 5e-5 (functiongemma)")
    parser.add_argument("--batch-size", type=int, default=8)
    parser.add_argument("--grad-accum", type=int, default=2)
    parser.add_argument("--max-length", type=int, default=None, help="default 2048 (compact) or 4096 (functiongemma: tools are in the prompt)")
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--precision", choices=["auto", "fp32", "bf16"], default="auto",
                        help="auto: bf16 where the GPU has it, else fp32. Never fp16: Gemma overflows in it")
    parser.add_argument("--save-steps", type=int, default=0,
                        help="also save the model (not the optimizer) every N steps, keeping the last 2, to test while training")
    parser.add_argument("--check-template", action="store_true",
                        help="render and verify every row with the tokenizer, print the first one, and exit without training")
    args = parser.parse_args()
    gemma = args.format == "functiongemma"
    args.model = args.model or ("google/functiongemma-270m-it" if gemma else "Qwen/Qwen3-0.6B")
    args.learning_rate = args.learning_rate or (5e-5 if gemma else 2e-5)
    args.max_length = args.max_length or (4096 if gemma else 2048)

    import torch
    from datasets import Dataset
    from transformers import AutoModelForCausalLM, AutoTokenizer, TrainerCallback
    from trl import SFTConfig, SFTTrainer

    tokenizer = AutoTokenizer.from_pretrained(args.model)
    train_rows = to_prompt_completion(load(args.train), tokenizer, args.format)
    dev_rows = to_prompt_completion(load(args.dev), tokenizer, args.format)
    lengths = sorted(len(tokenizer(row["prompt"] + row["completion"]).input_ids) for row in train_rows)
    print(json.dumps({
        "train_examples": len(train_rows),
        "dev_examples": len(dev_rows),
        "train_tokens": sum(lengths),
        "tokens_p50": lengths[len(lengths) // 2],
        "tokens_max": lengths[-1],
        "over_max_length": sum(length > args.max_length for length in lengths),
    }), flush=True)
    print("FIRST EXAMPLE >>>\n" + train_rows[0]["prompt"] + train_rows[0]["completion"] + "\n<<<", flush=True)
    if args.check_template:
        print(f"TEMPLATE OK: {len(train_rows) + len(dev_rows)} rows parse back to their expected calls", flush=True)
        return

    use_bf16 = training_precision(args.precision, torch) == "bf16"
    print(f"PRECISION: {'bf16 mixed (fp32 weights)' if use_bf16 else 'fp32'}", flush=True)
    model = AutoModelForCausalLM.from_pretrained(args.model, dtype=torch.float32)
    config = SFTConfig(
        output_dir=str(args.output),
        num_train_epochs=args.epochs,
        learning_rate=args.learning_rate,
        lr_scheduler_type="cosine",
        **warmup(SFTConfig, 0.03),
        per_device_train_batch_size=args.batch_size,
        per_device_eval_batch_size=args.batch_size,
        gradient_accumulation_steps=args.grad_accum,
        gradient_checkpointing=True,
        # bf16 where the GPU has it (RTX 30+, L4, A100, Apple); fp32 otherwise (Colab's T4).
        # Not fp16: Gemma overflows in it.
        bf16=use_bf16,
        fp16=False,
        max_length=args.max_length,
        completion_only_loss=True,
        logging_steps=10,
        eval_strategy="epoch",
        save_strategy="steps" if args.save_steps else "no",
        save_steps=args.save_steps or 500,
        save_total_limit=2,
        save_only_model=True,
        report_to="none",
        seed=args.seed,
    )
    class FixSavedConfig(TrainerCallback):
        def on_save(self, args_, state, control, **kwargs):
            checkpoint = Path(args_.output_dir) / f"checkpoint-{state.global_step}"
            if checkpoint.exists():
                tokenizer.save_pretrained(str(checkpoint))
                match_vocab_size(checkpoint)

    trainer = SFTTrainer(
        model=model,
        args=config,
        train_dataset=Dataset.from_list(train_rows),
        eval_dataset=Dataset.from_list(dev_rows),
        processing_class=tokenizer,
        callbacks=[FixSavedConfig()],
    )
    started = time.time()
    trainer.train()
    minutes = (time.time() - started) / 60
    trainer.save_model(str(args.output))
    tokenizer.save_pretrained(str(args.output))
    match_vocab_size(args.output)
    summary = {"model": args.model, "format": args.format, "minutes": round(minutes, 1), "epochs": args.epochs, "learning_rate": args.learning_rate,
               "final_eval": trainer.evaluate(), "train_examples": len(train_rows)}
    (args.output / "sentinal_training.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print("TRAINING DONE " + json.dumps(summary), flush=True)


if __name__ == "__main__":
    main()
