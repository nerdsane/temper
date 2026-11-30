#!/usr/bin/env python3
"""Removes one rule at a time from a scratch copy of a Stateright model, for ../COMPARISON.md.

The Stateright models have no switch for this in their full model, and their own folders stay
untouched, so each removal is an edit to a copy. Each run goes through a copy of
../stateright/run.sh, which shares its 3 slots and its caps, and asks the model's shortest-run
search for the property named. That search is one breadth-first thread that stops at the first
failure, as TLC's search stops at the first violation.

    stateright_rules_removed.py log|timers [--rule=NAME] [size]
"""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
STATERIGHT = HERE.parent / "stateright"

# rule: (properties to search for, in turn, until one fails; [(text in src/model.rs, its replacement), ...]).
LOG = {
    "G-BUMP": ("SC-1", [("        t.store.epoch += 1;\n", "")]),
    "G-RECHECK": ("SC-5r", [
        ("if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {\n            return None;\n        }\n        let mut t = s.clone();\n        let y = &mut t.nodes[n as usize];\n        y.next_spot += 1;",
         "if !x.up || !s.store.holds(part) {\n            return None;\n        }\n        let mut t = s.clone();\n        let y = &mut t.nodes[n as usize];\n        y.next_spot += 1;"),
    ]),
    "G-RECHECK-REPEAT": ("SC-5r", [
        ("if x.epoch != s.store.epoch || s.receipts.contains(first) {", "if s.receipts.contains(first) {"),
    ]),
    "G-ACK": ("SC-5r", [
        ("if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {\n            return None;\n        }\n        let mut t = s.clone();\n        let y = &mut t.nodes[n as usize];\n        y.next_spot += 1;",
         "if !x.up || part.epoch != s.store.epoch {\n            return None;\n        }\n        let mut t = s.clone();\n        let y = &mut t.nodes[n as usize];\n        y.next_spot += 1;"),
        ("            Body::Write(_) => {\n                let stored = s.store.areas[part.epoch as usize].writes[part.spot as usize - 1];\n",
         "            Body::Write(written) => {\n                let stored = written;\n"),
    ]),
    "G-POS": ("SC-3", [
        ("        if area.len() != spot as usize {\n            return None;\n        }\n", ""),
    ]),
    "G-DEDUP": ("SC-3", [
        ("if let Some(first) = x.view.iter().find(|c| c.key == key) {",
         "if let Some(first) = x.view.iter().find(|c| c.key == key && false) {"),
    ]),
    "G-LOAD": ("SC-5r", [
        ("        let list = s.store.restore();\n        let part = Part { epoch: x.epoch, spot: 0",
         "        let list = x.view.clone();\n        let part = Part { epoch: x.epoch, spot: 0"),
    ]),
    "SNAP-FIRST": ("SC-5r", [
        ("        t.wire.insert(part.clone());\n        let y = &mut t.nodes[n as usize];\n        y.view = list;\n        y.in_flight = Some(part);\n",
         "        let _ = part;\n        let y = &mut t.nodes[n as usize];\n        y.view = list;\n        y.role = Role::Holder;\n        y.loaded = true;\n        y.next_spot = 1;\n"),
        ("        if area.len() != spot as usize {\n", "        if area.writes.len() + 1 != spot as usize {\n"),
    ]),
    "RESTORE-NEWEST": ("SC-2r", [
        ("        for area in self.areas.iter().rev() {\n            if let Some(list) = &area.snap {\n                return list.iter().chain(&area.writes).copied().collect();\n            }\n        }\n        vec![]\n",
         "        self.areas.iter().filter(|area| area.snap.is_some()).flat_map(|area| area.writes.iter().copied()).collect()\n"),
    ]),
}

EVERY_TIMERS_PROPERTY = "SC-4,S-5a,NX-1,NX-2,L-3q"
TIMERS = {
    "G-LIVE": ("SC-4", [
        ("due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)",
         "due_of(&fold(&x.view), arming).is_none_or(|due| now >= due)"),
        ("for (arming, _) in fold(&s.nodes[n as usize].view) {", "for arming in 0..4 {"),
    ]),
    "G-DUE": ("S-5a", [
        ("serving(x) && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)",
         "serving(x) && due_of(&fold(&x.view), arming).is_some()"),
    ]),
    "G-WAKE": ("L-3q,NX-2", [
        ("        t.nodes[n as usize].loaded = false;\n", "        t.nodes[n as usize].loaded = false;\n        t.nodes[n as usize].timer = None;\n"),
    ]),
    "CANCEL-REMOVES": ("SC-4", [
        ("Move::Cancel { arming } | Move::Fire { arming } | Move::GiveUp { arming } => live.retain(|(id, _)| *id != arming),",
         "Move::Cancel { .. } => {}\n        Move::Fire { arming } | Move::GiveUp { arming } => live.retain(|(id, _)| *id != arming),"),
    ]),
    "REPLACE-CANCELS": ("SC-4", [
        ("Move::Replace { arming, due } => {\n            live.retain(|(id, _)| *id != arming);\n", "Move::Replace { due, .. } => {\n"),
    ]),
    "GIVE-UP": ("L-3q,NX-2", [
        (".then(|| self.stage(s, n, None, Move::GiveUp { arming }))",
         ".then(|| {\n            let mut t = s.clone();\n            t.nodes[n as usize].timer = None;\n            t\n        })"),
    ]),
    "G-RECHECK": (EVERY_TIMERS_PROPERTY, [
        ("if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {", "if !x.up || !s.store.holds(part) {"),
    ]),
    "G-LOAD": (EVERY_TIMERS_PROPERTY, [
        ("        let list = s.store.restore();\n        let part = Part { epoch: x.epoch, spot: 0",
         "        let list = x.view.clone();\n        let part = Part { epoch: x.epoch, spot: 0"),
    ]),
}

SIZES = {"log": "two-nodes", "timers": "default"}


def main() -> int:
    model = sys.argv[1]
    rules = {"log": LOG, "timers": TIMERS}[model]
    rest = sys.argv[2:]
    if rest and rest[0].startswith("--rule="):
        name = rest.pop(0).removeprefix("--rule=")
        rules = {name: rules[name]}
    size = rest[0] if rest else SIZES[model]
    scratch = Path(tempfile.mkdtemp(prefix="rules-removed-"))
    shutil.copy(STATERIGHT / "run.sh", scratch / "run.sh")
    # The folder's name is the build's name, so this copy never builds over the model's own.
    copy = scratch / f"{model}-rules-removed"
    shutil.copytree(STATERIGHT / model, copy, ignore=shutil.ignore_patterns("races", "runs.log", "*.md"))
    pristine = (copy / "src/model.rs").read_text()
    results = []
    for rule, (stops, edits) in rules.items():
        text = pristine
        for old, new in edits:
            if text.count(old) != 1:
                results.append(f"{rule} | not removed: the text to change is not there once")
                break
            text = text.replace(old, new)
        else:
            (copy / "src/model.rs").write_text(text)
            lines = []
            for stop in stops.split(","):
                run = subprocess.run(
                    [scratch / "run.sh", copy.name, "check", f"--size={size}", "--mode=shortest", f"--stop={stop}"],
                    capture_output=True,
                    text=True,
                )
                first = next((line for line in run.stdout.splitlines() if line.startswith(stop)), None)
                lines.append(first or f"{stop}: no line, exit {run.returncode}: {run.stderr[-300:]}")
                if " FAILS" in lines[-1]:
                    break
            results.append(f"{rule} | " + " ; ".join(lines))
        print(results[-1], flush=True)
    shutil.rmtree(scratch)
    return 0


if __name__ == "__main__":
    sys.exit(main())
