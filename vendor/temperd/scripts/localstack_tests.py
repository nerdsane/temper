#!/usr/bin/env python3
"""Run temperd's LocalStack tests, each in a process of its own, one at a time.

    python3 scripts/localstack_tests.py [--test FILE ...] [--filter TEXT] [--include-ignored]
                                        [--repeat N] [--out DIR] [--keep] [--port N] [--name NAME]

This starts a uniquely named LocalStack container published only on 127.0.0.1, creates what the tests
need, runs them at the `timed` profile as the gate runs its real-time tests, reads each test's own result
line rather than an exit code, and removes the container. Credentials are dummies, and every AWS setting
that could send a request elsewhere is cleared. It is not part of `scripts/check.sh` or `check_fast.py`.

`--contract` runs `crates/s3/tests/real_s3.rs` as written, then twice through a
proxy that sabotages it. Each sabotaged run must fail at the check it attacks.

LocalStack imitates S3: a pass here does not show that AWS behaves the same, and a time here says nothing
about real storage.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import threading
import time
import urllib.request

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
IMAGE = "registry.ddbuild.io/images/mirror/localstack/localstack:4.2.0"
FILES = ["localstack", "localstack_faults", "localstack_size", "localstack_load"]


def base_env():
    env = {k: v for k, v in os.environ.items() if not k.startswith("AWS_")}
    env.update(
        AWS_ACCESS_KEY_ID="test",
        AWS_SECRET_ACCESS_KEY="test",
        AWS_REGION="us-east-1",
        AWS_EC2_METADATA_DISABLED="true",
        AWS_CONFIG_FILE="/dev/null",
        AWS_SHARED_CREDENTIALS_FILE="/dev/null",
    )
    env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
    return env


def start_container(name, port):
    subprocess.run(
        ["docker", "run", "-d", "--name", name, "--label", "temperd-localstack=1", "-p", f"127.0.0.1:{port}:4566",
         "-e", "SERVICES=s3", "-e", "EAGER_SERVICE_LOADING=1", IMAGE],
        check=True, stdout=subprocess.DEVNULL)
    deadline = time.time() + 120
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/_localstack/health", timeout=2) as r:
                if json.load(r)["services"].get("s3") in ("available", "running"):
                    return
        except OSError:
            pass
        time.sleep(1)
    sys.exit("LocalStack did not come up")


def build(flags, env):
    p = subprocess.run(["cargo", "test", *flags, "--locked", "--no-run", "--message-format=json-render-diagnostics"],
                       cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
    if p.returncode:
        sys.exit("the tests did not build")
    found = {}
    for line in p.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
            found[m["target"]["name"]] = m["executable"]
    return found


def result_of(output):
    """What the test itself says, from its result line."""
    m = re.search(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored", output)
    if not m:
        return "no result line"
    if int(m.group(2)) == 1:
        return "passed"
    if int(m.group(3)) == 1:
        return "FAILED"
    return "ran nothing"


def listed(exe, ignored):
    flags = ["--list", "--format=terse"] + (["--ignored"] if ignored else [])
    out = subprocess.run([exe, *flags], stdout=subprocess.PIPE, text=True, check=True).stdout
    return [line.removesuffix(": test") for line in out.splitlines() if line.endswith(": test")]


def run_one(exe, name, ignored, env, out_dir, attempt, cwd=ROOT):
    start = time.time()
    flags = [name, "--exact", "--nocapture"] + (["--ignored"] if ignored else [])
    p = subprocess.run([exe, *flags], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    took = time.time() - start
    verdict = result_of(p.stdout)
    (out_dir / f"{name}.{attempt}.log").write_text(p.stdout)
    print(f"{verdict:12} {took:8.1f} s  {name}", flush=True)
    return verdict, took, p.stdout


# ---- The contract and its sabotaged runs ----


def sabotage_proxy(upstream, strip):
    """A proxy that takes these headers off every request, and otherwise moves bytes."""
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", 0))
    listener.listen(64)

    def relay(a, b):
        try:
            while data := a.recv(65536):
                b.sendall(data)
        except OSError:
            pass
        finally:
            for s in (a, b):
                try:
                    s.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass

    def requests(client, server):
        buffer = b""
        try:
            while True:
                while b"\r\n\r\n" not in buffer:
                    data = client.recv(65536)
                    if not data:
                        server.shutdown(socket.SHUT_WR)
                        return
                    buffer += data
                head, buffer = buffer.split(b"\r\n\r\n", 1)
                lines = head.split(b"\r\n")
                kept = [l for l in lines if l.split(b":")[0].strip().lower() not in strip]
                server.sendall(b"\r\n".join(kept) + b"\r\n\r\n")
                length = next((int(l.split(b":")[1]) for l in lines if l.lower().startswith(b"content-length:")), 0)
                body = buffer[:length]
                buffer = buffer[length:]
                while len(body) < length:
                    data = client.recv(65536)
                    if not data:
                        return
                    server.sendall(body)
                    length -= len(body)
                    body = data[:length]
                    buffer = data[length:]
                server.sendall(body)
        except OSError:
            pass

    def serve():
        while True:
            client, _ = listener.accept()
            server = socket.create_connection(upstream)
            threading.Thread(target=requests, args=(client, server), daemon=True).start()
            threading.Thread(target=relay, args=(server, client), daemon=True).start()

    threading.Thread(target=serve, daemon=True).start()
    return listener.getsockname()[1]


def contract(port, env, out_dir):
    bucket = "temperd-contract"
    urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/{bucket}", method="PUT"), timeout=10)
    env = dict(env, TEMPERD_S3_TEST_BUCKET=bucket)
    exe = build(["-p", "temperd-s3", "--test", "real_s3"], env)["real_s3"]
    name = "conditional_writes_checksums_and_listing_behave_as_the_store_contract_says"
    cwd = ROOT / "crates" / "s3"
    outcomes = {}
    plain = dict(env, AWS_ENDPOINT_URL=f"http://127.0.0.1:{port}")
    for i in range(3):
        outcomes[f"as written, run {i + 1}"] = (run_one(exe, name, False, plain, out_dir, f"plain{i}", cwd), None)
    attacks = {
        "without conditions": ({b"if-match", b"if-none-match"}, "left: Stored"),
        "without checksums": ({b"x-amz-checksum-sha256"}, "assertion failed: matches!(s3.execute(&bad).await, Response::Failed(_))"),
    }
    for label, (strip, expected) in attacks.items():
        proxy = sabotage_proxy(("127.0.0.1", port), strip)
        attacked = dict(env, AWS_ENDPOINT_URL=f"http://127.0.0.1:{proxy}")
        outcomes[label] = (run_one(exe, name, False, attacked, out_dir, label.replace(" ", "-"), cwd), expected)
    failures = 0
    for label, ((verdict, _, output), expected) in outcomes.items():
        if expected is None:
            ok = verdict == "passed"
        else:
            ok = verdict == "FAILED" and expected in output
        failures += not ok
        print(f"contract, {label}: {verdict}, {'as it should' if ok else 'NOT AS IT SHOULD'}", flush=True)
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--test", action="append", choices=FILES)
    parser.add_argument("--contract", action="store_true")
    parser.add_argument("--filter", default="")
    parser.add_argument("--include-ignored", action="store_true")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--out", default=str(ROOT / "target" / "localstack-runs"))
    parser.add_argument("--port", type=int, default=45670, help="0 picks a free one")
    parser.add_argument("--profile", default="timed", help="timed, as the gate builds real-time tests, or dev")
    parser.add_argument("--copies", type=int, default=1, help="run this many copies of each test at once, on one server")
    parser.add_argument("--keep", action="store_true", help="leave the container running")
    parser.add_argument("--name", help="the container's name, temperd-ls-PID unless given")
    args = parser.parse_args()

    name = args.name or f"temperd-ls-{os.getpid()}"
    if args.port == 0:
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            args.port = s.getsockname()[1]
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    env = base_env()
    env.update(TEMPERD_LOCALSTACK_ENDPOINT=f"http://127.0.0.1:{args.port}", TEMPERD_LOCALSTACK_CONTAINER=name)
    failures = 0
    results = []
    start_container(name, args.port)
    try:
        if args.contract:
            failures += contract(args.port, env, out_dir)
        files = args.test if args.test else ([] if args.contract else FILES)
        for file in files:
            exe = build(["-p", "temperd-runtime", "--test", file, "--profile", args.profile], env)[file]
            # `--list` names every test, and `--ignored` narrows it to the ignored ones.
            ignored = set(listed(exe, True))
            names = [n for n in listed(exe, False) if args.filter in n and (args.include_ignored or n not in ignored)]
            for test in names:
                for attempt in range(args.repeat):
                    with ThreadPoolExecutor(args.copies) as pool:
                        runs = [(f"{attempt}" if c == 0 else f"{attempt}c{c}",
                                 pool.submit(run_one, exe, test, test in ignored, env, out_dir,
                                             f"{attempt}" if c == 0 else f"{attempt}c{c}"))
                                for c in range(args.copies)]
                        for label, run in runs:
                            verdict, took, _ = run.result()
                            results.append({"file": file, "test": test, "attempt": label, "verdict": verdict, "s": round(took, 1)})
                            failures += verdict != "passed"
    finally:
        if args.keep:
            print(f"left running: {name}")
        else:
            subprocess.run(["docker", "rm", "-f", name], stdout=subprocess.DEVNULL)
    (out_dir / "results.json").write_text(json.dumps(results, indent=1))
    passed = sum(r["verdict"] == "passed" for r in results)
    print(f"{passed} of {len(results)} test runs passed. Logs: {out_dir}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
