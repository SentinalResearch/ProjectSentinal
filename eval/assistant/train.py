"""Fine-tune a small model on the assistant jobs (GPU machine; torch, transformers, peft).

Loss is on the reply only. Never reads the dev or final set for training: dev is
used for a loss number, and the final set is not opened here at all.
"""

import argparse
import json
import math
import random
import time
from pathlib import Path

import torch
from transformers import AutoModelForImageTextToText, AutoTokenizer

import fix_names


def encode(rows, tok, limit):
    out = []
    for x in rows:
        turns = [{"role": "system", "content": x["system"]}, {"role": "user", "content": x["user"]}]
        prompt = tok(tok.apply_chat_template(turns, tokenize=False, add_generation_prompt=True, enable_thinking=False)).input_ids
        reply = tok(x["target"] + tok.eos_token).input_ids
        if len(prompt) + len(reply) <= limit:
            out.append((prompt + reply, [-100] * len(prompt) + reply))
    return out


def batches(items, budget, r):
    """Similar lengths together, at most `budget` tokens a batch, in random order."""
    order = sorted(items, key=lambda x: len(x[0]) + r.random() * 60)
    groups, now = [], []
    for item in order:
        if now and max(len(item[0]), max(len(x[0]) for x in now)) * (len(now) + 1) > budget:
            groups.append(now)
            now = []
        now.append(item)
    groups.append(now)
    r.shuffle(groups)
    return groups


def collate(group, pad):
    size = max(len(x[0]) for x in group)
    ids = torch.tensor([x[0] + [pad] * (size - len(x[0])) for x in group])
    labels = torch.tensor([x[1] + [-100] * (size - len(x[1])) for x in group])
    mask = torch.tensor([[1] * len(x[0]) + [0] * (size - len(x[0])) for x in group])
    return {"input_ids": ids.cuda(), "labels": labels.cuda(), "attention_mask": mask.cuda()}


def reply_loss(base, batch):
    """Loss on reply tokens only, without building logits for the prompt (saves most of the memory)."""
    labels = batch.pop("labels")[:, 1:]
    hidden = base.model(**batch, use_cache=False).last_hidden_state[:, :-1]
    wanted = labels != -100
    return torch.nn.functional.cross_entropy(base.lm_head(hidden[wanted]).float(), labels[wanted])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--model", required=True)
    p.add_argument("--data", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--epochs", type=float, default=2)
    p.add_argument("--lr", type=float, default=2e-5)
    p.add_argument("--tokens", type=int, default=8000, help="tokens per batch")
    p.add_argument("--accum", type=int, default=2)
    p.add_argument("--lora", type=int, default=0, help="LoRA rank; 0 trains every text weight")
    p.add_argument("--limit", type=int, default=2600)
    p.add_argument("--max-minutes", type=float, default=600)
    p.add_argument("--steps", type=int, default=0, help="stop after this many batches (speed test)")
    p.add_argument("--seed", type=int, default=1)
    a = p.parse_args()
    random.seed(a.seed)
    torch.manual_seed(a.seed)
    torch.set_float32_matmul_precision("high")
    tok = AutoTokenizer.from_pretrained(a.model)
    read = lambda name: [json.loads(line) for line in (a.data / f"{name}.jsonl").open()]  # noqa: E731
    train, dev = encode(read("train"), tok, a.limit), encode(read("dev"), tok, a.limit)
    model = AutoModelForImageTextToText.from_pretrained(a.model, dtype=torch.bfloat16 if a.lora else torch.float32).cuda()
    model.config.use_cache = False
    for name, weight in model.named_parameters():
        weight.requires_grad = "visual" not in name and "mtp" not in name
    if a.lora:
        from peft import LoraConfig, get_peft_model
        names = sorted({n.split(".")[-1] for n, m in model.named_modules() if isinstance(m, torch.nn.Linear) and "visual" not in n and "lm_head" not in n and "mtp" not in n})
        print("LoRA on", names)
        model = get_peft_model(model, LoraConfig(r=a.lora, lora_alpha=a.lora, target_modules=r".*language_model.*\.(" + "|".join(names) + ")"))
    model.gradient_checkpointing_enable(gradient_checkpointing_kwargs={"use_reentrant": False})
    if a.lora:
        model.enable_input_require_grads()
    base = model.get_base_model() if a.lora else model
    weights = [w for w in model.parameters() if w.requires_grad]
    print(f"{len(train)} examples, {sum(len(x[0]) for x in train)} tokens, {sum(w.numel() for w in weights) / 1e6:.0f} M trained weights", flush=True)
    import bitsandbytes as bnb
    optimizer = bnb.optim.AdamW8bit(weights, lr=a.lr, weight_decay=0.01)
    r = random.Random(a.seed)
    plan = []
    while len(plan) < 1e6 and a.epochs > 0:
        groups = batches(train, a.tokens, r)
        take = min(1.0, a.epochs)
        plan += groups[: math.ceil(len(groups) * take)]
        a.epochs -= take
        if a.epochs < 1e-6:
            break
    total = min(len(plan), a.steps or len(plan))
    updates = max(1, total // a.accum)
    schedule = torch.optim.lr_scheduler.LambdaLR(optimizer, lambda s: min(1, (s + 1) / (0.04 * updates + 1)) * (0.05 + 0.95 * 0.5 * (1 + math.cos(math.pi * min(1, s / updates)))))
    model.train()
    started, recent = time.time(), []
    for step, group in enumerate(plan[:total], 1):
        with torch.autocast("cuda", torch.bfloat16):
            loss = reply_loss(base, collate(group, tok.pad_token_id))
        (loss / a.accum).backward()
        recent.append(loss.item())
        if step % a.accum == 0 or step == total:
            torch.nn.utils.clip_grad_norm_(weights, 1.0)
            optimizer.step()
            schedule.step()
            optimizer.zero_grad(set_to_none=True)
        if step % 20 == 0 or step == total:
            minutes = (time.time() - started) / 60
            print(f"::sentinal progress current={step} total={total} unit=step", flush=True)
            print(f"::sentinal metric name=loss value={sum(recent) / len(recent):.4f}", flush=True)
            print(f"{minutes:.1f} min, {minutes / step * total:.0f} min expected, peak {torch.cuda.max_memory_allocated() / 1e9:.1f} GB", flush=True)
            recent = []
            if minutes > a.max_minutes:
                print("time budget reached, saving")
                break
    if a.steps:
        return
    if a.lora:
        model = model.merge_and_unload()
    model.to(torch.bfloat16).save_pretrained(a.out)
    tok.save_pretrained(a.out)
    fix_names.fix(a.model, a.out)
    for name in ("chat_template.jinja", "preprocessor_config.json", "video_preprocessor_config.json"):
        if (Path(a.model) / name).exists():
            (a.out / name).write_bytes((Path(a.model) / name).read_bytes())
    model.eval()
    with torch.no_grad(), torch.autocast("cuda", torch.bfloat16):
        losses = [reply_loss(model, collate(g, tok.pad_token_id)).item() for g in batches(dev, a.tokens, r)]
    print(f"::sentinal metric name=val_loss value={sum(losses) / len(losses):.4f}")
    print(f"SAVED {a.out} after {(time.time() - started) / 60:.1f} min", flush=True)


if __name__ == "__main__":
    main()
