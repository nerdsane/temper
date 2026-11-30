#!/usr/bin/env python3
"""The independent plant round protocol 4.10 asks for, on the log, timers and barrier-on-host models.

Each plant is a one-line change, or close to it, to one named check, in a scratch copy: the models' own
folders stay untouched. The plants come from SPEC's planted defects and 4.10's table, chosen by an agent
that did not write these three models. Each runs a complete search at the size named, or the shortest-run search
where a plant grows past the memory cap, through a copy of ../run.sh, so it shares that script's 3 slots and its caps. A search that stops is no result. RESULTS.md
says what each one found.

    plants.py log|timers|barrier-on-host [plant name ...]

Each line printed: plant | size | what failed, with the length of the run its search kept, or "NOT CAUGHT".
Lengths from a parallel search are upper bounds, except the barrier's, which are shortest.
"""
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
STATERIGHT = HERE.parent

# The check's own arguments are passed as given. Each plant: name, size arguments, [(text, replacement), ...] in src/model.rs
# or the store crate, and the rule it removes, for RESULTS.md's table. A text must occur exactly once.
RECHECK_LOG = "if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {"
LOG = [
    ("reply-fence-gone", "--size=two-nodes", [(RECHECK_LOG, "if !x.up || !s.store.holds(part) {")]),
    ("reply-fence-gone-past-epoch-3", "--size=two-nodes", [(RECHECK_LOG, "if !x.up || (part.epoch != s.store.epoch && part.epoch < 3) || !s.store.holds(part) {")]),
    ("reply-fence-gone-past-epoch-3-at-4", "--size=small --set MAX_STEALS=2 --set MAX_CRASHES=2", [(RECHECK_LOG, "if !x.up || (part.epoch != s.store.epoch && part.epoch < 3) || !s.store.holds(part) {")]),
    ("reply-before-the-store", "--size=small", [
        (RECHECK_LOG, "if !x.up || part.epoch != s.store.epoch {"),
        ("            Body::Write(_) => {\n                let stored = s.store.areas[part.epoch as usize].writes[part.spot as usize - 1];\n",
         "            Body::Write(written) => {\n                let stored = written;\n"),
    ]),
    ("first-reply-before-the-snap-is-stored", "--size=two-nodes", [
        (RECHECK_LOG, "if !x.up || part.epoch != s.store.epoch || !(s.store.holds(part) || matches!(part.body, Body::Snap(_))) {"),
    ]),
    ("restore-takes-the-newest-area-snap-or-not", "--size=two-nodes", [
        ("        for area in self.areas.iter().rev() {\n            if let Some(list) = &area.snap {\n                return list.iter().chain(&area.writes).copied().collect();\n            }\n        }\n        vec![]\n",
         "        let area = self.areas.last().expect(\"an area\");\n        area.snap.iter().flatten().chain(&area.writes).copied().collect()\n"),
    ]),
    ("restore-takes-the-longest-list", "--size=two-nodes", [
        ("        for area in self.areas.iter().rev() {\n            if let Some(list) = &area.snap {\n                return list.iter().chain(&area.writes).copied().collect();\n            }\n        }\n        vec![]\n",
         "        let lists = self.areas.iter().filter_map(|area| area.snap.as_ref().map(|list| list.iter().chain(&area.writes).copied().collect::<Vec<_>>()));\n        lists.max_by_key(|list: &Vec<R>| list.len()).unwrap_or_default()\n"),
    ]),
    ("restore-reads-every-epochs-files", "--size=two-nodes", [
        ("        for area in self.areas.iter().rev() {\n            if let Some(list) = &area.snap {\n                return list.iter().chain(&area.writes).copied().collect();\n            }\n        }\n        vec![]\n",
         "        self.areas.iter().flat_map(|area| area.writes.iter().copied()).collect()\n"),
    ]),
    ("late-write-lands-in-the-newest-area", "--size=two-nodes", [
        ("        let area = &mut t.store.areas[epoch as usize];\n        match &part.body {\n            Body::Snap(list) => area.snap = Some(list.clone()),\n            Body::Write(c) => area.writes.push(Commit { landed, ..*c }),",
         "        let area = &mut t.store.areas[if matches!(part.body, Body::Snap(_)) { epoch } else { s.store.epoch } as usize];\n        match &part.body {\n            Body::Snap(list) => area.snap = Some(list.clone()),\n            Body::Write(c) => area.writes.push(Commit { landed, ..*c }),"),
    ]),
    ("snap-loses-its-newest-commit", "--size=two-nodes", [
        ("        let list = s.store.restore();\n        let part = Part { epoch: x.epoch, spot: 0",
         "        let mut list = s.store.restore();\n        list.pop();\n        let part = Part { epoch: x.epoch, spot: 0"),
    ]),
    ("snap-is-never-stored-before-serving", "--size=two-nodes", [
        ("        t.wire.insert(part.clone());\n        let y = &mut t.nodes[n as usize];\n        y.view = list;\n        y.in_flight = Some(part);\n",
         "        let _ = part;\n        let y = &mut t.nodes[n as usize];\n        y.view = list;\n        y.role = Role::Holder;\n        y.loaded = true;\n        y.next_spot = 1;\n"),
        ("        if area.len() != spot as usize {\n", "        if area.writes.len() + 1 != spot as usize {\n"),
    ]),
    ("epoch-reused-when-the-owner-is-down", "--size=two-nodes", [
        ("        t.store.epoch += 1;\n        t.store.owner = Some(n);\n        t.store.areas.push(Area::default());\n        t.grantee.push(Some(n));\n",
         "        if steal || s.store.owner.is_none() {\n            t.store.epoch += 1;\n            t.store.areas.push(Area::default());\n            t.grantee.push(Some(n));\n        }\n        t.store.owner = Some(n);\n"),
    ]),
    ("reclaim-keeps-the-epoch", "--size=two-nodes", [
        ("        t.store.epoch += 1;\n        t.store.owner = Some(n);\n        t.store.areas.push(Area::default());\n        t.grantee.push(Some(n));\n",
         "        if s.store.owner != Some(n) {\n            t.store.epoch += 1;\n            t.store.areas.push(Area::default());\n            t.grantee.push(Some(n));\n        }\n        t.store.owner = Some(n);\n"),
    ]),
    ("write-of-unknown-fate-is-forgotten", "--size=two-nodes", [
        ("        let part = x.in_flight.as_ref()?;\n        if !x.up || part.epoch != s.store.epoch || s.wire.contains(part) || s.store.holds(part) {",
         "        let part = x.in_flight.as_ref()?;\n        if true || !x.up || part.epoch != s.store.epoch || s.wire.contains(part) || s.store.holds(part) {"),
    ]),
    ("load-gives-an-empty-view", "--size=two-nodes", [("        y.view = s.store.restore();\n        y.loaded = true;\n", "        y.view = vec![];\n        y.loaded = true;\n")]),
    ("read-on-an-unloaded-actor", "--size=two-nodes", [
        ("if !serving(x) || x.epoch != s.store.epoch || s.spent.reads >= self.size.max_reads {",
         "if !x.up || x.role != Role::Holder || x.in_flight.is_some() || x.epoch != s.store.epoch || s.spent.reads >= self.size.max_reads {"),
    ]),
    ("check-against-memory-after-unload", "--size=two-nodes", [
        ("        t.nodes[n as usize].view = vec![];\n        t.nodes[n as usize].loaded = false;\n", "        t.nodes[n as usize].loaded = false;\n"),
        ("        y.view = s.store.restore();\n        y.loaded = true;\n", "        y.loaded = true;\n"),
    ]),
    ("position-not-checked", "--size=two-nodes", [("        if area.len() != spot as usize {\n            return None;\n        }\n", "")]),
]

CAN_DELIVER = "serving(x) && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)"
UNLOAD_KEEPS_ROW = "        t.nodes[n as usize].loaded = false;\n        Some(t)\n    }\n\n    /// Load(n, a), 4.2, G-LOAD: on a request, or when the actor is due."
UNLOAD_DROPS_ROW = "        t.nodes[n as usize].loaded = false;\n        t.nodes[n as usize].timer = None;\n        Some(t)\n    }\n\n    /// Load(n, a), 4.2, G-LOAD: on a request, or when the actor is due."
TIMERS = [
    ("fire-needs-no-live-arming", "--size=two-armings --mode=shortest --stop=SC-4", [
        ("due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)", "due_of(&fold(&x.view), arming).is_none_or(|due| now >= due)"),
        ("for (arming, _) in fold(&s.nodes[n as usize].view) {", "for arming in 0..s.nodes[n as usize].view.len() as ArmingId {"),
    ]),
    ("fire-before-its-due-time-two-armings", "--size=two-armings", [(CAN_DELIVER, "serving(x) && due_of(&fold(&x.view), arming).is_some()")]),
    ("fire-before-its-due-time-one-arming", "--size=small", [(CAN_DELIVER, "serving(x) && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some()")]),
    ("fire-before-its-due-time-row-only", "--size=two-armings", [(CAN_DELIVER, "serving(x) && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some()")]),
    ("lost-wake-three-nodes", "--size=three-nodes", [(UNLOAD_KEEPS_ROW, UNLOAD_DROPS_ROW)]),
    ("lost-wake-three-nodes-clients-at-any-time", "--size=three-nodes --set CLIENTS_STOP=0", [(UNLOAD_KEEPS_ROW, UNLOAD_DROPS_ROW)]),
    ("a-due-row-does-not-load-the-actor", "--size=three-nodes", [
        ("        if !x.up || x.role != Role::Holder || x.loaded {\n            return None;\n        }\n        let mut t = s.clone();\n        t.nodes[n as usize].view = s.store.restore();",
         "        if !x.up || x.role != Role::Holder || x.loaded || x.timer.is_some_and(|row| clock(s, x) >= row) {\n            return None;\n        }\n        let mut t = s.clone();\n        t.nodes[n as usize].view = s.store.restore();"),
    ]),
    ("next-is-read-before-the-move", "--size=two-armings", [("        apply(&mut after, x.view.len() as ArmingId, action);\n", "")]),
    ("new-owner-has-no-row", "--size=two-armings", [("        y.timer = list.last().and_then(|newest| newest.next);\n", "        y.timer = None;\n")]),
    ("failed-delivery-clears-the-row", "--size=two-armings", [("        t.nodes[n as usize].a_delivery_failed = true;\n", "        t.nodes[n as usize].a_delivery_failed = true;\n        t.nodes[n as usize].timer = None;\n")]),
    ("fire-stamped-with-true-time", "--size=two-armings", [("let at = if ends_an_arming { s.now + x.offset } else { 0 };", "let at = if ends_an_arming { s.now } else { 0 };")]),
    ("give-up-with-no-failed-delivery", "--size=two-armings", [("(x.a_delivery_failed && self.is_deliverable(s, x, arming))", "(self.is_deliverable(s, x, arming))")]),
    ("cancel-ends-every-arming", "--size=default", [
        ("Move::Cancel { arming } | Move::Fire { arming } | Move::GiveUp { arming } => live.retain(|(id, _)| *id != arming),",
         "Move::Cancel { .. } => live.clear(),\n        Move::Fire { arming } | Move::GiveUp { arming } => live.retain(|(id, _)| *id != arming),"),
    ]),
    ("restore-reads-every-epochs-files", "--size=two-armings", [
        ("        for area in self.areas.iter().rev() {\n            if let Some(list) = &area.snap {\n                return list.iter().chain(&area.writes).copied().collect();\n            }\n        }\n        vec![]\n",
         "        self.areas.iter().flat_map(|area| area.writes.iter().copied()).collect()\n"),
    ]),
    ("fire-while-a-write-is-in-flight", "--size=two-armings --mode=shortest --stop=SC-4", [(CAN_DELIVER, "x.up && x.role == Role::Holder && x.loaded && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)")]),
    ("reply-fence-gone", "--size=small", [("if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {", "if !x.up || !s.store.holds(part) {")]),
    ("snap-is-never-stored-before-serving", "--size=small", [
        ("        y.in_flight = Some(part.clone());\n        t.wire.insert(part);\n", "        y.role = Role::Holder;\n        y.loaded = true;\n        y.next_spot = 1;\n        let _ = part;\n"),
    ]),
]

ALL_ACKED = "state.nodes.iter().all(|node| !node.started || node.acked >= change)"
WIRE_DRAIN = "if (write_on_its_way || reply_waiting) && !self.planted(Plant::AckWithoutDrain) {"
BARRIER = [
    ("answer-once-the-up-nodes-acked", "--size=small", [(ALL_ACKED, "state.nodes.iter().all(|node| !node.started || !node.up || node.acked >= change)")]),
    ("answer-once-all-but-one-acked", "--size=small", [(ALL_ACKED, "state.nodes.iter().filter(|node| node.started && node.acked < change).count() <= 1")]),
    ("ack-ignores-an-upload-on-its-way", "--size=small", [(WIRE_DRAIN, "if reply_waiting && !self.planted(Plant::AckWithoutDrain) {")]),
    ("ack-ignores-a-reply-waiting", "--size=small", [(WIRE_DRAIN, "if write_on_its_way && !self.planted(Plant::AckWithoutDrain) {")]),
    ("pointer-can-go-back", "--size=small-two --set HANDOFFS=0", [("        if change <= state.pointer {\n            return None;\n        }\n        let mut next = state.clone();\n        next.pointer = change;", "        if change == 0 || change == state.pointer {\n            return None;\n        }\n        let mut next = state.clone();\n        next.pointer = change;")]),
    ("count-an-owner-on-any-ack", "--size=small-two --set HANDOFFS=0", [("let owner_acked = state.nodes[owner as usize].acked >= change || self.planted(Plant::CountOwnerWithoutAck);", "let owner_acked = state.nodes[owner as usize].acked > 0 || self.planted(Plant::CountOwnerWithoutAck);")]),
    ("answer-a-change-before-its-check", "--size=small", [("let hold = self.serving(state, node, CONTROL)?;\n        let change = hold.released_change;\n        if change <= state.answered", "let hold = self.serving(state, node, CONTROL)?;\n        let change = hold.view_change;\n        if change <= state.answered")]),
    ("answer-from-the-view-with-no-pointer-guard", "--size=small-two --set HANDOFFS=0", [
        ("let hold = self.serving(state, node, CONTROL)?;\n        let change = hold.released_change;\n        if change <= state.answered || (state.pointer < change && !self.planted(Plant::AnswerBeforePublish)) {",
         "let hold = self.serving(state, node, CONTROL)?;\n        let change = hold.view_change;\n        if change <= state.answered {"),
    ]),
    ("scan-skips-the-third-actor-at-two-actors", "--size=small", [("        if let Some(owner) = bucket.owner {\n            let owner_acked", "        if let Some(owner) = bucket.owner.filter(|_| actor < 2) {\n            let owner_acked")]),
    ("scan-skips-the-third-actor-at-three-actors", "--size=small-g", [("        if let Some(owner) = bucket.owner {\n            let owner_acked", "        if let Some(owner) = bucket.owner.filter(|_| actor < 2) {\n            let owner_acked")]),
    ("restore-takes-the-newest-epoch-snapshot-or-not", "--size=small", [("let newest = state.actors[actor].areas.iter().rev().find(|area| area.snapshot.is_some());\n        let Some(area) = newest else { return vec![] };", "let newest = state.actors[actor].areas.last();\n        let Some(area) = newest else { return vec![] };")]),
    ("read-only-reply-skips-the-owner-check", "--size=small", [("let owner_passes = names_this_holder || self.planted(Plant::ReplyWithoutOwnerCheck);", "let owner_passes = names_this_holder || self.planted(Plant::ReplyWithoutOwnerCheck) || written.is_none();")]),
    ("a-live-nodes-upload-is-lost", "--size=small", [("        if state.nodes[state.wire.get(upload)?.node as usize].up {\n            return None;\n        }\n", "        state.wire.get(upload)?;\n")]),
    ("new-control-holder-forgets-the-change-in-its-view", "--size=small", [("        hold.view_change = list.iter().filter(|record| record.is_change).map(|record| record.id).max().unwrap_or(0);\n", "")]),
    ("control-actor-is-handed-off", "--size=small", [("        if actor == CONTROL\n            || state.handoffs >= self.config.handoffs", "        if state.handoffs >= self.config.handoffs")]),
    ("count-a-handed-off-actor-as-acked-by-nobody", "--size=small", [("        if let Some(owner) = bucket.owner {\n            let owner_acked", "        if let Some(owner) = bucket.owner.filter(|_| false) {\n            let owner_acked")]),
    ("restart-keeps-the-old-lifes-adopted-change", "--size=small-spare", [("        this.adopted = 0;\n", "")]),
    ("claim-reads-the-pointer-before-it-holds", "--size=small", [("        if !self.planted(Plant::ServeWithoutReadingPointer) {\n            next.nodes[node].adopted = next.nodes[node].adopted.max(self.readable_change(state));\n        }\n", "")]),
]

MODELS = {"log": LOG, "timers": TIMERS, "barrier-on-host": BARRIER}
FOLDERS = {"log": "on-host/log", "timers": "on-host/timers", "barrier-on-host": "barrier-on-host"}
EXPECTED_FAILURE = re.compile(r"^X-1 ")


def what_failed(model: str, output: str) -> str:
    """The properties a search reports failing, with the length of the run it printed for each."""
    if "STOPPED" in output:
        return "NO RESULT: the search stopped"
    failed = []
    if model == "barrier-on-host":
        for line in output.splitlines():
            found = re.match(r"\s+(\w+): FAILS at \S+; a shortest run, (\d+) steps", line)
            if found:
                failed.append(f"{found.group(1)} ({found.group(2)})")
        return ", ".join(failed)
    lines = output.splitlines()
    for line in lines:
        found = re.match(r"(\S+) FAILS: shortest run, (\d+) steps", line)
        if found:
            return f"{found.group(1)} ({found.group(2)}, shortest)"
    for at, line in enumerate(lines):
        found = re.match(r"\s+(\S+) \S+\s+FAILS", line)
        if found and not EXPECTED_FAILURE.match(found.group(1) + " "):
            steps = 0
            for later in lines[at + 1 :]:
                if re.match(r"\s+\d+\. ", later):
                    steps += 1
                elif steps:
                    break
            failed.append(f"{found.group(1)} ({steps})")
    return ", ".join(failed)


def main() -> int:
    model = sys.argv[1]
    plants = MODELS[model]
    if sys.argv[2:]:
        plants = [plant for plant in plants if plant[0] in sys.argv[2:]]
    scratch = Path(tempfile.mkdtemp(prefix="plant-round-"))
    shutil.copy(STATERIGHT / "run.sh", scratch / "run.sh")
    # The folder's name is the build's name, so this copy never builds over the model's own.
    copy = scratch / f"{model}-plant-round"
    shutil.copytree(STATERIGHT / FOLDERS[model], copy, ignore=shutil.ignore_patterns("races", "runs.log", "*.md"))
    # The log and timers models read their store from here, and a plant may change either file.
    shutil.copytree(STATERIGHT / "on-host/host-store", scratch / "host-store")
    files = [copy / "src/model.rs", scratch / "host-store/src/lib.rs"]
    pristine = {file: file.read_text() for file in files}
    for name, arguments, edits in plants:
        texts = dict(pristine)
        bad = [old for old, _ in edits if sum(text.count(old) for text in texts.values()) != 1]
        if bad:
            print(f"{name} | {arguments} | BAD PLANT: its text is not there once: {bad[0][:70]!r}", flush=True)
            continue
        for old, new in edits:
            file = next(file for file in files if old in texts[file])
            texts[file] = texts[file].replace(old, new)
        for file in files:
            file.write_text(texts[file])
        done = subprocess.run([scratch / "run.sh", copy.name, "check", *arguments.split(), "--threads=2"], capture_output=True, text=True)
        output = done.stdout + done.stderr
        if done.returncode != 0:
            print(f"{name} | {arguments} | NO RESULT: exit {done.returncode}: {output[-300:]!r}", flush=True)
            continue
        print(f"{name} | {arguments} | {what_failed(model, output) or 'NOT CAUGHT'}", flush=True)
    shutil.rmtree(scratch)
    return 0


if __name__ == "__main__":
    sys.exit(main())
