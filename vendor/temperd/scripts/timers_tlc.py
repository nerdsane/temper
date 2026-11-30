#!/usr/bin/env python3
"""Exhaustive TLC runs on Models 1 and 2 at reduced bounds, with a stated reach where one cannot finish.

These take too long for check.sh, as storage_controls.py and storage_refinement.py do. The bounds apply
to a copy of each model. Under the protocol a run must end with no violation, and it reports whether it
finished or was stopped by a limit, with what it reached and which limit. With a rule removed a run must find its
violation.
"""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import sys

sys.dont_write_bytecode = True
import bounded_tlc

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
WORK = TARGET / "timer-tlc"
# TLC wrote about 15 GB an hour in its queue on this machine, and a stopped run reports its reach.
LIMIT_BYTES = 60 * bounded_tlc.GIB

FIRING_SMALL = {"NAMES": "Set(1, 2)", "DEADLINES": "Set(1, 2)", "RETRIES": "Set(0, 1)", "MAX_CLOCK": "2",
                "MAX_GENS": "2", "MESSAGES": "Set(1, 2)"}
FIRING_MEDIUM = {**FIRING_SMALL, "MAX_CLOCK": "3", "MAX_GENS": "3"}
ENTRIES_SMALL = {"NODES": "Set(1, 2)", "NAMES": "Set(1)", "DEADLINES": "Set(1, 3)", "MAX_EPOCH": "2",
                 "MAX_CLOCK": "2", "MAX_OPS": "3", "MAX_IDS": "2"}
ENTRIES_MEDIUM = {**ENTRIES_SMALL, "MAX_EPOCH": "3", "MAX_OPS": "4", "MAX_IDS": "3"}
# (name, model, init, invariant, bounds, a violation is expected)
RUNS = [
    ("firing small", "timer_firing.qnt", "init", "safety", FIRING_SMALL, False),
    ("entries small", "timer_entries.qnt", "init", "safety", ENTRIES_SMALL, False),
    ("entries small ENTRY_WITH_FILE", "timer_entries.qnt", "init_ENTRY_WITH_FILE", "entryCoversEveryTimer", ENTRIES_SMALL, True),
    ("entries small DELETE_WHEN_SAVED", "timer_entries.qnt", "init_DELETE_WHEN_SAVED", "entryCoversEveryTimer", ENTRIES_SMALL, True),
    ("entries small REUSE_NAME_AFTER_ROLLBACK", "timer_entries.qnt", "init_REUSE_NAME_AFTER_ROLLBACK", "namedEntryStored", ENTRIES_SMALL, True),
    ("firing medium", "timer_firing.qnt", "init", "safety", FIRING_MEDIUM, False),
    ("entries medium", "timer_entries.qnt", "init", "safety", ENTRIES_MEDIUM, False),
]


def bounded(text, bounds):
    for name, value in bounds.items():
        text, n = re.subn(rf"pure val {name} = .*\n", f"pure val {name} = {value}\n", text, count=1)
        if n != 1:
            sys.exit(f"no constant {name}")
    return text


def run(name, model, init, invariant, bounds, limit, heap, workers):
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    (folder / model).write_text(bounded((ROOT / "models" / model).read_text(), bounds))
    (folder / "tlc.json").write_text(json.dumps({"maxHeap": f"-Xmx{heap}G", "workers": workers}))
    command = ["quint", "verify", model, f"--init={init}", f"--invariant={invariant}", "--backend=tlc",
               "--tlc-config=tlc.json", "--verbosity=3"]
    code, stopped, seconds = bounded_tlc.run(command, folder, folder / "tlc.log", limit, LIMIT_BYTES)
    text = (folder / "tlc.log").read_text(errors="replace")
    states = re.findall(r"([\d,]+) states generated.*?([\d,]+) distinct states found.*?([\d,]+) states left", text)
    generated, distinct, left = states[-1] if states else ("?", "?", "?")
    return dict(name=name, seconds=seconds, code=code, stopped=stopped,
                violation="[violation]" in text or "is violated" in text,
                generated=generated, distinct=distinct, left=left, bounds=bounds)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--limit", type=int, default=3600, help="seconds per run")
    p.add_argument("--heap", type=int, default=40, help="GB of heap per run")
    p.add_argument("--workers", default="14")
    p.add_argument("--only", help="run the runs whose name contains this")
    p.add_argument("--json", type=Path)
    a = p.parse_args()
    results, failed = [], False
    for name, model, init, invariant, bounds, broken in RUNS:
        if a.only and a.only not in name:
            continue
        r = run(name, model, init, invariant, bounds, a.limit, a.heap, a.workers)
        results.append(r)
        if broken:
            ok = r["violation"]
            outcome = "violation found" if ok else "NO VIOLATION FOUND"
        else:
            ok = not r["violation"] and (r["stopped"] or r["code"] == 0)
            outcome = ("stopped, no violation" if r["stopped"] else "finished, no violation") if ok else "FAILED"
        failed = failed or not ok
        print(f"{name:42} {outcome:36} {r['distinct']:>14} distinct {r['left']:>12} left {r['seconds']:6}s", flush=True)
    if a.json:
        a.json.write_text(json.dumps(results, indent=1))
    if failed:
        sys.exit("a run did not end as expected")


if __name__ == "__main__":
    main()
