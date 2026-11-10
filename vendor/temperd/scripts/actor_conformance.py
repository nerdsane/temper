#!/usr/bin/env python3
"""Check the typed actor layer against Model 1, both ways.

Model to Rust: Quint picks schedules from models/actor_requests_mbt.qnt, and a real cluster follows each, comparing every field
at every settled state. Rust to model: journals of real runs, with no model in them, are replayed through
models/actor_requests_observations.qnt. Each direction has false inputs that must be noticed, or a passing run says nothing.

    python3 scripts/actor_conformance.py [both|mbt|journals] [--traces N] [--depth N] [--seed N] [--journals N] [--steps N]
"""

import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import TARGET, Failure, dump, natural, run
from gate_jobs import in_parallel
from storage_conformance import Validator, fixed_schedules, generate, steps_seen

BINARY = TARGET / "debug" / "temperd-requests"
# Every model step that must appear across a run's traces, or it did not test that step.
MBT_STEPS = """init send refuse clientBreak handleTransfer save1 crash1 move1 fence1 fire fireFails arrive save2 crash2 creditFails
creditRefused breakLost breakStillRuns breakReply responseLost response ghostReply""".split()


def build():
    run(["cargo", "build", "--locked", "-p", "temperd-testing", "--bins"], timeout=1800)


def split(items, parts):
    return [items[i::parts] for i in range(parts) if items[i::parts]]


def follow_model(args, work):
    traces = generate("actor_requests_mbt", args.traces, args.depth, args.seed, work / "actor_requests_mbt")
    written = fixed_schedules("actor_requests_mbt_scenarios", work)
    traces = [*traces, *written]
    missing = set(MBT_STEPS) - steps_seen(traces)
    if missing:
        raise Failure(f"no actor_requests_mbt trace exercised {sorted(missing)}")

    def one(batch):
        return run([BINARY, "drive", *batch], timeout=1800).stdout.strip()

    totals = {"traces": 0, "steps": 0, "states": 0, "facts": 0}
    reached = {}
    for line in in_parallel(one, split(traces, 16), per_item=1):
        words, _, counts = line.partition(" Steps: ")
        numbers = [int(w) for w in words.replace(",", "").split() if w.isdigit()]
        for key, value in zip(totals, numbers):
            totals[key] += value
        for name, count in json.loads(counts).items():
            reached[name] = reached.get(name, 0) + count
    print(f"{totals['traces']} traces ({len(written)} written), {totals['steps']} steps, {totals['states']} states compared, "
          f"{totals['facts']} facts compared.", flush=True)
    print("Each transition's count: " + json.dumps(dict(sorted(reached.items(), key=lambda kv: kv[1]))), flush=True)
    return traces


def settled_frame(states, name, wanted):
    """A state of this step that the driver compares: a step that is not forced comes after it."""
    for state, following in zip(states, states[1:]):
        if state["driver"]["name"] == name and not following["driver"]["forced"] and wanted(state["s"]):
            return state
    return None


def anything(_):
    return True


def has_answer(s):
    return len(s["answers"]["#set"]) > 0


def has_timer(s):
    return len(s["saved1"]["timers"]["#set"]) > 0


def has_applied(s):
    return len(s["saved2"]["applied"]["#set"]) > 0


def entry(mapping, key):
    for k, v in mapping["#map"]:
        if int(k["#bigint"]) == key:
            return v
    raise Failure(f"no entry {key}")


def big(n):
    return {"#bigint": str(n)}


def rust_notices_false_states(traces, work):
    """A false state planted in a good trace has to stop the driver at that field."""

    def false_balance(state):
        state["s"]["saved1"]["balance"] = big(7)

    def false_pending(state):
        state["s"]["local1"]["pending"] = {"#set": [big(2)]}

    def false_timers(state):
        state["s"]["saved1"]["timers"] = {"#set": []}

    def false_held(state):
        state["s"]["held1"] = []

    def false_applied(state):
        state["s"]["saved2"]["applied"] = {"#set": []}

    def false_wire(state):
        state["s"]["wire"] = {"#set": [{"t": big(2), "origin": big(4)}]}

    def false_label(state):
        for x in state["s"]["answers"]["#set"]:
            x["label"] = big(9)

    def false_kind(state):
        for x in state["s"]["answers"]["#set"]:
            x["kind"] = "neverRan"

    def false_origin(state):
        for x in state["s"]["answers"]["#set"]:
            x["origin"] = big(9)

    def false_client(state):
        state["s"]["client"]["#map"][0][1] = "neverRan"

    def false_debits(state):
        state["s"]["debits"]["#map"][0][1] = big(5)

    def false_run(state):
        state["s"]["run1"] = big(4)

    def false_repeats(state):
        state["s"]["repeats"] = big(3)

    def false_kinds(state):
        state["s"]["sawKinds"] = {"#set": ["handler"]}

    controls = [
        ("save1", false_balance, "saved1.balance", anything),
        ("handleTransfer", false_pending, "local1.pending", anything),
        ("save1", false_timers, "saved1.timers", has_timer),
        ("handleTransfer", false_held, "held1", anything),
        ("save2", false_applied, "saved2.applied", has_applied),
        ("save1", false_wire, "wire", anything),
        ("save2", false_label, "answers", has_answer),
        ("save2", false_kind, "answers", has_answer),
        ("save2", false_origin, "answers", has_answer),
        ("handleTransfer", false_client, "client", anything),
        ("save1", false_debits, "debits of", anything),
        ("crash1", false_run, "run", anything),
        ("save2", false_repeats, "repeats", anything),
        ("response", false_kinds, "kinds heard", anything),
    ]

    def one(job):
        i, (name, tamper, expected, wanted) = job
        for trace in traces:
            bad = json.loads(trace.read_text())
            frame = settled_frame(bad["states"], name, wanted)
            if frame is not None:
                break
        else:
            raise Failure(f"no trace has a settled {name}")
        tamper(frame)
        control = work / f"control-{i}.itf.json"
        dump(control, bad)
        result = run([BINARY, "drive", control], check=False, timeout=300)
        if not result.returncode or expected not in result.stderr:
            raise Failure(f"Rust did not notice a false {expected}: {result.stderr[-800:]}")
        return expected, result.stderr.strip().split(": ", 1)[-1][:200]

    seen = in_parallel(one, list(enumerate(controls)), per_item=1)
    for expected, text in seen[:3]:
        print(f"  false {expected}: {text}", flush=True)
    print(f"Rust noticed all {len(controls)} false model states.", flush=True)


def rust_notices_planted_bugs(traces):
    """A bug in the handlers, with the trace left true, has to stop the driver too."""
    bugs = ["error-clears", "no-dedup"]

    def one(bug):
        for trace in traces:
            r = run([BINARY, "drive", "--plant", bug, trace], check=False, timeout=300)
            if r.returncode:
                return bug, trace.name, r.stderr.strip().split(": ", 1)[-1][:220]
        raise Failure(f"no trace noticed the planted bug {bug}")

    for bug, trace, text in in_parallel(one, bugs, per_item=1):
        print(f"  planted {bug}, {trace}: {text}", flush=True)
    print(f"Rust noticed all {len(bugs)} bugs planted in the handlers.", flush=True)


# ---- Rust to model: journals of real runs, replayed through the model ----

# This is a serialization schema. The rules live in the observation model.
FIELDS = {
    "send": "t client",
    "refuse": "t client",
    "client_break": "t client",
    "handle_transfer": "t balance pending timers",
    "save1": "t work balance pending timers client",
    "crash1": "balance pending timers",
    "move1": "balance pending timers",
    "fence1": "balance pending timers",
    "fire": "t balance pending timers",
    "fire_fails": "t row retries",
    "arrive": "t origin work balance applied",
    "save2": "t origin work balance applied",
    "crash2": "balance applied",
    "credit_fails": "t origin",
    "credit_refused": "t origin",
    "break_lost": "t origin",
    "break_still_runs": "t origin",
    "break_reply": "t origin",
    "response": "t origin word cleared balance pending",
    "response_lost": "t origin word",
    "no_answer": "t origin",
}
WORDS = {"reply", "handler", "neverRan", "unknown"}
WORKS = {"transfer", "resend", "clear", "credit", "repeat"}
CLIENTS = {"idle", "sending", "waiting", "ok", "unknown", "neverRan", "failed"}
DEFAULTS = dict(t=0, origin=0, work="", word="", client="", balance=0, pending=[], applied=[], timers=[], cleared=False, row=False, retries=0)


def parse(data):
    if not isinstance(data, dict) or data.get("format") != "temperd-requests-observations-v1":
        raise Failure("unknown observation format")
    steps, events = data.get("steps"), data.get("observations")
    if not natural(steps) or not isinstance(events, list):
        raise Failure("expected an observation journal")
    last = 0
    facts = []
    for i, event in enumerate(events):
        if not isinstance(event, dict) or not isinstance(event.get("kind"), str):
            raise Failure(f"observation {i}: expected a tagged record")
        k = event["kind"]
        if k not in FIELDS or set(event) != {"kind", "step", *FIELDS[k].split()}:
            raise Failure(f"observation {i}: unsupported kind or fields: {event!r}")
        if not natural(event["step"]) or not max(1, last) <= event["step"] <= steps:
            raise Failure(f"observation {i}: invalid native step")
        last = event["step"]
        for field in FIELDS[k].split():
            value = event[field]
            if field in ("cleared", "row"):
                ok = type(value) is bool
            elif field in ("pending", "applied", "timers"):
                ok = isinstance(value, list) and all(natural(v) and v in (1, 2) for v in value)
            elif field == "word":
                ok = value in WORDS
            elif field == "work":
                ok = value in WORKS
            elif field == "client":
                ok = value in CLIENTS
            elif field == "balance":
                ok = type(value) is int and abs(value) <= 1000
            else:
                ok = natural(value) and value <= 8
            if not ok:
                raise Failure(f"observation {i}: outside the model: {event!r}")
        facts.append({key: value for key, value in event.items() if key != "step"})
    return facts


def model_fact(fact):
    values = {**DEFAULTS, **fact}
    # Only validated integers, booleans, lists and allowlisted words enter Quint source.
    parts = [f"kind: {json.dumps(fact['kind'])}"] + [f"{key}: {json.dumps(values[key])}" for key in DEFAULTS]
    return "{ " + ", ".join(parts) + " }"


MODEL = Validator("actor_requests", "actor_requests_observations", "startJournal", "s' = s", model_fact)


def find(journals, kind, wanted=lambda f: True):
    for _, facts in journals:
        for i, f in enumerate(facts):
            if f["kind"] == kind and wanted(f):
                return facts, i
    raise Failure(f"no journal has a {kind} to tamper with")


def false_journals(journals):
    """Each is a true prefix and one false fact, with what makes it false written beside it."""
    controls = []
    # A Response under a label no request gave.
    facts, i = find(journals, "response", lambda f: f["word"] == "reply")
    controls.append(("response-with-another-label", facts[:i], {**facts[i], "t": 3 - facts[i]["t"]}))
    # A Response that says another kind of ending than the request had.
    controls.append(("response-with-another-kind", facts[:i], {**facts[i], "word": "handler"}))
    # A Response from a run that never asked.
    controls.append(("response-from-another-run", facts[:i], {**facts[i], "origin": facts[i]["origin"] + 1}))
    # A reply whose handler's change has not reached the bucket.
    facts, i = find(journals, "arrive", lambda f: f["work"] == "credit")
    controls.append(("reply-before-its-save", facts[: i + 1], {"kind": "response", "t": facts[i]["t"], "origin": facts[i]["origin"], "word": "reply",
                                                                "cleared": True, "balance": 0, "pending": []}))
    # A credit counted again where the handler should have recognised it.
    facts, i = find(journals, "arrive", lambda f: f["work"] == "repeat")
    controls.append(("a-repeat-credited-twice", facts[:i], {**facts[i], "work": "credit", "balance": facts[i]["balance"] + 10}))
    # What the bucket holds does not match what was saved.
    facts, i = find(journals, "save1", lambda f: f["work"] == "transfer")
    controls.append(("save-with-wrong-balance", facts[:i], {**facts[i], "balance": facts[i]["balance"] + 10}))
    controls.append(("save-with-no-timer", facts[:i], {**facts[i], "timers": []}))
    # A credit that arrives before its transfer was saved: the request left ahead of the save.
    facts, i = find(journals, "handle_transfer")
    controls.append(("request-before-the-save", facts[: i + 1], {"kind": "arrive", "t": facts[i]["t"], "origin": 1, "work": "credit", "balance": 10, "applied": [facts[i]["t"]]}))
    # A refusal after the handler ran: never-ran is proof that nothing did.
    controls.append(("never-ran-after-a-run", facts[: i + 1], {"kind": "refuse", "t": facts[i]["t"], "client": "neverRan"}))
    # A handler with no message behind it.
    controls.append(("handler-with-no-message", facts[:i - 1] if facts[i - 1]["kind"] == "send" else [], {**facts[i]}))
    # A firing after its transfer was cleared.
    facts, i = find(journals, "save1", lambda f: f["work"] == "clear")
    controls.append(("firing-after-the-clear", facts[: i + 1], {"kind": "fire", "t": facts[i]["t"], "balance": 0, "pending": [], "timers": []}))
    # A crash that keeps what it should lose.
    facts, i = find(journals, "crash1", lambda f: f["balance"] > 0)
    controls.append(("crash-keeps-unsaved-work", facts[:i], {**facts[i], "balance": facts[i]["balance"] - 10}))
    # A client told the transfer worked before it was saved.
    facts, i = find(journals, "save1", lambda f: f["work"] == "transfer" and f["client"] == "ok")
    controls.append(("client-ok-without-its-save", facts[:i], {**facts[i], "client": "unknown"}))
    # A firing's failure that keeps a row the retries should have ended.
    facts, i = find(journals, "fire_fails", lambda f: not f["row"])
    controls.append(("timer-outlives-its-retries", facts[:i], {**facts[i], "row": True, "retries": 0}))
    return controls


def journals_check(args, work):
    runs = work / "journals"
    runs.mkdir()
    names = run([BINARY, "names"]).stdout.split()

    def written(name):
        path = runs / f"written-{name}.json"
        run([BINARY, "written", name, 7, path], timeout=300)
        return path, parse(json.loads(path.read_text()))

    def tour(seed):
        path = runs / f"tour-{seed}.json"
        run([BINARY, "tour", seed, args.steps, path], timeout=300)
        return path, parse(json.loads(path.read_text()))

    curated = in_parallel(written, names, per_item=1)
    toured = in_parallel(tour, list(range(args.journals)), per_item=1)
    journals = [*curated, *toured]
    kinds = {f["kind"] for _, facts in journals for f in facts}
    missing = set(FIELDS) - kinds
    if missing:
        raise Failure(f"no journal contained {sorted(missing)}")
    MODEL.all_accepted(work / "valid", journals)
    total = sum(len(facts) for _, facts in journals)
    counts = {}
    for _, facts in journals:
        for f in facts:
            counts[f["kind"]] = counts.get(f["kind"], 0) + 1
    print(f"Quint accepted {len(curated)} written journals and {len(toured)} seeded ones ({total} facts).", flush=True)
    print("Each fact's count: " + json.dumps(dict(sorted(counts.items(), key=lambda kv: kv[1]))), flush=True)

    controls = false_journals(journals)
    MODEL.rejects_at(work / "controls", controls)
    print(f"Quint rejected all {len(controls)} false journals at the false fact: {', '.join(c[0] for c in controls)}.", flush=True)

    # A run with a bug planted in the handlers, written down the same way. Trace validation has to find it by itself.
    def planted(job):
        bug, expected = job
        for seed in range(args.journals * 4):
            path = runs / f"planted-{bug}-{seed}.json"
            r = run([BINARY, "tour", seed, args.steps, path, bug], check=False, timeout=300)
            if r.returncode:
                continue
            facts = parse(json.loads(path.read_text()))
            if not expected(facts):
                continue
            at = MODEL.smallest_rejected(work / "planted" / f"{bug}-{seed}", facts)
            if at is None:
                raise Failure(f"Quint accepted the journal of a run with {bug}, seed {seed}")
            return bug, seed, at, facts[at]
        raise Failure(f"no run with {bug} reached the path it breaks")

    def cleared_on_an_error(facts):
        return any(f["kind"] == "response" and f["word"] != "reply" and f["cleared"] for f in facts)

    def credited_twice(facts):
        seen = set()
        for f in facts:
            if f["kind"] == "arrive" and f["work"] == "credit":
                if f["t"] in seen:
                    return True
                seen.add(f["t"])
            if f["kind"] == "crash2":
                seen = set(f["applied"])
        return False

    plants = [("error-clears", cleared_on_an_error), ("no-dedup", credited_twice)]
    for bug, seed, at, fact in in_parallel(planted, plants, per_item=1):
        print(f"  planted {bug}, seed {seed}: rejected at fact {at}: {fact}", flush=True)
    print(f"Quint rejected the journals of all {len(plants)} runs with a planted bug.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--out", type=Path, default=TARGET / "actor-conformance")
    p.add_argument("--seed", type=int, default=47)
    p.add_argument("--traces", type=int, default=200)
    p.add_argument("--depth", type=int, default=40)
    p.add_argument("--journals", type=int, default=24)
    p.add_argument("--steps", type=int, default=40)
    p.add_argument("direction", choices=["both", "mbt", "journals"], nargs="?", default="both")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=args.out)).resolve()
    print(f"Artifacts: {work}", flush=True)
    build()
    if args.direction in ("both", "mbt"):
        traces = follow_model(args, work)
        rust_notices_false_states(traces, work)
        rust_notices_planted_bugs(traces)
    if args.direction in ("both", "journals"):
        journals_check(args, work)


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError) as e:
        sys.exit(str(e))
