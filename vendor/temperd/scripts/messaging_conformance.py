#!/usr/bin/env python3
"""Check the Rust Messaging core against Model 1.

Model to Rust: Quint picks schedules from models/messaging_mbt.qnt, and three real cores follow each
one, comparing every settled state. A false state planted in a good trace has to be noticed, or a
passing run says nothing.

Rust to model: journals of real runs replay through models/messaging_observations.qnt. Written
schedules and seeded walks have to be accepted, and false facts rejected where they appear.
"""

import argparse
from collections import Counter
import json
from pathlib import Path
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import BINARY, Failure, build, dump, run
from gate_jobs import in_parallel
from messaging_controls import spread
from storage_conformance import Validator, fixed_schedules, generate, steps_seen

# Every model step that must appear across a run's traces, or it did not test that step.
MBT_STEPS = """init send sendWithBudget lookup transmit openFail waitLimit backoffEnd arrive arriveFull
arriveHook giveUp giveUpUnknown roomFreed roomOut start finish release replyArrive unknownArrive
refusalArrive dropWire otherClaim evict lapse crash restart fence breakConn setRoom""".split()


def follow_model(args, work):
    traces = []
    for batch in in_parallel(lambda i: generate("messaging_mbt", args.traces, args.depth, spread(args.seed, i), work / f"messaging_mbt-{i}"),
                             range(args.seeds)):
        traces += batch
    written = fixed_schedules("messaging_mbt_scenarios", work)
    traces = [*traces, *written]
    missing = set(MBT_STEPS) - steps_seen(traces)
    if missing:
        raise Failure(f"no messaging_mbt trace exercised {sorted(missing)}")
    print(run([BINARY, "drive-messaging", *traces], timeout=1800).stdout.strip(), flush=True)
    print(f"{len(written)} written schedules among them.", flush=True)
    shown = "giveUp giveUpUnknown roomOut roomFreed dropWire unknownArrive fence breakConn".split()
    random = Counter()
    for trace in traces[: len(traces) - len(written)]:
        states = json.loads(trace.read_text())["states"]
        random.update(state["driver"]["name"] for state in states)
        random["traces reaching a shared open"] += any(shares_an_open(state) for state in states)
    print("Random traces reached: " + ", ".join(f"{name} {random[name]}" for name in [*shown, "traces reaching a shared open"]), flush=True)
    return traces


def entry(mapping, key):
    for k, value in mapping["#map"]:
        if k == {"#bigint": str(key)}:
            return value
    raise Failure(f"no entry {key}")


def message_of(state):
    return int(state["driver"]["m"]["#bigint"])


def send_of(state):
    return entry(state["s"]["sends"], message_of(state))


def settled_frame(states, name, wanted):
    """A state of this step that the driver compares: no forced step comes after it."""
    for state, following in zip(states, states[1:]):
        if state["driver"]["name"] == name and not following["driver"]["forced"] and wanted(state):
            return state
    return None


def rust_notices_false_states(traces, work):
    """A false state planted in a good trace has to stop the driver at that field."""

    def false_route(state):
        state["s"]["route"] = {"#bigint": "2" if state["s"]["route"]["#bigint"] != "2" else "1"}

    def false_stage(state):
        send_of(state)["st"] = "backoff"

    def false_attempts(state):
        send_of(state)["attempt"] = {"#bigint": "5"}

    def false_refusals(state):
        send_of(state)["refusals"] = {"#bigint": "2"}

    def false_outcome(state):
        send_of(state)["outcome"] = "unknown"

    def false_connection(state):
        target = send_of(state)["target"]["#bigint"]
        for key, _ in state["s"]["conn"]["#map"]:
            if key["#bigint"] == target:
                entry_list = state["s"]["conn"]["#map"]
                entry_list[[k for k, _ in entry_list].index(key)][1] = False

    def false_arrivals(state):
        for _, attempt in state["s"]["attempts"]["#map"]:
            if attempt["st"] == "box":
                attempt["st"] = "gone"

    def waiting_on_a_peer(state):
        y = send_of(state)
        return y["st"] == "wait" and y["target"]["#bigint"] != "3"

    def ended_ok(state):
        return send_of(state)["outcome"] == "ok"

    def goes_on(state):
        return send_of(state)["st"] not in ("done", "idle") and send_of(state)["refusals"]["#bigint"] == "1"

    def holds_one(state):
        return any(a["st"] == "box" for _, a in state["s"]["attempts"]["#map"])

    def anything(_):
        return True

    controls = [
        ("lookup", anything, false_route, "route"),
        ("transmit", waiting_on_a_peer, false_stage, "stage"),
        ("transmit", waiting_on_a_peer, false_attempts, "attempts"),
        ("transmit", waiting_on_a_peer, false_connection, "connection"),
        ("refusalArrive", goes_on, false_refusals, "refusals"),
        ("replyArrive", ended_ok, false_outcome, "outcome"),
        ("arrive", holds_one, false_arrivals, "arrivals"),
    ]
    for i, (name, wanted, tamper, expected) in enumerate(controls):
        for trace in traces:
            bad = json.loads(trace.read_text())
            frame = settled_frame(bad["states"], name, wanted)
            if frame is not None:
                break
        else:
            raise Failure(f"no trace has a settled {name} for the false {expected}")
        tamper(frame)
        control = work / f"control-{i}.itf.json"
        dump(control, bad)
        result = run([BINARY, "drive-messaging", control], check=False, timeout=300)
        if not result.returncode or expected not in result.stderr:
            raise Failure(f"Rust did not notice a false {expected}: {result.stderr[-800:]}")
    print(f"Rust noticed all {len(controls)} false model states.", flush=True)
    return len(controls)


def shares_an_open(state):
    first, second = (value for _, value in state["s"]["sends"]["#map"])
    return first["st"] == second["st"] == "open" and first["target"] == second["target"]


def rust_watches_sends_sharing_an_open(traces, work):
    """The model leaves out a failure of an open two sends share, and compares all else about them."""

    def frame_with_both_open():
        for trace in traces:
            bad = json.loads(trace.read_text())
            states = bad["states"]
            for i, (state, following) in enumerate(zip(states, states[1:])):
                if shares_an_open(state) and not following["driver"]["forced"]:
                    return bad, i
        raise Failure("no trace has two sends sharing an open")

    def later_end(m):
        """A frame where this send has ended, after it shared an open."""
        for trace in traces:
            bad = json.loads(trace.read_text())
            states = bad["states"]
            shared = next((i for i, state in enumerate(states) if shares_an_open(state)), None)
            if shared is None:
                continue
            for state, following in zip(states[shared:], states[shared + 1 :]):
                if entry(state["s"]["sends"], m)["st"] == "done" and not following["driver"]["forced"]:
                    return bad, state
        raise Failure(f"no trace has message {m} ending after a shared open")

    count = 0
    for m in (1, 2):
        plants = {
            "stage": lambda y: y.update(st="backoff"),
            "target": lambda y: y.update(target={"#bigint": "1" if y["target"]["#bigint"] != "1" else "2"}),
            "attempts": lambda y: y.update(attempt={"#bigint": "6"}),
            "refusals": lambda y: y.update(refusals={"#bigint": "2" if y["refusals"]["#bigint"] != "2" else "1"}),
            "opens": lambda y: y.update(opens={"#bigint": "1"}),
        }
        for field, tamper in plants.items():
            bad, i = frame_with_both_open()
            tamper(entry(bad["states"][i]["s"]["sends"], m))
            control = work / f"shared-{m}-{field}.itf.json"
            dump(control, bad)
            result = run([BINARY, "drive-messaging", control], check=False, timeout=300)
            if not result.returncode or f"message {m}'s {field}" not in result.stderr:
                raise Failure(f"Rust did not notice a false {field} on message {m} sharing an open: {result.stderr[-800:]}")
            count += 1
        bad, state = later_end(m)
        y = entry(state["s"]["sends"], m)
        y["outcome"] = "unknown" if y["outcome"] != "unknown" else "ok"
        control = work / f"shared-{m}-outcome.itf.json"
        dump(control, bad)
        result = run([BINARY, "drive-messaging", control], check=False, timeout=300)
        if not result.returncode or f"message {m}'s outcome" not in result.stderr:
            raise Failure(f"Rust did not notice a false outcome on message {m} after a shared open: {result.stderr[-800:]}")
        count += 1
    print(f"Rust noticed all {count} false states on sends that shared an open.", flush=True)


# ---- Rust to the model: journals of real runs ----

STRING_FIELDS = ("kind", "st", "why", "outcome")
NUMBER_FIELDS = ("m", "a", "n", "p", "named", "epoch", "to")


def model_fact(event):
    strings = ", ".join(f'{name}: "{event[name]}"' for name in STRING_FIELDS)
    numbers = ", ".join(f"{name}: {event[name]}" for name in NUMBER_FIELDS)
    return f'{{ {strings}, {numbers}, w: {"true" if event["w"] else "false"} }}'


MODEL = Validator("messaging", "messaging_observations", "startJournal", "s' = s", model_fact)


def capture(command, name, runs):
    path = runs / f"{name}.observations.json"
    run([BINARY, command, str(name), runs / f"{name}.schedule.json", path], timeout=300)
    return path, json.loads(path.read_text())["observations"]


# One written schedule for each path a seeded walk reaches seldom.
SCHEDULES = """reply here moved crash-running break-lost break-read open-fails-caller open-fails-budget
fence late-check pick give-up give-up-unknown-landed give-up-unknown-lost room-freed room-out mailbox
hook wait-limit refusal-limit""".split()

# Every fact that must appear across the journals, or they did not test it.
KINDS = """send send_with_budget lookup transmit open_fail wait_limit backoff_end budget_end arrive
arrive_full arrive_hook room_freed room_out give_up give_up_unknown start finish release reply_arrive
unknown_arrive refusal_arrive drop_wire other_claim evict lapse crash restart fence break_conn set_room
answer finished""".split()


def find(journals, kind, wanted=lambda f: True):
    for _, facts in journals:
        for i, f in enumerate(facts):
            if f["kind"] == kind and wanted(f):
                return facts, i
    raise Failure(f"no journal has a {kind} to tamper with")


def false_journals(journals):
    """A good prefix, and a fact Rust must never be able to report after it."""
    controls = []
    # A reply before its handler ran.
    facts, i = find(journals, "start")
    start = facts[i]
    controls.append(("release-before-start", facts[:i], {**start, "kind": "release"}))
    # A second handler for one message.
    controls.append(("started-twice", facts[: i + 1], start))
    # A refusal for a message that has started.
    controls.append(("refused-after-start", facts[: i + 1], {**start, "kind": "answer", "st": "refused", "why": "fenced"}))
    # A resend with the first attempt still out.
    facts, i = find(journals, "transmit")
    controls.append(("resend-with-an-attempt-out", facts[: i + 1], {**facts[i], "a": facts[i]["a"] + 1}))
    # A send that told its sender the message never ran, after it started.
    facts, i = find(journals, "finished", lambda f: f["outcome"] == "ok")
    controls.append(("never-ran-after-it-ran", facts[:i], {**facts[i], "outcome": "neverRan"}))
    # A reply with none released.
    facts, i = find(journals, "reply_arrive")
    release = next(j for j in range(i, -1, -1) if facts[j]["kind"] == "release" and facts[j]["m"] == facts[i]["m"])
    controls.append(("reply-with-no-release", facts[:release], facts[i]))
    # A lookup that names a node the record does not.
    facts, i = find(journals, "lookup", lambda f: f["named"] in (1, 2))
    controls.append(("lookup-of-the-wrong-node", facts[:i], {**facts[i], "named": 3 - facts[i]["named"]}))
    # A claim that skips an epoch.
    facts, i = find(journals, "other_claim", lambda f: f["epoch"] > 0)
    controls.append(("claim-that-skips-an-epoch", facts[:i], {**facts[i], "epoch": facts[i]["epoch"] + 1}))
    # A message in a mailbox under the wrong epoch.
    facts, i = find(journals, "arrive", lambda f: f["st"] == "box")
    controls.append(("mailbox-under-a-wrong-epoch", facts[:i], {**facts[i], "epoch": facts[i]["epoch"] + 1}))
    # A node that refuses a message it could take.
    controls.append(("refused-with-room", facts[:i], {**facts[i], "st": "refused", "why": "capacity", "epoch": 0}))
    # A refusal that names the wrong node.
    facts, i = find(journals, "arrive", lambda f: f["why"] == "moved")
    controls.append(("moved-to-the-wrong-node", facts[:i], {**facts[i], "to": 3}))
    # A resend after a connection broke with the message out.
    facts, i = find(journals, "finished", lambda f: f["outcome"] == "unknown")
    controls.append(("resend-after-an-unknown", facts[: i + 1], {"kind": "transmit", **{k: facts[i][k] for k in facts[i] if k != "kind"}, "a": 2, "n": 2}))
    # A refusal no node gave.
    facts, i = find(journals, "refusal_arrive")
    wire = next(j for j in range(i, -1, -1) if facts[j]["kind"] == "transmit" and facts[j]["m"] == facts[i]["m"])
    controls.append(("refusal-no-node-gave", facts[: wire + 1], facts[i]))
    # A write that gives the record up and leaves it there.
    facts, i = find(journals, "give_up", lambda f: f["st"] == "refused")
    controls.append(("give-up-that-did-not-apply", facts[:i], {**facts[i], "st": "wire"}))
    # A send that waits out a delay it never began.
    facts, i = find(journals, "backoff_end")
    controls.append(("delay-it-never-began", facts[: i + 1], facts[i]))
    return controls


def rust_journals(args, work):
    runs = work / "journals"
    runs.mkdir()
    journals = in_parallel(lambda name: capture("capture-messaging", name, runs), [*SCHEDULES, *range(args.journals)], per_item=1)
    seen = {f["kind"] for _, facts in journals for f in facts}
    missing = set(KINDS) - seen
    if missing:
        raise Failure(f"no journal contained {sorted(missing)}")
    MODEL.all_accepted(work / "journals-valid", journals)
    total = sum(len(facts) for _, facts in journals)
    print(f"Quint accepted {len(SCHEDULES)} written and {args.journals} seeded journals ({total} facts).", flush=True)
    controls = false_journals(journals)
    MODEL.rejects_at(work / "journals-false", controls)
    print(f"Quint rejected all {len(controls)} false journals at the false fact.", flush=True)
    # A real run with a defect, with the audit only recording. The journal has to show it by itself.
    faults = work / "journals-fault"
    faults.mkdir()
    _, facts = capture("capture-messaging-fault", "late-check", faults)
    rejected = MODEL.smallest_rejected(faults / "replay", facts)
    if rejected is None or facts[rejected]["kind"] != "release":
        raise Failure(f"the journal of a run with forged checks was not rejected at its release: {rejected}")
    print(f"Quint rejected the journal of a run with forged checks at fact {rejected}, its release.", flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--traces", type=int, default=400)
    parser.add_argument("--depth", type=int, default=70)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--seeds", type=int, default=4)
    parser.add_argument("--journals", type=int, default=24)
    parser.add_argument("direction", choices=["both", "mbt", "journals"], nargs="?", default="both")
    args = parser.parse_args()
    build()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        if args.direction in ("both", "mbt"):
            traces = follow_model(args, work)
            rust_notices_false_states(traces, work)
            rust_watches_sends_sharing_an_open(traces, work)
        if args.direction in ("both", "journals"):
            rust_journals(args, work)


if __name__ == "__main__":
    try:
        main()
    except Failure as e:
        sys.exit(f"messaging conformance failed: {e}")
