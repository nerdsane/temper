#!/usr/bin/env python3
"""Check the timer models: scenarios, every order of each race script, and Model 3's temporal property.

The race scripts run under TLC. With the protocol's rules each must finish with no violation. With
one rule removed each must report a violation of the named property, which shows the script can reach
the order that rule protects against. Model 3 gets the same treatment over whole fair runs.
"""

import argparse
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
WORK = TARGET / "timer-models"
LIMIT_SECONDS = 300
LIMIT_BYTES = 5 * bounded_tlc.GIB
# Cores for one TLC run inside a gate. Alone, TLC takes every core. The largest of these searches has
# 5,309 states.
WORKERS = 4

SCENARIOS = ["timer_firing_scenarios.qnt", "timer_entries_scenarios.qnt"]
ENTRIES = "timer_entries_races.qnt"
FIRING = "timer_firing_races.qnt"
# (name, harness, init, step, invariant)
RACES = [
    ("entry and file", ENTRIES, "raceInit", "entryAndFileStep", "safety"),
    ("old owner's late file", ENTRIES, "raceInit", "oldOwnerLateFileStep", "safety"),
    ("rollback and next entry", ENTRIES, "raceInit", "rollbackDeleteStep", "safety"),
    ("wake and new change", ENTRIES, "raceInit", "wakeAndChangeStep", "safety"),
    ("wake and open change", ENTRIES, "raceInit", "wakeOpenChangeStep", "safety"),
    ("failure and next firing", FIRING, "raceInit", "failureAndNextFiringStep", "safety"),
]
BROKEN = [
    ("ENTRY_WITH_FILE", ENTRIES, "entryWithFileInit", "entryAndFileStep", "entryCoversEveryTimer"),
    ("DELETE_WHEN_SAVED", ENTRIES, "deleteWhenSavedInit", "oldOwnerLateFileStep", "entryCoversEveryTimer"),
    ("REUSE_NAME_AFTER_ROLLBACK", ENTRIES, "reuseNameInit", "rollbackDeleteStep", "namedEntryStored"),
    ("WAKE_DELETES_AT_ONCE", ENTRIES, "wakeDeletesInit", "wakeAndChangeStep", "entryCoversEveryTimer"),
    ("CLEANUP_ON_ARRIVAL", ENTRIES, "cleanupOnArrivalInit", "wakeOpenChangeStep", "entryCoversEveryTimer"),
    ("RETRY_NOT_FIRST", FIRING, "retryNotFirstInit", "failureAndNextFiringStep", "retryRunsBeforeNextFiring"),
]
SCAN_SWITCHES = ["SCANNER_NEVER_REPLACED", "SCAN_FROM_NOW", "DELETE_ENTRY_ON_WAKE", "WAKE_STAYS_ON_SCANNER", "STOPPED_TAKES_WAKE"]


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


def tlc(name, harness, flags):
    """Run TLC in its own folder, because it writes its output beside the model."""
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for model in (ROOT / "models").glob("timer_*.qnt"):
        shutil.copy(model, folder)
    command = ["quint", "verify", harness, *flags, "--backend=tlc", "--verbosity=3", *bounded_tlc.worker_flags(folder, WORKERS)]
    with cores(WORKERS):
        code, stopped, seconds = bounded_tlc.run(command, folder, folder / "tlc.log", LIMIT_SECONDS, LIMIT_BYTES)
    if stopped:
        sys.exit(f"{name}: TLC was stopped because {stopped}")
    return code, (folder / "tlc.log").read_text(errors="replace"), seconds


def finished(log):
    return re.search(r"([\d,]+) distinct states found, 0 states left", log)


def races():
    def race(job):
        name, harness, init, step, invariant = job
        code, log, seconds = tlc(name, harness, [f"--init={init}", f"--step={step}", f"--invariant={invariant}"])
        distinct = finished(log)
        if code:
            sys.exit(f"race {name}: expected no violation:\n{log[-4000:]}")
        if not distinct:
            sys.exit(f"race {name}: TLC did not finish its search:\n{log[-2000:]}")
        return f"race {name}: {distinct.group(1)} distinct states, no violation, {seconds:.0f}s"

    def removal(job):
        name, harness, init, step, invariant = job
        code, log, seconds = tlc(f"removal {name}", harness, [f"--init={init}", f"--step={step}", f"--invariant={invariant}"])
        if code == 0 or "[violation]" not in log:
            sys.exit(f"removal {name}: expected TLC to report a violation:\n{log[-2000:]}")
        return f"removal {name}: TLC reports a violation of {invariant}, {seconds:.0f}s"

    for line in in_parallel(race, RACES) + in_parallel(removal, BROKEN):
        print(line, flush=True)


def scan():
    code, log, seconds = tlc("scan protocol", "timer_scan.qnt", ["--temporal=timerFires"])
    distinct = finished(log)
    if code or not distinct:
        sys.exit(f"timerFires: expected TLC to finish with no violation:\n{log[-4000:]}")
    print(f"scan protocol: timerFires holds, {distinct.group(1)} distinct states, {seconds:.0f}s", flush=True)

    def removal(name):
        code, log, seconds = tlc(f"scan {name}", "timer_scan.qnt", [f"--init=init_{name}", "--temporal=timerFires"])
        if code == 0 or "[violation]" not in log:
            sys.exit(f"removal {name}: expected a run where the timer never fires:\n{log[-2000:]}")
        count = re.findall(r"([\d,]+) distinct states found", log)
        return f"removal {name}: TLC finds a fair run where the timer never fires, {count[-1]} distinct states, {seconds:.0f}s"

    for line in in_parallel(removal, SCAN_SWITCHES):
        print(line, flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--no-tlc", action="store_true", help="scenarios only")
    a = p.parse_args()
    scenarios()
    if not a.no_tlc:
        bounded_tlc.self_check()
        races()
        scan()


if __name__ == "__main__":
    main()
