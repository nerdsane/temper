"""on-host/log: one actor's log on the host with the fence at the reply. Round 1 (../../plant-round/) planted the reply
gate, the restore's choice of area, the epoch's bump, G-SETTLE, G-LOAD and G-POS; these aim at what it did not: S-LOG-06's
host facts (a handler sees its holder's earlier writes, one handler at a time, a restore from the bucket and never from a
node's own memory, a late write before the listing in the new holder's first snapshot), S-LOG-02's "no read answer ...
reflects a move before it is confirmed", S-LOG-01's "a record a new holder inherits in a restore", and S-CLUSTER-05's "a
change of holder never loses a confirmed move". X-1 is pinned failing (F-L1), so a plant counts as caught only by another
property."""
import importlib.util
from pathlib import Path

_spec = importlib.util.spec_from_file_location("judge_log_timers", Path(__file__).with_name("judge_log_timers.py"))
J = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(J)
judge = J.make_judge("on-host/log", pinned=("X-1",))

M = "src/model.rs"
TWO = "check --size=two-nodes --threads=4"
SERVING_OR_IN_FLIGHT = "!(x.up && x.role == Role::Holder && x.loaded)"

PLANTS = [
    Plant("control", TWO, [], "no plant, at the size most plants use"),
    Plant("control-small", "check --size=small --threads=4", [], "no plant, at small"),
    Plant("control-bounds-lifted-faults", "check --size=small --set MAX_STEALS=2 --set MAX_CRASHES=2 --set MAX_DROPS=1 --threads=4", [],
          "lift a bound: two steals, two crashes and a drop at small"),
    Plant("control-bounds-lifted-reads", "check --size=two-nodes --set MAX_READS=2 --set MAX_UNLOADS=2 --threads=4", [],
          "lift a bound: two reads and two unloads at two-nodes"),
    Plant("reclaim-stages-its-own-memory", TWO, [
        (M, "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node() };",
         "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, view: x.view.clone(), ..blank_node() };"),
        (M, "let list = s.store.restore();", "let list = if x.view.is_empty() { s.store.restore() } else { x.view.clone() };"),
    ], "guard weakened: a node that takes the actor back stages its own memory as its Snap, not a restore from the bucket "
       "(S-LOG-06; the barrier review's must-change 3; S-LOG-01 'a record a new holder inherits in a restore')"),
    Plant("standby-stages-the-list-it-read-before-winning", TWO, [
        (M, "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node() };",
         "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, view: if x.role == Role::Follower { x.view.clone() } else { vec![] }, ..blank_node() };"),
        (M, "let list = s.store.restore();", "let list = if x.view.is_empty() { s.store.restore() } else { x.view.clone() };"),
        (M, "        let mut t = s.clone();\n        t.nodes[n as usize].up = true;\n",
         "        let mut t = s.clone();\n        t.nodes[n as usize].up = true;\n        t.nodes[n as usize].view = s.store.restore();\n"),
        (M, "        t.nodes[n as usize] = NodeState { epoch: x.epoch, ..blank_node() };\n",
         "        t.nodes[n as usize] = NodeState { epoch: x.epoch, view: s.store.restore(), ..blank_node() };\n"),
    ], "reorder: a standby reads the restore when it restarts or steps down, and stages that list once it wins the epoch "
       "(4.1's Acquire then Recover; S-CLUSTER-05 'a change of holder never loses a confirmed move')"),
    Plant("recheck-does-not-add-its-write-to-the-view", TWO, [
        (M, "                y.view.push(stored);\n", ""),
    ], "rule out: a handler does not see its holder's earlier write once it is answered (S-LOG-06 'each handler seeing its "
       "holder's earlier writes'; S-LOG-01 'checked against its actor's state at the exact log position it extends')"),
    Plant("a-second-handler-while-a-write-is-in-flight", TWO, [
        (M, "        if !serving(x) {\n            return None;\n        }\n        let mut t = s.clone();\n        if let Some(first)",
         f"        if {SERVING_OR_IN_FLIGHT} {{\n            return None;\n        }}\n        let mut t = s.clone();\n        if let Some(first)"),
    ], "guard weakened: a request starts while the holder's write is on its way (S-LOG-06 'one handler at a time per actor')"),
    Plant("a-read-reflects-a-write-before-it-is-confirmed", TWO, [
        (M, "if !serving(x) || x.epoch != s.store.epoch || s.spent.reads >= self.size.max_reads {",
         f"if {SERVING_OR_IN_FLIGHT} || x.epoch != s.store.epoch || s.spent.reads >= self.size.max_reads {{"),
        (M, "        t.read_answers.insert(x.view.clone());\n",
         "        let mut answer = x.view.clone();\n        if let Some(Part { body: Body::Write(c), .. }) = &x.in_flight {\n            answer.push(*c);\n        }\n        t.read_answers.insert(answer);\n"),
    ], "guard weakened: a read during a write answers with that write, before it is stored and rechecked (S-LOG-02 'no read "
       "answer ... reflects a move before it is confirmed')"),
    Plant("unload-while-a-write-is-in-flight", TWO, [
        (M, "if !serving(x) || s.spent.unloads >= self.size.max_unloads {",
         f"if {SERVING_OR_IN_FLIGHT} || s.spent.unloads >= self.size.max_unloads {{"),
    ], "reorder: the actor unloads while its write is on its way, and its reply comes after a reload (4.2; S-LOG-06)"),
    Plant("a-lost-snap-is-never-resent", TWO, [
        (M, "s.wire.contains(part) || s.store.holds(part) {", "s.wire.contains(part) || s.store.holds(part) || matches!(part.body, Body::Snap(_)) {"),
    ], "message dropped: a new owner's lost Snap is never sent again (G-SETTLE for the Snap; L-1 and L-2, S-CLUSTER-05's "
       "'a running node eventually serves the actor')"),
    Plant("recover-leaves-out-late-writes", TWO, [
        (M, "let list = s.store.restore();",
         "let list: Vec<Commit> = s.store.restore().into_iter().filter(|c| c.landed == Landed::WhileItsEpochWasCurrent).collect();"),
    ], "rule out: a new owner's listing leaves out writes that landed after the epoch moved (S-LOG-06 'a late write that lands "
       "after the claim and before the new holder's listing being in that holder's first snapshot')"),
    Plant("restart-keeps-its-memory-but-the-write-on-its-way", TWO, [
        (M, "        t.nodes[n as usize] = NodeState { up: false, ..blank_node() };\n",
         "        t.nodes[n as usize] = NodeState { up: false, in_flight: None, ..s.nodes[n as usize].clone() };\n"),
    ], "rule out: a restarted node keeps its role, epoch, view and next spot from before the crash, losing only its write's "
       "handler (S-LOG-06's restore from the bucket, the race restart_loads_from_the_store in the main model)"),
    Plant("restart-keeps-its-memory-but-the-write-on-its-way-small", "check --size=small --threads=4", [
        (M, "        t.nodes[n as usize] = NodeState { up: false, ..blank_node() };\n",
         "        t.nodes[n as usize] = NodeState { up: false, in_flight: None, ..s.nodes[n as usize].clone() };\n"),
    ], "the same, at small"),
]

# A handler that never sees its own earlier write keeps staging new writes of the same key, so the space has no end and the
# full search at two-nodes ran into the memory cap: these search only for the shortest run to each property named.
NO_VIEW_PUSH = [(M, "                y.view.push(stored);\n", "")]
PLANTS += [
    Plant("recheck-does-not-add-its-write-to-the-view-sc3", "check --size=small --mode=shortest --stop=SC-3", NO_VIEW_PUSH,
          "the same as recheck-does-not-add-its-write-to-the-view, at small, shortest run to SC-3 only"),
    Plant("recheck-does-not-add-its-write-to-the-view-s4", "check --size=small --mode=shortest --stop=S-4", NO_VIEW_PUSH,
          "the same, shortest run to S-4 only"),
    Plant("a-second-handler-writes-at-the-next-spot", "check --size=small --threads=4", [
        (M, "        if !serving(x) {\n            return None;\n        }\n        let mut t = s.clone();\n        if let Some(first)",
         f"        if {SERVING_OR_IN_FLIGHT} {{\n            return None;\n        }}\n        let mut t = s.clone();\n        if let Some(first)"),
        (M, "        let write = Commit { key, epoch: x.epoch, spot: x.next_spot, by: n, landed: Landed::WhileItsEpochWasCurrent };\n        let part = Part { epoch: x.epoch, spot: x.next_spot, body: Body::Write(write) };",
         "        let spot = x.next_spot + x.in_flight.is_some() as Spot;\n        let write = Commit { key, epoch: x.epoch, spot, by: n, landed: Landed::WhileItsEpochWasCurrent };\n        let part = Part { epoch: x.epoch, spot, body: Body::Write(write) };"),
    ], "guard weakened and pipelined: a request starts while a write is on its way and stages at the next spot, against a view "
       "without the first (S-LOG-06 'one handler at a time'; S-LOG-01 'checked against its actor's state at the exact log position it extends')"),
    Plant("a-second-handler-writes-at-the-next-spot-two-nodes", "check --size=two-nodes --threads=4", [
        (M, "        if !serving(x) {\n            return None;\n        }\n        let mut t = s.clone();\n        if let Some(first)",
         f"        if {SERVING_OR_IN_FLIGHT} {{\n            return None;\n        }}\n        let mut t = s.clone();\n        if let Some(first)"),
        (M, "        let write = Commit { key, epoch: x.epoch, spot: x.next_spot, by: n, landed: Landed::WhileItsEpochWasCurrent };\n        let part = Part { epoch: x.epoch, spot: x.next_spot, body: Body::Write(write) };",
         "        let spot = x.next_spot + x.in_flight.is_some() as Spot;\n        let write = Commit { key, epoch: x.epoch, spot, by: n, landed: Landed::WhileItsEpochWasCurrent };\n        let part = Part { epoch: x.epoch, spot, body: Body::Write(write) };"),
    ], "the same, at two-nodes"),
]
