#!/usr/bin/env -S python3 -I
"""The second plant round's plants on compaction-held, each as an exact edit to a scratch copy of this folder and ../small.

    plants.py [plant name ...]      run them, each control first as listed
    plants.py --list                name them

The plants are `../plant-round-2`'s for `../compaction` (work/plant-round-2, plants/compaction.py, 10 November), each moved onto
this model's text where that text moved, and named as there. A plant this model's own change made a rule is marked so. Each line
printed: plant | arguments | each property that fails, with the length of its shortest failing run, or NOT CAUGHT. A full search
finds which properties fail, and each is searched again with ../small's shortest-run search (--stop), whose run is printed, step
by step, into the plant's own output file and, on one line, after the summary. A stopped search or a memory cap is no result.
Run it on a workspace, never on the laptop: it refuses a machine whose name doesn't say so. MEM_GB caps the address space
(default 10), since the workspaces have no user bus for systemd-run.
"""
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
MODEL = HERE.name
STATE = Path(os.environ.get("PLANT_STATE", Path.home() / ".local/state/held-plants")) / MODEL
TIMEOUT = int(os.environ.get("PLANT_TIMEOUT", "1200"))
MEM_GB = int(os.environ.get("MEM_GB", "10"))


@dataclass
class Plant:
    name: str
    args: str
    edits: list = field(default_factory=list)
    aims: str = ""


M = "src/model.rs"
CAN_COMPACT_WINDOW = "|| s.now >= s.truth[to as usize].at + self.size.window)"
WAKE_UP_TAKES = """                let to = self.can_compact_to(s);
                if to == s.compacted_to {
                    return None;
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant, at the size the plants use"),
    Plant("control-three-moves", "check --size=three-moves", [], "no plant, at three moves"),
    Plant("control-bounds-lifted", "check --size=three-moves --set MAX_TIME=5 --set CRASHES=2 --set WINDOW=3", [],
          "lift a bound: no plant, longer time, two crashes, a wider window"),
    Plant("compact-behind-the-copy-on-its-way", "check --size=default",
          [(M, '|| to < s.columnar_to)', '|| to < s.columnar_to.max(s.columnar_writing.unwrap_or(0)))')],
          "guard weakened: compaction counts a columnar copy still being written as held (SPEC's planted defect for S-LOG-10)"),
    Plant("compact-behind-the-snapshot-on-its-way", "check --size=default",
          [(M, '|| to < s.snapshot_to)', '|| to < s.snapshot_to.max(s.snapshot_writing.unwrap_or(0)))')],
          "guard weakened: compaction counts a snapshot still being written as durable (S-LOG-10)"),
    Plant("columnar-copy-counts-at-its-start", "check --size=default",
          [(M, "                next.columnar_writing = Some(s.truth.len() as u8);\n",
            "                next.columnar_writing = Some(s.truth.len() as u8);\n                next.columnar_to = s.truth.len() as u8;\n")],
          "guard weakened: the copy counts as held once its write begins, and a crash leaves that (S-LOG-10; C-1)"),
    Plant("snapshot-index-misses-its-newest-key", "check --size=default",
          [(M, "next.snapshot_keys = (0..to).map(", "next.snapshot_keys = (0..to.saturating_sub(1)).map(")],
          "a snapshot's dedup index drops the newest key it covers (S-COMMIT-03, S-LOG-10)"),
    Plant("history-window-one-tick-short", "check --size=default",
          [(M, CAN_COMPACT_WINDOW, "|| s.now + 1 >= s.truth[to as usize].at + self.size.window)")],
          "bound: compaction takes an entry one tick before its window ends (S-LOG-10, S-READ-05)"),
    Plant("dedup-keeps-keys-past-the-window", "check --size=default",
          [(M, "found.filter(|position| s.now < s.truth[*position as usize].at + window)", "found.filter(|_| window > 0)")],
          "bound lifted: dedup answers a repeat from its first receipt past the window (S-COMMIT-03; C-2)"),
    Plant("wake-up-cleared-when-nothing-to-take", "check --size=default",
          [(M, WAKE_UP_TAKES, WAKE_UP_TAKES.replace("""                if to == s.compacted_to {
                    return None;
                }""", """                if to == s.compacted_to {
                    next.wake_at = None;
                    return Some(next);
                }"""))],
          "the author's early draft: a wake-up that finds nothing yet clears itself (S-LOG-10, S-WORK-01)"),
    Plant("crash-loses-the-wake-up", "check --size=default",
          [(M, "                next.snapshot_writing = None;\n                next.columnar_writing = None;\n",
            "                next.snapshot_writing = None;\n                next.columnar_writing = None;\n                next.wake_at = None;\n")],
          "message dropped: a crash loses the wake-up (S-WORK-01)"),
    Plant("wake-up-set-behind-the-newest-entry", "check --size=three-moves",
          [(M, """                if s.wake_at.is_none() {
                    next.wake_at = self.wake_for(&next, s.compacted_to);
                }""", "                next.wake_at = self.wake_for(&next, s.truth.len() as u8);")],
          "reorder: each commit moves the wake-up to its own entry, not the oldest"),
    Plant("next-wake-up-skips-the-oldest-left", "check --size=three-moves",
          [(M, """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""", """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to + 1);
            }
            // A load""")],
          "reorder: after a wake-up the next is set for the entry after the oldest left"),
    Plant("next-wake-up-set-from-before-the-compaction", "check --size=three-moves",
          [(M, """                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load""", """                next.wake_at = self.wake_for(&next, s.compacted_to + 1);
                next.compacted_to = to;
            }
            // A load""")],
          "reorder: the next wake-up is set from where compaction started, not where it ended (the round: explained)"),
    Plant("a-wake-up-never-fires-a-load-does", "check --size=default",
          [(M, """                let at = s.wake_at?;
                if s.now < at {""", """                let at = s.wake_at?;
                if true || s.now < at {""")],
          "step taken out: no wake-up fires, only loads compact (S-LOG-10, B-07)"),
    Plant("a-load-never-compacts", "check --size=default",
          [(M, 'if !self.has("a_load_compacts") || to == s.compacted_to {', 'if true || to == s.compacted_to {')],
          "step taken out: a load does not compact, only a wake-up does (S-LOG-10; C-3). Here also the rule a_load_compacts"),
    # Beyond the round: the snapshot's twin of columnar-copy-counts-at-its-start, which the round did not plant.
    Plant("snapshot-counts-at-its-start", "check --size=default",
          [(M, "                next.snapshot_writing = Some(s.truth.len() as u8);\n",
            "                next.snapshot_writing = Some(s.truth.len() as u8);\n                next.snapshot_to = s.truth.len() as u8;\n")],
          "not the round's: the snapshot counts as durable once its write begins, and a crash leaves that (S-LOG-10)"),
]


def copy_tree(dest):
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    # Fresh times on every file, so Cargo builds each plant again: a copy that kept the files' times would look older than the
    # last plant's build, and a plant would run the binary of the one before it.
    skip = shutil.ignore_patterns("target", "runs.log", "__pycache__")
    shutil.copytree(HERE.parent / "small", dest / "small", ignore=skip, copy_function=shutil.copy)
    shutil.copytree(HERE, dest / MODEL, ignore=skip, copy_function=shutil.copy)


def apply(root, edits):
    for file, text, replacement in edits:
        path = root / MODEL / file
        body = path.read_text()
        n = body.count(text)
        if n != 1:
            raise SystemExit(f"plant text occurs {n} times in {MODEL}/{file}, not once:\n{text}")
        path.write_text(body.replace(text, replacement))


def build(root):
    manifest = root / MODEL / "Cargo.toml"
    package = re.search(r'^name = "(.*)"', manifest.read_text(), re.M)[1]
    target = STATE / "target"
    built = subprocess.run(["cargo", "build", "--release", "--offline", "--locked", "-q", "--manifest-path", str(manifest)],
                           env=dict(os.environ, CARGO_TARGET_DIR=str(target)), capture_output=True, text=True)
    if built.returncode != 0:
        return None, built.stderr[-3000:]
    return target / "release" / package, ""


def cap():
    limit = MEM_GB * 1024**3
    _, hard = resource.getrlimit(resource.RLIMIT_AS)
    if hard != resource.RLIM_INFINITY:
        limit = min(limit, hard)
    resource.setrlimit(resource.RLIMIT_AS, (limit, hard))


def run(binary, args, cwd):
    words = args.split()
    if words and words[0] == "check" and not any(w.startswith("--threads") for w in words):
        words.append("--threads=1")
    try:
        out = subprocess.run([str(binary), *words], capture_output=True, text=True, timeout=TIMEOUT, preexec_fn=cap, cwd=cwd,
                             env=dict(os.environ, SM_LOG=os.devnull, SM_CMD="held-plants"))
        return out.returncode, out.stdout, out.stderr
    except subprocess.TimeoutExpired as e:
        return 124, (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or ""), "timeout"


def judge(code, stdout, stderr):
    """Each property that fails, by the full search, and each witness not reached."""
    if code not in (0, 1) or "states:" not in stdout:
        return None, f"no result: exit {code} ({'timeout' if code == 124 else 'memory cap or crash' if code in (-6, -9, 134, 137) else 'error'}) {stderr.strip()[-300:]}"
    head = re.search(r"^states: (\d+) unique.*?(exhaustive|STOPPED.*)$", stdout, re.M)
    if not head or "STOPPED" in head[2]:
        return None, f"no result: the search stopped ({head[1] if head else '?'} states)"
    failed = re.findall(r"^  (\S+)\s+FAILS$", stdout, re.M)
    unreached = re.findall(r"^  (\S+)\s+NOT REACHED$", stdout, re.M)
    return (failed, unreached, int(head[1])), ""


def shortest(binary, p, cwd, name, out):
    args = " ".join(w for w in p.args.split() if not w.startswith(("--mode", "--threads"))) + f" --stop={name}"
    code, stdout, _ = run(binary, args, cwd)
    with open(out, "a") as f:
        f.write(f"\n=== {args}\nexit {code}\n{stdout}\n")
    found = re.search(rf"^{re.escape(name)}: shortest run, (\d+) steps", stdout, re.M)
    if not found:
        return f"{name} (full search fails it; the shortest search gave no result)", ""
    steps = re.findall(r"^\s+\d+\. (.*)$", stdout, re.M)
    return f"{name} ({found[1]})", f"{name}: " + ", ".join(steps)


def main():
    host = socket.gethostname()
    if not re.match(r"(workspace-)?temper-v2-\d+$", host) and not os.environ.get("PLANT_ANYWHERE"):
        raise SystemExit(f"plants.py: {host} is not a workspace; run it on one")
    if "--list" in sys.argv:
        for p in PLANTS:
            print(f"{p.name} | {p.args} | {p.aims}")
        return
    wanted = sys.argv[1:]
    plants = [p for p in PLANTS if not wanted or p.name in wanted]
    out_dir = STATE / "out"
    out_dir.mkdir(parents=True, exist_ok=True)
    root = STATE / "copy"
    runs = []
    for p in plants:
        copy_tree(root)
        apply(root, p.edits)
        binary, err = build(root)
        out = out_dir / f"{p.name}.txt"
        if binary is None:
            line = f"{p.name} | {p.args} | does not build: {err.strip().splitlines()[-1] if err.strip() else '?'}"
            out.write_text(err)
        else:
            code, stdout, stderr = run(binary, p.args, root / MODEL)
            out.write_text(f"exit {code}\n{stdout}\n--- stderr\n{stderr[-5000:]}")
            said, why = judge(code, stdout, stderr)
            if said is None:
                words = why
            else:
                failed, unreached, states = said
                caught = []
                for name in failed:
                    word, steps = shortest(binary, p, root / MODEL, name, out)
                    caught.append(word)
                    if steps:
                        runs.append(f"{p.name}: {steps}")
                words = ", ".join(caught) if caught else f"NOT CAUGHT ({states:,} states, every property holds)"
                if failed and p.name.startswith("control"):
                    words = f"{states:,} states; FAILS {words}"
                elif p.name.startswith("control"):
                    words = f"holds, {states:,} states"
                if unreached:
                    words += f"; witnesses not reached: {', '.join(unreached)}"
            line = f"{p.name} | {p.args} | {words}"
        print(line, flush=True)
        with open(out_dir / "summary.txt", "a") as f:
            f.write(line + "\n")
    print("\nshortest runs:")
    for one in runs:
        print(f"  {one}")


if __name__ == "__main__":
    main()
