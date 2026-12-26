"""Ask the large local model for many ways to say each request, and for summaries."""

import json
import random
import re
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor

URL = "http://127.0.0.1:8391/v1/chat/completions"
INTENTS = {
    "machines": "ask which computers are connected or online",
    "sessions_all": "ask for a list of all terminal sessions everywhere",
    "sessions_machine": "ask for all terminal sessions on the computer {m}",
    "sessions_state": "ask which terminal sessions anywhere are {s} (keep the word {s} or say it in your own words, but then still include {s})",
    "sessions_both": "ask which sessions on the computer {m} are {s}",
    "needs": "ask whether anything is waiting for the user's answer or attention",
    "needs_machine": "ask whether anything on the computer {m} needs the user's attention",
    "get_title": "ask how the job called {t} is doing, or what happened to it",
    "get_id": "ask for details of session {i} on the computer {m}",
    "wait_title": "ask to be told when the job called {t} is finished",
    "wait_fail": "ask to be told only if the job called {t} fails",
    "history": "ask to find an earlier command containing {q}",
    "history_machine": "ask to find an earlier command containing {q} that was used on the computer {m}",
    "suggest": "ask to run the command {c} on the computer {m}",
    "none": "ask an assistant something unrelated to computers or terminals, a different topic each time",
    "none2": "ask for something a terminal monitoring app cannot do, such as sending e-mail or booking travel, a different thing each time",
}


def chat(prompt, temperature=0.9, max_tokens=1500):
    data = {"messages": [{"role": "user", "content": prompt}], "temperature": temperature, "max_tokens": max_tokens, "chat_template_kwargs": {"enable_thinking": False}}
    request = urllib.request.Request(URL, json.dumps(data).encode(), {"content-type": "application/json"})
    return json.load(urllib.request.urlopen(request, timeout=180))["choices"][0]["message"]["content"]


def phrases(job):
    name, what, style = job
    text = chat(f"Write 25 different short messages in which a person would {what}. Style: {style}. "
                "Keep every placeholder in curly braces exactly as written. One message per line, no numbers, no quotes.")
    need = set(re.findall(r"\{\w\}", what))
    lines = [re.sub(r"^[\s\d.\-*)]+", "", line).strip().strip('"') for line in text.splitlines()]
    return name, [line for line in lines if 3 < len(line) < 140 and set(re.findall(r"\{\w+\}", line)) == need]


def main(out):
    styles = ["casual and very short", "polite full sentences", "lower case, a bit sloppy, with a typo now and then", "direct commands", "questions from someone in a hurry", "spoken language, a little indirect"]
    jobs = [(n, w, s) for n, w in INTENTS.items() for s in styles]
    found = {}
    with ThreadPoolExecutor(4) as pool:
        for i, (name, lines) in enumerate(pool.map(phrases, jobs), 1):
            found.setdefault(name, []).extend(lines)
            print(f"::sentinal progress current={i} total={len(jobs)} unit=batch", flush=True)
    found = {k: sorted(set(v)) for k, v in found.items()}
    json.dump(found, open(out, "w"), indent=1)
    print({k: len(v) for k, v in found.items()})
    for k, v in found.items():
        print(k, "|", random.sample(v, min(3, len(v))))


if __name__ == "__main__":
    main(sys.argv[1])
