#!/usr/bin/env python3
"""Remove each storage rule in turn and require the named property to catch it.

Every control has a scripted failure in the scenario files, which `quint test`
runs. This script adds an unscripted search: starting from the broken rule, random
simulation must find a violation by itself. A control the search misses is reported
but does not fail the run, because the scripted failure still covers it.
"""

import argparse
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
PIPELINE = "models/storage_pipeline.qnt"
BUCKET = "models/storage.qnt"
# (model, control, property expected to fire, rule that was removed)
CONTROLS = [
    (PIPELINE, "READ_UNCOMMITTED", "filesHoldWholeTransactions", "capturer stops at the last commit mark"),
    (PIPELINE, "CHECKPOINT_UNCOPIED", "everyCommitCaptured", "checkpoint only on copied pages"),
    (PIPELINE, "IGNORE_WAL_RESET", "everyCommitCaptured", "capturer notices a WAL reset"),
    (PIPELINE, "MERGE_OLDEST", "filesHoldWholeTransactions", "a file keeps a page's newest frame"),
    (PIPELINE, "ACK_EARLY", "durableIsHonest", "durable only after S3 confirms"),
    (PIPELINE, "OUT_OF_ORDER", "bucketHasNoGaps", "uploads in TXID order"),
    (PIPELINE, "GUESS_TXID", "repliesCoverTheirChanges", "reply bound after capture, not guessed"),
    (PIPELINE, "SNAPSHOT_FROM_DB", "replayMatchesCommits", "a snapshot reads through the WAL"),
    (BUCKET, "SKIP_FIRST_SNAPSHOT", "emptyEpochIsHarmless", "nothing released before TXID 1 is stored"),
    (BUCKET, "PREVIOUS_EPOCH_ONLY", "repliedChangesSurvive", "restore picks the newest epoch with TXID 1"),
    (BUCKET, "LIST_BEFORE_CLAIM", "repliedChangesSurvive", "restore lists after its claim"),
    (BUCKET, "APPLY_ACROSS_GAP", "restoresNeverSkip", "restore stops at the first gap"),
    (BUCKET, "REBUILD_ON_RETRY", "foldersAreWellFormed", "a retry sends the same bytes"),
    (BUCKET, "UPLOAD_OUT_OF_ORDER", "foldersAreWellFormed", "uploads in TXID order"),
    (BUCKET, "REUSE_AFTER_POWER_LOSS", "reuseMatchesRestore", "reuse marker does not survive power loss"),
    (BUCKET, "REUSE_AFTER_OTHER_OWNER", "reuseMatchesRestore", "no reuse after another owner"),
    (BUCKET, "DURABLE_EARLY", "durableReplies", "durable only after S3 confirms"),
    (BUCKET, "CHECK_BEFORE_DURABLE", "durableReplies", "a check covers only durable changes"),
    (BUCKET, "SKIP_CHECK", "repliedChangesSurvive", "replies need a passing check"),
    (BUCKET, "DELETE_OLD_EPOCHS", "repliedChangesSurvive", "version 1 keeps old epochs"),
    (BUCKET, "STALE_LISTING", "repliedChangesSurvive", "S3 assumption: listings show stored objects"),
    (BUCKET, "LONGEST_EPOCH_WINS", "oldOwnersCannotChangeState", "restore picks the newest epoch, not the longest"),
    (BUCKET, "FIRST_FILE_NOT_SNAPSHOT", "restoreAlwaysPossible", "TXID 1 is a snapshot"),
    (BUCKET, "JOIN_RUNNING_CHECK", "eligibleReplies", "a check releases only what was ready when it began"),
    # A second property for removals above, for properties with no removal of their own.
    (BUCKET, "APPLY_ACROSS_GAP", "restoredIsRealHistory", "restore stops at the first gap"),
    (BUCKET, "LIST_BEFORE_CLAIM", "acknowledgedHistorySurvives", "restore lists after its claim"),
    (BUCKET, "LONGEST_EPOCH_WINS", "repliedEpochBlocksOlder", "restore picks the newest epoch, not the longest"),
    (BUCKET, "SKIP_CHECK", "linearizable", "replies need a passing check"),
]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--samples", type=int, default=4000)
    p.add_argument("--steps", type=int, default=60)
    p.add_argument("--seed", type=int, default=11)
    p.add_argument("--timeout", type=int, default=240)
    a = p.parse_args()
    missed = 0
    for model, name, prop, rule in CONTROLS:
        began = time.time()
        try:
            r = subprocess.run(
                ["quint", "run", model, f"--init=init_{name}", "--step=simulationStep", f"--invariant={prop}",
                 f"--max-samples={a.samples}", f"--max-steps={a.steps}", f"--seed={a.seed}", "--backend=rust",
                 "--n-threads=2", "--verbosity=0"],
                cwd=ROOT, capture_output=True, text=True, timeout=a.timeout)
            log = r.stdout + r.stderr
            if r.returncode and "Invariant violated" in log:
                outcome = "caught"
            elif r.returncode == 0:
                outcome = "not found by search"
                missed += 1
            else:
                sys.exit(f"{name}: quint failed:\n{log[-1500:]}")
        except subprocess.TimeoutExpired:
            outcome = "not found by search (time limit)"
            missed += 1
        print(f"{name:24} {prop:28} {outcome:34} {time.time() - began:6.1f}s  {rule}", flush=True)
    print(f"{len(CONTROLS) - missed} of {len(CONTROLS)} found by unscripted search")


if __name__ == "__main__":
    main()
