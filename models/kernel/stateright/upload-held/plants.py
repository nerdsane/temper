#!/usr/bin/env -S python3 -I
"""The second plant round's plants on upload-held, each as an exact edit to a scratch copy of this folder and ../small.

    plants.py [plant name ...]      run them, each control first as listed
    plants.py --list                name them

The plants are `../plant-round-2`'s for `../upload` (work/plant-round-2, plants/upload.py, 10 November), each moved onto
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
UPLOAD_PUSH = "                next.on_its_way.push(OnItsWay { record, hash, stored: hash, key, started: s.now });"
MOVE_BODY = """                next.unnamed.retain(|one| one.hash != hash || one.record != record);
                if !next.named.contains(&hash) {
                    next.named.push(hash);
                    next.named.sort();
                }
                if !next.ever_named.contains(&hash) {
                    next.ever_named.push(hash);
                    next.ever_named.sort();
                }"""
UNNAMED_PUSH = """                next.unnamed.push(Unnamed { hash, uploaded: s.now, record });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded, one.record));
                next.unnamed.dedup();
"""
LOG_PUSH = "                next.log.push(Commit { record: one.record, hash: one.hash, key: one.key });"
EMPTY_SWEEP = """                if next.unnamed == s.unnamed && next.named == s.named {
                    return None;
                }
                next.last_sweep = Some(s.now);"""
MOVES_OFFERED = "        for commit in &s.log {\n            steps.push(Step::MoveToItsName { record: commit.record, hash: commit.hash });"

PLANTS = [
    Plant("control", "check --size=default", [], "no plant, the sweep as built"),
    Plant("control-two-records", "check --size=two-records", [], "no plant, two records"),
    Plant("control-three-uploads", "check --size=three-uploads", [], "no plant, three uploads"),
    Plant("control-bounds-lifted", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5", [],
          "lift a bound: no plant, two records, three uploads, more time"),
    Plant("control-deadline-as-long-as-the-window", "check --size=default --set DEADLINE=2", [],
          "lift a bound: no plant, a request's deadline as long as the window (the README says it must be shorter)"),
    Plant("control-deadline-and-window-wider", "check --size=default --set DEADLINE=2 --set WINDOW=3 --set MAX_TIME=5", [],
          "lift a bound: no plant, a longer deadline under a still longer window"),
    Plant("control-two-failures", "check --size=default --set FAILURES=2 --set HOLDS=2", [],
          "lift a bound: no plant, two failures and two holds"),
    Plant("control-pause", "check --size=pause", [], "no plant: Sesh's pause, decision 157 item 21 (a)"),
    Plant("control-pause-no-holds", "check --size=pause --set HOLDS=0", [], "Sesh's pause, with no hold: a failure alone"),
    Plant("control-pause-no-failures", "check --size=pause --set FAILURES=0", [], "Sesh's pause, with no failure: a hold alone"),
    Plant("control-pause-no-faults", "check --size=pause --set FAILURES=0 --set HOLDS=0", [], "Sesh's pause, with no failure and no hold"),
    Plant("control-pause-and-a-window", "check --size=pause-and-a-window", [], "no plant: the pause with a hold and a window past each end"),
    Plant("caller-claims-any-hash", "check --size=default",
          [(M, UPLOAD_PUSH, UPLOAD_PUSH.replace("record, hash, stored", "record, hash: (hash + 1) % self.size.hashes, stored"))],
          "guard taken out: the move names the hash the caller claims, not the one the kernel computed (S-READ-08's planted defect, L2-012)"),
    Plant("caller-claims-a-hash-the-store-has", "check --size=default",
          [(M, UPLOAD_PUSH, """                let claimed = s.unnamed.iter().map(|one| one.hash).chain(s.named.iter().copied()).find(|h| *h != hash).unwrap_or(hash);
""" + UPLOAD_PUSH.replace("record, hash, stored", "record, hash: claimed, stored"))],
          "the same, where the caller claims another file's bytes the store holds (L2-012)"),
    Plant("caller-claims-a-hash-standing-under-its-name", "check --size=default",
          [(M, UPLOAD_PUSH, """                let claimed = s.named.iter().copied().find(|h| *h != hash).unwrap_or(hash);
""" + UPLOAD_PUSH.replace("record, hash, stored", "record, hash: claimed, stored"))],
          "L2-012 again, where the caller claims another file's bytes that already stand under their name"),
    Plant("read-serves-bytes-of-a-move-on-its-way", "check --size=default",
          [(M, 'let gave = self.read_finds(s, hash) && (named || !self.has("served_only_when_a_commit_names_them"));',
            'let gave = self.read_finds(s, hash) && (named || s.on_its_way.iter().any(|one| one.hash == hash) || !self.has("served_only_when_a_commit_names_them"));')],
          "guard weakened: a read serves bytes whose move is on its way (S-READ-08's variant)"),
    Plant("second-upload-keeps-the-first-upload-time", "check --size=default",
          [(M, "                next.unnamed.dedup();", "                next.unnamed.dedup_by_key(|one| (one.hash, one.record));")],
          "bound: bytes uploaded again keep the first upload's time (S-READ-08: 'with their upload time')"),
    Plant("sweep-one-tick-early", "check --size=default",
          [(M, "next.unnamed.retain(|one| (waits && s.now < one.uploaded + window) || self.keeps(s, one));",
            "next.unnamed.retain(|one| (waits && s.now + 1 < one.uploaded + window) || self.keeps(s, one));")],
          "guard weakened: the sweep takes bytes one tick before the window has passed"),
    Plant("sweep-twice-in-a-window-by-one", "check --size=default",
          [(M, 'if !due && self.has("a_sweep_a_window") {',
            'if !(due || s.last_sweep.is_some_and(|last| s.now + 1 >= last + self.size.window)) && self.has("a_sweep_a_window") {')],
          "guard weakened: a sweep may come one tick before a window since the last (B-07)"),
    Plant("an-empty-sweep-counts", "check --size=default",
          [(M, EMPTY_SWEEP, "                next.last_sweep = Some(s.now);")],
          "rule taken out: a sweep that removed nothing still counts as the window's (the round: explained)"),
    Plant("bytes-stored-after-the-commit", "check --size=default",
          [(M, UNNAMED_PUSH, ""),
           (M, LOG_PUSH, LOG_PUSH + """
                next.unnamed.push(Unnamed { hash: one.hash, uploaded: s.now, record: one.record });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded, one.record));
                next.unnamed.dedup();""")],
          "reorder: the move commits and then the bytes are stored"),
    Plant("commit-past-its-deadline-by-one", "check --size=default",
          [(M, "s.now > one.started + self.size.deadline {", "s.now > one.started + self.size.deadline + 1 {")],
          "bound lifted: a naming move may commit one tick past its deadline (S-READ-08, S-TENANT-11)"),
    Plant("move-to-name-loses-the-copy", "check --size=default",
          [(M, MOVE_BODY, """                next.unnamed.retain(|one| one.hash != hash || one.record != record);
                if hash == 0 {
                    if !next.named.contains(&hash) {
                        next.named.push(hash);
                        next.named.sort();
                    }
                    if !next.ever_named.contains(&hash) {
                        next.ever_named.push(hash);
                        next.ever_named.sort();
                    }
                }""")],
          "for one hash the move deletes the unnamed copy and its copy under the name is lost (U-2)"),
    Plant("a-move-to-its-name-is-never-run", "check --size=default",
          [(M, MOVES_OFFERED, MOVES_OFFERED.replace("for commit in &s.log {", "for commit in s.log.iter().filter(|commit| commit.hash == 0) {"))],
          "message dropped: the wake-up behind one hash's move to its name is lost (S-WORK-01; U-2)"),
    Plant("key-scoped-to-the-app", "check --size=two-records",
          [(M, "let earlier = s.log.iter().find(|commit| commit.key == one.key && commit.record == one.record);",
            "let earlier = s.log.iter().find(|commit| commit.key == one.key);")],
          "the round's key-scoped-to-the-record is this model's own rule now (U-3); this is its reverse, ../upload's app-wide key"),
]

_by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("move-to-name-loses-the-copy-one-upload", "check --size=default --set UPLOADS=1", _by_name["move-to-name-loses-the-copy"].edits,
          "the same loss, with one upload"),
    Plant("a-move-to-its-name-is-never-run-larger", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5",
          _by_name["a-move-to-its-name-is-never-run"].edits, "the same lost wake-up, larger"),
    Plant("an-empty-sweep-counts-larger", "check --size=two-records --set UPLOADS=3 --set MAX_TIME=5",
          _by_name["an-empty-sweep-counts"].edits, "the same, larger"),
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
