"""on-host/messages: S-WORK-05's messages between actors (protocol 4.3) under the fence at the reply: M-1 to M-6, S-2m, L-4.

The model has its own command line, not the small crate's, so `judge` below reads its words. Its complete searches are DFS
with symmetry over nodes on four threads, as check 75 runs it, and the run printed for a failure is an upper bound. Each
caught plant then runs again as `--mode=shortest --show=<id>`, the model's own breadth-first search on one thread with no
symmetry, whose run is a shortest one: those rows are named `<plant>@<id>`.
"""

import re

S = "src/steps.rs"
R = "src/records.rs"
P = "src/properties.rs"
DFS = "--mode=dfs --sym --threads=4"
SLICE = f"check --size=reply-slice {DFS}"
SLICE_Q = f"check --size=reply-slice --check=quiescence {DFS}"
SLICE_QX = f"check --size=reply-slice --set WITNESS=exact --check=quiescence {DFS}"
C3 = f"check --size=reply-c3 {DFS}"
W0M1X = f"check --size=reply-w0m1 --set WITNESS=exact {DFS}"
O0 = f"check --size=reply-o0 --set WORK=SendO {DFS}"
S1 = f"check --size=reply-s1 {DFS}"

G_ORDER = "when!(!config.choices.msg_order.is_v2() || !earlier_message_to_same_receiver_is_pending); // G-ORDER"
RESEND_BOUND = "when!(self.clock_is_within_message_bound(state.clock_of(node), &message)); // the resend bound"
G_STALE = "when!(self.clock_is_within_message_bound(clock, &message)); // G-STALE: a copy past the bound is dropped"
MDEDUP_BRANCH = ("            if let Some(entry) = self.unexpired_entry(&view, Key::Decide(message.id), clock) {\n                // G-MDEDUP: the first decision again",
                 "            if let Some(entry) = self.unexpired_entry(&view, Key::Decide(message.id), clock).filter(|_| false) {\n                // G-MDEDUP: the first decision again")
MDEDUP_VALID = ("Operation::Apply(_) | Operation::Reject(_) => self.config.kernel_redelivers(),",
                "Operation::Apply(_) | Operation::Reject(_) => false,")
END_UNKNOWN = ("        when!(self.redelivery_has_ended(state.clock_of(node), &pending.message));",
               "        when!(self.config.message_bound.is_some_and(|bound| state.clock_of(node) >= pending.message.at + bound));")

# The probe for MU-1: a ghost set when an Outcome(m, unknown) is journaled, and another when a receiver stages a decision
# after that; the property says the second never happens. Bits 2048 and 4096 of the witness events are free.
PROBE_UNKNOWN = [
    (S, "    fn confirmed(&self, next: &mut KernelState, actor: Actor, position: Position, record: &Record) {\n        let at_most_once = self.config.at_most_once();\n",
        "    fn confirmed(&self, next: &mut KernelState, actor: Actor, position: Position, record: &Record) {\n        let at_most_once = self.config.at_most_once();\n"
        "        if matches!(record.operation, Operation::Outcome(_, MessageOutcome::Unknown)) { note_event(next, 2048); }\n"),
    (S, "        when!(self.stage(&mut next, node, actor, Key::Decide(message.id), operation));\n        Some(next)\n",
        "        when!(self.stage(&mut next, node, actor, Key::Decide(message.id), operation));\n        if event_happened(state, 2048) { note_event(&mut next, 4096); }\n        Some(next)\n"),
    (P, "applies: |model| model.config.within_poll_period() && !holder_rechecks(model), assumes_clocks_within_skew: always },\n];",
        "applies: |model| model.config.within_poll_period() && !holder_rechecks(model), assumes_clocks_within_skew: always },\n"
        "    SafetyProperty { id: \"probe-U NoDecisionAfterUnknown\", holds: |_, state| !event_happened(state, 4096), needs: &[], applies: has_window, assumes_clocks_within_skew: has_window },\n"
        "    SafetyProperty { id: \"probe-W UnknownJournaled\", holds: |_, state| !event_happened(state, 2048), needs: &[], applies: has_window, assumes_clocks_within_skew: never },\n];"),
]

PLANTS = [
    Plant("control-slice", SLICE, [], "no plant: reply-slice, every safety property (check 75's row)"),
    Plant("control-slice-quiescence", SLICE_Q, [], "no plant: L-4 as quiescence at reply-slice"),
    Plant("control-slice-quiescence-exact", SLICE_QX, [], "no plant: the same with the witness ghost in the state's identity"),
    Plant("control-c3", C3, [], "no plant: three messages to g, no fault (M-2's size)"),
    Plant("control-w0m1-exact", W0M1X, [], "no plant: one message, S2's window constants, the exact ghost (M-1 with a finite window)"),
    Plant("control-o0", O0, [], "no plant: the other app's Ping and a DeployOther (M-6)"),
    Plant("control-s1", S1, [], "no plant: slice plus a Spawn, so messages apply as well as refuse"),
    Plant("control-c3-with-faults", f"check --size=reply-c3 --set MAX_CRASHES=1 --set MAX_STEALS=1 --set MAX_DROPS=1 {DFS}", [],
          "lift a bound: no plant, three messages to g with a crash, a steal and a drop (the author ran this only as random walks)"),
    Plant("control-slice-two-steals", f"check --size=reply-slice --set MAX_STEALS=2 {DFS}", [],
          "lift a bound: no plant, reply-slice with two steals, so epochs reach 3 on one actor"),
    Plant("probe-unknown-holds", W0M1X, PROBE_UNKNOWN, "no plant: the probe for MU-1 on the model as it stands"),

    # SPEC S-WORK-05's planted defect and its variants.
    Plant("delivers-in-any-order", C3, [(S, G_ORDER, "// G-ORDER taken out")],
          "SPEC's planted defect (L2-087): the holder delivers pending messages in any order (G-ORDER out)"),
    Plant("delivers-in-any-order-slice", SLICE, [(S, G_ORDER, "// G-ORDER taken out")], "the same, at reply-slice"),
    Plant("applies-a-redelivered-copy-without-dedup", SLICE, [(S, *MDEDUP_BRANCH), (R, *MDEDUP_VALID)],
          "SPEC's variant: the receiver decides a redelivered copy with no dedup check (G-MDEDUP out of Receive and of valid)"),
    Plant("refuses-without-committing", f"check --size=reply-s1 --set MSG_REFUSAL=AppliedIdsOnly {DFS}", [],
          "SPEC's variant: a receiver refuses without committing a record (MSG_REFUSAL's second value), so a late copy may apply"),
    Plant("message-only-in-the-hosts-send", SLICE_QX,
          [(S, "when!(!state.on_wire(&WireEntry::Message(message))); // a resend only after a loss",
            "when!(!state.on_wire(&WireEntry::Message(message)) && !was_delivered(state, id)); // a resend only after a loss")],
          "SPEC's variant: a message is sent once, by the host's send, and never again from its commit (no redelivery)"),

    # A guard weakened.
    Plant("next-waits-only-for-the-earlier-reply", SLICE,
          [(S, "entry.outcome.is_none()\n                && config.receiver_of(entry.message.id) == config.receiver_of(id)",
            "entry.outcome.is_none()\n                && !state.wire.iter().any(|w| matches!(w, WireEntry::Reply(m, _) if m.id == entry.message.id))\n                && config.receiver_of(entry.message.id) == config.receiver_of(id)")],
          "guard weakened: G-ORDER lets the next message go once the earlier one's reply is on the wire, before its outcome is in the sender's log ('only once the earlier one's outcome is in the sender's log')"),
    Plant("receive-takes-a-copy-past-its-bound", W0M1X, [(S, G_STALE, "// G-STALE taken out")],
          "guard weakened: the receiver decides a copy whose commit time is past the bound on its clock (G-STALE out)"),
    Plant("unknown-without-twice-the-skew", W0M1X, [(S, *END_UNKNOWN)],
          "guard weakened: the sender journals unknown at the bound, without twice the stated skew ('only after the bound plus twice the stated clock skew')"),
    Plant("unknown-without-twice-the-skew+probe", W0M1X, [(S, *END_UNKNOWN)] + PROBE_UNKNOWN,
          "the same, with the probe property for MU-1"),
    Plant("outcome-journaled-for-a-settled-message", SLICE,
          [(S, "        self.view(state, node, SENDER).pending(message.id)?;\n", "        let _ = self.view(state, node, SENDER).pending(message.id);\n"),
           (R, "Operation::Outcome(id, _) => folded.pending(id).is_some(),", "Operation::Outcome(id, _) => { let _ = id; true }")],
          "guard weakened: ReceiveReply journals an outcome for a message that already has one (in the step and in valid)"),
    Plant("other-app-applies-past-its-schema", O0,
          [(R, "if actor == Actor::O && state.other_app_version > 0 {", "if false && actor == Actor::O && state.other_app_version > 0 {")],
          "guard weakened: the other app's receiver applies a Ping its deployed schema no longer accepts (G-SCHEMA out; S-WORK-06)"),

    # The fence at the reply.
    Plant("recheck-without-the-epoch", SLICE,
          [(S, "        when!(store.epoch == local.epoch); // G-RECHECK\n        let area = store.area(local.epoch)?;",
            "        let area = store.area(local.epoch)?;")],
          "rule out: Recheck confirms without reading the epoch record (G-RECHECK out of the record's own reply; S-CLUSTER-05)"),
    Plant("recheck-before-the-record-is-stored", SLICE, [(S, "when!(is_stored); // G-ACK", "let _ = is_stored; // G-ACK")],
          "reorder: a record is confirmed, and its message sent or its reply answered, before the store holds it (S-LOG-02)"),
    Plant("snap-leaves-out-the-newest-record", SLICE,
          [(S, "        let restored = store.load();\n", "        let restored = { let r = store.load(); View { length: r.length.saturating_sub(1), ..r } };\n")],
          "message dropped: a new owner's first snapshot leaves out the newest record of the restore ('a holder that restores a commit delivers that commit's messages')"),
    Plant("serves-before-its-snap-is-stored", SLICE,
          [(S, "(recovering.in_flight, recovering.view, recovering.snapshot_position) = (Some(InFlightPart { position, record }), EMPTY_VIEW, 0);",
            "(recovering.in_flight, recovering.view, recovering.snapshot_position, recovering.role) = (None, restored, 0, Role::Holder);")],
          "reorder: a new owner serves from the restore before its first snapshot is stored (section 0, S-CLUSTER-05)"),
    Plant("area-position-unchecked", SLICE,
          [(S, "when!(store.area(epoch).is_some_and(|area| area.records.len() == position as usize)); // G-POS",
            "when!(store.area(epoch).is_some()); // G-POS")],
          "guard weakened: a part lands at the end of its area whatever position it names, so a part sent again lands twice (G-POS)"),
    Plant("serves-before-adopting", SLICE,
          [(S, "when!(!self.control_position_is_checked(actor) || adopted_latest_change); // G-ADOPT: Adopt first",
            "let _ = adopted_latest_change; // G-ADOPT taken out")],
          "reorder: a new holder serves before it adopts the latest change (G-ADOPT; 'at or after the control actor's position its sender ran under')"),
    Plant("stage-without-the-cp-check", SLICE,
          [(S, "        if self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP",
            "        if false && self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP")],
          "guard weakened: a holder stages under an older control position than its log already holds (G-CP in stage)"),
    Plant("repeat-left-unanswered", SLICE_Q, [(S, *MDEDUP_BRANCH)],
          "message dropped: a repeat of a decided message gets no answer from the index (valid still refuses a second decision)"),

    # A bound lifted.
    Plant("resends-past-the-bound", W0M1X, [(S, RESEND_BOUND, "// the resend bound taken out")],
          "bound lifted: the sender's holder resends a message past MSG_BOUND (the receiver's G-STALE stays)"),
    Plant("resends-past-the-bound-and-stale-taken", W0M1X, [(S, RESEND_BOUND, "// the resend bound taken out"), (S, G_STALE, "// G-STALE taken out")],
          "bound lifted on both ends: resends past MSG_BOUND and G-STALE out"),
]


def judge(code, stdout, stderr):
    """What one run of the messages model said: each property that fails with its printed run's length, vacuous and
    witness words; for --mode=shortest, the shortest run's length."""
    m = re.search(r"^shortest: (\d+) steps to the first state where (\S+) (fails|holds); (\d+) states", stdout, re.M)
    if m:
        return f"{m[2]} ({m[1]}, shortest; {m[4]} states)"
    m = re.search(r"^shortest: no state where (\S+) \S+ within the search; (\d+) states, ([0-9.]+) s", stdout, re.M)
    if m:
        if float(m[3]) >= 1100:
            return f"no result: the shortest search for {m[1]} reached its time limit ({m[2]} states)"
        return f"shortest search found no failing state of {m[1]} ({m[2]} states)"
    head = re.search(r"^states: (\d+) unique.*$", stdout, re.M)
    if "panicked" in stderr:
        panic = re.search(r"panicked at ([^\n]*)", stderr)
        return f"no result: the model panicked ({panic[1] if panic else '?'}), so the search covers nothing"
    if code not in (0, 1) or not head:
        why = "memory cap" if code in (-6, -9, 134, 137) else "timeout" if code == 124 else f"exit {code}"
        return f"no result: {why} ({head[1] if head else '?'} states) {stderr.strip()[-300:]}"
    stopped = "STOPPED" in head[0]
    lines = stdout.splitlines()
    failed = []
    for i, line in enumerate(lines):
        p = re.match(r"^  (\S+) \S+\s+FAILS at", line)
        if p:
            steps = 0
            for nxt in lines[i + 1:]:
                if re.match(r"^\s+\d+\. ", nxt):
                    steps += 1
                else:
                    break
            failed.append(f"{p[1]} ({steps}, upper bound)")
    vacuous = re.findall(r"^  (\S+) \S+\s+vacuous at", stdout, re.M)
    unreached = re.findall(r"^  (W-\S+)\s+NOT REACHED", stdout, re.M)
    if stopped and not failed:
        return f"no result: the search stopped at {head[1]} states"
    words = ", ".join(failed) if failed else f"NOT CAUGHT ({head[1]} states)"
    if stopped:
        words += f" (found before the search stopped at {head[1]} states)"
    words += f"; vacuous: {' '.join(vacuous) or 'none'}; not reached: {' '.join(unreached) or 'none'}"
    return words

# The search's canonical form keeps two merges that assume G-RECHECK: R13 empties a stale holder's part, and R18 makes a
# holder of an area a later Snap cut off a Follower at once. With them in, a plant of G-RECHECK changes no state (the
# first run's `recheck-without-the-epoch` has the control's state count exactly), so these plants take them out with it.
SEARCH = "src/search.rs"
R13_OFF = (SEARCH, "            if local.epoch != current && local.in_flight.is_some() {", "            if false && local.epoch != current && local.in_flight.is_some() {")
R18_OFF = (SEARCH, "            if local.is_recovering_or_holder() && local.epoch < newest {", "            if false && local.is_recovering_or_holder() && local.epoch < newest {")
RECHECK_OUT = (S, "        when!(store.epoch == local.epoch); // G-RECHECK\n        let area = store.area(local.epoch)?;", "        let area = store.area(local.epoch)?;")
SERVE_EARLY = (S, "(recovering.in_flight, recovering.view, recovering.snapshot_position) = (Some(InFlightPart { position, record }), EMPTY_VIEW, 0);",
               "(recovering.in_flight, recovering.view, recovering.snapshot_position, recovering.role) = (None, restored, 0, Role::Holder);")

PLANTS += [
    Plant("control-o0-merges-off", O0, [R13_OFF, R18_OFF], "no plant: reply-o0 with R13 and R18 out (the author's RESULTS: 3,839,576 states)"),
    Plant("control-slice-merges-off", SLICE, [R13_OFF, R18_OFF], "no plant: reply-slice with R13 and R18 out"),
    Plant("recheck-without-the-epoch-merges-off", O0, [RECHECK_OUT, R13_OFF, R18_OFF],
          "rule out: Recheck confirms without reading the epoch record, with the two merges that assume it out (S-CLUSTER-05)"),
    Plant("recheck-without-the-epoch-merges-off-slice", SLICE, [RECHECK_OUT, R13_OFF, R18_OFF], "the same, at reply-slice"),
    Plant("serves-before-its-snap-is-stored-merges-off", SLICE, [SERVE_EARLY, R13_OFF, R18_OFF],
          "reorder: a new owner serves from the restore before its first snapshot is stored, merges out"),
]

# A message sent from the part on its way, before its commit is confirmed: the confirm-before-store plant above can't be
# said in this model, whose view is a prefix of what is stored (R3), and panics there; this says the same at Deliver.
DELIVER_EARLY = [
    (S, """        let pending = view.pending(id)?; // G-CONFIRMED: only from the confirmed view
        let message = pending.message;""", """        let on_its_way = state.actor_on(node, SENDER).in_flight.and_then(|part| match part.record.operation {
            Operation::Client(key) if (MessageId { key, commit_position: part.position }) == id => Some((part.record.stored_message(key, part.position), part.position)),
            _ => None,
        });
        let (message, commit_position) = match view.pending(id) { Some(pending) => (pending.message, pending.commit_position), None => on_its_way? }; // G-CONFIRMED weakened"""),
    (S, "&& entry.commit_position < pending.commit_position", "&& entry.commit_position < commit_position"),
    (SEARCH, """                        steps.extend([Deliver(node, id), EndUnknown(node, id)]);
                    }
                }
            }""", """                        steps.extend([Deliver(node, id), EndUnknown(node, id)]);
                    }
                }
                if let Some(part) = state.actor_on(node, SENDER).in_flight
                    && let Operation::Client(key) = part.record.operation
                    && config.workload[key as usize].receiver().is_some()
                {
                    steps.push(Deliver(node, MessageId { key, commit_position: part.position }));
                }
            }"""),
]
PLANTS += [
    Plant("delivers-from-the-part-on-its-way", SLICE, DELIVER_EARLY,
          "reorder: the holder delivers a message from its Send's part on its way, before the commit is confirmed ('delivers it after the commit, from its confirmed view'; G-CONFIRMED)"),
]

# R11 drops a part whose position is filled, which assumes G-POS: the first run's `area-position-unchecked` has the control's
# state count exactly. These take that rule of R11 out with it.
R11_FILLED_OFF = (SEARCH, "                    (_, area) => area.is_none_or(|area| position as usize >= area.records.len()),",
                  "                    (_, area) => { let _ = area; true }")
G_POS_OUT = (S, "when!(store.area(epoch).is_some_and(|area| area.records.len() == position as usize)); // G-POS",
             "when!(store.area(epoch).is_some()); // G-POS")
PLANTS += [
    Plant("control-o0-r11-filled-off", O0, [R11_FILLED_OFF], "no plant: reply-o0 with R11's filled-position rule out"),
    Plant("area-position-unchecked-r11-off", O0, [G_POS_OUT, R11_FILLED_OFF],
          "guard weakened: a part lands at the end of its area whatever position it names (G-POS), with R11's rule that assumes it out"),
]

# G-CP in stage is backed by valid's own G-CP ("never back"): the first run's `stage-without-the-cp-check` has the control's
# state count exactly. This takes both out.
PLANTS += [
    Plant("stage-and-valid-without-the-cp-check", SLICE,
          [(S, "        if self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP",
            "        if false && self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP"),
           (R, "if self.config.barrier_before_answer() && record.control_position < folded.control_position {",
            "if false && self.config.barrier_before_answer() && record.control_position < folded.control_position {")],
          "guard weakened: a holder stages under an older control position than its log holds, G-CP out of stage and of valid"),
]


# The second run: each caught plant's shortest run, on one thread by breadth first with no symmetry (`--mode=shortest`).
def shortest(plant, show, args=None, check=""):
    base = next(p for p in PLANTS if p.name == plant)
    words = [w for w in (args or base.args).split() if w not in ("--mode=dfs", "--sym") and not w.startswith("--threads")]
    return Plant(f"{plant}@{show}", " ".join(words) + f"{check} --mode=shortest --show={show}", base.edits, f"shortest run of {plant} to {show}")

PLANTS += [
    shortest("delivers-in-any-order", "M-2"),
    shortest("other-app-applies-past-its-schema", "M-6"),
    shortest("receive-takes-a-copy-past-its-bound", "M-1"),
    shortest("resends-past-the-bound-and-stale-taken", "M-1"),
    shortest("unknown-without-twice-the-skew+probe", "probe-U"),
    shortest("snap-leaves-out-the-newest-record", "S-2m"),
    shortest("snap-leaves-out-the-newest-record", "M-4"),
    shortest("repeat-left-unanswered", "L-4"),
    shortest("message-only-in-the-hosts-send", "L-4", args=SLICE_Q),
]

# The third run. The second run's R18_OFF kept R18's forgetting of the cut-off area while leaving its holder a holder, and
# the model panicked with no plant in: that edit was mine, not the model's. This takes R18 out whole, at its call.
R18_WHOLE_OFF = (SEARCH, "            forget_what_a_later_snap_cut_off(&mut next);", "            // R18 taken out")
ADOPT_OUT = (S, "when!(!self.control_position_is_checked(actor) || adopted_latest_change); // G-ADOPT: Adopt first", "let _ = adopted_latest_change; // G-ADOPT taken out")
CP_STAGE_OUT = (S, "        if self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP",
                "        if false && self.control_position_is_checked(actor) && adopted < view.control_position {\n            return false; // G-CP")
CP_VALID_OUT = (R, "if self.config.barrier_before_answer() && record.control_position < folded.control_position {",
                "if false && self.config.barrier_before_answer() && record.control_position < folded.control_position {")
PLANTS += [
    Plant("control-o0-r13-r18-off", O0, [R13_OFF, R18_WHOLE_OFF], "no plant: reply-o0 with R13 and R18 out whole"),
    Plant("recheck-without-the-epoch-r13-r18-off", O0, [RECHECK_OUT, R13_OFF, R18_WHOLE_OFF],
          "rule out: G-RECHECK out of Recheck, with R13 and R18 out whole (S-CLUSTER-05)"),
    Plant("adopt-and-both-cp-checks-out", SLICE, [ADOPT_OUT, CP_STAGE_OUT, CP_VALID_OUT],
          "guards out together: G-ADOPT, and G-CP in stage and in valid (each alone changes nothing M-5 reads)"),
    shortest("delivers-from-the-part-on-its-way", "M-4"),
]
