#!/usr/bin/env python3
"""Search the Messaging models with no script.

    removals   Remove each rule and run random search on several seeds, and report how many seeds
               found the break. An earlier review found that a biased search hid two removals that
               1 seed of 4 found, so one seed says little.
    witnesses  Each witness claims a path is never taken, so a search that breaks it has taken that
               path, and a clean run covers that path.
    protocol   The unmodified models under the same search must show no violation.

A removal the search misses on any seed is reported, and it does not fail the run, because
scripts/messaging_models.py requires TLC to break every removal.

    python3 scripts/messaging_controls.py [--part removals|witnesses|protocol] [--model 1|2]
        [--seeds N] [--samples N] [--workers N] [--json FILE]
"""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import cores

ROOT = Path(__file__).resolve().parents[1]
ONE = "models/messaging.qnt"
TWO = "models/messaging_placement.qnt"
# (model, removal, property expected to break, rule removed)
REMOVALS = [
    (ONE, "RESEND_AFTER_BREAK", "atMostOnce", "a broken connection proves nothing"),
    (ONE, "RESEND_ON_LIMIT", "oneLiveCopy", "the caller's time limit proves nothing"),
    (ONE, "RESEND_UNKNOWN", "atMostOnce", "Execution's Unknown proves nothing"),
    (ONE, "REFUSE_AFTER_START", "refusedNeverRan", "a fence does not refuse a started message"),
    (ONE, "REFUSE_AFTER_START", "retryMeansNotRun", "a fence does not refuse a started message"),
    (ONE, "REUSE_ID", "okMeansHandled", "each message has its own id"),
    (ONE, "NO_END_ON_BREAK", "waitHasLifeline", "a broken connection ends its waiters"),
    (ONE, "NO_REFUSAL_LIMIT", "attemptsBounded", "three refusals end a send"),
    (ONE, "ACCEPT_ANYWHERE", "ranOnOwner", "a node takes only messages it may run"),
    (ONE, "KEEP_ROUTE", "refusalsNeedAMove", "a refusal replaces the route"),
    (ONE, "KEEP_RECORD_WHEN_FULL", "noBounce", "a full node gives up a record that names it"),
    (ONE, "RETRY_WITH_CALLER", "callerEndsAtOnce", "a send with a caller ends at once"),
    (ONE, "NO_BUDGET", "budgetBounded", "a send with no waiter stops at its budget"),
    (ONE, "GIVE_UP_BLIND", "recordOutlivesHolder", "the write of the record is conditional"),
    (ONE, "GIVE_UP_RAISES_EPOCH", "everyEpochClaimed", "giving up leaves the epoch alone"),
    (ONE, "FULL_WAITS_WITHOUT_BUDGET", "fullEndsWithoutBudget", "only a budget from the helper waits out a full mailbox"),
    (ONE, "FULL_ENDS_HELPER", "helperWaitsOutFull", "a budget from the helper waits out a full mailbox"),
    (ONE, "HOOK_WAITS", "hookEndsAtOnce", "a failed load ends every send"),
    (TWO, "NO_LOADED_LIMIT", "loadedBounded", "a full node refuses or makes a message wait"),
    (TWO, "PASS_WITHOUT_PROOF", "noPassWithoutProof", "a message moves on only after a refusal"),
    (TWO, "DRAIN_HOLDS_CALLER", "drainEnds", "a refusal that has to wait ends a send with a caller"),
    (TWO, "DRAIN_NO_BUDGET", "drainEnds", "a send with no waiter stops at its budget"),
    (TWO, "IGNORE_FULL_FLAG", "waitOnlyWithFlag", "only a message with the flag may wait for room"),
    (TWO, "WAIT_FIRST", "waitOnlyWhenAllFull", "a send asks for the wait only when no node shows room"),
    (TWO, "STOP_KEEPS_SENDS", "stopEndsSends", "a stopping node ends the sends it started"),
    (TWO, "DRAIN_STAYS_HERE", "drainedSendLeaves", "a send its own stopping node refused goes to another node"),
]
# (model, witness, the scenario that covers it if search misses it)
WITNESSES = [
    (ONE, "witnessErrorAndRan", "breakRanTest"),
    (ONE, "witnessErrorNotRun", "breakLostTest"),
    (ONE, "witnessResentAndOk", "movedResendTest"),
    (ONE, "witnessRetry", "fenceBoxCallerTest"),
    (ONE, "witnessReordered", "reorderTest"),
    (ONE, "witnessPlaced", "fullOwnerGivesUpTest"),
    (ONE, "witnessFenceThenOk", "fenceBoxHandlerTest"),
    (ONE, "witnessHandlerRetry", "fenceBoxHandlerTest"),
    (ONE, "witnessCallerEnded", "fenceBoxCallerTest"),
    (ONE, "witnessBudgetUsed", "partitionUsesBudgetTest"),
    (ONE, "witnessNoRoomAnywhere", "allFullWaitsThenEndsTest"),
    (ONE, "witnessWaitedThenOk", "allFullWaitsThenRunsTest"),
    (ONE, "witnessGaveUp", "fullOwnerGivesUpTest"),
    (ONE, "witnessWriteUnknown", "giveUpUnknownLandedTest"),
    (ONE, "witnessFullThenOk", "helperWaitsOutFullTest"),
    (ONE, "witnessFullEnded", "fullEndsHandlerTest"),
    (ONE, "witnessHookEnded", "hookEndsHelperTest"),
    (TWO, "witnessPlaced", "placedOnEmptyNodeTest"),
    (TWO, "witnessWaited", "allFullWaitsTest"),
    (TWO, "witnessDrainedCaller", "drainCallerEndsTest"),
    (TWO, "witnessDrainedHandlerOk", "drainHandlerGetsThroughTest"),
    (TWO, "witnessDrainedHandlerOut", "drainHandlerRunsOutTest"),
    (TWO, "witnessLeftOwnDrain", "drainHandlerLeavesTest"),
    (TWO, "witnessStaleLease", "staleLeaseRefusedTest"),
    (TWO, "witnessBothSendersFull", "twoSendersOneNodeTest"),
]


def spread(seed, i):
    """Seeds far apart. Quint's search gives seeds close together many of the same traces: seeds 41
    and 42 shared 30 of 30, so counting them as two seeds would overstate a rate."""
    return int.from_bytes(hashlib.sha256(f"{seed}/{i}".encode()).digest()[:6], "big")


def search(model, init, prop, samples, steps, seed, timeout):
    with cores(1):
        return timed_search(model, init, prop, samples, steps, seed, timeout)


def timed_search(model, init, prop, samples, steps, seed, timeout):
    began = time.time()
    try:
        r = subprocess.run(
            ["quint", "run", model, f"--init={init}", "--step=simStep", f"--invariant={prop}",
             f"--max-samples={samples}", f"--max-steps={steps}", f"--seed={seed}", "--backend=rust",
             "--n-threads=2", "--verbosity=0"],
            cwd=ROOT, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None, time.time() - began
    log = r.stdout + r.stderr
    if r.returncode and "Invariant violated" in log:
        return True, time.time() - began
    if r.returncode == 0:
        return False, time.time() - began
    sys.exit(f"{model} {init} {prop}: quint failed:\n{log[-1500:]}")


def removals(a, out):
    jobs_in = [(model, name, prop, rule) for model, name, prop, rule in REMOVALS if a.model in (None, model)]
    seeds = [spread(a.seed, i) for i in range(a.seeds)]
    hits = {}
    with ThreadPoolExecutor(a.workers) as pool:
        jobs = {pool.submit(search, model, f"init_{name}", prop, a.samples, a.steps, seed, a.timeout): (model, name, prop, rule)
                for model, name, prop, rule in jobs_in for seed in seeds}
        for job in as_completed(jobs):
            key = jobs[job]
            hit, seconds = job.result()
            found, limited, slowest = hits.get(key, (0, 0, 0))
            hits[key] = (found + bool(hit), limited + (hit is None), max(slowest, seconds))
    for key in jobs_in:
        model, name, prop, rule = key
        found, limited, slowest = hits[key]
        note = f" ({limited} reached the time limit)" if limited else ""
        print(f"{name:24} {prop:24} {found} of {len(seeds)} seeds{note}, slowest {slowest:.0f}s  {rule}", flush=True)
        out.append({"model": model, "removal": name, "property": prop, "found": found, "seeds": len(seeds),
                    "samples": a.samples, "steps": a.steps, "limited": limited, "slowest_s": round(slowest)})
    all_found = sum(1 for k in jobs_in if hits[k][0] == len(seeds))
    print(f"{all_found} of {len(jobs_in)} found on every seed", flush=True)


def witnesses(a, out):
    jobs_in = [w for w in WITNESSES if a.model in (None, w[0])]
    fired = 0
    with ThreadPoolExecutor(a.workers) as pool:
        jobs = {pool.submit(search, model, "init", name, a.samples, a.steps, a.seed, a.timeout): (model, name, scenario)
                for model, name, scenario in jobs_in}
        for job in as_completed(jobs):
            model, name, scenario = jobs[job]
            hit, seconds = job.result()
            fired += bool(hit)
            state = "fired" if hit else f"not fired, covered by {scenario}"
            print(f"{model} {name:28} {state:50} {seconds:6.1f}s", flush=True)
            out.append({"model": model, "witness": name, "fired": bool(hit), "s": round(seconds)})
    print(f"{fired} of {len(jobs_in)} witnesses fired", flush=True)


def protocol(a, out):
    models = [m for m in (ONE, TWO) if a.model in (None, m)]
    with ThreadPoolExecutor(a.workers) as pool:
        seeds = [spread(a.seed, i) for i in range(a.seeds)]
        jobs = {pool.submit(search, model, "init", "safety", a.protocol_samples, a.steps, seed, a.timeout * 6): (model, seed)
                for model in models for seed in seeds}
        failed, unfinished = False, 0
        for job in as_completed(jobs):
            model, seed = jobs[job]
            hit, seconds = job.result()
            result = "VIOLATION" if hit else ("no result in the time limit" if hit is None else "no violation")
            failed |= bool(hit)
            unfinished += hit is None
            print(f"{model} seed {seed}, {a.protocol_samples} traces of {a.steps} steps: {result}, {seconds:.0f}s", flush=True)
            out.append({"model": model, "protocol_seed": seed, "samples": a.protocol_samples, "steps": a.steps, "result": result, "s": round(seconds)})
    if failed:
        sys.exit("the unmodified protocol broke a property")
    if unfinished:
        sys.exit(f"{unfinished} protocol searches reached the time limit, so they show nothing")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--part", choices=["removals", "witnesses", "protocol"])
    p.add_argument("--model", choices=["1", "2"])
    p.add_argument("--samples", type=int, default=3000)
    p.add_argument("--protocol-samples", type=int, default=50000)
    p.add_argument("--steps", type=int, default=100)
    p.add_argument("--seeds", type=int, default=6)
    p.add_argument("--seed", type=int, default=11)
    p.add_argument("--timeout", type=int, default=600)
    # Inside a gate, gate_jobs decides how many run at once.
    p.add_argument("--workers", type=int, default=64 if os.environ.get("GATE_JOBS") else max(1, min(6, (os.cpu_count() or 2) // 2)))
    p.add_argument("--json", type=Path)
    a = p.parse_args()
    a.model = {"1": ONE, "2": TWO, None: None}[a.model]
    out = []
    parts = {"witnesses": witnesses, "removals": removals, "protocol": protocol}
    for name, run in parts.items():
        if a.part in (None, name):
            run(a, out)
    if a.json:
        a.json.write_text(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
