"""on-host/claims: unique keys and grant uses (protocol 4.4) under the fence at the reply; S-COMMIT-04, S-COMMIT-03, S-POLICY-04.

The model has its own command line, not the small crate's. A run's verdicts are read by `judge` below. Its searches are DFS
with symmetry over nodes, as checks 75 and 76 run it; the run printed for a failure is the model's own, shortened by dropping
steps while it still fails, so a length is an upper bound."""

import re

M = "src/model.rs"
C0D0 = "--set CRASHES=0 --set DROPS=0 --mode=dfs --sym"
SLICE = f"check --size=reply-slice {C0D0}"
USLICE = f"check --size=reply-uslice {C0D0}"
GCLOSE = f"check --size=reply-gclose {C0D0}"
VAGAIN = f"check --size=reply-vagain {C0D0}"
QUIET = f"check --size=reply-gonly --check=quiescence {C0D0}"

ABANDON_VALID = ("RecordOp::Abandon(claim) => !folded.abandoned.contains(&claim) && !folded.carried.contains(&claim), // G-ABANDON",
                 "RecordOp::Abandon(claim) => !folded.abandoned.contains(&claim), // G-ABANDON")
BOUND_BRANCH = ("""        } else if view.carried.contains(&claim) {
            when(self.may_send(state, node, claim.actor))?; // G-RECHECK
            next.wire.insert(Message::CheckAnswer(claim, BOUND))
        } else {""", """        } else {""")
G_CLAIM = ("claim.is_some_and(|claim| !folded.abandoned.contains(&claim) && names_its_slot(claim)); // G-CLAIM: names its slot",
           "claim.is_some_and(|claim| names_its_slot(claim)); // G-CLAIM: names its slot")
PENDING = ("        when(pending == claim && lease_is_held)?;",
           "        when(pending.actor == claim.actor && pending.slot == claim.slot && lease_is_held)?;")
CLAIM_ID = "let claim = ClaimId { actor, key, epoch: node_actor.epoch, position: node_actor.view_len, slot: claim_slot }; // F10: names its slot"

PLANTS = [
    Plant("control-slice", SLICE, [], "no plant: two claimers of one value, one steal (check 76's row)"),
    Plant("control-uslice", USLICE, [], "no plant: two spenders of one use"),
    Plant("control-gclose", GCLOSE, [], "no plant: a create, then a close and its GiveUp"),
    Plant("control-vagain", VAGAIN, [], "no plant: one actor's second create of the value"),
    Plant("control-gonly-quiescence", QUIET, [], "no plant: liveness as quiescence, one claimer"),
    Plant("control-gclose-every-fault", "check --size=reply-gclose --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, reply-gclose with its crash and its drop back (1 crash, 1 steal, 1 drop, 1 reload)"),
    Plant("control-slice-two-steals", "check --size=reply-slice --set CRASHES=0 --set DROPS=0 --set STEALS=2 --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, two claimers with two steals (epoch 3 on either actor)"),
    Plant("control-gonly-quiescence-every-fault", "check --size=reply-gonly --check=quiescence --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, liveness with every fault (check 75's row)"),

    # A rule taken out.
    Plant("check-never-answers-bound", SLICE, [BOUND_BRANCH, ABANDON_VALID],
          "rule taken out: AnswerCheck's `bound` answer, and G-ABANDON's carried half, so a claimer abandons a claim its record carries (S-COMMIT-04: 'answering bound if a record carries the claim')"),
    Plant("one-holder-per-slot-taken-out", SLICE, [
        ("        } else if hold == Hold::Free {\n            self.stage(next, node, holder_actor, RecordKey::Claim(claim), RecordOp::Claim(claim, slot))?;",
         "        } else if !matches!(hold, Hold::Bound(_)) {\n            self.stage(next, node, holder_actor, RecordKey::Claim(claim), RecordOp::Claim(claim, slot))?;"),
        ("!folded.seen.iter().any(|entry| entry.key == RecordKey::Claim(claim)) && folded.hold[slot.index()] == Hold::Free",
         "!folded.seen.iter().any(|entry| entry.key == RecordKey::Claim(claim))")],
          "rule taken out: the registry grants a claimed (not yet bound) slot to a second claimer, in GrantClaim and in valid (S-COMMIT-04, U-1)"),
    Plant("give-up-applies-twice", GCLOSE, [
        ("let already_decided = self.seen_unexpired(&view, RecordKey::Decide(give_up), self.clock(state, node)).is_some(); // G-MDEDUP",
         "let already_decided = false; // G-MDEDUP"),
        ("        if key_is_deduplicated && self.seen_unexpired(folded, record.key, record.at).is_some() { return false } // G-DEDUP",
         "        if key_is_deduplicated && !matches!(record.op, RecordOp::Apply(_)) && self.seen_unexpired(folded, record.key, record.at).is_some() { return false } // G-DEDUP")],
          "rule taken out: the registry's dedup of a GiveUp, at Receive and in valid (S-WORK message once; M-1)"),

    # A guard weakened.
    Plant("abandon-valid-ignores-a-carried-claim", SLICE, [ABANDON_VALID],
          "guard weakened: valid lets an Abandon follow a record that carries the claim; AnswerCheck's own test stays (S-COMMIT-04: 'an abandon record after which none may')"),
    Plant("settle-releases-a-bound-claim", SLICE, [("        let (key, op) = if is_bound {", "        let (key, op) = if is_bound && false {")],
          "guard weakened: SettleClaim releases whatever the claimer answered, bound included (S-COMMIT-04: 'a claim is released once its move can no longer commit'; U-4)"),
    Plant("settle-binds-an-abandoned-claim", SLICE, [("        let (key, op) = if is_bound {", "        let (key, op) = if is_bound || true {")],
          "guard weakened: SettleClaim binds whatever the claimer answered, abandoned included, so a value is held for good by a claim no record carries (S-COMMIT-04)"),
    Plant("carry-an-abandoned-claim", SLICE, [G_CLAIM],
          "guard weakened: G-CLAIM's 'not abandoned' half: a record may carry a claim its own log abandoned (U-3)"),
    Plant("got-claim-takes-another-attempts-grant", SLICE, [PENDING],
          "guard weakened: GotClaim takes a granted answer for any attempt of the same actor and slot, not only its own claim id (S-COMMIT-04: 'a new attempt is a new one')"),
    Plant("got-claim-takes-another-attempts-abandoned-grant", SLICE, [PENDING, G_CLAIM],
          "two guards weakened at once: the two above, so an older attempt's grant, abandoned since, can be carried (U-3)"),
    Plant("grant-answers-taken-from-a-stale-view", SLICE, [
        ("            let view_is_fresh = self.view_is_fresh(state, node, holder_actor); // G-FRESH\n            when(view_is_fresh)?;\n            let named_actor",
         "            let view_is_fresh = self.view_is_fresh(state, node, holder_actor); // G-FRESH\n            let _ = view_is_fresh;\n            let named_actor")],
          "guard weakened: GrantClaim's G-FRESH before a `taken` answer, so a registry holder with a stale view names a holder (S-COMMIT-04's typed conflict naming the holder; S-2(d), S-2(g))"),
    Plant("check-abandons-a-live-attempt", SLICE, [("        when(!attempt_is_live && lease_is_held)?;", "        when(lease_is_held)?;")],
          "guard weakened: AnswerCheck abandons a claim whose attempt is still live on that node (S-COMMIT-04: released 'once its move can no longer commit')"),
    Plant("claim-id-without-its-epoch", SLICE, [(CLAIM_ID, CLAIM_ID.replace("epoch: node_actor.epoch", "epoch: 1"))],
          "guard weakened: the claim id leaves out the epoch, so a new holder's attempt at the same position is the old holder's claim (S-COMMIT-04: the id digests 'epoch and position')"),
    Plant("claim-id-without-its-position", VAGAIN, [(CLAIM_ID, CLAIM_ID.replace("position: node_actor.view_len", "position: 0"))],
          "guard weakened: the claim id leaves out the position, so a repeat after its attempt ended is the old claim (S-COMMIT-04: 'a repeat whose claim's attempt has ended is a new claim')"),

    # Two steps reordered.
    Plant("give-up-sent-when-the-close-is-staged", GCLOSE, [
        ("            self.stage(next, node, actor, RecordKey::Client(key), RecordOp::Client(op, None))?;\n        }\n        Some(())\n    }\n\n    /// StoreReceive (4.1)",
         "            self.stage(next, node, actor, RecordKey::Client(key), RecordOp::Client(op, None))?;\n            if op == ClientOp::Close { next.wire.insert(Message::GiveUp(GiveUpId { from: actor, key })) }\n        }\n        Some(())\n    }\n\n    /// StoreReceive (4.1)")],
          "reorder: the GiveUp leaves when the Close is staged, before it commits (S-COMMIT-04: 'released by a message after the move that gives it up commits'; M-4)"),
    Plant("claim-asked-before-the-repeat-test", VAGAIN, [
        ("        let repeat = if self.repeats_are_keyed() { self.seen_unexpired(&view, RecordKey::Client(key), now) } else { None };\n        let record_exists",
         "        let repeat = if self.repeats_are_keyed() && self.slot_to_claim(op).is_none() { self.seen_unexpired(&view, RecordKey::Client(key), now) } else { None };\n        let record_exists")],
          "reorder: a request that needs a claim goes to the claim before the repeat test, so a repeat of a committed create claims again (S-COMMIT-03: a repeat gets its first receipt 'before any check'; S-COMMIT-04: 'a repeat of the same create is answered by S-COMMIT-03')"),

    # A message dropped.
    Plant("check-is-never-asked", QUIET, [("        when(!state.wire.contains(&Message::Check(claim)))?;", "        when(false && !state.wire.contains(&Message::Check(claim)))?;")],
          "message dropped for good: AskCheck never sends its Check, so a granted claim is never bound or released (L-6)"),
    Plant("give-up-is-never-delivered", f"check --size=reply-gclose --check=quiescence {C0D0}", [
        ("        when(kernel_redelivers && self.is_holder(state, node, actor))?;", "        when(false && kernel_redelivers && self.is_holder(state, node, actor))?;")],
          "message dropped for good: a Close's GiveUp is never sent, so the value stays held by a closed record (S-COMMIT-04's release message; L-4, L-9)"),
    Plant("claim-answer-lost-with-no-resend", f"check --size=reply-gonly --check=quiescence --set CRASHES=0 --mode=dfs --sym", [
        ("        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n        when(self.may_send(state, node, actor))?; // G-RECHECK\n        next.wire.insert(request);",
         "        when(false && self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n        when(self.may_send(state, node, actor))?; // G-RECHECK\n        next.wire.insert(request);")],
          "message dropped, step taken out: ClaimResend never sends a lost claim request again, with one drop allowed (L-2, L-8)"),
    Plant("claim-resend-skips-the-recheck", SLICE, [
        ("        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n        when(self.may_send(state, node, actor))?; // G-RECHECK\n",
         "        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n")],
          "guard weakened: G-RECHECK on ClaimResend, so a replaced holder of the claimer resends its claim request (section 0: every send passes the check)"),

    # A bound lifted.
    Plant("max-log-lifted-with-two-rounds", "check --size=reply-vagain --set CRASHES=0 --set DROPS=0 --set MAX_LOG=10 --set ROUNDS=2 --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, MAX_LOG 10 and a second round of retries for each request"),
]

BIND = ("        let (key, op) = if is_bound {", "        let (key, op) = if is_bound || true {")
LIVE = ("        when(!attempt_is_live && lease_is_held)?;", "        when(lease_is_held)?;")
PLANTS += [
    Plant("control-vagain-every-fault", "check --size=reply-vagain --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, reply-vagain with its crash and its drop back"),
    Plant("control-gclose-a-crash", "check --size=reply-gclose --set DROPS=0 --mode=dfs --sym --threads=4", [],
          "lift a bound: no plant, reply-gclose with its crash back"),
    Plant("control-slice-quiescence", f"check --size=reply-slice --check=quiescence {C0D0}", [], "no plant: liveness as quiescence, two claimers"),
    Plant("settle-binds-an-abandoned-claim-gonly-quiescence", QUIET, [BIND],
          "guard weakened (as settle-binds-an-abandoned-claim), liveness as quiescence with one claimer (L-8)"),
    Plant("settle-binds-an-abandoned-claim-slice-quiescence", f"check --size=reply-slice --check=quiescence {C0D0}", [BIND],
          "guard weakened (as settle-binds-an-abandoned-claim), liveness as quiescence with two claimers (L-8's excuse)"),
    Plant("check-abandons-a-live-attempt-and-it-is-carried", SLICE, [LIVE, G_CLAIM],
          "two guards weakened at once: AnswerCheck abandons a live attempt, and G-CLAIM lets that attempt's grant be carried anyway (U-3)"),
]

# A probe: the property CL-1 proposes, added in the scratch copy, with the plant and with none.
P = "src/props.rs"
U5 = [(P, """/// SC-5 as FENCE's row replaces it""", """/// U-5 (proposed): a claim is bound only once a record of its claiming actor carries it.
fn each_bound_claim_is_carried(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| log.iter().all(|record| match record.op {
        RecordOp::Bind(claim) => state.log_of(claim.actor).iter().any(|other| other.carried_claim().is_some_and(|(carried, _)| carried == claim)),
        _ => true,
    }))
}
/// SC-5 as FENCE's row replaces it"""),
      (P, """    SafetyProperty { id: "U-4 ReleaseOnlyRuledOut", holds: each_released_claim_was_abandoned_and_never_carried, witnesses: &["W-U1"], applies: has_claims },""",
       """    SafetyProperty { id: "U-4 ReleaseOnlyRuledOut", holds: each_released_claim_was_abandoned_and_never_carried, witnesses: &["W-U1"], applies: has_claims },
    SafetyProperty { id: "U-5 BindOnlyCarried (proposed)", holds: each_bound_claim_is_carried, witnesses: &[], applies: has_claims },""")]
PLANTS += [
    Plant("settle-binds-an-abandoned-claim+probe", SLICE, [BIND] + U5, "the plant, with the proposed U-5 added"),
    Plant("probe-holds-slice", SLICE, U5, "the proposed U-5, no plant"),
    Plant("probe-holds-uslice", USLICE, U5, "the proposed U-5, no plant"),
    Plant("probe-holds-vagain", VAGAIN, U5, "the proposed U-5, no plant"),
    Plant("probe-holds-gonly-every-fault", "check --size=reply-gonly --mode=dfs --sym --threads=4 --time=1100", U5, "the proposed U-5, no plant, with every fault (check 75's size)"),
]

# Third pass: the two that ran past the harness's limit, by a search that ends at its first failure; plants that
# could not act at their first size; and liveness for the id plants.
POS = (CLAIM_ID, CLAIM_ID.replace("position: node_actor.view_len", "position: 0"))
EPOCH = (CLAIM_ID, CLAIM_ID.replace("epoch: node_actor.epoch", "epoch: 1"))
RESEND = ("        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n        when(self.may_send(state, node, actor))?; // G-RECHECK\n",
          "        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;\n")
UNTIL = "--set CRASHES=0 --set DROPS=0 --mode=dfs --sym --threads=4 --until-failure --time=900"
PLANTS += [
    Plant("check-abandons-a-live-attempt-until-failure", f"check --size=reply-slice {UNTIL}", [LIVE],
          "as check-abandons-a-live-attempt, by a search that ends at its first failure"),
    Plant("check-abandons-a-live-attempt-and-it-is-carried-until-failure", f"check --size=reply-slice {UNTIL}", [LIVE, G_CLAIM],
          "as check-abandons-a-live-attempt-and-it-is-carried, by a search that ends at its first failure"),
    Plant("check-abandons-a-live-attempt-gonly-quiescence", QUIET, [LIVE], "as check-abandons-a-live-attempt, liveness as quiescence"),
    Plant("claim-resend-skips-the-recheck-one-drop", "check --size=reply-slice --set CRASHES=0 --mode=dfs --sym --threads=4 --time=1100", [RESEND],
          "as claim-resend-skips-the-recheck, with one drop, so a lost request is resent"),
    Plant("control-slice-one-drop", "check --size=reply-slice --set CRASHES=0 --mode=dfs --sym --threads=4 --time=1100", [],
          "no plant, the size above"),
    Plant("claim-id-without-its-position-gonly-quiescence", QUIET, [POS], "as claim-id-without-its-position, liveness as quiescence with one claimer"),
    Plant("claim-id-without-its-position-slice-quiescence", f"check --size=reply-slice --check=quiescence {C0D0}", [POS],
          "as claim-id-without-its-position, liveness as quiescence with two claimers"),
    Plant("claim-id-without-its-epoch-gonly-quiescence", QUIET, [EPOCH], "as claim-id-without-its-epoch, liveness as quiescence"),
    Plant("claim-id-without-its-epoch-and-position-gonly-quiescence", QUIET, [(CLAIM_ID, CLAIM_ID.replace("epoch: node_actor.epoch, position: node_actor.view_len", "epoch: 1, position: 0"))],
          "the claim id names only the actor, key and slot; liveness as quiescence"),
]

# Fourth pass: the two plants not caught at sizes where they could hardly act, at sizes where they can.
STALE = ("            let view_is_fresh = self.view_is_fresh(state, node, holder_actor); // G-FRESH\n            when(view_is_fresh)?;\n            let named_actor",
         "            let view_is_fresh = self.view_is_fresh(state, node, holder_actor); // G-FRESH\n            let _ = view_is_fresh;\n            let named_actor")
REVIEW = "check --size=reply-slice --check=quiescence --set DROPS=0 --set ROUNDS=2 --mode=dfs --sym --threads=4 --time=1100"
PLANTS += [
    Plant("control-review-size", REVIEW, [], "no plant: the 1 November review's size (the slice, a crash and a steal, a second round), liveness as quiescence"),
    Plant("claim-id-without-its-position-review-size", REVIEW, [POS], "as claim-id-without-its-position, at the review's size, where an attempt can end and its key be sent again"),
    Plant("grant-answers-taken-from-a-stale-view-two-steals", f"check --size=reply-slice --set CRASHES=0 --set DROPS=0 --set STEALS=2 --mode=dfs --sym --threads=4 --until-failure --time=1100", [STALE],
          "as grant-answers-taken-from-a-stale-view, with two steals, by a search that ends at its first failure"),
]

# Fifth pass: control-review-size reproduces the author's finding 13 (L-8 at reply-slice-cs-r2-q, 86 steps, with no plant),
# so the position plant runs where a second round holds with no plant.
R2 = "check --size=reply-gonly --check=quiescence --set ROUNDS=2 --mode=dfs --sym --threads=4 --time=1100"
PLANTS += [
    Plant("control-gonly-two-rounds", R2, [], "no plant: one claimer, every fault, a second round, liveness as quiescence"),
    Plant("claim-id-without-its-position-gonly-two-rounds", R2 + " --until-failure", [POS],
          "as claim-id-without-its-position, one claimer with every fault and a second round, by a search that ends at its first failure"),
]

# The search drops a claim answer, and a claim request, once no node is still at the attempt they belong to (search.rs,
# remove_what_no_step_can_use). That is sound for the model as written, whose GotClaim takes only its own claim id, but it
# would hide a plant of that guard or of the id. So those plants run again with the answers and requests kept.
KEEP = [("src/search.rs", "            Message::ClaimAnswer(claim, _) => attempt_is_live(claim),", "            Message::ClaimAnswer(_, _) => true,"),
        ("src/search.rs", "                makes_acquire_fair || attempt_is_live(claim) || !log_has_key(slot.holder_actor(), RecordKey::Claim(claim))", "                true")]
for name in ("control-slice", "control-vagain", "got-claim-takes-another-attempts-grant", "got-claim-takes-another-attempts-abandoned-grant",
             "claim-id-without-its-epoch", "claim-id-without-its-position"):
    base = next(p for p in PLANTS if p.name == name)
    PLANTS.append(Plant(name + "-answers-kept", base.args.replace("--mode=dfs --sym", "--mode=dfs --sym --threads=4"), base.edits + KEEP,
                        base.aims + ", with every claim answer and request kept on the wire"))

# Every edit here is to src/model.rs unless it names its file.
for p in PLANTS:
    p.edits = [e if len(e) == 3 else (M, *e) for e in p.edits]



def judge(code, stdout, stderr):
    """Each property or goal that fails, with its printed run's length; failing diagnostics; witnesses not reached."""
    head = re.search(r"^states: (\d+) unique.*$", stdout, re.M)
    if code != 0 or not head:
        why = "memory cap" if code in (-6, -9, 134, 137) else "timeout" if code == 124 else f"exit {code}"
        return f"no result: {why} ({head[1] if head else '?'} states) {stderr.strip()[-200:]}"
    stopped = "STOPPED" in head[0]
    lines = stdout.splitlines()
    failed, diags = [], []
    for i, line in enumerate(lines):
        p = re.match(r"^  (\S+) .*?\s(FAILS at|fails$)", line)
        if p:
            run = next((re.match(r"^    run of (\d+) steps", l) for l in lines[i + 1:i + 2] if re.match(r"^    run of", l)), None)
            entry = f"{p[1]} ({run[1] if run else '?'})"
            (failed if p[2] == "FAILS at" else diags).append(entry)
    vacuous = re.findall(r"^  (\S+) .*\svacuous at ", stdout, re.M)
    unreached = re.findall(r"^  (W-\S+)\s+NOT REACHED", stdout, re.M)
    if stopped and not failed:
        return f"no result: the search stopped at {head[1]} states with every property holding so far"
    words = ", ".join(failed) if failed else f"NOT CAUGHT ({head[1]} states)"
    if stopped:
        words += f" (the search stopped at {head[1]} states; a failing run it found is a result)"
    if diags:
        words += f"; diagnostics failing: {', '.join(diags)}"
    words += f"; vacuous: {' '.join(vacuous) or 'none'}; witnesses not reached: {' '.join(unreached) or 'none'}"
    return words
