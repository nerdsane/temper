#!/usr/bin/env python3
"""Check the Rust execution layer against the Execution models, both ways.

Model to Rust: Quint picks schedules from models/execution_mbt.qnt, and the real engine
follows each one, comparing every settled state. Rust to model: journals of real runs are
replayed through models/execution_observations.qnt and
models/execution_flow_observations.qnt. Each direction has false inputs that must be
noticed, or a passing run says nothing.
"""

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import BINARY, TARGET, Failure, build, dump, natural, run
from gate_jobs import in_parallel
from storage_conformance import Validator, fixed_schedules, generate, steps_seen

# Every model step that must appear across a run's traces, or it did not test that step.
MBT_STEPS = """init accept resend beginLoad claimWon restored snapshotLand built buildFailed
startHandler handlerWrite handlerSend awaitStart awaitEnd blockStart blockEnd deadline cancelTaken
returnOk returnFail commit rollback rebuilt zombieGone captureStart captureDone compact uploadLand
checkStart checkRead checkResponse closeStart closeFinish idleClose noRoom steal leaseStop rejoin
crash shutdown""".split()


def follow_model(args, work):
    traces = generate("execution_mbt", args.traces, args.depth, args.seed, work / "execution_mbt")
    written = fixed_schedules("execution_mbt_scenarios", work)
    traces = [*traces, *written]
    missing = set(MBT_STEPS) - steps_seen(traces)
    if missing:
        raise Failure(f"no execution_mbt trace exercised {sorted(missing)}")
    print(run([BINARY, "drive-execution", *traces], timeout=1800).stdout.strip(), flush=True)
    print(f"{len(written)} written schedules among them.", flush=True)
    return traces


def settled_frame(states, name):
    """A state of this step that the driver compares: no forced step comes after it."""
    for state, following in zip(states, states[1:]):
        if state["driver"]["name"] == name and not following["driver"]["forced"]:
            return state
    return None


def actor_entry(state, actor):
    for key, value in state["s"]["actors"]["#map"]:
        if int(key["#bigint"]) == actor:
            return value
    raise Failure(f"no actor {actor}")


def message_entry(state, message):
    for key, value in state["s"]["msgs"]["#map"]:
        if int(key["#bigint"]) == message:
            return value
    raise Failure(f"no message {message}")


def rust_notices_false_states(traces, work):
    """A false state planted in a good trace has to stop the driver at that field."""

    def false_stage(state):
        actor_entry(state, int(state["driver"]["actor"]["#bigint"]))["stage"] = "rebuilding"

    def false_mailbox(state):
        actor_entry(state, int(state["driver"]["actor"]["#bigint"]))["mailbox"] = [{"#bigint": "5"}]

    def false_outcome(state):
        message_entry(state, int(state["driver"]["msg"]["#bigint"]))["status"] = "refused"

    def false_sent(state):
        state["s"]["sent"] = {"#set": [{"#bigint": "1"}, {"#bigint": "2"}, {"#bigint": "3"}]}

    controls = [
        ("built", false_stage, "stage"),
        ("built", false_mailbox, "mailbox"),
        ("commit", false_outcome, "outcome"),
        ("commit", false_sent, "sent"),
    ]
    for i, (name, tamper, expected) in enumerate(controls):
        for trace in traces:
            bad = json.loads(trace.read_text())
            frame = settled_frame(bad["states"], name)
            if frame is not None:
                break
        else:
            raise Failure(f"no trace has a settled {name}")
        tamper(frame)
        control = work / f"control-{i}.itf.json"
        dump(control, bad)
        result = run([BINARY, "drive-execution", control], check=False, timeout=300)
        if not result.returncode or expected not in result.stderr:
            raise Failure(f"Rust did not notice a false {expected}: {result.stderr[-800:]}")
    print(f"Rust noticed all {len(controls)} false model states.", flush=True)


# ---- Rust to model: journals of real runs, replayed through the models ----

# This is a serialization schema. The rules live in the observation models.
FIELDS = {
    "receive": "msg attempt write send refused",
    "begin_load": "a",
    "claim_stored": "a epoch",
    "list_read": "a",
    "claim_won": "a epoch",
    "routed": "a",
    "restored": "a view",
    "snapshot_land": "a",
    "built": "a",
    "rebuilt": "a",
    "build_failed": "a",
    "start": "a msg",
    "write": "a",
    "send": "a",
    "await_start": "a",
    "await_end": "a",
    "block_start": "a",
    "block_end": "a",
    "deadline": "a",
    "cancel_taken": "a",
    "return_ok": "a",
    "return_fail": "a",
    "commit": "a msg view",
    "rollback": "a msg",
    "capture_start": "a",
    "capture_done": "a",
    "compact": "a",
    "upload_land": "a",
    "check_start": "a msgs",
    "check_read": "a passed",
    "check_response": "a passed",
    "reply": "msg outcome",
    "deliver": "msg",
    "close_start": "a",
    "close_finish": "a",
    "leftover_gone": "a",
    "no_room": "a",
    "refused": "msg",
    "unload": "a",
    "lease_stop": "",
    "crash": "",
    "shutdown": "",
}
# Every kind of fact Model 1's journals must hold between them.
MODEL_KINDS = (set(FIELDS) | {"resend", "accept", "steal"}) - {"claim_stored", "list_read", "receive", "unload"}
FLOW_KINDS = {
    "invoke", "claim", "restore", "snapshot_land", "handle", "capture", "upload_land",
    "check_start", "check_read", "check_response", "crash", "reply", "deliver",
}
MODEL_BOUNDS = {"msg": 5, "a": 3, "epoch": 5}
FLOW_BOUNDS = {"msg": 4, "a": 2, "epoch": 4}
OUTCOMES = {"ok", "handler_error", "unknown"}


def parse_events(data, bounds, foreign=()):
    """A checked list of what a run recorded. Foreign messages name another node's work."""
    if not isinstance(data, dict) or data.get("format") != "temperd-execution-observations-v1":
        raise Failure("unknown observation format")
    steps, events = data.get("steps"), data.get("observations")
    if not natural(steps) or not isinstance(events, list):
        raise Failure("expected an observation journal")
    last = 0
    for i, event in enumerate(events):
        if not isinstance(event, dict) or not isinstance(event.get("kind"), str):
            raise Failure(f"observation {i}: expected a tagged record")
        k = event["kind"]
        if k not in FIELDS or set(event) != {"kind", "step", "node", *FIELDS[k].split()}:
            raise Failure(f"observation {i}: unsupported kind or fields: {event!r}")
        if not natural(event["step"]) or not max(1, last) <= event["step"] <= steps:
            raise Failure(f"observation {i}: invalid native step")
        last = event["step"]
        if event["node"] not in (1, 2):
            raise Failure(f"observation {i}: node outside the model")
        for field in FIELDS[k].split():
            value = event[field]
            if field in ("write", "send", "refused", "passed"):
                ok = type(value) is bool
            elif field in ("view", "msgs"):
                ok = isinstance(value, list) and all(map(natural, value))
            elif field == "outcome":
                ok = value in OUTCOMES
            else:
                ok = natural(value) and (value <= bounds.get(field, value) or value in foreign)
            if not ok:
                raise Failure(f"observation {i}: outside the model: {event!r}")
    return events


def literal(value):
    # Only validated integers, booleans, lists and allowlisted words enter Quint source.
    return json.dumps(value)


MODEL_DEFAULTS = dict(a=0, m=0, write=False, send=False, refused=False, epoch=0, view=[], outcome="", passed=False, msgs=[])
FLOW_DEFAULTS = dict(n=0, a=0, k=0, epoch=0, view=[], passed=False, outcome="", msgs=[])


def model_fact(fact):
    values = {**MODEL_DEFAULTS, **fact}
    parts = [f"kind: {json.dumps(fact['kind'])}"] + [f"{key}: {literal(values[key])}" for key in MODEL_DEFAULTS]
    return "{ " + ", ".join(parts) + " }"


def flow_fact(fact):
    values = {**FLOW_DEFAULTS, **fact}
    parts = [f"kind: {json.dumps(fact['kind'])}"] + [f"{key}: {literal(values[key])}" for key in FLOW_DEFAULTS]
    return "{ " + ", ".join(parts) + " }"


def model_facts(events):
    """Model 1 has one node. Another node's only trace in it is taking an actor away."""
    facts = []
    for e in events:
        k = e["kind"]
        if k == "claim_stored":
            won = e["node"] == 1
            facts.append({"kind": "claim_won", "a": e["a"], "epoch": e["epoch"]} if won else {"kind": "steal", "a": e["a"]})
            continue
        if e["node"] != 1 or k in ("claim_won", "list_read"):
            continue
        if k == "receive":
            if e["attempt"] > 1:
                facts.append({"kind": "resend", "m": e["msg"]})
            facts.append({"kind": "accept", "m": e["msg"], "write": e["write"], "send": e["send"], "refused": e["refused"]})
            continue
        fact = {key: value for key, value in e.items() if key not in ("step", "node", "msg")}
        if "msg" in e:
            fact["m"] = e["msg"]
        facts.append(fact)
    return facts


def restore_at_its_listing(events):
    """A restore holds what its listing showed, so that is the moment Model 2's restore happens.

    A fenced owner's file can land after the listing and before the install finishes. The
    new owner rightly misses that file: its check cannot pass once the claim is stored.
    """
    out, listed = [], {}
    for e in events:
        where = (e["node"], e.get("a"))
        if e["kind"] == "list_read":
            listed[where] = len(out)
            out.append(None)
        elif e["kind"] == "restored" and where in listed:
            out[listed.pop(where)] = e
        else:
            out.append(e)
    return [e for e in out if e is not None]


def flow_facts(events):
    """Model 2 has no handler steps, loads or limits: a handler is one step, its commit."""
    facts = []
    for e in restore_at_its_listing(events):
        k, n = e["kind"], e["node"]
        if k == "receive":
            if e["attempt"] == 1 and e["msg"] <= 2:
                facts.append({"kind": "invoke", "k": e["msg"]})
        elif k == "claim_stored":
            facts.append({"kind": "claim", "n": n, "a": e["a"], "epoch": e["epoch"]})
        elif k == "restored":
            facts.append({"kind": "restore", "n": n, "a": e["a"], "view": e["view"]})
        elif k == "commit":
            facts.append({"kind": "handle", "n": n, "k": e["msg"], "view": e["view"]})
        elif k == "capture_start":
            facts.append({"kind": "capture", "n": n, "a": e["a"]})
        elif k in ("snapshot_land", "upload_land"):
            facts.append({"kind": k, "n": n, "a": e["a"]})
        elif k == "check_start":
            facts.append({"kind": k, "n": n, "a": e["a"], "msgs": e["msgs"]})
        elif k in ("check_read", "check_response"):
            facts.append({"kind": k, "n": n, "a": e["a"], "passed": e["passed"]})
        elif k == "crash":
            facts.append({"kind": k, "n": n})
        elif k == "deliver":
            facts.append({"kind": k, "k": e["msg"]})
        elif k == "reply":
            facts.append({"kind": k, "k": e["msg"], "outcome": e["outcome"]})
        elif k == "unload":
            facts.append({"kind": k, "n": n, "a": e["a"]})
    return facts


MODEL = Validator("execution", "execution_observations", "startJournal", "s' = s", model_fact)
FLOW = Validator("execution_flow", "execution_flow_observations", "startJournal", "s' = s", flow_fact)


def capture(command, seed, directory, parse):
    path = directory / f"{seed}.observations.json"
    run([BINARY, command, seed, directory / f"{seed}.schedule.json", path], timeout=300)
    return path, parse(json.loads(path.read_text()))


def find(journals, kind, wanted=lambda f: True):
    for _, facts in journals:
        for i, f in enumerate(facts):
            if f["kind"] == kind and wanted(f):
                return facts, i
    raise Failure(f"no journal has a {kind} to tamper with")


def model_journals(args, work):
    runs = work / "model-journals"
    runs.mkdir()
    journals, kinds = [], set()
    def one(seed):
        return capture("capture-execution", seed, runs, lambda d: parse_events(d, MODEL_BOUNDS, (99,)))

    for path, events in in_parallel(one, range(args.journals), per_item=1):
        facts = model_facts(events)
        journals.append((path, facts))
        kinds |= {f["kind"] for f in facts}
    missing = MODEL_KINDS - kinds
    if missing:
        raise Failure(f"no execution journal contained {sorted(missing)}")
    MODEL.all_accepted(work / "model-valid", journals)
    total = sum(len(facts) for _, facts in journals)
    print(f"Quint accepted {len(journals)} execution journals ({total} observations)", flush=True)

    controls = []
    # A reply no ownership check released.
    facts, i = find(journals, "check_start")
    controls.append(("reply-before-its-check", facts[: i + 1], {"kind": "reply", "m": facts[i]["msgs"][0], "outcome": "ok"}))
    # A send that left before its handler's change was released.
    facts, i = find(journals, "commit", lambda f: f["view"])
    controls.append(("send-before-release", facts[: i + 1], {"kind": "deliver", "m": facts[i]["m"]}))
    # A commit that shows what no handler wrote.
    controls.append(("commit-with-wrong-history", facts[:i], {**facts[i], "view": [98]}))
    # A second handler while one runs.
    facts, i = find(journals, "start")
    controls.append(("two-handlers-at-once", facts[: i + 1], facts[i]))
    # A restore that returned less than the bucket held.
    facts, i = find(journals, "restored", lambda f: f["view"])
    controls.append(("restore-missing-a-commit", facts[:i], {**facts[i], "view": facts[i]["view"][:-1]}))
    # A check that read the wrong owner and passed.
    facts, i = find(journals, "check_read", lambda f: not f["passed"])
    controls.append(("check-passed-after-a-steal", facts[:i], {**facts[i], "passed": True}))
    # A message refused after its handler ran.
    facts, i = find(journals, "return_ok")
    start = next(j for j in range(i, -1, -1) if facts[j]["kind"] == "start")
    controls.append(("refused-after-running", facts[: i + 1], {"kind": "refused", "m": facts[start]["m"]}))
    MODEL.rejects_at(work / "model-controls", controls)
    print(f"Quint rejected all {len(controls)} false execution journals.", flush=True)

    # A run with an injected defect, with the audit only recording. Trace validation has to
    # find the defect by itself.
    faults = work / "model-faults"
    faults.mkdir()
    for seed in range(args.journals):
        path, events = capture("capture-execution-fault", seed, faults, lambda d: parse_events(d, MODEL_BOUNDS, (99,)))
        facts = model_facts(events)
        if any(f["kind"] == "check_read" and not f["passed"] for f in facts):
            if MODEL.smallest_rejected(faults / str(seed), facts) is None:
                raise Failure(f"Quint accepted the journal of a run with forged checks, seed {seed}")
            print(f"Quint rejected the journal of a run with forged checks (seed {seed}).", flush=True)
            return
    raise Failure("no faulty run had a check to forge")


def flow_journals(args, work):
    runs = work / "flow-journals"
    runs.mkdir()
    journals, kinds = [], set()
    def one(seed):
        return capture("capture-execution-flow", seed, runs, lambda d: parse_events(d, FLOW_BOUNDS))

    for path, events in in_parallel(one, range(args.journals), per_item=1):
        facts = flow_facts(events)
        journals.append((path, facts))
        kinds |= {f["kind"] for f in facts}
    missing = FLOW_KINDS - kinds
    if missing:
        raise Failure(f"no flow journal contained {sorted(missing)}")
    FLOW.all_accepted(work / "flow-valid", journals)
    total = sum(len(facts) for _, facts in journals)
    print(f"Quint accepted {len(journals)} flow journals ({total} observations)", flush=True)

    controls = []
    # A second handling of one message.
    facts, i = find(journals, "handle")
    controls.append(("handled-twice", facts[: i + 1], facts[i]))
    # A delivery before its sender's change was released.
    controls.append(("delivered-before-durable", facts[: i + 1], {"kind": "deliver", "k": facts[i]["k"]}))
    # A claim that took an epoch someone else holds.
    facts, i = find(journals, "claim")
    controls.append(("claim-with-a-skipped-epoch", facts[:i], {**facts[i], "epoch": facts[i]["epoch"] + 1}))
    # A restore that lost a commit a reply showed.
    facts, i = find(journals, "restore", lambda f: f["view"])
    controls.append(("restore-missing-a-commit", facts[:i], {**facts[i], "view": []}))
    FLOW.rejects_at(work / "flow-controls", controls)
    print(f"Quint rejected all {len(controls)} false flow journals.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=TARGET / "execution-conformance")
    p.add_argument("--seed", type=int, default=47)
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
        traces = follow_model(args, work)
        rust_notices_false_states(traces, work)
    if args.direction in ("both", "journals"):
        model_journals(args, work)
        flow_journals(args, work)


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError) as e:
        sys.exit(str(e))
