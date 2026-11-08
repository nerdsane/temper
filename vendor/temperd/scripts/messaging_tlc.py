#!/usr/bin/env python3
"""Run TLC on a Messaging model with a time limit and a disk limit.

Every run stops its Java process and removes its files, whatever happens. One run in the timers
work kept going for 12 hours and filled a 387 GB disk, so nothing here starts TLC any other way.

TLC's compile step uses one port at a time, so runs on one machine go one after another, or each
on its own port through MESSAGING_TLC_PORT.
"""

import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from gate_jobs import all_cores, cores

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
WORK = TARGET / "messaging-models"
DISK_LIMIT_BYTES = 40 * 1024**3
HEAP = os.environ.get("MESSAGING_TLC_HEAP", "8G")


def folder_size(path):
    total = 0
    for base, _, files in os.walk(path):
        for name in files:
            try:
                total += os.lstat(os.path.join(base, name)).st_size
            except OSError:
                pass
    return total


def set_bounds(text, bounds):
    """Replace `pure val NAME = ...` lines in a copy of a model. Each name must exist once."""
    for name, value in bounds.items():
        text, n = re.subn(rf"pure val {name} = [^\n]+", f"pure val {name} = {value}", text)
        if n != 1:
            raise SystemExit(f"expected one line for {name}, found {n}")
    return text


def run(name, spec, main, init, step, invariant, limit, bounds=None, temporal=None, keep=False, workers=None):
    """One TLC run in its own folder. Returns what it found.

    Alone it takes every core. Inside a gate it runs with `workers` and holds that many cores."""
    if not os.environ.get("GATE_JOBS"):
        return one_run(name, spec, main, init, step, invariant, limit, bounds, temporal, keep, None)
    workers = workers or all_cores()
    with cores(workers):
        return one_run(name, spec, main, init, step, invariant, limit, bounds, temporal, keep, workers)


def one_run(name, spec, main, init, step, invariant, limit, bounds, temporal, keep, workers):
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for model in (ROOT / "models").glob("*.qnt"):
        shutil.copy(model, folder)
    if bounds:
        path = folder / spec
        path.write_text(set_bounds(path.read_text(), bounds))
    cmd = ["quint", "verify", spec, f"--main={main}", f"--init={init}", f"--step={step}",
           "--backend=tlc", "--verbosity=3"]
    if invariant:
        cmd.append(f"--invariant={invariant}")
    if temporal:
        cmd.append(f"--temporal={temporal}")
    if workers:
        (folder / "tlc-config.json").write_text(json.dumps({"workers": workers}))
        cmd.append(f"--tlc-config={folder / 'tlc-config.json'}")
    port = os.environ.get("MESSAGING_TLC_PORT")
    if port:
        cmd.append(f"--server-endpoint=localhost:{port}")
    # TLC keeps its fingerprint set and state queue here. /tmp may be memory or shared.
    env = {**os.environ, "TMPDIR": str(folder), "JAVA_TOOL_OPTIONS": f"-Xmx{HEAP}"}
    log_path = folder / "tlc.log"
    began = time.time()
    stopped = None
    with log_path.open("w") as log:
        p = subprocess.Popen(cmd, cwd=folder, env=env, stdout=log, stderr=subprocess.STDOUT,
                             start_new_session=True)
        while p.poll() is None:
            time.sleep(1)
            if time.time() - began > limit:
                stopped = "time limit"
            elif int(time.time() - began) % 30 == 0 and folder_size(folder) > DISK_LIMIT_BYTES:
                stopped = "disk limit"
            if stopped:
                # The Java process is in this process group, and nothing else is.
                os.killpg(p.pid, signal.SIGTERM)
                time.sleep(3)
                try:
                    os.killpg(p.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                p.wait()
                break
    seconds = time.time() - began
    text = log_path.read_text(errors="replace")
    distinct = re.findall(r"([\d,]+) distinct states found", text)
    depth = re.search(r"depth of the complete state graph search is (\d+)", text)
    result = {
        "name": name, "init": init, "invariant": invariant, "temporal": temporal, "bounds": bounds or {},
        "seconds": round(seconds), "exit": p.returncode, "stopped": stopped,
        "distinct": distinct[-1] if distinct else None,
        "depth": int(depth.group(1)) if depth else None,
        "violated": "[violation]" in text and not stopped,
        "finished": bool(re.search(r"[\d,]+ distinct states found, 0 states left", text)) and p.returncode == 0,
    }
    if not result["violated"] and not result["finished"] and not stopped:
        result["tail"] = text[-1500:]
    if not keep:
        shutil.rmtree(folder, ignore_errors=True)
    return result


def record(path, result):
    if path:
        with open(path, "a") as out:
            out.write(json.dumps(result) + "\n")
