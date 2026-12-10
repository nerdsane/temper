"""on-host/calls: outside calls through the egress adapter (protocol 4.6) and calling modules' runs (decisions 28 to 30,
S-MODULE-11), under the fence at the reply; E-1 to E-6, decision 29's rules (D29-1 to D29-5), L-5.

The model has its own command line, not the small crate's, so `judge` below reads it. A full search here is DFS with
symmetry over nodes on four threads (`--check=all`, safety and L-5 as quiescence), as checks 75 and 76 run it, and the run
it prints for a failure is DFS's own, so its length is an upper bound. Each caught plant also runs `--mode=shortest
--stop=<id>` (BFS on one thread, no symmetry, the model's own shortest-run search), whose length is a shortest one.
X-3 fails at every size with two effects, on purpose (finding F3), and is not counted as a catch."""

import re

M = "src/model.rs"
CM = "src/calling_module.rs"
P = "src/properties.rs"
ALL = "--check=all --mode=dfs --sym --threads=4"
D1 = f"check --size=reply-d1 {ALL}"
D = f"check --size=reply-d --set MAX_DROPS=0 --set MAX_LAPSES=0 {ALL}"
D_DROPS = f"check --size=reply-d --set MAX_LAPSES=0 --set MAX_CRASHES=0 {ALL}"
RUNCALL = f"check --size=reply-run-and-call {ALL}"
MOD1 = f"check --size=reply-module-d1 {ALL}"
NOFAULT_D1 = f"check --size=reply-d1 --set MAX_STEALS=0 --set MAX_CRASHES=0 {ALL}"


def shortest(size_args, stop):
    """The model's own shortest-run search at a size, for one property."""
    words = [w for w in size_args.split() if w.startswith("--size=")]
    sets = re.findall(r"--set \S+", size_args)
    return f"check {' '.join(words)} {' '.join(sets)} --check=all --mode=shortest --stop={stop}"


G_BEGIN = ("contains_sorted(&node_state.began, &(call_id, attempt)) && call_in_view.phase == CallPhase::Started(attempt) // G-BEGIN",
           "call_in_view.phase == CallPhase::Started(attempt) // G-BEGIN")
RETIRE = ("        next.nodes[node as usize].began.retain(|entry| *entry != (call_id, attempt));\n", "")
KEY_OF_ATTEMPT = [
    ("insert_sorted(&mut next.wire, Message::CallReq(call.destination, call.key, attempt)); // G-KEY: the key its commit stored",
     "insert_sorted(&mut next.wire, Message::CallReq(call.destination, CallKey { client_key: call.key.client_key + attempt, ..call.key }, attempt)); // G-KEY"),
    ("next.note_for_properties(StepEvent::CallSent { call: call_id, destination: call.destination, key: call.key, attempt, by: node });",
     "next.note_for_properties(StepEvent::CallSent { call: call_id, destination: call.destination, key: CallKey { client_key: call.key.client_key + attempt, ..call.key }, attempt, by: node });"),
]
END_EVIDENCE = "            _ => contains_sorted(&state.wire, &Message::CallAns(call.key, attempt, result)),"
G_ONE_VALID = ("next_attempt_of_an_idle_call && !folded.another_effect_is_in_flight(call_id) // G-ONE",
               "next_attempt_of_an_idle_call // G-ONE")
G_ONE_PROTOCOL_COPY = "idle_call(call_id).is_some_and(|call| attempt == call.tries + 1 && attempt <= model.config.call_tries) && !another_in_flight(call_id)"
REPLY_MAPPING = ("            (CallPhase::Answered, _) | (CallPhase::Unknown, _) => Some(EgressReply::Unknown),",
                 "            (CallPhase::Answered, _) => Some(EgressReply::Unknown),\n            (CallPhase::Unknown, _) => Some(EgressReply::MorePages),")
# A probe: D29-5 with its own copy of what the kernel hands back to the function, so the step's mapping is not the property's.
D29_5_OWN_MAPPING = ("        let Some(reply) = call.reply_to_the_function() else { return false };",
                     """        let reply = match (call.phase, call.last) {
            (CallPhase::Answered, Some(CallResult::AnswerMore)) => EgressReply::MorePages,
            (CallPhase::Answered, Some(CallResult::Answer)) => EgressReply::LastPage,
            (CallPhase::Answered, _) | (CallPhase::Unknown, _) => EgressReply::Unknown,
            (CallPhase::Failed, _) => EgressReply::Failed,
            _ => return false,
        };""")
# A probe: E-5 reads a page with more as it reads a last page: answered only from the destination.
E5_READS_MORE = ("RecordOp::End(_, attempt, CallResult::Answer) => contains_sorted(&ghost.answers_ever_on_wire, &(call.key, attempt)),",
                 "RecordOp::End(_, attempt, CallResult::Answer | CallResult::AnswerMore) => contains_sorted(&ghost.answers_ever_on_wire, &(call.key, attempt)),")
UNLOAD_MID_CALL = ("""        if !view_is_behind { return None; }
        let view = self.view_fold(state, node);
        let every_call_in_view_ended = view.calls.iter().all(|(_, call)| call.has_ended());
        let every_run_in_view_ended = view.runs.iter().all(|(_, run)| run.result.is_some());
        if !every_call_in_view_ended { return None; }
        if !every_run_in_view_ended { return None; }
        let mut next = state.clone();
        next.nodes[node as usize].view_length = state.log.len() as u8; // G-LOAD""", """        let _ = view_is_behind;
        let view = self.view_fold(state, node);
        let every_run_in_view_ended = view.runs.iter().all(|(_, run)| run.result.is_some());
        if !every_run_in_view_ended { return None; }
        let mut next = state.clone();
        next.nodes[node as usize].view_length = state.log.len() as u8; // G-LOAD
        // an unload loses what the node held in memory: the go-aheads it had, what it sent, what it asked
        next.nodes[node as usize].began.clear();
        next.nodes[node as usize].called.clear();
        next.nodes[node as usize].queried.clear();
        if next == *state { return None; }""")
# A probe, S-DOOR-12's first words at an at-most-once destination: a call that ends unknown there was sent. With no steal and
# no crash F4's route is shut, so the probe holds on the model as it stands (probe-holds).
X4_AT_MOST_ONCE = ("""    if let RecordOp::End(call_id, _, CallResult::Unknown) = record.op {
        ghost.record_check(UNKNOWN_PUT_TO_QUERY, !unknown_end_skipped_the_status_query(model, &after, call_id));
    }""", """    if let RecordOp::End(call_id, _, CallResult::Unknown) = record.op {
        ghost.record_check(UNKNOWN_PUT_TO_QUERY, !unknown_end_skipped_the_status_query(model, &after, call_id));
        if let Some(call) = after.call(call_id) {
            if model.is_at_most_once(call.destination) && call.phase == CallPhase::Unknown {
                ghost.record_check(AT_MOST_ONCE_DESTINATION, contains_sorted(&ghost.keys_sent_to_at_most_once, &call.key));
            }
        }
    }""")

PLANTS = [
    # Controls: the sizes the plants use, and one with a bound lifted.
    Plant("control-d1", D1, [], "no plant: reply-d1, at most once, a crash, a steal, a drop, a lapse"),
    Plant("control-d", D, [], "no plant: reply-d, honours keys with a status query, a crash and a steal"),
    Plant("control-d-drops", D_DROPS, [], "no plant: reply-d with a drop and a steal, no crash"),
    Plant("control-run-and-call", RUNCALL, [], "no plant: a run and a call (X-3 fails on purpose, F3)"),
    Plant("control-module-d1", MOD1, [], "no plant: one calling module's run at an at-most-once destination"),
    Plant("control-nofault-d1", NOFAULT_D1, [], "no plant: reply-d1 with no steal and no crash"),
    Plant("control-d1-bounds-lifted", f"check --size=reply-d1 --set MAX_STEALS=2 --set MAX_CRASHES=2 {ALL}", [],
          "lift a bound: reply-d1 with two steals and two crashes (epochs to 5)"),

    # A guard weakened.
    Plant("send-without-the-go-ahead", D1, [(M, *G_BEGIN)],
          "guard weakened: G-BEGIN's half 'this node began it': a holder sends any attempt its view shows started (E-4, D29-2b; S-DOOR-12)"),
    Plant("end-answered-with-no-answer", D1, [(M, END_EVIDENCE, "            _ => true,")],
          "guard weakened: EndCall journals an answer, a page or a transient with no answer on the wire (E-5: 'answered only from the destination')"),
    Plant("end-more-pages-with-no-answer", MOD1,
          [(M, END_EVIDENCE, "            _ => result == CallResult::AnswerMore || contains_sorted(&state.wire, &Message::CallAns(call.key, attempt, result)),")],
          "guard weakened: a run's egress call is journaled 'more pages' with no answer on the wire (E-5; S-MODULE-11)"),
    Plant("settle-on-not-done", D, [(M, "        if result == StatusResult::Done {\n            return self.stage(state, node, RecordKey::Settle(call_id), RecordOp::Settle(call_id));",
                                     "        if true {\n            return self.stage(state, node, RecordKey::Settle(call_id), RecordOp::Settle(call_id));")],
          "guard weakened: GotStatus settles the call as done on any status answer, not-done included (E-5; S-DOOR-12)"),
    Plant("query-timeout-with-no-query-asked", D, [(M, "        if !query_is_on_the_wire { return None; }", "        let _ = query_is_on_the_wire;")],
          "guard weakened: QueryTimeout counts a status query as ended when none was asked, so G-QUERY lets a resend go (E-6; D29-2c)"),
    Plant("decide-without-a-lease", D1, [(M, "        state.is_holder(node) && nothing_in_flight && lease_is_live\n", "        let _ = lease_is_live;\n        state.is_holder(node) && nothing_in_flight\n"),
                                          (M, "        if !(nothing_in_flight && lease_is_live) { return None; }", "        if !nothing_in_flight { return None; }")],
          "guard weakened: G-LEASE out of Serving and stage (LS-1)"),

    # A rule taken out.
    Plant("g-one-out-of-valid", RUNCALL, [(M, *G_ONE_VALID)],
          "rule taken out: G-ONE in the step's valid for a Begin, the protocol's own copy kept (E-3; S-WORK-07)"),
    Plant("g-one-out-of-the-protocol", RUNCALL, [(M, *G_ONE_VALID), (P, G_ONE_PROTOCOL_COPY, "idle_call(call_id).is_some_and(|call| attempt == call.tries + 1 && attempt <= model.config.call_tries)")],
          "rule taken out of the protocol: G-ONE out of valid and of S-1a's copy, so only E-3 reads it (S-WORK-07: 'at most one effect per record is in flight')"),
    Plant("unload-mid-call", D1, [(M, *UNLOAD_MID_CALL)],
          "rule taken out: Unload then Load with a call still in flight, its memory lost (OPEN-2 for calls; S-DOOR-12 'reaches the authorizer at least once')"),
    Plant("unload-mid-call-no-fault", NOFAULT_D1, [(M, *UNLOAD_MID_CALL)],
          "the same, with no steal and no crash: the only route to an unsent unknown is the unload"),

    # A message dropped, or duplicated.
    Plant("go-ahead-used-twice", D1, [(M, *RETIRE)],
          "message duplicated: SendCall keeps its go-ahead, so a holder can send one journaled start twice (D29-2b, E-4)"),
    Plant("query-timeout-taken-out", D_DROPS, [(M, "        if !query_is_on_the_wire { return None; }", "        if query_is_on_the_wire || true { return None; }")],
          "step taken out: no QueryTimeout, so a dropped status query or answer leaves the call waiting for good (L-5)"),

    # Two steps reordered.
    Plant("go-ahead-before-the-store", D1, [(M, "        if !record_is_stored { return None; }", "        let _ = record_is_stored;")],
          "reorder: Recheck gives the go-ahead before its Begin is stored (E-1, D29-1; S-DOOR-12, 'after the commit')"),
    Plant("send-with-a-key-of-the-attempt", D, [(M, *e) for e in KEY_OF_ATTEMPT],
          "G-KEY: each attempt is sent under a key of its own, not the one its commit stored (E-2; S-COMMIT-03's follow-on keys)"),
    Plant("hand-back-unknown-as-more-pages", MOD1, [(M, *REPLY_MAPPING)],
          "the kernel hands a run's function 'more pages' for an egress call that ended unknown (S-MODULE-11: 'the reply, failed or unknown'; D29-5)"),
]

# Probes: the proposed property in the scratch copy, with the plant and without it.
PLANTS += [
    Plant("end-more-pages-with-no-answer+probe", MOD1,
          [(M, END_EVIDENCE, "            _ => result == CallResult::AnswerMore || contains_sorted(&state.wire, &Message::CallAns(call.key, attempt, result)),"),
           (P, *E5_READS_MORE)], "the plant, with E-5 reading a page with more as it reads a last page"),
    Plant("probe-e5-reads-more-holds", MOD1, [(P, *E5_READS_MORE)], "the probe alone, with no plant"),
    Plant("hand-back-unknown-as-more-pages+probe", MOD1, [(M, *REPLY_MAPPING), (P, *D29_5_OWN_MAPPING)],
          "the plant, with D29-5 reading the journal through its own copy of what the function is handed"),
    Plant("probe-d29-5-own-mapping-holds", MOD1, [(P, *D29_5_OWN_MAPPING)], "the probe alone, with no plant"),
    Plant("unload-mid-call-no-fault+probe", NOFAULT_D1, [(M, *UNLOAD_MID_CALL), (P, *X4_AT_MOST_ONCE)],
          "the plant, with a property that an unknown end at an at-most-once destination follows a send (the probe reports under E-4's bit, which holds in the control)"),
    Plant("probe-x4-holds-no-fault", NOFAULT_D1, [(P, *X4_AT_MOST_ONCE)], "the probe alone, with no steal or crash"),
]


def judge(code, stdout, stderr):
    """Each property that fails, with the length of its printed run; vacuous properties; witnesses not reached."""
    m = re.search(r"^(\S+ \S+|\S+) FAILS: shortest run, (\d+) steps; (\d+) states", stdout, re.M)
    if m:
        return f"{m[1]} ({m[2]}, shortest; {m[3]} states)"
    m = re.search(r"^(.+?): no failure in (\d+) states", stdout, re.M)
    if m:
        return f"NOT FOUND by the shortest search: {m[1]} holds over {m[2]} states"
    head = re.search(r"^states: (\d+) unique.*$", stdout, re.M)
    if code != 0 or not head:
        why = "memory cap" if code in (-6, -9, 134, 137) else "timeout" if code == 124 else f"exit {code}"
        return f"no result: {why} ({head[1] if head else '?'} states) {stderr.strip()[-200:]}"
    if "STOPPED" in head[0]:
        return f"no result: the search stopped at {head[1]} states"
    lines = stdout.splitlines()
    failed = []
    for i, line in enumerate(lines):
        p = re.match(r"^  (\S+) \S*\s+FAILS at ", line)
        if p:
            steps = 0
            for nxt in lines[i + 1:]:
                if re.match(r"^\s+\d+\. ", nxt):
                    steps += 1
                else:
                    break
            failed.append(f"{p[1]} ({steps}, DFS)")
    known = [f for f in failed if f.startswith("X-3 ")]
    caught = [f for f in failed if not f.startswith("X-3 ")]
    vacuous = re.findall(r"^  (\S+) \S*\s+vacuous at ", stdout, re.M)
    unreached = re.findall(r"^  ([WZ]-\S+)\s+NOT REACHED", stdout, re.M)
    words = ", ".join(caught) if caught else f"NOT CAUGHT ({head[1]} states)"
    if known:
        words += f"; X-3 fails as pinned (F3)"
    words += f"; {head[1]} states; vacuous: {' '.join(vacuous) or 'none'}; witnesses not reached: {' '.join(unreached) or 'none'}"
    return words

# Round two: the status query that never answers, as a probe for query-timeout-taken-out.
NEVER_ANSWERS = (M, "        let Message::StatusReq(destination, key, attempt) = query else { return None };\n        if !contains_sorted(&state.wire, &query) { return None; }",
                 "        let Message::StatusReq(destination, key, attempt) = query else { return None };\n        if true || !contains_sorted(&state.wire, &query) { return None; }")
NO_TIMEOUT = (M, "        if !query_is_on_the_wire { return None; }", "        if query_is_on_the_wire || true { return None; }")
PLANTS += [
    Plant("probe-status-query-never-answers-holds", D_DROPS, [NEVER_ANSWERS],
          "a proposed step, alone: the destination's status query never answers, so only QueryTimeout ends the wait"),
    Plant("query-timeout-taken-out+status-query-never-answers", D_DROPS, [NEVER_ANSWERS, NO_TIMEOUT],
          "the plant, with the status query that never answers"),
]

# Round two: each caught plant again, by the model's own shortest-run search, for the property its row cites.
EDITS = {p.name: (p.args, p.edits) for p in PLANTS}
for name, stop in [
    ("send-without-the-go-ahead", "E-4"), ("send-without-the-go-ahead", "D29-2b"),
    ("end-answered-with-no-answer", "E-5"), ("settle-on-not-done", "E-5"),
    ("query-timeout-with-no-query-asked", "E-6"), ("decide-without-a-lease", "LS-1"),
    ("g-one-out-of-valid", "S-1a"), ("g-one-out-of-the-protocol", "E-3"),
    ("go-ahead-used-twice", "E-4"), ("go-ahead-used-twice", "D29-2b"),
    ("send-with-a-key-of-the-attempt", "E-2"),
    ("end-more-pages-with-no-answer+probe", "E-5"), ("hand-back-unknown-as-more-pages+probe", "D29-5"),
    ("unload-mid-call-no-fault+probe", "E-4"), ("query-timeout-taken-out+status-query-never-answers", "L-5"),
]:
    args, edits = EDITS[name]
    PLANTS.append(Plant(f"{name}--shortest-{stop}", shortest(args, stop), edits, f"{name}, the shortest run to {stop}"))
