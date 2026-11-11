#!/usr/bin/env python3
"""Run temperd's Postgres tests, each in a process of its own, one at a time, against a throwaway container.

    python3 scripts/postgres_tests.py --smoke [--hold SECONDS]
    python3 scripts/postgres_tests.py [--package PKG] [--test [PKG/]FILE ...] [--filter TEXT]
                                      [--include-ignored] [--repeat N] [--profile timed|dev]
                                      [--out DIR] [--prefix NAME-] [--keep]
    python3 scripts/postgres_tests.py ctl CONTAINER pause|resume|stop|restart

The first form starts a uniquely named Postgres 16 container published only on 127.0.0.1, opens one
connection to it and asks `select 1`, then removes the container. The second form does the same, then
builds and runs the named test files one test at a time, each in its own process, and reads each test's
own result line (`test result: ok. 1 passed; ...`), not an exit code. `--package` (default
`temperd-runtime`) is the crate the files belong to; `--test PKG/FILE` overrides it for one file. The
container is removed when the run ends, after a failed run, and after SIGINT or SIGTERM. The runner does
not create the `objects` table: the store crate's own create call does that.

What a test sees
----------------
These environment variables are set for every test process.

  TEMPERD_POSTGRES_URL        postgres://postgres@127.0.0.1:PORT/postgres. Trust authentication, so no
                              password. The host port is fixed for the container's whole life, so the URL
                              stays good across `stop` and `restart`.
  TEMPERD_POSTGRES_CONTAINER  The container's name.
  TEMPERD_POSTGRES_CTL        The command prefix for the three calls below, already quoted for a shell.
                              A test runs `sh -c "$TEMPERD_POSTGRES_CTL pause"`, or builds the argument
                              list by splitting the string on spaces (it holds no space inside a word).
  TMPDIR                      A scratch directory of this run's own, removed with the container.

The three calls (and the resume that ends a pause)
--------------------------------------------------
Each is `python3 scripts/postgres_tests.py ctl CONTAINER VERB`, and each prints one line and exits 0
once the container is in the state the verb names, or exits 1 with a message when it is not reached
within 60 s. The same code is importable as `postgres_tests.pause(name)`, `resume(name)`, `stop(name)`
and `restart(name)`.

  pause CONTAINER    `docker pause`. Waits until the container's state is `paused`. The server process
                     is frozen, not stopped: open connections stay open and every request hangs, as in
                     a stalled VM. TCP connects to the published port still succeed (the kernel
                     accepts them); nothing answers.
  resume CONTAINER   `docker unpause`. Waits until the state is `running` and the server accepts a
                     connection and answers `select 1`. A no-op, and exit 0, if the container is not
                     paused. A test that paused must call this, or the runner will: the runner
                     unpauses the container before it removes it, and before each next test.
  stop CONTAINER     `docker stop -t 0`: SIGKILL, with no clean shutdown. Waits until the state is
                     `exited`. Every open connection drops. The data stays in the container, so
                     recovery runs on the next start, as after a crash.
  restart CONTAINER  `docker start`, on a stopped container. Waits until the server accepts a
                     connection and answers `select 1`; that includes crash recovery. The port and so
                     the URL are the same as before. A no-op, and exit 0, if the container is running.

The runner restores the container before each test starts (unpause if paused, start if stopped), so a
test that failed halfway does not take the next one with it. It does not empty the database: a test
that needs a clean table says so with its own key prefix or drops the table itself.

Two copies side by side
-----------------------
The container name is `PREFIX` + process id + a random suffix, the host port is one the kernel gave a
free listener (and the start is retried on another if a second copy grabbed it first), and the scratch
directory is `$TMPDIR/temperd-pg-NAME`. `--prefix` defaults to `temperd-pg-`; a person who needs their own
names passes another. The runner only ever stops or removes the container it started.

Not part of `scripts/check.sh` or `check_fast.py`. A pass here shows temperd against Postgres 16 in one
container on one machine: no replica, no Patroni, no connection pool, no network between client and
server.
"""

import argparse
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
IMAGE = "registry.ddbuild.io/images/mirror/postgres:16"
LABEL = "temperd-postgres=1"
WAIT = 60


class Interrupted(Exception):
    """SIGINT or SIGTERM arrived."""


# ---- The container ----


def docker(*args, check=True):
    return subprocess.run(["docker", *args], check=check, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def state(name):
    p = docker("inspect", "-f", "{{.State.Status}}", name, check=False)
    return p.stdout.strip() if p.returncode == 0 else "missing"


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def host_port(name):
    out = docker("inspect", "-f", '{{(index (index .NetworkSettings.Ports "5432/tcp") 0).HostPort}}', name).stdout
    return int(out.strip())


def url_for(port):
    return f"postgres://postgres@127.0.0.1:{port}/postgres"


def _recv(sock, n):
    data = b""
    while len(data) < n:
        chunk = sock.recv(n - len(data))
        if not chunk:
            raise OSError("connection closed")
        data += chunk
    return data


def select_one(port, timeout=3.0):
    """One real connection over the wire protocol: startup, trust auth, `select 1`, terminate."""
    with socket.create_connection(("127.0.0.1", port), timeout=timeout) as s:
        s.settimeout(timeout)
        params = b"user\0postgres\0database\0postgres\0\0"
        s.sendall(struct.pack("!II", 8 + len(params), 196608) + params)

        def messages():
            while True:
                kind = _recv(s, 1)
                (length,) = struct.unpack("!I", _recv(s, 4))
                yield kind, _recv(s, length - 4)

        for kind, body in messages():
            if kind == b"E":
                raise OSError(f"server error: {body!r}")
            if kind == b"R" and struct.unpack("!I", body[:4])[0] != 0:
                raise OSError("the server asked for a password")
            if kind == b"Z":
                break
        q = b"select 1\0"
        s.sendall(b"Q" + struct.pack("!I", 4 + len(q)) + q)
        row = None
        for kind, body in messages():
            if kind == b"E":
                raise OSError(f"server error: {body!r}")
            if kind == b"D":
                row = body
            if kind == b"Z":
                break
        s.sendall(b"X" + struct.pack("!I", 4))
        if row is None or not row.endswith(b"1"):
            raise OSError(f"select 1 answered {row!r}")


def wait_state(name, wanted):
    deadline = time.time() + WAIT
    while time.time() < deadline:
        if state(name) == wanted:
            return
        time.sleep(0.1)
    raise RuntimeError(f"{name} did not reach state {wanted} within {WAIT} s (it is {state(name)})")


def wait_serving(name):
    port = host_port(name)
    deadline = time.time() + WAIT
    last = None
    while time.time() < deadline:
        if state(name) == "running":
            try:
                select_one(port)
                return
            except OSError as e:
                last = e
        time.sleep(0.2)
    raise RuntimeError(f"{name} did not answer `select 1` within {WAIT} s: {last}")


def pause(name):
    docker("pause", name)
    wait_state(name, "paused")


def resume(name):
    if state(name) == "paused":
        docker("unpause", name)
    wait_serving(name)


def stop(name):
    docker("stop", "-t", "0", name)
    wait_state(name, "exited")


def restart(name):
    if state(name) != "running":
        docker("start", name)
    wait_serving(name)


def restore(name):
    """Put the container back as a test expects to find it."""
    if state(name) == "paused":
        docker("unpause", name)
    if state(name) == "exited":
        docker("start", name)
    wait_serving(name)


def start_container(name, scratch):
    """Start the container on a port nobody else holds. Retry on another if a second copy took it."""
    last = ""
    for _ in range(10):
        port = free_port()
        p = docker("run", "-d", "--name", name, "--label", LABEL, "-p", f"127.0.0.1:{port}:5432",
                   "-e", "POSTGRES_HOST_AUTH_METHOD=trust", "-e", "POSTGRES_DB=postgres", IMAGE, check=False)
        if p.returncode == 0:
            return port
        last = p.stderr
        docker("rm", "-f", name, check=False)
        if "address already in use" not in last and "port is already allocated" not in last:
            break
    sys.exit(f"the container did not start: {last.strip()}")


# ---- The tests ----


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


def build(package, test, profile, env):
    flags = ["-p", package, "--test", test] + (["--profile", profile] if profile != "dev" else [])
    p = subprocess.run(["cargo", "test", *flags, "--locked", "--no-run", "--message-format=json-render-diagnostics"],
                       cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
    if p.returncode:
        sys.exit(f"the test {test} did not build")
    for line in p.stdout.splitlines():
        m = json.loads(line)
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"] \
                and m["target"]["name"] == test:
            return m["executable"]
    sys.exit(f"no test executable for {test}")


def listed(exe, ignored):
    flags = ["--list", "--format=terse"] + (["--ignored"] if ignored else [])
    out = subprocess.run([exe, *flags], stdout=subprocess.PIPE, text=True, check=True).stdout
    return [line.removesuffix(": test") for line in out.splitlines() if line.endswith(": test")]


def run_one(exe, name, ignored, env, out_dir, attempt, cwd):
    start = time.time()
    flags = [name, "--exact", "--nocapture"] + (["--ignored"] if ignored else [])
    # A session of its own, so an interrupt can take the whole test process group down.
    proc = subprocess.Popen([exe, *flags], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, start_new_session=True)
    try:
        output, _ = proc.communicate()
    except BaseException:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except OSError:
            pass
        proc.wait()
        raise
    took = time.time() - start
    verdict = result_of(output)
    (out_dir / f"{name}.{attempt}.log").write_text(output)
    print(f"{verdict:12} {took:8.1f} s  {name}", flush=True)
    return verdict, took


def with_container(prefix, keep, body):
    """Start a container, run `body(name, port, scratch)`, and remove the container however it ends."""
    name = f"{prefix}{os.getpid()}-{secrets.token_hex(3)}"
    scratch = Path(tempfile.gettempdir()) / f"temperd-pg-{name}"
    scratch.mkdir(parents=True, exist_ok=False)

    def interrupt(signum, _frame):
        raise Interrupted(signal.Signals(signum).name)

    old = {s: signal.signal(s, interrupt) for s in (signal.SIGINT, signal.SIGTERM)}
    started = False
    try:
        try:
            started = True
            port = start_container(name, scratch)
            wait_serving(name)
            print(f"container {name} on 127.0.0.1:{port}", flush=True)
            return body(name, port, scratch)
        except Interrupted as e:
            print(f"interrupted by {e}", flush=True)
            return 130
    finally:
        # Ignore a second signal while cleaning up: the container must go.
        for s in old:
            signal.signal(s, signal.SIG_IGN)
        if started:
            if keep:
                print(f"left running: {name}")
            else:
                docker("rm", "-f", name, check=False)
                gone = state(name) == "missing"
                print(f"container {name} {'removed' if gone else 'NOT REMOVED'}", flush=True)
        shutil.rmtree(scratch, ignore_errors=True)
        for s, h in old.items():
            signal.signal(s, h)


def smoke(name, port, scratch, hold=0):
    select_one(port)
    time.sleep(hold)
    print(f"smoke: select 1 answered over the wire on {url_for(port)}", flush=True)
    return 0


def run_tests(args):
    def body(name, port, scratch):
        env = {k: v for k, v in os.environ.items() if not k.startswith("PG")}
        env.update(
            TEMPERD_POSTGRES_URL=url_for(port),
            TEMPERD_POSTGRES_CONTAINER=name,
            TEMPERD_POSTGRES_CTL=f"python3 {Path(__file__).resolve()} ctl {name}",
            TMPDIR=str(scratch),
        )
        env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
        out_dir = Path(args.out)
        out_dir.mkdir(parents=True, exist_ok=True)
        results, failures = [], 0
        for spec in args.test or []:
            package, _, file = spec.rpartition("/")
            package = package or args.package
            # Build with the caller's TMPDIR, not the scratch one, so a scratch removal cannot hurt the build.
            exe = build(package, file, args.profile, dict(env, TMPDIR=os.environ.get("TMPDIR", tempfile.gettempdir())))
            ignored = set(listed(exe, True))
            names = [n for n in listed(exe, False) if args.filter in n and (args.include_ignored or n not in ignored)]
            for test in names:
                for attempt in range(args.repeat):
                    restore(name)
                    verdict, took = run_one(exe, test, test in ignored, env, out_dir, str(attempt), ROOT)
                    results.append({"file": file, "test": test, "attempt": attempt, "verdict": verdict, "s": round(took, 1)})
                    failures += verdict != "passed"
        (out_dir / "results.json").write_text(json.dumps(results, indent=1))
        passed = sum(r["verdict"] == "passed" for r in results)
        print(f"{passed} of {len(results)} test runs passed. Logs: {out_dir}", flush=True)
        if not args.test:
            smoke(name, port, scratch)
        return 1 if failures else 0

    return with_container(args.prefix, args.keep, body)


def ctl(argv):
    parser = argparse.ArgumentParser(prog="postgres_tests.py ctl")
    parser.add_argument("container")
    parser.add_argument("verb", choices=["pause", "resume", "stop", "restart"])
    a = parser.parse_args(argv)
    try:
        {"pause": pause, "resume": resume, "stop": stop, "restart": restart}[a.verb](a.container)
    except (RuntimeError, subprocess.CalledProcessError) as e:
        print(f"{a.verb} {a.container}: FAILED: {getattr(e, 'stderr', None) or e}", file=sys.stderr)
        return 1
    print(f"{a.verb} {a.container}: ok, now {state(a.container)}")
    return 0


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "ctl":
        return ctl(sys.argv[2:])
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--smoke", action="store_true", help="start, connect once, remove: no tests")
    parser.add_argument("--package", default="temperd-runtime")
    parser.add_argument("--test", action="append", help="a test file, as [PKG/]FILE")
    parser.add_argument("--filter", default="")
    parser.add_argument("--include-ignored", action="store_true")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--profile", default="timed", help="timed, as the gate builds real-time tests, or dev")
    parser.add_argument("--out", default=None)
    parser.add_argument("--prefix", default="temperd-pg-", help="container name prefix")
    parser.add_argument("--hold", type=float, default=0, help="with --smoke, wait this many seconds before removing")
    parser.add_argument("--keep", action="store_true", help="leave the container running")
    args = parser.parse_args()
    if args.out is None:
        args.out = str(Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / f"postgres-runs-{os.getpid()}")
    if args.smoke:
        return with_container(args.prefix, args.keep, lambda n, p, d: smoke(n, p, d, args.hold))
    return run_tests(args)


if __name__ == "__main__":
    sys.exit(main())
