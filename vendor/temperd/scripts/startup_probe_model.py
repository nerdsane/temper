#!/usr/bin/env python3
"""Check the startup probe's model with TLC: the rule holds in every state within the bounds, each rule switch breaks it,
each witness shows the run reaches what it claims to cover, and the check before the retry never passes a start whose
answer was lost. Each result is read from TLC's log.

    python3 scripts/startup_probe_model.py

TLC binds a fixed port, so one run at a time on one machine.
"""

import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import api_tlc as tlc

MODEL = "startup_probe.qnt"
ONE_LOSS = {"LOSS_LIMIT": "1"}
RUNS = [
    # name, init, invariant, bounds, what TLC must say
    ("rule, two starts under one number, two answers lost", "init", "rule", {}, "holds"),
    ("rule, three starts under one number, one answer lost", "init", "rule", {"PROCESSES": "Set(1, 2, 3)", "LOSS_LIMIT": "1"}, "holds"),
    ("a store that ignores conditions passes no start, with the retries", "init_NO_CONDITION", "noPassOnIgnoringStore", {}, "holds"),
    ("switch: a probe of the right step is taken as the start's own, whoever's mark", "init_TRUST_CONTENT", "rule", {}, "breaks"),
    ("witness: a start whose answer was lost passes", "init", "noPassAfterLoss", ONE_LOSS, "breaks"),
    ("before the retry: a start whose answer was lost never passes", "init_STOP_ON_LOSS", "noPassAfterLoss", {}, "holds"),
    ("witness: a start passes", "init", "nonePass", ONE_LOSS, "breaks"),
    ("witness: a start is stopped by another's probe while one passes", "init", "noneStoppedByAnother", ONE_LOSS, "breaks"),
]


def main():
    failed = 0
    for name, init, invariant, bounds, expected in RUNS:
        r = tlc.run(name, MODEL, init, invariant=invariant, bounds=bounds, limit=600)
        good = r["finished"] if expected == "holds" else r["violated"]
        failed += not good
        print(f"{'ok' if good else 'FAILED'}: {name}: {tlc.verdict(r)}, {r['generated']} generated, {r['distinct']} distinct, "
              f"depth {r['depth']}, {r['seconds']:.0f}s", flush=True)
        if not good and "tail" in r:
            print(r["tail"])
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
