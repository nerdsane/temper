#!/usr/bin/env -S python3 -I
"""The second independent plant round: C-11's owed round on the on-host models and the models beside the kernel's.

Each plant is an exact edit to a scratch copy of models/kernel/stateright, so no model's own folder changes. The plants
are chosen by an agent that wrote none of these models, aimed at what the SPEC rows each model covers promise, not only at
the rules its author lists: a rule taken out, a guard weakened, two steps reordered, a message dropped, a bound lifted.
Each lives in plants/<model>.py as PLANTS, a list of Plant. RESULTS.md says what each found.

    plants.py <model> [plant name ...]      run the model's plants (and its unplanted control first)
    plants.py <model> --list                name them

Each line printed: plant | arguments | what failed, each with the length of its shortest failing run, or NOT CAUGHT.
A full search finds which properties fail; each that fails is then searched again with the small crate's shortest-run
search (--stop), since Stateright's own search does not always print a shortest run. A stopped search
or a memory cap is no result. Run it on a workspace, never on the laptop: it refuses a machine whose name doesn't say so.
Memory is capped with an address-space limit (no user bus on the workspaces for systemd-run), MEM_GB, default 10.
"""
import importlib.util
import os
import re
import resource
import shutil
import socket
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
STATERIGHT = HERE.parent
STATE = Path(os.environ.get("PLANT_STATE", Path.home() / ".local/state/plant-round-2"))
TIMEOUT = int(os.environ.get("PLANT_TIMEOUT", "1200"))
MEM_GB = int(os.environ.get("MEM_GB", "10"))


@dataclass
class Plant:
    name: str
    # Arguments after the binary, e.g. "check --size=default". "--threads=1" is added to a check unless it names threads.
    args: str
    # (file under the model's folder, text, replacement). Each text must occur exactly once in its file.
    edits: list = field(default_factory=list)
    # What it removes or weakens, and the SPEC row it aims at, for RESULTS.md.
    aims: str = ""


def load(model):
    path = HERE / "plants" / f"{model.replace('/', '-')}.py"
    spec = importlib.util.spec_from_file_location(f"plants_{model.replace('/', '_').replace('-', '_')}", path)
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
    shutil.copytree(STATERIGHT, dest, ignore=shutil.ignore_patterns("target", "runs.log", "plant-round*", ".git"),
                    copy_function=shutil.copy)


def apply(root, model, edits):
    for file, text, replacement in edits:
        path = root / model / file
        body = path.read_text()
        n = body.count(text)
        if n != 1:
            raise SystemExit(f"plant text occurs {n} times in {model}/{file}, not once:\n{text}")
        path.write_text(body.replace(text, replacement))


def build(root, model, crate="."):
    manifest = root / model / crate / "Cargo.toml"
    package = re.search(r'^name = "(.*)"', manifest.read_text(), re.M)[1]
    target = STATE / "target" / f"{model.replace('/', '-')}-{crate.replace('/', '-').strip('.')}"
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
                             env=dict(os.environ, SM_LOG=os.devnull, SM_CMD="plant-round-2"))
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
                elif nxt.strip().startswith("ends at:"):
                    break
                else:
                    break
            failed.append(f"{p[1]} ({steps})")
    unreached = re.findall(r"^  (\S+)\s+NOT REACHED$", stdout, re.M)
    words = ", ".join(failed) if failed else f"NOT CAUGHT ({head[1]} states, every property holds)"
    if unreached:
        words += f"; witnesses not reached: {', '.join(unreached)}"
    return words


def shortest(binary, p, cwd, words, out_dir):
    """A full search's run is not always a shortest one, so each property it found failing is searched again with the
    small crate's own shortest-run search (--stop), and the length said is that one's."""
    def again(m):
        name = m[1]
        args = " ".join(w for w in p.args.split() if not w.startswith(("--mode", "--threads"))) + f" --stop={name}"
        code, stdout, stderr = run(binary, args, cwd)
        with open(out_dir / f"{p.name}.txt", "a") as f:
            f.write(f"\n=== {args}\nexit {code}\n{stdout}\n")
        found = re.search(rf"^{re.escape(name)}: shortest run, (\d+) steps", stdout, re.M)
        return f"{name} ({found[1]})" if found else f"{name} (full search {m[2]}; shortest search gave no result)"
    head, sep, tail = words.partition("; witnesses")
    return re.sub(r"(\S+) \((\d+)\)", again, head) + sep + tail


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
            print(f"{p.name} | {p.args} | {p.aims}")
        return
    wanted = sys.argv[2:]
    if wanted:
        plants = [p for p in plants if p.name in wanted]
    judge = getattr(module, "judge", judge_small)
    crate = getattr(module, "CRATE", ".")
    out_dir = STATE / "out" / model.replace("/", "-")
    out_dir.mkdir(parents=True, exist_ok=True)
    root = STATE / "copy" / model.replace("/", "-")
    for p in plants:
        copy_tree(root)
        apply(root, model, p.edits)
        binary, err = build(root, model, crate)
        if binary is None:
            line = f"{p.name} | {p.args} | does not build: {err.strip().splitlines()[-1] if err.strip() else '?'}"
            (out_dir / f"{p.name}.txt").write_text(err)
        else:
            code, stdout, stderr = run(binary, p.args, root / model)
            (out_dir / f"{p.name}.txt").write_text(f"exit {code}\n{stdout}\n--- stderr\n{stderr[-5000:]}")
            words = judge(code, stdout, stderr)
            if judge is judge_small and p.args.startswith("check") and "--stop=" not in p.args:
                words = shortest(binary, p, root / model, words, out_dir)
            line = f"{p.name} | {p.args} | {words}"
        print(line, flush=True)
        with open(out_dir / "summary.txt", "a") as f:
            f.write(line + "\n")


if __name__ == "__main__":
    main()
