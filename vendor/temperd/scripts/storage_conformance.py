#!/usr/bin/env python3
"""Check the Rust storage implementation against the storage models, both ways.

Model to Rust: Quint picks schedules from models/storage_mbt.qnt and
models/storage_pipeline_mbt.qnt, and the real cluster follows each one, comparing every
state. Rust to model: journals of real runs are replayed through
models/storage_observations.qnt and models/storage_pipeline_observations.qnt. Each
direction has false inputs that must be noticed, or a passing run says nothing.
"""

import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from conformance import BINARY, ROOT, TARGET, Failure, build, dump, natural, run
from gate_jobs import cores, in_parallel

# Every model step that must appear across a run's traces, or it did not test that step.
STORAGE_STEPS = """init readClaim retryClaim claimCAS listStart listFinish reuseLocal shipFile
uploadLand uploadDrop uploadRetry uploadAck invoke handle checkStart checkRead checkResponse
release finishCheck finalSnapshot evictFinish handoff crash powerLoss pause resume start""".split()
PIPELINE_STEPS = """ready firstAcquire firstPass begin spill commit rollback handleRead
capturerRelease capturerAcquire capturePass checkpoint walReset uploadStart uploadLand uploadFail
uploadGiveUp uploadAck bind release crash""".split()


def generate(spec, count, depth, seed, out):
    out.mkdir(parents=True)
    with cores(1):
        run(
            [
                "quint",
                "run",
                f"models/{spec}.qnt",
                "--init=mbtInit",
                "--step=mbtStep",
                "--invariant=safety",
                f"--seed={seed}",
                "--backend=rust",
                "--n-threads=1",
                f"--max-steps={depth}",
                f"--n-traces={count}",
                f"--max-samples={count}",
                f"--out-itf={out}/{spec}-{{seq}}.itf.json",
            ],
            timeout=900,
        )
    traces = sorted(out.glob("*.itf.json"))
    if len(traces) != count:
        raise Failure(f"expected {count} {spec} traces, got {len(traces)}")
    return traces


def fixed_schedules(spec, work):
    """Written schedules for sequences that random traces rarely reach."""
    out = work / spec
    out.mkdir()
    with cores(1):
        run(["quint", "test", f"models/{spec}.qnt", "--max-samples=1", f"--out-itf={out}/{{test}}.itf.json"])
    return sorted(out.glob("*.itf.json"))


def steps_seen(traces):
    names = set()
    for path in traces:
        for state in json.loads(path.read_text())["states"]:
            names.add(state["driver"]["name"])
    return names


def follow(command, spec, scenarios, required, args, work):
    traces = generate(spec, args.traces, args.depth, args.seed, work / spec)
    traces = [*traces, *fixed_schedules(scenarios, work)]
    missing = set(required) - steps_seen(traces)
    if missing:
        raise Failure(f"no {spec} trace exercised {sorted(missing)}")
    print(run([BINARY, command, *traces], timeout=1800).stdout.strip(), flush=True)
    return traces


def rust_notices_false_states(storage, pipeline, work):
    controls = [
        ("drive-storage", storage, "shipFile", lambda s: s["nodes"]["#map"][0][1].update(mode={"#bigint": "7"}), "mode"),
        ("drive-pipeline", pipeline, "commit", lambda s: s.update(commitLog=[{"#bigint": "99"}]), "database"),
    ]
    for command, traces, name, tamper, expected in controls:
        trace = next(t for t in traces if name in steps_seen([t]))
        bad = json.loads(trace.read_text())
        tamper(next(f for f in bad["states"] if f["driver"]["name"] == name)["s"])
        control = work / f"{command}-control.itf.json"
        dump(control, bad)
        result = run([BINARY, command, control], check=False, timeout=300)
        if not result.returncode or expected not in result.stderr:
            raise Failure(f"{command} did not notice a false model state: {result.stderr}")
    print("Rust noticed both false model states.", flush=True)

# ---- Rust to model: journals of real runs, replayed through the models ----

# This is a serialization schema. The rules live in the observation models.
FILE = "epoch txid snapshot view"
FIELDS = {
    "start": "",
    "pause": "",
    "resume": "",
    "crash": "",
    "read_claim": "owner epoch",
    "retry_claim": "",
    "claim": "owner epoch",
    "list_start": "",
    "list_finish": "epoch shown view",
    "reuse": "epoch view",
    "ship": FILE,
    "final_snapshot": FILE,
    "final_skipped": "",
    "land": FILE,
    "drop": FILE,
    "retry": FILE,
    "ack": "epoch txid",
    "invoke": "op write",
    "handle": "op epoch view",
    "check_start": "seq epoch ids",
    "check_read": "seq epoch owner passed",
    "check_response": "seq",
    "reply": "seq epoch op view",
    "finish": "seq",
    "fence": "",
    "evict_finish": "",
    "handoff": "epoch",
}
DEFAULTS = dict(owner=0, epoch=0, txid=0, op=0, seq=0, write=False, passed=False, snapshot=False, view=[], ids=[], shown=[])
PIPE_FIELDS = {
    "begin": "t",
    "spill": "t",
    "commit": "t view",
    "rollback": "t",
    "handle_read": "t view",
    "capturer_release": "",
    "capturer_acquire": "",
    "capture_pass": "snapshot seq",
    "checkpoint": "",
    "wal_reset": "",
    "upload_start": "t view",
    "upload_land": "t",
    "upload_fail": "t",
    "give_up": "",
    "ack": "t",
    "bind": "t bound",
    "release": "t",
    "crash": "",
}
PIPE_DEFAULTS = dict(t=0, snapshot=False, seq=0, view=[], bound=0)
MAX_EPOCH, MAX_TXID, OPS = 4, 4, (1, 2, 3)
PIPE_MESSAGES = (1, 2, 3, 4)
# A single Quint chain this long still evaluates quickly.
CHAIN = 25


def check_values(i, event, fields):
    for field in fields.split():
        value = event[field]
        if field in ("write", "passed", "snapshot"):
            ok = type(value) is bool
        elif field in ("view", "ids"):
            ok = isinstance(value, list) and all(map(natural, value))
        elif field == "shown":
            ok = isinstance(value, list) and all(
                isinstance(p, list) and len(p) == 2 and all(map(natural, p)) for p in value
            )
        else:
            ok = natural(value)
        if not ok:
            raise Failure(f"observation {i}: invalid {field}")


def parse_journal(data, journal_format, schema, identity):
    if not isinstance(data, dict) or data.get("format") != journal_format:
        raise Failure("unknown observation format")
    steps, events = data.get("steps"), data.get("observations")
    if not natural(steps) or not isinstance(events, list):
        raise Failure("expected an observation journal")
    last = 0
    for i, event in enumerate(events):
        if not isinstance(event, dict) or not isinstance(event.get("kind"), str):
            raise Failure(f"observation {i}: expected a tagged record")
        k = event["kind"]
        if k not in schema or set(event) != {"kind", *identity, *schema[k].split()}:
            raise Failure(f"observation {i}: unsupported kind or fields: {event!r}")
        if not natural(event["step"]) or not max(1, last) <= event["step"] <= steps:
            raise Failure(f"observation {i}: invalid native step")
        last = event["step"]
        check_values(i, event, schema[k])
    return events


def parse_storage(data):
    events = parse_journal(data, "temperd-storage-observations-v1", FIELDS, ("node", "step"))
    for i, event in enumerate(events):
        if not natural(event["node"]) or event["node"] > 3:
            raise Failure(f"observation {i}: node outside the model")
        if event.get("epoch", 0) > MAX_EPOCH or event.get("txid", 0) > MAX_TXID:
            raise Failure(f"observation {i}: beyond the model's bounds: {event!r}")
        if event["kind"] in ("invoke", "handle", "reply") and event["op"] not in OPS:
            raise Failure(f"observation {i}: operation outside the model")
    return events


def parse_pipeline(data):
    events = parse_journal(data, "temperd-pipeline-observations-v1", PIPE_FIELDS, ("step",))
    for i, event in enumerate(events):
        k = event["kind"]
        if k in ("begin", "spill", "commit", "rollback", "handle_read", "bind", "release") and event["t"] not in PIPE_MESSAGES:
            raise Failure(f"observation {i}: message outside the model")
        if k in ("upload_start", "upload_land", "upload_fail", "ack") and event["t"] > MAX_TXID:
            raise Failure(f"observation {i}: beyond the model's bounds: {event!r}")
    return events


def literal(key, value):
    if key == "ids":
        return "Set(" + ",".join(map(str, value)) + ")"
    if key == "shown":
        return "Set(" + ",".join(f"({a},{b})" for a, b in value) + ")"
    return json.dumps(value)


def storage_fact(event):
    # Only validated integers, booleans and lists and an allowlisted kind enter Quint source.
    values = {**DEFAULTS, **event}
    parts = [f"kind: {json.dumps(event['kind'])}", f"node: {event['node']}"]
    parts += [f"{key}: {literal(key, values[key])}" for key in DEFAULTS]
    return "{ " + ", ".join(parts) + " }"


def pipeline_fact(event):
    values = {**PIPE_DEFAULTS, **event}
    parts = [f"kind: {json.dumps(event['kind'])}"]
    parts += [f"{key}: {literal(key, values[key])}" for key in PIPE_DEFAULTS]
    return "{ " + ", ".join(parts) + " }"


class Validator:
    """One observation model, and how to write a journal for it."""

    def __init__(self, base, observations, begin, hold, fact):
        self.base, self.observations, self.begin, self.hold, self.fact = base, observations, begin, hold, fact

    def chain(self, events):
        """One Quint test per journal, in short named pieces so nesting stays shallow."""
        lines, names = [], []
        for start in range(0, len(events), CHAIN):
            name = f"part{start // CHAIN}"
            names.append(name)
            body = "\n".join(f"    .then(checked({self.fact(e)}))" for e in events[start : start + CHAIN])
            head = self.begin if start == 0 else self.hold
            lines.append(f"  action {name}Start = {head}")
            lines.append(f"  run {name} = {name}Start\n{body}")
        chain = names[0] if names else self.begin
        for name in names[1:]:
            chain += f"\n    .then({name})"
        lines.append(f"  run journalTest = {chain}")
        return "\n".join(lines)

    def accepted(self, directory, events):
        directory.mkdir(parents=True, exist_ok=True)
        for module in (self.base, self.observations):
            shutil.copyfile(ROOT / "models" / f"{module}.qnt", directory / f"{module}.qnt")
        spec = directory / "captured.qnt"
        spec.write_text(
            f'module captured {{\n  import {self.base}.* from "./{self.base}"\n'
            f'  import {self.observations}.* from "./{self.observations}"\n' + self.chain(events) + "\n}\n"
        )
        with cores(1):
            p = run(["quint", "test", spec, "--max-samples=1", "--seed=1", "--verbosity=2"], check=False, timeout=900)
        log = p.stdout + p.stderr
        (directory / "quint.log").write_text(log)
        if not p.returncode and "1 passing" in log:
            return True
        if p.returncode and "failed after" in log:
            return False
        raise Failure(f"Quint did not run the journal:\n{log}")

    def smallest_rejected(self, directory, events):
        if self.accepted(directory, events):
            return None
        low, high = 0, len(events)
        while low + 1 < high:
            mid = (low + high) // 2
            if self.accepted(directory, events[:mid]):
                low = mid
            else:
                high = mid
        return high - 1

    def all_accepted(self, work, journals):
        def one(journal):
            path, events = journal
            rejected = self.smallest_rejected(work / path.stem, events)
            if rejected is not None:
                raise Failure(
                    f"{path}: Quint rejected observation {rejected}: {events[rejected]}; see {work}/{path.stem}/quint.log"
                )

        in_parallel(one, journals)

    def rejects_at(self, work, controls):
        """Each good prefix is accepted, and adding the false fact gets it rejected."""
        def one(control):
            label, good, wrong = control
            directory = work / label
            if not self.accepted(directory, good):
                raise Failure(f"{label}: the good prefix was rejected; see {directory}/quint.log")
            if self.accepted(directory, [*good, wrong]):
                raise Failure(f"Quint accepted the {label} control")

        in_parallel(one, controls)


STORAGE = Validator("storage", "storage_observations", "begin", "all { s' = s, checks' = checks }", storage_fact)
PIPELINE = Validator("storage_pipeline", "storage_pipeline_observations", "startJournal", "s' = s", pipeline_fact)


def find(journals, kind, wanted=lambda e: True):
    for _, events in journals:
        for i, e in enumerate(events):
            if e["kind"] == kind and wanted(e):
                return events, i
    raise Failure(f"no journal has a {kind} to tamper with")


def storage_journals(args, work):
    runs = work / "storage-journals"
    runs.mkdir()
    journals, kinds, facts = [], set(), 0
    def capture(name):
        path = runs / f"{name}.observations.json"
        run([BINARY, "capture-storage", name, runs / f"{name}.schedule.json", path], timeout=300)
        return path, parse_storage(json.loads(path.read_text()))

    for path, events in in_parallel(capture, ["evict", "restart", "gap", "superseded", "read-during-check", *range(args.journals)], per_item=1):
        journals.append((path, events))
        kinds |= {e["kind"] for e in events}
        facts += len(events)
    missing = set(FIELDS) - kinds
    if missing:
        raise Failure(f"no storage journal contained {sorted(missing)}")
    STORAGE.all_accepted(work / "storage-valid", journals)
    print(f"Quint accepted {len(journals)} storage journals ({facts} observations)", flush=True)

    controls = []
    # A reply the check never covered.
    events, i = find(journals, "check_start")
    other = next(op for op in OPS if op not in events[i]["ids"])
    controls.append(("reply-without-check", events[: i + 1], {"kind": "reply", "node": events[i]["node"], "step": events[i]["step"], "seq": events[i]["seq"], "epoch": events[i]["epoch"], "op": other, "view": []}))
    # A restore that returned less than the bucket held.
    events, i = find(journals, "list_finish", lambda e: e["view"])
    controls.append(("restore-missing-a-commit", events[:i], {**events[i], "view": events[i]["view"][:-1]}))
    # A restore whose listing skipped an object stored before it began.
    events, i = find(journals, "list_finish", lambda e: e["shown"])
    controls.append(("listing-missing-an-object", events[:i], {**events[i], "shown": []}))
    # A file holding commits its owner never made.
    events, i = find(journals, "ship")
    controls.append(("file-with-wrong-commits", events[:i], {**events[i], "view": [99]}))
    # Durable reported before the object landed.
    events, i = find(journals, "ack")
    prior = [e for e in events[:i] if not (e["kind"] == "land" and e["epoch"] == events[i]["epoch"] and e["txid"] == events[i]["txid"])]
    controls.append(("durable-before-the-object-landed", prior, events[i]))
    # A close that stored no final snapshot though commits followed the newest one.
    events, i = find(journals, "final_snapshot")
    wrong = {"kind": "final_skipped", "node": events[i]["node"], "step": events[i]["step"]}
    controls.append(("close-without-its-final-snapshot", events[:i], wrong))
    STORAGE.rejects_at(work / "storage-controls", controls)
    print(f"Quint rejected all {len(controls)} false storage journals.", flush=True)

    # Journals from a run with an injected defect, with the audit only recording. Trace
    # validation has to find the defect by itself.
    faults = work / "storage-faults"
    faults.mkdir()
    def faulty(fault):
        path = faults / f"{fault}.observations.json"
        run([BINARY, "capture-storage-fault", fault, faults / f"{fault}.schedule.json", path], timeout=300)
        events = parse_storage(json.loads(path.read_text()))
        if STORAGE.smallest_rejected(faults / fault, events) is None:
            raise Failure(f"Quint accepted the journal of a run with {fault}")

    in_parallel(faulty, ["forged-check", "unchecked-read", "restore-empty"])
    print("Quint rejected the journals of all 3 faulty runs.", flush=True)


def pipeline_journals(args, work):
    runs = work / "pipeline-journals"
    runs.mkdir()
    journals, kinds, facts = [], set(), 0
    def capture(seed):
        path = runs / f"{seed}.observations.json"
        run([BINARY, "capture-pipeline", seed, runs / f"{seed}.schedule.json", path], timeout=300)
        return path, parse_pipeline(json.loads(path.read_text()))

    for path, events in in_parallel(capture, range(args.journals), per_item=1):
        journals.append((path, events))
        kinds |= {e["kind"] for e in events}
        facts += len(events)
    missing = set(PIPE_FIELDS) - kinds
    if missing:
        raise Failure(f"no pipeline journal contained {sorted(missing)}")
    PIPELINE.all_accepted(work / "pipeline-valid", journals)
    print(f"Quint accepted {len(journals)} pipeline journals ({facts} observations)", flush=True)

    controls = []
    # A commit that returned the wrong history.
    events, i = find(journals, "commit")
    controls.append(("commit-with-wrong-history", events[:i], {**events[i], "view": [99]}))
    # A file claiming a commit the model has not captured.
    events, i = find(journals, "capture_pass")
    controls.append(("file-with-wrong-newest-commit", events[:i], {**events[i], "seq": events[i]["seq"] + 1}))
    # Bytes on the wire that rebuild to something else.
    events, i = find(journals, "upload_start")
    controls.append(("upload-holding-other-commits", events[:i], {**events[i], "view": [99]}))
    # Durable reported before the object landed.
    events, i = find(journals, "ack")
    prior = [e for e in events[:i] if not (e["kind"] == "upload_land" and e["t"] == events[i]["t"])]
    controls.append(("durable-before-the-object-landed", prior, events[i]))
    # A reply tied to a file that does not hold its changes.
    events, i = find(journals, "bind", lambda e: e["bound"] > 1)
    controls.append(("reply-tied-to-an-earlier-file", events[:i], {**events[i], "bound": events[i]["bound"] - 1}))
    # A reply that left before its file was stored: a bind with no ack yet of its file.
    events, i = find(journals, "bind", lambda e: e["bound"] > 1)
    events, i = next(
        (events, k)
        for _, events in journals
        for k, e in enumerate(events)
        if e["kind"] == "bind" and not any(x["kind"] == "ack" and x["t"] >= e["bound"] for x in events[:k])
    )
    controls.append(("reply-before-its-file-was-stored", events[: i + 1], {"kind": "release", "step": events[i]["step"], "t": events[i]["t"]}))
    PIPELINE.rejects_at(work / "pipeline-controls", controls)
    print(f"Quint rejected all {len(controls)} false pipeline journals.", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=TARGET / "storage-conformance")
    p.add_argument("--seed", type=int, default=43)
    p.add_argument("--traces", type=int, default=40)
    p.add_argument("--depth", type=int, default=90)
    p.add_argument("--journals", type=int, default=8)
    p.add_argument("direction", choices=["both", "mbt", "journals"], nargs="?", default="both")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=args.out)).resolve()
    print(f"Artifacts: {work}", flush=True)
    build()
    if args.direction in ("both", "mbt"):
        storage = follow("drive-storage", "storage_mbt", "storage_mbt_scenarios", STORAGE_STEPS, args, work)
        pipeline = follow(
            "drive-pipeline", "storage_pipeline_mbt", "storage_pipeline_mbt_scenarios", PIPELINE_STEPS, args, work
        )
        rust_notices_false_states(storage, pipeline, work)
    if args.direction in ("both", "journals"):
        storage_journals(args, work)
        pipeline_journals(args, work)


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError) as e:
        sys.exit(str(e))
