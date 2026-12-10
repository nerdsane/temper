#!/usr/bin/env python3
"""Check the Rust timers against the timer models, both ways.

Model to Rust: Quint picks schedules from models/timer_firing_mbt.qnt and
models/timer_entries_mbt.qnt, and the real engine follows each one, comparing every settled state.
Rust to model: journals of real runs are replayed through models/timer_firing_observations.qnt and
models/timer_entries_observations.qnt. Each direction has false inputs that must be noticed, or a
passing run says nothing.
"""

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import BINARY, TARGET, Failure, build, dump, natural, run
from gate_jobs import cores, in_parallel
from storage_conformance import Validator, generate, steps_seen
import timers_seeds

# Every model step that must appear across a run's traces, or it did not test that step.
FIRING_STEPS = """init tick send store crash learn startMessage startTimer handlerSet handlerCancel
succeed failRun retryRun""".split()
ENTRY_STEPS = """init claim restore snapshotLand tick setTimer cancelTimer fire reconcile commit rollback
wakeStale capture uploadLand checkStart checkRead checkResponse putLand delLand crash putLost delLost
lateLand lateLost""".split()


def entry(state, field, key):
    for k, v in state["s"][field]["#map"]:
        if int(k["#bigint"]) == key:
            return v
    raise Failure(f"no {field} {key}")


def settled_frame(states, wanted):
    """A state the driver compares, of this step: no forced step comes after it."""
    for state, following in zip(states, states[1:]):
        if state["driver"]["name"] == wanted and not following["driver"]["forced"]:
            return state
    return None


def follow(command, spec, required, args, work):
    traces = generate(spec, args.traces, args.depth, args.seed, work / spec)
    missing = set(required) - steps_seen(traces)
    if missing:
        raise Failure(f"no {spec} trace exercised {sorted(missing)}")
    with cores(1):
        print(run([BINARY, command, *traces], timeout=3000).stdout.strip(), flush=True)
    return traces


def noticed(command, traces, work, controls, label):
    """A false state planted in a good trace has to stop the driver at that field."""
    def one(job):
        i, (step, tamper, expected) = job
        # A false value the trace already holds there is no false state, so that trace is passed over and counted.
        held = 0
        for trace in traces:
            bad = json.loads(trace.read_text())
            frame = settled_frame(bad["states"], step)
            if frame is not None:
                before = json.dumps(frame, sort_keys=True)
                if tamper(frame) and json.dumps(frame, sort_keys=True) != before:
                    break
                held += 1
        else:
            raise Failure(f"nothing tested: no trace has a settled {step} whose {expected} the control changes "
                          f"({held} already held its false value)")
        control = work / f"{label}-control-{i}.itf.json"
        dump(control, bad)
        result = run([BINARY, command, control], check=False, timeout=300)
        if not result.returncode or expected not in result.stderr:
            raise Failure(f"Rust did not notice a false {expected}: {result.stderr[-800:]}")
        return f"false {expected} in {trace.name}, {held} trace(s) passed over for already holding it"

    for line in in_parallel(one, list(enumerate(controls)), per_item=1):
        print(f"  {line}", flush=True)
    print(f"Rust noticed all {len(controls)} false {label} states.", flush=True)


def false_hint(frame):
    frame["s"]["hint"] = {"#bigint": "4"}
    return True


def false_mailbox(frame):
    frame["s"]["mailbox"] = [{"#bigint": "3"}]
    return True


def false_saved(frame):
    rows = frame["s"]["saved"]["rows"]["#map"]
    for _, row in rows:
        if row["gen"]["#bigint"] != "0":
            row["deadline"] = {"#bigint": "9"}
            return True
    return False


def false_stored(frame):
    rows = frame["s"]["stored"]["rows"]["#map"]
    for _, row in rows:
        if row["gen"]["#bigint"] != "0":
            row["retries"] = {"#bigint": "7"}
            return True
    return False


def false_bucket(frame):
    frame["s"]["bucket"] = {"#set": [{"#bigint": "6"}]}
    return True


def false_current(frame):
    latest = max(
        int(k["#bigint"]) for k, v in frame["s"]["store"]["#map"] if v["snap"]
    )
    entry(frame, "store", latest)["table"]["current"] = {"#bigint": "5"}
    return True


def false_timers(frame):
    latest = max(
        int(k["#bigint"]) for k, v in frame["s"]["store"]["#map"] if v["snap"]
    )
    for _, deadline in entry(frame, "store", latest)["table"]["timers"]["#map"]:
        deadline["#bigint"] = "2"
    return True


def follow_models(args, work):
    in_parallel(lambda f: f(args, work), [follow_firing, follow_entries])


def follow_firing(args, work):
    firing = follow("drive-timer-firing", "timer_firing_mbt", FIRING_STEPS, args, work)
    noticed(
        "drive-timer-firing", firing, work,
        [
            ("store", false_hint, "hint"),
            ("send", false_mailbox, "mailbox"),
            ("store", false_saved, "saved rows"),
            ("store", false_stored, "stored rows"),
        ],
        "firing",
    )


def follow_entries(args, work):
    entries = follow("drive-timer-entries", "timer_entries_mbt", ENTRY_STEPS, args, work)
    noticed(
        "drive-timer-entries", entries, work,
        [
            ("putLand", false_bucket, "bucket"),
            ("uploadLand", false_current, "restorable current"),
            ("uploadLand", false_timers, "restorable timers"),
        ],
        "entries",
    )


# ---- Rust to model: journals of real runs, replayed through the models ----

FIRING_DEFAULTS = dict(k=0, d=0, n=0, m=0, clock=0, attempt=0, deadline=0, hint=0)
ENTRY_DEFAULTS = dict(n=0, k=0, d=0, id=0, epoch=0, passed=False, count=0)
# Every kind of fact each model's journals must hold between them.
FIRING_KINDS = {
    "tick", "send", "start_message", "start_timer", "handler_set", "handler_cancel",
    "succeed", "fail", "retry", "store", "learn", "crash",
}
ENTRY_KINDS = {
    "tick", "claim", "restore", "snapshot_land", "upload_land", "set", "cancel", "fire", "commit",
    "capture", "check_start", "check_read", "check_response", "put_land", "del_land", "crash",
}


def literal(value):
    # Only validated integers, booleans and allowlisted words enter Quint source.
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    raise Failure(f"not a value for a fact: {value!r}")


def checked_kind(fact, allowed):
    kind = fact.get("kind")
    if kind not in allowed:
        raise Failure(f"unknown kind in a journal: {fact!r}")
    return kind


def firing_fact(fact):
    values = {**FIRING_DEFAULTS, **fact}
    parts = [f'kind: "{checked_kind(fact, FIRING_KINDS)}"']
    parts += [f"{key}: {literal(values[key])}" for key in FIRING_DEFAULTS]
    rows = ", ".join("(" + ", ".join(literal(v) for v in row) + ")" for row in fact.get("rows", []))
    parts.append(f"rows: Set({rows})")
    return "{ " + ", ".join(parts) + " }"


def entry_fact(fact):
    values = {**ENTRY_DEFAULTS, **fact}
    if fact["kind"] == "tick":
        values["d"] = fact["clock"]
    parts = [f'kind: "{checked_kind(fact, ENTRY_KINDS | {"reconcile", "wake_stale", "late_land", "late_lost", "put_lost", "del_lost", "rollback"})}"']
    parts += [f"{key}: {literal(values[key])}" for key in ENTRY_DEFAULTS]
    timers = ", ".join("(" + ", ".join(literal(v) for v in row) + ")" for row in fact.get("timers", []))
    parts.append(f"timers: Set({timers})")
    return "{ " + ", ".join(parts) + " }"


FIRING = Validator("timer_firing", "timer_firing_observations", "startJournal", "s' = s", firing_fact)
ENTRIES = Validator("timer_entries", "timer_entries_observations", "startJournal", "s' = s", entry_fact)


def capture(command, seed, directory):
    path = directory / f"{seed}.observations.json"
    run([BINARY, command, seed, directory / f"{seed}.schedule.json", path], timeout=300)
    return path, json.loads(path.read_text())


def find(journals, kind, wanted=lambda f: True):
    for _, facts in journals:
        for i, f in enumerate(facts):
            if f["kind"] == kind and wanted(f):
                return facts, i
    raise Failure(f"no journal has a {kind} to tamper with")


def journals_of(command, validator, required, args, work, label):
    runs = work / f"{label}-journals"
    runs.mkdir()
    journals, kinds = [], set()
    for path, facts in in_parallel(lambda seed: capture(command, seed, runs), range(args.journals), per_item=1):
        journals.append((path, facts))
        kinds |= {f["kind"] for f in facts}
    missing = required - kinds
    if missing:
        raise Failure(f"no {label} journal contained {sorted(missing)}")
    validator.all_accepted(work / f"{label}-valid", journals)
    total = sum(len(facts) for _, facts in journals)
    print(f"Quint accepted {len(journals)} {label} journals ({total} observations)", flush=True)
    return journals


def firing_journals(args, work):
    journals = journals_of("capture-timer-firing", FIRING, FIRING_KINDS, args, work, "firing")
    controls = []
    # A timer that fired before its deadline.
    facts, i = find(journals, "start_timer")
    controls.append(("fired-early", facts[:i], {**facts[i], "deadline": facts[i]["deadline"] + 4}))
    # A firing with an attempt its row does not hold.
    controls.append(("wrong-attempt", facts[:i], {**facts[i], "attempt": facts[i]["attempt"] + 1}))
    # A file that holds what no commit saved.
    facts, i = find(journals, "store")
    controls.append(("store-of-another-state", facts[:i], {**facts[i], "rows": [[3, 3, 7, 7]]}))
    # A retry run with no failure before it.
    facts, i = find(journals, "retry")
    fail = next(j for j in range(i, -1, -1) if facts[j]["kind"] == "fail")
    controls.append(("retry-with-no-failure", facts[:fail], {"kind": "retry", "k": facts[i]["k"]}))
    # The next firing goes ahead of the retry run.
    start = next(j for j in range(fail, -1, -1) if facts[j]["kind"] == "start_timer")
    controls.append(("fired-ahead-of-its-retry", facts[: fail + 1], facts[start]))
    # A second message while one runs.
    facts, i = find(journals, "start_message")
    controls.append(("two-at-once", facts[: i + 1], facts[i]))
    # A wrong idea of the earliest deadline.
    facts, i = find(journals, "learn", lambda f: f["hint"] != 0)
    controls.append(("wrong-hint", facts[:i], {**facts[i], "hint": facts[i]["hint"] + 1}))
    FIRING.rejects_at(work / "firing-controls", controls)
    print(f"Quint rejected all {len(controls)} false firing journals.", flush=True)


def entry_journals(args, work):
    journals = journals_of("capture-timer-entries", ENTRIES, ENTRY_KINDS, args, work, "entries")
    controls = []
    # A commit with its entry not in the bucket.
    facts, i = find(journals, "set", lambda f: f["id"] != 0)
    controls.append(("commit-before-its-entry", facts[: i + 1], {"kind": "commit", "n": facts[i]["n"]}))
    # A change that took a name no rule asks for, or named none when one was needed.
    controls.append(("named-no-entry", facts[:i], {**facts[i], "id": 0}))
    # A delete that no passed check allowed.
    facts, i = find(journals, "put_land")
    controls.append(("delete-with-no-check", facts[: i + 1], {"kind": "del_land", "id": facts[i]["id"]}))
    # A restore that came back with what the bucket does not hold.
    facts, i = find(journals, "restore")
    controls.append(("restore-of-another-state", facts[:i], {**facts[i], "timers": [[2, 2]]}))
    # A check that read the wrong owner and passed.
    facts, i = find(journals, "check_read", lambda f: not f["passed"])
    controls.append(("check-passed-after-a-claim", facts[:i], {**facts[i], "passed": True}))
    # A claim that skipped an epoch.
    facts, i = find(journals, "claim")
    controls.append(("claim-skipped-an-epoch", facts[:i], {**facts[i], "epoch": facts[i]["epoch"] + 1}))
    ENTRIES.rejects_at(work / "entries-controls", controls)
    print(f"Quint rejected all {len(controls)} false entries journals.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=TARGET / "timers-conformance")
    p.add_argument("--seed", default=timers_seeds.seed("timers_conformance"))
    p.add_argument("--traces", type=int, default=60)
    p.add_argument("--depth", type=int, default=80)
    p.add_argument("--journals", type=int, default=24)
    p.add_argument("direction", choices=["both", "mbt", "journals"], nargs="?", default="both")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=args.out)).resolve()
    print(f"Artifacts: {work}", flush=True)
    build()
    if args.direction in ("both", "mbt"):
        follow_models(args, work)
    if args.direction in ("both", "journals"):
        in_parallel(lambda f: f(args, work), [firing_journals, entry_journals])


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError) as e:
        sys.exit(str(e))
