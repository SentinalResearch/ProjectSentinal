"""Shared vocabulary for the generator and the scorer.

A model may say `lr` or `learning_rate`, `it` or `step`; both mean the same
thing to Sentinal, so names are compared after canonicalisation.
"""

import re

METRIC_SYNONYMS = {
    "loss": ["loss", "train_loss", "train/loss", "training_loss", "train loss", "training loss", "损失"],
    "val_loss": ["val_loss", "eval_loss", "valid_loss", "validation_loss", "val/loss", "eval/loss", "val loss", "validation loss"],
    "learning_rate": ["learning_rate", "lr", "train/lr", "train/learning_rate", "learning rate"],
    "accuracy": ["accuracy", "acc", "train_acc", "train_accuracy", "train/acc"],
    "val_accuracy": ["val_accuracy", "val_acc", "eval_accuracy", "eval_acc", "val/acc"],
    "perplexity": ["perplexity", "ppl", "eval_ppl"],
    "grad_norm": ["grad_norm", "gradient_norm", "gnorm"],
    "reward": ["reward", "mean_reward", "rollout/ep_rew_mean", "ep_rew_mean"],
    "kl": ["kl", "kl_div", "approx_kl"],
    "entropy": ["entropy", "policy_entropy"],
    "tokens_per_second": ["tokens_per_second", "tok/s", "tokens/s", "tokens_per_sec", "tps", "throughput"],
    "samples_per_second": ["samples_per_second", "samples/s", "samples/sec", "train_samples_per_second"],
    "f1": ["f1", "f1_score", "eval_f1"],
    "bleu": ["bleu", "eval_bleu"],
    "nll": ["nll", "neg_log_likelihood"],
}

_METRIC_LOOKUP = {alias.lower(): name for name, aliases in METRIC_SYNONYMS.items() for alias in aliases}

UNIT_GROUPS = {
    "epoch": ["epoch", "epochs", "ep", "轮"],
    "step": ["step", "steps", "it", "its", "iter", "iters", "iteration", "iterations", "batch", "batches", "update", "updates"],
    "%": ["%", "percent", "pct"],
    "test": ["test", "tests"],
    "file": ["file", "files", "shard", "shards"],
    "object": ["object", "objects"],
    "size": ["b", "kb", "mb", "gb", "kib", "mib", "gib", "k", "m", "g", "byte", "bytes"],
}

_UNIT_LOOKUP = {alias: group for group, aliases in UNIT_GROUPS.items() for alias in aliases}


def metric_name(name: str) -> str:
    """Canonical metric name; unknown names are lower-cased and kept."""
    key = name.strip().lower()
    return _METRIC_LOOKUP.get(key, key.replace(" ", "_"))


def unit_group(unit: str) -> str:
    key = unit.strip().lower()
    return _UNIT_LOOKUP.get(key, key)


_NUMBER = re.compile(r"[-+]?(?:\d{1,3}(?:,\d{3})+|\d+)?(?:\.\d+)?(?:[eE][-+]?\d+)?")


def numbers_in(text: str) -> list:
    """Every number written in `text`, thousands separators allowed."""
    found = []
    for match in _NUMBER.finditer(text):
        token = match.group(0)
        if not any(character.isdigit() for character in token):
            continue
        try:
            found.append(float(token.replace(",", "")))
        except ValueError:
            continue
    return found


def close(a: float, b: float) -> bool:
    """Equal within printing precision."""
    return abs(a - b) <= max(1e-9, 1e-3 * max(abs(a), abs(b)))


def normalize_template(template: str) -> str:
    """Recipe templates compare with placeholder names erased."""
    return re.sub(r"\s+", " ", re.sub(r"\{[^{}]*\}", "{}", template)).strip()


_LABEL_END = re.compile(r"[\s=:|'\"{,\[\(]+$")
_ALIASES_LONGEST_FIRST = sorted(_METRIC_LOOKUP, key=len, reverse=True)


def printed_label(text: str, value: float) -> tuple:
    """(canonical metric name, line index) of the label printed right before `value`
    on the last line that shows it; ("", index) when that label is not a known
    name; (None, -1) when the value is not on screen."""
    lines = text.splitlines()
    for index in range(len(lines) - 1, -1, -1):
        line = lines[index]
        for match in _NUMBER.finditer(line):
            token = match.group(0)
            if not any(character.isdigit() for character in token):
                continue
            try:
                number = float(token.replace(",", ""))
            except ValueError:
                continue
            if not close(number, value):
                continue
            before = _LABEL_END.sub("", line[: match.start()]).lower()
            for alias in _ALIASES_LONGEST_FIRST:
                if before.endswith(alias):
                    start = len(before) - len(alias)
                    if start == 0 or not (before[start - 1].isalnum() or before[start - 1] == "_"):
                        return _METRIC_LOOKUP[alias], index
            return "", index
    return None, -1


def relabel_metrics(calls: list, text: str) -> list:
    """A metric whose printed label is a known name takes that name (the model
    reads the right number under the wrong label: `reward 17.11` as loss).
    Unknown labels keep the model's name. One call per name: the later line wins."""
    best: dict = {}
    order: list = []
    out = []
    for call in calls:
        if call.get("name") != "metric_reported":
            out.append(call)
            continue
        args = dict(call["args"])
        label, line = printed_label(text, args.get("value")) if isinstance(args.get("value"), (int, float)) else (None, -1)
        if label:
            args["name"] = label
        key = metric_name(str(args.get("name", "")))
        fixed = {"name": "metric_reported", "args": args}
        if key not in best:
            order.append(key)
            best[key] = (line, fixed)
        elif line >= best[key][0]:
            best[key] = (line, fixed)
    return out + [best[key][1] for key in order]


def _count_pattern(current, total):
    def number(value):
        text = f"{value:g}" if isinstance(value, float) else str(value)
        return re.escape(text) + r"(?:\.0+)?"
    return re.compile(r"(?<![\d.])" + number(current) + r"\s*/\s*" + number(total) + r"(?![\d.])")


def printed_unit(text: str, current, total) -> str | None:
    """Unit group of the word printed right before (`Epoch 3/10`, `iter 60/100`)
    or right after (`第 1/5 轮`) `current/total` on the last line that shows it;
    None when there is no such word or it is not a known unit."""
    if total is None or not isinstance(current, (int, float)) or not isinstance(total, (int, float)):
        return None
    pattern = _count_pattern(current, total)
    for line in reversed(text.splitlines()):
        match = pattern.search(line)
        if not match:
            continue
        # Only a word right next to the count, spaces between at most.
        before = re.search(r"([^\W\d]+)\s*$", line[: match.start()].lower())
        after = re.match(r"\s*([^\W\d]+)", line[match.end():].lower())
        for word in [m.group(1) for m in (before, after) if m]:
            if word in _UNIT_LOOKUP and _UNIT_LOOKUP[word] != "size":
                return _UNIT_LOOKUP[word]
        return None
    return None


def relabel_progress(calls: list, text: str) -> list:
    """A progress call whose printed unit word is a known unit of another group takes it."""
    out = []
    for call in calls:
        if call.get("name") == "progress_updated":
            args = call["args"]
            printed = printed_unit(text, args.get("current"), args.get("total"))
            if printed and printed != unit_group(str(args.get("unit", ""))):
                call = {"name": "progress_updated", "args": {**args, "unit": printed}}
        out.append(call)
    return out
