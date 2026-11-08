#!/usr/bin/env python3
"""Seeds for `quint run`, far apart, and a measure of how many traces two seeds share.

Quint's Rust backend gives many of the same traces for seeds that are close together, so a run on
seeds 41, 42 and 43 explores far less than it appears to. seed(label, index) hashes its arguments
with SHA-256, so the seeds of one list sit far apart, and a script's list does not depend on another's.

`python3 scripts/timers_seeds.py --overlap 0x7,0x11` counts the traces each pair of seeds shares.
"""

import argparse
import hashlib
from itertools import combinations
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MODELS = {"models/timer_firing.qnt": 50, "models/timer_entries.qnt": 60}


def seed(label, index=0):
    """A 64-bit seed for this use, as the hex string `quint run --seed` takes."""
    digest = hashlib.sha256(f"temperd timers/{label}/{index}".encode()).digest()
    return "0x" + digest[:8].hex()


def seeds(label, count):
    return [seed(label, i) for i in range(count)]


def traces_of(model, steps, one_seed, count, directory, threads=1):
    """The set of distinct traces this seed gives, each as the JSON of its states."""
    folder = Path(tempfile.mkdtemp(dir=directory))
    r = subprocess.run(
        ["quint", "run", model, "--step=simStep", f"--seed={one_seed}", "--backend=rust",
         f"--max-steps={steps}", f"--max-samples={count}", f"--n-traces={count}", f"--n-threads={threads}",
         f"--out-itf={folder}/t-{{seq}}.itf.json", "--verbosity=0"],
        cwd=ROOT, capture_output=True, text=True, timeout=900,
    )
    if r.returncode:
        sys.exit(f"quint run failed for seed {one_seed}:\n{(r.stdout + r.stderr)[-1500:]}")
    found = set()
    for path in folder.glob("*.itf.json"):
        states = json.loads(path.read_text())["states"]
        for state in states:
            state.pop("#meta", None)
        found.add(json.dumps(states, sort_keys=True))
    return found


def overlap(list_of_seeds, count):
    """Print every pair's shared traces, for each model. Return the most any pair shared."""
    worst = 0
    with tempfile.TemporaryDirectory() as directory:
        for model, steps in MODELS.items():
            sets = {s: traces_of(model, steps, s, count, directory) for s in list_of_seeds}
            sizes = sorted(len(v) for v in sets.values())
            print(f"{model}: {count} traces a seed, {sizes[0]} to {sizes[-1]} distinct", flush=True)
            for a, b in combinations(list_of_seeds, 2):
                shared = len(sets[a] & sets[b])
                worst = max(worst, shared)
                print(f"  {a:>20} {b:>20} share {shared}", flush=True)
    return worst


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--overlap", help="comma-separated seeds")
    p.add_argument("--traces", type=int, default=30)
    p.add_argument("--label", help="print this list's seeds")
    p.add_argument("--count", type=int, default=6)
    a = p.parse_args()
    if a.label:
        print(",".join(seeds(a.label, a.count)))
    if a.overlap:
        print(f"most shared by any pair: {overlap(a.overlap.split(','), a.traces)}")


if __name__ == "__main__":
    main()
