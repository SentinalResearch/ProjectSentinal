"""Keep only request phrasings that the large model, answering blind, maps to the same call as our label."""

import json
import random
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import build_data
import jobs
from paraphrase import chat

GUIDE = ("\nlist_machines: which computers are connected or online. list_sessions: which sessions exist; add state only if a state is named; needs_you when "
         "the user asks what is waiting for them. get_session: how one session is doing. wait_for: tell the user later; until is [\"COMPLETED\",\"FAILED\"] for "
         "finished and [\"FAILED\"] for only on failure. search_history: find an earlier command. suggest_command: the user asks to run a command. "
         "Leave out arguments that were not asked for. JSON only.\n\n")
MORE = ["which of my computers are online", "what machines are connected", "is every computer reachable", "are any machines offline", "machine status", "list my computers", "show all hosts",
        "which boxes are up", "how many machines do I have", "are all hosts online?", "what computers does sentinal know about", "any machine down?", "check which machines respond",
        "show connected machines", "computers online now", "which hosts are offline", "is anything disconnected on my network of machines", "give me the machine list", "tell me which PCs are on",
        "machines?", "which devices are linked", "can you list every connected computer please", "what's online", "status of my machines", "do we have all computers connected"]


def main(path, out):
    phrases = json.load(open(path))
    phrases["machines"] = sorted(set(phrases["machines"]) | set(MORE))
    work = [(name, line) for name, lines in phrases.items() for line in lines]

    def check(job):
        name, line = job
        row = build_data.route(name, line, random.Random(line))
        reply = chat(jobs.SYSTEM["route"] + GUIDE + row["user"], 0, 90)
        return name, line, jobs.score(row, reply)["exact"], reply
    kept, dropped, tally = {}, [], Counter()
    with ThreadPoolExecutor(4) as pool:
        for i, (name, line, good, reply) in enumerate(pool.map(check, work), 1):
            tally[name, good] += 1
            kept.setdefault(name, []).append(line) if good else dropped.append([name, line, reply[:120]])
            if i % 50 == 0:
                print(f"::sentinal progress current={i} total={len(work)} unit=phrase", flush=True)
    json.dump(kept, open(out, "w"), indent=1)
    json.dump(dropped, open(Path(out).with_suffix(".dropped.json"), "w"), indent=1)
    print({name: f"{tally[name, True]}/{tally[name, True] + tally[name, False]}" for name in phrases})


if __name__ == "__main__":
    main(*sys.argv[1:])
