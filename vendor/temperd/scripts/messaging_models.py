#!/usr/bin/env python3
"""Check the Messaging models.

    scenarios    Every written run of Models 1 and 2.
    races        Every order of each race script under TLC: no violation with the rules, and a
                 violation of the named property with the rule removed.
    removals     TLC on the whole model with one rule removed must report a violation of the named
                 property. A bound can hide a break, so each has the bounds it needs.
    exhaustive   TLC on the whole model with the rules, on bounds it can finish. Model 2 also checks
                 that every send ends once faults stop, with a rule removed as the control.
    reach        Model 1 with two messages, which TLC cannot finish. It reports the states reached.
    ownership    ownership.qnt with its two new steps, evict and giveUp, under TLC and random search:
                 its six invariants must hold, and the search must take both steps.

    python3 scripts/messaging_models.py [--only PART] [--no-tlc] [--limit SECONDS] [--json FILE]
"""

import argparse
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import all_cores, in_parallel
import messaging_tlc as tlc

ROOT = tlc.ROOT
# Cores for one TLC run inside a gate. Alone, TLC takes every core. The largest searches need all of
# them to stay inside their time limit: Model 1 takes 1,098 seconds on 16 cores and has 1,200.
SMALL_WORKERS = 4
SCENARIOS = ["messaging_scenarios.qnt", "messaging_placement_scenarios.qnt"]
ONE = ("messaging.qnt", "messaging")
TWO = ("messaging_placement.qnt", "messaging_placement")
RACE_FILE = ("messaging_races.qnt", "messaging_races")
# (name, start, step, start with the rule removed, the property that rule protects)
RACES = [
    ("break beside a delivered frame", "breakFrameInit", "breakFrameStep", "breakFrameBroken", "atMostOnce"),
    ("time limit beside a live attempt", "limitInit", "limitStep", "limitBroken", "oneLiveCopy"),
    ("fence during a run", "unknownInit", "unknownStep", "unknownBroken", "atMostOnce"),
    ("fence before a start, refusal", "fenceInit", "fenceStep", "fenceBroken", "refusedNeverRan"),
    ("fence before a start, error", "fenceInit", "fenceStep", "fenceBroken", "retryMeansNotRun"),
    ("two messages at once", "twoInit", "twoStep", "twoBroken", "okMeansHandled"),
    ("break with a waiter", "lifelineInit", "lifelineStep", "lifelineBroken", "waitHasLifeline"),
    ("actor that keeps moving", "movingInit", "movingStep", "movingBroken", "attemptsBounded"),
    ("message for another owner", "anywhereInit", "anywhereStep", "anywhereBroken", "ranOnOwner"),
    ("stale route with nothing moving", "staleRouteInit", "staleRouteStep", "staleRouteBroken", "refusalsNeedAMove"),
    ("full node named by the record", "bounceInit", "bounceStep", "bounceBroken", "noBounce"),
    ("refusal on a send with a caller", "callerInit", "callerStep", "callerBroken", "callerEndsAtOnce"),
    ("partition under a handler's send", "budgetInit", "budgetStep", "budgetBroken", "budgetBounded"),
    ("full mailbox on a handler's message", "fullInit", "fullStep", "fullBroken", "fullEndsWithoutBudget"),
    ("full mailbox on the helper's send", "helperInit", "helperStep", "helperBroken", "helperWaitsOutFull"),
    ("failed load on the helper's send", "hookInit", "hookStep", "hookBroken", "hookEndsAtOnce"),
    ("give-up beside its own claim", "ownClaimInit", "ownClaimStep", "ownClaimBroken", "recordOutlivesHolder"),
    ("give-up then a claim", "epochInit", "epochStep", "epochBroken", "everyEpochClaimed"),
    ("process replaced with its port open", "addressInit", "addressStep", "addressBroken", "newAddressNewConnection"),
]

# Bounds of Model 1, smallest first. Each name is a `pure val` line in the model.
ONE2 = {"MSGS": "Set(1)", "MAX_EPOCH": "2", "OPEN_LIMIT": "1", "RETRY_LIMIT": "1", "REFUSAL_LIMIT": "2"}
CLAIMS3 = {**ONE2, "MAX_EPOCH": "3"}
ONE3 = {**ONE2, "REFUSAL_LIMIT": "3"}
BOTH = {"MAX_EPOCH": "2", "OPEN_LIMIT": "1", "RETRY_LIMIT": "1", "REFUSAL_LIMIT": "2"}
# Two messages, and just enough of everything else to reach a shared reply.
BOTH_SMALL = {"MAX_EPOCH": "1", "OPEN_LIMIT": "1", "RETRY_LIMIT": "0", "REFUSAL_LIMIT": "1"}
# Bounds of Model 2.
PLACED = {"MSGS": "Set(1, 3)", "MAX_EPOCH": "2", "RETRY_LIMIT": "1", "REFUSAL_LIMIT": "2"}
PLACED3 = {"MAX_EPOCH": "2", "RETRY_LIMIT": "1", "REFUSAL_LIMIT": "2"}
# Two nodes full at once, each with a running actor of its own, a third actor's message refused by both, and a refusal left to spend.
TWO_FULL = {"MSGS": "Set(1, 3, 4)", "ACTORS": "Set(1, 2, 3)", "MAX_EPOCH": "2", "RETRY_LIMIT": "0", "REFUSAL_LIMIT": "3"}

# (model, removal, property, bounds)
REMOVALS = [
    (ONE, "RESEND_AFTER_BREAK", "atMostOnce", ONE2),
    (ONE, "RESEND_ON_LIMIT", "oneLiveCopy", ONE2),
    (ONE, "RESEND_UNKNOWN", "atMostOnce", ONE2),
    (ONE, "REFUSE_AFTER_START", "refusedNeverRan", ONE2),
    (ONE, "REFUSE_AFTER_START", "retryMeansNotRun", ONE2),
    # Needs two messages, because it takes another message's reply.
    (ONE, "REUSE_ID", "okMeansHandled", BOTH_SMALL),
    (ONE, "NO_END_ON_BREAK", "waitHasLifeline", ONE2),
    (ONE, "NO_REFUSAL_LIMIT", "attemptsBounded", ONE2),
    (ONE, "ACCEPT_ANYWHERE", "ranOnOwner", ONE2),
    # Two refusals allowed can hide these two: the send ends before the second bad refusal.
    (ONE, "KEEP_ROUTE", "refusalsNeedAMove", ONE3),
    (ONE, "KEEP_RECORD_WHEN_FULL", "noBounce", ONE3),
    (ONE, "RETRY_WITH_CALLER", "callerEndsAtOnce", ONE2),
    (ONE, "NO_BUDGET", "budgetBounded", ONE2),
    (ONE, "GIVE_UP_BLIND", "recordOutlivesHolder", ONE2),
    (ONE, "GIVE_UP_RAISES_EPOCH", "everyEpochClaimed", ONE2),
    (ONE, "FULL_WAITS_WITHOUT_BUDGET", "fullEndsWithoutBudget", ONE2),
    (ONE, "FULL_ENDS_HELPER", "helperWaitsOutFull", ONE2),
    (ONE, "HOOK_WAITS", "hookEndsAtOnce", ONE2),
    (TWO, "NO_LOADED_LIMIT", "loadedBounded", PLACED),
    (TWO, "PASS_WITHOUT_PROOF", "noPassWithoutProof", PLACED),
    (TWO, "DRAIN_HOLDS_CALLER", "drainEnds", PLACED),
    (TWO, "DRAIN_NO_BUDGET", "drainEnds", PLACED),
    (TWO, "IGNORE_FULL_FLAG", "waitOnlyWithFlag", PLACED),
    (TWO, "WAIT_FIRST", "waitOnlyWhenAllFull", PLACED),
    (TWO, "STOP_KEEPS_SENDS", "stopEndsSends", PLACED),
    (TWO, "PICK_LAST_ONLY", "refusedNodesSkipped", TWO_FULL),
    (TWO, "DRAIN_STAYS_HERE", "drainedSendLeaves", PLACED),
]
# Model 2's three messages took 860 s before a send could leave its own stopping node, and 4,653 s at 441,568,984 states after.
THREE_MESSAGES_LIMIT = 5400
# (model, name, bounds): runs TLC must finish with no violation.
EXHAUSTIVE = [
    (ONE, "one message, 2 claims, 2 refusals", ONE2),
    (TWO, "two messages, 2 claims, 2 refusals", PLACED),
]
# The longer ones, for a run by hand. Run these when Messaging's rules change: the gate doesn't.
LONG = [
    (ONE, "one message, 3 claims, 2 refusals", CLAIMS3),
    (ONE, "one message, 2 claims, 3 refusals", ONE3),
    (TWO, "two nodes full, 2 claims, 3 refusals", TWO_FULL),
    (TWO, "three messages, 2 claims, 2 refusals", PLACED3),
]
ENDS = {"MSGS": "Set(1, 3)", **{k: PLACED[k] for k in ("MAX_EPOCH", "RETRY_LIMIT", "REFUSAL_LIMIT")}}
ENDS_SMALL = {"MSGS": "Set(1)", "NODES": "Set(1, 2)", "ACTORS": "Set(1)", "MAX_EPOCH": "2", "RETRY_LIMIT": "1", "REFUSAL_LIMIT": "2"}


def scenarios():
    def one(model):
        r = subprocess.run(["quint", "test", f"models/{model}", "--max-samples=1", "--verbosity=1"],
                           cwd=ROOT, capture_output=True, text=True, timeout=900)
        log = r.stdout + r.stderr
        if r.returncode:
            sys.exit(f"{model} failed:\n{log[-4000:]}")
        return f"{model}: {re.search(r'(\d+) passing', log).group(1)} scenarios pass"

    for line in in_parallel(one, SCENARIOS, per_item=1):
        print(line, flush=True)


def expect_clean(result):
    if result["stopped"]:
        sys.exit(f"{result['name']}: stopped by the {result['stopped']} after {result['seconds']} s at {result['distinct']} states")
    if not result["finished"]:
        sys.exit(f"{result['name']}: expected no violation: {result}")


def expect_break(result):
    if not result["violated"]:
        sys.exit(f"{result['name']}: expected a violation: {result}")


def races(a):
    def one(race):
        name, init, step, broken, prop = race
        r = tlc.run(f"race {name}", *RACE_FILE, init, step, "safety", a.limit, workers=SMALL_WORKERS)
        tlc.record(a.json, r)
        expect_clean(r)
        clean = f"race {name}: {r['distinct']} distinct states, no violation, {r['seconds']}s"
        r = tlc.run(f"removal in {name}", *RACE_FILE, broken, step, prop, a.limit, workers=SMALL_WORKERS)
        tlc.record(a.json, r)
        expect_break(r)
        return clean, f"removal in {name}: TLC reports a violation of {prop}, {r['seconds']}s"

    for pair in in_parallel(one, RACES):
        for line in pair:
            print(line, flush=True)


def removals(a):
    def one(job):
        model, removal, prop, bounds = job
        r = tlc.run(f"{removal} {prop}", *model, f"init_{removal}", "step", prop, a.limit, bounds=bounds, workers=SMALL_WORKERS)
        tlc.record(a.json, r)
        expect_break(r)
        return f"{model[1]} {removal}: TLC reports a violation of {prop}, {r['distinct']} states, {r['seconds']}s"

    for line in in_parallel(one, REMOVALS):
        print(line, flush=True)


def exhaustive(a, runs):
    def one(job):
        model, name, bounds = job
        limit = max(a.limit, THREE_MESSAGES_LIMIT) if bounds is PLACED3 else a.limit
        r = tlc.run(f"{model[1]} {name}", *model, "init", "step", "safety", limit, bounds=bounds, workers=all_cores())
        tlc.record(a.json, r)
        expect_clean(r)
        return f"{model[1]} {name}: {r['distinct']} distinct states, depth {r['depth']}, no violation, {r['seconds']}s"

    for line in in_parallel(one, runs):
        print(line, flush=True)


def every_send_ends(a):
    r = tlc.run("every send ends", *TWO, "init", "step", None, a.limit, bounds=ENDS, temporal="everySendEnds", workers=SMALL_WORKERS)
    tlc.record(a.json, r)
    expect_clean(r)
    print(f"everySendEnds with two messages: {r['distinct']} distinct states, holds, {r['seconds']}s", flush=True)
    r = tlc.run("every send ends removed", *TWO, "init_STOP_KEEPS_SENDS", "step", None, a.limit, bounds=ENDS_SMALL, temporal="everySendEnds", workers=SMALL_WORKERS)
    tlc.record(a.json, r)
    expect_break(r)
    print(f"everySendEnds with STOP_KEEPS_SENDS: TLC reports a violation, {r['seconds']}s", flush=True)


def reach(a):
    r = tlc.run("model 1 two messages", *ONE, "init", "step", "safety", a.limit, bounds=BOTH)
    tlc.record(a.json, r)
    if r["violated"]:
        sys.exit(f"two messages: violation: {r}")
    state = "finished" if r["finished"] else f"stopped by the {r['stopped']}"
    print(f"model 1 two messages: {r['distinct']} distinct states, no violation, {state}, {r['seconds']}s", flush=True)


def ownership(a):
    """TLC cannot finish ownership.qnt, so this reports how far it got, as the earlier layers did."""
    # A time limit makes this search's reach depend on the cores it gets, so it takes all of them.
    r = tlc.run("ownership with give-up", "ownership.qnt", "ownership", "readyInit", "stepWithGiveUp", "safety", a.ownership_limit,
                bounds={"MAX_EPOCH": "2"})
    tlc.record(a.json, r)
    if r["violated"]:
        sys.exit(f"ownership with give-up: violation: {r}")
    state = "finished" if r["finished"] else f"stopped by the {r['stopped']}"
    print(f"ownership with evict and giveUp: {r['distinct']} distinct states, no violation, {state}, {r['seconds']}s", flush=True)
    def search(seed):
        q = subprocess.run(["quint", "run", "models/ownership.qnt", "--step=simulationStepWithGiveUp", "--invariant=safety",
                            "--max-samples=20000", "--max-steps=80", f"--seed={seed}", "--backend=rust", "--n-threads=2", "--verbosity=0"],
                           cwd=ROOT, capture_output=True, text=True, timeout=1200)
        if q.returncode:
            sys.exit(f"ownership random search, seed {seed}:\n{(q.stdout + q.stderr)[-3000:]}")

    in_parallel(search, (51, 52, 53, 54), per_item=1)
    print("ownership with evict and giveUp: no violation in 4 seeds of 20,000 traces of 80 steps", flush=True)

    # A claim from Messaging's lookup (claimFromLookup) starts only where no record exists, so these run from init, not
    # readyInit. TLC must reach the step, and the switch that drops its write's condition must break safety, or the
    # rule is not what keeps the search above green.
    for name, step, invariant in (("claim from a lookup is reached", "stepWithGiveUp", "noClaimFromLookup"),
                                  ("claim from a lookup without its condition", "unconditionalLookupStep", "safety")):
        r = tlc.run(f"ownership {name}", "ownership.qnt", "ownership", "init", step, invariant, a.ownership_limit,
                    bounds={"MAX_EPOCH": "2"})
        tlc.record(a.json, r)
        expect_break(r)
        print(f"ownership {name}: TLC reports a violation of {invariant}, {r['seconds']}s", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--only", choices=["scenarios", "races", "removals", "exhaustive", "long", "ends", "reach", "ownership"])
    p.add_argument("--no-tlc", action="store_true", help="scenarios only")
    p.add_argument("--limit", type=int, default=1200, help="seconds allowed for one TLC run")
    p.add_argument("--ownership-limit", type=int, default=300, help="seconds of TLC on ownership.qnt")
    p.add_argument("--json", type=Path, help="append each TLC result to this file")
    a = p.parse_args()
    if a.only in (None, "scenarios"):
        scenarios()
    if a.no_tlc:
        return
    parts = [(part, run) for part, run in (("races", lambda: races(a)), ("removals", lambda: removals(a)),
                                           ("exhaustive", lambda: exhaustive(a, EXHAUSTIVE)), ("ends", lambda: every_send_ends(a)))
             if a.only in (None, part)]
    in_parallel(lambda part: part[1](), parts)
    if a.only in (None, "ownership"):
        ownership(a)
    if a.only == "long":
        exhaustive(a, LONG)
    if a.only == "reach":
        reach(a)


if __name__ == "__main__":
    main()
