"""Command line: try the translator on a saved screen.

    python3 -m sentinal_intelligence translate --command "python train.py" \
        --screen-file screen.txt --base-url http://127.0.0.1:8346 --model sentinal-functiongemma

Prints the proposed Events and the rejected calls as JSON. It talks only to
the model server: nothing is sent to a daemon or a Session.

    python3 -m sentinal_intelligence watch --daemon http://100.x.y.z:7520 \
        --config-dir ~/.local/share/sentinal-dev/config

follows this Machine's running Sessions read-only and prints each new proposed
Event (see `live.py`).
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

from . import formats, live, llm
from .translator import Translator


def parser() -> argparse.ArgumentParser:
    root = argparse.ArgumentParser(prog="sentinal_intelligence", description=__doc__,
                                   formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = root.add_subparsers(dest="command_name", required=True)
    translate = commands.add_parser("translate", help="propose Events for one saved screen")
    translate.add_argument("--command", required=True, help="the command running in the Session")
    translate.add_argument("--screen-file", required=True, type=Path, help="the screen or log tail, '-' for stdin")
    translate.add_argument("--base-url", default=os.environ.get("SENTINAL_MODEL_URL"), required="SENTINAL_MODEL_URL" not in os.environ)
    translate.add_argument("--model", default=os.environ.get("SENTINAL_MODEL", "sentinal-functiongemma"))
    translate.add_argument("--format", choices=formats.FORMATS, default="functiongemma")
    translate.add_argument("--timeout", type=float, default=10.0)
    watch = commands.add_parser("watch", help="follow this Machine's running Sessions and print proposed Events")
    # Required on purpose: no default instance, so a demo never reads production by accident.
    watch.add_argument("--daemon", required=True, help="daemon URL, e.g. http://100.x.y.z:7520 for `just dev`")
    watch.add_argument("--config-dir", type=Path, required=True,
                       help="that daemon's config folder (its token), e.g. ~/.local/share/sentinal-dev/config")
    watch.add_argument("--base-url", default=os.environ.get("SENTINAL_MODEL_URL", "http://127.0.0.1:8346"))
    watch.add_argument("--model", default=os.environ.get("SENTINAL_MODEL", "sentinal-functiongemma"))
    watch.add_argument("--format", choices=formats.FORMATS, default="functiongemma")
    watch.add_argument("--interval", type=float, default=10.0, help="seconds between looks (and per Session between model calls)")
    watch.add_argument("--log", type=Path, help="also append each proposal to this JSONL file")
    watch.add_argument("--timeout", type=float, default=30.0)
    return root


def _default_model(args: argparse.Namespace):
    return llm.model_client(args.base_url, args.model, args.format, os.environ.get("SENTINAL_MODEL_API_KEY"), args.timeout)


def _watch(args: argparse.Namespace, model_factory) -> int:
    token = (args.config_dir / "token").read_text(encoding="utf-8").strip()
    reader = live.DaemonReader(live.daemon_url(args.daemon, args.config_dir / "daemon.toml"), token)
    if not args.config_dir.expanduser().resolve().is_relative_to((Path.home() / ".local" / "share").resolve()):
        print(f"Note: {args.config_dir} is not a dev instance's config; this reads that daemon's Sessions.", flush=True)
    log = args.log.open("a", encoding="utf-8") if args.log else None

    def emit(item):
        print(live.format_line(item), flush=True)
        if log:
            log.write(json.dumps(item, ensure_ascii=False) + "\n")
            log.flush()

    print(f"Watching running Sessions at {reader.base} with {args.model}; proposals only, nothing is sent to Sessions.", flush=True)
    watcher = live.LiveWatcher(reader, Translator(model_factory(args), min_interval=args.interval), emit)
    try:
        watcher.run(args.interval)
    except KeyboardInterrupt:
        return 0
    return 0


def main(argv: list[str] | None = None, model_factory=_default_model) -> int:
    args = parser().parse_args(argv)
    if args.command_name == "watch":
        return _watch(args, model_factory)
    screen = sys.stdin.read() if str(args.screen_file) == "-" else args.screen_file.read_text(encoding="utf-8", errors="replace")
    proposal = Translator(model_factory(args), min_interval=0).propose("cli", args.command, screen)
    if proposal is None:
        print(json.dumps({"events": [], "rejected": [], "note": "blank screen; the model was not called"}))
        return 0
    print(json.dumps({
        "events": proposal.events,
        "rejected": [{"call": call, "reason": reason} for call, reason in proposal.rejected],
        "error": proposal.error,
        "latency_ms": proposal.latency_ms,
    }, ensure_ascii=False, indent=2))
    return 1 if proposal.error else 0


if __name__ == "__main__":
    raise SystemExit(main())
