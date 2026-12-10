#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../calls (../../plant-round-2/plants/on-host-calls.py), each aimed at this model, run by
the round's own harness (../../plant-round-2/plants.py) with that file's own judge: each plant is the same exact edit to a
scratch copy of models/kernel/stateright/on-host, so no model's folder changes. A full search is DFS with symmetry over nodes
on four threads, safety and L-5 as quiescence (`--check=all`), as checks 75 and 76 run it, and the run it prints is an upper
bound; each catch also runs as `<plant>--shortest-<id>`, this model's own `--mode=shortest --stop=<id>` (BFS, one thread, no
symmetry), whose length is a shortest one. X-3 fails at every size with two effects on purpose (finding F3) and is not a
catch. RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/on-host/calls-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/on-host/calls-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

Every plant's text is the round's, and occurs once in this model too: what this model added sits beside the lines they edit.
The round's probes (`+probe`, `probe-*-holds`) are not here: each probe is a property or a step of this model now (E-5 reads
a page with more, D29-5 its own mapping, X-4, the status query that hangs), so the plain plant and the plain control read it.
`query-timeout-taken-out` runs at `reply-d-hang`, the round's size with this model's new fault, a status query that stops
answering for good, on; at the round's own size, where no query hangs, it is run again as `-at-the-rounds-size`.
"""
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROUND = HERE.parent.parent / "plant-round-2"
_where = os.environ.get("PLANT_HARNESS", str(ROUND / "plants.py"))
_spec = importlib.util.spec_from_file_location("plant_round_2_harness", _where)
harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(harness)
Plant = harness.Plant
R = harness.load("on-host/calls")  # the round's plants file: its texts, its sizes and its judge
judge = R.judge

M, P = R.M, R.P
D1, D, D_DROPS, RUNCALL, MOD1, NOFAULT_D1, ALL = R.D1, R.D, R.D_DROPS, R.RUNCALL, R.MOD1, R.NOFAULT_D1, R.ALL
HANG = f"check --size=reply-d-hang {ALL}"
NO_TIMEOUT = (M, "        if !query_is_on_the_wire { return None; }", "        if query_is_on_the_wire || true { return None; }")
MORE_WITH_NO_ANSWER = (M, R.END_EVIDENCE, "            _ => result == CallResult::AnswerMore || contains_sorted(&state.wire, &Message::CallAns(call.key, attempt, result)),")

PLANTS = [
    # Controls: the sizes the plants use, one with a bound lifted, and this model's new size.
    Plant("control-d1", D1, [], "no plant: reply-d1, at most once, a crash, a steal, a drop, a lapse"),
    Plant("control-d", D, [], "no plant: reply-d, honours keys with a status query, a crash and a steal"),
    Plant("control-d-drops", D_DROPS, [], "no plant: reply-d with a drop and a steal, no crash"),
    Plant("control-run-and-call", RUNCALL, [], "no plant: a run and a call (X-3 fails on purpose, F3)"),
    Plant("control-module-d1", MOD1, [], "no plant: one calling module's run at an at-most-once destination"),
    Plant("control-nofault-d1", NOFAULT_D1, [], "no plant: reply-d1 with no steal and no crash"),
    Plant("control-d1-bounds-lifted", f"check --size=reply-d1 --set MAX_STEALS=2 --set MAX_CRASHES=2 {ALL}", [],
          "lift a bound: reply-d1 with two steals and two crashes (epochs to 5)"),
    Plant("control-d-hang", HANG, [], "no plant: reply-d-hang, the round's reply-d with a drop and a steal, and a status query that may hang (K-4)"),

    # A guard weakened.
    Plant("send-without-the-go-ahead", D1, [(M, *R.G_BEGIN)],
          "guard weakened: G-BEGIN's half 'this node began it': a holder sends any attempt its view shows started (E-4, D29-2b; S-DOOR-12)"),
    Plant("end-answered-with-no-answer", D1, [(M, R.END_EVIDENCE, "            _ => true,")],
          "guard weakened: EndCall journals an answer, a page or a transient with no answer on the wire (E-5: 'answered only from the destination')"),
    Plant("end-more-pages-with-no-answer", MOD1, [MORE_WITH_NO_ANSWER],
          "guard weakened: a run's egress call is journaled 'more pages' with no answer on the wire (E-5; S-MODULE-11; K-1)"),
    Plant("settle-on-not-done", D, [(M, "        if result == StatusResult::Done {\n            return self.stage(state, node, RecordKey::Settle(call_id), RecordOp::Settle(call_id));",
                                     "        if true {\n            return self.stage(state, node, RecordKey::Settle(call_id), RecordOp::Settle(call_id));")],
          "guard weakened: GotStatus settles the call as done on any status answer, not-done included (E-5; S-DOOR-12)"),
    Plant("query-timeout-with-no-query-asked", D, [(M, "        if !query_is_on_the_wire { return None; }", "        let _ = query_is_on_the_wire;")],
          "guard weakened: QueryTimeout counts a status query as ended when none was asked, so G-QUERY lets a resend go (E-6; D29-2c)"),
    Plant("decide-without-a-lease", D1, [(M, "        state.is_holder(node) && nothing_in_flight && lease_is_live\n", "        let _ = lease_is_live;\n        state.is_holder(node) && nothing_in_flight\n"),
                                          (M, "        if !(nothing_in_flight && lease_is_live) { return None; }", "        if !nothing_in_flight { return None; }")],
          "guard weakened: G-LEASE out of Serving and stage (LS-1)"),

    # A rule taken out.
    Plant("g-one-out-of-valid", RUNCALL, [(M, *R.G_ONE_VALID)],
          "rule taken out: G-ONE in the step's valid for a Begin, the protocol's own copy kept (E-3; S-WORK-07)"),
    Plant("g-one-out-of-the-protocol", RUNCALL, [(M, *R.G_ONE_VALID), (P, R.G_ONE_PROTOCOL_COPY, "idle_call(call_id).is_some_and(|call| attempt == call.tries + 1 && attempt <= model.config.call_tries)")],
          "rule taken out of the protocol: G-ONE out of valid and of S-1a's copy, so only E-3 reads it (S-WORK-07)"),
    Plant("unload-mid-call", D1, [(M, *R.UNLOAD_MID_CALL)],
          "rule taken out: Unload then Load with a call still in flight, its memory lost (OPEN-2 for calls; S-DOOR-12 'reaches the egress adapter at least once'; K-3)"),
    Plant("unload-mid-call-no-fault", NOFAULT_D1, [(M, *R.UNLOAD_MID_CALL)],
          "the same, with no steal and no crash: the only route to an unsent unknown is the unload"),

    # A message dropped, or duplicated; a step taken out.
    Plant("go-ahead-used-twice", D1, [(M, *R.RETIRE)],
          "message duplicated: SendCall keeps its go-ahead, so a holder can send one journaled start twice (D29-2b, E-4)"),
    Plant("query-timeout-taken-out", HANG, [NO_TIMEOUT],
          "step taken out: no QueryTimeout (L-5; K-4), at the round's size with this model's hanging status query on"),
    Plant("query-timeout-taken-out-at-the-rounds-size", D_DROPS, [NO_TIMEOUT],
          "the same at the round's own size, where no status query hangs (MAX_HANGS 0), so nothing needs QueryTimeout"),

    # Two steps reordered, a key changed, a mapping changed.
    Plant("go-ahead-before-the-store", D1, [(M, "        if !record_is_stored { return None; }", "        let _ = record_is_stored;")],
          "reorder: Recheck gives the go-ahead before its Begin is stored (E-1, D29-1; S-DOOR-12, 'after the commit'); the round explained it"),
    Plant("send-with-a-key-of-the-attempt", D, [(M, *e) for e in R.KEY_OF_ATTEMPT],
          "G-KEY: each attempt is sent under a key of its own, not the one its commit stored (E-2; S-COMMIT-03's follow-on keys)"),
    Plant("hand-back-unknown-as-more-pages", MOD1, [(M, *R.REPLY_MAPPING)],
          "the kernel hands a run's function 'more pages' for an egress call that ended unknown (S-MODULE-11: 'the reply, failed or unknown'; D29-5; K-2)"),
]

# Each catch again, by this model's own shortest-run search, for the property its row cites.
EDITS = {p.name: (p.args, p.edits) for p in PLANTS}
for name, stop in [
    ("send-without-the-go-ahead", "E-4"), ("send-without-the-go-ahead", "D29-2b"),
    ("end-answered-with-no-answer", "E-5"), ("end-more-pages-with-no-answer", "E-5"), ("settle-on-not-done", "E-5"),
    ("query-timeout-with-no-query-asked", "E-6"), ("decide-without-a-lease", "LS-1"),
    ("g-one-out-of-valid", "S-1a"), ("g-one-out-of-the-protocol", "E-3"),
    ("unload-mid-call", "X-4"), ("unload-mid-call-no-fault", "X-4"),
    ("go-ahead-used-twice", "E-4"), ("go-ahead-used-twice", "D29-2b"),
    ("query-timeout-taken-out", "L-5"),
    ("send-with-a-key-of-the-attempt", "E-2"), ("hand-back-unknown-as-more-pages", "D29-5"),
]:
    args, edits = EDITS[name]
    PLANTS.append(Plant(f"{name}--shortest-{stop}", R.shortest(args, stop), edits, f"{name}, the shortest run to {stop}"))

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
