#!/usr/bin/env python3
"""Soak the typed storm: many seeds, several processes, and one report of what they all did.

    python3 scripts/actor_soak.py --seeds 5000 --steps 2000 [--from N] [--jobs 14] [--out DIR] [--binary PATH] [--releases]

`--releases` runs the storm with two releases.

Each process runs a range of seeds and prints one JSON line for each. The exit code is nonzero if any seed failed.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import time

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
TOTALS = ["steps", "responses_sent", "responses_delivered", "responses_lost", "sends_lost", "acked", "declined",
          "debited", "credited", "gave_up", "firings", "money_checks", "forgotten", "resent", "postponed"]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--seeds", type=int, default=5000)
    p.add_argument("--from", dest="start", type=int, default=0)
    p.add_argument("--steps", type=int, default=2000)
    p.add_argument("--jobs", type=int, default=14)
    p.add_argument("--chunk", type=int, default=50)
    p.add_argument("--out", type=Path, default=Path("."))
    p.add_argument("--binary", required=True)
    p.add_argument("--releases", action="store_true")
    a = p.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    began = time.monotonic()
    ranges = [(s, min(s + a.chunk, a.start + a.seeds)) for s in range(a.start, a.start + a.seeds, a.chunk)]

    def run(r):
        return subprocess.run([a.binary, "releases" if a.releases else "soak", str(r[0]), str(r[1]), str(a.steps), str(a.out)], cwd=a.out,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace")

    totals, coverage, failures, sends = Counter(), Counter(), [], [0, 0, 0, 0]
    seen = 0
    with ThreadPoolExecutor(a.jobs) as pool:
        for r, done in zip(ranges, pool.map(run, ranges)):
            lines = [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]
            if len(lines) != r[1] - r[0]:
                failures.append({"seed": r, "failed": f"the process ended early: {done.stderr[-2000:]}"})
            for line in lines:
                seen += 1
                if "failed" in line:
                    failures.append(line)
                    continue
                for key in TOTALS:
                    totals[key] += line[key]
                for i, n in enumerate(line["sends"]):
                    sends[i] += n
                coverage.update(line["coverage"])
    summary = {"seeds": seen, "steps_per_seed": a.steps, "failed": len(failures), "totals": dict(totals),
               "sends_reply_never_ran_unknown_handler": sends, "coverage": dict(sorted(coverage.items())),
               "seconds": round(time.monotonic() - began)}
    (a.out / "summary.json").write_text(json.dumps(summary, indent=1))
    print(f"{seen} seeds, {len(failures)} failed, {totals['steps']} steps, {summary['seconds']} s")
    print({k: v for k, v in totals.items() if k != "steps"}, "sends", sends)
    for failure in failures[:20]:
        print(f"seed {failure['seed']}: {failure['failed'][:1500]}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
