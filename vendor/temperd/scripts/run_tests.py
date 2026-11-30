#!/usr/bin/env python3
"""Run every Rust test in a process of its own, several at a time.

SQLite's default VFS and random generator are process-wide, and a simulator run must own them. A
process per test gives each run sole ownership, so tests need not take turns. The list of tests comes
from the test binaries, so nothing has to be kept in step with this script.

Tests that use real threads and real time run one at a time, built with the unoptimized `timed` profile.
Their load depends on how fast the code runs: one sends 79,032 messages unoptimized and 3.8 million
optimized, which is a different test. A busy machine also changes what they find, so a gate runs them
with nothing beside them.

    python3 scripts/run_tests.py [--lane free|timed|all] [--jobs N] [--json FILE] [--output-dir DIR] [-p CRATE ...]

The output has a line per test, and the exit code is nonzero if any test failed.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import threading
import time

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import cores

ROOT = Path(__file__).resolve().parents[1]
CRATES = """temperd-probe temperd-ownership temperd-storage temperd-simdisk temperd-execution temperd-dst
temperd-s3 temperd-postgres temperd-loopback temperd-runtime temperd-messaging temperd-timers temperd temperd-testing""".split()
# Test files whose tests use real threads and real time, by crate.
TIMED = {
    "temperd-runtime": {"real_threads", "messaging", "tonic_behaviour", "node_start", "node_listing"},
    "temperd": {"transfer", "real_threads", "design_example", "memory_store"},
    "temperd-testing": {"outside"},
    # These run against a Postgres container through scripts/postgres_tests.py. Here they have no
    # database, say that they were skipped, and pass.
    "temperd-postgres": {"statements", "faults"},
}


def timed_build(crate):
    return ["-p", crate, *(flag for target in sorted(TIMED[crate]) for flag in ("--test", target)), "--profile", "timed"]


def build(flags):
    """Build the tests and return (crate, kind and name of target, executable, crate folder)."""
    p = subprocess.run(["cargo", "test", *flags, "--locked", "--no-run", "--message-format=json-render-diagnostics"],
                       cwd=ROOT, stdout=subprocess.PIPE, text=True)
    if p.returncode:
        sys.exit("the tests did not build")
    found = []
    for line in p.stdout.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message.get("executable") and message["profile"]["test"]:
            target = message["target"]
            # A package named as its folder is has an id with no name in it: ".../crates/temperd#0.1.0".
            place, _, fragment = message["package_id"].partition("#")
            crate = fragment.split("@")[0] if "@" in fragment else place.rsplit("/", 1)[-1]
            folder = next(d for d in Path(target["src_path"]).parents if (d / "Cargo.toml").exists())
            found.append((crate, target["kind"][0], target["name"], message["executable"], str(folder)))
    return found


def listed(executable, cwd, ignored=False):
    flags = ["--list", "--format=terse"] + (["--ignored"] if ignored else [])
    out = subprocess.run([executable, *flags], cwd=cwd, stdout=subprocess.PIPE, text=True, check=True).stdout
    return [line[: -len(": test")] for line in out.splitlines() if line.endswith(": test")]


def run_one(test):
    crate, kind, target, executable, cwd, name, lane = test
    with cores(0 if lane == "timed" else 1):
        began = time.monotonic()
        p = subprocess.run([executable, "--exact", name, "--test-threads=1", "--nocapture"], cwd=cwd,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace",
                           env={**os.environ, "CARGO_MANIFEST_DIR": cwd, "CARGO_PKG_NAME": crate})
    return {"crate": crate, "kind": kind, "target": target, "test": name, "ok": p.returncode == 0, "lane": lane,
            "seconds": round(time.monotonic() - began, 2), "output": p.stdout}


def doc_tests(crates):
    """Doc tests have no binary of their own, so cargo runs them."""
    packages = [flag for crate in crates for flag in ("-p", crate)]
    p = subprocess.run(["cargo", "test", *packages, "--locked", "--doc", "--", "--test-threads=1"], cwd=ROOT,
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return p.returncode, p.stdout


def main():
    # A loaded actor holds about 7 files, and one test loads a thousand. A shell's usual soft limit of 1,024
    # fails it for a reason of the machine's, so each test runs with as many as this machine allows.
    _, most = resource.getrlimit(resource.RLIMIT_NOFILE)
    resource.setrlimit(resource.RLIMIT_NOFILE, (most, most))
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("-p", dest="crates", action="append")
    # Inside a gate, gate_jobs decides how many run at once.
    p.add_argument("--jobs", type=int, default=64 if os.environ.get("GATE_JOBS") else 12)
    p.add_argument("--lane", choices=["free", "timed", "all"], default="all")
    p.add_argument("--json", type=Path)
    p.add_argument("--output-dir", type=Path, help="keep each test's output here")
    a = p.parse_args()
    crates = a.crates or CRATES
    began = time.monotonic()
    targets = []
    if a.lane != "timed":
        targets += build([flag for crate in crates for flag in ("-p", crate)])
    if a.lane != "free":
        for crate in TIMED:
            targets += [(*t, "timed") for t in build(timed_build(crate))]
    print(f"built in {time.monotonic() - began:.0f}s", flush=True)
    began = time.monotonic()
    tests, ignored = [], []
    for crate, kind, target, executable, cwd, *timed in targets:
        lane = "timed" if timed else "free"
        if not timed and target in TIMED.get(crate, ()):
            continue
        tests += [(crate, kind, target, executable, cwd, name, lane) for name in listed(executable, cwd)]
        ignored += [(crate, kind, target, name) for name in listed(executable, cwd, ignored=True)]
    ignored_names = set(ignored)
    tests = [t for t in tests if (t[0], t[1], t[2], t[5]) not in ignored_names]
    results, lock = [], threading.Lock()
    failed = 0

    def finish(done):
        nonlocal failed
        with lock:
            results.append(done)
            state = "ok" if done["ok"] else "FAILED"
            print(f"test {done['crate']} {done['kind']} {done['target']} :: {done['test']} ... {state} {done['seconds']}s", flush=True)
            if a.output_dir:
                a.output_dir.mkdir(parents=True, exist_ok=True)
                (a.output_dir / f"{done['target']}--{done['test'].replace('::', '-')}.txt").write_text(done["output"])
            if not done["ok"]:
                failed += 1
                print(done["output"][-4000:], flush=True)
            done.pop("output")

    # The timed tests wait for the others, so nothing runs beside them.
    with ThreadPoolExecutor(a.jobs) as free:
        jobs = [free.submit(run_one, t) for t in tests if t[6] == "free"]
        for job in as_completed(jobs):
            finish(job.result())
    for t in tests:
        if t[6] == "timed":
            finish(run_one(t))
    code = 0
    if a.lane != "timed":
        code, log = doc_tests(crates)
        print(log, flush=True)
    for crate, kind, target, name in ignored:
        print(f"test {crate} {kind} {target} :: {name} ... ignored", flush=True)
    print(f"{len(results)} tests, {failed} failed, {len(ignored)} ignored, doc tests exit {code}, "
          f"ran in {time.monotonic() - began:.0f}s", flush=True)
    if a.json:
        a.json.write_text(json.dumps(sorted(results, key=lambda r: -r["seconds"]), indent=1))
    sys.exit(1 if failed or code else 0)


if __name__ == "__main__":
    main()
