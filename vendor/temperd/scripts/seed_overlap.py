#!/usr/bin/env python3
"""Measure how many traces two Quint seeds share, and where in the run they start to match.

Quint's generator is a counter: a seed is where it starts reading one fixed random stream. A trace
depends only on the counter value when it begins and on the model, and the next trace begins where
this one stopped reading. So two seeds whose runs reach one counter value at a trace's start repeat
each other's traces from there on. Seeds far enough apart that their runs can never read the same
part of the stream cannot share a trace this way.

    python3 scripts/seed_overlap.py --model models/messaging_mbt.qnt --traces 100 --steps 70 \\
        --pairs 41:42 11:13 41:1041 --spread 4 [--init mbtInit] [--step mbtStep] [--invariant safety]
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def spread(seed, i):
    return int.from_bytes(hashlib.sha256(f"{seed}/{i}".encode()).digest()[:6], "big")


def traces(a, seed, work):
    folder = Path(tempfile.mkdtemp(dir=work))
    r = subprocess.run(["quint", "run", a.model, f"--init={a.init}", f"--step={a.step}", f"--invariant={a.invariant}",
                        f"--seed={seed}", "--backend=rust", f"--n-threads={a.threads}", f"--max-steps={a.steps}",
                        f"--n-traces={a.traces}", f"--max-samples={a.traces}", f"--out-itf={folder}/t-{{seq}}.itf.json",
                        "--verbosity=0"], cwd=ROOT, capture_output=True, text=True, timeout=3000)
    if r.returncode:
        sys.exit(f"seed {seed}: {(r.stdout + r.stderr)[-1500:]}")
    files = sorted(folder.glob("*.itf.json"), key=lambda p: int(p.name[2:-9]))
    found = []
    for f in files:
        data = json.loads(f.read_text())
        found.append(hashlib.sha256(json.dumps(data["states"], sort_keys=True).encode()).hexdigest())
    shutil.rmtree(folder)
    return found


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--model", required=True)
    p.add_argument("--init", default="mbtInit")
    p.add_argument("--step", default="mbtStep")
    p.add_argument("--invariant", default="safety")
    p.add_argument("--traces", type=int, default=100)
    p.add_argument("--steps", type=int, default=70)
    p.add_argument("--threads", type=int, default=1)
    p.add_argument("--pairs", nargs="*", default=[])
    p.add_argument("--seeds", nargs="*", type=lambda s: int(s, 0), default=[], help="compare all of these with each other")
    p.add_argument("--spread", type=int, default=0, help="also compare this many spread seeds, as messaging_conformance picks them")
    p.add_argument("--spread-from", type=int, default=1)
    p.add_argument("--jobs", type=int, default=4)
    a = p.parse_args()
    pairs = [tuple(int(x, 0) for x in pair.split(":")) for pair in a.pairs]
    groups = list(a.seeds) + [spread(a.spread_from, i) for i in range(a.spread)]
    seeds = sorted({s for pair in pairs for s in pair} | set(groups))
    with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(a.jobs) as pool:
        found = dict(zip(seeds, pool.map(lambda s: traces(a, s, work), seeds)))
    print(f"{a.model} {a.traces} traces of {a.steps} steps, {a.threads} thread(s)")
    for s in seeds:
        print(f"seed {s}: {len(set(found[s]))} distinct of {len(found[s])}")
    for x, y in pairs + [(u, v) for i, u in enumerate(groups) for v in groups[i + 1:]]:
        shared = set(found[x]) & set(found[y])
        first = min((i for i, h in enumerate(found[x]) if h in shared), default=None)
        at = found[y].index(found[x][first]) if first is not None else None
        print(f"{x} and {y}: share {len(shared)} of {len(set(found[x]))}, first match at trace {first} of {x} and {at} of {y}")
    union = set().union(*found.values()) if found else set()
    print(f"all {len(seeds)} seeds: {len(union)} distinct of {sum(len(v) for v in found.values())}")


if __name__ == "__main__":
    main()
