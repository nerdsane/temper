#!/usr/bin/env python3
"""Check the boot counter's model with TLC: the rule holds in every state within the bounds, each rule switch breaks it, and
each witness shows the run reaches what it claims to cover. Each result is read from TLC's log.

    python3 scripts/boot_model.py

TLC binds a fixed port, so one run at a time on one machine.
"""

import sys
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import api_tlc as tlc

MODEL = "boot_counter.qnt"
TWO_STARTS = {"START_LIMIT": "2"}
RUNS = [
    # name, init, invariant, bounds, what TLC must say
    ("rule, two processes, three starts, two answers lost", "init", "rule", {}, "holds"),
    ("rule, three processes, three starts, one answer lost", "init", "rule", {"PROCESSES": "Set(1, 2, 3)", "LOSS_LIMIT": "1"}, "holds"),
    ("switch: a write ignores its condition", "init_NO_CONDITION", "distinct", TWO_STARTS, "breaks"),
    ("switch: a lost answer counts as stored", "init_TRUST_UNKNOWN", "distinct", TWO_STARTS, "breaks"),
    ("witness: three starts each hold a number", "init", "noThreeStartsHold", {}, "breaks"),
    ("witness: a write lands after its sender moved on", "init", "noWriteLandsLate", TWO_STARTS, "breaks"),
    ("witness: that leaves a number nobody holds", "init", "noGap", TWO_STARTS, "breaks"),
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
