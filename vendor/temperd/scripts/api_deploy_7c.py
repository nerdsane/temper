#!/usr/bin/env python3
"""Check Model 2 with decision 7(c): no version anywhere, and the rules that are left.

    scenarios   Every written run of the model.
    witnesses   Each path the model should reach, under TLC: a run must report the witness violated.
    rules       TLC on the whole model under the rules, on bounds each rule needs.
    switches    TLC with one rule removed, which must break its property. One that does not is printed as NO EFFECT, with
                its bounds: that is a finding about the bounds or the rule, and it does not fail the run if it is listed.
    races       Every order of each race script: clean under the rules, and a violation with the rule removed.
    temporal    The temporal properties, and the switches that must break them.
    risk        RULE_BROKEN, which has to erase: the risk 7(c) accepts.

    python3 scripts/api_deploy_7c.py [--only PART[,PART]] [--grep TEXT] [--limit SECONDS] [--json FILE]

TLC binds a fixed port, 8822, for one user per machine. Each run waits for it to be free.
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
MODEL = "actor_deploy_7c.qnt"
RACES_MODEL = "actor_deploy_7c_races.qnt"
PORT = 8822

OFF = {"ACTORS": "Set(1)", "MSGS": "Set(1)", "TIMERS": "false", "ROUTE_CACHE": "false", "FULLNESS": "false", "PAUSES": "false"}
# The type both releases have: one message at a time on three nodes.
CORE = {**OFF, "NODES": "Set(1, 2, 3)", "CHANGE_LIMIT": "3", "SEND_LIMIT": "2"}
FOUR = {**OFF, "NODES": "Set(1, 2, 3, 4)", "CHANGE_LIMIT": "4", "SEND_LIMIT": "1"}
# Two messages at once, so that another sender's claim can race a check.
TWO = {**OFF, "NODES": "Set(1, 2, 3)", "MSGS": "Set(1, 2)", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
TWO_PAUSE = {**TWO, "PAUSES": "true"}
# Cached routes and Moved answers.
CACHE = {**OFF, "NODES": "Set(1, 2, 3)", "ROUTE_CACHE": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "2"}
FULL = {**OFF, "NODES": "Set(1, 2, 3)", "FULLNESS": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
# The new type alone. This is where a give-up and the picker's filter have work left with no version.
NEW_TYPE = {**OFF, "NODES": "Set(1, 2, 3)", "ACTORS": "Set(2)", "MSGS": "Set(3)", "CHANGE_LIMIT": "3", "SEND_LIMIT": "2"}
NEW_TYPE_ROUTE = {**NEW_TYPE, "ROUTE_CACHE": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
NEW_TYPE_FULL = {**NEW_TYPE, "FULLNESS": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
NEW_TYPE_FOUR = {**NEW_TYPE, "NODES": "Set(1, 2, 3, 4)", "ROUTE_CACHE": "true", "CHANGE_LIMIT": "5", "SEND_LIMIT": "1"}
# A new sender with a cached route to an old node and two more old nodes: what the picker's filter is for, once a sender can run its
# own type. A full sender does not show this, because `endsOnlyWithNoCapableNode` leaves out a send refused for room.
NEW_TYPE_ONE_NEW = {**NEW_TYPE, "NODES": "Set(1, 2, 3, 4)", "ROUTE_CACHE": "true", "CHANGE_LIMIT": "1", "SEND_LIMIT": "1"}
# Two new nodes, both full, so the picker finds capable nodes and no room.
NEW_TYPE_BOTH_FULL = {**NEW_TYPE, "NODES": "Set(1, 2)", "FULLNESS": "true", "CHANGE_LIMIT": "4", "SEND_LIMIT": "1"}
# A sender's own lease runs out, so the only new node cannot run it either.
NEW_TYPE_LAPSED = {**NEW_TYPE, "NODES": "Set(1, 2)", "FULLNESS": "true", "PAUSES": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
# Both types and a timer on each, on two nodes.
TYPES = {**OFF, "NODES": "Set(1, 2)", "ACTORS": "Set(1, 2)", "MSGS": "Set(3)", "TIMERS": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
# A timer and its wake on the new type, with no message, on three nodes.
WAKES = {**OFF, "NODES": "Set(1, 2, 3)", "ACTORS": "Set(2)", "MSGS": "Set(3)", "TIMERS": "true", "FULLNESS": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}
# One type and a timer, so that an old node can hold an actor with a timer it does not know.
OLD_HOLDS_TIMER = {**OFF, "NODES": "Set(1, 2)", "TIMERS": "true", "CHANGE_LIMIT": "2", "SEND_LIMIT": "1"}
# A wake is the only other writer of a new type's record, so a give-up can only lose to one.
GIVE_UP_RACE = {**NEW_TYPE, "NODES": "Set(1, 2)", "TIMERS": "true", "PAUSES": "true", "CHANGE_LIMIT": "4", "SEND_LIMIT": "2"}
# Temporal runs. No send limit, because a sender keeps retrying.
LIVE = {**OFF, "NODES": "Set(1, 2)", "CHANGE_LIMIT": "3", "SEND_LIMIT": "0"}
LIVE3 = {**OFF, "NODES": "Set(1, 2, 3)", "CHANGE_LIMIT": "2", "SEND_LIMIT": "0"}
LIVE_TYPE = {**LIVE, "ACTORS": "Set(2)", "MSGS": "Set(3)"}
LIVE_TYPE3 = {**LIVE3, "ACTORS": "Set(2)", "MSGS": "Set(3)"}
# The timer is set by a new node's handler, so a message has to run first, and only then can the timer wait or fire.
LIVE_TIMER = {**LIVE_TYPE, "TIMERS": "true", "CHANGE_LIMIT": "2"}
# The same with one send, so that only a wake can bring the timer to a node. A sender that keeps retrying hides what wakes do.
LIVE_TIMER_ONCE = {**LIVE_TIMER, "SEND_LIMIT": "1"}
TIMER_ACTOR1 = {**LIVE, "TIMERS": "true", "SENDS_ON": "false", "CHANGE_LIMIT": "3"}

RULES = [("core", CORE), ("four nodes", FOUR), ("two messages", TWO), ("two messages, pauses", TWO_PAUSE), ("cached routes", CACHE),
         ("fullness", FULL), ("new type", NEW_TYPE), ("new type, cached routes", NEW_TYPE_ROUTE), ("new type, fullness", NEW_TYPE_FULL),
         ("new type, four nodes", NEW_TYPE_FOUR), ("both types and timers", TYPES), ("wakes", WAKES),
         ("an old node holds a new timer", OLD_HOLDS_TIMER), ("give-up race", GIVE_UP_RACE)]

# (switch, property, bounds). Each removes a rule the decision keeps.
SWITCHES = [
    ("KEEP_RECORD_AFTER_REFUSAL", "noStuckRecord", NEW_TYPE),
    ("PICK_IGNORES_TYPE", "endsOnlyWithNoCapableNode", NEW_TYPE_ONE_NEW),
    ("ONE_REASON_WAIT", "endsOnlyWithNoCapableNode", NEW_TYPE_ROUTE),
    ("ONE_REASON_PLACE", "ownerRefusalWaits", CORE),
    ("PICK_LAST_ONLY", "refusedNodesSkipped", NEW_TYPE_FOUR),
    ("CLAIM_UNKNOWN_TYPE", "ranOnCapableNode", NEW_TYPE_ROUTE),
    ("DISPATCH_UNKNOWN_MESSAGE", "ranOnCapableNode", CORE),
    ("REFUSE_AFTER_START", "refusedNeverRan", CORE),
    ("TIMER_SPENDS_RETRY", "timerSurvivesRelease", OLD_HOLDS_TIMER),
    ("DELETE_REFUSED_WAKE", "wakeSurvivesRelease", TYPES),
    ("CLAIM_NO_CONDITION", "writesFollowTheirRead", TWO),
    ("LATE_FILE_COUNTS", "lateFilesDoNotCount", TWO_PAUSE),
    ("GIVEUP_NO_CONDITION", "writesFollowTheirRead", GIVE_UP_RACE),
]

# (name, start, step, property, start with the rule removed, bounds)
RACE_BOUNDS = {"TIMERS": "true", "CHANGE_LIMIT": "9", "SEND_LIMIT": "9", "ACTORS": "Set(1, 2)", "MSGS": "Set(1, 2, 3)"}
RACES = [
    ("two claims", "raceInit", "twoClaimsStep", "writesFollowTheirRead", "noConditionInit", {}),
    ("give-up and a wake's claim", "raceInit", "giveUpAndWakeStep", "writesFollowTheirRead", "giveUpNoConditionInit", {}),
    ("old owner's late file", "raceInit", "lateFileStep", "lateFilesDoNotCount", "lateFileInit", {}),
    ("stale copies, every refused node", "raceInit", "staleCopiesStep", "refusedNodesSkipped", "lastOnlyInit", {"NODES": "Set(1, 2, 3, 4)"}),
]

# (name, property, start, bounds, is a violation expected, the reason when it is not)
NO_PICKER = "with no version, a sender can run whatever it can send, so a retry tries its own node and needs no picker"
TEMPORAL = [
    ("settlesAfterDeploy, two nodes", "settlesAfterDeploy", "init", LIVE, False, ""),
    ("settlesAfterDeploy, three nodes", "settlesAfterDeploy", "init", LIVE3, False, ""),
    ("settlesAfterDeploy, new type", "settlesAfterDeploy", "init", LIVE_TYPE, False, ""),
    ("settlesAfterDeploy, new type, a timer", "settlesAfterDeploy", "init", LIVE_TIMER, False, ""),
    ("settlesAfterDeploy, a timer alone", "settlesAfterDeploy", "init", TIMER_ACTOR1, False, ""),
    ("claimableAfterRollback, new type, two nodes", "claimableAfterRollback", "init", LIVE_TYPE, False, ""),
    ("claimableAfterRollback, new type, three nodes", "claimableAfterRollback", "init", LIVE_TYPE3, False, ""),
    ("timerRunsOnCapableNode, new type", "timerRunsOnCapableNode", "init", LIVE_TIMER, False, ""),
    ("timerRunsOnCapableNode, a wake alone", "timerRunsOnCapableNode", "init", LIVE_TIMER_ONCE, False, ""),
    ("timerRunsOnCapableNode, a timer alone", "timerRunsOnCapableNode", "init", TIMER_ACTOR1, False, ""),
    ("the stated limit: timerRunsWhereverItCould, a timer alone", "timerRunsWhereverItCould", "init", TIMER_ACTOR1, True, ""),
    ("REFUSE_ALL_CLAIMS on settlesAfterDeploy", "settlesAfterDeploy", "init_REFUSE_ALL_CLAIMS", LIVE, True, ""),
    ("KEEP_RECORD_AFTER_REFUSAL on claimableAfterRollback", "claimableAfterRollback", "init_KEEP_RECORD_AFTER_REFUSAL", LIVE_TYPE, True, ""),
    ("COPY_NEVER_REFRESHED on claimableAfterRollback", "claimableAfterRollback", "init_COPY_NEVER_REFRESHED", LIVE_TYPE, False, NO_PICKER),
    ("PICK_NEVER_ABOVE_SENDER on claimableAfterRollback", "claimableAfterRollback", "init_PICK_NEVER_ABOVE_SENDER", LIVE_TYPE, False, NO_PICKER),
    ("WAKE_NO_OTHER_NODE on timerRunsOnCapableNode", "timerRunsOnCapableNode", "init_WAKE_NO_OTHER_NODE", LIVE_TIMER_ONCE, True, ""),
    ("DELETE_REFUSED_WAKE on timerRunsOnCapableNode", "timerRunsOnCapableNode", "init_DELETE_REFUSED_WAKE", LIVE_TIMER_ONCE, True, ""),
    ("WAIT_KEEPS_REFUSED on settlesAfterDeploy", "settlesAfterDeploy", "init_WAIT_KEEPS_REFUSED", LIVE_TYPE, False, "a retry starts a fresh send, so this rule only saves one send's budget"),
]

# (witness, bounds, start)
WITNESSES = [
    ("witnessTypeGaveUp", NEW_TYPE), ("witnessGaveUp", NEW_TYPE), ("witnessWaited", CORE), ("witnessBudgetEnded", CORE),
    ("witnessStaleCopyRefused", NEW_TYPE_ROUTE), ("witnessMovesAtLimit", TWO), ("witnessClaimLost", TWO),
    ("witnessGiveUpLost", GIVE_UP_RACE), ("witnessLateFile", TWO_PAUSE), ("witnessZombieRan", TWO_PAUSE), ("witnessRoomWait", FULL),
    ("witnessWakeRefused", WAKES), ("witnessWakeTriedAnother", WAKES), ("witnessPostponed", OLD_HOLDS_TIMER),
    ("witnessTimerRanAfterRefusal", WAKES), ("witnessNoCapableEnded", NEW_TYPE_FULL), ("witnessNoCapableWaited", NEW_TYPE_FULL),
    ("witnessShowedNoRoom", NEW_TYPE_BOTH_FULL), ("witnessAllRefusedRoom", NEW_TYPE_FULL), ("witnessRollbackWakeRefused", WAKES),
    ("witnessOnlyNewNodeDown", NEW_TYPE_LAPSED), ("witnessNewMessageAtLimit", {**FOUR, "ROUTE_CACHE": "true", "CHANGE_LIMIT": "3", "SEND_LIMIT": "1"}),
]


def port_in_use():
    for path in ("/proc/net/tcp", "/proc/net/tcp6"):
        for line in Path(path).read_text().splitlines()[1:]:
            fields = line.split()
            if fields[3] == "0A" and int(fields[1].rsplit(":", 1)[1], 16) == PORT:
                return True
    return False


def wait_for_port():
    waited = 0
    while port_in_use():
        if waited % 120 == 0:
            print(f"port {PORT} is taken, waiting ({waited}s so far)", flush=True)
        time.sleep(10)
        waited += 10


def tlc_run(name, *args, **kwargs):
    """A run that lost the port to someone else says so in its log, and goes again."""
    for attempt in range(4):
        wait_for_port()
        r = tlc.run(name, *args, **kwargs)
        if "EADDRINUSE" in r.get("tail", "") or "address already in use" in r.get("tail", "").lower():
            print(f"{name}: lost the port, attempt {attempt}", flush=True)
            continue
        return r
    return r


def report(r, line, out):
    print(line, flush=True)
    if out:
        with open(out, "a") as f:
            f.write(json.dumps(r) + "\n")


def counted(r):
    return f"{r['distinct']:>12} distinct {r['left']:>10} left {r['seconds']:>6}s depth {r['depth']}"


def scenarios(a):
    p = subprocess.run(["quint", "test", "actor_deploy_7c_scenarios.qnt", "--main=actor_deploy_7c_scenarios", "--max-samples=1", "--verbosity=1"],
                       cwd=ROOT / "models", capture_output=True, text=True, timeout=900)
    log = re.sub(r"\x1b\[[0-9;]*m", "", p.stdout + p.stderr)
    passing = re.search(r"(\d+) passing", log)
    failing = re.search(r"(\d+) failed", log)
    r = dict(part="scenarios", passing=int(passing.group(1)) if passing else 0, failed=int(failing.group(1)) if failing else 0, code=p.returncode)
    report(r, f"scenarios: {r['passing']} pass, {r['failed']} fail", a.json)
    return p.returncode != 0 or r["passing"] == 0 or r["failed"] > 0


def wanted(a, name):
    return not a.grep or a.grep in name


def witnesses(a):
    failed = False
    for name, bounds in WITNESSES:
        if not wanted(a, name):
            continue
        r = {**tlc_run(f"witness {name}", MODEL, "init", invariant=name, bounds=bounds, limit=a.limit), "part": "witnesses"}
        verdict = "reached" if r["violated"] else ("NOT REACHED, search finished" if r["finished"] else tlc.verdict(r))
        report(r, f"witness {name:34} {verdict:30} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    return failed


def rules(a):
    failed = False
    for name, bounds in RULES:
        if not wanted(a, name):
            continue
        r = {**tlc_run(f"rules {name}", MODEL, "init", invariant="safety", bounds=bounds, limit=a.limit), "part": "rules"}
        report(r, f"rules {name:34} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or r["violated"] or not (r["finished"] or r["stopped"])
    return failed


def switches(a):
    failed = False
    for switch, prop, bounds in SWITCHES:
        name = f"{switch} on {prop} {sorted(bounds.items())[0:0]}"
        if not wanted(a, name):
            continue
        r = {**tlc_run(name, MODEL, f"init_{switch}", invariant=prop, bounds=bounds, limit=a.limit), "part": "switches", "switch": switch}
        verdict = "NO EFFECT, search finished" if r["finished"] else tlc.verdict(r)
        report(r, f"switch {switch:28} {prop:30} {verdict:28} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    return failed


def races(a):
    failed = False
    for name, init, step, prop, broken, extra in RACES:
        if not wanted(a, name):
            continue
        bounds = {**RACE_BOUNDS, **extra}
        models = (RACES_MODEL, MODEL)
        r = {**tlc_run(f"race {name}", RACES_MODEL, init, step=step, invariant=prop, bounds=bounds, limit=a.limit, models=models), "part": "races"}
        report(r, f"race {name:36} rules   {tlc.verdict(r):24} {counted(r)}", a.json)
        failed = failed or not r["finished"]
        r = {**tlc_run(f"race {name} removed", RACES_MODEL, broken, step=step, invariant=prop, bounds=bounds, limit=a.limit, models=models), "part": "races", "switch": broken}
        report(r, f"race {name:36} removed {tlc.verdict(r):24} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    return failed


def temporal(a):
    failed = False
    for name, prop, init, bounds, broken, why in TEMPORAL:
        if not wanted(a, name):
            continue
        r = {**tlc_run(name, MODEL, init, temporal=prop, bounds=bounds, limit=a.limit), "part": "temporal"}
        line = f"temporal {name:52} {tlc.verdict(r):28} {counted(r)}"
        if why:
            line += f"  ({why})"
        report(r, line, a.json)
        if r["stopped"] and not broken:
            continue
        failed = failed or (not r["violated"] if broken else r["violated"] or not r["finished"])
    return failed


def risk(a):
    failed = False
    for prop in ("nothingErased", "witnessErasedWithNoRefusal"):
        r = {**tlc_run(f"RULE_BROKEN on {prop}", MODEL, "init_RULE_BROKEN", invariant=prop, bounds=CORE, limit=a.limit), "part": "risk"}
        report(r, f"risk RULE_BROKEN on {prop:30} {tlc.verdict(r):28} {counted(r)}", a.json)
        failed = failed or not r["violated"]
    r = {**tlc_run("rules on nothingErased", MODEL, "init", invariant="nothingErased", bounds=CORE, limit=a.limit), "part": "risk"}
    report(r, f"risk the rule kept on nothingErased {'':16} {tlc.verdict(r):28} {counted(r)}", a.json)
    return failed or not r["finished"]


PARTS = {"scenarios": scenarios, "risk": risk, "witnesses": witnesses, "rules": rules, "switches": switches, "races": races, "temporal": temporal}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--only", default=",".join(PARTS))
    p.add_argument("--grep")
    p.add_argument("--limit", type=int, default=900)
    p.add_argument("--json")
    a = p.parse_args()
    failed = [part for part in a.only.split(",") if PARTS[part](a)]
    print("FAILED: " + ", ".join(failed) if failed else "ok", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
