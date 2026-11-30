#!/usr/bin/env python3
"""Run `quint verify` under limits that hold whatever happens to the script that asked for it.

`quint` starts TLC and an Apalache server as Java children. Killing `quint` alone leaves them running
with no parent, and TLC keeps writing its state queue. A limit kept by the calling script also ends
when that script is killed. So a watcher process, in a session of its own, keeps the limits. It starts
the run in a new process group and kills the whole group when any of these happens:

- the time limit passes;
- the run's folder grows past its size limit;
- the disk has less than SPARE_BYTES free;
- the caller dies, which the watcher sees as the end of the pipe it holds to the caller.

The run also ends with the group killed and its temp folder removed when it finishes normally, because
a finished `quint` may leave the server behind. `timeout` inside the group holds the time limit even
if the watcher itself gets SIGKILL.

`python3 scripts/bounded_tlc.py --self-check` shows each limit stopping a process tree.
"""

import argparse
import json
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time

GIB = 1 << 30
SPARE_BYTES = 20 * GIB
CHECK_EVERY_SECONDS = 2
# Added to the time limit for the inner `timeout`, so the watcher normally acts first.
BACKSTOP_SECONDS = 60


def worker_flags(folder, workers):
    """Flags that cap TLC's worker threads inside a gate. Alone, TLC takes every core."""
    if not os.environ.get("GATE_JOBS"):
        return []
    config = Path(folder) / "tlc-config.json"
    config.write_text(json.dumps({"workers": workers}))
    return [f"--tlc-config={config}"]


def run(command, cwd, log, seconds, max_bytes):
    """Run command in cwd and write its output to log. Return (exit code, why it was stopped, seconds).

    The exit code is None if a limit stopped the run. The reason is None otherwise.
    """
    watcher = subprocess.Popen(
        [sys.executable, __file__, "--cwd", str(cwd), "--log", str(log), "--seconds", str(seconds),
         "--bytes", str(max_bytes), "--", *command],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, start_new_session=True,
    )
    # The watcher's stdin stays open for as long as this process lives.
    result = json.loads(watcher.stdout.read())
    watcher.stdin.close()
    watcher.wait()
    return result["code"], result["stopped"], result["seconds"]


def size_of(folder):
    total = 0
    for parent, _, files in os.walk(folder):
        for name in files:
            try:
                total += os.lstat(os.path.join(parent, name)).st_size
            except OSError:
                pass
    return total


def reason_to_stop(a, deadline, last_check):
    if time.monotonic() > deadline:
        return f"the {a.seconds} s time limit passed"
    if time.monotonic() - last_check < CHECK_EVERY_SECONDS:
        return None
    if size_of(a.cwd) > a.bytes:
        return f"its folder grew past {a.bytes / GIB:.1f} GiB"
    if shutil.disk_usage(a.cwd).free < SPARE_BYTES:
        return f"the disk has less than {SPARE_BYTES // GIB} GiB free"
    return None


def watch(a):
    temp = Path(a.cwd) / "tmp"
    shutil.rmtree(temp, ignore_errors=True)
    temp.mkdir(parents=True)
    # A signal to the watcher ends the run the same way as any other limit.
    for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(number, lambda *_: sys.exit(1))
    began = time.monotonic()
    deadline = began + a.seconds
    stopped = None
    with open(a.log, "w") as log:
        p = subprocess.Popen(
            ["timeout", "-s", "KILL", str(a.seconds + BACKSTOP_SECONDS), *a.command],
            cwd=a.cwd, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
            start_new_session=True, env={**os.environ, "TMPDIR": str(temp)},
        )
    try:
        last_check = began
        while p.poll() is None and stopped is None:
            ready, _, _ = select.select([0], [], [], 0.25)
            if ready and not os.read(0, 1):
                stopped = "the caller died"
                break
            stopped = reason_to_stop(a, deadline, last_check)
            if time.monotonic() - last_check >= CHECK_EVERY_SECONDS:
                last_check = time.monotonic()
    finally:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        p.wait()
        shutil.rmtree(temp, ignore_errors=True)
    if stopped != "the caller died":
        print(json.dumps({"code": None if stopped else p.returncode, "stopped": stopped,
                          "seconds": round(time.monotonic() - began)}), flush=True)


def alive(marker):
    """Processes whose command line holds marker, leaving out zombies, which hold no resources."""
    found = []
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            state = (entry / "stat").read_text().rsplit(")", 1)[1].split()[0]
            line = (entry / "cmdline").read_bytes()
        except OSError:
            continue
        if marker in line and state != "Z":
            found.append(int(entry.name))
    return found


def self_check():
    """Each limit must stop a tree with a grandchild, the shape `quint` and Java have."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as scratch:
        scratch = Path(scratch)
        marker = f"bounded-tlc-{os.getpid()}"

        def tree(name, extra=""):
            folder = scratch / name
            folder.mkdir()
            tag = f"{marker}-{name}"
            script = f'{extra}bash -c "exec -a {tag} sleep 600" & wait'
            return folder, tag, ["bash", "-c", script]

        def gone(name, tag, folder):
            for _ in range(40):
                if not alive(tag.encode()):
                    break
                time.sleep(0.25)
            if alive(tag.encode()):
                sys.exit(f"self-check {name}: a grandchild outlived the run")
            if (folder / "tmp").exists():
                sys.exit(f"self-check {name}: the temp folder was left behind")
            print(f"bounded run, {name}: stopped, nothing left running, temp folder removed", flush=True)

        folder, tag, _ = tree("finish")
        command = ["bash", "-c", f'(exec -a {tag} sleep 600) & exit 0']
        code, stopped, _ = run(command, folder, folder / "log", 30, GIB)
        if code != 0 or stopped:
            sys.exit(f"self-check finish: code {code}, stopped {stopped}")
        gone("a finished run with a child left behind", tag, folder)

        folder, tag, command = tree("time")
        code, stopped, _ = run(command, folder, folder / "log", 2, GIB)
        if code is not None or "time limit" not in (stopped or ""):
            sys.exit(f"self-check time: code {code}, stopped {stopped}")
        gone("time limit", tag, folder)

        folder, tag, command = tree("size", "head -c 2000000 /dev/zero > tmp/fill; ")
        code, stopped, _ = run(command, folder, folder / "log", 30, 1_000_000)
        if code is not None or "folder grew" not in (stopped or ""):
            sys.exit(f"self-check size: code {code}, stopped {stopped}")
        gone("size limit", tag, folder)

        # A caller that gets SIGKILL has no chance to clean up, so the watcher has to.
        folder, tag, command = tree("caller")
        caller = subprocess.Popen([
            sys.executable, "-c",
            "import sys; sys.path.insert(0, sys.argv[1]); import bounded_tlc as b; "
            "b.run(sys.argv[4:], sys.argv[2], sys.argv[3], 600, b.GIB)",
            str(Path(__file__).parent), str(folder), str(folder / "log"), *command,
        ], env={**os.environ, "PYTHONDONTWRITEBYTECODE": "1"})
        for _ in range(40):
            if alive(tag.encode()):
                break
            time.sleep(0.25)
        if not alive(tag.encode()):
            sys.exit("self-check caller: the run never started")
        caller.kill()
        caller.wait()
        gone("caller killed", tag, folder)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--self-check", action="store_true")
    p.add_argument("--cwd")
    p.add_argument("--log")
    p.add_argument("--seconds", type=int)
    p.add_argument("--bytes", type=int)
    p.add_argument("command", nargs="*")
    a = p.parse_args()
    if a.self_check:
        self_check()
    else:
        watch(a)


if __name__ == "__main__":
    main()
