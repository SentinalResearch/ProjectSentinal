"""Give a saved model the weight names and tokenizer of its base model.

transformers saves the Qwen3.5 picture part under `model.language_model.visual`,
which vLLM does not find. Fails if any text weight is missing or has a new shape.
"""

import shutil
import struct
import sys
import json
from pathlib import Path

from safetensors.torch import load_file, save_file


def shapes(folder):
    found = {}
    for path in sorted(Path(folder).glob("*.safetensors")):
        with open(path, "rb") as f:
            head = json.loads(f.read(struct.unpack("<Q", f.read(8))[0]))
        found.update({k: v["shape"] for k, v in head.items() if k != "__metadata__"})
    return found


def fix(base, saved):
    want, path = shapes(base), Path(saved) / "model.safetensors"
    weights = {k.replace("model.language_model.visual.", "model.visual."): v for k, v in load_file(path).items()}
    wrong = [k for k, v in weights.items() if want.get(k) != list(v.shape)]
    missing = sorted(set(want) - set(weights))
    if wrong or any(not k.startswith("mtp.") and k != "lm_head.weight" for k in missing):
        raise SystemExit(f"weights do not fit the base model: wrong {wrong[:3]}, missing {missing[:3]}")
    fresh = path.with_suffix(".new")
    save_file(weights, fresh, metadata={"format": "pt"})
    fresh.replace(path)
    for name in ("tokenizer.json", "tokenizer_config.json", "vocab.json", "merges.txt", "chat_template.jinja"):
        if (Path(base) / name).exists():
            shutil.copy(Path(base) / name, Path(saved) / name)
    print(f"{len(weights)} weights named as in {base}; left out: {len(missing)}")


if __name__ == "__main__":
    fix(sys.argv[1], sys.argv[2])
