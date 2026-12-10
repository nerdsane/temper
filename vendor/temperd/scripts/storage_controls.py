#!/usr/bin/env python3
"""Remove each storage rule in turn and count how often random search finds the break.

Every control has a scripted failure in the scenario files, which `quint test`
runs, and the races' removals are checked under TLC by storage_models.py. Those
are the gate. This script adds an unscripted search: starting from the broken
rule, random simulation must find a violation by itself.

A search either finds a rare break or doesn't, so one seed's catch or miss says
little, and seeds aren't paired across revisions of the model. Instead each named
property is a witness: quint counts the samples that break it, out of N. A
control counts as reached only at REACHED or more hits in one run; below that it
is under-reached, which says the search is too weak there, not that the property
missed the bug. Nothing here fails the run, because the scripted failure still
covers every control.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
PIPELINE = "storage_pipeline"
BUCKET = "storage"
# Hits in one run of --samples below which a control counts as under-reached: at
# about 5 expected hits a run sees none with probability under 1%.
REACHED = 5
# (model, control, property expected to fire, rule that was removed, step[, runs of --samples])
# takeoverStep lets a forward claim end only an epoch with a reply. The controls on
# it need a takeover after a reply, which simulationStep reaches too rarely since a
# close after a stored snapshot stores nothing (storage.qnt). A divergent stale reply
# (SKIP_CHECK, linearizable) is about 1 sample in 1,000, on either step, so it
# searches four times as many to expect REACHED hits.
CONTROLS = [
    (PIPELINE, "READ_UNCOMMITTED", "filesHoldWholeTransactions", "capturer stops at the last commit mark", "simulationStep"),
    (PIPELINE, "CHECKPOINT_UNCOPIED", "everyCommitCaptured", "checkpoint only on copied pages", "simulationStep"),
    (PIPELINE, "IGNORE_WAL_RESET", "everyCommitCaptured", "capturer notices a WAL reset", "simulationStep"),
    (PIPELINE, "MERGE_OLDEST", "filesHoldWholeTransactions", "a file keeps a page's newest frame", "simulationStep"),
    (PIPELINE, "ACK_EARLY", "durableIsHonest", "durable only after S3 confirms", "simulationStep"),
    (PIPELINE, "OUT_OF_ORDER", "bucketHasNoGaps", "uploads in TXID order", "simulationStep"),
    (PIPELINE, "GUESS_TXID", "repliesCoverTheirChanges", "reply bound after capture, not guessed", "simulationStep"),
    (PIPELINE, "SNAPSHOT_FROM_DB", "replayMatchesCommits", "a snapshot reads through the WAL", "simulationStep"),
    (BUCKET, "SKIP_FIRST_SNAPSHOT", "emptyEpochIsHarmless", "nothing released before TXID 1 is stored", "simulationStep"),
    (BUCKET, "PREVIOUS_EPOCH_ONLY", "repliedChangesSurvive", "restore picks the newest epoch with TXID 1", "simulationStep"),
    (BUCKET, "LIST_BEFORE_CLAIM", "repliedChangesSurvive", "restore lists after its claim", "takeoverStep"),
    (BUCKET, "APPLY_ACROSS_GAP", "restoresNeverSkip", "restore stops at the first gap", "simulationStep"),
    (BUCKET, "REBUILD_ON_RETRY", "foldersAreWellFormed", "a retry sends the same bytes", "simulationStep"),
    (BUCKET, "UPLOAD_OUT_OF_ORDER", "foldersAreWellFormed", "uploads in TXID order", "simulationStep"),
    (BUCKET, "REUSE_AFTER_POWER_LOSS", "reuseMatchesRestore", "reuse marker does not survive power loss", "simulationStep"),
    (BUCKET, "REUSE_AFTER_OTHER_OWNER", "reuseMatchesRestore", "no reuse after another owner", "simulationStep"),
    (BUCKET, "DURABLE_EARLY", "durableReplies", "durable only after S3 confirms", "simulationStep"),
    (BUCKET, "CHECK_BEFORE_DURABLE", "durableReplies", "a check covers only durable changes", "simulationStep"),
    (BUCKET, "SKIP_CHECK", "repliedChangesSurvive", "replies need a passing check", "simulationStep"),
    (BUCKET, "DELETE_OLD_EPOCHS", "repliedChangesSurvive", "version 1 keeps old epochs", "simulationStep"),
    (BUCKET, "STALE_LISTING", "repliedChangesSurvive", "S3 assumption: listings show stored objects", "takeoverStep"),
    (BUCKET, "LONGEST_EPOCH_WINS", "oldOwnersCannotChangeState", "restore picks the newest epoch, not the longest", "simulationStep"),
    (BUCKET, "FIRST_FILE_NOT_SNAPSHOT", "restoreAlwaysPossible", "TXID 1 is a snapshot", "simulationStep"),
    (BUCKET, "JOIN_RUNNING_CHECK", "eligibleReplies", "a check releases only what was ready when it began", "simulationStep"),
    # A second property for removals above, for properties with no removal of their own.
    (BUCKET, "APPLY_ACROSS_GAP", "restoredIsRealHistory", "restore stops at the first gap", "simulationStep"),
    (BUCKET, "LIST_BEFORE_CLAIM", "acknowledgedHistorySurvives", "restore lists after its claim", "takeoverStep"),
    (BUCKET, "LONGEST_EPOCH_WINS", "repliedEpochBlocksOlder", "restore picks the newest epoch, not the longest", "simulationStep"),
    (BUCKET, "SKIP_CHECK", "linearizable", "replies need a passing check", "simulationStep", 4),
]
WITNESSED = re.compile(r"^broke was witnessed in (\d+) trace\(s\) out of (\d+) explored", re.M)


def wrapper(models, n, model, prop, step):
    """A module whose step stops once the property breaks, so a sample ends at the break,
    as a search with --invariant would, and `broke` counts it. Past the break a removed
    rule can reach states the model can't evaluate (READ_UNCOMMITTED's slice)."""
    path = models / f"controls_{n}.qnt"
    path.write_text(f'module controls_{n} {{\n  import {model}.* from "./{model}"\n'
                    f"  val broke = not({prop})\n  action searchStep = all {{ not(broke), {step} }}\n}}\n")
    return path.name


def search(models, n, control, a):
    model, name, prop, _, step, *scale = control
    step = a.step if a.step and model == BUCKET else step
    began = time.time()
    try:
        r = subprocess.run(
            ["quint", "run", f"models/{wrapper(models, n, model, prop, step)}", f"--init=init_{name}",
             "--step=searchStep", "--witnesses", "broke", f"--max-samples={a.samples * (scale or [1])[0]}",
             f"--max-steps={a.steps}", f"--seed={a.seed}", "--backend=rust", "--n-threads=2", "--verbosity=1"],
            cwd=models.parent, capture_output=True, text=True, timeout=a.timeout)
    except subprocess.TimeoutExpired:
        return step, None, time.time() - began
    log = r.stdout + r.stderr
    found = WITNESSED.search(log)
    if r.returncode or not found:
        sys.exit(f"{name} {prop}: quint failed:\n{log[-1500:]}")
    return step, (int(found[1]), int(found[2])), time.time() - began


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--samples", type=int, default=4000)
    p.add_argument("--steps", type=int, default=60)
    p.add_argument("--seed", type=int, default=11)
    p.add_argument("--timeout", type=int, default=1800)
    p.add_argument("--workers", type=int, default=4, help="runs at once, each on 2 threads")
    p.add_argument("--step", help="search every storage.qnt control with this step instead of its own")
    a = p.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        models = Path(tmp) / "models"
        shutil.copytree(ROOT / "models", models)
        with ThreadPoolExecutor(a.workers) as pool:
            done = list(pool.map(lambda nc: search(models, *nc, a), enumerate(CONTROLS)))
    reached = 0
    for (_, name, prop, rule, *_), (step, hits, took) in zip(CONTROLS, done):
        if hits is None:
            outcome = f"time limit after {a.timeout}s"
        else:
            reached += hits[0] >= REACHED
            outcome = f"{hits[0]:5} of {hits[1]:6} {'reached' if hits[0] >= REACHED else 'under-reached'}"
        print(f"{name:24} {prop:28} {step:15} {outcome:30} {took:6.1f}s  {rule}", flush=True)
    print(f"{reached} of {len(CONTROLS)} reached: {REACHED} or more samples of a run break the property, seed {a.seed}")


if __name__ == "__main__":
    main()
