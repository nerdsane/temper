#!/usr/bin/env -S python3 -I
"""The second plant round's plants on entity-groups-held, each as an exact edit to a scratch copy of this folder and ../small.

    plants.py [plant name ...]      run them, each control first as listed
    plants.py --list                name them

The plants are `../plant-round-2`'s for `entity-groups` (work/plant-round-2, plants/entity-groups.py, 10 November), each moved onto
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
# Re-anchored (models-round4): EG3-3 made a spawn onto a held id a refused step, so the guard taken out is that one.
DUP_CHECK = """                if s.logs.get(&actor).is_some_and(|log| log.iter().any(|held| held.record == record)) {
                    // EG3-3: a spawn onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    next.refused_a_held_id = true;
                    return Some(next);
                }
"""
REGISTRY_INSERT = "                next.registry.insert(value, actor.clone());"
NOT_FOUND = """                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.refused_not_found = true;
                    }"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant, at small"),
    Plant("control-long", "check --size=long", [], "no plant, at long (five turns)"),
    Plant("control-bounds-lifted", "check --size=default --set TURNS=6 --set VALUES=3", [], "lift a bound: six turns and three values"),
    Plant("spawn-onto-an-existing-id", "check --size=default", [(M, DUP_CHECK, "")],
          "rule taken out: a spawn onto an id its group holds goes ahead (L2-113)"),
    Plant("unique-value-checked-in-its-own-actor", "check --size=default",
          [(M, "if let Some(by) = s.registry.get(&value) {", "if let Some(by) = s.registry.get(&value).filter(|by| **by == actor) {")],
          "SPEC's planted variant: a unique value checked only in the claiming group's own actor (E-1)"),
    Plant("unique-value-checked-in-its-own-actor-under-a-dotted-root", "check --size=default",
          [(M, "if let Some(by) = s.registry.get(&value) {",
            "if let Some(by) = s.registry.get(&value).filter(|by| **by == actor || !parent.contains('.')) {")],
          "the same, only for a root whose id holds a dot (E-1)"),
    Plant("child-committed-before-its-claim", "check --size=default",
          [(M, """                // The value goes through its registry first, and a conflict names who holds it to one who may read it.
                if let Some(by) = s.registry.get(&value) {""", """                next.logs.entry(actor.clone()).or_default().push(Held { record: record.clone(), moves: 0, value: Some(value) });
                if let Some(by) = s.registry.get(&value) {"""),
           (M, "                next.logs.entry(actor).or_default().push(Held { record, moves: 0, value: Some(value) });", "")],
          "reorder: the child commits, then its value's claim is answered (E-2)"),
    Plant("conflict-names-the-groups-root", "check --size=default",
          [(M, "return log.iter().find(|held| held.value == Some(value)).map(|held| held.record.clone());",
            "return log.first().map(|held| held.record.clone());")],
          "a conflict names the claiming actor's first record, not the holder"),
    Plant("registry-names-the-childs-own-actor", "check --size=default",
          [(M, REGISTRY_INSERT, '                next.registry.insert(value, format!("Child-{id}"));')],
          "the registry records the claim as by the child's own actor"),
    Plant("registry-names-the-actor-by-its-raw-id", "check --size=default",
          [(M, REGISTRY_INSERT, """                next.registry.insert(value, format!("Parent-{}", parent.replace('.', "")));""")],
          "the registry names the actor from the raw id, the dot dropped (S-LOG-01, S-IR-05)"),
    Plant("actor name encoder-reads-a-roots-id-from-the-right-too", "check --size=default",
          [(M, "            Set::Parent => self.name_of(id),", "            Set::Parent => self.name_of(&self.root_of(id)),")],
          "the actor name encoder splits a root's own id at a dot"),
    Plant("send-reads-the-id-from-the-left", "check --size=default",
          [(M, """        if self.has("a_send_goes_to_the_groups_actor") {
            self.actor name encoder(record)""", """        if self.has("a_send_goes_to_the_groups_actor") {
            match record.0 {
                Set::Parent => self.actor name encoder(record),
                Set::Child => self.name_of(record.1.split_once('.').map_or(record.1.as_str(), |(root, _)| root)),
            }""")],
          "a send reads a child's root from the left, the actor name encoder from the right (S-WORK-05)"),
    Plant("own-part-with-a-dot-under-a-plain-root", "check --size=default",
          [(M, """if part.contains('.') && self.has("an_own_part_holds_no_dot") {""",
            """if part.contains('.') && parent.contains('.') && self.has("an_own_part_holds_no_dot") {""")],
          "an own part may hold a dot under a root whose id has none"),
    Plant("a-message-is-dropped", "check --size=default",
          # Re-anchored (models-round4) onto the landing as EG3-5 wrote it: the same message landing nowhere.
          [(M, """                let actor = self.sent_to(&record);
                if !Self::moved(&mut next, &actor, &record) {
                    // EG3-5: a message to an id nobody made is refused as not found where it lands, as a request is.
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.message_refused_not_found = true;
                    }
                }
                next.turns = s.turns;""", """                let _ = self.sent_to(&record);
                next.turns = s.turns;""")],
          "message dropped: a message lands nowhere (S-WORK-05; the round: explained)"),
    Plant("get-or-create-on-a-request", "check --size=default",
          [(M, NOT_FOUND, """                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.logs.entry(actor).or_default().push(Held { record, moves: 1, value: None });
                    }""")],
          "SPEC's planted defect (L2-066): a request on a record its actor doesn't hold creates it (E-3)"),
]

_by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("child-committed-before-its-claim-larger", "check --size=default --set TURNS=6 --set VALUES=3",
          _by_name["child-committed-before-its-claim"].edits, "the same reorder, at six turns and three values"),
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
