#!/usr/bin/env python3
"""Check the Execution models: scenarios, every order of each race script, and an
exhaustive search of Model 2.

The race scripts run under TLC. With the protocol's rules each must finish with no
violation. With one rule removed each must report a violation, which shows the script
can reach the interleaving that rule protects against.

    python3 scripts/execution_models.py [--no-tlc] [--max-epoch N] [--limit SECONDS]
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
WORK = TARGET / "execution-models"
LIMIT_SECONDS = 300
LIMIT_BYTES = 20 * bounded_tlc.GIB
# Cores for one TLC run inside a gate. Alone, TLC takes every core.
WORKERS = 4

SCENARIOS = ["execution_scenarios.qnt", "execution_flow_scenarios.qnt"]
# (name, start, step, start with the rule removed, the property that rule protects)
RACES = [
    ("fence during an await", "fenceAwaitInit", "fenceAwaitStep", "fenceAwaitBroken", "refusedNeverRan"),
    ("ticket added during a check", "lateTicketInit", "lateTicketStep", "lateTicketBroken", "releasedIsSaved"),
    ("message during closing", "closingInit", "closingStep", "closingBroken", "everyMessageAccounted"),
    ("reload beside leftover work", "reloadInit", "reloadStep", "reloadBroken", "oneHandlerAtATime"),
    ("error behind an upload", "errorInit", "errorStep", "errorBroken", "releasedIsSaved"),
    ("lost claim during a load", "lostClaimInit", "lostClaimStep", "lostClaimBroken", "everyMessageAccounted"),
    ("failed handler beside a capture", "failedWriteInit", "failedWriteStep", "failedWriteBroken", "wholeMessages"),
    ("commits against the log limit", "logInit", "logStep", "logBroken", "logBounded"),
    ("activation hook beside a load", "hookInit", "hookStep", "hookBroken", "hookLeavesLoadRoom"),
    ("wakes that take every place", "wakeInit", "wakeStep", "wakeTakesAll", "askedLoadHasRoom"),
    ("a wake ahead of a message", "wakeInit", "wakeStep", "wakeGoesFirst", "messagesLoadFirst"),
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


def tlc(name, spec, main, init, step, invariant, timeout, edit=None):
    """Run TLC in its own folder, because it writes its output beside the model."""
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for model in (ROOT / "models").glob("execution*.qnt"):
        shutil.copy(model, folder)
    if edit:
        path = folder / spec
        text, n = edit(path.read_text())
        if n != 1:
            sys.exit(f"{name}: expected one edit, made {n}")
        path.write_text(text)
    command = ["quint", "verify", spec, f"--main={main}", f"--init={init}", f"--step={step}",
               f"--invariant={invariant}", "--backend=tlc", "--verbosity=3", *bounded_tlc.worker_flags(folder, WORKERS)]
    with cores(WORKERS):
        code, stopped, seconds = bounded_tlc.run(command, folder, folder / "tlc.log", timeout, LIMIT_BYTES)
    if stopped:
        log = (folder / "tlc.log").read_text(errors="replace")
        sys.exit(f"{name}: TLC was stopped because {stopped}:\n{log[-1500:]}")
    return code, (folder / "tlc.log").read_text(errors="replace"), seconds


def races():
    def one(job):
        name, init, step, broken, prop = job
        code, log, seconds = tlc(name, "execution_races.qnt", "execution_races", init, step, "safety", LIMIT_SECONDS * 4)
        if code:
            sys.exit(f"race {name}: expected no violation:\n{log[-4000:]}")
        distinct = re.search(r"([\d,]+) distinct states found, 0 states left", log)
        if not distinct:
            sys.exit(f"race {name}: TLC did not finish its search:\n{log[-2000:]}")
        clean = f"race {name}: {distinct.group(1)} distinct states, no violation, {seconds:.0f}s"
        if seconds > LIMIT_SECONDS:
            sys.exit(f"race {name} took over {LIMIT_SECONDS}s. Run it by hand instead.")
        code, log, seconds = tlc(f"{name} removed", "execution_races.qnt", "execution_races", broken, step, prop, LIMIT_SECONDS * 4)
        if code == 0 or "[violation]" not in log:
            sys.exit(f"removal in {name}: expected TLC to report a violation:\n{log[-2000:]}")
        return clean, f"removal in {name}: TLC reports a violation of {prop}, {seconds:.0f}s"

    for pair in in_parallel(one, RACES):
        for line in pair:
            print(line, flush=True)


def exhaustive(max_epoch, limit):
    """Every reachable state of Model 2 under these bounds."""
    def edit(text):
        return re.subn(r"pure val MAX_EPOCH = \d+", f"pure val MAX_EPOCH = {max_epoch}", text)

    name = f"model 2 max epoch {max_epoch}"
    code, log, seconds = tlc(name, "execution_flow.qnt", "execution_flow", "init", "step", "safety", limit, edit)
    if code:
        sys.exit(f"{name}: expected no violation:\n{log[-4000:]}")
    distinct = re.search(r"([\d,]+) distinct states found, 0 states left", log)
    if not distinct:
        sys.exit(f"{name}: TLC did not finish its search:\n{log[-2000:]}")
    depth = re.search(r"depth of the complete state graph search is (\d+)", log)
    print(f"{name}: {distinct.group(1)} distinct states, depth {depth.group(1) if depth else '?'}, "
          f"no violation, {seconds:.0f}s", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--no-tlc", action="store_true", help="scenarios only")
    p.add_argument("--max-epoch", type=int, default=2, help="the bound for Model 2's exhaustive search")
    p.add_argument("--limit", type=int, default=1200, help="seconds allowed for Model 2's exhaustive search")
    p.add_argument("--only", choices=["races", "exhaustive"], help="run one part")
    a = p.parse_args()
    if a.only != "exhaustive":
        scenarios()
    if not a.no_tlc:
        if a.only != "exhaustive":
            races()
        if a.only != "races":
            exhaustive(a.max_epoch, a.limit)


if __name__ == "__main__":
    main()
