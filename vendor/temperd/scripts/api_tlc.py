#!/usr/bin/env python3
"""One bounded TLC run on an actor API model, with the verdict read from TLC's own log.

Every run goes through bounded_tlc, in its own folder under the target directory, with a time limit, a
size limit and a heap limit, and the folder goes when the run ends. The exit code of `quint verify` says
little by itself, so a run counts as finished only if the log says no states were left, and as violated
only if the log says so. A run stopped by a limit is neither, and it says what it had reached.

Bounds apply to a copy of the model, as `pure val NAME = value` lines.

TLC binds port 8822, so these runs go one at a time on one machine.
"""

import json
import os
from pathlib import Path
import re
import shutil
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import bounded_tlc

ROOT = Path(__file__).resolve().parents[1]
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
if not TARGET.is_absolute():
    TARGET = ROOT / TARGET
WORK = TARGET / "api-tlc"
LIMIT_BYTES = int(os.environ.get("API_TLC_BYTES", 20 * bounded_tlc.GIB))
HEAP = os.environ.get("API_TLC_HEAP", "16G")
WORKERS = os.environ.get("API_TLC_WORKERS", "6")
# A run stops here rather than fill the machine. Other work shares it.
FREE_FLOOR_BYTES = 40 * bounded_tlc.GIB
LOGS = os.environ.get("API_TLC_LOGS")


def set_bounds(text, bounds):
    for name, value in bounds.items():
        text, n = re.subn(rf"pure val {name} = [^\n]+", f"pure val {name} = {value}", text)
        if n != 1:
            sys.exit(f"expected one line for {name}, found {n}")
    return text


def run(name, model, init, step="step", invariant=None, temporal=None, bounds=None, limit=1800, main=None, models=()):
    """One run. Returns what the log says, never what the exit code suggests."""
    free = shutil.disk_usage(ROOT).free
    if free < FREE_FLOOR_BYTES:
        sys.exit(f"{name}: only {free // bounded_tlc.GIB} GiB free, under the floor of 40")
    folder = WORK / re.sub(r"\W+", "-", name)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for other in {model, *models}:
        shutil.copy(ROOT / "models" / other, folder)
    path = folder / model
    # The bounds live in the base model, whichever file the run starts from.
    for other in {model, *models}:
        text = (folder / other).read_text()
        names = {k: v for k, v in (bounds or {}).items() if re.search(rf"pure val {k} = ", text)}
        (folder / other).write_text(set_bounds(text, names))
    (folder / "tlc.json").write_text(json.dumps({"maxHeap": f"-Xmx{HEAP}", "workers": WORKERS}))
    command = ["nice", "-n", "10", "quint", "verify", model, f"--init={init}", f"--step={step}", "--backend=tlc",
               "--tlc-config=tlc.json", "--verbosity=3"]
    if main:
        command.append(f"--main={main}")
    if invariant:
        command.append(f"--invariant={invariant}")
    if temporal:
        command.append(f"--temporal={temporal}")
    code, stopped, seconds = bounded_tlc.run(command, folder, folder / "tlc.log", limit, LIMIT_BYTES)
    text = (folder / "tlc.log").read_text(errors="replace")
    progress = re.findall(r"([\d,]+) states generated.*?([\d,]+) distinct states found.*?([\d,]+) states left", text)
    generated, distinct, left = progress[-1] if progress else ("?", "?", "?")
    depth = re.search(r"depth of the complete state graph search is (\d+)", text)
    finished = bool(re.search(r"Model checking completed\. No error has been found", text)) and code == 0
    violated = bool(re.search(r"is violated|\[violation\]", text)) and not stopped
    if LOGS:
        Path(LOGS).mkdir(parents=True, exist_ok=True)
        (Path(LOGS) / f"{folder.name}.log").write_text(text[-60000:])
    result = dict(name=name, model=model, init=init, invariant=invariant, temporal=temporal, bounds=bounds or {},
                  seconds=seconds, code=code, stopped=stopped, finished=finished, violated=violated,
                  generated=generated, distinct=distinct, left=left, depth=int(depth.group(1)) if depth else None)
    if not finished and not violated and not stopped:
        result["tail"] = text[-1500:]
    shutil.rmtree(folder, ignore_errors=True)
    return result


def verdict(r):
    if r["stopped"]:
        return f"stopped ({r['stopped']})"
    if r["violated"]:
        return "VIOLATED"
    if r["finished"]:
        return "finished, no violation"
    return "UNCLEAR"
