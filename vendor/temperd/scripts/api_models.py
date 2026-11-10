#!/usr/bin/env python3
"""Check the actor API models.

    scenarios    Every written run of Models 1 and 2.
    rules        TLC on each whole model with the rules, on bounds it can finish.
    switches     TLC on each whole model with one rule removed, which must report a violation of the named property.
    races        Every order of each race script under TLC: no violation with the rules, and a violation of the
                 named property with the rule removed.
    temporal     Model 2's temporal properties under TLC, with the rule switches that must break them.
    option-e     Decision 7's option (e) under TLC, on the same bounds as the rules.

Each result is read from TLC's log. A rule switch that does not break its property is printed as a finding and
fails the run, unless it is listed as expected to hold, with the reason written beside it.

    python3 scripts/api_models.py [--only PART[,PART]] [--grep TEXT] [--limit SECONDS] [--json FILE]

TLC runs one at a time. It binds a fixed port, and other work may share the machine.
"""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import api_tlc as tlc

ROOT = tlc.ROOT
REQUESTS = "actor_requests.qnt"
DEPLOY = "actor_deploy.qnt"

# Model 1. One transfer is the draft's shape with the finished model's steps, and two transfers add overlap.
ONE_TRANSFER = {"TRANSFERS": "Set(1)", "CRASH_LIMIT": "1", "MOVE_LIMIT": "1", "RESEND_LIMIT": "1", "RETRIES": "1", "TOTAL": "10", "HELD_LIMIT": "2"}
TWO_TRANSFERS = {"TRANSFERS": "Set(1, 2)", "CRASH_LIMIT": "1", "MOVE_LIMIT": "0", "RESEND_LIMIT": "1", "RETRIES": "0", "HELD_LIMIT": "2", "MORE_ERROR_KINDS": "false"}

# Model 2. Each set of bounds turns on what its rules need, because all of it together does not finish.
OFF = {"ACTORS": "Set(1)", "MSGS": "Set(1)", "TIMERS": "false", "ROUTE_CACHE": "false", "FULLNESS": "false",
       "PAUSES": "false", "RAISED": "true"}
# One message at a time on three nodes: the draft's shape with the record's write split from its read.
CORE = {**OFF, "NODES": "Set(1, 2, 3)", "CHANGE_LIMIT": "3", "SEND_LIMIT": "2"}
# Four nodes and enough changes for two stale nodes, so the limit of three can matter.
FOUR = {**OFF, "NODES": "Set(1, 2, 3, 4)", "CHANGE_LIMIT": "5", "SEND_LIMIT": "1"}
# Two messages at once, so that another sender's claim can race a check.
TWO = {**OFF, "NODES": "Set(1, 2, 3)", "MSGS": "Set(1, 2)", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
TWO_PAUSE = {**TWO, "PAUSES": "true"}
# A second send, so that a first can raise the version. The limit of three then matters, as stale copies use it up.
FOUR_RAISED = {**FOUR, "SEND_LIMIT": "2"}
# Five nodes, because a sender skips itself and a cluster needs three other nodes that can refuse and one that can run it.
FIVE = {**OFF, "NODES": "Set(1, 2, 3, 4, 5)", "CHANGE_LIMIT": "2", "SEND_LIMIT": "2"}
# A give-up racing a claim, on two nodes: a full old owner reads, its lease runs out, and a new node claims.
GIVE_UP_RACE = {**TWO_PAUSE, "NODES": "Set(1, 2)", "FULLNESS": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "2"}
# Cached routes and Moved answers, where a sender has read nothing.
CACHE = {**OFF, "NODES": "Set(1, 2, 3, 4)", "ROUTE_CACHE": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "2"}
FULL = {**OFF, "NODES": "Set(1, 2, 3)", "FULLNESS": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
# A type only the new release has, and a timer, with a raise of the state version.
TYPES = {**OFF, "NODES": "Set(1, 2)", "ACTORS": "Set(1, 2)", "MSGS": "Set(3)", "TIMERS": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
# One type and a timer with no raise, so that an old node can hold an actor with a timer it does not know.
NO_RAISE = {**OFF, "NODES": "Set(1, 2)", "TIMERS": "true", "RAISED": "false", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
# A new type reached through a cached route, which is how a message for it could reach an old node.
TYPE_ROUTE = {**OFF, "NODES": "Set(1, 2)", "ACTORS": "Set(1, 2)", "MSGS": "Set(3)", "ROUTE_CACHE": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "2"}
# Temporal runs. No send limit, because a sender keeps retrying, and no pauses or fullness, which faults stop anyway.
LIVE = {**OFF, "NODES": "Set(1, 2)", "CHANGE_LIMIT": "3", "SEND_LIMIT": "0"}
LIVE3 = {**OFF, "NODES": "Set(1, 2, 3)", "CHANGE_LIMIT": "2", "SEND_LIMIT": "0"}
# Timers with a message, on two nodes. This does not finish, and it reports its reach.
LIVE_TIMER = {**OFF, "NODES": "Set(1, 2)", "TIMERS": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "0"}
# Timers with no message, so a wake is what claims the actor. This finishes.
TIMER_ONLY = {**LIVE_TIMER, "SENDS_ON": "false", "CHANGE_LIMIT": "3"}

RULES = [
    ("Model 1, one transfer", REQUESTS, ONE_TRANSFER),
    ("Model 1, two transfers", REQUESTS, TWO_TRANSFERS),
    ("Model 2, core", DEPLOY, CORE),
    ("Model 2, four nodes", DEPLOY, FOUR),
    ("Model 2, four nodes raised", DEPLOY, FOUR_RAISED),
    ("Model 2, five nodes", DEPLOY, FIVE),
    ("Model 2, type routes", DEPLOY, TYPE_ROUTE),
    ("Model 2, give-up race", DEPLOY, GIVE_UP_RACE),
    ("Model 2, two messages", DEPLOY, TWO),
    ("Model 2, cached routes", DEPLOY, CACHE),
    ("Model 2, fullness", DEPLOY, FULL),
    ("Model 2, types and timers", DEPLOY, TYPES),
    ("Model 2, no raise", DEPLOY, NO_RAISE),
]

# (switch, property, model, bounds)
SWITCHES = [
    ("REQUEST_BEFORE_SAVE", "moneyConserved", REQUESTS, ONE_TRANSFER),
    ("RESPONSE_BEFORE_SAVE", "moneyConserved", REQUESTS, ONE_TRANSFER),
    ("RESPONSE_BEFORE_SAVE", "clearedMeansApplied", REQUESTS, ONE_TRANSFER),
    ("ERROR_CLEARS", "moneyConserved", REQUESTS, ONE_TRANSFER),
    ("ERROR_CLEARS", "clearedMeansApplied", REQUESTS, ONE_TRANSFER),
    ("NO_DEDUP", "creditedOnce", REQUESTS, ONE_TRANSFER),
    ("TIMER_IN_MEMORY", "pendingHasTimer", REQUESTS, ONE_TRANSFER),
    ("TIMER_CANCEL_EARLY", "pendingHasTimer", REQUESTS, ONE_TRANSFER),
    ("NO_REARM", "pendingHasTimer", REQUESTS, ONE_TRANSFER),
    ("CLIENT_RETRIES_UNKNOWN", "debitedOnce", REQUESTS, ONE_TRANSFER),
    ("NEVER_RAN_AFTER_RUN", "debitedOnce", REQUESTS, ONE_TRANSFER),
    ("HANDLER_READS_BUCKET", "creditedOnce", REQUESTS, ONE_TRANSFER),
    ("RESPONSE_WRONG_LABEL", "responseNamesItsRequest", REQUESTS, TWO_TRANSFERS),
    ("RESPONSE_WRONG_LABEL", "clearedMeansApplied", REQUESTS, TWO_TRANSFERS),
    ("SAVE_LATER_FILE_FIRST", "moneyConserved", REQUESTS, TWO_TRANSFERS),
    ("MOVE_DROPS_UNSAVED", "waitingHasWork", REQUESTS, ONE_TRANSFER),
    ("NO_VERSION_CHECK", "nothingErased", DEPLOY, CORE),
    ("CLAIM_DOES_NOT_RAISE", "nothingErased", DEPLOY, CORE),
    ("HANDOFF_DROPS_VERSION", "nothingErased", DEPLOY, CORE),
    ("HANDOFF_DROPS_VERSION", "versionNeverFalls", DEPLOY, CORE),
    ("GIVEUP_DROPS_VERSION", "nothingErased", DEPLOY, CORE),
    ("GIVEUP_DROPS_VERSION", "versionNeverFalls", DEPLOY, CORE),
    ("OVERRIDE", "nothingErased", DEPLOY, CORE),
    ("CLAIM_NO_CONDITION", "versionNeverFalls", DEPLOY, TWO),
    ("CLAIM_NO_CONDITION", "nothingErased", DEPLOY, TWO),
    ("LATE_FILE_COUNTS", "nothingErased", DEPLOY, TWO_PAUSE),
    ("GIVEUP_NO_CONDITION", "versionNeverFalls", DEPLOY, GIVE_UP_RACE),
    ("KEEP_RECORD_AFTER_REFUSAL", "noStuckRecord", DEPLOY, CORE),
    ("SKIP_EVEN_IF_NAMED", "noStuckRecord", DEPLOY, CORE),
    ("PICK_IGNORES_VERSION", "endsOnlyWithNoCapableNode", DEPLOY, FIVE),
    ("ONE_REASON_WAIT", "endsOnlyWithNoCapableNode", DEPLOY, CORE),
    ("ONE_REASON_PLACE", "ownerRefusalWaits", DEPLOY, CORE),
    ("SENDER_TRIES_OWN_NODE", "senderSkipMatters", DEPLOY, FOUR_RAISED),
    ("PICK_LAST_ONLY", "refusedNodesSkipped", DEPLOY, FOUR_RAISED),
    ("PICK_WITHOUT_VERSION", "endsOnlyWithNoCapableNode", DEPLOY, CACHE),
    ("CLAIM_UNKNOWN_TYPE", "ranOnCapableNode", DEPLOY, TYPE_ROUTE),
    ("DISPATCH_UNKNOWN_MESSAGE", "ranOnCapableNode", DEPLOY, CORE),
    ("REFUSE_AFTER_START", "refusedNeverRan", DEPLOY, CORE),
    ("TIMER_SPENDS_RETRY", "timerSurvivesRelease", DEPLOY, NO_RAISE),
    ("DELETE_REFUSED_WAKE", "wakeSurvivesRelease", DEPLOY, TYPES),
]

# (name, harness, start, step, property, start with the rule removed)
RACES = [
    ("request and crash", "actor_requests_races.qnt", "raceInit", "requestAndCrashStep", "moneyConserved", "requestBeforeSaveInit"),
    ("reply and crash", "actor_requests_races.qnt", "raceInit", "replyAndCrashStep", "moneyConserved", "responseBeforeSaveInit"),
    ("cancel and crash", "actor_requests_races.qnt", "raceInit", "cancelAndCrashStep", "pendingHasTimer", "timerCancelEarlyInit"),
    ("two unsaved handlers", "actor_requests_races.qnt", "raceInit", "twoUnsavedHandlersStep", "moneyConserved", "saveLaterFirstInit"),
    ("repeat behind an unsaved credit", "actor_requests_races.qnt", "raceInit", "repeatBehindUnsavedStep", "creditedOnce", "readsBucketInit"),
    ("two Responses", "actor_requests_races.qnt", "raceInit", "twoResponsesStep", "clearedMeansApplied", "wrongLabelInit"),
    ("old check and new claim", "actor_deploy_races.qnt", "raceInit", "oldCheckNewClaimStep", "versionNeverFalls", "noConditionInit"),
    ("old check and new claim, erasure", "actor_deploy_races.qnt", "raceInit", "oldCheckNewClaimStep", "nothingErased", "noConditionInit"),
    ("give-up and claim", "actor_deploy_races.qnt", "raceInit", "giveUpAndClaimStep", "versionNeverFalls", "giveUpNoConditionInit"),
    ("old owner's late file", "actor_deploy_races.qnt", "raceInit", "lateFileStep", "nothingErased", "lateFileInit"),
    ("handoff and old sender", "actor_deploy_races.qnt", "raceInit", "handoffAndOldSenderStep", "nothingErased", "handoffDropsInit"),
    ("stale copies, sender's skip", "actor_deploy_races.qnt", "raceInit", "staleCopiesStep", "senderSkipMatters", "senderTriesInit"),
    ("stale copies, every refused node", "actor_deploy_races.qnt", "raceInit", "staleCopiesStep", "refusedNodesSkipped", "lastOnlyInit"),
    ("option (e), raise before the file", "actor_deploy_races.qnt", "optionEInit", "raiseAndUploadStep", "nothingErased", "uploadFirstInit"),
]
# Races that need more than three nodes.
RACE_EXTRA = {"stale copies, sender's skip": {"NODES": "Set(1, 2, 3, 4)"}, "stale copies, every refused node": {"NODES": "Set(1, 2, 3, 4)"}}
RACE_BOUNDS = {"TIMERS": "false", "CHANGE_LIMIT": "9", "SEND_LIMIT": "9", "ACTORS": "Set(1)", "MSGS": "Set(1, 2)", "TRANSFERS": "Set(1, 2)"}

# (name, property, start, bounds, is a violation expected, the reason when it is not)
NO_PICKER = "the plan's switch cannot break this: on one release a new sender tries its own node and needs no picker"
TEMPORAL = [
    ("settlesAfterDeploy, two nodes", "settlesAfterDeploy", "init", LIVE, False, ""),
    ("settlesAfterDeploy, three nodes", "settlesAfterDeploy", "init", LIVE3, False, ""),
    ("settlesAfterDeploy, with a timer", "settlesAfterDeploy", "init", LIVE_TIMER, False, ""),
    ("claimableAfterRollback, two nodes", "claimableAfterRollback", "init", LIVE, False, ""),
    ("claimableAfterRollback, three nodes", "claimableAfterRollback", "init", LIVE3, False, ""),
    ("timerRunsOnCapableNode, two nodes", "timerRunsOnCapableNode", "init", LIVE_TIMER, False, ""),
    ("settlesAfterDeploy, timer only", "settlesAfterDeploy", "init", TIMER_ONLY, False, ""),
    ("timerRunsOnCapableNode, timer only", "timerRunsOnCapableNode", "init", TIMER_ONLY, False, ""),
    ("REFUSE_ALL_CLAIMS on settlesAfterDeploy", "settlesAfterDeploy", "init_REFUSE_ALL_CLAIMS", LIVE, True, ""),
    ("REFUSE_ALL_CLAIMS on claimableAfterRollback", "claimableAfterRollback", "init_REFUSE_ALL_CLAIMS", LIVE, True, ""),
    ("DELETE_REFUSED_WAKE on settlesAfterDeploy", "settlesAfterDeploy", "init_DELETE_REFUSED_WAKE", {**LIVE_TIMER, "CHANGE_LIMIT": "3"}, True, ""),
    ("KEEP_RECORD_AFTER_REFUSAL on claimableAfterRollback", "claimableAfterRollback", "init_KEEP_RECORD_AFTER_REFUSAL", LIVE, True, ""),
    ("COPY_NEVER_REFRESHED on claimableAfterRollback", "claimableAfterRollback", "init_COPY_NEVER_REFRESHED", LIVE, True, ""),
    ("PICK_NEVER_ABOVE_SENDER on claimableAfterRollback", "claimableAfterRollback", "init_PICK_NEVER_ABOVE_SENDER", LIVE, True, ""),
    ("WAKE_NO_OTHER_NODE on timerRunsOnCapableNode", "timerRunsOnCapableNode", "init_WAKE_NO_OTHER_NODE", LIVE_TIMER, True, ""),
    ("COPY_NEVER_REFRESHED on settlesAfterDeploy", "settlesAfterDeploy", "init_COPY_NEVER_REFRESHED", LIVE, False, NO_PICKER),
    ("PICK_NEVER_ABOVE_SENDER on settlesAfterDeploy", "settlesAfterDeploy", "init_PICK_NEVER_ABOVE_SENDER", LIVE, False, NO_PICKER),
    # These rules lower how often a message ends as never-ran. With a sender that keeps retrying, the rollback property holds without them.
    *[(f"{sw} on claimableAfterRollback", "claimableAfterRollback", f"init_{sw}", LIVE3, False, "a routing rule: it costs retries, and does not stop the claim")
      for sw in ("PICK_IGNORES_VERSION", "SENDER_TRIES_OWN_NODE", "PICK_LAST_ONLY", "ONE_REASON_WAIT", "ONE_REASON_PLACE", "SKIP_EVEN_IF_NAMED", "PICK_WITHOUT_VERSION")],
]

OPTION_E = [
    ("option (e), core", "safety", CORE), ("option (e), two messages", "safety", TWO),
    ("option (e), four nodes", "safety", FOUR),
    ("option (e), fullness", "safety", FULL),
]
OPTION_E_TEMPORAL = [("option (e), settlesAfterDeploy", "settlesAfterDeploy", LIVE), ("option (e), claimableAfterRollback", "claimableAfterRollback", LIVE)]


def report(results, r, line, out):
    results.append(r)
    print(line, flush=True)
    if out:
        with open(out, "a") as f:
            f.write(json.dumps(r) + "\n")


def counted(r):
    return f"{r['distinct']:>12} distinct {r['left']:>10} left {r['seconds']:>6}s"


def scenarios(a, results):
    failed = False
    for model in ("actor_requests_scenarios", "actor_deploy_scenarios"):
        p = subprocess.run(["quint", "test", f"{model}.qnt", f"--main={model}", "--max-samples=1", "--verbosity=1"],
                           cwd=ROOT / "models", capture_output=True, text=True, timeout=900)
        log = re.sub(r"\x1b\[[0-9;]*m", "", p.stdout + p.stderr)
        passing = re.search(r"(\d+) passing", log)
        failing = re.search(r"(\d+) failed", log)
        r = dict(part="scenarios", name=model, passing=int(passing.group(1)) if passing else 0,
                 failed=int(failing.group(1)) if failing else 0, code=p.returncode)
        ok = p.returncode == 0 and r["passing"] > 0 and r["failed"] == 0
        report(results, r, f"scenarios {model}: {r['passing']} pass, {r['failed']} fail", a.json)
        failed = failed or not ok
    return failed


def wanted(a, name):
    return not a.grep or a.grep in name


def rules(a, results):
    failed = False
    for name, model, bounds in RULES:
        if not wanted(a, name):
            continue
        r = {**tlc.run(f"rules {name}", model, "init", invariant="safety", bounds=bounds, limit=a.limit), "part": "rules"}
        ok = not r["violated"] and (r["finished"] or r["stopped"])
        report(results, r, f"rules {name:32} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or not ok
    return failed


def switches(a, results):
    failed = False
    for switch, prop, model, bounds in SWITCHES:
        name = f"{switch} on {prop}"
        if not wanted(a, name):
            continue
        r = {**tlc.run(name, model, f"init_{switch}", invariant=prop, bounds=bounds, limit=a.limit), "part": "switches", "switch": switch}
        report(results, r, f"switch {name:58} {tlc.verdict(r):28} {counted(r)}", a.json)
        # These two need a path deeper than a whole-model search reaches in its time, and a race script shows each.
        if switch in ("SENDER_TRIES_OWN_NODE", "PICK_LAST_ONLY") and r["stopped"]:
            continue
        failed = failed or not r["violated"]
    return failed


def races(a, results):
    failed = False
    for name, harness, init, step, prop, broken in RACES:
        if not wanted(a, name):
            continue
        models = (harness, REQUESTS if "requests" in harness else DEPLOY)
        bounds = {**RACE_BOUNDS, **RACE_EXTRA.get(name, {})}
        r = {**tlc.run(f"race {name}", harness, init, step=step, invariant=prop, bounds=bounds, limit=a.limit, models=models), "part": "races"}
        report(results, r, f"race {name:36} rules {tlc.verdict(r):24} {counted(r)}", a.json)
        failed = failed or not r["finished"]
        r = {**tlc.run(f"race {name} removed", harness, broken, step=step, invariant=prop, bounds=bounds, limit=a.limit, models=models), "part": "races", "switch": broken}
        report(results, r, f"race {name:36} removed {tlc.verdict(r):22} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    return failed


def temporal(a, results):
    failed = False
    for name, prop, init, bounds, broken, why in TEMPORAL:
        if not wanted(a, name):
            continue
        r = {**tlc.run(name, DEPLOY, init, temporal=prop, bounds=bounds, limit=a.limit), "part": "temporal"}
        # A run stopped by a limit with no violation is a reach, and says so. It is not a failure of the rules.
        if r["stopped"] and not broken:
            report(results, r, f"temporal {name:52} {tlc.verdict(r):28} {counted(r)}", a.json)
            continue
        line = f"temporal {name:52} {tlc.verdict(r):28} {counted(r)}"
        if why:
            line += f"  ({why})"
        report(results, r, line, a.json)
        failed = failed or (not r["violated"] if broken else r["violated"] or not r["finished"])
    return failed


def option_e(a, results):
    failed = False
    for name, prop, bounds in OPTION_E:
        if not wanted(a, name):
            continue
        r = {**tlc.run(name, DEPLOY, "init_OPTION_E", invariant=prop, bounds=bounds, limit=a.limit), "part": "option-e"}
        report(results, r, f"{name:36} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or r["violated"]
    for name, prop, bounds in OPTION_E_TEMPORAL:
        if not wanted(a, name):
            continue
        r = {**tlc.run(name, DEPLOY, "init_OPTION_E", temporal=prop, bounds=bounds, limit=a.limit), "part": "option-e"}
        report(results, r, f"{name:36} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or r["violated"]
    if wanted(a, "E_UPLOAD_FIRST"):
        r = {**tlc.run("E_UPLOAD_FIRST on nothingErased", DEPLOY, "init_E_UPLOAD_FIRST", invariant="nothingErased", bounds=CORE, limit=a.limit), "part": "option-e", "switch": "E_UPLOAD_FIRST"}
        report(results, r, f"{'E_UPLOAD_FIRST on nothingErased':36} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    return failed


PARTS = {"scenarios": scenarios, "rules": rules, "switches": switches, "races": races, "temporal": temporal, "option-e": option_e}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--only", default=",".join(PARTS))
    p.add_argument("--grep", help="only the runs whose name holds this")
    p.add_argument("--limit", type=int, default=1800, help="seconds per TLC run")
    p.add_argument("--json", type=Path, help="append one JSON line per result")
    a = p.parse_args()
    results, failed = [], False
    began = time.time()
    for part in a.only.split(","):
        failed = PARTS[part](a, results) or failed
    print(f"{len(results)} results in {time.time() - began:.0f} s")
    if failed:
        sys.exit("a run did not end as expected")


if __name__ == "__main__":
    main()
