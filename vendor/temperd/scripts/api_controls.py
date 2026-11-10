#!/usr/bin/env python3
"""Search the actor API models without a script: rule switches, the rules, and witnesses.

Random simulation must find each switch's violation by itself, on seeds far apart, and the result is a rate, because a rate
says how strong the search is. Each switch searches the bounds its TLC run uses. A search under the rules must find nothing
on any seed, and a witness claims a path is never taken, so a search that breaks one reached that path.

    python3 scripts/api_controls.py [--samples N] [--seeds N] [--jobs N] [--json FILE] [--print-seeds]

Seeds come from SHA-256 of a label, so they sit far apart. Check them with scripts/seed_overlap.py.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import api_models
import api_tlc

ROOT = api_tlc.ROOT
WORK = api_tlc.TARGET / "api-controls"
REQUESTS = api_models.REQUESTS
DEPLOY = api_models.DEPLOY
STEPS = {REQUESTS: 40, DEPLOY: 60}
BROAD = {REQUESTS: {}, DEPLOY: {}}


def seed(label, index):
    return "0x" + hashlib.sha256(f"temperd actor api/{label}/{index}".encode()).digest()[:8].hex()


def seeds(label, count):
    return [seed(label, i) for i in range(count)]


def witnesses(model):
    text = (ROOT / "models" / model).read_text()
    return re.findall(r"^\s*val (witness\w+)", text, re.M)


def search(model, bounds, init, prop, one_seed, samples, limit):
    began = time.time()
    folder = Path(tempfile.mkdtemp(dir=WORK))
    try:
        text = (ROOT / "models" / model).read_text()
        (folder / model).write_text(api_tlc.set_bounds(text, bounds))
        r = subprocess.run(
            ["nice", "-n", "10", "quint", "run", model, f"--init={init}", "--step=simStep", f"--invariant={prop}",
             f"--max-samples={samples}", f"--max-steps={STEPS[model]}", f"--seed={one_seed}", "--backend=rust",
             "--n-threads=1", "--verbosity=0"],
            cwd=folder, capture_output=True, text=True, timeout=limit)
    except subprocess.TimeoutExpired:
        return "limit", time.time() - began
    finally:
        shutil.rmtree(folder, ignore_errors=True)
    log = r.stdout + r.stderr
    if r.returncode and "Invariant violated" in log:
        return "found", time.time() - began
    if r.returncode == 0:
        return "clean", time.time() - began
    sys.exit(f"{model} {init} {prop}: quint failed:\n{log[-1500:]}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--samples", type=int, default=3000, help="traces per switch and seed")
    p.add_argument("--witness-samples", type=int, default=6000)
    p.add_argument("--rule-samples", type=int, default=20000)
    p.add_argument("--seeds", type=int, default=6)
    p.add_argument("--limit", type=int, default=900, help="seconds per search")
    p.add_argument("--jobs", type=int, default=6)
    p.add_argument("--json", type=Path)
    p.add_argument("--print-seeds", action="store_true")
    a = p.parse_args()
    list_of_seeds = seeds("controls", a.seeds)
    if a.print_seeds:
        print(" ".join(list_of_seeds))
        return
    WORK.mkdir(parents=True, exist_ok=True)
    out = dict(seeds=list_of_seeds, switches=[], witnesses=[], rules=[])
    failed = False
    with ThreadPoolExecutor(a.jobs) as pool:
        print(f"Rule switches: {a.seeds} seeds, {a.samples} traces each", flush=True)
        jobs = {(sw, prop): [pool.submit(search, m, b, f"init_{sw}", prop, s, a.samples, a.limit) for s in list_of_seeds]
                for sw, prop, m, b in api_models.SWITCHES}
        for (sw, prop), got in jobs.items():
            done = [j.result() for j in got]
            found = sum(o == "found" for o, _ in done)
            limited = sum(o == "limit" for o, _ in done)
            out["switches"].append(dict(switch=sw, property=prop, found=found, seeds=len(done), hit_limit=limited,
                                        slowest=round(max(t for _, t in done), 1)))
            print(f"{sw:28} {prop:28} {found}/{len(done)}" + (f"  {limited} at the time limit" if limited else ""), flush=True)

        print(f"Witnesses: {a.witness_samples} traces, with every feature on", flush=True)
        jobs = {(m, w): [pool.submit(search, m, BROAD[m], "init", w, s, a.witness_samples, a.limit) for s in list_of_seeds]
                for m in (REQUESTS, DEPLOY) for w in witnesses(m)}
        for (m, w), got in jobs.items():
            done = [j.result() for j in got]
            found = sum(o == "found" for o, _ in done)
            out["witnesses"].append(dict(model=m, witness=w, reached=found, seeds=len(done)))
            print(f"{m:20} {w:34} {found}/{len(done)}", flush=True)

        print(f"The rules: {a.rule_samples} traces, with every feature on", flush=True)
        jobs = {(m, s): pool.submit(search, m, BROAD[m], "init", "safety", s, a.rule_samples, 3 * a.limit)
                for m in (REQUESTS, DEPLOY) for s in list_of_seeds}
        for (m, s), j in jobs.items():
            outcome, t = j.result()
            out["rules"].append(dict(model=m, seed=s, outcome=outcome, seconds=round(t, 1)))
            print(f"{m:20} seed {s} {outcome} {t:.0f}s", flush=True)
            failed = failed or outcome == "found"
    if a.json:
        a.json.write_text(json.dumps(out, indent=1))
    if failed:
        sys.exit("a search under the rules found a violation")


if __name__ == "__main__":
    main()
