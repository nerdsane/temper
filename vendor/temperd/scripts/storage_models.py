#!/usr/bin/env python3
"""Check the storage models: scenarios, plan_restore against the model's restore, then
every order of each race script.

The race scripts run under TLC. With the protocol's rules each must finish with no
violation. With one rule removed each must report a violation, which shows the
script can reach the interleaving that rule protects against.
"""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import bounded_tlc
from gate_jobs import cores, in_parallel

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
WORK = TARGET / "storage-models"
BINARY = TARGET / "debug" / "temperd-dst"
HARNESS = "storage_handover.qnt"
LIMIT_SECONDS = 300
LIMIT_BYTES = 20 * bounded_tlc.GIB
# Cores for one TLC run inside a gate. Alone, TLC takes every core. The reuse race needs 172 seconds at
# 8 workers and 324 at 4, and the search below fails past LIMIT_SECONDS.
RACE_WORKERS = 8
REMOVAL_WORKERS = 4

SCENARIOS = ["storage_scenarios.qnt", "storage_pipeline_scenarios.qnt"]
RACES = [
    ("replaced owner", "replacedOwnerStep"),
    ("listing gap", "listingGapStep"),
    ("dead claimant", "deadClaimantStep"),
    ("claim after its sender died", "lateClaimStep"),
    ("local reuse", "reuseStep"),
]
# Skipping the check breaks eligibleReplies at once, so that control asks for the
# outcome that matters: a replied change that a restore does not return.
BROKEN = [
    ("skip check", "skipCheckInit", "replacedOwnerNoCheckStep", "repliedChangesSurvive"),
    ("list before claim", "listBeforeClaimInit", "replacedOwnerStep", "safety"),
    ("previous epoch", "previousEpochInit", "deadClaimantStep", "safety"),
    ("apply across gap", "applyAcrossGapInit", "listingGapStep", "safety"),
    ("reuse after power loss", "reusePowerLossInit", "reuseStep", "safety"),
    ("reuse after another owner", "reuseOtherOwnerInit", "reuseStep", "safety"),
]


def scenarios():
    def one(model):
        r = subprocess.run(
            ["quint", "test", f"models/{model}", "--max-samples=1", "--verbosity=1"],
            cwd=ROOT, capture_output=True, text=True, timeout=900,
        )
        log = r.stdout + r.stderr
        if r.returncode:
            sys.exit(f"{model} failed:\n{log[-4000:]}")
        return f"{model}: {re.search(r'(\d+) passing', log).group(1)} scenarios pass"

    for line in in_parallel(one, SCENARIOS, per_item=1):
        print(line, flush=True)


def restore_choice():
    """plan_restore must pick what the model's restore applies, and a false state must fail."""
    folder = WORK / "restore-choice"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    r = subprocess.run(
        ["quint", "run", "models/storage_restore_mbt.qnt", "--init=pick", "--step=pick", "--seed=7",
         "--backend=rust", "--n-threads=1", "--max-steps=40", "--max-samples=50", "--n-traces=50",
         f"--out-itf={folder}/choice-{{seq}}.itf.json"],
        cwd=ROOT, capture_output=True, text=True, timeout=900,
    )
    if r.returncode:
        sys.exit(f"storage_restore_mbt.qnt failed:\n{r.stdout}{r.stderr}"[-4000:])
    traces = sorted(folder.glob("*.itf.json"))
    if len(traces) != 50:
        sys.exit(f"expected 50 ITF files, got {len(traces)}")
    r = subprocess.run([BINARY, "restore-choice", *traces], cwd=ROOT, capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr[-4000:])
    print(r.stdout.strip())

    bad = json.loads(traces[0].read_text())
    bad["states"][-1]["chosen"].append({"#bigint": "499"})
    false = folder / "false.itf.json"
    false.write_text(json.dumps(bad))
    r = subprocess.run([BINARY, "restore-choice", false], cwd=ROOT, capture_output=True, text=True)
    if r.returncode == 0 or "the model restores" not in r.stderr:
        sys.exit(f"a false model state was accepted: {r.stdout}{r.stderr}")
    print("plan_restore check rejected a false model state")


def tlc(name, init, step, invariant, workers):
    """Run TLC in its own folder, because it writes its output beside the model."""
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for model in (ROOT / "models").glob("storage*.qnt"):
        shutil.copy(model, folder)
    command = ["quint", "verify", HARNESS, f"--init={init}", f"--step={step}", f"--invariant={invariant}",
               "--backend=tlc", "--verbosity=3", *bounded_tlc.worker_flags(folder, workers)]
    with cores(workers):
        code, stopped, seconds = bounded_tlc.run(command, folder, folder / "tlc.log", LIMIT_SECONDS * 4, LIMIT_BYTES)
    if stopped:
        sys.exit(f"{name}: TLC was stopped because {stopped}")
    return code, (folder / "tlc.log").read_text(errors="replace"), seconds


def races():
    def race(job):
        name, step = job
        code, log, seconds = tlc(name, "harnessInit", step, "safety", RACE_WORKERS)
        if code:
            sys.exit(f"race {name}: expected no violation:\n{log[-4000:]}")
        distinct = re.search(r"([\d,]+) distinct states found, 0 states left", log)
        if not distinct:
            sys.exit(f"race {name}: TLC did not finish its search:\n{log[-2000:]}")
        if seconds > LIMIT_SECONDS:
            sys.exit(f"race {name} took over {LIMIT_SECONDS}s. Run it by hand instead.")
        return f"race {name}: {distinct.group(1)} distinct states, no violation, {seconds:.0f}s"

    def removal(job):
        name, init, step, invariant = job
        code, log, seconds = tlc(name, init, step, invariant, REMOVAL_WORKERS)
        if code == 0 or "[violation]" not in log:
            sys.exit(f"removal {name}: expected TLC to report a violation:\n{log[-2000:]}")
        return f"removal {name}: TLC reports a violation of {invariant}, {seconds:.0f}s"

    for line in in_parallel(race, RACES) + in_parallel(removal, BROKEN):
        print(line, flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--no-tlc", action="store_true", help="scenarios only")
    a = p.parse_args()
    scenarios()
    restore_choice()
    if not a.no_tlc:
        races()


if __name__ == "__main__":
    main()
