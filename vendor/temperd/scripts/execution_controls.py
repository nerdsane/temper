#!/usr/bin/env python3
"""Search the Execution models without a script.

Three searches, each from simulation with no scripted schedule:

    removals   Remove each rule and require random search to break the named property.
    witnesses  Each witness claims a path is never taken, so a search that breaks it
               has taken that path, and a clean run covers that path.
    protocol   The unmodified models under the same search must show no violation.

Every removal also has a scripted failure in the scenario files. A removal or witness
the search misses is reported, and does not fail the run if a scenario covers it.

    python3 scripts/execution_controls.py [--part removals|witnesses|protocol] [--workers N]
"""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
ONE = "models/execution.qnt"
TWO = "models/execution_flow.qnt"
# (model, removal, property expected to break, rule removed)
REMOVALS = [
    (ONE, "REENTRANT", "oneHandlerAtATime", "the next message waits for the handler"),
    (ONE, "REENTRANT", "wholeMessages", "the next message waits for the handler"),
    (ONE, "REENTRANT", "everyMessageAccounted", "the next message waits for the handler"),
    (ONE, "RELOAD_OVER_ZOMBIE", "oneHandlerAtATime", "a reload waits for leftover work"),
    (ONE, "COMMIT_ON_FAILURE", "wholeMessages", "a failed handler rolls back"),
    (ONE, "ERROR_SKIPS_GATE", "releasedIsSaved", "an error goes through the gate"),
    (ONE, "RELEASE_BEFORE_DURABLE", "releasedIsSaved", "a ticket waits for its upload"),
    (ONE, "SKIP_CHECK", "releasedIsSaved", "a ticket waits for a passing check"),
    (ONE, "JOIN_RUNNING_CHECK", "releasedIsSaved", "a check holds only what was ready when it began"),
    (ONE, "SEND_EARLY", "sendsLeaveWithChange", "a send waits for its ticket"),
    (ONE, "GATE_REORDER", "gateKeepsOrder", "tickets leave in order"),
    (ONE, "SKIP_REBUILD", "instanceMatchesSaved", "a failed handler rebuilds the instance"),
    (ONE, "KEEP_FAILED_SENDS", "failedSendsDropped", "a failed handler's sends are dropped"),
    (ONE, "KEEP_INSTANCE", "idleUsesNothing", "an unload drops the instance"),
    (ONE, "NO_MAILBOX_LIMIT", "mailboxBounded", "a full mailbox refuses"),
    (ONE, "NO_LOADED_LIMIT", "loadedBounded", "a full node makes a load wait"),
    (ONE, "NO_LOADING_LIMIT", "loadingBounded", "load places are limited"),
    (ONE, "HOOK_HOLDS_PLACE", "hookLeavesLoadRoom", "an activation hook holds no load place"),
    (ONE, "WAKES_TAKE_ALL", "askedLoadHasRoom", "a wake's load leaves the last load places to messages"),
    (ONE, "WAKES_GO_FIRST", "messagesLoadFirst", "a message's load goes before a wake's"),
    (ONE, "REFUSE_RAN_MESSAGE", "refusedNeverRan", "a running message is not refused"),
    (ONE, "REFUSE_RAN_MESSAGE", "atMostOnce", "a running message is not refused"),
    (ONE, "EVICT_WITH_HELD", "everyMessageAccounted", "an unload waits for tickets"),
    (ONE, "EVICT_WITH_MAILBOX", "everyMessageAccounted", "an unload keeps waiting messages"),
    (ONE, "ROUTE_DROPS_MAILBOX", "everyMessageAccounted", "a lost claim refuses waiting messages"),
    (ONE, "NO_LOG_LIMIT", "logBounded", "handlers wait at the log limit"),
    (TWO, "SEND_BEFORE_DURABLE", "sentChangesSurvive", "a send waits for its upload"),
    (TWO, "SEND_WITHOUT_CHECK", "sentChangesSurvive", "a send waits for a passing check"),
    (TWO, "RESEND_UNKNOWN", "atMostOnce", "an unknown outcome is not resent"),
    (TWO, "WAIT_FOR_ANSWER", "noWaitCycle", "a handler never waits for another actor"),
]
# (model, witness, the scenario that covers it if search misses it)
WITNESSES = [
    (ONE, "witnessReleased", "happyPathTest"),
    (ONE, "witnessError", "f1HandlerErrorTest"),
    (ONE, "witnessSent", "f6CheckFailsTest"),
    (ONE, "witnessBatch", "threeMessagesTest"),
    (ONE, "witnessRebuild", "f1HandlerErrorTest"),
    (ONE, "witnessRefused", "f8MailboxFullTest"),
    (ONE, "witnessZombie", "blockedHandlerHoldsReloadTest"),
    (ONE, "witnessCloseWithMail", "messageDuringCloseTest"),
    (ONE, "witnessLogLimit", "logLimitHoldsNextHandlerTest"),
    (ONE, "witnessLogReset", "logResetLetsHandlerStartTest"),
    (ONE, "witnessCommitDuringCapture", "commitDuringCaptureStillHoldsTest"),
    (ONE, "witnessWakeLoaded", "wakeLoadsTest"),
    (TWO, "witnessDelivered", "transferTest"),
    (TWO, "witnessTakeoverAfterSend", "takeoverAfterSendTest"),
    (TWO, "witnessBothReceived", "f4MutualSendsTest"),
]


def search(model, init, prop, samples, steps, seed, timeout):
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


def effort(model, a):
    return (a.samples, a.steps) if model == ONE else (a.flow_samples, a.flow_steps)


def protocol_effort(model, a):
    """Model 1 passes every property on every trace, so its traces run to full length."""
    return (a.protocol_samples, a.steps) if model == ONE else (a.flow_samples, a.flow_steps)


def removals(a):
    found = 0
    with ThreadPoolExecutor(a.workers) as pool:
        jobs = {
            pool.submit(search, model, f"init_{name}", prop, *effort(model, a), a.seed, a.timeout): (model, name, prop, rule)
            for model, name, prop, rule in REMOVALS
        }
        for job in as_completed(jobs):
            model, name, prop, rule = jobs[job]
            hit, seconds = job.result()
            outcome = "caught" if hit else "not found by search" + (" (time limit)" if hit is None else "")
            found += bool(hit)
            print(f"{name:24} {prop:24} {outcome:34} {seconds:6.1f}s  {rule}", flush=True)
    print(f"{found} of {len(REMOVALS)} found by unscripted search", flush=True)


def witnesses(a):
    fired = 0
    with ThreadPoolExecutor(a.workers) as pool:
        jobs = {
            pool.submit(search, model, "init", name, *effort(model, a), a.seed, a.timeout): (model, name, scenario)
            for model, name, scenario in WITNESSES
        }
        for job in as_completed(jobs):
            model, name, scenario = jobs[job]
            hit, seconds = job.result()
            fired += bool(hit)
            outcome = "fired" if hit else f"not fired, covered by {scenario}"
            print(f"{name:30} {outcome:50} {seconds:6.1f}s", flush=True)
    print(f"{fired} of {len(WITNESSES)} witnesses fired", flush=True)


def protocol(a):
    with ThreadPoolExecutor(a.workers) as pool:
        seeds = [a.seed, a.seed + 1, a.seed + 2]
        jobs = {
            pool.submit(search, model, "init", "safety", *protocol_effort(model, a), seed, a.timeout * 6): (model, seed)
            for model in (ONE, TWO) for seed in seeds
        }
        failed, unfinished = False, 0
        for job in as_completed(jobs):
            model, seed = jobs[job]
            hit, seconds = job.result()
            samples, steps = protocol_effort(model, a)
            result = "VIOLATION" if hit else ("no result in the time limit" if hit is None else "no violation")
            failed |= bool(hit)
            unfinished += hit is None
            print(f"{model} seed {seed}, {samples} traces of {steps} steps: {result}, {seconds:.0f}s", flush=True)
    if failed:
        sys.exit("the unmodified protocol broke a property")
    if unfinished:
        sys.exit(f"{unfinished} protocol searches reached the time limit, so they show nothing")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--part", choices=["removals", "witnesses", "protocol"])
    p.add_argument("--samples", type=int, default=2000)
    p.add_argument("--protocol-samples", type=int, default=400)
    p.add_argument("--steps", type=int, default=100)
    p.add_argument("--flow-samples", type=int, default=4000)
    p.add_argument("--flow-steps", type=int, default=60)
    p.add_argument("--seed", type=int, default=11)
    p.add_argument("--timeout", type=int, default=300)
    p.add_argument("--workers", type=int, default=max(1, min(6, (os.cpu_count() or 2) // 2)))
    a = p.parse_args()
    parts = {"removals": removals, "witnesses": witnesses, "protocol": protocol}
    for name, run in parts.items():
        if a.part in (None, name):
            run(a)


if __name__ == "__main__":
    main()
