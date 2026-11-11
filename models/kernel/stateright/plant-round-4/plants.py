#!/usr/bin/env -S python3 -I
"""The fourth independent plant round: plants on the seven held models plant round 3's findings changed, written from each model's
property list and SPEC rows alone, by an agent that saw none of the model's code (models-round4).

Each plant is an exact edit to a scratch copy of models/kernel/stateright, so no model's own folder changes. A model's
plants live beside it, in <model>/plants-round-4.py, as PLANTS, a list of Plant; its RESULTS-round-4.md says what each
found. The plants were chosen from the SPEC rows the model covers and written before its author's plants.py was read.

    plants.py <model> [plant name ...]      run the model's plants, each at every size it names
    plants.py <model> --list                name them

Each line printed: plant | arguments | what failed, each with the length of its shortest failing run, or NOT CAUGHT.
A full search finds which properties fail; each that fails is then searched again with the small crate's shortest-run
search (--stop), since Stateright's own search does not always print a shortest run. A stopped search or a memory cap is
no result. Run it on a workspace, through run/ws-run, never on the laptop: it refuses a machine whose name doesn't say so.
Memory is capped per run with an address-space limit, MEM_GB (default 10). PLANT_JOBS plants run at once (default 1),
each in its own copy and target directory, each search on one thread.

This is plant-round-3's harness, reading plants-round-4.py and keeping its state under ~/.local/state/plant-round-4.
"""
import importlib.util
import os
import queue
import re
import resource
import shutil
import socket
import subprocess
import sys
import threading
from dataclasses import dataclass, field
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
STATERIGHT = HERE.parent
STATE = Path(os.environ.get("PLANT_STATE", Path.home() / ".local/state/plant-round-4"))
TIMEOUT = int(os.environ.get("PLANT_TIMEOUT", "1800"))
MEM_GB = int(os.environ.get("MEM_GB", "10"))
JOBS = int(os.environ.get("PLANT_JOBS", "1"))


@dataclass
class Plant:
    name: str
    # Arguments after the binary, e.g. "check". "--threads=1" is added to a check unless it names threads.
    args: str
    # (file under the model's folder, text, replacement). Each text must occur exactly once in its file.
    edits: list = field(default_factory=list)
    # What it removes or weakens, and the SPEC row it aims at, for RESULTS-round-4.md.
    aims: str = ""
    # Sizes to run it at, each as "--size=NAME" (and any "--set" words) added to args; None runs args alone.
    sizes: list = None


def load(model):
    path = STATERIGHT / model / "plants-round-4.py"
    spec = importlib.util.spec_from_file_location(f"plants_r4_{model.replace('/', '_').replace('-', '_')}", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    module.Plant = Plant
    spec.loader.exec_module(module)
    return module


def copy_tree(dest):
    if dest.exists():
        shutil.rmtree(dest)
    # Fresh times on every file, so Cargo builds each plant again: a copy that kept the files' times would look older
    # than the last plant's build, and a plant would run the binary of the plant before it.
    shutil.copytree(STATERIGHT, dest, ignore=shutil.ignore_patterns("target", "runs.log", "plant-round*", ".git", "__pycache__"),
                    copy_function=shutil.copy)


def apply(root, model, edits):
    for file, text, replacement in edits:
        path = root / model / file
        body = path.read_text()
        n = body.count(text)
        if n != 1:
            raise ValueError(f"plant text occurs {n} times in {model}/{file}, not once:\n{text}")
        path.write_text(body.replace(text, replacement))


def build(root, model, worker):
    manifest = root / model / "Cargo.toml"
    package = re.search(r'^name = "(.*)"', manifest.read_text(), re.M)[1]
    target = STATE / "target" / f"{model.replace('/', '-')}-w{worker}"
    built = subprocess.run(
        ["cargo", "build", "--release", "--offline", "-q", "--manifest-path", str(manifest)],
        env=dict(os.environ, CARGO_TARGET_DIR=str(target)),
        capture_output=True,
        text=True,
    )
    if built.returncode != 0:
        return None, built.stderr[-3000:]
    return target / "release" / package, ""


def cap():
    limit = MEM_GB * 1024**3
    resource.setrlimit(resource.RLIMIT_AS, (limit, limit))


def run(binary, args, cwd):
    words = args.split()
    if words and words[0] == "check" and not any(w.startswith("--threads") for w in words):
        words.append("--threads=1")
    try:
        out = subprocess.run([str(binary), *words], capture_output=True, text=True, timeout=TIMEOUT, preexec_fn=cap, cwd=cwd,
                             env=dict(os.environ, SM_LOG=os.devnull, SM_CMD="plant-round-4"))
        return out.returncode, out.stdout, out.stderr
    except subprocess.TimeoutExpired as e:
        return 124, (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or ""), "timeout"


def judge_small(code, stdout, stderr):
    """What a model on the `small` crate's command line said: each property that fails with its run's length, and witnesses."""
    if code not in (0, 1) or "states:" not in stdout and "shortest run" not in stdout and "not found in" not in stdout:
        return f"no result: exit {code} ({'memory cap or crash' if code in (-6, -9, 134, 137) else 'timeout' if code == 124 else 'error'}) {stderr.strip()[-300:]}"
    m = re.search(r"^(\S+): shortest run, (\d+) steps; (\d+) states", stdout, re.M)
    if m:
        return f"{m[1]} ({m[2]}, shortest; {m[3]} states)"
    m = re.search(r"^(\S+): not found in (\d+) states", stdout, re.M)
    if m:
        return f"NOT CAUGHT: {m[1]} not found in {m[2]} states"
    head = re.search(r"^states: (\d+) unique.*?(exhaustive|STOPPED.*)$", stdout, re.M)
    if not head or "STOPPED" in head[2]:
        return f"no result: the search stopped ({head[1] if head else '?'} states)"
    failed, lines = [], stdout.splitlines()
    for i, line in enumerate(lines):
        p = re.match(r"^  (\S+)\s+FAILS$", line)
        if p:
            steps = 0
            for nxt in lines[i + 1:]:
                if re.match(r"^\s+\d+\. ", nxt):
                    steps += 1
                else:
                    break
            failed.append(f"{p[1]} ({steps})")
    unreached = re.findall(r"^  (\S+)\s+NOT REACHED$", stdout, re.M)
    words = ", ".join(failed) if failed else f"NOT CAUGHT ({head[1]} states, every property holds)"
    if unreached:
        words += f"; witnesses not reached: {', '.join(unreached)}"
    return words


def shortest(binary, name, args, cwd, words, log):
    """A full search's run is not always a shortest one, so each property it found failing is searched again with the
    small crate's own shortest-run search (--stop), and the length said is that one's."""
    def again(m):
        prop = m[1]
        stop = " ".join(w for w in args.split() if not w.startswith(("--mode", "--threads"))) + f" --stop={prop}"
        code, stdout, stderr = run(binary, stop, cwd)
        log.append(f"\n=== {stop}\nexit {code}\n{stdout}\n")
        found = re.search(rf"^{re.escape(prop)}: shortest run, (\d+) steps", stdout, re.M)
        return f"{prop} ({found[1]})" if found else f"{prop} (full search {m[2]}; shortest search gave no result)"
    head, sep, tail = words.partition("; witnesses")
    return re.sub(r"(\S+) \((\d+)\)", again, head) + sep + tail


def one(model, p, worker, out_dir, judge):
    root = STATE / "copy" / f"{model.replace('/', '-')}-w{worker}"
    copy_tree(root)
    try:
        apply(root, model, p.edits)
    except ValueError as e:
        return [f"{p.name} | {p.args} | plant does not apply: {str(e).splitlines()[0]}"]
    binary, err = build(root, model, worker)
    if binary is None:
        (out_dir / f"{p.name}.txt").write_text(err)
        return [f"{p.name} | {p.args} | does not build: {err.strip().splitlines()[-1] if err.strip() else '?'}"]
    lines, log = [], []
    for args in ([f"{p.args} {s}" for s in p.sizes] if p.sizes else [p.args]):
        code, stdout, stderr = run(binary, args, root / model)
        log.append(f"=== {args}\nexit {code}\n{stdout}\n--- stderr\n{stderr[-5000:]}")
        words = judge(code, stdout, stderr)
        if judge is judge_small and args.startswith("check") and "--stop=" not in args:
            words = shortest(binary, p.name, args, root / model, words, log)
        lines.append(f"{p.name} | {args} | {words}")
    (out_dir / f"{p.name}.txt").write_text("\n".join(log))
    return lines


def main():
    host = socket.gethostname()
    if not re.match(r"(workspace-)?temper-v2-\d+$", host) and not os.environ.get("PLANT_ANYWHERE"):
        raise SystemExit(f"plants.py: {host} is not a workspace; run it on one")
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    model = sys.argv[1]
    module = load(model)
    plants = module.PLANTS
    if "--list" in sys.argv:
        for p in plants:
            print(f"{p.name} | {p.args} {p.sizes or ''} | {p.aims}")
        return
    wanted = sys.argv[2:]
    if wanted:
        plants = [p for p in plants if p.name in wanted]
    judge = getattr(module, "judge", judge_small)
    out_dir = STATE / "out" / model.replace("/", "-")
    out_dir.mkdir(parents=True, exist_ok=True)
    workers = queue.Queue()
    for w in range(max(1, JOBS)):
        workers.put(w)
    lock = threading.Lock()

    def go(p):
        w = workers.get()
        try:
            lines = one(model, p, w, out_dir, judge)
        except Exception as e:  # a plant that breaks the harness is a line, not a stop
            lines = [f"{p.name} | {p.args} | harness error: {e}"]
        finally:
            workers.put(w)
        with lock:
            for line in lines:
                print(line, flush=True)
            with open(out_dir / "summary.txt", "a") as f:
                f.write("".join(line + "\n" for line in lines))

    threads = [threading.Thread(target=go, args=(p,)) for p in plants]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


if __name__ == "__main__":
    main()
