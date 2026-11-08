#!/usr/bin/env python3
"""Model-generated Rust tests and Quint validation of Rust observations."""

import argparse
import copy
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import cores, in_parallel

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
BINARY = TARGET / "debug" / "temperd-dst"

# This is a serialization schema. The transition rules and assertions live in
# models/observations.qnt. Unrecognized records must never become silent stutters.
FIELDS = {
    "start": "",
    "tick": "",
    "pause": "",
    "resume": "",
    "crash": "",
    "read_claim": "owner epoch",
    "retry_claim": "",
    "resolve_read": "owner epoch",
    "resolved_known": "epoch",
    "claim": "owner epoch",
    "claim_known": "epoch",
    "handoff": "epoch",
    "restore": "epoch view",
    "installed": "epoch view",
    "initial_upload": "epoch view",
    "upload": "epoch view",
    "stored": "epoch view",
    "invoke": "op write",
    "handle": "op epoch view",
    "check_start": "seq epoch ids",
    "check_read": "seq epoch owner passed",
    "check_response": "seq",
    "reply": "seq epoch op view",
    "finish": "seq",
    "fence": "",
    "route": "owner",
}
DEFAULTS = dict(
    owner=0, epoch=0, op=0, seq=0, write=False, passed=False, view=[], ids=[]
)


class Failure(Exception):
    pass


def run(args, *, cwd=ROOT, check=True, timeout=300):
    p = subprocess.run(
        list(map(str, args)),
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if check and p.returncode:
        raise Failure(" ".join(map(str, args)) + "\n" + p.stdout + p.stderr)
    return p


def natural(x):
    return type(x) is int and 0 <= x < 2**64


def parse_journal(data):
    if (
        not isinstance(data, dict)
        or data.get("format") != "temperd-observations-v1"
        or not isinstance(data.get("actor"), str)
        or not data["actor"]
    ):
        raise Failure("unknown observation format or missing actor")
    steps = data.get("steps")
    events = data.get("observations")
    if not natural(steps) or not isinstance(events, list) or not events:
        raise Failure("expected a nonempty observation journal")
    last = 0
    for i, event in enumerate(events):
        if not isinstance(event, dict) or not isinstance(event.get("kind"), str):
            raise Failure(f"observation {i}: expected a tagged record")
        k = event["kind"]
        if k not in FIELDS or set(event) != {
            "kind",
            "node",
            "step",
            *FIELDS[k].split(),
        }:
            raise Failure(f"observation {i}: unsupported kind or fields: {event!r}")
        if not natural(event["step"]) or not max(1, last) <= event["step"] <= steps:
            raise Failure(f"observation {i}: invalid native step")
        if not natural(event["node"]) or event["node"] not in (
            (0,) if k == "tick" else (1, 2)
        ):
            raise Failure(f"observation {i}: invalid model node")
        for field in FIELDS[k].split():
            value = event[field]
            if field in ("write", "passed"):
                ok = type(value) is bool
            elif field in ("view", "ids"):
                ok = isinstance(value, list) and all(map(natural, value))
                if field == "ids" and ok:
                    ok = len(value) == len(set(value))
            else:
                ok = natural(value)
                if field == "epoch" and ok and value > 3:
                    raise Failure(
                        f"observation {i}: epoch {value} exceeds model bound 3"
                    )
            if not ok:
                raise Failure(f"observation {i}: invalid {field}")
        last = event["step"]
    return events


def fact(event):
    values = {**DEFAULTS, **event}
    # Only validated integers/booleans/lists and an allowlisted kind enter Quint source.
    args = [f"kind: {json.dumps(event['kind'])}", f"node: {event['node']}"]
    for key in DEFAULTS:
        value = values[key]
        literal = (
            "Set(" + ",".join(map(str, value)) + ")"
            if key == "ids"
            else json.dumps(value)
        )
        args.append(f"{key}: {literal}")
    return "{ " + ", ".join(args) + " }"


def checked_run(name, events):
    ids = sorted(
        {e["op"] for e in events if "op" in e}
        | {i for e in events for i in e.get("ids", [])}
    )
    lines = [f"  run {name} = begin(Set({','.join(map(str,ids))}))"]
    lines.extend(
        f"    .then(checked({fact(e)})) // Rust step {e['step']}" for e in events
    )
    return "\n".join(lines)


def quint_tests(directory, cases):
    spec = directory / "captured.qnt"
    spec.write_text(
        'module captured {\n  import observations.* from "./observations"\n'
        + "\n".join(checked_run(f"trace{i}Test", c) for i, c in enumerate(cases))
        + "\n}\n"
    )
    with cores(1):
        p = run(
            ["quint", "test", spec, "--max-samples=1", "--seed=1", "--verbosity=2"],
            check=False,
        )
    log = p.stdout + p.stderr
    (directory / "quint.log").write_text(log)
    if not p.returncode and f"{len(cases)} passing" in log:
        return True
    if p.returncode and "failed after" in log and "Error [QNT508]" in log:
        return False
    raise Failure(f"Quint did not execute all {len(cases)} trace tests:\n{log}")


def setup(directory):
    directory.mkdir(parents=True, exist_ok=True)
    for module in ("ownership", "observations"):
        shutil.copyfile(ROOT / "models" / f"{module}.qnt", directory / f"{module}.qnt")


def validate(directory, paths):
    setup(directory)
    cases = [parse_journal(json.loads(p.read_text())) for p in paths]
    if quint_tests(directory, cases):
        print(
            f"Quint accepted {len(cases)} Rust journals ({sum(map(len,cases))} observations)",
            flush=True,
        )
        return
    # Diagnose a failing batch with the smallest failing prefix. All assertions
    # use explicit action parameters, so validation needs no randomized search.
    for path, case in zip(paths, cases):
        if quint_tests(directory, [case]):
            continue
        low, high = 0, len(case)
        while low + 1 < high:
            mid = (low + high) // 2
            if quint_tests(directory, [case[:mid]]):
                low = mid
            else:
                high = mid
        quint_tests(directory, [case[:high]])
        e = case[high - 1]
        raise Failure(
            f"{path}: rejected observation {high} at Rust step {e['step']}: {e}; see {directory/'quint.log'}"
        )
    raise Failure("Quint batch failure could not be reproduced")


def dump(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def build():
    run(["cargo", "build", "--locked", "-p", "temperd-dst", "--bins"], timeout=1800)


def generate(args, model):
    """Quint writes one ITF file per sampled schedule."""
    model.mkdir()
    plan = [
        ("mbtInit", args.traces, 26),
        ("lateInit", 1, 34),
        ("raceInit", args.traces, 30),
    ]
    def one(job):
        init, count, depth = job
        run(
            [
                "quint",
                "run",
                "models/mbt.qnt",
                f"--init={init}",
                "--step=mbtStep",
                "--invariant=safety",
                f"--seed={args.seed}",
                "--backend=rust",
                "--n-threads=1",
                f"--max-steps={depth}",
                f"--n-traces={count}",
                f"--max-samples={count}",
                f"--out-itf={model}/{init}-{{seq}}.itf.json",
            ]
        )

    in_parallel(one, plan, per_item=1)
    traces = sorted(model.glob("*.itf.json"))
    expected = sum(count for _, count, _ in plan)
    if len(traces) != expected:
        raise Failure(f"expected {expected} ITF files, got {len(traces)}")
    return traces


def capture(work, names):
    def one(name):
        label = name.replace(":", "-")
        schedule = work / f"{label}.schedule.json"
        journal = work / f"{label}.observations.json"
        run([BINARY, "capture", name, schedule, journal])
        return journal

    return in_parallel(one, names, per_item=1)


def rust_rejects_false_model_state(traces, work):
    """A valid model action with a false poststate must fail in the Rust driver."""
    bad = json.loads(traces[0].read_text())
    frame = next(s for s in bad["states"] if s["driver"]["name"] == "claimCAS")
    frame["s"]["owner"] = {"#bigint": "1"}
    mutant = work / "wrong-owner.itf.json"
    dump(mutant, bad)
    result = run([BINARY, "drive", mutant], check=False)
    if not result.returncode or "S3 owner and epoch: expected" not in result.stderr:
        raise Failure("Rust failed to detect the wrong model owner: " + result.stderr)
    (work / "wrong-owner.log").write_text(result.stderr)


def quint_rejects_false_facts(work):
    """late-read has a passing GET delayed past takeover and a later read on the
    old owner. Claim that read was released by the old GET, and separately
    corrupt a returned history."""
    good = json.loads((work / "late-read.observations.json").read_text())
    events = good["observations"]
    late = next(e for e in events if e["kind"] == "handle" and e["op"] == 3)
    index = next(
        i
        for i, e in enumerate(events)
        if e["kind"] == "reply" and e["node"] == 1 and e["step"] >= late["step"]
    )
    stale = copy.deepcopy(good)
    stale["observations"].insert(
        index + 1, {**events[index], "op": late["op"], "view": late["view"]}
    )
    wrong = copy.deepcopy(good)
    wrong_index = next(i for i, e in enumerate(events) if e["kind"] == "reply")
    wrong["observations"][wrong_index]["view"] = [999]
    def one(job):
        label, data, first_invalid = job
        dump(work / f"{label}.observations.json", data)
        directory = work / label
        setup(directory)
        faulty = parse_journal(data)
        if not quint_tests(directory, [faulty[:first_invalid]]):
            raise Failure(f"{label}: valid prefix unexpectedly rejected")
        if quint_tests(directory, [faulty[: first_invalid + 1]]):
            raise Failure(f"Quint accepted the {label} negative control")

    in_parallel(one, [("stale-reply", stale, index + 1), ("wrong-view", wrong, wrong_index)])


def quint_rejects_faulty_rust(work):
    """Real Rust runs with an injected defect and the audit in record-only mode.
    No fact here is edited, so trace validation has to find the defect itself."""
    def one(fault):
        journal = work / f"{fault}.observations.json"
        run([BINARY, "capture-fault", fault, work / f"{fault}.schedule.json", journal])
        directory = work / fault
        setup(directory)
        if quint_tests(directory, [parse_journal(json.loads(journal.read_text()))]):
            raise Failure(f"Quint accepted a Rust run with the {fault} defect")

    in_parallel(one, ("forged-check", "unchecked-read"))


def check(args, work):
    build()
    names = [str(s) for s in range(args.rust_traces)]
    names += [f"race:{s}" for s in range(args.rust_traces)]
    names += ["lost-claim", "late-read", "late-upload"]
    dump(
        work / "generation.json",
        {
            "quint": run(["quint", "--version"]).stdout.strip(),
            "model_seed": args.seed,
            "model_traces": args.traces,
            "rust_runs": names,
        },
    )
    traces = generate(args, work / "model")
    print(run([BINARY, "drive", *traces]).stdout.strip(), flush=True)
    validate(work / "valid", capture(work, names))
    rust_rejects_false_model_state(traces, work)
    quint_rejects_false_facts(work)
    quint_rejects_faulty_rust(work)
    print(
        "Rejected all five negative controls (wrong owner, stale reply, wrong returned history, "
        "forged check, unchecked read)."
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, default=TARGET / "conformance")
    sub = p.add_subparsers(dest="command", required=True)
    both = sub.add_parser("check")
    both.add_argument("--seed", type=int, default=43)
    both.add_argument("--traces", type=int, default=32)
    both.add_argument("--rust-traces", type=int, default=8)
    v = sub.add_parser("validate")
    v.add_argument("journals", nargs="+", type=Path)
    r = sub.add_parser("from-rust")
    r.add_argument("schedule", type=Path)
    r.add_argument("--actor", default="account-42")
    args = p.parse_args()
    if args.command == "check" and min(args.traces, args.rust_traces) < 1:
        p.error("trace counts must be positive")
    args.out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="run-", dir=args.out)).resolve()
    print(f"Artifacts: {work}", flush=True)
    if args.command == "check":
        check(args, work)
    elif args.command == "validate":
        validate(work, args.journals)
    else:
        build()
        journal = work / "observations.json"
        run([BINARY, "observe", args.schedule, journal, args.actor])
        validate(work, [journal])


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError, subprocess.TimeoutExpired) as e:
        sys.exit(str(e))
