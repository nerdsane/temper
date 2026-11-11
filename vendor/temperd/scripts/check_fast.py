#!/usr/bin/env python3
"""Run every check of scripts/check.sh, with the parts that can run at once running at once.

The checks and their settings are the same as in check.sh. What changes is when they run:

    1. Static checks, and building the tests and the simulator.
    2. Every test and every small search, sharing the machine's cores through gate_jobs.py.
    3. The largest TLC searches, one after another on every core, once the rest has finished.
    4. The TLC search with a time limit, alone, because its reach depends on the cores it gets.
    5. The tests that use real threads and real time, one at a time, with nothing beside them.

One TLC compile server serves every run, because starting one takes about a third of a small run.

    python3 scripts/check_fast.py --out DIR [--cores N] [--only STAGE,STAGE] [--cache FOLDER]

Each stage's output is in DIR/STAGE.log, and DIR/stages.jsonl has its time and result. With --cache, a
stage whose inputs have not changed since it passed shows that pass, as scripts/gate_cache.py explains.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import gate_cache

ROOT = Path(__file__).resolve().parents[1]
CRATES = """-p temperd-probe -p temperd-ownership -p temperd-storage -p temperd-simdisk -p temperd-timers -p temperd-execution
-p temperd-dst -p temperd-s3 -p temperd-postgres -p temperd-loopback -p temperd-runtime -p temperd-messaging""".split()
# The linter sees these without their test targets, which use real threads, clocks and a HashMap on purpose.
ACTOR_CRATES = "-p temperd -p temperd-testing -p temperd-macros".split()
# temperd-macros has no tests to build, so these are what run_tests.py builds.
TESTED = [*CRATES, "-p", "temperd", "-p", "temperd-testing"]
FMT = ["cargo", "fmt", *CRATES, *ACTOR_CRATES, "--", "--check"]
CLIPPY = ["cargo", "clippy", *CRATES, *ACTOR_CRATES, "--all-targets", "--", "-D", "warnings"]
FORMS = """forms=$(cd scripts/spawn_forms && cargo determinism check 2>&1 | grep -c '^error: call to nondeterministic' || true)
echo forms=$forms; [ "$forms" = 15 ]"""
LINTS = (f"{' '.join(['cargo', 'determinism', 'check', *CRATES, '--all-targets'])} && "
         f"{' '.join(['cargo', 'determinism', 'check', *ACTOR_CRATES])} && cargo determinism check && {FORMS}")
BUILD_TIMED = """cargo test -p temperd-runtime --test real_threads --test messaging --test tonic_behaviour --test node_start --test node_listing --profile timed --locked --no-run &&
cargo test -p temperd --test transfer --test design_example --test memory_store --profile timed --locked --no-run &&
cargo test -p temperd-testing --test outside --profile timed --locked --no-run &&
cargo test -p temperd-postgres --test statements --test faults --profile timed --locked --no-run"""
PHASES = [
    [("fmt", FMT), ("opt_outs", ["bash", "scripts/check_opt_outs.sh"]),
     # Each has its own build folder, because cargo lets one build at a time use a folder.
     ("clippy", CLIPPY, "clippy"), ("determinism", ["bash", "-c", LINTS], "lints"),
     ("api_compile_tests", ["python3", "scripts/api_compile_tests.py"]),
     ("build", ["bash", "-c", f"cargo test {' '.join(TESTED)} --locked --no-run && cargo build --locked -p temperd-dst --bins && cargo build --locked -p temperd-testing --bins"]),
     ("build_timed", ["bash", "-c", BUILD_TIMED])],
    [("cargo_test_free", ["python3", "scripts/run_tests.py", "--lane", "free", "--json", "{out}/tests_free.json", "--output-dir", "{out}/test-output"]),
     ("conformance", ["python3", "scripts/conformance.py", "check"]),
     ("storage_models", ["python3", "scripts/storage_models.py"]),
     ("storage_conformance", ["python3", "scripts/storage_conformance.py"]),
     ("execution_models", ["python3", "scripts/execution_models.py"]),
     ("execution_conformance", ["python3", "scripts/execution_conformance.py"]),
     ("messaging_models_scenarios", ["python3", "scripts/messaging_models.py", "--only", "scenarios"]),
     ("messaging_models_races", ["python3", "scripts/messaging_models.py", "--only", "races", "--json", "{out}/tlc.jsonl"]),
     ("messaging_models_removals", ["python3", "scripts/messaging_models.py", "--only", "removals", "--json", "{out}/tlc.jsonl"]),
     ("messaging_models_ends", ["python3", "scripts/messaging_models.py", "--only", "ends", "--json", "{out}/tlc.jsonl"]),
     ("messaging_controls", ["python3", "scripts/messaging_controls.py", "--protocol-samples", "5000", "--seeds", "4", "--json", "{out}/messaging_controls.json"]),
     ("messaging_refinement", ["python3", "scripts/messaging_refinement.py"]),
     ("messaging_conformance", ["python3", "scripts/messaging_conformance.py"]),
     ("timers_models", ["python3", "scripts/timers_models.py"]),
     ("timers_conformance", ["python3", "scripts/timers_conformance.py"]),
     ("actor_conformance", ["python3", "scripts/actor_conformance.py"])],
    # TLC on its own fixed number of workers, so it takes no part in the sharing above.
    [("api_models", ["python3", "scripts/api_models.py", "--only", "scenarios,races"])],
    [("messaging_models_exhaustive", ["python3", "scripts/messaging_models.py", "--only", "exhaustive", "--json", "{out}/tlc.jsonl"])],
    [("messaging_models_ownership", ["python3", "scripts/messaging_models.py", "--only", "ownership", "--json", "{out}/tlc.jsonl"])],
    [("cargo_test_timed", ["python3", "scripts/run_tests.py", "--lane", "timed", "--json", "{out}/tests_timed.json", "--output-dir", "{out}/test-output"])],
]


def start_server(work):
    """One compile server for the gate. Each `quint verify` reaches it through --server-endpoint,
    which the wrapper in scripts/gate_bin adds from TLC_TEST_PORT."""
    port = int(os.environ.setdefault("TLC_TEST_PORT", "18830"))
    launcher = Path.home() / ".quint/apalache-dist-0.62.4/apalache/bin/apalache-mc"
    server = subprocess.Popen([launcher, "server", f"--port={port}"], cwd=work, stdin=subprocess.DEVNULL,
                              stdout=open(Path(work) / "server.log", "w"), stderr=subprocess.STDOUT, start_new_session=True)
    for _ in range(120):
        with socket.socket() as s:
            if s.connect_ex(("localhost", port)) == 0:
                return server
        time.sleep(0.5)
    sys.exit(f"the compile server did not start on port {port}")


def run_stage(stage, out, record, cache):
    name, command, *folder = stage
    value = gate_cache.key(name, command) if cache else None
    stored = gate_cache.lookup(cache, value) if value else None
    if stored is not None:
        (out / f"{name}.log").write_bytes(stored)
        record({"stage": name, "wall": 0, "exit": 0, "cached": value[:16], "t0": int(time.time())})
        return 0
    env = dict(os.environ)
    if folder:
        target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / folder[0]
        env["CARGO_TARGET_DIR"] = str(target)
    command = [part.format(out=out) for part in command]
    began = time.time()
    load = os.getloadavg()[0]
    with open(out / f"{name}.log", "w") as log:
        code = subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT).returncode
    if value and code == 0:
        gate_cache.remember(cache, value, (out / f"{name}.log").read_bytes())
    done = {"stage": name, "wall": round(time.time() - began, 1), "exit": code, "load_before": round(load, 2),
            "load_after": round(os.getloadavg()[0], 2), "t0": int(began)}
    record(done)
    return code


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--cores", type=int, default=os.cpu_count())
    p.add_argument("--only", help="run only these stages")
    p.add_argument("--cache", type=Path, help="reuse and store passing results in this folder")
    a = p.parse_args()
    a.out = a.out.resolve()
    a.out.mkdir(parents=True, exist_ok=True)
    only = set(a.only.split(",")) if a.only else None
    wrapper = shutil.which("quint")
    if wrapper is None or "TLC_TEST_PORT" not in Path(wrapper).read_text(errors="replace")[:2000]:
        os.environ["PATH"] = f"{ROOT / 'scripts/gate_bin'}:{os.environ['PATH']}"

    began = time.time()

    def record(done):
        print(json.dumps(done), flush=True)
        with open(a.out / "stages.jsonl", "a") as f:
            f.write(json.dumps(done) + "\n")

    with tempfile.TemporaryDirectory(prefix="gate-") as work:
        jobs = Path(work) / "jobs"
        os.mkfifo(jobs)
        holder = os.open(jobs, os.O_RDWR)
        os.write(holder, b"+" * a.cores)
        os.environ["GATE_JOBS"] = str(jobs)
        os.environ["GATE_CORES"] = str(a.cores)
        os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
        server = start_server(work)
        failed = 0
        try:
            for phase in PHASES:
                stages = [s for s in phase if only is None or s[0] in only]
                if not stages:
                    continue
                with ThreadPoolExecutor(len(stages)) as pool:
                    failed += sum(1 for code in pool.map(lambda s: run_stage(s, a.out, record, a.cache), stages) if code)
                if failed:
                    break
        finally:
            try:
                os.killpg(server.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            server.wait()
            os.close(holder)
    total = round(time.time() - began, 1)
    print(json.dumps({"total_wall": total, "failed": failed}), flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
