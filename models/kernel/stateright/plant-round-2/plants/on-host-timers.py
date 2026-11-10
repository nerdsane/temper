"""on-host/timers: one actor's timers on the host with the fence at the reply. Round 1 (../../plant-round/) planted G-LIVE,
G-DUE, G-WAKE, the stored `next`, a failed delivery, a give-up, a cancel, the restore and the reply gate; these aim at what it
did not: S-WORK-01's arming named by its log position and set in the commit's own transaction, S-WORK-03's "through ...
failovers", S-LOG-06's restore from the bucket and one handler at a time, and a takeover's next due time.

Three small sizes are added in the scratch copy, every row here running on them: `small-two` (Arm(1), Arm(2)), `small-replace`
(Arm(1), Replace(0, 2)) and `small-cancel` (Arm(1), Arm(2), Cancel(0)), each with no failed delivery and no unload, so the
plants that need two armings, a replace or a cancel run in seconds."""
import importlib.util
from pathlib import Path

_spec = importlib.util.spec_from_file_location("judge_log_timers", Path(__file__).with_name("judge_log_timers.py"))
J = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(J)
judge = J.make_judge("on-host/timers")

M = "src/model.rs"
SIZES = ("src/main.rs", '        "small" => Size { requests: vec![ARM_1], max_failures: 0, ..base },\n',
         '        "small" => Size { requests: vec![ARM_1], max_failures: 0, ..base },\n'
         '        "small-two" => Size { requests: vec![ARM_1, ARM_2], max_failures: 0, max_unloads: 0, ..base },\n'
         '        "small-replace" => Size { requests: vec![ARM_1, REPLACE_FIRST], max_failures: 0, max_unloads: 0, ..base },\n'
         '        "small-cancel" => Size { requests: vec![ARM_1, ARM_2, CANCEL_FIRST], max_failures: 0, max_unloads: 0, ..base },\n')
SERVING_OR_IN_FLIGHT = "!(x.up && x.role == Role::Holder && x.loaded)"


def at(size, *edits):
    return [SIZES, *edits]


PLANTS = [
    Plant("control-small-two", "check --size=small-two --threads=4", at(1), "no plant, at the added size small-two"),
    Plant("control-small-replace", "check --size=small-replace --threads=4", at(1), "no plant, at the added size small-replace"),
    Plant("control-small-cancel", "check --size=small-cancel --threads=4", at(1), "no plant, at the added size small-cancel"),
    Plant("control-two-armings", "check --size=two-armings --threads=4", at(1), "no plant, at two-armings"),
    Plant("control-bounds-lifted", "check --size=small-two --set MAX_STEALS=2 --set MAX_CRASHES=2 --set MAX_UNLOADS=1 --threads=4", at(1),
          "lift a bound: two steals, two crashes and an unload at small-two"),
    Plant("reclaim-stages-its-own-memory", "check --size=small-two --threads=4", at(1,
        (M, "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node(x.offset) };",
         "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, view: x.view.clone(), ..blank_node(x.offset) };"),
        (M, "let list = s.store.restore();", "let list = if x.view.is_empty() { s.store.restore() } else { x.view.clone() };")),
        "guard weakened: a node that takes the actor back stages its own memory as its Snap, not a restore from the bucket (S-LOG-06; S-WORK-03 'through ... failovers')"),
    Plant("recover-takes-next-from-the-oldest-commit", "check --size=small-two --threads=4", at(1,
        (M, "y.timer = list.last().and_then(|newest| newest.next);", "y.timer = list.first().and_then(|oldest| oldest.next);")),
        "a takeover reads its row from the oldest restored commit, not the newest (OPEN-5; S-WORK-03 'every commit records its actor's next due time')"),
    Plant("next-forgets-an-earlier-epochs-arming", "check --size=small-two --threads=4", at(1,
        (M, "record.next = after.iter().map(|(_, due)| *due).min(); // 3.2's `next`",
         "record.next = after.iter().filter(|(id, _)| *id as usize >= x.view.len() || x.view[*id as usize].epoch == x.epoch).map(|(_, due)| *due).min();")),
        "guard weakened: a commit's next due time counts only armings of its own epoch (S-WORK-03 'through ... failovers'; S-WORK-01)"),
    Plant("replace-keeps-the-old-arming-id", "check --size=small-replace --threads=4", at(1,
        (M, "            live.push((position, due));\n", "            live.push((arming, due));\n")),
        "a replace keeps the arming it replaced as its id, not its own log position (S-WORK-01 'the arming log position')"),
    Plant("arming-named-by-its-spot-in-its-area", "check --size=small-two --threads=4", at(1,
        (M, "        apply(&mut live, position as ArmingId, record.action);", "        apply(&mut live, record.spot.saturating_sub(1) as ArmingId, record.action);"),
        (M, "        apply(&mut after, x.view.len() as ArmingId, action);", "        apply(&mut after, x.next_spot.saturating_sub(1) as ArmingId, action);")),
        "an arming is named by its spot in its epoch's area, which matches its log position only until a takeover (S-WORK-01 'the arming log position')"),
    Plant("arming-named-by-its-spot-in-its-area-cancel", "check --size=small-cancel --threads=4", at(1,
        (M, "        apply(&mut live, position as ArmingId, record.action);", "        apply(&mut live, record.spot.saturating_sub(1) as ArmingId, record.action);"),
        (M, "        apply(&mut after, x.view.len() as ArmingId, action);", "        apply(&mut after, x.next_spot.saturating_sub(1) as ArmingId, action);")),
        "the same, with a cancel that crosses a takeover"),
    Plant("cancel-of-a-dead-arming-commits", "check --size=small-cancel --threads=4", at(1,
        (M, "            due_of(&fold(&x.view), arming)?;\n", "            let _ = due_of(&fold(&x.view), arming);\n")),
        "guard weakened: a cancel of an arming that is no longer live commits (README: a refused client move commits nothing)"),
    Plant("the-row-is-set-only-once-the-commit-is-stored", "check --size=small-two --threads=4", at(1,
        (M, "        x.timer = record.next;\n", ""),
        (M, "            Body::Write(_) => y.view.push(s.store.areas[part.epoch as usize].writes[part.spot as usize - 1]),\n",
         "            Body::Write(_) => {\n                let stored = s.store.areas[part.epoch as usize].writes[part.spot as usize - 1];\n                y.view.push(stored);\n                y.timer = stored.next;\n            }\n")),
        "reorder: the row is set at the reply, after the store, not in the commit's own transaction (S-WORK-01 'through the seam's set and cancel in that same transaction')"),
    Plant("a-request-while-a-write-is-in-flight", "check --size=small-two --threads=4", at(1,
        (M, "        if !serving(x) || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {",
         f"        if {SERVING_OR_IN_FLIGHT} || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {{")),
        "guard weakened: a client move starts while the holder's write is on its way (S-LOG-06 'one handler at a time per actor')"),
    Plant("unload-while-a-write-is-in-flight", "check --size=two-armings --threads=4", at(1,
        (M, "        if !serving(&s.nodes[n as usize]) || s.spent.unloads >= self.size.max_unloads {",
         "        if !(s.nodes[n as usize].up && s.nodes[n as usize].role == Role::Holder && s.nodes[n as usize].loaded) || s.spent.unloads >= self.size.max_unloads {")),
        "reorder: the actor unloads while its write is on its way (4.2; S-WORK-03 'even on an unloaded actor')"),
]

PLANTS += [
    Plant("control-bounds-lifted-one-crash", "check --size=small-two --set MAX_STEALS=2 --set MAX_UNLOADS=1 --threads=4", at(1),
          "lift a bound: two steals and an unload at small-two, one crash, so a node always runs"),
    Plant("control-bounds-lifted-three-nodes-two-crashes", "check --size=two-crashes --threads=4", at(1),
          "the author's two-crashes size (three nodes, two crashes), by BFS here"),
]

# The proposed property for the reclaim plant: SC-5r, which this model leaves to the log model although its steps are its own
# copy. A ghost keeps every record a reply gate released, and SC-5t says each is in every later restore.
P = "src/props.rs"
PROBE = [
    (M, "    pub now: Time,\n", "    pub now: Time,\n    pub answered: BTreeSet<Record>,\n"),
    (M, "            spent: Spent::default(),\n", "            spent: Spent::default(),\n            answered: BTreeSet::new(),\n"),
    (M, "            Body::Write(_) => y.view.push(s.store.areas[part.epoch as usize].writes[part.spot as usize - 1]),\n",
     "            Body::Write(_) => {\n                let stored = s.store.areas[part.epoch as usize].writes[part.spot as usize - 1];\n                y.view.push(stored);\n                t.answered.insert(stored);\n            }\n"),
    (P, '        Property::always("L-3q at_rest_no_arming_is_live", at_rest_no_arming_is_live),\n',
     '        Property::always("L-3q at_rest_no_arming_is_live", at_rest_no_arming_is_live),\n'
     '        Property::always("SC-5t probe_every_answered_record_is_in_every_later_restore", |_, s: &State| {\n'
     '            let restored = s.store.restore();\n            s.answered.iter().all(|r| restored.contains(r))\n        }),\n'),
]
RECLAIM = [
    (M, "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node(x.offset) };",
     "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, view: x.view.clone(), ..blank_node(x.offset) };"),
    (M, "let list = s.store.restore();", "let list = if x.view.is_empty() { s.store.restore() } else { x.view.clone() };"),
]
PLANTS += [
    Plant("probe-holds-small-two", "check --size=small-two --threads=4", at(1, *PROBE), "the proposed SC-5t, no plant, at small-two"),
    Plant("probe-holds-two-armings", "check --size=two-armings --threads=4", at(1, *PROBE), "the proposed SC-5t, no plant, at two-armings"),
    Plant("reclaim-stages-its-own-memory+probe", "check --size=small-two --threads=4", at(1, *RECLAIM, *PROBE),
          "reclaim-stages-its-own-memory with the proposed SC-5t"),
]

# A client move while a write is on its way can stage the same key again and again, and this model's StoreReceive takes any
# part (its doc comment names G-POS, but the code does not check the spot), so the space has no end and the full search ran
# into the memory cap: these search only for the shortest run to each property named.
SECOND = [(M, "        if !serving(x) || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {",
           f"        if {SERVING_OR_IN_FLIGHT} || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {{")]
PLANTS += [
    Plant(f"a-request-while-a-write-is-in-flight-{p.lower()}", f"check --size=small-two --mode=shortest --stop={p}", at(1, *SECOND),
          f"a-request-while-a-write-is-in-flight, shortest run to {p} only")
    for p in ["SC-4", "NX-1", "NX-2", "L-3q"]
]
