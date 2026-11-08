// CLOCK-FREE VARIANT of kernel_f9fix_proof.rs: identical except that in_skew is always true, so
// init, Restart and Skew allow any clock offset. It verifies the same theorems, so no
// safety-core property (and none of S-1(a), S-2(a), S-3, S-6) rests on any clock; nor does any
// mechanism property proved there, in the forms stated there: BR-0 as restated, BR-1 (both
// halves, with 3.8's answeredSeq and with 4.5's), M-1 (WINDOW none), M-3 (for message ids, and
// one outcome with WINDOW none), M-4, M-5, U-3 (any holder and slot), U-4, E-2 (existential form,
// with E-1's state part), E-3, E-5 and S-2(d)'s first clause.
//
// Kernel safety core over the protocol's own steps: protocol section 5.1 (SC-1 to SC-6, for every
// actor) of kernel-model/kernel-protocol.md (30 Oct 2026), stated in Verus and proved for any size,
// with the steps of protocol 4.3 to 4.6 (messages, claims, the barrier, outside calls) written out
// as the protocol states them; and, over the same steps and for any size, the mechanism
// properties of section 5.2 that need no clock and that this model can state, each in the form
// THE MECHANISM PROPERTIES below states: BR-0 as restated, BR-1 (both halves) with 3.8's
// answeredSeq and with 4.5's, M-1 (WINDOW none), M-3 (for message ids), M-4, M-5, U-3 (any holder
// actor and slot), U-4, E-2 (existential form, with E-1's state part), E-3, E-5 and S-2(d)'s first
// clause. Four forms the protocol states are false here, each on a checked run of
// kernel_full_witness.rs (UNPROVED below). kernel_core_proof.rs folds the steps of 4.3 to 4.6 into
// four abstract steps and leaves the fold argued, not proved (audit finding K4). This file replaces
// the fold by the steps.
//
// THIS COPY: THE REPAIR OF F9 AND F11 (1 November). This file is kernel_full_proof.rs with the
// repair kernel-protocol.md now makes for findings F9 and F11 (its 3.2, 3.10, 4.2, 4.5, 4.7, R-12,
// R-19, BR-0, and section 9's "1 November, after review"), applied to the state, the fold, the
// Barrier step and the snapshot load, and nothing else:
//   - State and fold (3.2). Folded has changes: change number -> (position, key, fp) of its Change
//     record. A Change record at position i sets changes[ver] := (i, r.key, r.fp) as ver grows,
//     and no later record replaces the entry. The dedup index is unchanged: its entry keeps no
//     change number (R-12).
//   - Barrier (4.5, R-19). Barrier(n, v) takes no key. G-CHANGE reads change v's entry (i, k, f) in
//     changes from n's own view of c, with c loaded, and the step gives Receipt(c, k, f, i) and
//     ChangeAnswered(v) together. kernel_full_proof.rs read the index entry of the change's key and
//     checked the change number only inside the view (change_no, is_change_fp); both are gone.
//   - Snapshot load (4.7). The snapshot's state is a Folded, so it carries changes, and load(a)
//     reads it: a view that starts at a snapshot past a change still holds the change's entry. No
//     step's text changed for this; the type did.
//   - c is never unloaded (4.2, OPEN-2): Unload has the guard a != c.ctl. It only removes runs, so
//     no safety proof needs it; it serves L-7, which is not proved here.
//   - answeredSeq has 3.8's meaning only: BR-1 is proved in that form, both halves (br1_seq_moves,
//     br1_seq_refusals), and BR-0 as restated (br0_step; br0, its state form).
//   - One fact of 3.2 that kernel_full_proof.rs did not need is now part of wf: a client record's
//     fp (op, who) names its own op. BR-0 reads it, as 4.1's Request does: it knows a repeat of a
//     Change "by its op, which is the record's, since the fingerprints match".
// The rest of this header is kernel_full_proof.rs's, changed only where the repair made it untrue.
//
// WHAT IS PROVED (checked by `verus --no-cheating`: no assume, admit or external_body)
//
//   theorem_init          init(c, s) ==> inv(c, s)
//   lemma_<step>          inv(c, s) && <step>(c, s, s2, ..) ==> inv(c, s2), one lemma per step of the
//                         model (48 kinds, listed in the table below)
//   theorem_step          inv(c, s) && next(c, s, s2) ==> inv(c, s2)
//   theorem_core          inv(c, s) ==> SC-1(a), SC-1(b), SC-2, SC-3, SC-4, SC-5(a) (state form),
//                         SC-5(b), SC-6, each for every actor
//   theorem_wire_replies  inv(c, s) ==> SC-5(b) read on the wire: every MsgReply, ClaimAns(ck,
//                         granted) and CheckAns(ck, abandoned) in the wire names an accepted record
//   theorem_step_sc5a     next(c, s, s2) ==> every actor's store.log in s is a prefix of it in s2
//                         (SC-5(a) as a step property; needs no invariant)
//   theorem_s6            every StoreReceive appends every part of its Append or none (S-6 BatchWhole)
//   theorem_other         inv(c, s) ==> S-1(a), S-2(a), S-3
//   theorem_runs          every state of every run (init, then any number of next steps) meets all
//                         of the above
//   theorem_binv_init     init(c, s) ==> binv(c, s)
//   theorem_binv_step     inv(c, s) && binv(c, s) && next(c, s, s2) ==> binv(c, s2)
//   theorem_br1           binv(c, s) ==> BR-1, both halves, for every change answered by
//                         Barrier (br1_moves, br1_refusals; 4.5's answeredSeq)
//   theorem_kinv_init     init(c, s) ==> kinv(c, s)
//   theorem_kinv_step     inv(c, s) && kinv(c, s) && next(c, s, s2) ==> kinv(c, s2)
//   theorem_m1_m3_once    inv(c, s) ==> M-1 and M-3's last clause, each with WINDOW none (m1, m3_once)
//   theorem_mech          inv(c, s) && kinv(c, s) ==> M-3 for message ids (m3_ids), M-4 (m4), M-5
//                         (m5), U-3's state part with any holder and slot (u3), U-4 (u4), E-2's
//                         existential form with E-1's state part (e2)
//   theorem_e3_e5         inv(c, s) && kinv(c, s) ==> E-3 (e3), E-5 (e5)
//   theorem_u3_step       inv, kinv and next(c, s, s2) ==> U-3's order (u3_step)
//   theorem_s2d_step      inv and next(c, s, s2) ==> S-2(d)'s first clause (s2d_step)
//   theorem_runs_mech     every state of every run meets BR-1, M-1, M-3 (ids; one outcome), M-4,
//                         M-5, U-3, U-4, E-2, E-3 and E-5, and every step of it U-3's order and
//                         S-2(d)'s first clause (lemma_run_minv: inv, binv and kinv on every state)
//   theorem_cinv_init     init(c, s) ==> cinv(c, s)
//   theorem_cinv_step     inv(c, s) && cinv(c, s) && next_step(c, s, s2, step) ==> cinv(c, s2), and
//                         BR-0 as restated for that step (br0_step)
//   theorem_br1_seq       binv(c, s) && cinv(c, s) ==> BR-1's refusals half with 3.8's answeredSeq
//                         (br1_seq_refusals)
//   theorem_runs_f9fix    every state of every run meets BR-0's state form (br0) and
//                         br1_seq_refusals, every step of it BR-0 as restated (br0_by_step), and
//                         the run BR-1's moves half with 3.8's answeredSeq (br1_seq_moves)
//
// FOR ANY SIZE. Nodes and actors are nat ids from arbitrary finite sets (Consts.nodes,
// Consts.actors; a vstd Set is finite in the Verus version used, and no proof here needs more);
// keys, principals, messages, claims, calls, slots, destinations and record ids are nats; epochs,
// positions, times and log lengths are nat or int; logs, views and copies are Seqs; the store,
// nodes, acts, grants and folded maps are Maps; the wire, outboxes, node memory and answers are
// Sets. No constant bounds anything. WINDOW and MSG_BOUND are any natural or none; SKEW, LEASE,
// CALL_TRIES and MAX_BATCH any natural; LOG_DESIGN any of its three values (one next, with the
// design as a parameter, Consts.design); each actor may sit on any Raft log (Consts.raft_log).
// The constraints of 2.1 on MSG_BOUND (2 * SKEW < MSG_BOUND, MSG_BOUND + 2 * SKEW < WINDOW) are not
// needed, so they are not assumed. The check bounds of protocol 2.1 and their counters are left
// out: with no bound every run of every bounded check is a run here.
//
// THE STEPS OF 4.3 TO 4.6, WRITTEN OUT. Each has its full effect on every part of the state of
// section 3 it reads or writes:
//   4.3  Deliver, Receive (G-MDEDUP's reply, G-SCHEMA, Apply or Reject), ReceiveReply, EndUnknown.
//   4.4  ClaimResend, GrantClaim (from the index, Claim, nothing, taken), GotClaim (stage, answer as
//        Request would: a repeat receipt, or Conflict or Refused after G-FRESH; taken; released),
//        AskCheck, AnswerCheck (abandoned, bound, Abandon), SettleClaim (Bind, Release).
//   4.5  Adopt (with F4's default), Ack, BarrierScan, LapseScan, Barrier, ReadDecide, ReadAnswer,
//        Renew, StoreRenew.
//   4.6  Begin, SendCall, Perform, EndCall, Query, AnswerStatus, GotStatus, QueryTimeout.
//   And what they share with 4.1: confirmed sends MsgReply, ClaimAns(ck, granted) and CheckAns(ck,
//   abandoned) and notes a Begin in began[n]; Request's claim branch sends ClaimReq; Unload's idle
//   test reads out, calls and hold; Crash clears all node memory; Drop removes any wire message.
// The state they use, added to the core's: the fold's out, calls, carried, abandoned, hold and ver
// (3.2, written out); the lease records store.lease and store.leaseVer (3.3); node memory lease
// (L, w), renewing, began, called, counted, lapsed, queried, reads (3.4); every wire message kind
// of 3.5; the destinations' done and performed (3.6).
//
// THE APP. The app's own state (rec, bounced in 3.2) is a value of an arbitrary type A, folded by
// an arbitrary Consts.app_step, and its rule allowed(S, op, v) is an arbitrary predicate
// (Consts.allowed for a client move or a fire's Touch, without the claim part; Consts.msg_allowed
// for a message's op at its receiver). What a Close's commit sends depends on rec (Consts.held);
// actorOf, a Send's declared rejection path and the other app's served schema are Consts.actor_of,
// Consts.path_of and Consts.accepts. The proof holds for every choice of them, so in particular for
// the app of 3.1. Every kernel part of fold and every kernel rule of valid is written out as 3.2
// states it: seen (with WINDOW expiry and F5's decision), live, out, calls (End's four outcomes),
// carried, abandoned, hold (Claim, Bind, Release, Apply(GiveUp)), ver, cp; and valid's G-CP, the
// key test (G-DEDUP, G-MDEDUP), G-LIVE, Outcome's pending test, G-ABANDON, Begin's G-ONE and
// CALL_TRIES, End, Settle, Claim, Bind, G-RELEASE and the claim part G-CLAIM. snapped is left out:
// only NEW_OWNER_SNAPSHOT's second value has Snap records.
// One rule is weaker here than 3.2 writes it: allowed's claim part. 3.2 asks that a Create giving
// u "carries a claim ck on u", and a Spend of s "a granted claim ck on s", each not abandoned.
// claim_ok (and G-CLAIM, its step copy) ask only that the move carries a claim not abandoned. "On
// u", "on s" and "granted" are facts of the holder actor's log (its Claim(ck, a, s) record), which
// no fold of the claiming actor's own log can read, so no valid of 3.2's shape can check them. So
// S-1(a) is proved for this weaker valid. The literal clause, stated with U-3's holder actor and
// slot as claim_on_slot, is false by finding F10 (the witness's claim-id run).
//
// PROTOCOL FINDINGS APPLIED, as in kernel_core_proof.rs (REPORT.md, F4 to F6):
//   F4 (Adopt, 4.5). Adopt clears inflight[n][a] only if the slot holds a part Adopt drops.
//   F5 (fold, 3.2). The dedup index entry of a message's decision records applied or refused, so
//      Receive's G-MDEDUP reply reads it from the entry when the decision is before the view's
//      snapshot base (decision_at); in the view it reads the record itself.
//   F6 (Barrier, 4.5). Barrier reads the change from the control holder's view, with c loaded;
//      since the repair of F9 and F11, through change v's entry in changes (G-CHANGE), not the index.
//
// HOW THIS FILE READS THE PROTOCOL WHERE IT LEAVES A CHOICE (each is stated where it is used):
//   - Ack's H and G-DRAIN range over the actors of the app only (3.1: "Ack and the barrier ignore
//     o"). BarrierScan counts only actors of the app.
//   - At an actor of the other app, Receive and GotClaim decide under store.ver2, the cp its
//     records carry (3.1), where 4.3 writes adopted[n].
//   - Barrier(n, v): the change's key, fingerprint and position come from change v's entry in the
//     view's changes, which says which change it is also before the view's snapshot base (the
//     repair of F9 and F11). The client's retry that waits for the answer is not modelled.
//   - A call's id q is the position of its Call record (as an arming's id is), a message's id is
//     Consts.msg_id of its commit's key, and a call's key is Consts.call_key of its move's key
//     (3.2: digests of the commit's key and step; each record of the app stores at most one message
//     or call, so the step is fixed). These digests are arbitrary, so ids and call keys may collide
//     across actors (findings F7 and F8; kernel_full_witness.rs shows both).
//   - BarrierScan(n, v, a, w, H) and AskCheck(n, h, ck, a, s) name the AdoptAck and the slot they
//     read; the protocol's "for some" is the step's choice.
//   - The wire of 3.5 is two sets: wire, the Appends, and net, every other kind.
//   - ReceiveReply(n, a, MsgReply(m, res)) and EndUnknown journal m only while out[m.id] holds
//     that very message (pending_msg: out[m.id].m == m), where 4.3 says "m is pending in out", and
//     out is keyed by id. Read by id, the text would also let a sender journal a reply that names
//     another sender's message with the same id (F7, across receivers); this file does not take
//     that behaviour, so it proves nothing about it.
//   - Acquire under PerNodeLogSealed when the old owner is n itself: acquire_state seals n's
//     stream, then reopens it in the same step (sealed[n] := false). 4.9 opens a new stream only
//     for an Acquire made "while store.sealed[m]", so the text leaves n's new seal in place until
//     n's next Acquire. The model's step allows more (n may append at once), which is sound for
//     safety but is not the text's order.
//
// SC-5(b) FOR A MESSAGE REPLY. The protocol's SC-5(b) asks that every MsgReply names an accepted
// record: the record carries the reply's key, digest(m). answer_true here asks that the record at
// the reply's position is a decision, Apply or Reject as the reply says, of a message with m's id.
// That implies the protocol's statement. It is weaker than kernel_core_proof.rs's answer_true,
// which asks for that very message: that form held there because the core's Reply took the message
// from the index entry. Here Receive replies with the copy it received, and a copy with the same id
// may be a different message (finding F7: two senders, one id), so the exact form is false;
// kernel_full_witness.rs shows such a run. GotClaim's fallback here answers as Request would in
// full, a repeat receipt included, so SC-5(b) has no exception in this file
// (kernel_core_proof.rs left that one receipt out).
//
// THE MECHANISM PROPERTIES OF 5.2, AS THIS FILE STATES THEM. Each is a spec fn over the state and
// ghost state; none calls a g_ fn. Readings are stated with each.
//   BR-1   Read with 4.5's answeredSeq, which Barrier(n, v) sets: "change v answered" means a
//          ChangeAnswered(v, lens) answer, lens being every actor's log length at that answer.
//          br1_moves: for every such answer, every actor a of the app and every position j of
//          a's log with j >= lens[a] (filled after that answer): cp >= v. br1_refusals: every
//          Refused(a, _, _, _, _, w, done) at an actor of the app, with v in done (a ChangeAnswered
//          answer for v was given before it), has w >= v. Like the moves half, the refusals half is
//          stated for the actors of the app (3.1: the barrier ignores o; an actor of the other app
//          takes no client request in the app of 3.1). Both rest on no clock: binv reads none.
//          With 3.8's reading, which the protocol now keeps: 3.8 sets answeredSeq[v] at the first
//          answer that names change v's record, its Receipt or ChangeAnswered(v). br1_seq_moves
//          states the moves half that way, on a run (the model's answers carry no seq, so seq is a
//          state's index in the run); br1_seq_refusals states the refusals half over the set of
//          changes 3.8 counts as answered, which each Refused ghost answer records (named_set).
//          Both are proved (theorem_runs_f9fix). In kernel_full_proof.rs both were false on the
//          witness's change run (F9): Barrier for change 1 gave the Receipt of change 2's record.
//          Here Barrier gives only change v's own Receipt, with ChangeAnswered(v), so the two
//          readings name the same changes (lemma_named_sub).
//   BR-0   As restated (5.2): every Receipt naming the record of change v is given by a Barrier
//          step that also answers ChangeAnswered(v). br0_step states it for one step s -> s2: a
//          Receipt naming change v's record (names_change) that s2 holds and s does not is given by
//          a Barrier(n, v) step, and s2 holds ChangeAnswered(v, lens) with lens s's log lengths,
//          the step's own. br0, its state form: every such Receipt has a ChangeAnswered(v) beside
//          it. The answers are a set, so a second giving of an answer already given is not seen.
//   M-1    m1, with WINDOW none: no two decisions (Apply or Reject) of messages with one id in any
//          actor's log, which is stronger than one decision per message in its receiver's log.
//   M-3    m3_ids: an Outcome(m, applied) in a log means m's receiver's log holds Apply of a message
//          with m's id, and Outcome(m, refused) a Reject of one. m3_once, with WINDOW none: at most
//          one Outcome per message id in each log. m3_exact (Apply(m) itself) is false (F7).
//   M-4    m4: every Msg(m) in the wire, and every decision of m in any log, has a commit in some
//          actor's log that stores m; that actor is m's sender. A record stays in its log, so a Msg
//          once in the wire stays covered after the wire drops it.
//   M-5    m5: along each actor's log cp never decreases; every decision at an actor of the app has
//          cp >= m.cp. (Message has no sender field; "a message from an actor of the same app" is
//          read as a decision at an actor of the app.)
//   U-3    u3 (any holder actor, any slot): every record that carries ck in a's log carries a's own
//          claim id (ck.a == a), whose Claim(ck, a, s) is in some actor's log, for some slot s, and
//          no Abandon(ck) comes before it in a's log. u3_step (a step property): that Claim was
//          already in the log in the state before the record landed, so its putSeq is greater.
//          U-3 names the Claim in "its holder actor's log" (reg for a value, c for a use), on the
//          move's own slot; that form (claim_on_slot) is false by F10.
//   U-4    u4: for every Release(ck) in any log, Abandon(ck) is in the log of the claiming actor
//          ck.a (the actor its Claim record names, by kinv), and no record of that log carries ck.
//   E-1/E-2 e2, E-2's existential form: every CallReq(d, key, j) in the wire is for a Call record,
//          in some actor's log, that names d and stores key, and that call's Begin of attempt j is
//          in the same log. So no call goes out for a move or an attempt that is not confirmed, and
//          every request carries a key that some confirmed call to d stores. E-2 asks more: every
//          request *for call q* carries q's own stored key. A CallReq names no call, so e2 cannot
//          tie a request to the call it was sent for: a SendCall that sent call q's attempt under
//          another call q2's key, q2 also to d with a Begin of that attempt, would break E-2 and
//          keep e2. The per-call form needs a ghost tag on each request (3.8's sends), which this
//          file does not model, so it is not stated. Not stated either: E-1's "sent by the node
//          whose own Begin it is", which reads the ghost sends.
//   E-3    e3: in no prefix of any actor's log are two calls of one record in flight.
//   E-5    e5: once call q is answered, failed or unknown in a prefix of its actor's log, it is so,
//          the same, in every longer prefix, and no later record is an End or Settle of q, so each
//          call has at most one final outcome; every End(q, j, answer) and Settle(q) names a call
//          whose stored key some destination has performed (only a performing CallAns, or a
//          StatusAns(done) that reads done, leads to one).
//   S-2(d) s2d_step (a step property), its first clause: every new ClaimAns(ck, taken(a2)) answers a
//          ClaimReq of ck on slot s to holder actor h in the wire, while h's log holds a claim or
//          binding for a2 on s. Its second clause (s2d_not_self) is false (below).
//
// GHOST STATE ADDED FOR BR-1 (3.8's ChangeAnswered and Refused, as answers; no step reads them):
// Barrier also records ChangeAnswered(v, lens), lens being every actor's log length then; and
// Request's no-commit branch and GotClaim's "answer as Request would" may record Refused(a, k, f, L,
// t, w, done, named) with w = adopted[n], done the changes with a ChangeAnswered answer so far
// (4.5's reading) and named the changes some answer has named so far (3.8's reading: a Receipt of
// the change's record, or ChangeAnswered); each was, and is, either Conflict(exists x) or
// Refused, as the app picks. SC-5(b) names neither answer.
//
// FINDINGS FROM THIS FILE (not yet in the protocol text or in REPORT.md's list):
//   F7, now shown by a run. A message's id is a digest of the sender commit's key and step, and a
//      key belongs to one actor, so two actors' messages can share one id. kernel_full_witness.rs's
//      id run: actor 0 answers actor 2's message with the decision of actor 0's own earlier
//      message, never applies it, and actor 2 journals it applied: M-3 as stated (m3_exact) is false
//      at the run's end, while m3_ids holds.
//   F8 (new). The same for outside calls: a call's key is a digest of its move's key and step. The
//      witness's key run: two actors' calls under one client key get one call key, their attempts
//      are one request, a destination that honours keys performs it once, and both calls journal
//      answered, so one committed effect is never performed. Suggested fix, as for F7: the digest
//      also takes the actor (or the text says it already does).
//   F9, shown by a run of kernel_full_witness.rs (BR-0 is false there), and repaired in this file.
//      F6's default read a change's key, fp and position from the control holder's index, but after
//      a load from a snapshot past the change nothing in the folded state said which change it was.
//      The change run: the control holder commits change 2, snapshots c past both changes and loads
//      it from the snapshot, and Barrier for change 1 answers change 2's receipt while change 2 has
//      never been answered. The protocol's repair (changes, read by G-CHANGE) is applied here, and
//      kernel_f9fix_witness.rs shows that run blocked (its Barrier step is not a step here).
//   F10 (new; U-2 is false, and U-1 with two values). A claim id is digest(a, k, epoch, p) (4.1):
//      it names neither the slot nor the move. A client's retry under one key with another use (or
//      value), at the same epoch and position, after GotClaim refused or answered taken, gets the
//      same claim id, and GotClaim takes the old grant, for the other slot, for the new move. The
//      witness's claim-id run: actor 0's Spend(7, 9) commits carrying ck2, whose Claim is on use 8,
//      while use 9 is already spent by key 1's Spend (u2 false). With two values of a unique key the
//      same steps give two records open with one value (U-1). Suggested fix: the claim id also
//      digests the holder actor and slot (or the move's fingerprint), or ClaimAns names the slot and
//      GotClaim checks it against the pending move.
//   S-2(d)'s second clause is false (the witness's taken run; it agrees with the claims small
//      model's Finding 2): a use bound to the claiming actor's own earlier spend gives taken(a), a
//      true answer (s2d_not_self false). The first clause holds (s2d_step).
//   E-4 and E-6 read the ghost sends, which this file does not model, so neither is stated. F8 also
//      gives each a failure path (not run): two actors' calls under one client key to an at-most-
//      once destination send two requests with one key (E-4); calls under one key to two
//      destinations with status queries let one call's StatusAns(not done) stand for the other's
//      query, since StatusAns names only the key and attempt (E-6).
//   F10 is a place where the protocol fails SPEC, and SPEC wins. SPEC S-COMMIT-04 says a move that
//      gives a unique-key value "commits only while holding that claim", and S-POLICY-04 that a
//      Spend first claims that use, "so no two moves spend one use". On the claim-id run
//      Spend(7, 9) commits holding a claim on use 8 only, and use 9 is spent twice. The protocol's
//      mechanism (a claim id that names no slot, a ClaimAns that names no slot) does not deliver
//      what SPEC states; SPEC needs no change.
//   F11 (new; the protocol text disagrees with itself on answeredSeq). 3.8 defines answeredSeq[v]
//      as the seq of the first answer that names change v's record, its Receipt or
//      ChangeAnswered(v). 4.5's Barrier(n, v) sets answeredSeq[v] only for its own v, whichever
//      change's Receipt it gives. Under 3.8's definition BR-0 ("every Receipt naming change v's
//      record is answered at or after answeredSeq[v]") holds by definition, and F9 instead breaks
//      BR-1 (br1_seq_moves, br1_seq_refusals false on the change run). Under 4.5's, F9 breaks
//      BR-0 (br0 false) and BR-1 holds (br1_moves, br1_refusals, proved). Either way the client
//      of change 2 is told it is committed while moves and refusals under version 1 still follow.
//      Repaired in this file as the protocol now does: 3.8's meaning only, BR-0 restated as
//      "every Receipt naming the record of change v is given by a Barrier step that also answers
//      ChangeAnswered(v)", and F9's repair; both BR-0 and BR-1 with 3.8's meaning are proved.
//
// EXACTLY WHAT IS STILL ABSTRACTED (each allows every behaviour of the protocol's step and more,
// which is sound for safety; none adds a guard or removes a fault):
//   1. The app (above).
//   2. Request's branch when the key is not a repeat (Conflict(exists x) or Refused after G-FRESH,
//      a claim, or stage) is any of the three the app could pick; a claim needs an op that needs
//      one. StartFire's outcome (allowed(Touch)) is either.
//   3. recoverTail (4.9) re-stages a found record under stage's own checks and, for a Fire, G-LIVE
//      and G-DUE, and for an Apply or a Reject, Receive's G-CP, G-STALE, G-SCHEMA and the same
//      decision. For a client move or any other kernel record it checks stage's guard only, not the
//      rest of the guard of the step that makes it (for example ReceiveReply's MsgReply in the wire).
//   4. Ghost state that no property proved here reads is not modelled: putAt, seq, decided, sends;
//      the answers Conflict, Read; the record field next. putSeq and answeredSeq are read through
//      positions: a record put after change v's first answer is at a position at least the length
//      its actor's log had then, which ChangeAnswered records (logs only grow). The batches inside
//      PerNodeLogSealed's streams are not modelled (only each node's sealed flag).
//   5. Representation: an arming id is its position in its actor's log; fk(a, i) is Key::Fire(i);
//      an Append's parts are a map from actor to part (Flush's "at most one per actor").
//   6. Named choices (2.2) at v2's value only; second values are not modelled.
//
// CORRESPONDENCE: each protocol item and its spec fn here.
//
//   protocol (section)                   spec fn here
//   -----------------------------------  ---------------------------------------------------------
//   constants (2.1), LOG_DESIGN (2.2)    Consts, LogDesign
//   records, keys (3.2)                  Rec, Op, Key, Digest, Message, kernel_key, wf
//   fold (3.2)                           apply, fold_from, fold; out_step, msg_of, calls_step,
//                                        end_st, hold_step; Entry, decision_of (F5); Folded.changes
//                                        (the repair of F9, F11), change_ok, lemma_fold_changes
//   valid (3.2)                          valid, rule_ok, claim_ok (property side); g_check, g_rule
//   the store (3.3), load(a)             AStore, State.lease_rec, load_of, g_load
//   each node (3.4)                      NodeSt (and its memory), ActSt, View, Pend
//   the wire (3.5)                       State.wire (Append), State.net (Net)
//   destinations (3.6)                   State.done, State.performed, Consts.honours, has_query,
//                                        at_most_once
//   time (3.7), ghost state (3.8)        State.now, clock; grantee, granted_at, accepted, answers
//   initial state (3.9)                  init, init_store
//   Holder, Serving, stage (4)           holder, serving, build, g_stage, staged, stage_kernel
//   Request, Flush (4.1)                 request, claim_target; flush, flush_state
//   StoreReceive, confirmed (4.1)        store_receive, accepts, sr_state, confirms, answer_of,
//                                        reply_net, began_of, confirmed_state
//   Sync, Acquire, AcquireAll (4.1, 4.9) sync, sync_state; acquire, acquire_state, grant, g_seal;
//                                        acquire_all, acquire_all_state
//   Recover, recoverTail (4.1, 4.9)      recover, remake, decided, applies, in_wire
//   Tick (4.1), StartFire (4.2)          tick; start_fire
//   Unload, Load (4.2)                   unload, idle, ended, earliest; load_step
//   Deliver, Receive (4.3)               deliver; receive, decision_at, applies
//   ReceiveReply, EndUnknown (4.3)       receive_reply, end_unknown, pending_msg
//   ClaimResend, GrantClaim (4.4)        claim_resend; grant_claim, names, hold_actor
//   GotClaim, AskCheck (4.4)             got_claim; ask_check
//   AnswerCheck, SettleClaim (4.4)       answer_check; settle_claim
//   Adopt, Ack (4.5)                     adopt, adopt_state, dropped, slot_dropped (F4); ack, holds_set
//   BarrierScan, LapseScan (4.5)         barrier_scan, ctl_ver; lapse_scan
//   Barrier (4.5)                        barrier (G-CHANGE reads changes[v]), lemma_change_entry
//   ReadDecide, ReadAnswer (4.5)         read_decide; read_answer
//   Renew, StoreRenew (4.5)              renew; store_renew
//   Begin, SendCall, Perform (4.6)       begin; send_call; perform, perform_state, PerformBranch
//   EndCall, Query (4.6)                 end_call; query
//   AnswerStatus, GotStatus (4.6)        answer_status, StatusBranch; got_status
//   QueryTimeout (4.6)                   query_timeout
//   Snapshot, Ship, Compact (4.7)        snapshot, ship, compact (+ _state)
//   Crash, Restart, LoseDisk (4.8)       crash, restart, lose_disk (+ _state)
//   Drop, Skew, DeployOther (4.8)        drop_msg, drop_net, skew, deploy_other
//   one step                             Step, next_step, next
//
//   named check (4.10)  spec fn                 used in
//   ------------------  ----------------------  ---------------------------------------------------
//   G-EPOCH             g_epoch                 accepts (StoreReceive), every part
//   G-POS               g_pos                   accepts (StoreReceive), every part
//   G-BUMP              g_bump                  grant (Acquire, AcquireAll, the seal), taken
//   G-SEAL              g_seal                  acquire_state (PerNodeLogSealed)
//   G-DEDUP             g_dedup                 g_check (stage), request, got_claim
//   G-FP                g_fp                    request, got_claim
//   G-LIVE              g_live                  g_check, start_fire, recover (recoverTail of a Fire)
//   G-DUE               g_due                   start_fire, recover (recoverTail of a Fire)
//   G-ACK               g_ack                   sync_state; StoreReceive confirms only on its accepted branch
//   G-LOAD              g_load                  recover, load_step, sync_state (and the reads of c's log)
//   G-FRESH             g_fresh                 request, grant_claim, got_claim
//   G-SETTLE            g_settle                sync_state
//   G-CP                g_cp                    g_check, g_stage, serving, receive, recover
//   G-CONFIRMED         g_confirmed             deliver
//   G-ORDER             g_order                 deliver
//   G-MDEDUP            g_mdedup                receive, g_check
//   G-STALE             g_stale                 receive, recover (recoverTail of a decision)
//   G-SCHEMA            g_schema                receive (applies), recover (recoverTail of a decision)
//   G-CLAIM             g_claim                 got_claim, g_rule
//   G-ABANDON           g_abandon               g_rule (AnswerCheck stages only what it allows)
//   G-RELEASE           g_release               settle_claim, g_rule
//   G-ADOPT             g_adopt                 recover
//   G-DRAIN             g_drain                 ack
//   G-BARRIER           g_barrier_count,        barrier_scan; lapse_scan; barrier
//                       g_barrier_lapse,
//                       g_barrier
//   G-REVOKE            g_revoke                lapse_scan
//   G-LEASE             g_lease                 g_stage, serving, got_claim, answer_check, read_answer
//   G-CATCHUP           g_catchup               renew
//   G-ONE               g_one                   g_rule (Begin)
//   G-BEGIN             g_begin                 send_call
//   G-KEY               g_key                   send_call
//   G-QUERY             g_query                 begin
//   G-SNAPCOVER         g_snapcover             compact
//   G-CHANGE            (written in barrier)    barrier: c loaded, and change v's entry in changes
// G-WAKE is the fairness of Load (A-2) and Unload's idle test; G-RECHECK belongs to FENCE's second
// value. A plant is a one-line change to one g_ body. The properties (section 5), valid, fold and
// inv never call a g_ fn, so a plant changes the protocol and never the property that catches it.
//
// INVARIANT. inv: the store's and the nodes' domains, actor_ok for every actor, node_ok_of for
// every node, append_ok for every Append in the wire, SC-5(b), and net_ok: every reply SC-5(b)
// names that is in the wire is recorded in the answers. It is kernel_core_proof.rs's invariant,
// with valid now the full valid of 3.2, and net_ok added. No new fact about the new state was
// needed: every step of 4.3 to 4.6 either changes only state that no fact of inv reads (node
// memory, the wire's other messages, lease records, destinations), or stages a record under
// stage's own check, or answers about a record its own view's index names.
// Two more invariants carry 5.2, each proved inductive with inv as a hypothesis, so inv and the
// core's proofs are unchanged. binv (BR-1): owner_ok (the epoch record's owner is the grantee of
// the current epoch); outbox_cp (5.4 fact 7's last clause: an outbox part of the app has cp >=
// adopted); track_ok (a part that can still land, at its actor's current epoch and next position,
// is its node's slot, and an outbox part is not also in the wire: stage fills only an empty slot,
// G-SETTLE resends only a part not in the outbox, F4's Adopt clears only a slot holding a part it
// drops); acks_ok (5.4 fact 7 for every ack in the wire); counted_ok (every count of the barrier
// scan is safe); answered_ok (for every answered change v, every record since has cp >= v and
// every actor of the app is still safe); br1_refusals. An actor a is safe for v when the control
// log holds v changes, every part for a that can still land has cp >= v, and every node holding a
// under its current epoch has adopted v or is Recovering (and so passes G-ADOPT before it stages).
// kinv: what each record says (kfacts: a decision's receiver, cp and stored message, an outcome's
// decision, a claim's actor, an abandon's actor, a release's abandon, an answered call's performed
// key, a carried claim's actor and Claim), in every log and every part; what each wire message says
// (knet); and that a pending claim names its actor and its move needs one (pend_ok). Neither reads
// a clock. A third, cinv (the repair of F9 and F11), is proved inductive the same way: BR-0's state
// form (br0: every Receipt naming change v's record has a ChangeAnswered(v) beside it), and every
// Refused ghost answer's set of changes named by 3.8 is within its set answered by Barrier
// (refusals_named_ok). Each step keeps it because its new answers are only these (lemma_c_new):
// a Receipt that confirmed, Request or GotClaim gives names a record that is no Change (wf's
// fingerprint clause, for the two repeat receipts), Barrier's names change v's own record
// (lemma_change_entry), and a new Refused records the step's own sets. It reads no clock either.
//
// RESULTS (runs.log; commands and outputs in report-check/f9fix/, NOTES.md there): this file 348
// verified, 0 errors (kernel_full_proof.rs's 323, two lemmas of changes and 23 of cinv and its
// theorems); kernel_f9fix_clockfree.rs (this file with every clock offset allowed, made by
// report-check/f9fix/make_clockfree.py) the same, so nothing proved here rests on a clock;
// kernel_f9fix_witness.rs (a separate crate root including this file) adds 356 witness
// obligations: kernel_full_witness.rs's runs, with the change run replaced by the change run
// blocked on this model, and the review's window run added. The plants, mutants and seed sweeps
// that REPORT.md cites were run on kernel_full_proof.rs, not on this file.
//
// UNPROVED HERE, AND LEFT VISIBLE:
//   - False, each shown by a run of kernel_full_witness.rs: U-2 (u2; F10); valid's claim part as
//     3.2 writes it, with U-3's holder actor and slot (claim_on_slot; F10); M-3 as stated
//     (m3_exact; F7); S-2(d)'s second clause (s2d_not_self). (BR-0, and BR-1 with 3.8's
//     answeredSeq, false there by F9 and F11, are proved here.)
//   - Stated here only in a weaker form: U-3 (any holder
//     and slot), E-2 (existential: a key some call to d stores, not the key of the call the
//     request was sent for; the per-call form needs the ghost sends), S-1(a) (for valid's weaker
//     claim part).
//   - About the app's own records, which are a free parameter here, so not stated: U-1 (a record
//     open with u; also false with two values by F10), S-2(e) (x not absent) and M-3's
//     rejection-path clause (Bounced).
//   - Reading the ghost sends, not modelled: E-1's sender, E-4 and E-6 (F8 gives each a failure
//     path, not run).
//   - Reading clocks, outside this file: M-1 with a finite WINDOW (and F-M4 of the messages small
//     model breaks it), BR-2, S-5, LS-1.
//   - Not stated: M-2, M-6, S-1(b), S-1(c), S-2(b), S-2(c), S-4, LD-1; M-3's one outcome with a
//     finite WINDOW (F-M4 breaks it).
//   - Liveness (5.3), L-7 among them, which "c is never unloaded" serves; every second value of
//     2.2; the remaining abstractions above (recoverTail's partial guard); that the Stateright models match
//     this file; that the program implements it; that the protocol text takes F4 to F6's defaults
//     (this file applies them; the protocol file is unchanged). The steps here follow the protocol text by one reading: no second checker has read
// them, and there is no machine-checked second transcription, as there is for the one-log proof.
use vstd::prelude::*;

verus! {

// =====================================================================================
// 2. Constants. Every one is arbitrary: the proof is for every value.
// =====================================================================================

/// LOG_DESIGN (2.2): no v2 default yet; the proof covers all three.
pub enum LogDesign {
    PerNodeLogSealed,
    ZoneFollowers,
    Raft,
}

/// The constants, the app's own state and rules (3.1), and the digests and declarations the
/// steps read, as parameters: the proof holds for every choice of them.
#[verifier::reject_recursive_types(A)]
pub struct Consts<A> {
    pub nodes: Set<nat>,                     // NODES: any finite set
    pub actors: Set<nat>,                    // every actor (record actors, reg, c, o): any finite set
    pub other: Set<nat>,                     // the actors of the other app (o): their records carry cp := store.ver2
    pub ctl: nat,                            // the control actor c
    pub reg: nat,                            // the registry actor reg
    pub keys: Set<nat>,                      // KEYS
    pub whos: Set<nat>,                      // WHO
    pub window: Option<nat>,                 // WINDOW: any natural, or none
    pub skew: nat,                           // SKEW
    pub max_batch: nat,                      // MAX_BATCH
    pub msg_bound: Option<nat>,              // MSG_BOUND: any natural, or none
    pub lease_len: nat,                      // LEASE
    pub call_tries: nat,                     // CALL_TRIES
    pub design: LogDesign,                   // LOG_DESIGN
    pub raft_log: spec_fn(nat) -> nat,       // Raft: the Raft log each actor is on (S1, S2: one log)
    // The app (3.1). Its own state (rec, bounced) is a value of an arbitrary type A, and its
    // rule allowed(S, op, v) of 3.2 is an arbitrary predicate; the kernel's parts of fold are
    // written out below.
    pub app0: A,                             // rec and bounced at the empty prefix
    pub app_step: spec_fn(A, nat, Rec) -> A, // what a record does to rec and bounced (3.2)
    pub allowed: spec_fn(Folded<A>, Op, nat) -> bool,       // allowed(S, op, v) for a client move or
                                                            // a fire's Touch, without the claim part
    pub msg_allowed: spec_fn(Folded<A>, MsgOp, nat) -> bool, // allowed(S, m.op, v) at m's receiver
    pub held: spec_fn(A, nat) -> Option<nat>,  // the value u record x holds (rec[x] = open(u))
    pub actor_of: spec_fn(nat) -> nat,       // actorOf: the actor of a record
    pub path_of: spec_fn(nat, MsgOp) -> bool, // Send(y, op2) declares a rejection path
    pub accepts: spec_fn(nat, MsgOp) -> bool, // the other app's served schema at version w (G-SCHEMA)
    // digests (3.2): an id or key is a digest of the commit's key and step; each record of this
    // app stores at most one message or one call, so its step is fixed and the digest reads the key
    pub msg_id: spec_fn(Key) -> nat,         // a message's id
    pub call_key: spec_fn(Key) -> nat,       // a call's key
    // destinations' declarations (3.6)
    pub honours: spec_fn(nat) -> bool,       // the target honours keys
    pub has_query: spec_fn(nat) -> bool,     // it has a status query
    pub at_most_once: spec_fn(nat) -> bool,  // it is at most once
}

// =====================================================================================
// 3.1 - 3.2 Records, and what a log prefix means
// =====================================================================================

/// A claim id: digest(a, k, epoch, p) (OPEN-6).
pub struct Ck {
    pub a: nat,
    pub k: nat,
    pub e: nat,
    pub p: nat,
}

/// The operation a message asks for at its receiver (3.1).
pub enum MsgOp {
    Arm(nat, nat),     // Arm(x, T)
    GiveUp(nat, nat),  // GiveUp(x, u), to reg
    Ping,              // at o
}

/// A message stored in a commit (3.2): its id (a digest of the commit's key and step), receiver,
/// operation, declared rejection path, and the sender commit's cp and at.
pub struct Message {
    pub id: nat,
    pub to: nat,
    pub op: MsgOp,
    pub path: bool,
    pub cp: nat,
    pub at: int,
}

pub enum Res {
    Applied,
    Refused,
    Unknown,
}

pub enum CallRes {
    Answer,
    Transient,
    Unknown,
}

pub enum Op {
    // client moves (3.1)
    Create(nat, Option<nat>),  // Create(x, u?)
    Spawn(nat, nat),           // Spawn(child, T): creates the child and arms its timer due at T
    Arm(nat, nat),             // Arm(x, T)
    Cancel(nat),               // Cancel(i): i is an arming of this actor, named by its position
    Close(nat),                // Close(x)
    Send(nat, MsgOp),          // Send(y, op2)
    Call(nat, nat),            // Call(x, dest)
    Spend(nat, nat),           // Spend(x, s)
    Change,
    // kernel records (3.2), at v2's value of every named choice
    Fire(nat, bool),           // Fire(i, applied?)
    Apply(Message),
    Reject(Message),
    Outcome(Message, Res),
    Abandon(Ck),
    Begin(nat, nat),           // Begin(q, j)
    End(nat, nat, CallRes),    // End(q, j, res)
    Settle(nat),               // Settle(q)
    Claim(Ck, nat, nat),       // Claim(ck, a2, s), at reg or c
    Bind(Ck),
    Release(Ck),
}

/// The fixed digests of kernel moves' causes (3.2), which no caller can send.
pub enum Digest {
    Decision(nat),  // digest(m)
    Outcome(nat),   // digest(m, outcome)
    Abandon(Ck),    // digest(ck)
    Bind(Ck),       // digest(ck, bind)
    Release(Ck),    // digest(ck, release)
    Begin(nat, nat), // digest(q, j, begin)
    End(nat, nat),  // digest(q, j, end)
    Settle(nat),    // digest(q, settle)
}

pub enum Key {
    Client(nat),     // a client key from KEYS
    Fire(nat),       // fk(a, i): a's arming i
    Claim(Ck),       // the claim id ck, the key of Claim(ck, ..)
    Kernel(Digest),
}

/// The fingerprint (op, who); kernel moves have none.
pub type Fp = Option<(Op, nat)>;

pub struct Rec {
    pub epoch: nat,
    pub key: Key,
    pub fp: Fp,
    pub op: Op,
    pub carries: Option<Ck>,  // the claim a Create that gives a value, or a Spend, carries
    pub at: int,              // the holder's clock when it checked the move
    pub cp: nat,              // the control position the move ran under
    pub by: nat,              // ghost: the node that sent it
    pub leased: bool,         // ghost: clock(by) < lease when staged (LS-1)
}

pub open spec fn is_client_op(op: Op) -> bool {
    match op {
        Op::Create(_, _) => true,
        Op::Spawn(_, _) => true,
        Op::Arm(_, _) => true,
        Op::Cancel(_) => true,
        Op::Close(_) => true,
        Op::Send(_, _) => true,
        Op::Call(_, _) => true,
        Op::Spend(_, _) => true,
        Op::Change => true,
        _ => false,
    }
}

/// The key of a kernel record (3.2).
pub open spec fn kernel_key(op: Op) -> Key {
    match op {
        Op::Fire(i, _) => Key::Fire(i),
        Op::Apply(m) => Key::Kernel(Digest::Decision(m.id)),
        Op::Reject(m) => Key::Kernel(Digest::Decision(m.id)),
        Op::Outcome(m, _) => Key::Kernel(Digest::Outcome(m.id)),
        Op::Abandon(ck) => Key::Kernel(Digest::Abandon(ck)),
        Op::Begin(q, j) => Key::Kernel(Digest::Begin(q, j)),
        Op::End(q, j, _) => Key::Kernel(Digest::End(q, j)),
        Op::Settle(q) => Key::Kernel(Digest::Settle(q)),
        Op::Claim(ck, _, _) => Key::Claim(ck),
        Op::Bind(ck) => Key::Kernel(Digest::Bind(ck)),
        Op::Release(ck) => Key::Kernel(Digest::Release(ck)),
        _ => Key::Client(0),  // never used: client moves carry a client key
    }
}

/// A record as the steps build it: a client move has a client key, and its fingerprint (op, who)
/// names its own op (3.2: "fp: the fingerprint (op, who) for a client move"); a kernel record has
/// its digest. The fingerprint clause is added with the repair of F9 and F11: BR-0 reads it, since
/// Request knows a repeat of a Change by its op, "which is the record's, since the fingerprints
/// match" (4.1).
pub open spec fn wf(r: Rec) -> bool {
    if is_client_op(r.op) {
        r.key is Client && r.fp is Some && (r.fp->0).0 == r.op
    } else {
        r.key == kernel_key(r.op)
    }
}

/// What a record's dedup index entry keeps of its decision (finding F5's default): for a
/// message's decision, the message and whether it was applied (true) or refused (false); none for
/// every other record.
pub open spec fn decision_of(op: Op) -> Option<(Message, bool)> {
    match op {
        Op::Apply(m) => Some((m, true)),
        Op::Reject(m) => Some((m, false)),
        _ => None,
    }
}

/// A dedup index entry: (position, fp, at, decision). The decision is F5's addition.
pub type Entry = (nat, Fp, int, Option<(Message, bool)>);

/// The state of a message in its sender's out (3.2).
pub enum MsgSt {
    Pending,
    Applied,
    Refused,
    Unknown,
}

/// out[m] (3.2): (message, position of its commit, state).
pub struct OutE {
    pub m: Message,
    pub pos: nat,
    pub st: MsgSt,
}

/// A call's state (3.2): idle | started(j) | answered | failed | unknown.
pub enum CallSt {
    Idle,
    Started(nat),
    Answered,
    Failed,
    Unknown,
}

/// calls[q] (3.2): (dest, key, record, tries, state, last end).
pub struct CallE {
    pub dest: nat,
    pub key: nat,
    pub x: nat,
    pub tries: nat,
    pub st: CallSt,
    pub last: Option<CallRes>,
}

/// hold[s] at reg or c (3.2): claimed(ck, a) | bound(ck, a); a slot not in the map is free.
pub enum Hold {
    Claimed(Ck, nat),
    Bound(Ck, nat),
}

/// fold(L) (3.2): every part the kernel reads, written out, and the app's own part (rec,
/// bounced) as app. (snapped is used only by NEW_OWNER_SNAPSHOT's second value, which has Snap
/// records; at v2's value no record changes it, so it is left out.)
pub struct Folded<A> {
    pub seen: Map<Key, Entry>,           // the dedup index: key -> (position, fp, at, decision)
    pub live: Map<nat, (nat, nat)>,      // live armings: arming id (its position) -> (due time, target)
    pub out: Map<nat, OutE>,             // message id -> (message, position, state)
    pub calls: Map<nat, CallE>,          // call id (the position of its Call record) -> the call
    pub carried: Set<Ck>,                // claims carried by records of this actor
    pub abandoned: Set<Ck>,
    pub hold: Map<nat, Hold>,            // reg and c: slot -> claimed | bound; free when absent
    pub ver: nat,                        // c: the number of changes
    pub changes: Map<nat, (nat, Key, Fp)>, // c: change number -> (position, key, fp) of its Change record;
                                         // no later record replaces an entry (the repair of F9, F11)
    pub cp: nat,
    pub app: A,                          // rec, bounced
}

pub open spec fn empty_fold<A>(c: Consts<A>) -> Folded<A> {
    Folded {
        seen: Map::empty(),
        live: Map::empty(),
        out: Map::empty(),
        calls: Map::empty(),
        carried: Set::empty(),
        abandoned: Set::empty(),
        hold: Map::empty(),
        ver: 0,
        changes: Map::empty(),
        cp: 0,
        app: c.app0,
    }
}

/// A key entered at time t0 has expired at time t.
pub open spec fn expired<A>(c: Consts<A>, t0: int, t: int) -> bool {
    match c.window {
        Some(w) => t0 + w <= t,
        None => false,
    }
}

/// k is in st.seen, unexpired at time t.
pub open spec fn unexpired<A>(c: Consts<A>, st: Folded<A>, k: Key, t: int) -> bool {
    st.seen.contains_key(k) && !expired(c, st.seen[k].2, t)
}

/// The arming a record makes at its own position: Spawn, Arm, and Apply of an Arm message.
pub open spec fn arms(op: Op) -> Option<(nat, nat)> {
    match op {
        Op::Spawn(x, t) => Some((t, x)),
        Op::Arm(x, t) => Some((t, x)),
        Op::Apply(m) => match m.op {
            MsgOp::Arm(x, t) => Some((t, x)),
            _ => None,
        },
        _ => None,
    }
}

/// A record that ends arming j: its Cancel or its Fire.
pub open spec fn disarms(op: Op, j: nat) -> bool {
    match op {
        Op::Cancel(i) => i == j,
        Op::Fire(i, _) => i == j,
        _ => false,
    }
}

/// The message a client record stores (3.2): Send(y, op2) sends op2 to y's actor; Close(x) of a
/// record that held u sends GiveUp(x, u) to reg, which declares no rejection path.
pub open spec fn msg_of<A>(c: Consts<A>, f: Folded<A>, r: Rec) -> Option<Message> {
    match r.op {
        Op::Send(y, op2) => Some(
            Message { id: (c.msg_id)(r.key), to: (c.actor_of)(y), op: op2, path: (c.path_of)(y, op2), cp: r.cp, at: r.at },
        ),
        Op::Close(x) => match (c.held)(f.app, x) {
            Some(u) => Some(Message { id: (c.msg_id)(r.key), to: c.reg, op: MsgOp::GiveUp(x, u), path: false, cp: r.cp, at: r.at }),
            None => None,
        },
        _ => None,
    }
}

pub open spec fn res_st(res: Res) -> MsgSt {
    match res {
        Res::Applied => MsgSt::Applied,
        Res::Refused => MsgSt::Refused,
        Res::Unknown => MsgSt::Unknown,
    }
}

/// fold's out (3.2): a stored message is pending; Outcome(m, res) sets its state.
pub open spec fn out_step<A>(c: Consts<A>, f: Folded<A>, i: nat, r: Rec) -> Map<nat, OutE> {
    match msg_of(c, f, r) {
        Some(m) => f.out.insert(m.id, OutE { m: m, pos: i, st: MsgSt::Pending }),
        None => match r.op {
            Op::Outcome(m, res) => if f.out.contains_key(m.id) {
                f.out.insert(m.id, OutE { st: res_st(res), ..f.out[m.id] })
            } else {
                f.out
            },
            _ => f.out,
        },
    }
}

/// End(q, j, res)'s state (3.2).
pub open spec fn end_st<A>(c: Consts<A>, e: CallE, j: nat, res: CallRes) -> CallSt {
    match res {
        CallRes::Answer => CallSt::Answered,  // an answer, a typed permanent failure included
        CallRes::Transient => if (c.at_most_once)(e.dest) {
            CallSt::Failed
        } else if j == c.call_tries {
            CallSt::Unknown
        } else {
            CallSt::Idle
        },
        CallRes::Unknown => if (c.at_most_once)(e.dest) || j == c.call_tries {
            CallSt::Unknown
        } else {
            CallSt::Idle
        },
    }
}

/// fold's calls (3.2): Call stores the call at its own position, idle; Begin, End and Settle.
pub open spec fn calls_step<A>(c: Consts<A>, f: Folded<A>, i: nat, r: Rec) -> Map<nat, CallE> {
    match r.op {
        Op::Call(x, d) => f.calls.insert(
            i,
            CallE { dest: d, key: (c.call_key)(r.key), x: x, tries: 0, st: CallSt::Idle, last: None },
        ),
        Op::Begin(q, j) => if f.calls.contains_key(q) {
            f.calls.insert(q, CallE { st: CallSt::Started(j), tries: j, ..f.calls[q] })
        } else {
            f.calls
        },
        Op::End(q, j, res) => if f.calls.contains_key(q) {
            f.calls.insert(q, CallE { last: Some(res), st: end_st(c, f.calls[q], j, res), ..f.calls[q] })
        } else {
            f.calls
        },
        Op::Settle(q) => if f.calls.contains_key(q) {
            f.calls.insert(q, CallE { st: CallSt::Answered, ..f.calls[q] })
        } else {
            f.calls
        },
        _ => f.calls,
    }
}

/// h is claimed(ck, _).
pub open spec fn claimed_by(h: Hold, ck: Ck) -> bool {
    h is Claimed && h->Claimed_0 == ck
}

/// h names ck: claimed(ck, _) or bound(ck, _).
pub open spec fn names(h: Hold, ck: Ck) -> bool {
    match h {
        Hold::Claimed(k2, _) => k2 == ck,
        Hold::Bound(k2, _) => k2 == ck,
    }
}

/// The actor h names.
pub open spec fn hold_actor(h: Hold) -> nat {
    match h {
        Hold::Claimed(_, a) => a,
        Hold::Bound(_, a) => a,
    }
}

/// fold's hold (3.2): Claim, Bind, Release, and Apply(GiveUp(x, u)).
pub open spec fn hold_step<A>(c: Consts<A>, f: Folded<A>, r: Rec) -> Map<nat, Hold> {
    match r.op {
        Op::Claim(ck, a2, s) => f.hold.insert(s, Hold::Claimed(ck, a2)),
        Op::Bind(ck) => Map::new(
            f.hold.dom(),
            |s: nat| if claimed_by(f.hold[s], ck) { Hold::Bound(ck, f.hold[s]->Claimed_1) } else { f.hold[s] },
        ),
        Op::Release(ck) => Map::new(f.hold.dom().filter(|s: nat| !claimed_by(f.hold[s], ck)), |s: nat| f.hold[s]),
        Op::Apply(m) => match m.op {
            MsgOp::GiveUp(x, u) => if f.hold.contains_key(u) && hold_actor(f.hold[u]) == (c.actor_of)(x) {
                f.hold.remove(u)
            } else {
                f.hold
            },
            _ => f.hold,
        },
        _ => f.hold,
    }
}

/// One record r at position i, applied to a folded state (3.2).
pub open spec fn apply<A>(c: Consts<A>, f: Folded<A>, i: nat, r: Rec) -> Folded<A> {
    let seen = if unexpired(c, f, r.key, r.at) {
        f.seen
    } else {
        f.seen.insert(r.key, (i, r.fp, r.at, decision_of(r.op)))  // F5: a decision's entry records it
    };
    let live = match arms(r.op) {
        Some(d) => f.live.insert(i, d),
        None => match r.op {
            Op::Cancel(j) => f.live.remove(j),
            Op::Fire(j, _) => f.live.remove(j),
            _ => f.live,
        },
    };
    Folded {
        seen: seen,
        live: live,
        out: out_step(c, f, i, r),
        calls: calls_step(c, f, i, r),
        carried: match r.carries {
            Some(ck) => f.carried.insert(ck),
            None => f.carried,
        },
        abandoned: match r.op {
            Op::Abandon(ck) => f.abandoned.insert(ck),
            _ => f.abandoned,
        },
        hold: hold_step(c, f, r),
        ver: if r.op is Change { f.ver + 1 } else { f.ver },
        // Change -> ver := ver + 1; changes[ver] := (i, r.key, r.fp) (3.2, the repair of F9, F11)
        changes: if r.op is Change { f.changes.insert(f.ver + 1, (i, r.key, r.fp)) } else { f.changes },
        cp: r.cp,
        app: (c.app_step)(f.app, i, r),
    }
}

/// The records l, numbered from position i0, folded onto st.
pub open spec fn fold_from<A>(c: Consts<A>, st: Folded<A>, i0: nat, l: Seq<Rec>) -> Folded<A>
    decreases l.len(),
{
    if l.len() == 0 {
        st
    } else {
        apply(c, fold_from(c, st, i0, l.drop_last()), (i0 + l.len() - 1) as nat, l.last())
    }
}

pub open spec fn fold<A>(c: Consts<A>, l: Seq<Rec>) -> Folded<A> {
    fold_from(c, empty_fold(c), 0, l)
}

/// A Create that gives a value, or a Spend: it needs a claim (4.4).
pub open spec fn needs_claim(op: Op) -> bool {
    match op {
        Op::Create(_, u) => u is Some,
        Op::Spend(_, _) => true,
        _ => false,
    }
}

/// The claim part of allowed (3.2): a move that needs a claim carries one not abandoned.
pub open spec fn claim_ok<A>(st: Folded<A>, r: Rec) -> bool {
    needs_claim(r.op) ==> r.carries is Some && !st.abandoned.contains(r.carries->0)
}

/// A call is in flight while it is started, or idle with tries >= 1 (3.2).
pub open spec fn in_flight(e: CallE) -> bool {
    e.st is Started || (e.st is Idle && e.tries >= 1)
}

/// No other call of the same record as call q is in flight.
pub open spec fn one_ok<A>(st: Folded<A>, q: nat) -> bool {
    forall|q2: nat|
        #[trigger] st.calls.contains_key(q2) && q2 != q && st.calls[q2].x == st.calls[q].x ==> !in_flight(st.calls[q2])
}

/// Some slot is claimed(ck, _).
pub open spec fn has_claim<A>(st: Folded<A>, ck: Ck) -> bool {
    exists|s: nat| #[trigger] st.hold.contains_key(s) && claimed_by(st.hold[s], ck)
}

/// out[id] is pending.
pub open spec fn pending<A>(st: Folded<A>, id: nat) -> bool {
    st.out.contains_key(id) && st.out[id].st is Pending
}

/// valid's rules (3.2) beyond G-CP and the key or arming test.
pub open spec fn rule_ok<A>(c: Consts<A>, st: Folded<A>, r: Rec) -> bool {
    match r.op {
        Op::Fire(_, _) => true,
        Op::Apply(m) => (c.msg_allowed)(st, m.op, r.cp),
        Op::Reject(_) => true,
        Op::Outcome(m, _) => pending(st, m.id),
        Op::Abandon(ck) => !st.abandoned.contains(ck) && !st.carried.contains(ck),
        Op::Begin(q, j) => st.calls.contains_key(q) && st.calls[q].st is Idle && j == st.calls[q].tries + 1
            && j <= c.call_tries && one_ok(st, q),
        Op::End(q, j, _) => st.calls.contains_key(q) && st.calls[q].st == CallSt::Started(j),
        Op::Settle(q) => st.calls.contains_key(q) && st.calls[q].st is Idle && st.calls[q].last == Some(CallRes::Unknown),
        Op::Claim(ck, _, s) => !st.seen.contains_key(Key::Claim(ck)) && !st.hold.contains_key(s),
        Op::Bind(ck) => has_claim(st, ck),
        Op::Release(ck) => has_claim(st, ck),
        _ => (c.allowed)(st, r.op, r.cp) && claim_ok(st, r),  // a client move
    }
}

/// valid(S, r) (3.2): the property-side definition. The steps check g_check (4.10), its copy.
pub open spec fn valid<A>(c: Consts<A>, st: Folded<A>, r: Rec) -> bool {
    &&& r.cp >= st.cp
    &&& match r.op {
            Op::Fire(j, _) => st.live.contains_key(j),
            _ => !unexpired(c, st, r.key, r.at),
        }
    &&& rule_ok(c, st, r)
}

// =====================================================================================
// 3.3 - 3.8 State
// =====================================================================================

/// 3.3 the store, for one actor; and the ghost state of 3.8 kept per actor.
pub struct AStore<A> {
    pub log: Seq<Rec>,
    pub epoch: nat,
    pub owner: Option<nat>,
    pub base: nat,
    pub snap_pos: nat,
    pub snap_state: Folded<A>,
    pub copy: Seq<Rec>,
    pub grantee: Map<nat, Option<nat>>,  // ghost: epoch -> node, or none for a seal
    pub granted_at: Map<nat, nat>,       // ghost: epoch -> len(log) when granted
    pub accepted: Set<(nat, Rec)>,       // ghost: accepted (position, record) pairs, for SC-5(a)
}

pub enum Role {
    Follower,
    Recovering,
    Holder,
}

/// A view: a snapshot state at position j0, followed by records from j0 on (3.4).
pub struct View<A> {
    pub j0: nat,
    pub st: Folded<A>,
    pub recs: Seq<Rec>,
}

/// The one create or spend waiting for its claim.
pub struct Pend {
    pub ck: Ck,
    pub k: nat,
    pub op: Op,
    pub who: nat,
}

/// 3.4: node n's state for one actor a.
pub struct ActSt<A> {
    pub role: Role,
    pub epoch: nat,
    pub view: View<A>,
    pub disk: View<A>,
    pub loaded: bool,
    pub due: Option<nat>,
    pub inflight: Option<(nat, Rec)>,
    pub pend: Option<Pend>,
}

/// One part of an append: (a, e, p, r).
pub struct Part {
    pub a: nat,
    pub e: nat,
    pub p: nat,
    pub r: Rec,
}

/// 3.4: node n as a whole. Every field after adopted is node memory, lost on a crash.
pub struct NodeSt<A> {
    pub up: bool,
    pub off: int,
    pub outbox: Set<Part>,
    pub adopted: nat,
    pub lease: int,                       // lease[n].L
    pub lease_w: nat,                     // lease[n].w
    pub renewing: Option<(int, nat)>,     // renewing[n]
    pub began: Set<(nat, nat, nat)>,      // began[n]: (actor, call, attempt)
    pub called: Set<(nat, nat, nat)>,     // called[n]
    pub counted: Set<(nat, nat)>,         // (v, a): a in counted[n][v]
    pub lapsed: Set<(nat, nat)>,          // (v, m): m in lapsed[n][v]
    pub queried: Map<(nat, nat), nat>,    // (actor, call) -> attempt: queried[n][q]
    pub reads: Set<(nat, nat, nat)>,      // reads[n]: (a, w, L)
    pub acts: Map<nat, ActSt<A>>,
}

/// Append(n, parts): at most one part per actor, so parts is a map from actor to part.
pub struct Append {
    pub n: nat,
    pub parts: Map<nat, Part>,
}

pub enum ClaimRes {
    Granted,
    Released,
    Taken(nat),
}

pub enum StatusRes {
    Done,
    NotDone,
    Failed,
}

/// Every wire message of 3.5 other than Append.
pub enum Net {
    Msg(Message),
    MsgReply(Message, bool),                // MsgReply(m, applied | refused)
    ClaimReq(Ck, nat, nat, nat),            // ClaimReq(ck, a, h, s)
    ClaimAns(Ck, ClaimRes),
    Check(Ck, nat),                         // Check(ck, a)
    CheckAns(Ck, bool),                     // CheckAns(ck, bound (true) | abandoned (false))
    AdoptAck(nat, nat, Set<(nat, nat)>),    // AdoptAck(n, w, H)
    RenewReq(nat, int, nat),                // RenewReq(n, L, w)
    CallReq(nat, nat, nat),                 // CallReq(dest, key, j)
    CallAns(nat, nat, CallRes),             // CallAns(key, j, res)
    StatusReq(nat, nat, nat),               // StatusReq(dest, key, j)
    StatusAns(nat, nat, StatusRes),         // StatusAns(key, j, res)
}

/// The answers the safety core names (SC-5(b)), each as a ghost record of what was sent, with
/// the position it names (ghost). A receipt is answered to a client; the other three are the
/// wire replies MsgReply, ClaimAns(ck, granted) and CheckAns(ck, abandoned), recorded when sent.
pub enum Answer {
    Receipt(nat, Key, Fp, nat),        // Receipt(a, k, f, p)
    MsgReply(nat, Message, bool, nat), // MsgReply(m, applied | refused), sent by m's receiver a
    ClaimGranted(nat, Ck, nat),        // ClaimAns(ck, granted), sent by the holder actor h
    Abandoned(nat, Ck, nat),           // CheckAns(ck, abandoned), sent by the claiming actor a
    // Two ghost answers of 3.8 that BR-1 reads (SC-5(b) names neither):
    // ChangeAnswered(v), recorded by Barrier(n, v), with every actor's log length when it was
    // answered: a position j of a's log was filled after that answer exactly when j is at least
    // a's length then, since logs only grow. This is 4.5's answeredSeq[v] (Barrier sets it), not
    // 3.8's, which a Receipt of change v's record also sets (finding F11; br1_seq_moves).
    ChangeAnswered(nat, Map<nat, nat>),
    // Refused(a, k, f, L, t, w): the version w it was decided under; the set of changes
    // answered before it by 4.5's answeredSeq (those with a ChangeAnswered answer when it was
    // given), which is "answered after answeredSeq[v]" for each v in that set; and the set of
    // changes answered before it by 3.8's answeredSeq (those some answer then named, a Receipt of
    // the change's record or ChangeAnswered; named_set), which br1_seq_refusals reads.
    Refused(nat, Key, Fp, nat, int, nat, Set<nat>, Set<nat>),
}

pub struct State<A> {
    pub store: Map<nat, AStore<A>>,      // the domain is the actors
    pub sealed: Map<nat, bool>,          // PerNodeLogSealed: store.sealed[n], node n's latest stream
    pub ver2: nat,                       // store.ver2, the other app's version
    pub lease_rec: Map<nat, (int, nat)>, // store.lease[n] and store.leaseVer[n]
    pub nodes: Map<nat, NodeSt<A>>,      // the domain is NODES
    pub wire: Set<Append>,               // the wire's Appends
    pub net: Set<Net>,                   // the wire's other messages
    pub done: Set<(nat, nat)>,           // destinations: (d, key) in done[d]
    pub performed: Map<(nat, nat), nat>, // destinations: performed[d][key], 0 when absent
    pub now: nat,
    pub answers: Set<Answer>,            // ghost
}

pub open spec fn active<A>(x: ActSt<A>) -> bool {
    x.role == Role::Recovering || x.role == Role::Holder
}

/// CLOCK-FREE VARIANT: every clock offset is allowed, at the start, on Restart and on Skew.
pub open spec fn in_skew<A>(c: Consts<A>, o: int) -> bool {
    true
}

pub open spec fn clock<A>(s: State<A>, n: nat) -> int {
    s.now as int + s.nodes[n].off
}

pub open spec fn vlen<A>(v: View<A>) -> nat {
    v.j0 + v.recs.len()
}

pub open spec fn vfold<A>(c: Consts<A>, v: View<A>) -> Folded<A> {
    fold_from(c, v.st, v.j0, v.recs)
}

pub open spec fn empty_view<A>(c: Consts<A>) -> View<A> {
    View { j0: 0, st: empty_fold(c), recs: Seq::empty() }
}

pub open spec fn push_view<A>(v: View<A>, r: Rec) -> View<A> {
    View { recs: v.recs.push(r), ..v }
}

/// load(a) (3.3): the snapshot followed by the log from the snapshot's position on.
pub open spec fn load_of<A>(st: AStore<A>) -> View<A> {
    View { j0: st.snap_pos, st: st.snap_state, recs: st.log.subrange(st.snap_pos as int, st.log.len() as int) }
}

pub open spec fn has_act<A>(s: State<A>, n: nat, a: nat) -> bool {
    &&& s.nodes.contains_key(n)
    &&& s.nodes[n].acts.contains_key(a)
    &&& s.store.contains_key(a)
}

pub open spec fn act<A>(s: State<A>, n: nat, a: nat) -> ActSt<A> {
    s.nodes[n].acts[a]
}

/// Holder(n, a) (4).
pub open spec fn holder<A>(s: State<A>, n: nat, a: nat) -> bool {
    has_act(s, n, a) && s.nodes[n].up && act(s, n, a).role == Role::Holder
}

/// The cp a node's record for a carries: adopted[n], or store.ver2 at o (3.1, 4).
pub open spec fn cp_of<A>(c: Consts<A>, s: State<A>, n: nat, a: nat) -> nat {
    if c.other.contains(a) {
        s.ver2
    } else {
        s.nodes[n].adopted
    }
}

/// An actor of the app: g, b, reg and c; o belongs to the other app (4.5).
pub open spec fn app_actor<A>(c: Consts<A>, a: nat) -> bool {
    c.actors.contains(a) && !c.other.contains(a)
}

// =====================================================================================
// 4.10 The named checks. A plant is a one-line change to one body. The properties (section 5),
// valid and fold never call a g_ fn.
// =====================================================================================

/// G-EPOCH (StoreReceive): each part's epoch is its actor's current epoch.
pub open spec fn g_epoch<A>(st: AStore<A>, q: Part) -> bool {
    q.e == st.epoch
}

/// G-POS (StoreReceive): each part fills exactly its actor's next position.
pub open spec fn g_pos<A>(st: AStore<A>, q: Part) -> bool {
    q.p == st.log.len()
}

/// G-BUMP (Acquire, AcquireAll, and the seal): the epoch a takeover makes.
pub open spec fn g_bump<A>(st: AStore<A>) -> nat {
    st.epoch + 1
}

/// G-SEAL (Acquire under PerNodeLogSealed): b is another actor on the old owner's stream.
pub open spec fn g_seal<A>(c: Consts<A>, s: State<A>, a: nat, b: nat) -> bool {
    &&& c.design == LogDesign::PerNodeLogSealed
    &&& s.store[a].owner is Some
    &&& s.store[b].owner == s.store[a].owner
}

/// G-DEDUP (valid, Request, GotClaim): k is in the index, unexpired at time t.
pub open spec fn g_dedup<A>(c: Consts<A>, st: Folded<A>, k: Key, t: int) -> bool {
    st.seen.contains_key(k) && !expired(c, st.seen[k].2, t)
}

/// G-MDEDUP (Receive, valid): a message already decided gets its first decision again: its
/// key digest(m) is in the index, unexpired at time t.
pub open spec fn g_mdedup<A>(c: Consts<A>, st: Folded<A>, k: Key, t: int) -> bool {
    st.seen.contains_key(k) && !expired(c, st.seen[k].2, t)
}

/// G-FP (Request, GotClaim): a repeat matches key, action, params and principal.
pub open spec fn g_fp(f0: Fp, f: Fp) -> bool {
    f0 == f
}

/// G-LIVE (StartFire, valid): the arming is live.
pub open spec fn g_live<A>(st: Folded<A>, j: nat) -> bool {
    st.live.contains_key(j)
}

/// G-DUE (StartFire, recoverTail): the holder's clock has reached the due time.
pub open spec fn g_due(clk: int, due: nat) -> bool {
    clk >= due
}

/// G-ACK (Sync): a receipt or reply names only a record the store accepted.
pub open spec fn g_ack(log: Seq<Rec>, p: nat, r: Rec) -> bool {
    p < log.len() && log[p as int] == r
}

/// G-LOAD (Recover, Load, Sync): what a node loads: load(a) from the store, never the disk alone.
pub open spec fn g_load<A>(s: State<A>, n: nat, a: nat) -> View<A> {
    load_of(s.store[a])
}

/// G-FRESH (Request, GrantClaim, GotClaim): the store confirms the view is the log's end under
/// the node's own epoch.
pub open spec fn g_fresh<A>(s: State<A>, n: nat, a: nat, p: nat) -> bool {
    s.store[a].epoch == act(s, n, a).epoch && s.store[a].log.len() == p
}

/// G-SETTLE (Sync): an append of unknown fate is sent again while its position is empty.
pub open spec fn g_settle<A>(s: State<A>, n: nat, a: nat, q: Part) -> bool {
    s.store[a].epoch == act(s, n, a).epoch && !s.nodes[n].outbox.contains(q)
}

/// G-CP (stage, Serving, Receive, valid): never back: hi is at least lo.
pub open spec fn g_cp(lo: nat, hi: nat) -> bool {
    hi >= lo
}

/// G-CONFIRMED (Deliver): a message is sent only from the confirmed view: m is pending in it.
pub open spec fn g_confirmed<A>(st: Folded<A>, m: Message) -> bool {
    st.out.contains_key(m.id) && st.out[m.id].m == m && st.out[m.id].st is Pending
}

/// G-ORDER (Deliver, MSG_ORDER = SenderLogOrder): m is the pending message to its receiver with
/// the earliest commit.
pub open spec fn g_order<A>(st: Folded<A>, m: Message) -> bool {
    forall|id: nat|
        #[trigger] st.out.contains_key(id) && st.out[id].st is Pending && st.out[id].m.to == m.to ==> st.out[m.id].pos
            <= st.out[id].pos
}

/// G-STALE (Receive, recoverTail): a copy past MSG_BOUND on the receiver's clock is dropped.
pub open spec fn g_stale<A>(c: Consts<A>, clk: int, m: Message) -> bool {
    match c.msg_bound {
        Some(b) => clk < m.at + b,
        None => true,
    }
}

/// G-SCHEMA (Receive, recoverTail): the other app's served schema, at its version, accepts op.
pub open spec fn g_schema<A>(c: Consts<A>, w: nat, op: MsgOp) -> bool {
    (c.accepts)(w, op)
}

/// G-CLAIM (GotClaim, valid): a move that gives a value or spends a use carries a claim not
/// abandoned.
pub open spec fn g_claim<A>(st: Folded<A>, r: Rec) -> bool {
    needs_claim(r.op) ==> r.carries is Some && !st.abandoned.contains(r.carries->0)
}

/// G-ABANDON (AnswerCheck, valid): abandon only a claim no committed record carries and that is
/// not abandoned already. (AnswerCheck also waits while a live attempt holds it.)
pub open spec fn g_abandon<A>(st: Folded<A>, ck: Ck) -> bool {
    !st.abandoned.contains(ck) && !st.carried.contains(ck)
}

/// G-RELEASE (SettleClaim, valid): release only a held claim.
pub open spec fn g_release<A>(st: Folded<A>, ck: Ck) -> bool {
    exists|s: nat| #[trigger] st.hold.contains_key(s) && claimed_by(st.hold[s], ck)
}

/// G-ADOPT (Recover): a new holder stages and serves only after reading the control log.
pub open spec fn g_adopt<A>(c: Consts<A>, s: State<A>, n: nat, a: nat) -> bool {
    c.other.contains(a) || s.nodes[n].adopted >= vfold(c, g_load(s, n, c.ctl)).ver
}

/// G-DRAIN (Ack): every part n sent whose fate is unknown (in flight, and no longer in its
/// outbox) has cp >= adopted[n]. Ack and the barrier ignore o.
pub open spec fn g_drain<A>(c: Consts<A>, nd: NodeSt<A>) -> bool {
    forall|b: nat|
        #[trigger] nd.acts.contains_key(b) && !c.other.contains(b) && nd.acts[b].inflight is Some && !nd.outbox.contains(
            Part { a: b, e: nd.acts[b].epoch, p: (nd.acts[b].inflight->0).0, r: (nd.acts[b].inflight->0).1 },
        ) ==> (nd.acts[b].inflight->0).1.cp >= nd.adopted
}

/// G-BARRIER, BarrierScan's half: actor a is sealed, or its owner acked v for its current epoch.
pub open spec fn g_barrier_count<A>(s: State<A>, a: nat, v: nat, w: nat, hs: Set<(nat, nat)>) -> bool {
    s.store[a].owner is None || (s.net.contains(Net::AdoptAck(s.store[a].owner->0, w, hs)) && w >= v && hs.contains(
        (a, s.store[a].epoch),
    ))
}

/// G-BARRIER, LapseScan's half: m is past its lease by 2 * SKEW on the scanner's clock.
pub open spec fn g_barrier_lapse<A>(c: Consts<A>, s: State<A>, n: nat, m: nat) -> bool {
    s.lease_rec[m].0 + 2 * c.skew <= clock(s, n)
}

/// G-BARRIER, Barrier's guard: every actor of the app counted, and every node acked or lapsed.
pub open spec fn g_barrier<A>(c: Consts<A>, s: State<A>, n: nat, v: nat) -> bool {
    &&& forall|a: nat| #[trigger] app_actor(c, a) ==> s.nodes[n].counted.contains((v, a))
    &&& forall|m: nat|
        #[trigger] s.nodes.contains_key(m) ==> s.nodes[n].lapsed.contains((v, m)) || exists|w: nat, hs: Set<(nat, nat)>|
            #[trigger] s.net.contains(Net::AdoptAck(m, w, hs)) && w >= v
}

/// G-REVOKE (LapseScan): counting a node past its lease raises its lease record's version.
pub open spec fn g_revoke(w: nat) -> nat {
    w + 1
}

/// G-LEASE (stage, Serving, GotClaim, AnswerCheck, ReadAnswer): before the node's lease on its
/// own clock.
pub open spec fn g_lease<A>(s: State<A>, n: nat) -> bool {
    clock(s, n) < s.nodes[n].lease
}

/// G-CATCHUP (Renew): after a lapse or a revoke, renew only once caught up.
pub open spec fn g_catchup<A>(c: Consts<A>, s: State<A>, n: nat) -> bool {
    s.nodes[n].adopted == vfold(c, g_load(s, n, c.ctl)).ver
}

/// G-ONE (Begin, valid): one call in flight per record.
pub open spec fn g_one<A>(st: Folded<A>, q: nat) -> bool {
    forall|q2: nat|
        #[trigger] st.calls.contains_key(q2) && q2 != q && st.calls[q2].x == st.calls[q].x ==> !in_flight(st.calls[q2])
}

/// G-BEGIN (SendCall): the attempt's Begin is confirmed in the view.
pub open spec fn g_begin<A>(st: Folded<A>, q: nat, j: nat) -> bool {
    st.calls.contains_key(q) && st.calls[q].st == CallSt::Started(j)
}

/// G-KEY (SendCall): every attempt carries the key its commit stored.
pub open spec fn g_key(e: CallE) -> nat {
    e.key
}

/// G-QUERY (Begin): resend after an unknown only after that attempt's status query was asked
/// and did not say done.
pub open spec fn g_query<A>(c: Consts<A>, nd: NodeSt<A>, a: nat, q: nat, e: CallE) -> bool {
    ||| e.tries == 0
    ||| e.last != Some(CallRes::Unknown)
    ||| !(c.has_query)(e.dest)
    ||| (nd.queried.contains_key((a, q)) && nd.queried[(a, q)] == e.tries)
}

/// G-SNAPCOVER (Compact): compact only behind a durable snapshot and the off-path copy.
pub open spec fn g_snapcover<A>(st: AStore<A>, j: nat) -> bool {
    j <= st.snap_pos && j <= st.copy.len()
}

/// valid's rules, as the steps compute them.
pub open spec fn g_rule<A>(c: Consts<A>, st: Folded<A>, r: Rec) -> bool {
    match r.op {
        Op::Fire(_, _) => true,
        Op::Apply(m) => (c.msg_allowed)(st, m.op, r.cp),
        Op::Reject(_) => true,
        Op::Outcome(m, _) => pending(st, m.id),
        Op::Abandon(ck) => g_abandon(st, ck),
        Op::Begin(q, j) => st.calls.contains_key(q) && st.calls[q].st is Idle && j == st.calls[q].tries + 1
            && j <= c.call_tries && g_one(st, q),
        Op::End(q, j, _) => st.calls.contains_key(q) && st.calls[q].st == CallSt::Started(j),
        Op::Settle(q) => st.calls.contains_key(q) && st.calls[q].st is Idle && st.calls[q].last == Some(CallRes::Unknown),
        Op::Claim(ck, _, s) => !st.seen.contains_key(Key::Claim(ck)) && !st.hold.contains_key(s),
        Op::Bind(ck) => has_claim(st, ck),
        Op::Release(ck) => g_release(st, ck),
        _ => (c.allowed)(st, r.op, r.cp) && g_claim(st, r),
    }
}

/// The holder's check against its view: valid, as the steps compute it (G-CP, G-LIVE, G-DEDUP,
/// G-MDEDUP, G-CLAIM, G-ABANDON, G-ONE, G-RELEASE).
pub open spec fn g_check<A>(c: Consts<A>, st: Folded<A>, r: Rec) -> bool {
    &&& g_cp(st.cp, r.cp)
    &&& match r.op {
            Op::Fire(j, _) => g_live(st, j),
            Op::Apply(_) => !g_mdedup(c, st, r.key, r.at),
            Op::Reject(_) => !g_mdedup(c, st, r.key, r.at),
            _ => !g_dedup(c, st, r.key, r.at),
        }
    &&& g_rule(c, st, r)
}

// =====================================================================================
// 3.9 Initial state
// =====================================================================================

pub open spec fn init_store<A>(c: Consts<A>) -> AStore<A> {
    AStore {
        log: Seq::empty(),
        epoch: 0,
        owner: None,
        base: 0,
        snap_pos: 0,
        snap_state: empty_fold(c),
        copy: Seq::empty(),
        grantee: Map::empty(),
        granted_at: Map::empty(),
        accepted: Set::empty(),
    }
}

pub open spec fn init<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& s.store.dom() == c.actors
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> s.store[a] == init_store(c)
    &&& s.sealed == Map::<nat, bool>::empty()
    &&& s.ver2 == 0
    &&& s.lease_rec.dom() == c.nodes
    &&& forall|n: nat| #[trigger] s.lease_rec.contains_key(n) ==> s.lease_rec[n] == (0int, 0nat)
    &&& s.nodes.dom() == c.nodes
    &&& forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> {
            let nd = s.nodes[n];
            &&& nd.up
            &&& in_skew(c, nd.off)
            &&& nd.outbox == Set::<Part>::empty()
            &&& nd.adopted == 0
            &&& nd.lease == 0
            &&& nd.lease_w == 0
            &&& nd.renewing is None
            &&& nd.began == Set::<(nat, nat, nat)>::empty()
            &&& nd.called == Set::<(nat, nat, nat)>::empty()
            &&& nd.counted == Set::<(nat, nat)>::empty()
            &&& nd.lapsed == Set::<(nat, nat)>::empty()
            &&& nd.queried == Map::<(nat, nat), nat>::empty()
            &&& nd.reads == Set::<(nat, nat, nat)>::empty()
            &&& nd.acts.dom() == c.actors
            &&& forall|a: nat| #[trigger] nd.acts.contains_key(a) ==> {
                    let x = nd.acts[a];
                    &&& x.role == Role::Follower  // epoch[n][a] is left free: 3.9 does not fix it
                    &&& x.view == empty_view(c)
                    &&& x.disk == empty_view(c)
                    &&& !x.loaded
                    &&& x.due is None
                    &&& x.inflight is None
                    &&& x.pend is None
                }
        }
    &&& s.wire == Set::<Append>::empty()
    &&& s.net == Set::<Net>::empty()
    &&& s.done == Set::<(nat, nat)>::empty()
    &&& s.performed == Map::<(nat, nat), nat>::empty()
    &&& s.now == 0
    &&& s.answers == Set::<Answer>::empty()
}

// =====================================================================================
// 4. Steps. Each is one atomic step. Helpers first.
// =====================================================================================

pub open spec fn with_node<A>(s: State<A>, n: nat, nd: NodeSt<A>) -> State<A> {
    State { nodes: s.nodes.insert(n, nd), ..s }
}

pub open spec fn with_act<A>(s: State<A>, n: nat, a: nat, y: ActSt<A>) -> State<A> {
    with_node(s, n, NodeSt { acts: s.nodes[n].acts.insert(a, y), ..s.nodes[n] })
}

pub open spec fn with_answer<A>(s: State<A>, o: Option<Answer>) -> State<A> {
    match o {
        Some(x) => State { answers: s.answers.insert(x), ..s },
        None => s,
    }
}

pub open spec fn with_wire<A>(s: State<A>, w: Append) -> State<A> {
    State { wire: s.wire.insert(w), ..s }
}

pub open spec fn with_net<A>(s: State<A>, x: Net) -> State<A> {
    State { net: s.net.insert(x), ..s }
}

/// What confirmed(n, a, p, r) answers (4.1): a receipt for a client move other than Change, a
/// message reply for a decision, a granted claim, an abandoned answer; nothing for other records.
pub open spec fn answer_of(a: nat, p: nat, r: Rec) -> Option<Answer> {
    match r.op {
        Op::Change => None,
        Op::Apply(m) => Some(Answer::MsgReply(a, m, true, p)),
        Op::Reject(m) => Some(Answer::MsgReply(a, m, false, p)),
        Op::Claim(ck, _, _) => Some(Answer::ClaimGranted(a, ck, p)),
        Op::Abandon(ck) => Some(Answer::Abandoned(a, ck, p)),
        _ => if is_client_op(r.op) {
            Some(Answer::Receipt(a, r.key, r.fp, p))
        } else {
            None
        },
    }
}

/// What confirmed(n, a, p, r) adds to the wire (4.1): MsgReply for a decision, ClaimAns(ck,
/// granted) for a Claim, CheckAns(ck, abandoned) for an Abandon.
pub open spec fn reply_net(r: Rec) -> Option<Net> {
    match r.op {
        Op::Apply(m) => Some(Net::MsgReply(m, true)),
        Op::Reject(m) => Some(Net::MsgReply(m, false)),
        Op::Claim(ck, _, _) => Some(Net::ClaimAns(ck, ClaimRes::Granted)),
        Op::Abandon(ck) => Some(Net::CheckAns(ck, false)),
        _ => None,
    }
}

/// What confirmed(n, a, p, r) adds to began[n] (4.1): (a, q, j) for a Begin(q, j).
pub open spec fn began_of(a: nat, r: Rec) -> Option<(nat, nat, nat)> {
    match r.op {
        Op::Begin(q, j) => Some((a, q, j)),
        _ => None,
    }
}

/// confirmed(n, a, p, r) (4.1), for one record: its answer, its wire reply and its began entry.
pub open spec fn confirmed_state<A>(s: State<A>, n: nat, a: nat, p: nat, r: Rec) -> State<A> {
    let s1 = with_answer(s, answer_of(a, p, r));
    let s2 = match reply_net(r) {
        Some(x) => with_net(s1, x),
        None => s1,
    };
    match began_of(a, r) {
        Some(b) => with_node(s2, n, NodeSt { began: s2.nodes[n].began.insert(b), ..s2.nodes[n] }),
        None => s2,
    }
}

/// Serving(n, a) (4).
pub open spec fn serving<A>(c: Consts<A>, s: State<A>, n: nat, a: nat) -> bool {
    let x = act(s, n, a);
    &&& holder(s, n, a)
    &&& x.loaded
    &&& x.inflight is None
    &&& x.pend is None
    &&& g_cp(vfold(c, x.view).cp, cp_of(c, s, n, a))  // G-CP: never behind the actor's last commit
    &&& g_lease(s, n)                                  // G-LEASE
}

/// Every record a node builds (4): its epoch, clock, cp, by and leased.
pub open spec fn build<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, key: Key, fp: Fp, op: Op, carries: Option<Ck>) -> Rec {
    Rec {
        epoch: act(s, n, a).epoch,
        key: key,
        fp: fp,
        op: op,
        carries: carries,
        at: clock(s, n),
        cp: cp_of(c, s, n, a),
        by: n,
        leased: g_lease(s, n),
    }
}

/// stage(n, a, r)'s guard, for node n whose state for a is y: nothing in flight, the holder's
/// check against its view, G-CP and G-LEASE.
pub open spec fn g_stage<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec) -> bool {
    &&& y.inflight is None
    &&& g_check(c, vfold(c, y.view), r)
    &&& g_cp(vfold(c, y.view).cp, cp_of(c, s, n, a))
    &&& g_lease(s, n)
}

/// stage(n, a, r)'s effect: the part goes to the outbox and is in flight.
pub open spec fn staged<A>(s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec) -> State<A> {
    let nd = s.nodes[n];
    let p = vlen(y.view);
    with_node(
        s,
        n,
        NodeSt {
            outbox: nd.outbox.insert(Part { a: a, e: y.epoch, p: p, r: r }),
            acts: nd.acts.insert(a, ActSt { inflight: Some((p, r)), ..y }),
            ..nd
        },
    )
}

/// A loaded holder n of a stages a kernel record op under its digest key: stage(n, a, record(...)).
pub open spec fn stage_kernel<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, op: Op) -> bool {
    let x = act(s, n, a);
    let r = build(c, s, n, a, kernel_key(op), None, op, None);
    g_stage(c, s, n, a, x, r) && s2 == staged(s, n, a, x, r)
}

// ---- 4.1 The log of each actor

/// Request's branch when the key is not a repeat. The protocol picks it from the app's rule; the
/// model lets it be any, which is every behaviour the protocol has and more.
pub enum ReqBranch {
    NoCommit,    // Conflict(exists x) or Refused, after G-FRESH: answers the safety core does not name
    NeedsClaim,  // a create that gives a value, or a Spend: pend and ClaimReq (4.4)
    Commit,      // stage the move
}

/// The holder actor and slot a claim is for (4.1): (reg, u) for a value u, (c, s) for a use s.
pub open spec fn claim_target<A>(c: Consts<A>, op: Op) -> (nat, nat) {
    match op {
        Op::Create(_, u) => (c.reg, u->0),
        Op::Spend(_, sl) => (c.ctl, sl),
        _ => (0, 0),
    }
}

/// Every actor's log length (for the ghost answer ChangeAnswered).
pub open spec fn log_lens<A>(s: State<A>) -> Map<nat, nat> {
    Map::new(s.store.dom(), |a: nat| s.store[a].log.len())
}

/// x is a Receipt that names a Change record of the control actor's log (ghost).
pub open spec fn change_receipt<A>(c: Consts<A>, s: State<A>, x: Answer) -> bool {
    &&& x is Receipt
    &&& x->Receipt_0 == c.ctl
    &&& s.store.contains_key(c.ctl)
    &&& x->Receipt_3 < s.store[c.ctl].log.len()
    &&& s.store[c.ctl].log[x->Receipt_3 as int].op == Op::Change
}

/// The change number of the Change record a change_receipt names: the number of changes up to
/// and including its position.
pub open spec fn receipt_change_no<A>(c: Consts<A>, s: State<A>, x: Answer) -> nat {
    fold(c, s.store[c.ctl].log.subrange(0, (x->Receipt_3 + 1) as int)).ver
}

/// The changes some answer in s names, so answered by protocol 3.8's answeredSeq (ghost): those
/// with a ChangeAnswered answer, and those whose Change record a Receipt names.
pub open spec fn named_set<A>(c: Consts<A>, s: State<A>) -> Set<nat> {
    answered_set(s).union(s.answers.filter(|x: Answer| change_receipt(c, s, x)).map(|x: Answer| receipt_change_no(c, s, x)))
}

/// The changes answered so far: those with a ChangeAnswered answer (ghost).
pub open spec fn answered_set<A>(s: State<A>) -> Set<nat> {
    s.answers.filter(|x: Answer| x is ChangeAnswered).map(|x: Answer| x->ChangeAnswered_0)
}

/// The ghost answer Refused(a, k, f, L, t, w) of a refusal node n gives for actor a, decided at
/// length L under w = adopted[n] (4.1), with the changes answered before it.
pub open spec fn refused_answer<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, k: Key, f: Fp, p: nat) -> Answer {
    Answer::Refused(a, k, f, p, clock(s, n), s.nodes[n].adopted, answered_set(s), named_set(c, s))
}

/// Request(n, k, op, who): a client request for actor a reaches node n.
pub open spec fn request<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, k: nat, op: Op, who: nat, br: ReqBranch) -> bool {
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let p = vlen(x.view);
    let key = Key::Client(k);
    let f: Fp = Some((op, who));
    &&& c.keys.contains(k)
    &&& c.whos.contains(who)
    &&& is_client_op(op)
    &&& serving(c, s, n, a)
    &&& if g_dedup(c, st, key, clock(s, n)) {
            // a repeat
            let i = st.seen[key].0;
            let f0 = st.seen[key].1;
            if g_fp(f0, f) && op != Op::Change {
                s2 == with_answer(s, Some(Answer::Receipt(a, key, f, i)))  // G-FP: the first receipt
            } else {
                s2 == s  // Conflict(different), or a Change that Barrier answers: no answer the core names
            }
        } else {
            match br {
                // Conflict(exists x), which the properties proved here do not name, or Refused,
                // recorded with what BR-1 reads
                ReqBranch::NoCommit => g_fresh(s, n, a, p) && (s2 == s || s2 == with_answer(
                    s,
                    Some(refused_answer(c, s, n, a, key, f, p)),
                )),
                ReqBranch::NeedsClaim => {
                    let ck = Ck { a: a, k: k, e: x.epoch, p: p };
                    let t = claim_target(c, op);
                    &&& needs_claim(op)
                    &&& s2 == with_net(
                        with_act(s, n, a, ActSt { pend: Some(Pend { ck: ck, k: k, op: op, who: who }), ..x }),
                        Net::ClaimReq(ck, a, t.0, t.1),
                    )
                },
                ReqBranch::Commit => {
                    let r = build(c, s, n, a, key, f, op, None);
                    g_stage(c, s, n, a, x, r) && s2 == staged(s, n, a, x, r)
                },
            }
        }
}

/// Flush(n): send up to MAX_BATCH built parts, at most one per actor, as one append
/// (BATCH = ManyActorsPerWrite).
pub open spec fn flush<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, parts: Map<nat, Part>) -> bool {
    let nd = s.nodes[n];
    &&& s.nodes.contains_key(n)
    &&& nd.up
    &&& 1 <= parts.dom().len() <= c.max_batch
    &&& forall|b: nat| #[trigger] parts.contains_key(b) ==> parts[b].a == b && nd.outbox.contains(parts[b])
    &&& s2 == flush_state(s, n, parts)
}

pub open spec fn flush_state<A>(s: State<A>, n: nat, parts: Map<nat, Part>) -> State<A> {
    let nd = s.nodes[n];
    with_wire(
        with_node(s, n, NodeSt { outbox: nd.outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)), ..nd }),
        Append { n: n, parts: parts },
    )
}

/// The store's two checks, on every part, and the seal of a per-node stream (4.1, 4.9).
pub open spec fn accepts<A>(c: Consts<A>, s: State<A>, w: Append) -> bool {
    &&& forall|b: nat| #[trigger] w.parts.contains_key(b) ==> s.store.contains_key(b) && g_epoch(s.store[b], w.parts[b]) && g_pos(
            s.store[b],
            w.parts[b],
        )
    &&& c.design == LogDesign::PerNodeLogSealed ==> !(s.sealed.contains_key(w.n) && s.sealed[w.n])
}

pub open spec fn append_rec<A>(st: AStore<A>, q: Part) -> AStore<A> {
    AStore { log: st.log.push(q.r), accepted: st.accepted.insert((q.p, q.r)), ..st }
}

/// The reply is delivered, and n is up, Recovering or Holder for b at the part's epoch, with
/// this part in flight.
pub open spec fn confirms<A>(s: State<A>, n: nat, b: nat, q: Part, delivered: bool) -> bool {
    &&& delivered
    &&& s.nodes.contains_key(n)
    &&& s.nodes[n].up
    &&& s.nodes[n].acts.contains_key(b)
    &&& active(s.nodes[n].acts[b])
    &&& s.nodes[n].acts[b].epoch == q.e
    &&& s.nodes[n].acts[b].inflight == Some((q.p, q.r))
}

pub open spec fn confirm_act<A>(x: ActSt<A>, r: Rec) -> ActSt<A> {
    ActSt { view: push_view(x.view, r), disk: push_view(x.view, r), inflight: None, ..x }
}

pub open spec fn sr_store<A>(s: State<A>, w: Append) -> Map<nat, AStore<A>> {
    Map::new(
        s.store.dom(),
        |b: nat| if w.parts.contains_key(b) { append_rec(s.store[b], w.parts[b]) } else { s.store[b] },
    )
}

pub open spec fn sr_acts<A>(s: State<A>, w: Append, delivered: bool) -> Map<nat, ActSt<A>> {
    let acts = s.nodes[w.n].acts;
    Map::new(
        acts.dom(),
        |b: nat| if w.parts.contains_key(b) && confirms(s, w.n, b, w.parts[b], delivered) {
            confirm_act(acts[b], w.parts[b].r)
        } else {
            acts[b]
        },
    )
}

pub open spec fn sr_confirmed<A>(s: State<A>, w: Append, delivered: bool, b: nat) -> bool {
    confirms(s, w.n, b, w.parts[b], delivered) && answer_of(b, w.parts[b].p, w.parts[b].r) is Some
}

pub open spec fn sr_answers<A>(s: State<A>, w: Append, delivered: bool) -> Set<Answer> {
    w.parts.dom().filter(|b: nat| sr_confirmed(s, w, delivered, b)).map(
        |b: nat| answer_of(b, w.parts[b].p, w.parts[b].r)->0,
    )
}

pub open spec fn sr_net_of<A>(s: State<A>, w: Append, delivered: bool, b: nat) -> bool {
    confirms(s, w.n, b, w.parts[b], delivered) && reply_net(w.parts[b].r) is Some
}

pub open spec fn sr_net<A>(s: State<A>, w: Append, delivered: bool) -> Set<Net> {
    w.parts.dom().filter(|b: nat| sr_net_of(s, w, delivered, b)).map(|b: nat| reply_net(w.parts[b].r)->0)
}

pub open spec fn sr_began_of<A>(s: State<A>, w: Append, delivered: bool, b: nat) -> bool {
    confirms(s, w.n, b, w.parts[b], delivered) && began_of(b, w.parts[b].r) is Some
}

pub open spec fn sr_began<A>(s: State<A>, w: Append, delivered: bool) -> Set<(nat, nat, nat)> {
    w.parts.dom().filter(|b: nat| sr_began_of(s, w, delivered, b)).map(|b: nat| began_of(b, w.parts[b].r)->0)
}

/// The accepted branch: every part is appended to its actor's log, and each confirmed part is
/// added to its holder's view and confirmed (4.1): answered, its reply sent, its Begin noted. The
/// streams of PerNodeLogSealed beyond their sealed flags are not modelled (LD-1 is not in the
/// safety core).
pub open spec fn sr_state<A>(s: State<A>, w: Append, delivered: bool) -> State<A> {
    State {
        store: sr_store(s, w),
        nodes: if s.nodes.contains_key(w.n) {
            s.nodes.insert(
                w.n,
                NodeSt { acts: sr_acts(s, w, delivered), began: s.nodes[w.n].began.union(sr_began(s, w, delivered)), ..s.nodes[w.n] },
            )
        } else {
            s.nodes
        },
        net: s.net.union(sr_net(s, w, delivered)),
        answers: s.answers.union(sr_answers(s, w, delivered)),
        ..s
    }
}

/// StoreReceive(Append(n, parts)): the store takes a message, which stays in the wire.
/// `delivered` is the choice of whether the reply is delivered or lost.
pub open spec fn store_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, delivered: bool) -> bool {
    &&& s.wire.contains(w)
    &&& if accepts(c, s, w) {
            s2 == sr_state(s, w, delivered)
        } else {
            s2 == s  // the whole append is refused; its reply counts as lost
        }
}

/// Sync(n, a): the holder re-reads the store.
pub open spec fn sync_state<A>(s: State<A>, n: nat, a: nat) -> State<A> {
    let x = act(s, n, a);
    let st = s.store[a];
    let lost = st.epoch != x.epoch;
    let v2 = g_load(s, n, a);
    let inf2: Option<(nat, Rec)> = if lost {
        None
    } else {
        match x.inflight {
            Some(pr) => if st.log.len() > pr.0 { None } else { x.inflight },  // landed, or lost its place
            None => None,
        }
    };
    let y = ActSt {
        view: v2,
        disk: v2,
        inflight: inf2,
        role: if lost { Role::Follower } else { x.role },
        pend: if lost { None } else { x.pend },
        ..x
    };
    let s1 = with_act(s, n, a, y);
    match x.inflight {
        Some(pr) => {
            let q = Part { a: a, e: x.epoch, p: pr.0, r: pr.1 };
            if st.log.len() > pr.0 {
                if g_ack(st.log, pr.0, pr.1) {
                    confirmed_state(s1, n, a, pr.0, pr.1)  // G-ACK: it landed
                } else {
                    s1
                }
            } else if g_settle(s, n, a, q) {
                with_wire(s1, Append { n: n, parts: Map::<nat, Part>::empty().insert(a, q) })  // G-SETTLE
            } else {
                s1
            }
        },
        None => s1,
    }
}

pub open spec fn sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat) -> bool {
    &&& has_act(s, n, a)
    &&& s.nodes[n].up
    &&& active(act(s, n, a))
    &&& s2 == sync_state(s, n, a)
}

/// A grant of the next epoch of st to who (a node, or none for a seal).
pub open spec fn grant<A>(st: AStore<A>, who: Option<nat>) -> AStore<A> {
    AStore {
        epoch: g_bump(st),
        owner: who,
        grantee: st.grantee.insert(g_bump(st), who),
        granted_at: st.granted_at.insert(g_bump(st), st.log.len()),
        ..st
    }
}

/// The holder state a takeover gives n for an actor whose store is st.
pub open spec fn taken<A>(x: ActSt<A>, st: AStore<A>) -> ActSt<A> {
    ActSt { epoch: g_bump(st), role: Role::Recovering, inflight: None, pend: None, ..x }
}

/// Acquire(n, a): takeover, one conditional write on a's epoch record (G-BUMP), and seal(old, a)
/// by LOG_DESIGN (G-SEAL, 4.9).
pub open spec fn acquire_state<A>(c: Consts<A>, s: State<A>, n: nat, a: nat) -> State<A> {
    let old = s.store[a].owner;
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if b == a {
            grant(s.store[a], Some(n))
        } else if g_seal(c, s, a, b) {
            grant(s.store[b], None)  // the seal raises b's epoch and grants it to no one
        } else {
            s.store[b]
        },
    );
    let pnls = c.design == LogDesign::PerNodeLogSealed;
    let sealed1 = if pnls && old is Some { s.sealed.insert(old->0, true) } else { s.sealed };
    let sealed2 = if pnls && sealed1.contains_key(n) && sealed1[n] {
        sealed1.insert(n, false)  // n appends to a new stream
    } else {
        sealed1
    };
    let s1 = State { store: store2, sealed: sealed2, ..s };
    with_act(s1, n, a, taken(act(s, n, a), s.store[a]))
}

pub open spec fn acquire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat) -> bool {
    let x = act(s, n, a);
    &&& c.design != LogDesign::Raft  // Raft: AcquireAll
    &&& has_act(s, n, a)
    &&& s.nodes[n].up
    &&& !(active(x) && x.epoch == s.store[a].epoch)
    &&& s2 == acquire_state(c, s, n, a)
}

/// Raft: actor b is on Raft log g.
pub open spec fn on_log<A>(c: Consts<A>, b: nat, g: nat) -> bool {
    (c.raft_log)(b) == g
}

/// AcquireAll(n, g) (Raft, 4.9): an election by n takes every actor on Raft log g at once.
pub open spec fn acquire_all_state<A>(c: Consts<A>, s: State<A>, n: nat, g: nat) -> State<A> {
    let nd = s.nodes[n];
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if on_log(c, b, g) { grant(s.store[b], Some(n)) } else { s.store[b] },
    );
    let acts2 = Map::new(
        nd.acts.dom(),
        |b: nat| if on_log(c, b, g) && s.store.contains_key(b) { taken(nd.acts[b], s.store[b]) } else { nd.acts[b] },
    );
    with_node(State { store: store2, ..s }, n, NodeSt { acts: acts2, ..nd })
}

pub open spec fn acquire_all<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, g: nat) -> bool {
    let nd = s.nodes[n];
    &&& c.design == LogDesign::Raft
    &&& s.nodes.contains_key(n)
    &&& nd.up
    &&& !(forall|b: nat|
            on_log(c, b, g) && #[trigger] s.store.contains_key(b) && nd.acts.contains_key(b) ==> active(nd.acts[b])
                && nd.acts[b].epoch == s.store[b].epoch)
    &&& s2 == acquire_all_state(c, s, n, g)
}

/// A part of an Append in the wire.
pub open spec fn in_wire<A>(s: State<A>, q: Part) -> bool {
    exists|w: Append| #[trigger] s.wire.contains(w) && w.parts.contains_key(q.a) && w.parts[q.a] == q
}

/// recoverTail's record: the found record's key, fp, op and claim, with the new holder's own
/// epoch, clock, cp and by (4.9).
pub open spec fn remake<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, r: Rec) -> Rec {
    build(c, s, n, a, r.key, r.fp, r.op, r.carries)
}

/// The message a decision decides.
pub open spec fn decided(op: Op) -> Message {
    match op {
        Op::Apply(m) => m,
        Op::Reject(m) => m,
        _ => arbitrary(),
    }
}

/// Receive's decision for m at a, on node n whose view of a folds to st (4.3): applied, unless the
/// other app's schema refuses it (G-SCHEMA) or the app's rule does.
pub open spec fn applies<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, st: Folded<A>, m: Message) -> bool {
    &&& !(c.other.contains(a) && !g_schema(c, s.ver2, m.op))
    &&& (c.msg_allowed)(st, m.op, cp_of(c, s, n, a))
}

/// Recover(n, a, found): load the actor before serving it; found is recoverTail's part, if any.
pub open spec fn recover<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, found: Option<Part>) -> bool {
    let x = act(s, n, a);
    let st = s.store[a];
    let v2 = g_load(s, n, a);  // G-LOAD: from the store, never the disk alone
    let y = ActSt { view: v2, disk: v2, ..x };
    &&& has_act(s, n, a)
    &&& s.nodes[n].up
    &&& x.role == Role::Recovering
    &&& x.inflight is None
    &&& if st.epoch != x.epoch {
            found is None && s2 == with_act(s, n, a, ActSt { role: Role::Follower, ..y })
        } else {
            &&& g_adopt(c, s, n, a)  // G-ADOPT, on every run, before anything is staged
            &&& match found {
                    None => s2 == with_act(s, n, a, ActSt { role: Role::Holder, loaded: true, ..y }),
                    Some(q) => {
                        // recoverTail (4.9): ZoneFollowers and Raft only
                        let r = remake(c, s, n, a, q.r);
                        let sv = vfold(c, v2);
                        let m = decided(q.r.op);
                        &&& c.design != LogDesign::PerNodeLogSealed
                        &&& in_wire(s, q)
                        &&& q.a == a
                        &&& q.p == st.log.len()
                        &&& q.e < x.epoch
                        &&& (q.r.op is Fire ==> g_live(sv, q.r.op->Fire_0) && g_due(clock(s, n), sv.live[q.r.op->Fire_0].0))
                        &&& ((q.r.op is Apply || q.r.op is Reject) ==> {
                                &&& (c.other.contains(a) || g_cp(m.cp, s.nodes[n].adopted))  // Receive's G-CP
                                &&& g_stale(c, clock(s, n), m)                               // G-STALE
                                &&& (q.r.op is Apply) == applies(c, s, n, a, sv, m)          // the same decision, G-SCHEMA
                            })
                        &&& g_stage(c, s, n, a, y, r)
                        &&& s2 == staged(s, n, a, y, r)  // stays Recovering
                    },
                }
        }
}

/// Tick: true time advances.
pub open spec fn tick<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    s2 == State { now: s.now + 1, ..s }
}

// ---- 4.2 Moves, groups and timers. A group's move is one record (Spawn, Apply), so it needs no step of its own.

/// StartFire(n, a, j): the holder fires a due arming. The outcome is the app's (allowed(Touch)).
pub open spec fn start_fire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat, applied: bool) -> bool {
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let r = build(c, s, n, a, Key::Fire(j), None, Op::Fire(j, applied), None);
    &&& serving(c, s, n, a)
    &&& g_live(st, j)                      // G-LIVE
    &&& g_due(clock(s, n), st.live[j].0)   // G-DUE
    &&& g_stage(c, s, n, a, x, r)
    &&& s2 == staged(s, n, a, x, r)
}

/// t is the earliest due time of the live armings, or none when there is none.
pub open spec fn earliest(live: Map<nat, (nat, nat)>, t: Option<nat>) -> bool {
    match t {
        None => forall|j: nat| !(#[trigger] live.contains_key(j)),
        Some(d) => (exists|j: nat| #[trigger] live.contains_key(j) && live[j].0 == d) && (forall|j: nat|
            #[trigger] live.contains_key(j) ==> live[j].0 >= d),
    }
}

/// A call has ended: answered, failed or unknown.
pub open spec fn ended(st: CallSt) -> bool {
    st is Answered || st is Failed || st is Unknown
}

/// Unload's guard (4.2): no pending message, no call that has not ended, and no claimed slot.
pub open spec fn idle<A>(st: Folded<A>) -> bool {
    &&& forall|id: nat| #[trigger] st.out.contains_key(id) ==> !(st.out[id].st is Pending)
    &&& forall|q: nat| #[trigger] st.calls.contains_key(q) ==> ended(st.calls[q].st)
    &&& forall|sl: nat| #[trigger] st.hold.contains_key(sl) ==> !(st.hold[sl] is Claimed)
}

/// Unload(n, a, t): an idle actor leaves memory; n stays its holder and keeps its next due time.
/// The control actor c is never unloaded: the barrier reads its loaded view (G-CHANGE; 4.2, OPEN-2).
pub open spec fn unload<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, t: Option<nat>) -> bool {
    let x = act(s, n, a);
    &&& serving(c, s, n, a)
    &&& a != c.ctl
    &&& idle(vfold(c, x.view))
    &&& earliest(vfold(c, x.view).live, t)
    &&& s2 == with_act(s, n, a, ActSt { due: t, loaded: false, view: empty_view(c), ..x })
}

/// Load(n, a): on a request, on work for the actor, or when it is due.
pub open spec fn load_step<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat) -> bool {
    let x = act(s, n, a);
    &&& holder(s, n, a)
    &&& !x.loaded
    &&& s2 == with_act(s, n, a, ActSt { view: g_load(s, n, a), loaded: true, ..x })  // G-LOAD
}

// ---- 4.3 Messages between actors

/// The resend bound in Deliver.
pub open spec fn before_bound<A>(c: Consts<A>, clk: int, m: Message) -> bool {
    match c.msg_bound {
        Some(b) => clk < m.at + b,
        None => true,
    }
}

/// m is pending in a folded out, as the message stored there.
pub open spec fn pending_msg<A>(st: Folded<A>, m: Message) -> bool {
    st.out.contains_key(m.id) && st.out[m.id].m == m && st.out[m.id].st is Pending
}

/// Deliver(n, a, m): the sender's holder sends a pending message.
pub open spec fn deliver<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message) -> bool {
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    &&& holder(s, n, a)
    &&& x.loaded
    &&& !s.net.contains(Net::Msg(m))             // a resend only after a loss
    &&& g_confirmed(st, m)                       // G-CONFIRMED: only from the confirmed view
    &&& g_order(st, m)                           // G-ORDER
    &&& before_bound(c, clock(s, n), m)          // the resend bound
    &&& s2 == with_net(s, Net::Msg(m))
}

/// The decision Receive reads at the index entry e for m's key: from the view's record when it is
/// in the view, and from the entry itself before the view's snapshot base (finding F5's default).
pub open spec fn decision_at<A>(v: View<A>, e: Entry) -> Option<bool> {
    if v.j0 <= e.0 {
        match decision_of(v.recs[e.0 - v.j0].op) {
            Some(d) => Some(d.1),
            None => None,
        }
    } else {
        match e.3 {
            Some(d) => Some(d.1),
            None => None,
        }
    }
}

/// Receive(n, a, Msg(m)): a is m's receiver; its holder decides m, once.
pub open spec fn receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message) -> bool {
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let k = Key::Kernel(Digest::Decision(m.id));
    &&& serving(c, s, n, a)
    &&& s.net.contains(Net::Msg(m))
    &&& m.to == a
    &&& (c.other.contains(a) || g_cp(m.cp, s.nodes[n].adopted))  // G-CP: at or after the sender's control position
    &&& g_stale(c, clock(s, n), m)                                // G-STALE: a copy past the bound is dropped
    &&& if g_mdedup(c, st, k, clock(s, n)) {
            // G-MDEDUP: the first decision again
            let e = st.seen[k];
            let ok = decision_at(x.view, e);
            &&& ok is Some
            &&& s2 == with_answer(with_net(s, Net::MsgReply(m, ok->0)), Some(Answer::MsgReply(a, m, ok->0, e.0)))
        } else {
            stage_kernel(c, s, s2, n, a, if applies(c, s, n, a, st, m) { Op::Apply(m) } else { Op::Reject(m) })
        }
}

/// ReceiveReply(n, a, MsgReply(m, res)): the sender journals the outcome.
pub open spec fn receive_reply<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message, ok: bool) -> bool {
    &&& serving(c, s, n, a)
    &&& s.net.contains(Net::MsgReply(m, ok))
    &&& pending_msg(vfold(c, act(s, n, a).view), m)
    &&& stage_kernel(c, s, s2, n, a, Op::Outcome(m, if ok { Res::Applied } else { Res::Refused }))
}

/// EndUnknown(n, a, m): redelivery has ended inside the receiver's window.
pub open spec fn end_unknown<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message) -> bool {
    &&& serving(c, s, n, a)
    &&& pending_msg(vfold(c, act(s, n, a).view), m)
    &&& c.msg_bound is Some
    &&& clock(s, n) >= m.at + c.msg_bound->0 + 2 * c.skew
    &&& stage_kernel(c, s, s2, n, a, Op::Outcome(m, Res::Unknown))
}

// ---- 4.4 Unique keys and grant uses: claims

/// ClaimResend(n, a): a lost claim request is sent again.
pub open spec fn claim_resend<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat) -> bool {
    let x = act(s, n, a);
    let pd = x.pend->0;
    let t = claim_target(c, pd.op);
    &&& holder(s, n, a)
    &&& x.pend is Some
    &&& !s.net.contains(Net::ClaimReq(pd.ck, a, t.0, t.1))
    &&& s2 == with_net(s, Net::ClaimReq(pd.ck, a, t.0, t.1))
}

/// GrantClaim(n, h, ClaimReq(ck, a, h, s)): the holder actor decides a claim on slot s.
pub open spec fn grant_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat) -> bool {
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    let kc = Key::Claim(ck);
    &&& serving(c, s, n, h)
    &&& s.net.contains(Net::ClaimReq(ck, a, h, sl))
    &&& if st.seen.contains_key(kc) {
            if st.hold.contains_key(sl) && names(st.hold[sl], ck) {
                s2 == with_answer(with_net(s, Net::ClaimAns(ck, ClaimRes::Granted)), Some(Answer::ClaimGranted(h, ck, st.seen[kc].0)))
            } else {
                s2 == with_net(s, Net::ClaimAns(ck, ClaimRes::Released))
            }
        } else if !st.hold.contains_key(sl) {
            stage_kernel(c, s, s2, n, h, Op::Claim(ck, a, sl))  // answered on confirm
        } else if st.hold[sl] is Claimed && st.hold[sl]->Claimed_1 == a {
            s2 == s  // a's own earlier claim: its Check settles it first
        } else {
            // bound, or claimed by another actor
            g_fresh(s, n, h, vlen(x.view)) && s2 == with_net(s, Net::ClaimAns(ck, ClaimRes::Taken(hold_actor(st.hold[sl]))))
        }
}

/// GotClaim(n, a, ClaimAns(ck, res)): the claiming holder goes on.
pub open spec fn got_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, res: ClaimRes) -> bool {
    let x = act(s, n, a);
    let pd = x.pend->0;
    let y = ActSt { pend: None, ..x };
    let st = vfold(c, x.view);
    let key = Key::Client(pd.k);
    let f: Fp = Some((pd.op, pd.who));
    let r = build(c, s, n, a, key, f, pd.op, Some(pd.ck));
    let s1 = with_act(s, n, a, y);
    &&& holder(s, n, a)
    &&& x.loaded
    &&& x.inflight is None
    &&& x.pend is Some
    &&& s.net.contains(Net::ClaimAns(pd.ck, res))
    &&& g_lease(s, n)  // G-LEASE
    &&& match res {
            ClaimRes::Granted => if (c.allowed)(st, pd.op, cp_of(c, s, n, a)) && g_claim(st, r) && !g_dedup(
                c,
                st,
                key,
                clock(s, n),
            ) {
                // G-CLAIM: the record carries ck
                g_stage(c, s, n, a, y, r) && s2 == staged(s, n, a, y, r)
            } else if g_dedup(c, st, key, clock(s, n)) {
                // answer as Request would: a repeat
                if g_fp(st.seen[key].1, f) && pd.op != Op::Change {
                    s2 == with_answer(s1, Some(Answer::Receipt(a, key, f, st.seen[key].0)))
                } else {
                    s2 == s1
                }
            } else {
                // answer as Request would: Conflict(exists x) or Refused (recorded), after G-FRESH
                g_fresh(s, n, a, vlen(x.view)) && (s2 == s1 || s2 == with_answer(
                    s1,
                    Some(refused_answer(c, s, n, a, key, f, vlen(x.view))),
                ))
            },
            _ => s2 == s1,  // taken: Conflict(held by a2), which the core does not name; released: nothing
        }
}

/// AskCheck(n, h, ck, a, s): a claim on slot s has waited; ask its actor whether it can still commit.
pub open spec fn ask_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat) -> bool {
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    &&& holder(s, n, h)
    &&& x.loaded
    &&& st.hold.contains_key(sl)
    &&& st.hold[sl] == Hold::Claimed(ck, a)
    &&& !s.net.contains(Net::Check(ck, a))
    &&& s2 == with_net(s, Net::Check(ck, a))
}

/// AnswerCheck(n, a, Check(ck, a)): the claiming actor rules on its own claim.
pub open spec fn answer_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, ck: Ck) -> bool {
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let ka = Key::Kernel(Digest::Abandon(ck));
    &&& holder(s, n, a)
    &&& x.loaded
    &&& x.inflight is None
    &&& !(x.pend is Some && (x.pend->0).ck == ck)
    &&& g_lease(s, n)  // G-LEASE
    &&& s.net.contains(Net::Check(ck, a))
    &&& if st.abandoned.contains(ck) {
            s2 == with_answer(with_net(s, Net::CheckAns(ck, false)), Some(Answer::Abandoned(a, ck, st.seen[ka].0)))
        } else if st.carried.contains(ck) {
            s2 == with_net(s, Net::CheckAns(ck, true))
        } else {
            stage_kernel(c, s, s2, n, a, Op::Abandon(ck))  // G-ABANDON (in valid); answered on confirm
        }
}

/// SettleClaim(n, h, CheckAns(ck, res)): the holder actor binds or releases.
pub open spec fn settle_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, bound: bool) -> bool {
    let st = vfold(c, act(s, n, h).view);
    &&& serving(c, s, n, h)
    &&& s.net.contains(Net::CheckAns(ck, bound))
    &&& if bound {
            has_claim(st, ck) && stage_kernel(c, s, s2, n, h, Op::Bind(ck))
        } else {
            g_release(st, ck) && stage_kernel(c, s, s2, n, h, Op::Release(ck))  // G-RELEASE
        }
}

// ---- 4.5 The control actor and the barrier

/// Adopt(n, v) (4.5): n takes up change v; parts built under an older cp and not yet sent are dropped.
pub open spec fn dropped<A>(c: Consts<A>, q: Part, v: nat) -> bool {
    !c.other.contains(q.a) && q.r.cp < v
}

/// Finding F4's default: Adopt clears node n's in-flight slot for actor b only if the slot holds
/// a part Adopt drops, never a part already sent, whose fate is still unknown.
pub open spec fn slot_dropped<A>(c: Consts<A>, nd: NodeSt<A>, b: nat, v: nat) -> bool {
    exists|q: Part| #[trigger] nd.outbox.contains(q) && q.a == b && dropped(c, q, v) && nd.acts[b].inflight == Some((q.p, q.r))
}

pub open spec fn adopt<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat) -> bool {
    let nd = s.nodes[n];
    &&& s.nodes.contains_key(n)
    &&& nd.up
    &&& nd.adopted < v
    &&& v <= vfold(c, g_load(s, n, c.ctl)).ver  // one read of the control log
    &&& s2 == adopt_state(c, s, n, v)
}

pub open spec fn adopt_state<A>(c: Consts<A>, s: State<A>, n: nat, v: nat) -> State<A> {
    let nd = s.nodes[n];
    with_node(
        s,
        n,
        NodeSt {
            adopted: v,
            outbox: nd.outbox.filter(|q: Part| !dropped(c, q, v)),
            acts: Map::new(
                nd.acts.dom(),
                |b: nat| if slot_dropped(c, nd, b, v) {  // F4: only a slot that holds a dropped part
                    ActSt { inflight: None, ..nd.acts[b] }
                } else {
                    nd.acts[b]
                },
            ),
            ..nd
        },
    )
}

/// H for Ack: the (actor, epoch) pairs n holds, for the actors of the app.
pub open spec fn holds_set<A>(c: Consts<A>, nd: NodeSt<A>) -> Set<(nat, nat)> {
    nd.acts.dom().filter(|b: nat| !c.other.contains(b) && nd.acts[b].role == Role::Holder).map(|b: nat| (b, nd.acts[b].epoch))
}

/// Ack(n): n says what it has adopted, and for which actors.
pub open spec fn ack<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat) -> bool {
    let nd = s.nodes[n];
    let hs = holds_set(c, nd);
    &&& s.nodes.contains_key(n)
    &&& nd.up
    &&& g_drain(c, nd)  // G-DRAIN
    &&& nd.adopted >= 1
    &&& !s.net.contains(Net::AdoptAck(n, nd.adopted, hs))
    &&& s2 == with_net(s, Net::AdoptAck(n, nd.adopted, hs))
}

/// The control version c's holder n reads in its own view.
pub open spec fn ctl_ver<A>(c: Consts<A>, s: State<A>, n: nat) -> nat {
    vfold(c, act(s, n, c.ctl).view).ver
}

/// BarrierScan(n, v, a, w, H): the control actor's holder counts one actor for change v; (w, H)
/// names the AdoptAck it reads, when a has an owner.
pub open spec fn barrier_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, a: nat, w: nat, hs: Set<(nat, nat)>) -> bool {
    &&& holder(s, n, c.ctl)
    &&& ctl_ver(c, s, n) >= v
    &&& app_actor(c, a)
    &&& s.store.contains_key(a)
    &&& g_barrier_count(s, a, v, w, hs)  // G-BARRIER: sealed, or its owner acked v for its current epoch
    &&& s2 == with_node(s, n, NodeSt { counted: s.nodes[n].counted.insert((v, a)), ..s.nodes[n] })
}

/// LapseScan(n, v, m): the read half: m is past its lease, so revoke it.
pub open spec fn lapse_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, m: nat) -> bool {
    let lr = s.lease_rec[m];
    &&& holder(s, n, c.ctl)
    &&& ctl_ver(c, s, n) >= v
    &&& s.lease_rec.contains_key(m)
    &&& g_barrier_lapse(c, s, n, m)  // assumes SKEW
    &&& s2 == with_node(
        State { lease_rec: s.lease_rec.insert(m, (lr.0, g_revoke(lr.1))), ..s },  // G-REVOKE
        n,
        NodeSt { lapsed: s.nodes[n].lapsed.insert((v, m)), ..s.nodes[n] },
    )
}

/// Barrier(n, v): answer change v (4.5, as repaired for F9 and F11). It reads change v's entry
/// (i, k, f) in the fold's changes, from its own view of c with c loaded (G-CHANGE), and gives
/// that record's Receipt(c, k, f, i) and ChangeAnswered(v) in one step. The entry is in the
/// snapshot's state too, and no later record replaces it, so it is there also when the view
/// starts at a snapshot past the change, and after the change's key commits again past its window.
/// G-RECHECK is FENCE's second value, not modelled.
pub open spec fn barrier<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat) -> bool {
    let x = act(s, n, c.ctl);
    let st = vfold(c, x.view);
    let e = st.changes[v];
    &&& holder(s, n, c.ctl)
    &&& g_barrier(c, s, n, v)  // G-BARRIER, both halves
    &&& x.loaded  // G-CHANGE: with the control actor loaded,
    &&& st.changes.contains_key(v)  // and change v's own entry in changes (R-19)
    &&& s2 == with_answer(
        with_answer(s, Some(Answer::Receipt(c.ctl, e.1, e.2, e.0))),
        Some(Answer::ChangeAnswered(v, log_lens(s))),  // ChangeAnswered(v), ghost
    )
}

/// ReadDecide(n, a): a read is decided from the holder's view.
pub open spec fn read_decide<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat) -> bool {
    let x = act(s, n, a);
    let nd = s.nodes[n];
    &&& holder(s, n, a)
    &&& x.loaded
    &&& nd.adopted >= vfold(c, x.view).cp
    &&& s2 == with_node(s, n, NodeSt { reads: nd.reads.insert((a, nd.adopted, vlen(x.view))), ..nd })
}

/// ReadAnswer(n, (a, w, L)): answered after a clock read taken after the decision.
pub open spec fn read_answer<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, w: nat, l: nat) -> bool {
    let nd = s.nodes[n];
    &&& s.nodes.contains_key(n)
    &&& nd.reads.contains((a, w, l))
    &&& g_lease(s, n)  // G-LEASE
    &&& s2 == with_node(s, n, NodeSt { reads: nd.reads.remove((a, w, l)), ..nd })  // and Read(a, n, w, L), ghost only
}

/// Renew(n): n asks to renew its lease: a conditional write, sent on the wire.
pub open spec fn renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat) -> bool {
    let nd = s.nodes[n];
    let sv = s.lease_rec[n].1;
    let l = clock(s, n) + c.lease_len;
    &&& s.nodes.contains_key(n)
    &&& nd.up
    &&& s.lease_rec.contains_key(n)
    &&& ((sv == nd.lease_w && clock(s, n) < nd.lease) || g_catchup(c, s, n))  // still valid, or G-CATCHUP
    &&& s2 == with_net(with_node(s, n, NodeSt { renewing: Some((l, sv)), ..nd }), Net::RenewReq(n, l, sv))
}

/// StoreRenew(RenewReq(n, L, w)): the store applies a renewal only at the version it was read at.
pub open spec fn store_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, l: int, w: nat, delivered: bool) -> bool {
    let s1 = State { lease_rec: s.lease_rec.insert(n, (l, w + 1)), ..s };
    &&& s.net.contains(Net::RenewReq(n, l, w))
    &&& s.lease_rec.contains_key(n)
    &&& s.lease_rec[n].1 == w
    &&& if delivered && s.nodes.contains_key(n) && s.nodes[n].up && s.nodes[n].renewing == Some((l, w)) {
            s2 == with_node(s1, n, NodeSt { lease: l, lease_w: w + 1, renewing: None, ..s.nodes[n] })
        } else {
            s2 == s1  // the reply is lost, or n no longer waits for it
        }
}

// ---- 4.6 Outside calls through the egress door

/// Begin(n, a, q): journal the start of the next attempt.
pub open spec fn begin<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    &&& serving(c, s, n, a)
    &&& st.calls.contains_key(q)
    &&& e.st is Idle
    &&& g_query(c, s.nodes[n], a, q, e)  // G-QUERY
    &&& stage_kernel(c, s, s2, n, a, Op::Begin(q, e.tries + 1))  // valid: G-ONE and j <= CALL_TRIES
}

/// SendCall(n, a, q, j): the door sends an attempt this node itself began.
pub open spec fn send_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    let nd = s.nodes[n];
    &&& holder(s, n, a)
    &&& nd.began.contains((a, q, j))
    &&& g_begin(st, q, j)  // G-BEGIN: its Begin is confirmed
    &&& s2 == with_net(
        with_node(s, n, NodeSt { began: nd.began.remove((a, q, j)), called: nd.called.insert((a, q, j)), ..nd }),
        Net::CallReq(e.dest, g_key(e), j),  // G-KEY: the key its commit stored
    )  // and sends[d][key], ghost only
}

pub enum PerformBranch {
    Answer,     // perform it, and answer
    Silent,     // perform it, and reply nothing
    Transient,  // perform nothing, and answer transient
}

/// A destination performs key: once if it honours keys, each time otherwise.
pub open spec fn perform_state<A>(c: Consts<A>, s: State<A>, d: nat, key: nat) -> State<A> {
    if (c.honours)(d) && s.done.contains((d, key)) {
        s  // no new effect
    } else {
        let k2 = (d, key);
        let cnt: nat = if s.performed.contains_key(k2) { s.performed[k2] } else { 0 };
        State { performed: s.performed.insert(k2, cnt + 1), done: s.done.insert(k2), ..s }
    }
}

/// Perform(d, CallReq(d, key, j)): the destination.
pub open spec fn perform<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j: nat, br: PerformBranch) -> bool {
    &&& s.net.contains(Net::CallReq(d, key, j))
    &&& match br {
            PerformBranch::Answer => s2 == with_net(perform_state(c, s, d, key), Net::CallAns(key, j, CallRes::Answer)),
            PerformBranch::Silent => s2 == perform_state(c, s, d, key),
            PerformBranch::Transient => s2 == with_net(s, Net::CallAns(key, j, CallRes::Transient)),
        }
}

/// EndCall(n, a, q, j, res): journal how attempt j ended.
pub open spec fn end_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat, res: CallRes) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    let nd = s.nodes[n];
    &&& serving(c, s, n, a)
    &&& st.calls.contains_key(q)
    &&& e.st == CallSt::Started(j)
    &&& (s.net.contains(Net::CallAns(e.key, j, res)) || (res == CallRes::Unknown && ((nd.called.contains((a, q, j))
        && forall|r2: CallRes| !#[trigger] s.net.contains(Net::CallAns(e.key, j, r2))) || (!nd.began.contains((a, q, j))
        && !nd.called.contains((a, q, j))))))  // begun by another node, or before a crash
    &&& stage_kernel(c, s, s2, n, a, Op::End(q, j, res))
}

/// Query(n, a, q): ask the destination's status query before a resend.
pub open spec fn query<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    &&& holder(s, n, a)
    &&& st.calls.contains_key(q)
    &&& (c.has_query)(e.dest)
    &&& !(c.at_most_once)(e.dest)
    &&& e.st is Idle
    &&& e.last == Some(CallRes::Unknown)
    &&& !s.net.contains(Net::StatusReq(e.dest, e.key, e.tries))
    &&& s2 == with_net(s, Net::StatusReq(e.dest, e.key, e.tries))  // and sends[d][key], ghost only
}

pub enum StatusBranch {
    Truthful,  // done if key in done[d], else not done
    Failed,
    Nothing,   // reply nothing
}

/// AnswerStatus(d, StatusReq(d, key, j0)): the destination's status query.
pub open spec fn answer_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j0: nat, br: StatusBranch) -> bool {
    &&& s.net.contains(Net::StatusReq(d, key, j0))
    &&& match br {
            StatusBranch::Truthful => s2 == with_net(
                s,
                Net::StatusAns(key, j0, if s.done.contains((d, key)) { StatusRes::Done } else { StatusRes::NotDone }),
            ),
            StatusBranch::Failed => s2 == with_net(s, Net::StatusAns(key, j0, StatusRes::Failed)),
            StatusBranch::Nothing => s2 == s,
        }
}

/// GotStatus(n, a, q, StatusAns(key, j0, res)): the answer for attempt j0.
pub open spec fn got_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, res: StatusRes) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    let nd = s.nodes[n];
    &&& holder(s, n, a)
    &&& act(s, n, a).loaded
    &&& st.calls.contains_key(q)
    &&& e.st is Idle
    &&& e.last == Some(CallRes::Unknown)
    &&& s.net.contains(Net::StatusAns(e.key, e.tries, res))
    &&& match res {
            StatusRes::Done => stage_kernel(c, s, s2, n, a, Op::Settle(q)),
            _ => s2 == with_node(s, n, NodeSt { queried: nd.queried.insert((a, q), e.tries), ..nd }),
        }
}

/// QueryTimeout(n, a, q): a query with no answer; the clock decides only when.
pub open spec fn query_timeout<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat) -> bool {
    let st = vfold(c, act(s, n, a).view);
    let e = st.calls[q];
    let nd = s.nodes[n];
    &&& holder(s, n, a)
    &&& st.calls.contains_key(q)
    &&& s.net.contains(Net::StatusReq(e.dest, e.key, e.tries))
    &&& s2 == with_node(s, n, NodeSt { queried: nd.queried.insert((a, q), e.tries), ..nd })
}

// ---- 4.7 Snapshots, the off-path copy and compaction

/// Snapshot(n, a, j): a cache of a confirmed prefix; any holder may take one.
pub open spec fn snapshot<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat) -> bool {
    let x = act(s, n, a);
    let st = s.store[a];
    &&& holder(s, n, a)
    &&& st.snap_pos < j
    &&& j <= vlen(x.view)
    &&& x.view.j0 <= j
    &&& s2 == snapshot_state(c, s, n, a, j)
}

pub open spec fn snapshot_state<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, j: nat) -> State<A> {
    let x = act(s, n, a);
    State {
        store: s.store.insert(
            a,
            AStore { snap_state: fold_from(c, x.view.st, x.view.j0, x.view.recs.subrange(0, j - x.view.j0)), snap_pos: j, ..s.store[a] },
        ),
        ..s
    }
}

/// Ship(a, j): the regional store and the columnar copy get a prefix, later.
pub open spec fn ship<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat) -> bool {
    let st = s.store[a];
    &&& s.store.contains_key(a)
    &&& st.copy.len() < j <= st.log.len()
    &&& s2 == ship_state(s, a, j)
}

pub open spec fn ship_state<A>(s: State<A>, a: nat, j: nat) -> State<A> {
    State { store: s.store.insert(a, AStore { copy: s.store[a].log.subrange(0, j as int), ..s.store[a] }), ..s }
}

/// Compact(a, j): off the answer path (COMPACTION = BehindSnapshotAndCopy).
pub open spec fn compact<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat) -> bool {
    let st = s.store[a];
    &&& s.store.contains_key(a)
    &&& g_snapcover(st, j)
    &&& s2 == compact_state(s, a, j)
}

pub open spec fn compact_state<A>(s: State<A>, a: nat, j: nat) -> State<A> {
    let st = s.store[a];
    State { store: s.store.insert(a, AStore { base: if st.base >= j { st.base } else { j }, ..st }), ..s }
}

// ---- 4.8 Faults

pub open spec fn crash<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat) -> bool {
    &&& s.nodes.contains_key(n)
    &&& s.nodes[n].up
    &&& s2 == crash_state(c, s, n)
}

pub open spec fn crash_state<A>(c: Consts<A>, s: State<A>, n: nat) -> State<A> {
    let nd = s.nodes[n];
    with_node(
        s,
        n,
        NodeSt {
            up: false,
            outbox: Set::empty(),
            adopted: 0,
            lease: 0,
            lease_w: 0,
            renewing: None,
            began: Set::empty(),
            called: Set::empty(),
            counted: Set::empty(),
            lapsed: Set::empty(),
            queried: Map::empty(),
            reads: Set::empty(),
            acts: Map::new(
                nd.acts.dom(),
                |b: nat|
                    ActSt {
                        role: Role::Follower,
                        view: empty_view(c),
                        loaded: false,
                        due: None,
                        inflight: None,
                        pend: None,
                        ..nd.acts[b]
                    },
            ),
            ..nd
        },
    )
}

pub open spec fn restart<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int) -> bool {
    &&& s.nodes.contains_key(n)
    &&& !s.nodes[n].up
    &&& in_skew(c, o)
    &&& s2 == restart_state(s, n, o)
}

pub open spec fn restart_state<A>(s: State<A>, n: nat, o: int) -> State<A> {
    let nd = s.nodes[n];
    with_node(
        s,
        n,
        NodeSt { up: true, off: o, acts: Map::new(nd.acts.dom(), |b: nat| ActSt { view: nd.acts[b].disk, ..nd.acts[b] }), ..nd },
    )
}

pub open spec fn lose_disk<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat) -> bool {
    &&& s.nodes.contains_key(n)
    &&& !s.nodes[n].up
    &&& s2 == lose_disk_state(c, s, n)
}

pub open spec fn lose_disk_state<A>(c: Consts<A>, s: State<A>, n: nat) -> State<A> {
    let nd = s.nodes[n];
    with_node(s, n, NodeSt { acts: Map::new(nd.acts.dom(), |b: nat| ActSt { disk: empty_view(c), ..nd.acts[b] }), ..nd })
}

pub open spec fn drop_msg<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append) -> bool {
    &&& s.wire.contains(w)
    &&& s2 == State { wire: s.wire.remove(w), ..s }
}

/// Drop(m) for a wire message of any other kind.
pub open spec fn drop_net<A>(c: Consts<A>, s: State<A>, s2: State<A>, x: Net) -> bool {
    &&& s.net.contains(x)
    &&& s2 == State { net: s.net.remove(x), ..s }
}

pub open spec fn skew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int) -> bool {
    &&& s.nodes.contains_key(n)
    &&& in_skew(c, o)
    &&& s2 == with_node(s, n, NodeSt { off: o, ..s.nodes[n] })
}

pub open spec fn deploy_other<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    s2 == State { ver2: s.ver2 + 1, ..s }
}

// ---- One step

pub enum Step {
    // 4.1, 4.2
    Request(nat, nat, nat, Op, nat, ReqBranch),  // (n, a, k, op, who, branch)
    Flush(nat, Map<nat, Part>),
    StoreReceive(Append, bool),
    Sync(nat, nat),
    Acquire(nat, nat),
    AcquireAll(nat, nat),
    Recover(nat, nat, Option<Part>),
    Tick,
    StartFire(nat, nat, nat, bool),
    Unload(nat, nat, Option<nat>),
    Load(nat, nat),
    // 4.3
    Deliver(nat, nat, Message),
    Receive(nat, nat, Message),
    ReceiveReply(nat, nat, Message, bool),
    EndUnknown(nat, nat, Message),
    // 4.4
    ClaimResend(nat, nat),
    GrantClaim(nat, nat, Ck, nat, nat),   // (n, h, ck, a, s)
    GotClaim(nat, nat, ClaimRes),
    AskCheck(nat, nat, Ck, nat, nat),     // (n, h, ck, a, s)
    AnswerCheck(nat, nat, Ck),
    SettleClaim(nat, nat, Ck, bool),
    // 4.5
    Adopt(nat, nat),
    Ack(nat),
    BarrierScan(nat, nat, nat, nat, Set<(nat, nat)>),  // (n, v, a, w, H)
    LapseScan(nat, nat, nat),
    Barrier(nat, nat),                                 // (n, v)
    ReadDecide(nat, nat),
    ReadAnswer(nat, nat, nat, nat),
    Renew(nat),
    StoreRenew(nat, int, nat, bool),
    // 4.6
    Begin(nat, nat, nat),
    SendCall(nat, nat, nat, nat),
    Perform(nat, nat, nat, PerformBranch),
    EndCall(nat, nat, nat, nat, CallRes),
    Query(nat, nat, nat),
    AnswerStatus(nat, nat, nat, StatusBranch),
    GotStatus(nat, nat, nat, StatusRes),
    QueryTimeout(nat, nat, nat),
    // 4.7
    Snapshot(nat, nat, nat),
    Ship(nat, nat),
    Compact(nat, nat),
    // 4.8
    Crash(nat),
    Restart(nat, int),
    LoseDisk(nat),
    Drop(Append),
    DropNet(Net),
    Skew(nat, int),
    DeployOther,
}

pub open spec fn next_step<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step) -> bool {
    match step {
        Step::Request(n, a, k, op, who, br) => request(c, s, s2, n, a, k, op, who, br),
        Step::Flush(n, parts) => flush(c, s, s2, n, parts),
        Step::StoreReceive(w, d) => store_receive(c, s, s2, w, d),
        Step::Sync(n, a) => sync(c, s, s2, n, a),
        Step::Acquire(n, a) => acquire(c, s, s2, n, a),
        Step::AcquireAll(n, g) => acquire_all(c, s, s2, n, g),
        Step::Recover(n, a, f) => recover(c, s, s2, n, a, f),
        Step::Tick => tick(c, s, s2),
        Step::StartFire(n, a, j, ap) => start_fire(c, s, s2, n, a, j, ap),
        Step::Unload(n, a, t) => unload(c, s, s2, n, a, t),
        Step::Load(n, a) => load_step(c, s, s2, n, a),
        Step::Deliver(n, a, m) => deliver(c, s, s2, n, a, m),
        Step::Receive(n, a, m) => receive(c, s, s2, n, a, m),
        Step::ReceiveReply(n, a, m, ok) => receive_reply(c, s, s2, n, a, m, ok),
        Step::EndUnknown(n, a, m) => end_unknown(c, s, s2, n, a, m),
        Step::ClaimResend(n, a) => claim_resend(c, s, s2, n, a),
        Step::GrantClaim(n, h, ck, a, sl) => grant_claim(c, s, s2, n, h, ck, a, sl),
        Step::GotClaim(n, a, res) => got_claim(c, s, s2, n, a, res),
        Step::AskCheck(n, h, ck, a, sl) => ask_check(c, s, s2, n, h, ck, a, sl),
        Step::AnswerCheck(n, a, ck) => answer_check(c, s, s2, n, a, ck),
        Step::SettleClaim(n, h, ck, b) => settle_claim(c, s, s2, n, h, ck, b),
        Step::Adopt(n, v) => adopt(c, s, s2, n, v),
        Step::Ack(n) => ack(c, s, s2, n),
        Step::BarrierScan(n, v, a, w, hs) => barrier_scan(c, s, s2, n, v, a, w, hs),
        Step::LapseScan(n, v, m) => lapse_scan(c, s, s2, n, v, m),
        Step::Barrier(n, v) => barrier(c, s, s2, n, v),
        Step::ReadDecide(n, a) => read_decide(c, s, s2, n, a),
        Step::ReadAnswer(n, a, w, l) => read_answer(c, s, s2, n, a, w, l),
        Step::Renew(n) => renew(c, s, s2, n),
        Step::StoreRenew(n, l, w, d) => store_renew(c, s, s2, n, l, w, d),
        Step::Begin(n, a, q) => begin(c, s, s2, n, a, q),
        Step::SendCall(n, a, q, j) => send_call(c, s, s2, n, a, q, j),
        Step::Perform(d, key, j, br) => perform(c, s, s2, d, key, j, br),
        Step::EndCall(n, a, q, j, res) => end_call(c, s, s2, n, a, q, j, res),
        Step::Query(n, a, q) => query(c, s, s2, n, a, q),
        Step::AnswerStatus(d, key, j0, br) => answer_status(c, s, s2, d, key, j0, br),
        Step::GotStatus(n, a, q, res) => got_status(c, s, s2, n, a, q, res),
        Step::QueryTimeout(n, a, q) => query_timeout(c, s, s2, n, a, q),
        Step::Snapshot(n, a, j) => snapshot(c, s, s2, n, a, j),
        Step::Ship(a, j) => ship(c, s, s2, a, j),
        Step::Compact(a, j) => compact(c, s, s2, a, j),
        Step::Crash(n) => crash(c, s, s2, n),
        Step::Restart(n, o) => restart(c, s, s2, n, o),
        Step::LoseDisk(n) => lose_disk(c, s, s2, n),
        Step::Drop(w) => drop_msg(c, s, s2, w),
        Step::DropNet(x) => drop_net(c, s, s2, x),
        Step::Skew(n, o) => skew(c, s, s2, n, o),
        Step::DeployOther => deploy_other(c, s, s2),
    }
}

pub open spec fn next<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    exists|step: Step| next_step(c, s, s2, step)
}


// =====================================================================================
// 5.1 The safety core, for every actor a, exactly as protocol section 5.1 states it
// =====================================================================================

pub open spec fn is_prefix(x: Seq<Rec>, y: Seq<Rec>) -> bool {
    x.len() <= y.len() && forall|i: int| 0 <= i < x.len() ==> x[i] == y[i]
}

/// SC-1(a): two different nodes that are both Recovering or Holder for a never have the same epoch for a.
pub open spec fn sc1a<A>(s: State<A>) -> bool {
    forall|a: nat, n: nat, m: nat|
        #![trigger s.nodes[n].acts[a], s.nodes[m].acts[a]]
        s.store.contains_key(a) && s.nodes.contains_key(n) && s.nodes.contains_key(m) && n != m
            && s.nodes[n].acts.contains_key(a) && s.nodes[m].acts.contains_key(a) && active(s.nodes[n].acts[a])
            && active(s.nodes[m].acts[a]) ==> s.nodes[n].acts[a].epoch != s.nodes[m].acts[a].epoch
}

/// SC-1(b): store.log[a][j].by = grantee[a][store.log[a][j].epoch]. A seal's epoch is granted to
/// no one (grantee none), so no record carries it.
pub open spec fn sc1b<A>(s: State<A>) -> bool {
    forall|a: nat, j: int|
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> {
            let r = #[trigger] s.store[a].log[j];
            s.store[a].grantee.contains_key(r.epoch) && s.store[a].grantee[r.epoch] == Some(r.by)
        }
}

/// SC-2: grantedAt[a][log[j].epoch] <= j, and every granted epoch e with grantedAt[a][e] <= j
/// has log[j].epoch >= e.
pub open spec fn sc2<A>(s: State<A>) -> bool {
    forall|a: nat, j: int|
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> {
            let st = s.store[a];
            let r = #[trigger] s.store[a].log[j];
            &&& st.granted_at.contains_key(r.epoch)
            &&& st.granted_at[r.epoch] <= j
            &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) && st.granted_at[e] <= j ==> r.epoch >= e
        }
}

/// SC-3: positions i < j of a's log with one key have log[j].at >= log[i].at + WINDOW; with
/// WINDOW none, no two positions share a key.
pub open spec fn sc3<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && s.store[a].log[i].key == s.store[a].log[j].key
            ==> match c.window {
            Some(w) => s.store[a].log[j].at >= s.store[a].log[i].at + w,
            None => false,
        }
}

/// SC-4: every Fire(i, _) at position j of a's log has i in fold(log[a][0..j)).live.
pub open spec fn sc4<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, j: int|
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && (#[trigger] s.store[a].log[j]).op is Fire
            ==> fold(c, s.store[a].log.subrange(0, j)).live.contains_key(s.store[a].log[j].op->Fire_0)
}

/// SC-5(a), state form: every accepted (actor, position, record) triple is still in place.
pub open spec fn sc5a<A>(s: State<A>) -> bool {
    forall|a: nat, p: nat, r: Rec|
        s.store.contains_key(a) && #[trigger] s.store[a].accepted.contains((p, r)) ==> p < s.store[a].log.len()
            && s.store[a].log[p as int] == r
}

/// SC-5(a), step form: each step's store.log[a] extends the previous step's, for every actor.
pub open spec fn sc5a_step<A>(s: State<A>, s2: State<A>) -> bool {
    &&& s2.store.dom() == s.store.dom()
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> is_prefix(s.store[a].log, s2.store[a].log)
}

/// op is the decision (applied when ok, refused otherwise) of a message with id `id`: so the
/// record carries that message's key digest(m), and the reply's decision is its decision.
pub open spec fn decides(op: Op, id: nat, ok: bool) -> bool {
    match op {
        Op::Apply(m2) => ok && m2.id == id,
        Op::Reject(m2) => !ok && m2.id == id,
        _ => false,
    }
}

/// What an answer claims about the logs: it names an accepted record (SC-5(b)). A receipt names
/// its key (and, as S-2(a), its fingerprint). A message reply names a decision of a message with
/// the reply's message id, so the record carries the reply's key, and the decision is the reply's.
pub open spec fn answer_true<A>(s: State<A>, x: Answer) -> bool {
    match x {
        Answer::Receipt(a, k, f, p) => s.store.contains_key(a) && p < s.store[a].log.len()
            && s.store[a].log[p as int].key == k && s.store[a].log[p as int].fp == f,
        Answer::MsgReply(a, m, ok, p) => s.store.contains_key(a) && p < s.store[a].log.len()
            && decides(s.store[a].log[p as int].op, m.id, ok),
        Answer::ClaimGranted(h, ck, p) => s.store.contains_key(h) && p < s.store[h].log.len()
            && s.store[h].log[p as int].op is Claim && s.store[h].log[p as int].op->Claim_0 == ck,
        Answer::Abandoned(a, ck, p) => s.store.contains_key(a) && p < s.store[a].log.len()
            && s.store[a].log[p as int].op == Op::Abandon(ck),
        // ghost answers SC-5(b) does not name (BR-1 states what they mean)
        Answer::ChangeAnswered(_, _) => true,
        Answer::Refused(_, _, _, _, _, _, _, _) => true,
    }
}

/// SC-5(b): every receipt, message reply, granted claim and abandoned answer names an accepted record.
pub open spec fn sc5b<A>(s: State<A>) -> bool {
    forall|x: Answer| #[trigger] s.answers.contains(x) ==> answer_true(s, x)
}

/// A message reply MsgReply(m, ok) is recorded, by some actor, at some position.
pub open spec fn msg_sent(ans: Set<Answer>, m: Message, ok: bool) -> bool {
    exists|a: nat, p: nat| #[trigger] ans.contains(Answer::MsgReply(a, m, ok, p))
}

/// A granted claim ClaimAns(ck, granted) is recorded, by some holder actor, at some position.
pub open spec fn granted_sent(ans: Set<Answer>, ck: Ck) -> bool {
    exists|h: nat, p: nat| #[trigger] ans.contains(Answer::ClaimGranted(h, ck, p))
}

/// An abandoned answer CheckAns(ck, abandoned) is recorded, by some actor, at some position.
pub open spec fn abandoned_sent(ans: Set<Answer>, ck: Ck) -> bool {
    exists|a: nat, p: nat| #[trigger] ans.contains(Answer::Abandoned(a, ck, p))
}

/// A wire reply that SC-5(b) names (a MsgReply, a ClaimAns(ck, granted), a CheckAns(ck,
/// abandoned)) is recorded in the ghost answers, with the position it names.
pub open spec fn reply_sent(ans: Set<Answer>, x: Net) -> bool {
    match x {
        Net::MsgReply(m, ok) => msg_sent(ans, m, ok),
        Net::ClaimAns(ck, r) => r is Granted ==> granted_sent(ans, ck),
        Net::CheckAns(ck, b) => !b ==> abandoned_sent(ans, ck),
        _ => true,
    }
}

/// Every such reply in the wire is recorded, so SC-5(b) over the answers covers every reply any
/// node sent (a reply the wire has lost stays recorded).
pub open spec fn net_ok<A>(s: State<A>) -> bool {
    forall|x: Net| #[trigger] s.net.contains(x) ==> reply_sent(s.answers, x)
}

/// SC-5(b) read on the wire itself: a MsgReply(m, res) names a decision, res, of a message with
/// m's id, so a record holding m's key; a ClaimAns(ck, granted) names the record Claim(ck, ..);
/// a CheckAns(ck, abandoned) names the record Abandon(ck); each in the log of some actor.
pub open spec fn msg_true<A>(s: State<A>, m: Message, ok: bool) -> bool {
    exists|a: nat, p: nat| #[trigger] answer_true(s, Answer::MsgReply(a, m, ok, p))
}

pub open spec fn granted_true<A>(s: State<A>, ck: Ck) -> bool {
    exists|h: nat, p: nat| #[trigger] answer_true(s, Answer::ClaimGranted(h, ck, p))
}

pub open spec fn abandoned_true<A>(s: State<A>, ck: Ck) -> bool {
    exists|a: nat, p: nat| #[trigger] answer_true(s, Answer::Abandoned(a, ck, p))
}

pub open spec fn reply_true<A>(s: State<A>, x: Net) -> bool {
    match x {
        Net::MsgReply(m, ok) => msg_true(s, m, ok),
        Net::ClaimAns(ck, r) => r is Granted ==> granted_true(s, ck),
        Net::CheckAns(ck, b) => !b ==> abandoned_true(s, ck),
        _ => true,
    }
}

pub open spec fn sc5b_wire<A>(s: State<A>) -> bool {
    forall|x: Net| #[trigger] s.net.contains(x) ==> reply_true(s, x)
}

/// SC-6: base <= snapPos <= len(log), base <= len(copy), copy is a prefix of log, and
/// snapState = fold(log[0..snapPos)).
pub open spec fn sc6_of<A>(c: Consts<A>, st: AStore<A>) -> bool {
    &&& st.base <= st.snap_pos
    &&& st.snap_pos <= st.log.len()
    &&& st.base <= st.copy.len()
    &&& is_prefix(st.copy, st.log)
    &&& st.snap_state == fold(c, st.log.subrange(0, st.snap_pos as int))
}

pub open spec fn sc6<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat| #[trigger] s.store.contains_key(a) ==> sc6_of(c, s.store[a])
}

pub open spec fn safety_core<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& sc1a(s)
    &&& sc1b(s)
    &&& sc2(s)
    &&& sc3(c, s)
    &&& sc4(c, s)
    &&& sc5a(s)
    &&& sc5b(s)
    &&& sc6(c, s)
}

// ---- From 5.2, what falls out of the invariant

/// S-1(a): every record is valid at the exact prefix it extends.
pub open spec fn s1a<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, j: int|
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> valid(
            c,
            fold(c, s.store[a].log.subrange(0, j)),
            #[trigger] s.store[a].log[j],
        )
}

/// S-2(a): for every Receipt(a, k, f, p), store.log[a][p].fp = f.
pub open spec fn s2a<A>(s: State<A>) -> bool {
    forall|a: nat, k: Key, f: Fp, p: nat|
        #[trigger] s.answers.contains(Answer::Receipt(a, k, f, p)) ==> s.store.contains_key(a) && p < s.store[a].log.len()
            && s.store[a].log[p as int].fp == f
}

/// A view or disk is confirmed: its snapshot state is fold(log[0..j0)) and its records are log from j0 on.
pub open spec fn view_ok<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>) -> bool {
    &&& v.j0 + v.recs.len() <= l.len()
    &&& v.st == fold(c, l.subrange(0, v.j0 as int))
    &&& v.recs == l.subrange(v.j0 as int, (v.j0 + v.recs.len()) as int)
}

/// S-3: every node's view and disk of every actor are confirmed.
pub open spec fn s3<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|n: nat, a: nat|
        #![trigger s.nodes[n].acts[a]]
        s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a) && s.store.contains_key(a) ==> view_ok(
            c,
            s.nodes[n].acts[a].view,
            s.store[a].log,
        ) && view_ok(c, s.nodes[n].acts[a].disk, s.store[a].log)
}

/// S-6, step form: every StoreReceive appends every part of its Append, or none of them.
pub open spec fn s6_step<A>(s: State<A>, s2: State<A>, w: Append) -> bool {
    ||| forall|b: nat| #[trigger] s.store.contains_key(b) ==> s2.store[b].log == s.store[b].log
    ||| forall|b: nat|
        #[trigger] s.store.contains_key(b) ==> s2.store[b].log == (if w.parts.contains_key(b) {
            s.store[b].log.push(w.parts[b].r)
        } else {
            s.store[b].log
        })
}

// =====================================================================================
// The inductive invariant: D64's, per actor, plus what batches, seals and compaction need
// =====================================================================================

/// 5.4 fact 5, per actor: the granted epochs are exactly 1 .. store.epoch, grantedAt <= len(log).
pub open spec fn grants_ok<A>(st: AStore<A>) -> bool {
    &&& forall|e: nat| #[trigger] st.grantee.contains_key(e) <==> 1 <= e && e <= st.epoch
    &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) <==> 1 <= e && e <= st.epoch
    &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) ==> st.granted_at[e] <= st.log.len()
}

/// The record at position j: well formed, S-1(a), SC-1(b), SC-2.
pub open spec fn rec_ok<A>(c: Consts<A>, st: AStore<A>, j: int) -> bool {
    let r = st.log[j];
    &&& wf(r)
    &&& valid(c, fold(c, st.log.subrange(0, j)), r)
    &&& st.grantee.contains_key(r.epoch) && st.grantee[r.epoch] == Some(r.by)
    &&& st.granted_at.contains_key(r.epoch) && st.granted_at[r.epoch] <= j
    &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) && st.granted_at[e] <= j ==> r.epoch >= e
}

/// One actor's store: grants, every record, SC-5(a) and SC-6.
pub open spec fn actor_ok<A>(c: Consts<A>, st: AStore<A>) -> bool {
    &&& grants_ok(st)
    &&& forall|j: int| 0 <= j < st.log.len() ==> #[trigger] rec_ok(c, st, j)
    &&& forall|p: nat, r: Rec| #[trigger] st.accepted.contains((p, r)) ==> p < st.log.len() && st.log[p as int] == r
    &&& sc6_of(c, st)
}

/// 5.4 fact 3, for a part (a, e, p, r) built by node n: in an outbox, in the wire or in flight.
pub open spec fn part_ok<A>(c: Consts<A>, s: State<A>, n: nat, q: Part) -> bool {
    let st = s.store[q.a];
    &&& s.store.contains_key(q.a)
    &&& wf(q.r)
    &&& q.r.epoch == q.e
    &&& q.r.by == n
    &&& st.grantee.contains_key(q.e) && st.grantee[q.e] == Some(n)
    &&& st.granted_at.contains_key(q.e) && st.granted_at[q.e] <= q.p
    &&& q.p <= st.log.len()
    &&& valid(c, fold(c, st.log.subrange(0, q.p as int)), q.r)
}

/// Node n's state x for actor a, with n up or not: what a crash leaves, 5.4 fact 4, the Holder
/// clauses, the in-flight clause, and S-3.
pub open spec fn act_ok_of<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, x: ActSt<A>, up: bool) -> bool {
    let st = s.store[a];
    &&& !up ==> x.role == Role::Follower && x.inflight is None
    &&& active(x) ==> st.grantee.contains_key(x.epoch) && st.grantee[x.epoch] == Some(n)
    &&& (x.role == Role::Holder && x.loaded) ==> st.granted_at.contains_key(x.epoch) && st.granted_at[x.epoch] <= vlen(x.view)
    &&& (x.role == Role::Holder && !x.loaded) ==> x.inflight is None
    &&& x.inflight is Some ==> {
            &&& active(x)
            &&& (x.inflight->0).0 == vlen(x.view)
            &&& part_ok(c, s, n, Part { a: a, e: x.epoch, p: (x.inflight->0).0, r: (x.inflight->0).1 })
        }
    &&& x.pend is Some ==> is_client_op((x.pend->0).op)
    &&& view_ok(c, x.view, st.log)
    &&& view_ok(c, x.disk, st.log)
}

pub open spec fn node_ok_of<A>(c: Consts<A>, s: State<A>, n: nat, nd: NodeSt<A>) -> bool {
    &&& nd.acts.dom() == c.actors
    &&& forall|a: nat| #[trigger] nd.acts.contains_key(a) ==> act_ok_of(c, s, n, a, nd.acts[a], nd.up)
    &&& forall|q: Part| #[trigger] nd.outbox.contains(q) ==> part_ok(c, s, n, q)
}

/// Every part of an Append is for its own actor and is 5.4 fact 3.
pub open spec fn append_ok<A>(c: Consts<A>, s: State<A>, w: Append) -> bool {
    forall|b: nat| #[trigger] w.parts.contains_key(b) ==> w.parts[b].a == b && part_ok(c, s, w.n, w.parts[b])
}

pub open spec fn inv<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& s.store.dom() == c.actors
    &&& s.nodes.dom() == c.nodes
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> actor_ok(c, s.store[a])
    &&& forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> node_ok_of(c, s, n, s.nodes[n])
    &&& forall|w: Append| #[trigger] s.wire.contains(w) ==> append_ok(c, s, w)
    &&& sc5b(s)
    &&& net_ok(s)
}

// =====================================================================================
// Lemmas about fold, views and prefixes
// =====================================================================================

/// Folding l is folding its first j records and then the rest.
pub proof fn lemma_fold_split<A>(c: Consts<A>, st: Folded<A>, i0: nat, l: Seq<Rec>, j: int)
    requires
        0 <= j <= l.len(),
    ensures
        fold_from(c, st, i0, l) == fold_from(
            c,
            fold_from(c, st, i0, l.subrange(0, j)),
            (i0 + j) as nat,
            l.subrange(j, l.len() as int),
        ),
    decreases l.len(),
{
    if j == l.len() {
        assert(l.subrange(0, j) =~= l);
        assert(l.subrange(j, l.len() as int) =~= Seq::<Rec>::empty());
    } else {
        let l0 = l.drop_last();
        lemma_fold_split(c, st, i0, l0, j);
        assert(l0.subrange(0, j) =~= l.subrange(0, j));
        let t = l.subrange(j, l.len() as int);
        assert(t.drop_last() =~= l0.subrange(j, l0.len() as int));
        assert(t.last() == l.last());
    }
}

/// A confirmed view folds to the state of the log's prefix of its length.
pub proof fn lemma_view<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>)
    requires
        view_ok(c, v, l),
    ensures
        vfold(c, v) == fold(c, l.subrange(0, vlen(v) as int)),
        vlen(v) <= l.len(),
{
    let m = l.subrange(0, vlen(v) as int);
    lemma_fold_split(c, empty_fold(c), 0, m, v.j0 as int);
    assert(m.subrange(0, v.j0 as int) =~= l.subrange(0, v.j0 as int));
    assert(m.subrange(v.j0 as int, m.len() as int) =~= v.recs);
}

/// A confirmed view cut at position j (j0 <= j <= its length) is confirmed, and folds to log[0..j).
pub proof fn lemma_view_cut<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>, j: nat)
    requires
        view_ok(c, v, l),
        v.j0 <= j <= vlen(v),
    ensures
        fold_from(c, v.st, v.j0, v.recs.subrange(0, j - v.j0)) == fold(c, l.subrange(0, j as int)),
{
    let v2 = View { recs: v.recs.subrange(0, j - v.j0), ..v };
    assert(v2.recs =~= l.subrange(v.j0 as int, (v.j0 + v2.recs.len()) as int));
    lemma_view(c, v2, l);
}

/// A confirmed view stays confirmed when the log grows.
pub proof fn lemma_view_grow<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>, l2: Seq<Rec>)
    requires
        view_ok(c, v, l),
        is_prefix(l, l2),
    ensures
        view_ok(c, v, l2),
{
    assert(l2.subrange(0, v.j0 as int) =~= l.subrange(0, v.j0 as int));
    assert(l2.subrange(v.j0 as int, (v.j0 + v.recs.len()) as int) =~= l.subrange(
        v.j0 as int,
        (v.j0 + v.recs.len()) as int,
    ));
}

/// A view that ends at the log's end, with the record appended to both.
pub proof fn lemma_view_push<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>, r: Rec)
    requires
        view_ok(c, v, l),
        vlen(v) == l.len(),
    ensures
        view_ok(c, push_view(v, r), l.push(r)),
{
    let l2 = l.push(r);
    assert(l2.subrange(0, v.j0 as int) =~= l.subrange(0, v.j0 as int));
    assert(v.recs.push(r) =~= l2.subrange(v.j0 as int, (v.j0 + v.recs.len() + 1) as int));
}

/// The empty view is confirmed.
pub proof fn lemma_empty_view<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        view_ok(c, empty_view(c), l),
{
    assert(l.subrange(0, 0) =~= Seq::<Rec>::empty());
    assert(empty_view(c).recs =~= l.subrange(0, 0));
}

/// load(a) is confirmed and as long as the log (from SC-6).
pub proof fn lemma_load<A>(c: Consts<A>, st: AStore<A>)
    requires
        sc6_of(c, st),
    ensures
        view_ok(c, load_of(st), st.log),
        vlen(load_of(st)) == st.log.len(),
{
}

pub proof fn lemma_prefix_refl(l: Seq<Rec>)
    ensures
        is_prefix(l, l),
{
}

/// a is live in fold(l), read off l directly.
pub open spec fn live_at(l: Seq<Rec>, j: nat) -> bool {
    &&& j < l.len()
    &&& arms(l[j as int].op) is Some
    &&& forall|q: int| j < q < l.len() ==> !disarms((#[trigger] l[q]).op, j)
}

pub open spec fn seen_ok(l: Seq<Rec>, k: Key, e: Entry) -> bool {
    &&& e.0 < l.len()
    &&& l[e.0 as int].key == k
    &&& l[e.0 as int].fp == e.1
    &&& l[e.0 as int].at == e.2
    &&& e.3 == decision_of(l[e.0 as int].op)
}

/// fold's dedup index, read off l directly.
pub proof fn lemma_fold_seen<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|k: Key| #[trigger] fold(c, l).seen.contains_key(k) ==> seen_ok(l, k, fold(c, l).seen[k]),
        forall|i: int| 0 <= i < l.len() ==> #[trigger] fold(c, l).seen.contains_key(l[i].key),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        let r = l.last();
        lemma_fold_seen(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, r));
        assert forall|q: int| 0 <= q < l0.len() implies #[trigger] l0[q] == l[q] by {}
        assert(l[i as int] == r);
        assert forall|k: Key| #[trigger] f.seen.contains_key(k) implies seen_ok(l, k, f.seen[k]) by {
            if f0.seen.contains_key(k) && f.seen[k] == f0.seen[k] {
                assert(seen_ok(l0, k, f0.seen[k]));
            }
        }
        assert forall|q: int| 0 <= q < l.len() implies #[trigger] f.seen.contains_key(l[q].key) by {
            if q < i {
                assert(l0[q] == l[q]);
                assert(f0.seen.contains_key(l0[q].key));
            }
        }
    }
}

/// fold's live armings, read off l directly.
pub proof fn lemma_fold_live<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|j: nat| #[trigger] fold(c, l).live.contains_key(j) <==> live_at(l, j),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        let r = l.last();
        lemma_fold_live(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, r));
        assert forall|q: int| 0 <= q < l0.len() implies #[trigger] l0[q] == l[q] by {}
        assert(l[i as int] == r);
        assert forall|j: nat| #[trigger] f.live.contains_key(j) implies live_at(l, j) by {
            if arms(r.op) is Some && j == i {
            } else {
                assert(f0.live.contains_key(j));
                assert(live_at(l0, j));
                assert(!disarms(r.op, j));
                assert forall|x: int| j < x < l.len() implies !disarms((#[trigger] l[x]).op, j) by {
                    if x < i {
                        assert(l0[x] == l[x]);
                    }
                }
            }
        }
        assert forall|j: nat| live_at(l, j) implies #[trigger] f.live.contains_key(j) by {
            if j < i {
                assert forall|x: int| j < x < l0.len() implies !disarms((#[trigger] l0[x]).op, j) by {
                    assert(l[x] == l0[x]);
                }
                assert(live_at(l0, j));
                assert(f0.live.contains_key(j));
                assert(!disarms(l[i as int].op, j));
            }
        }
    }
}

pub proof fn lemma_fold<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|k: Key| #[trigger] fold(c, l).seen.contains_key(k) ==> seen_ok(l, k, fold(c, l).seen[k]),
        forall|i: int| 0 <= i < l.len() ==> #[trigger] fold(c, l).seen.contains_key(l[i].key),
        forall|j: nat| #[trigger] fold(c, l).live.contains_key(j) <==> live_at(l, j),
{
    lemma_fold_seen(c, l);
    lemma_fold_live(c, l);
}

/// Every record of l is valid at the prefix it extends, and well formed.
pub open spec fn log_valid<A>(c: Consts<A>, l: Seq<Rec>) -> bool {
    &&& forall|j: int| 0 <= j < l.len() ==> valid(c, fold(c, l.subrange(0, j)), #[trigger] l[j])
    &&& forall|j: int| 0 <= j < l.len() ==> wf(#[trigger] l[j])
}

pub proof fn lemma_log_valid_prefix<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        l.len() > 0,
        log_valid(c, l),
    ensures
        log_valid(c, l.drop_last()),
{
    let l0 = l.drop_last();
    assert forall|j: int| 0 <= j < l0.len() implies valid(c, fold(c, l0.subrange(0, j)), #[trigger] l0[j]) by {
        assert(l0.subrange(0, j) =~= l.subrange(0, j));
        assert(l0[j] == l[j]);
        assert(valid(c, fold(c, l.subrange(0, j)), l[j]));
    }
    assert forall|j: int| 0 <= j < l0.len() implies wf(#[trigger] l0[j]) by {
        assert(l0[j] == l[j]);
    }
}

/// A fire key belongs to a Fire of that arming.
pub proof fn lemma_fire_key(r: Rec, j: nat)
    requires
        wf(r),
        r.key == Key::Fire(j),
    ensures
        r.op is Fire,
        r.op->Fire_0 == j,
{
    match r.op {
        Op::Fire(i, _) => {},
        Op::Apply(m) => {},
        Op::Reject(m) => {},
        Op::Outcome(m, _) => {},
        Op::Abandon(ck) => {},
        Op::Begin(q, x) => {},
        Op::End(q, x, _) => {},
        Op::Settle(q) => {},
        Op::Claim(ck, _, _) => {},
        Op::Bind(ck) => {},
        Op::Release(ck) => {},
        _ => {},
    }
}

/// No arming fires twice in a valid log: each fire consumes its arming, and only the record at
/// the arming's own position can arm it.
pub proof fn lemma_two_fires<A>(c: Consts<A>, l: Seq<Rec>, i1: int, i2: int)
    requires
        log_valid(c, l),
        0 <= i1 < i2 < l.len(),
        l[i1].op is Fire,
        l[i2].op is Fire,
        l[i1].op->Fire_0 == l[i2].op->Fire_0,
    ensures
        false,
{
    let jj = l[i1].op->Fire_0;
    let p1 = l.subrange(0, i1);
    let p2 = l.subrange(0, i2);
    assert(valid(c, fold(c, p1), l[i1]));
    assert(valid(c, fold(c, p2), l[i2]));
    lemma_fold(c, p1);
    lemma_fold(c, p2);
    assert(live_at(p1, jj));
    assert(live_at(p2, jj));
    assert(p2[i1] == l[i1]);
    assert(disarms(p2[i1].op, jj));
}

/// The index's entry for k holds an at no smaller than any record with key k.
pub open spec fn seen_max<A>(c: Consts<A>, l: Seq<Rec>) -> bool {
    forall|k: Key, i: int|
        #![trigger fold(c, l).seen.contains_key(k), l[i]]
        fold(c, l).seen.contains_key(k) && 0 <= i < l.len() && l[i].key == k ==> l[i].at <= fold(c, l).seen[k].2
}

/// One case of the step of lemma_seen_max: the last record keeps an unexpired key, so it is a
/// fire whose key an earlier fire of the same arming used, which lemma_two_fires rules out.
#[verifier::spinoff_prover]
pub proof fn lemma_seen_max_kept<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        log_valid(c, l),
        l.len() > 0,
        unexpired(c, fold(c, l.drop_last()), l.last().key, l.last().at),
    ensures
        false,
{
    let l0 = l.drop_last();
    let n1 = (l.len() - 1) as nat;
    let r = l.last();
    let f0 = fold(c, l0);
    lemma_fold_seen(c, l0);
    assert(l.subrange(0, n1 as int) =~= l0);
    assert(valid(c, fold(c, l.subrange(0, n1 as int)), l[n1 as int]));
    assert(wf(l[n1 as int]));
    assert(r.op is Fire);
    let e = f0.seen[r.key];
    assert(seen_ok(l0, r.key, e));
    let i0 = e.0 as int;
    assert(l[i0] == l0[i0]);
    assert(wf(l[i0]));
    lemma_fire_key(r, r.op->Fire_0);
    lemma_fire_key(l[i0], r.op->Fire_0);
    lemma_two_fires(c, l, i0, n1 as int);
}

/// The step of lemma_seen_max, from l.drop_last() to l, when the last record enters its key.
#[verifier::spinoff_prover]
pub proof fn lemma_seen_max_step<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        l.len() > 0,
        seen_max(c, l.drop_last()),
        !unexpired(c, fold(c, l.drop_last()), l.last().key, l.last().at),
    ensures
        seen_max(c, l),
{
    let l0 = l.drop_last();
    let n1 = (l.len() - 1) as nat;
    let r = l.last();
    lemma_fold_seen(c, l0);
    let f0 = fold(c, l0);
    let f = fold(c, l);
    assert(f == apply(c, f0, n1, r));
    assert(f.seen == f0.seen.insert(r.key, (n1, r.fp, r.at, decision_of(r.op))));
    assert forall|k: Key, i: int|
        #![trigger f.seen.contains_key(k), l[i]]
        f.seen.contains_key(k) && 0 <= i < l.len() && l[i].key == k implies l[i].at <= f.seen[k].2 by {
        if i < n1 {
            assert(l0[i] == l[i]);
            assert(f0.seen.contains_key(l0[i].key));
            assert(l0[i].at <= f0.seen[k].2);
        }
    }
}

/// In a valid log every record with key k has at at most the at the index holds for k.
pub proof fn lemma_seen_max<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        log_valid(c, l),
    ensures
        seen_max(c, l),
    decreases l.len(),
{
    if l.len() > 0 {
        lemma_log_valid_prefix(c, l);
        lemma_seen_max(c, l.drop_last());
        if unexpired(c, fold(c, l.drop_last()), l.last().key, l.last().at) {
            lemma_seen_max_kept(c, l);
        }
        lemma_seen_max_step(c, l);
    }
}

/// SC-3 for one valid log.
pub proof fn lemma_sc3_log<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        log_valid(c, l),
    ensures
        forall|i: int, j: int|
            #![trigger l[i], l[j]]
            0 <= i < j < l.len() && l[i].key == l[j].key ==> match c.window {
                Some(w) => l[j].at >= l[i].at + w,
                None => false,
            },
{
    assert forall|i: int, j: int|
        #![trigger l[i], l[j]]
        0 <= i < j < l.len() && l[i].key == l[j].key implies match c.window {
            Some(w) => l[j].at >= l[i].at + w,
            None => false,
        } by {
        let pj = l.subrange(0, j);
        assert(valid(c, fold(c, pj), l[j]));
        assert(wf(l[i]) && wf(l[j]));
        if l[j].op is Fire {
            lemma_fire_key(l[j], l[j].op->Fire_0);
            lemma_fire_key(l[i], l[j].op->Fire_0);
            lemma_two_fires(c, l, i, j);
        } else {
            lemma_fold(c, pj);
            assert(pj[i] == l[i]);
            assert(fold(c, pj).seen.contains_key(pj[i].key));
            let lp = pj;
            assert(log_valid(c, lp)) by {
                assert forall|x: int| 0 <= x < lp.len() implies valid(c, fold(c, lp.subrange(0, x)), #[trigger] lp[x]) by {
                    assert(lp.subrange(0, x) =~= l.subrange(0, x));
                    assert(lp[x] == l[x]);
                    assert(valid(c, fold(c, l.subrange(0, x)), l[x]));
                }
                assert forall|x: int| 0 <= x < lp.len() implies wf(#[trigger] lp[x]) by {
                    assert(lp[x] == l[x]);
                }
            }
            lemma_seen_max(c, pj);
            assert(seen_max(c, pj));
            assert(pj[i].at <= fold(c, pj).seen[l[j].key].2);
        }
    }
}

// =====================================================================================
// The invariant implies the safety core
// =====================================================================================

pub proof fn lemma_actor_log_valid<A>(c: Consts<A>, st: AStore<A>)
    requires
        actor_ok(c, st),
    ensures
        log_valid(c, st.log),
{
    assert forall|j: int| 0 <= j < st.log.len() implies valid(c, fold(c, st.log.subrange(0, j)), #[trigger] st.log[j]) by {
        assert(rec_ok(c, st, j));
    }
    assert forall|j: int| 0 <= j < st.log.len() implies wf(#[trigger] st.log[j]) by {
        assert(rec_ok(c, st, j));
    }
}

/// inv implies SC-1 to SC-6, exactly as protocol section 5.1 states them, for every actor.
pub proof fn theorem_core<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        safety_core(c, s),
{
    assert forall|a: nat, n: nat, m: nat|
        #![trigger s.nodes[n].acts[a], s.nodes[m].acts[a]]
        s.store.contains_key(a) && s.nodes.contains_key(n) && s.nodes.contains_key(m) && n != m
            && s.nodes[n].acts.contains_key(a) && s.nodes[m].acts.contains_key(a) && active(s.nodes[n].acts[a])
            && active(s.nodes[m].acts[a]) implies s.nodes[n].acts[a].epoch != s.nodes[m].acts[a].epoch by {
        assert(node_ok_of(c, s, n, s.nodes[n]));
        assert(node_ok_of(c, s, m, s.nodes[m]));
        assert(act_ok_of(c, s, n, a, s.nodes[n].acts[a], s.nodes[n].up));
        assert(act_ok_of(c, s, m, a, s.nodes[m].acts[a], s.nodes[m].up));
    }
    assert forall|a: nat, j: int| s.store.contains_key(a) && 0 <= j < s.store[a].log.len() implies {
        let r = #[trigger] s.store[a].log[j];
        s.store[a].grantee.contains_key(r.epoch) && s.store[a].grantee[r.epoch] == Some(r.by)
    } by {
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], j));
    }
    assert forall|a: nat, j: int| s.store.contains_key(a) && 0 <= j < s.store[a].log.len() implies {
        let st = s.store[a];
        let r = #[trigger] s.store[a].log[j];
        &&& st.granted_at.contains_key(r.epoch)
        &&& st.granted_at[r.epoch] <= j
        &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) && st.granted_at[e] <= j ==> r.epoch >= e
    } by {
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], j));
    }
    assert forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && s.store[a].log[i].key == s.store[a].log[j].key
            implies match c.window {
            Some(w) => s.store[a].log[j].at >= s.store[a].log[i].at + w,
            None => false,
        } by {
        assert(actor_ok(c, s.store[a]));
        lemma_actor_log_valid(c, s.store[a]);
        lemma_sc3_log(c, s.store[a].log);
    }
    assert forall|a: nat, j: int|
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && (#[trigger] s.store[a].log[j]).op is Fire implies fold(
            c,
            s.store[a].log.subrange(0, j),
        ).live.contains_key(s.store[a].log[j].op->Fire_0) by {
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], j));
    }
    assert forall|a: nat, p: nat, r: Rec|
        s.store.contains_key(a) && #[trigger] s.store[a].accepted.contains((p, r)) implies p < s.store[a].log.len()
            && s.store[a].log[p as int] == r by {
        assert(actor_ok(c, s.store[a]));
    }
    assert forall|a: nat| #[trigger] s.store.contains_key(a) implies sc6_of(c, s.store[a]) by {
        assert(actor_ok(c, s.store[a]));
    }
}

/// inv also gives S-1(a), S-2(a) and S-3.
pub proof fn theorem_other<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        s1a(c, s),
        s2a(s),
        s3(c, s),
{
    assert forall|a: nat, k: Key, f: Fp, p: nat| #[trigger] s.answers.contains(Answer::Receipt(a, k, f, p)) implies s.store.contains_key(a)
        && p < s.store[a].log.len() && s.store[a].log[p as int].fp == f by {
        assert(answer_true(s, Answer::Receipt(a, k, f, p)));
    }
    assert forall|a: nat, j: int| s.store.contains_key(a) && 0 <= j < s.store[a].log.len() implies valid(
        c,
        fold(c, s.store[a].log.subrange(0, j)),
        #[trigger] s.store[a].log[j],
    ) by {
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], j));
    }
    assert forall|n: nat, a: nat|
        #![trigger s.nodes[n].acts[a]]
        s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a) && s.store.contains_key(a) implies view_ok(
            c,
            s.nodes[n].acts[a].view,
            s.store[a].log,
        ) && view_ok(c, s.nodes[n].acts[a].disk, s.store[a].log) by {
        assert(node_ok_of(c, s, n, s.nodes[n]));
        assert(act_ok_of(c, s, n, a, s.nodes[n].acts[a], s.nodes[n].up));
    }
}

// =====================================================================================
// init implies inv
// =====================================================================================

pub proof fn theorem_init<A>(c: Consts<A>, s: State<A>)
    requires
        init(c, s),
    ensures
        inv(c, s),
{
    assert forall|a: nat| #[trigger] s.store.contains_key(a) implies actor_ok(c, s.store[a]) by {
        let st = s.store[a];
        assert(st == init_store(c));
        assert(st.log.subrange(0, 0) =~= Seq::<Rec>::empty());
    }
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies node_ok_of(c, s, n, s.nodes[n]) by {
        let nd = s.nodes[n];
        assert forall|a: nat| #[trigger] nd.acts.contains_key(a) implies act_ok_of(c, s, n, a, nd.acts[a], nd.up) by {
            assert(s.store.contains_key(a));
            lemma_empty_view(c, s.store[a].log);
        }
    }
}


/// SC-5(b) on the wire: inv gives that every MsgReply, granted ClaimAns and abandoned CheckAns in
/// the wire names an accepted record, from the answer recorded when it was sent.
pub proof fn theorem_wire_replies<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        sc5b_wire(s),
{
    assert forall|x: Net| #[trigger] s.net.contains(x) implies reply_true(s, x) by {
        assert(reply_sent(s.answers, x));
        match x {
            Net::MsgReply(m, ok) => {
                let (a, p) = choose|a: nat, p: nat| #[trigger] s.answers.contains(Answer::MsgReply(a, m, ok, p));
                assert(answer_true(s, Answer::MsgReply(a, m, ok, p)));
            },
            Net::ClaimAns(ck, r) => {
                if r is Granted {
                    let (h, p) = choose|h: nat, p: nat| #[trigger] s.answers.contains(Answer::ClaimGranted(h, ck, p));
                    assert(answer_true(s, Answer::ClaimGranted(h, ck, p)));
                }
            },
            Net::CheckAns(ck, b) => {
                if !b {
                    let (a, p) = choose|a: nat, p: nat| #[trigger] s.answers.contains(Answer::Abandoned(a, ck, p));
                    assert(answer_true(s, Answer::Abandoned(a, ck, p)));
                }
            },
            _ => {},
        }
    }
}

// =====================================================================================
// More lemmas about fold and keys, for the steps of 4.3 to 4.6
// =====================================================================================

/// fold adds ck to abandoned only at a record Abandon(ck).
pub proof fn lemma_fold_abandoned<A>(c: Consts<A>, l: Seq<Rec>, ck: Ck)
    requires
        fold(c, l).abandoned.contains(ck),
    ensures
        exists|i: int| 0 <= i < l.len() && (#[trigger] l[i]).op == Op::Abandon(ck),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let f0 = fold(c, l0);
        let i = (l.len() - 1) as int;
        assert(fold(c, l) == apply(c, f0, i as nat, l.last()));
        if l.last().op == Op::Abandon(ck) {
            assert(l[i] == l.last());
        } else {
            assert(f0.abandoned.contains(ck));
            lemma_fold_abandoned(c, l0, ck);
            let i0 = choose|i0: int| 0 <= i0 < l0.len() && (#[trigger] l0[i0]).op == Op::Abandon(ck);
            assert(l[i0] == l0[i0]);
        }
    }
}

/// A decision's key belongs to a decision of a message with that id.
pub proof fn lemma_decision_key(r: Rec, id: nat)
    requires
        wf(r),
        r.key == Key::Kernel(Digest::Decision(id)),
    ensures
        (r.op is Apply && r.op->Apply_0.id == id) || (r.op is Reject && r.op->Reject_0.id == id),
{
    match r.op {
        Op::Fire(i, _) => {},
        Op::Apply(m) => {},
        Op::Reject(m) => {},
        Op::Outcome(m, _) => {},
        Op::Abandon(ck) => {},
        Op::Begin(q, x) => {},
        Op::End(q, x, _) => {},
        Op::Settle(q) => {},
        Op::Claim(ck, _, _) => {},
        Op::Bind(ck) => {},
        Op::Release(ck) => {},
        _ => {},
    }
}

/// A claim key belongs to the Claim record of that claim.
pub proof fn lemma_claim_key(r: Rec, ck: Ck)
    requires
        wf(r),
        r.key == Key::Claim(ck),
    ensures
        r.op is Claim && r.op->Claim_0 == ck,
{
    match r.op {
        Op::Fire(i, _) => {},
        Op::Apply(m) => {},
        Op::Reject(m) => {},
        Op::Outcome(m, _) => {},
        Op::Abandon(k) => {},
        Op::Begin(q, x) => {},
        Op::End(q, x, _) => {},
        Op::Settle(q) => {},
        Op::Claim(k, _, _) => {},
        Op::Bind(k) => {},
        Op::Release(k) => {},
        _ => {},
    }
}

/// An abandon key belongs to the Abandon record of that claim.
pub proof fn lemma_abandon_key(r: Rec, ck: Ck)
    requires
        wf(r),
        r.key == Key::Kernel(Digest::Abandon(ck)),
    ensures
        r.op == Op::Abandon(ck),
{
    match r.op {
        Op::Fire(i, _) => {},
        Op::Apply(m) => {},
        Op::Reject(m) => {},
        Op::Outcome(m, _) => {},
        Op::Abandon(k) => {},
        Op::Begin(q, x) => {},
        Op::End(q, x, _) => {},
        Op::Settle(q) => {},
        Op::Claim(k, _, _) => {},
        Op::Bind(k) => {},
        Op::Release(k) => {},
        _ => {},
    }
}

/// The steps' check is valid, the property side's definition.
pub proof fn lemma_check_valid<A>(c: Consts<A>, st: Folded<A>, r: Rec)
    ensures
        g_check(c, st, r) == valid(c, st, r),
{
}

// =====================================================================================
// Frame lemmas
// =====================================================================================

/// Every predicate of inv reads the state only through the store, except where it names nodes,
/// wire, net or answers.
pub proof fn lemma_same_store<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        s2.store == s.store,
    ensures
        forall|n: nat, q: Part| #[trigger] part_ok(c, s2, n, q) == part_ok(c, s, n, q),
        forall|n: nat, a: nat, x: ActSt<A>, up: bool| #[trigger] act_ok_of(c, s2, n, a, x, up) == act_ok_of(c, s, n, a, x, up),
        forall|w: Append| #[trigger] append_ok(c, s2, w) == append_ok(c, s, w),
        forall|x: Answer| #[trigger] answer_true(s2, x) == answer_true(s, x),
{
    assert forall|n: nat, q: Part| #[trigger] part_ok(c, s2, n, q) == part_ok(c, s, n, q) by {}
    assert forall|n: nat, a: nat, x: ActSt<A>, up: bool| #[trigger] act_ok_of(c, s2, n, a, x, up) == act_ok_of(c, s, n, a, x, up) by {
        if x.inflight is Some {
            assert(part_ok(c, s2, n, Part { a: a, e: x.epoch, p: (x.inflight->0).0, r: (x.inflight->0).1 }) == part_ok(
                c,
                s,
                n,
                Part { a: a, e: x.epoch, p: (x.inflight->0).0, r: (x.inflight->0).1 },
            ));
        }
    }
    assert forall|w: Append| #[trigger] append_ok(c, s2, w) == append_ok(c, s, w) by {
        assert forall|b: nat| #[trigger] w.parts.contains_key(b) implies part_ok(c, s2, w.n, w.parts[b]) == part_ok(c, s, w.n, w.parts[b]) by {}
    }
}

pub proof fn lemma_node_same_store<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, nd: NodeSt<A>)
    requires
        s2.store == s.store,
        node_ok_of(c, s, n, nd),
    ensures
        node_ok_of(c, s2, n, nd),
{
    lemma_same_store(c, s, s2);
    assert forall|a: nat| #[trigger] nd.acts.contains_key(a) implies act_ok_of(c, s2, n, a, nd.acts[a], nd.up) by {
        assert(act_ok_of(c, s, n, a, nd.acts[a], nd.up));
    }
    assert forall|q: Part| #[trigger] nd.outbox.contains(q) implies part_ok(c, s2, n, q) by {
        assert(part_ok(c, s, n, q));
    }
}

/// node_ok_of reads a node's acts, outbox and up flag only, so node memory may change freely.
pub proof fn lemma_node_mem<A>(c: Consts<A>, s: State<A>, n: nat, nd: NodeSt<A>, nd2: NodeSt<A>)
    requires
        node_ok_of(c, s, n, nd),
        nd2.acts == nd.acts,
        nd2.outbox == nd.outbox,
        nd2.up == nd.up,
    ensures
        node_ok_of(c, s, n, nd2),
{
    assert forall|a: nat| #[trigger] nd2.acts.contains_key(a) implies act_ok_of(c, s, n, a, nd2.acts[a], nd2.up) by {
        assert(act_ok_of(c, s, n, a, nd.acts[a], nd.up));
    }
    assert forall|q: Part| #[trigger] nd2.outbox.contains(q) implies part_ok(c, s, n, q) by {
        assert(part_ok(c, s, n, q));
    }
}

/// A recorded reply stays recorded when the answers grow.
pub proof fn lemma_reply_sent_mono(ans: Set<Answer>, ans2: Set<Answer>, x: Net)
    requires
        ans.subset_of(ans2),
        reply_sent(ans, x),
    ensures
        reply_sent(ans2, x),
{
    match x {
        Net::MsgReply(m, ok) => {
            let (a, p) = choose|a: nat, p: nat| #[trigger] ans.contains(Answer::MsgReply(a, m, ok, p));
            assert(ans2.contains(Answer::MsgReply(a, m, ok, p)));
        },
        Net::ClaimAns(ck, r) => {
            if r is Granted {
                let (h, p) = choose|h: nat, p: nat| #[trigger] ans.contains(Answer::ClaimGranted(h, ck, p));
                assert(ans2.contains(Answer::ClaimGranted(h, ck, p)));
            }
        },
        Net::CheckAns(ck, b) => {
            if !b {
                let (a, p) = choose|a: nat, p: nat| #[trigger] ans.contains(Answer::Abandoned(a, ck, p));
                assert(ans2.contains(Answer::Abandoned(a, ck, p)));
            }
        },
        _ => {},
    }
}

/// The general frame: the store is unchanged, the wire's Appends only shrink, every node keeps its
/// acts, outbox and up flag, every new answer is true, and every new wire reply is recorded. Every
/// other field (node memory, lease records, destinations, time, ver2, the seal flags) may change.
pub proof fn lemma_frame<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        s2.store == s.store,
        s2.wire.subset_of(s.wire),
        s2.nodes.dom() == s.nodes.dom(),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> s2.nodes[n].acts == s.nodes[n].acts && s2.nodes[n].outbox
            == s.nodes[n].outbox && s2.nodes[n].up == s.nodes[n].up,
        s.answers.subset_of(s2.answers),
        forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) ==> answer_true(s, x),
        forall|x: Net| #[trigger] s2.net.contains(x) && !s.net.contains(x) ==> reply_sent(s2.answers, x),
    ensures
        inv(c, s2),
{
    lemma_same_store(c, s, s2);
    assert forall|m: nat| #[trigger] s2.nodes.contains_key(m) implies node_ok_of(c, s2, m, s2.nodes[m]) by {
        assert(node_ok_of(c, s, m, s.nodes[m]));
        lemma_node_mem(c, s, m, s.nodes[m], s2.nodes[m]);
        lemma_node_same_store(c, s, s2, m, s2.nodes[m]);
    }
    assert forall|w2: Append| #[trigger] s2.wire.contains(w2) implies append_ok(c, s2, w2) by {
        assert(append_ok(c, s, w2));
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) implies answer_true(s2, x) by {
        assert(answer_true(s, x));
    }
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies reply_sent(s2.answers, x) by {
        if s.net.contains(x) {
            lemma_reply_sent_mono(s.answers, s2.answers, x);
        }
    }
}

/// A step that changes only node n keeps inv if n's new state is ok.
pub proof fn lemma_set_node<A>(c: Consts<A>, s: State<A>, n: nat, nd2: NodeSt<A>)
    requires
        inv(c, s),
        s.nodes.contains_key(n),
        node_ok_of(c, s, n, nd2),
    ensures
        inv(c, with_node(s, n, nd2)),
{
    let s2 = with_node(s, n, nd2);
    lemma_same_store(c, s, s2);
    assert(s2.nodes.dom() =~= c.nodes);
    assert forall|m: nat| #[trigger] s2.nodes.contains_key(m) implies node_ok_of(c, s2, m, s2.nodes[m]) by {
        if m == n {
            lemma_node_same_store(c, s, s2, n, nd2);
        } else {
            assert(node_ok_of(c, s, m, s.nodes[m]));
            lemma_node_same_store(c, s, s2, m, s.nodes[m]);
        }
    }
    assert forall|w: Append| #[trigger] s2.wire.contains(w) implies append_ok(c, s2, w) by {
        assert(append_ok(c, s, w));
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) implies answer_true(s2, x) by {
        assert(answer_true(s, x));
    }
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies reply_sent(s2.answers, x) by {
        assert(reply_sent(s.answers, x));
    }
}

/// A step that changes only node n's state for actor a.
pub proof fn lemma_set_act<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        inv(c, s),
        has_act(s, n, a),
        act_ok_of(c, s, n, a, y, s.nodes[n].up),
    ensures
        inv(c, with_act(s, n, a, y)),
{
    let nd = s.nodes[n];
    let nd2 = NodeSt { acts: nd.acts.insert(a, y), ..nd };
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        if b != a {
            assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
        }
    }
    lemma_set_node(c, s, n, nd2);
}

pub proof fn lemma_add_answer<A>(c: Consts<A>, s: State<A>, o: Option<Answer>)
    requires
        inv(c, s),
        o is Some ==> answer_true(s, o->0),
    ensures
        inv(c, with_answer(s, o)),
{
    if o is Some {
        let s2 = with_answer(s, o);
        assert(s2.nodes.dom() == s.nodes.dom());
        lemma_frame(c, s, s2);
    }
}

pub proof fn lemma_add_net<A>(c: Consts<A>, s: State<A>, x: Net)
    requires
        inv(c, s),
        reply_sent(s.answers, x),
    ensures
        inv(c, with_net(s, x)),
{
    let s2 = with_net(s, x);
    assert(s2.nodes.dom() == s.nodes.dom());
    lemma_frame(c, s, s2);
}

/// A reply sent together with its recorded answer.
pub proof fn lemma_add_reply<A>(c: Consts<A>, s: State<A>, x: Net, o: Answer)
    requires
        inv(c, s),
        answer_true(s, o),
        reply_sent(s.answers.insert(o), x),
    ensures
        inv(c, with_answer(with_net(s, x), Some(o))),
{
    let s2 = with_answer(with_net(s, x), Some(o));
    assert(s2.nodes.dom() == s.nodes.dom());
    assert(s2.answers == s.answers.insert(o));
    lemma_frame(c, s, s2);
}

pub proof fn lemma_add_wire<A>(c: Consts<A>, s: State<A>, w: Append)
    requires
        inv(c, s),
        append_ok(c, s, w),
    ensures
        inv(c, with_wire(s, w)),
{
    let s2 = with_wire(s, w);
    lemma_same_store(c, s, s2);
    assert forall|m: nat| #[trigger] s2.nodes.contains_key(m) implies node_ok_of(c, s2, m, s2.nodes[m]) by {
        assert(node_ok_of(c, s, m, s.nodes[m]));
        lemma_node_same_store(c, s, s2, m, s.nodes[m]);
    }
    assert forall|w2: Append| #[trigger] s2.wire.contains(w2) implies append_ok(c, s2, w2) by {
        if w2 != w {
            assert(append_ok(c, s, w2));
        }
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) implies answer_true(s2, x) by {
        assert(answer_true(s, x));
    }
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies reply_sent(s2.answers, x) by {
        assert(reply_sent(s.answers, x));
    }
}

// ---- The store evolves: logs only grow, and every existing grant is kept

pub open spec fn evolves<A>(st: AStore<A>, st2: AStore<A>) -> bool {
    &&& is_prefix(st.log, st2.log)
    &&& forall|e: nat| #[trigger] st.grantee.contains_key(e) ==> st2.grantee.contains_key(e) && st2.grantee[e] == st.grantee[e]
    &&& forall|e: nat| #[trigger] st.granted_at.contains_key(e) ==> st2.granted_at.contains_key(e) && st2.granted_at[e] == st.granted_at[e]
}

pub open spec fn all_evolve<A>(s: State<A>, s2: State<A>) -> bool {
    &&& s2.store.dom() == s.store.dom()
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> evolves(s.store[a], s2.store[a])
}

pub proof fn lemma_part_evolves<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, q: Part)
    requires
        all_evolve(s, s2),
        part_ok(c, s, n, q),
    ensures
        part_ok(c, s2, n, q),
{
    let st = s.store[q.a];
    let st2 = s2.store[q.a];
    assert(evolves(st, st2));
    assert(st2.log.subrange(0, q.p as int) =~= st.log.subrange(0, q.p as int));
}

pub proof fn lemma_act_evolves<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, x: ActSt<A>, up: bool)
    requires
        all_evolve(s, s2),
        s.store.contains_key(a),
        act_ok_of(c, s, n, a, x, up),
    ensures
        act_ok_of(c, s2, n, a, x, up),
{
    let st = s.store[a];
    let st2 = s2.store[a];
    assert(evolves(st, st2));
    lemma_view_grow(c, x.view, st.log, st2.log);
    lemma_view_grow(c, x.disk, st.log, st2.log);
    if x.inflight is Some {
        lemma_part_evolves(c, s, s2, n, Part { a: a, e: x.epoch, p: (x.inflight->0).0, r: (x.inflight->0).1 });
    }
}

pub proof fn lemma_node_evolves<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, nd: NodeSt<A>)
    requires
        all_evolve(s, s2),
        s.store.dom() == c.actors,
        node_ok_of(c, s, n, nd),
    ensures
        node_ok_of(c, s2, n, nd),
{
    assert forall|a: nat| #[trigger] nd.acts.contains_key(a) implies act_ok_of(c, s2, n, a, nd.acts[a], nd.up) by {
        lemma_act_evolves(c, s, s2, n, a, nd.acts[a], nd.up);
    }
    assert forall|q: Part| #[trigger] nd.outbox.contains(q) implies part_ok(c, s2, n, q) by {
        lemma_part_evolves(c, s, s2, n, q);
    }
}

pub proof fn lemma_answer_evolves<A>(s: State<A>, s2: State<A>, x: Answer)
    requires
        all_evolve(s, s2),
        answer_true(s, x),
    ensures
        answer_true(s2, x),
{
    match x {
        Answer::Receipt(a, k, f, p) => { assert(evolves(s.store[a], s2.store[a])); },
        Answer::MsgReply(a, m, ok, p) => { assert(evolves(s.store[a], s2.store[a])); },
        Answer::ClaimGranted(h, ck, p) => { assert(evolves(s.store[h], s2.store[h])); },
        Answer::Abandoned(a, ck, p) => { assert(evolves(s.store[a], s2.store[a])); },
        Answer::ChangeAnswered(_, _) => {},
        Answer::Refused(_, _, _, _, _, _, _, _) => {},
    }
}

pub proof fn lemma_append_evolves<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append)
    requires
        all_evolve(s, s2),
        append_ok(c, s, w),
    ensures
        append_ok(c, s2, w),
{
    assert forall|b: nat| #[trigger] w.parts.contains_key(b) implies w.parts[b].a == b && part_ok(c, s2, w.n, w.parts[b]) by {
        lemma_part_evolves(c, s, s2, w.n, w.parts[b]);
    }
}

/// A step that changes only the store, keeping every log's prefix and every grant, keeps inv
/// once each new store entry is ok.
pub proof fn lemma_frame_evolve<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        all_evolve(s, s2),
        forall|a: nat| #[trigger] s2.store.contains_key(a) ==> actor_ok(c, s2.store[a]),
        s2.nodes == s.nodes,
        s2.wire == s.wire,
        s2.net == s.net,
        s2.answers == s.answers,
    ensures
        inv(c, s2),
{
    assert forall|m: nat| #[trigger] s2.nodes.contains_key(m) implies node_ok_of(c, s2, m, s2.nodes[m]) by {
        assert(node_ok_of(c, s, m, s.nodes[m]));
        lemma_node_evolves(c, s, s2, m, s.nodes[m]);
    }
    assert forall|w: Append| #[trigger] s2.wire.contains(w) implies append_ok(c, s2, w) by {
        assert(append_ok(c, s, w));
        lemma_append_evolves(c, s, s2, w);
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) implies answer_true(s2, x) by {
        assert(answer_true(s, x));
        lemma_answer_evolves(s, s2, x);
    }
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies reply_sent(s2.answers, x) by {
        assert(reply_sent(s.answers, x));
    }
}

/// A grant of the next epoch (a takeover, an election, or a seal) keeps the actor ok and evolves it.
pub proof fn lemma_grant<A>(c: Consts<A>, st: AStore<A>, who: Option<nat>)
    requires
        actor_ok(c, st),
    ensures
        actor_ok(c, grant(st, who)),
        evolves(st, grant(st, who)),
{
    let st2 = grant(st, who);
    let e2 = g_bump(st);
    assert forall|e: nat| #[trigger] st2.grantee.contains_key(e) <==> 1 <= e && e <= st2.epoch by {}
    assert forall|e: nat| #[trigger] st2.granted_at.contains_key(e) <==> 1 <= e && e <= st2.epoch by {}
    assert forall|j: int| 0 <= j < st2.log.len() implies #[trigger] rec_ok(c, st2, j) by {
        assert(rec_ok(c, st, j));
        let r = st.log[j];
        assert(st.granted_at.contains_key(r.epoch));
        assert(r.epoch != e2);
        assert forall|e: nat| #[trigger] st2.granted_at.contains_key(e) && st2.granted_at[e] <= j implies r.epoch >= e by {
            if e != e2 {
                assert(st.granted_at.contains_key(e));
            }
        }
    }
    assert(is_prefix(st.log, st2.log));
    assert forall|e: nat| #[trigger] st.grantee.contains_key(e) implies st2.grantee.contains_key(e) && st2.grantee[e]
        == st.grantee[e] by {
        assert(e != e2);
    }
    assert forall|e: nat| #[trigger] st.granted_at.contains_key(e) implies st2.granted_at.contains_key(e)
        && st2.granted_at[e] == st.granted_at[e] by {
        assert(e != e2);
    }
}

/// An accepted part keeps its actor ok and evolves it.
pub proof fn lemma_append_actor<A>(c: Consts<A>, st: AStore<A>, q: Part)
    requires
        actor_ok(c, st),
        wf(q.r),
        q.r.epoch == q.e,
        q.e == st.epoch,
        q.p == st.log.len(),
        st.grantee.contains_key(q.e) && st.grantee[q.e] == Some(q.r.by),
        st.granted_at.contains_key(q.e) && st.granted_at[q.e] <= q.p,
        valid(c, fold(c, st.log.subrange(0, q.p as int)), q.r),
    ensures
        actor_ok(c, append_rec(st, q)),
        evolves(st, append_rec(st, q)),
{
    let st2 = append_rec(st, q);
    let l = st.log;
    let l2 = st2.log;
    let pos = l.len() as int;
    assert(l2.len() == pos + 1);
    assert forall|j: int| 0 <= j < l2.len() implies #[trigger] rec_ok(c, st2, j) by {
        if j < pos {
            assert(rec_ok(c, st, j));
            assert(l2[j] == l[j]);
            assert(l2.subrange(0, j) =~= l.subrange(0, j));
        } else {
            assert(l2[j] == q.r);
            assert(l2.subrange(0, j) =~= l.subrange(0, q.p as int));
            assert forall|e: nat| #[trigger] st2.granted_at.contains_key(e) && st2.granted_at[e] <= j implies q.r.epoch >= e by {
                assert(e <= st.epoch);
            }
        }
    }
    assert forall|p: nat, r: Rec| #[trigger] st2.accepted.contains((p, r)) implies p < l2.len() && l2[p as int] == r by {
        if !(p == q.p && r == q.r) {
            assert(st.accepted.contains((p, r)));
            assert(l2[p as int] == l[p as int]);
        }
    }
    assert(l2.subrange(0, st.snap_pos as int) =~= l.subrange(0, st.snap_pos as int));
    assert(is_prefix(st.copy, l2)) by {
        assert forall|i: int| 0 <= i < st.copy.len() implies #[trigger] st.copy[i] == l2[i] by {
            assert(l2[i] == l[i]);
        }
    }
    assert(is_prefix(l, l2));
}

/// Every answer about a record of the log is true.
pub proof fn lemma_answer_of<A>(s: State<A>, a: nat, p: nat)
    requires
        s.store.contains_key(a),
        p < s.store[a].log.len(),
    ensures
        answer_of(a, p, s.store[a].log[p as int]) is Some ==> answer_true(s, answer_of(a, p, s.store[a].log[p as int])->0),
{
}

/// The wire reply of a confirmed record is recorded by its answer.
pub proof fn lemma_reply_net_sent(ans: Set<Answer>, a: nat, p: nat, r: Rec)
    requires
        reply_net(r) is Some,
        answer_of(a, p, r) is Some,
        ans.contains(answer_of(a, p, r)->0),
    ensures
        reply_sent(ans, reply_net(r)->0),
{
    match r.op {
        Op::Apply(m) => { assert(ans.contains(Answer::MsgReply(a, m, true, p))); },
        Op::Reject(m) => { assert(ans.contains(Answer::MsgReply(a, m, false, p))); },
        Op::Claim(ck, _, _) => { assert(ans.contains(Answer::ClaimGranted(a, ck, p))); },
        Op::Abandon(ck) => { assert(ans.contains(Answer::Abandoned(a, ck, p))); },
        _ => {},
    }
}

/// confirmed(n, a, p, r) for the log's record at p keeps inv.
pub proof fn lemma_confirmed<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, p: nat, r: Rec)
    requires
        inv(c, s),
        s.store.contains_key(a),
        s.nodes.contains_key(n),
        p < s.store[a].log.len(),
        s.store[a].log[p as int] == r,
    ensures
        inv(c, confirmed_state(s, n, a, p, r)),
{
    lemma_answer_of(s, a, p);
    lemma_add_answer(c, s, answer_of(a, p, r));
    let s1 = with_answer(s, answer_of(a, p, r));
    let s2 = match reply_net(r) {
        Some(x) => with_net(s1, x),
        None => s1,
    };
    if reply_net(r) is Some {
        assert(answer_of(a, p, r) is Some);
        lemma_reply_net_sent(s1.answers, a, p, r);
        lemma_add_net(c, s1, reply_net(r)->0);
    }
    assert(inv(c, s2));
    if began_of(a, r) is Some {
        let nd = s2.nodes[n];
        let nd2 = NodeSt { began: nd.began.insert(began_of(a, r)->0), ..nd };
        assert(node_ok_of(c, s2, n, nd));
        lemma_node_mem(c, s2, n, nd, nd2);
        lemma_set_node(c, s2, n, nd2);
    }
}

/// A fresh part built by a Recovering or Holder node n against its view y is 5.4 fact 3.
pub proof fn lemma_new_part<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec)
    requires
        s.store.contains_key(a),
        act_ok_of(c, s, n, a, y, true),
        active(y),
        s.store[a].granted_at.contains_key(y.epoch),
        s.store[a].granted_at[y.epoch] <= vlen(y.view),
        g_check(c, vfold(c, y.view), r),
        wf(r),
        r.epoch == y.epoch,
        r.by == n,
    ensures
        part_ok(c, s, n, Part { a: a, e: y.epoch, p: vlen(y.view), r: r }),
{
    lemma_view(c, y.view, s.store[a].log);
    lemma_check_valid(c, vfold(c, y.view), r);
}

/// Staging a fresh part keeps inv.
pub proof fn lemma_stage<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec)
    requires
        inv(c, s),
        has_act(s, n, a),
        s.nodes[n].up,
        act_ok_of(c, s, n, a, y, true),
        active(y),
        !(y.role == Role::Holder && !y.loaded),
        part_ok(c, s, n, Part { a: a, e: y.epoch, p: vlen(y.view), r: r }),
    ensures
        inv(c, staged(s, n, a, y, r)),
{
    let nd = s.nodes[n];
    let p = vlen(y.view);
    let q = Part { a: a, e: y.epoch, p: p, r: r };
    let y2 = ActSt { inflight: Some((p, r)), ..y };
    let nd2 = NodeSt { outbox: nd.outbox.insert(q), acts: nd.acts.insert(a, y2), ..nd };
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        if b != a {
            assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
        } else {
            assert(nd2.acts[b] == y2);
        }
    }
    assert forall|q2: Part| #[trigger] nd2.outbox.contains(q2) implies part_ok(c, s, n, q2) by {
        if q2 != q {
            assert(nd.outbox.contains(q2));
        }
    }
    lemma_set_node(c, s, n, nd2);
}

/// A loaded holder staging a kernel record under its digest key keeps inv.
pub proof fn lemma_stage_kernel<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, op: Op)
    requires
        inv(c, s),
        holder(s, n, a),
        act(s, n, a).loaded,
        !is_client_op(op),
        stage_kernel(c, s, s2, n, a, op),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let r = build(c, s, n, a, kernel_key(op), None, op, None);
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(wf(r));
    lemma_new_part(c, s, n, a, x, r);
    lemma_stage(c, s, n, a, x, r);
}

/// The record at the index entry for k of a confirmed view of actor a is the log's record there,
/// well formed, with the entry's key, fp, at and decision.
pub proof fn lemma_entry<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, k: Key)
    requires
        inv(c, s),
        has_act(s, n, a),
        vfold(c, act(s, n, a).view).seen.contains_key(k),
    ensures
        ({
            let x = act(s, n, a);
            let e = vfold(c, x.view).seen[k];
            let l = s.store[a].log;
            &&& e.0 < vlen(x.view)
            &&& vlen(x.view) <= l.len()
            &&& seen_ok(l, k, e)
            &&& wf(l[e.0 as int])
            &&& x.view.j0 <= e.0 ==> x.view.recs[e.0 - x.view.j0] == l[e.0 as int]
        }),
{
    let x = act(s, n, a);
    let l = s.store[a].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, s.nodes[n].up));
    lemma_view(c, x.view, l);
    let pre = l.subrange(0, vlen(x.view) as int);
    lemma_fold(c, pre);
    let e = vfold(c, x.view).seen[k];
    assert(seen_ok(pre, k, e));
    assert(pre[e.0 as int] == l[e.0 as int]);
    assert(actor_ok(c, s.store[a]));
    assert(rec_ok(c, s.store[a], e.0 as int));
    if x.view.j0 <= e.0 {
        assert(x.view.recs[e.0 - x.view.j0] == l[e.0 as int]);
    }
}

/// What an entry of fold's changes says of the log it folds (the repair of F9 and F11): change v's
/// entry (i, k, f) is the Change record at position i, with key k and fp f, and the changes up to
/// and including i number v.
pub open spec fn change_ok<A>(c: Consts<A>, l: Seq<Rec>, v: nat, e: (nat, Key, Fp)) -> bool {
    &&& e.0 < l.len()
    &&& l[e.0 as int].op == Op::Change
    &&& l[e.0 as int].key == e.1
    &&& l[e.0 as int].fp == e.2
    &&& fold(c, l.subrange(0, (e.0 + 1) as int)).ver == v
}

/// Every entry of fold(l).changes is change_ok: each Change record enters its own number, and no
/// later record replaces it.
pub proof fn lemma_fold_changes<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|v: nat| #[trigger] fold(c, l).changes.contains_key(v) ==> change_ok(c, l, v, fold(c, l).changes[v]),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let n1 = (l.len() - 1) as nat;
        let r = l.last();
        lemma_fold_changes(c, l0);
        let f0 = fold(c, l0);
        assert(fold(c, l) == apply(c, f0, n1, r));
        assert forall|v: nat| #[trigger] fold(c, l).changes.contains_key(v) implies change_ok(c, l, v, fold(c, l).changes[v]) by {
            if r.op is Change && v == f0.ver + 1 {
                assert(fold(c, l).changes[v] == (n1, r.key, r.fp));
                assert(l.subrange(0, (n1 + 1) as int) =~= l);
            } else {
                assert(f0.changes.contains_key(v));
                let e = f0.changes[v];
                assert(fold(c, l).changes[v] == e);
                assert(change_ok(c, l0, v, e));
                assert(l0[e.0 as int] == l[e.0 as int]);
                assert(l0.subrange(0, (e.0 + 1) as int) =~= l.subrange(0, (e.0 + 1) as int));
            }
        }
    }
}

/// Change v's entry in a confirmed view of the control actor is the log's record there: the
/// Change record of change v, at a position the view holds.
pub proof fn lemma_change_entry<A>(c: Consts<A>, s: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        has_act(s, n, c.ctl),
        vfold(c, act(s, n, c.ctl).view).changes.contains_key(v),
    ensures
        ({
            let x = act(s, n, c.ctl);
            let e = vfold(c, x.view).changes[v];
            let l = s.store[c.ctl].log;
            &&& e.0 < vlen(x.view)
            &&& vlen(x.view) <= l.len()
            &&& change_ok(c, l, v, e)
        }),
{
    let x = act(s, n, c.ctl);
    let l = s.store[c.ctl].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, c.ctl, x, s.nodes[n].up));
    lemma_view(c, x.view, l);
    let pre = l.subrange(0, vlen(x.view) as int);
    lemma_fold_changes(c, pre);
    let e = vfold(c, x.view).changes[v];
    assert(change_ok(c, pre, v, e));
    assert(pre[e.0 as int] == l[e.0 as int]);
    assert(pre.subrange(0, (e.0 + 1) as int) =~= l.subrange(0, (e.0 + 1) as int));
}

// =====================================================================================
// inv is kept by every step: one lemma per step and fault
// =====================================================================================

pub proof fn lemma_request<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, k: nat, op: Op, who: nat, br: ReqBranch)
    requires
        inv(c, s),
        request(c, s, s2, n, a, k, op, who, br),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let p = vlen(x.view);
    let key = Key::Client(k);
    let f: Fp = Some((op, who));
    let l = s.store[a].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    lemma_view(c, x.view, l);
    if g_dedup(c, st, key, clock(s, n)) {
        if g_fp(st.seen[key].1, f) && op != Op::Change {
            lemma_entry(c, s, n, a, key);
            lemma_add_answer(c, s, Some(Answer::Receipt(a, key, f, st.seen[key].0)));
        } else {
            lemma_frame(c, s, s2);
        }
    } else {
        match br {
            ReqBranch::NoCommit => {
                if s2 == s {
                    lemma_frame(c, s, s2);
                } else {
                    lemma_add_answer(c, s, Some(refused_answer(c, s, n, a, key, f, p)));
                }
            },
            ReqBranch::NeedsClaim => {
                let ck = Ck { a: a, k: k, e: x.epoch, p: p };
                let t = claim_target(c, op);
                let y = ActSt { pend: Some(Pend { ck: ck, k: k, op: op, who: who }), ..x };
                lemma_set_act(c, s, n, a, y);
                lemma_add_net(c, with_act(s, n, a, y), Net::ClaimReq(ck, a, t.0, t.1));
            },
            ReqBranch::Commit => {
                let r = build(c, s, n, a, key, f, op, None);
                lemma_new_part(c, s, n, a, x, r);
                lemma_stage(c, s, n, a, x, r);
            },
        }
    }
}

pub proof fn lemma_flush<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, parts: Map<nat, Part>)
    requires
        inv(c, s),
        flush(c, s, s2, n, parts),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = NodeSt { outbox: nd.outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)), ..nd };
    assert(node_ok_of(c, s, n, nd));
    assert forall|q: Part| #[trigger] nd2.outbox.contains(q) implies part_ok(c, s, n, q) by {
        assert(nd.outbox.contains(q));
    }
    lemma_set_node(c, s, n, nd2);
    let s1 = with_node(s, n, nd2);
    let w = Append { n: n, parts: parts };
    lemma_same_store(c, s, s1);
    assert forall|b: nat| #[trigger] w.parts.contains_key(b) implies w.parts[b].a == b && part_ok(c, s1, w.n, w.parts[b]) by {
        assert(nd.outbox.contains(parts[b]));
        assert(part_ok(c, s, n, parts[b]));
    }
    lemma_add_wire(c, s1, w);
}

// ---- StoreReceive

pub proof fn lemma_sr_store<A>(c: Consts<A>, s: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        s.wire.contains(w),
        accepts(c, s, w),
    ensures
        all_evolve(s, sr_state(s, w, d)),
        forall|b: nat| #[trigger] sr_state(s, w, d).store.contains_key(b) ==> actor_ok(c, sr_state(s, w, d).store[b]),
        forall|b: nat| #[trigger] w.parts.contains_key(b) ==> sr_state(s, w, d).store[b] == append_rec(s.store[b], w.parts[b]),
        forall|b: nat|
            #[trigger] s.store.contains_key(b) && !w.parts.contains_key(b) ==> sr_state(s, w, d).store[b] == s.store[b],
{
    let s2 = sr_state(s, w, d);
    assert(append_ok(c, s, w));
    assert(s2.store.dom() =~= s.store.dom());
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s2.store[b]) && actor_ok(c, s2.store[b]) by {
        assert(actor_ok(c, s.store[b]));
        if w.parts.contains_key(b) {
            let q = w.parts[b];
            assert(part_ok(c, s, w.n, q));
            lemma_append_actor(c, s.store[b], q);
        } else {
            lemma_prefix_refl(s.store[b].log);
        }
    }
}

/// Node w.n after StoreReceive: each confirmed act has the record added to its view.
pub proof fn lemma_sr_node<A>(c: Consts<A>, s: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        s.wire.contains(w),
        accepts(c, s, w),
        s.nodes.contains_key(w.n),
    ensures
        node_ok_of(c, sr_state(s, w, d), w.n, sr_state(s, w, d).nodes[w.n]),
{
    let s2 = sr_state(s, w, d);
    let nd = s.nodes[w.n];
    let nd2 = s2.nodes[w.n];
    lemma_sr_store(c, s, w, d);
    assert(node_ok_of(c, s, w.n, nd));
    assert(append_ok(c, s, w));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s2, w.n, b, nd2.acts[b], nd2.up) by {
        let x = nd.acts[b];
        assert(act_ok_of(c, s, w.n, b, x, nd.up));
        if w.parts.contains_key(b) && confirms(s, w.n, b, w.parts[b], d) {
            let q = w.parts[b];
            let st = s.store[b];
            let st2 = s2.store[b];
            assert(nd2.acts[b] == confirm_act(x, q.r));
            assert(st2 == append_rec(st, q));
            // the part's position is the view's end (in-flight clause) and the log's end (G-POS)
            assert(vlen(x.view) == st.log.len());
            lemma_view_push(c, x.view, st.log, q.r);
        } else {
            assert(nd2.acts[b] == x);
            lemma_act_evolves(c, s, s2, w.n, b, x, nd.up);
        }
    }
    assert forall|q: Part| #[trigger] nd2.outbox.contains(q) implies part_ok(c, s2, w.n, q) by {
        lemma_part_evolves(c, s, s2, w.n, q);
    }
}

/// After an accepted StoreReceive every answer is true: the old ones still are, and each new one
/// is about its part's record, now at the log's end.
#[verifier::spinoff_prover]
pub proof fn lemma_sr_answers<A>(c: Consts<A>, s: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        s.wire.contains(w),
        accepts(c, s, w),
    ensures
        forall|x: Answer| #[trigger] sr_state(s, w, d).answers.contains(x) ==> answer_true(sr_state(s, w, d), x),
{
    let s2 = sr_state(s, w, d);
    lemma_sr_store(c, s, w, d);
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) implies answer_true(s2, x) by {
        if s.answers.contains(x) {
            lemma_answer_evolves(s, s2, x);
        } else {
            assert(sr_answers(s, w, d).contains(x));
            let b = choose|b: nat| #![auto] w.parts.dom().filter(|b: nat| sr_confirmed(s, w, d, b)).contains(b) && x == answer_of(
                b,
                w.parts[b].p,
                w.parts[b].r,
            )->0;
            let q = w.parts[b];
            assert(s2.store[b] == append_rec(s.store[b], q));
            assert(q.p == s.store[b].log.len());
            assert(s2.store[b].log[q.p as int] == q.r);
            lemma_answer_of(s2, b, q.p);
        }
    }
}

/// After an accepted StoreReceive every reply in the wire is recorded: the old ones still are,
/// and each new one is recorded by its part's answer.
#[verifier::spinoff_prover]
pub proof fn lemma_sr_replies<A>(c: Consts<A>, s: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
    ensures
        forall|x: Net| #[trigger] sr_state(s, w, d).net.contains(x) ==> reply_sent(sr_state(s, w, d).answers, x),
{
    let s2 = sr_state(s, w, d);
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies reply_sent(s2.answers, x) by {
        if s.net.contains(x) {
            assert(reply_sent(s.answers, x));
            lemma_reply_sent_mono(s.answers, s2.answers, x);
        } else {
            assert(sr_net(s, w, d).contains(x));
            let b = choose|b: nat| #![auto] w.parts.dom().filter(|b: nat| sr_net_of(s, w, d, b)).contains(b) && x == reply_net(
                w.parts[b].r,
            )->0;
            let q = w.parts[b];
            assert(sr_net_of(s, w, d, b));
            assert(answer_of(b, q.p, q.r) is Some);
            assert(sr_confirmed(s, w, d, b));
            assert(w.parts.dom().filter(|b: nat| sr_confirmed(s, w, d, b)).contains(b));
            assert(sr_answers(s, w, d).contains(answer_of(b, q.p, q.r)->0));
            lemma_reply_net_sent(s2.answers, b, q.p, q.r);
        }
    }
}

pub proof fn lemma_store_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        store_receive(c, s, s2, w, d),
    ensures
        inv(c, s2),
{
    if accepts(c, s, w) {
        lemma_sr_store(c, s, w, d);
        assert(s2.nodes.dom() =~= c.nodes);
        assert forall|m: nat| #[trigger] s2.nodes.contains_key(m) implies node_ok_of(c, s2, m, s2.nodes[m]) by {
            if m == w.n {
                lemma_sr_node(c, s, w, d);
            } else {
                assert(node_ok_of(c, s, m, s.nodes[m]));
                lemma_node_evolves(c, s, s2, m, s.nodes[m]);
            }
        }
        assert forall|w2: Append| #[trigger] s2.wire.contains(w2) implies append_ok(c, s2, w2) by {
            assert(append_ok(c, s, w2));
            lemma_append_evolves(c, s, s2, w2);
        }
        lemma_sr_answers(c, s, w, d);
        lemma_sr_replies(c, s, w, d);
    } else {
        lemma_frame(c, s, s2);
    }
}

pub proof fn lemma_sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        sync(c, s, s2, n, a),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let lost = st.epoch != x.epoch;
    let v2 = g_load(s, n, a);
    let inf2: Option<(nat, Rec)> = if lost {
        None
    } else {
        match x.inflight {
            Some(pr) => if st.log.len() > pr.0 { None } else { x.inflight },
            None => None,
        }
    };
    let y = ActSt {
        view: v2,
        disk: v2,
        inflight: inf2,
        role: if lost { Role::Follower } else { x.role },
        pend: if lost { None } else { x.pend },
        ..x
    };
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(actor_ok(c, st));
    lemma_load(c, st);
    assert(act_ok_of(c, s, n, a, y, true));
    lemma_set_act(c, s, n, a, y);
    let s1 = with_act(s, n, a, y);
    lemma_same_store(c, s, s1);
    if x.inflight is Some {
        let pr = x.inflight->0;
        let q = Part { a: a, e: x.epoch, p: pr.0, r: pr.1 };
        if st.log.len() > pr.0 {
            if g_ack(st.log, pr.0, pr.1) {
                lemma_confirmed(c, s1, n, a, pr.0, pr.1);
            }
        } else if g_settle(s, n, a, q) {
            let w = Append { n: n, parts: Map::<nat, Part>::empty().insert(a, q) };
            assert forall|b: nat| #[trigger] w.parts.contains_key(b) implies w.parts[b].a == b && part_ok(c, s1, w.n, w.parts[b]) by {
                assert(b == a);
            }
            lemma_add_wire(c, s1, w);
        }
    }
}

/// Acquire's store write, and the seal, keep every actor ok and evolve every store entry.
#[verifier::spinoff_prover]
pub proof fn lemma_acquire_store<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        s.store.contains_key(a),
    ensures
        all_evolve(s, acquire_state(c, s, n, a)),
        forall|b: nat| #[trigger] acquire_state(c, s, n, a).store.contains_key(b) ==> actor_ok(c, acquire_state(c, s, n, a).store[b]),
        acquire_state(c, s, n, a).store[a] == grant(s.store[a], Some(n)),
{
    let s2 = acquire_state(c, s, n, a);
    assert(s2.store.dom() =~= s.store.dom());
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s2.store[b]) && actor_ok(c, s2.store[b]) by {
        assert(actor_ok(c, s.store[b]));
        if b == a {
            lemma_grant(c, s.store[a], Some(n));
        } else if g_seal(c, s, a, b) {
            lemma_grant(c, s.store[b], None);
        } else {
            lemma_prefix_refl(s.store[b].log);
        }
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_acquire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        acquire(c, s, s2, n, a),
    ensures
        inv(c, s2),
{
    let old = s.store[a].owner;
    let pnls = c.design == LogDesign::PerNodeLogSealed;
    let sealed1 = if pnls && old is Some { s.sealed.insert(old->0, true) } else { s.sealed };
    let sealed2 = if pnls && sealed1.contains_key(n) && sealed1[n] { sealed1.insert(n, false) } else { sealed1 };
    let s1 = State { store: acquire_state(c, s, n, a).store, sealed: sealed2, ..s };
    lemma_acquire_store(c, s, n, a);
    lemma_frame_evolve(c, s, s1);
    let x = act(s, n, a);
    let y = taken(x, s.store[a]);
    assert(node_ok_of(c, s1, n, s1.nodes[n]));
    assert(act_ok_of(c, s1, n, a, x, true));
    assert(act_ok_of(c, s1, n, a, y, true));
    lemma_set_act(c, s1, n, a, y);
    assert(s2 == with_act(s1, n, a, y));
}

pub proof fn lemma_acquire_all<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, g: nat)
    requires
        inv(c, s),
        acquire_all(c, s, s2, n, g),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let store2 = Map::new(s.store.dom(), |b: nat| if on_log(c, b, g) { grant(s.store[b], Some(n)) } else { s.store[b] });
    let acts2 = Map::new(
        nd.acts.dom(),
        |b: nat| if on_log(c, b, g) && s.store.contains_key(b) { taken(nd.acts[b], s.store[b]) } else { nd.acts[b] },
    );
    let s1 = State { store: store2, ..s };
    assert(s1.store.dom() =~= s.store.dom());
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s1.store[b]) && actor_ok(c, s1.store[b]) by {
        assert(actor_ok(c, s.store[b]));
        if on_log(c, b, g) {
            lemma_grant(c, s.store[b], Some(n));
        } else {
            lemma_prefix_refl(s.store[b].log);
        }
    }
    lemma_frame_evolve(c, s, s1);
    let nd2 = NodeSt { acts: acts2, ..nd };
    assert(node_ok_of(c, s1, n, s1.nodes[n]));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s1, n, b, nd2.acts[b], nd2.up) by {
        assert(act_ok_of(c, s1, n, b, nd.acts[b], nd.up));
        if on_log(c, b, g) && s.store.contains_key(b) {
            assert(s1.store[b] == grant(s.store[b], Some(n)));
        }
    }
    lemma_set_node(c, s1, n, nd2);
}

pub proof fn lemma_recover<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, found: Option<Part>)
    requires
        inv(c, s),
        recover(c, s, s2, n, a, found),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let v2 = g_load(s, n, a);
    let y = ActSt { view: v2, disk: v2, ..x };
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(actor_ok(c, st));
    lemma_load(c, st);
    assert(st.granted_at.contains_key(x.epoch));
    if st.epoch != x.epoch {
        lemma_set_act(c, s, n, a, ActSt { role: Role::Follower, ..y });
    } else {
        match found {
            None => {
                lemma_set_act(c, s, n, a, ActSt { role: Role::Holder, loaded: true, ..y });
            },
            Some(q) => {
                let r = remake(c, s, n, a, q.r);
                let w = choose|w: Append| #[trigger] s.wire.contains(w) && w.parts.contains_key(q.a) && w.parts[q.a] == q;
                assert(append_ok(c, s, w));
                assert(part_ok(c, s, w.n, q));
                assert(wf(r));
                assert(act_ok_of(c, s, n, a, y, true));
                lemma_new_part(c, s, n, a, y, r);
                lemma_stage(c, s, n, a, y, r);
            },
        }
    }
}

pub proof fn lemma_tick<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        tick(c, s, s2),
    ensures
        inv(c, s2),
{
    lemma_frame(c, s, s2);
}

pub proof fn lemma_start_fire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat, ap: bool)
    requires
        inv(c, s),
        start_fire(c, s, s2, n, a, j, ap),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let r = build(c, s, n, a, Key::Fire(j), None, Op::Fire(j, ap), None);
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    lemma_new_part(c, s, n, a, x, r);
    lemma_stage(c, s, n, a, x, r);
}

pub proof fn lemma_unload<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, t: Option<nat>)
    requires
        inv(c, s),
        unload(c, s, s2, n, a, t),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    lemma_empty_view(c, s.store[a].log);
    lemma_set_act(c, s, n, a, ActSt { due: t, loaded: false, view: empty_view(c), ..x });
}

pub proof fn lemma_load_step<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        load_step(c, s, s2, n, a),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(actor_ok(c, st));
    lemma_load(c, st);
    assert(st.granted_at.contains_key(x.epoch));
    lemma_set_act(c, s, n, a, ActSt { view: g_load(s, n, a), loaded: true, ..x });
}

// ---- 4.3 Messages between actors

pub proof fn lemma_deliver<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        deliver(c, s, s2, n, a, m),
    ensures
        inv(c, s2),
{
    lemma_add_net(c, s, Net::Msg(m));
}

pub proof fn lemma_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        receive(c, s, s2, n, a, m),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let k = Key::Kernel(Digest::Decision(m.id));
    if g_mdedup(c, st, k, clock(s, n)) {
        let e = st.seen[k];
        let ok = decision_at(x.view, e)->0;
        let l = s.store[a].log;
        lemma_entry(c, s, n, a, k);
        lemma_decision_key(l[e.0 as int], m.id);
        assert(decides(l[e.0 as int].op, m.id, ok));
        let o = Answer::MsgReply(a, m, ok, e.0);
        assert(answer_true(s, o));
        assert(s.answers.insert(o).contains(Answer::MsgReply(a, m, ok, e.0)));
        lemma_add_reply(c, s, Net::MsgReply(m, ok), o);
    } else {
        let op = if applies(c, s, n, a, st, m) { Op::Apply(m) } else { Op::Reject(m) };
        lemma_stage_kernel(c, s, s2, n, a, op);
    }
}

pub proof fn lemma_receive_reply<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message, ok: bool)
    requires
        inv(c, s),
        receive_reply(c, s, s2, n, a, m, ok),
    ensures
        inv(c, s2),
{
    lemma_stage_kernel(c, s, s2, n, a, Op::Outcome(m, if ok { Res::Applied } else { Res::Refused }));
}

pub proof fn lemma_end_unknown<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        end_unknown(c, s, s2, n, a, m),
    ensures
        inv(c, s2),
{
    lemma_stage_kernel(c, s, s2, n, a, Op::Outcome(m, Res::Unknown));
}

// ---- 4.4 Claims

pub proof fn lemma_claim_resend<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        claim_resend(c, s, s2, n, a),
    ensures
        inv(c, s2),
{
    let pd = act(s, n, a).pend->0;
    let t = claim_target(c, pd.op);
    lemma_add_net(c, s, Net::ClaimReq(pd.ck, a, t.0, t.1));
}

pub proof fn lemma_grant_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        grant_claim(c, s, s2, n, h, ck, a, sl),
    ensures
        inv(c, s2),
{
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    let kc = Key::Claim(ck);
    if st.seen.contains_key(kc) {
        if st.hold.contains_key(sl) && names(st.hold[sl], ck) {
            let p = st.seen[kc].0;
            let l = s.store[h].log;
            lemma_entry(c, s, n, h, kc);
            lemma_claim_key(l[p as int], ck);
            let o = Answer::ClaimGranted(h, ck, p);
            assert(answer_true(s, o));
            assert(s.answers.insert(o).contains(Answer::ClaimGranted(h, ck, p)));
            lemma_add_reply(c, s, Net::ClaimAns(ck, ClaimRes::Granted), o);
        } else {
            lemma_add_net(c, s, Net::ClaimAns(ck, ClaimRes::Released));
        }
    } else if !st.hold.contains_key(sl) {
        lemma_stage_kernel(c, s, s2, n, h, Op::Claim(ck, a, sl));
    } else if st.hold[sl] is Claimed && st.hold[sl]->Claimed_1 == a {
    } else {
        lemma_add_net(c, s, Net::ClaimAns(ck, ClaimRes::Taken(hold_actor(st.hold[sl]))));
    }
}

pub proof fn lemma_got_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, res: ClaimRes)
    requires
        inv(c, s),
        got_claim(c, s, s2, n, a, res),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let pd = x.pend->0;
    let y = ActSt { pend: None, ..x };
    let st = vfold(c, x.view);
    let key = Key::Client(pd.k);
    let f: Fp = Some((pd.op, pd.who));
    let s1 = with_act(s, n, a, y);
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(act_ok_of(c, s, n, a, y, true));
    lemma_set_act(c, s, n, a, y);
    lemma_same_store(c, s, s1);
    match res {
        ClaimRes::Granted => {
            let r = build(c, s, n, a, key, f, pd.op, Some(pd.ck));
            if (c.allowed)(st, pd.op, cp_of(c, s, n, a)) && g_claim(st, r) && !g_dedup(c, st, key, clock(s, n)) {
                assert(wf(r));
                lemma_new_part(c, s, n, a, y, r);
                lemma_stage(c, s, n, a, y, r);
            } else if g_dedup(c, st, key, clock(s, n)) {
                if g_fp(st.seen[key].1, f) && pd.op != Op::Change {
                    lemma_entry(c, s, n, a, key);
                    assert(answer_true(s, Answer::Receipt(a, key, f, st.seen[key].0)));
                    lemma_add_answer(c, s1, Some(Answer::Receipt(a, key, f, st.seen[key].0)));
                }
            } else if s2 != s1 {
                lemma_add_answer(c, s1, Some(refused_answer(c, s, n, a, key, f, vlen(x.view))));
            }
        },
        _ => {},
    }
}

pub proof fn lemma_ask_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        ask_check(c, s, s2, n, h, ck, a, sl),
    ensures
        inv(c, s2),
{
    lemma_add_net(c, s, Net::Check(ck, a));
}

pub proof fn lemma_answer_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, ck: Ck)
    requires
        inv(c, s),
        answer_check(c, s, s2, n, a, ck),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let ka = Key::Kernel(Digest::Abandon(ck));
    if st.abandoned.contains(ck) {
        // ck is abandoned at a record Abandon(ck) of the confirmed prefix, whose key is in the index
        let l = s.store[a].log;
        assert(node_ok_of(c, s, n, s.nodes[n]));
        assert(act_ok_of(c, s, n, a, x, true));
        lemma_view(c, x.view, l);
        let pre = l.subrange(0, vlen(x.view) as int);
        lemma_fold(c, pre);
        lemma_fold_abandoned(c, pre, ck);
        let i = choose|i: int| 0 <= i < pre.len() && (#[trigger] pre[i]).op == Op::Abandon(ck);
        assert(pre[i] == l[i]);
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], i));
        assert(pre[i].key == ka);
        assert(st.seen.contains_key(ka));
        let p = st.seen[ka].0;
        lemma_entry(c, s, n, a, ka);
        lemma_abandon_key(l[p as int], ck);
        let o = Answer::Abandoned(a, ck, p);
        assert(answer_true(s, o));
        assert(s.answers.insert(o).contains(Answer::Abandoned(a, ck, p)));
        lemma_add_reply(c, s, Net::CheckAns(ck, false), o);
    } else if st.carried.contains(ck) {
        lemma_add_net(c, s, Net::CheckAns(ck, true));
    } else {
        lemma_stage_kernel(c, s, s2, n, a, Op::Abandon(ck));
    }
}

pub proof fn lemma_settle_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, bound: bool)
    requires
        inv(c, s),
        settle_claim(c, s, s2, n, h, ck, bound),
    ensures
        inv(c, s2),
{
    if bound {
        lemma_stage_kernel(c, s, s2, n, h, Op::Bind(ck));
    } else {
        lemma_stage_kernel(c, s, s2, n, h, Op::Release(ck));
    }
}

// ---- 4.5 The control actor and the barrier

pub proof fn lemma_adopt<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        adopt(c, s, s2, n, v),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = NodeSt {
        adopted: v,
        outbox: nd.outbox.filter(|q: Part| !dropped(c, q, v)),
        acts: Map::new(
            nd.acts.dom(),
            |b: nat| if slot_dropped(c, nd, b, v) {
                ActSt { inflight: None, ..nd.acts[b] }
            } else {
                nd.acts[b]
            },
        ),
        ..nd
    };
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
    }
    assert forall|q: Part| #[trigger] nd2.outbox.contains(q) implies part_ok(c, s, n, q) by {
        assert(nd.outbox.contains(q));
    }
    lemma_set_node(c, s, n, nd2);
}

pub proof fn lemma_ack<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        ack(c, s, s2, n),
    ensures
        inv(c, s2),
{
    lemma_add_net(c, s, Net::AdoptAck(n, s.nodes[n].adopted, holds_set(c, s.nodes[n])));
}

pub proof fn lemma_barrier_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, a: nat, w: nat, hs: Set<(nat, nat)>)
    requires
        inv(c, s),
        barrier_scan(c, s, s2, n, v, a, w, hs),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_lapse_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, m: nat)
    requires
        inv(c, s),
        lapse_scan(c, s, s2, n, v, m),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_barrier<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        barrier(c, s, s2, n, v),
    ensures
        inv(c, s2),
{
    let x = act(s, n, c.ctl);
    let e = vfold(c, x.view).changes[v];
    lemma_change_entry(c, s, n, v);
    lemma_add_answer(c, s, Some(Answer::Receipt(c.ctl, e.1, e.2, e.0)));
    let s1 = with_answer(s, Some(Answer::Receipt(c.ctl, e.1, e.2, e.0)));
    lemma_add_answer(c, s1, Some(Answer::ChangeAnswered(v, log_lens(s))));
}

pub proof fn lemma_read_decide<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        read_decide(c, s, s2, n, a),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_read_answer<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, w: nat, l: nat)
    requires
        inv(c, s),
        read_answer(c, s, s2, n, a, w, l),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        renew(c, s, s2, n),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_store_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, l: int, w: nat, d: bool)
    requires
        inv(c, s),
        store_renew(c, s, s2, n, l, w, d),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

// ---- 4.6 Outside calls

pub proof fn lemma_begin<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        begin(c, s, s2, n, a, q),
    ensures
        inv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    lemma_stage_kernel(c, s, s2, n, a, Op::Begin(q, e.tries + 1));
}

pub proof fn lemma_send_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat)
    requires
        inv(c, s),
        send_call(c, s, s2, n, a, q, j),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_perform<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j: nat, br: PerformBranch)
    requires
        inv(c, s),
        perform(c, s, s2, d, key, j, br),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_end_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat, res: CallRes)
    requires
        inv(c, s),
        end_call(c, s, s2, n, a, q, j, res),
    ensures
        inv(c, s2),
{
    lemma_stage_kernel(c, s, s2, n, a, Op::End(q, j, res));
}

pub proof fn lemma_query<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        query(c, s, s2, n, a, q),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_answer_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j0: nat, br: StatusBranch)
    requires
        inv(c, s),
        answer_status(c, s, s2, d, key, j0, br),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

pub proof fn lemma_got_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, res: StatusRes)
    requires
        inv(c, s),
        got_status(c, s, s2, n, a, q, res),
    ensures
        inv(c, s2),
{
    match res {
        StatusRes::Done => {
            lemma_stage_kernel(c, s, s2, n, a, Op::Settle(q));
        },
        _ => {
            assert(s2.nodes.dom() =~= s.nodes.dom());
            lemma_frame(c, s, s2);
        },
    }
}

pub proof fn lemma_query_timeout<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        query_timeout(c, s, s2, n, a, q),
    ensures
        inv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_frame(c, s, s2);
}

// ---- 4.7 Snapshots, the off-path copy and compaction

pub proof fn lemma_snapshot<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat)
    requires
        inv(c, s),
        snapshot(c, s, s2, n, a, j),
    ensures
        inv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let st2 = s2.store[a];
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(actor_ok(c, st));
    lemma_view(c, x.view, st.log);
    lemma_view_cut(c, x.view, st.log, j);
    assert(s2.store.dom() =~= s.store.dom());
    assert forall|j2: int| 0 <= j2 < st2.log.len() implies #[trigger] rec_ok(c, st2, j2) by {
        assert(rec_ok(c, st, j2));
    }
    assert(actor_ok(c, st2));
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s2.store[b]) by {
        lemma_prefix_refl(s.store[b].log);
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies actor_ok(c, s2.store[b]) by {
        if b != a {
            assert(actor_ok(c, s.store[b]));
        }
    }
    lemma_frame_evolve(c, s, s2);
}

pub proof fn lemma_ship<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        ship(c, s, s2, a, j),
    ensures
        inv(c, s2),
{
    let st = s.store[a];
    let st2 = s2.store[a];
    assert(actor_ok(c, st));
    assert(s2.store.dom() =~= s.store.dom());
    assert forall|j2: int| 0 <= j2 < st2.log.len() implies #[trigger] rec_ok(c, st2, j2) by {
        assert(rec_ok(c, st, j2));
    }
    assert(actor_ok(c, st2));
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s2.store[b]) by {
        lemma_prefix_refl(s.store[b].log);
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies actor_ok(c, s2.store[b]) by {
        if b != a {
            assert(actor_ok(c, s.store[b]));
        }
    }
    lemma_frame_evolve(c, s, s2);
}

pub proof fn lemma_compact<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        compact(c, s, s2, a, j),
    ensures
        inv(c, s2),
{
    let st = s.store[a];
    let st2 = s2.store[a];
    assert(actor_ok(c, st));
    assert(s2.store.dom() =~= s.store.dom());
    assert forall|j2: int| 0 <= j2 < st2.log.len() implies #[trigger] rec_ok(c, st2, j2) by {
        assert(rec_ok(c, st, j2));
    }
    assert(actor_ok(c, st2));
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies evolves(s.store[b], s2.store[b]) by {
        lemma_prefix_refl(s.store[b].log);
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies actor_ok(c, s2.store[b]) by {
        if b != a {
            assert(actor_ok(c, s.store[b]));
        }
    }
    lemma_frame_evolve(c, s, s2);
}

// ---- 4.8 Faults

pub proof fn lemma_crash<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        crash(c, s, s2, n),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
        lemma_empty_view(c, s.store[b].log);
    }
    lemma_set_node(c, s, n, nd2);
}

pub proof fn lemma_restart<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        inv(c, s),
        restart(c, s, s2, n, o),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
    }
    lemma_set_node(c, s, n, nd2);
}

pub proof fn lemma_lose_disk<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        lose_disk(c, s, s2, n),
    ensures
        inv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(node_ok_of(c, s, n, nd));
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies act_ok_of(c, s, n, b, nd2.acts[b], nd2.up) by {
        assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
        lemma_empty_view(c, s.store[b].log);
    }
    lemma_set_node(c, s, n, nd2);
}

pub proof fn lemma_drop<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append)
    requires
        inv(c, s),
        drop_msg(c, s, s2, w),
    ensures
        inv(c, s2),
{
    lemma_frame(c, s, s2);
}

pub proof fn lemma_drop_net<A>(c: Consts<A>, s: State<A>, s2: State<A>, x: Net)
    requires
        inv(c, s),
        drop_net(c, s, s2, x),
    ensures
        inv(c, s2),
{
    lemma_frame(c, s, s2);
}

pub proof fn lemma_skew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        inv(c, s),
        skew(c, s, s2, n, o),
    ensures
        inv(c, s2),
{
    assert(node_ok_of(c, s, n, s.nodes[n]));
    lemma_set_node(c, s, n, NodeSt { off: o, ..s.nodes[n] });
}

pub proof fn lemma_deploy_other<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        deploy_other(c, s, s2),
    ensures
        inv(c, s2),
{
    lemma_frame(c, s, s2);
}

// =====================================================================================
// The theorems
// =====================================================================================

/// inv(s) and next(s, s2) imply inv(s2).
pub proof fn theorem_step<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        next(c, s, s2),
    ensures
        inv(c, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::Request(n, a, k, op, who, br) => lemma_request(c, s, s2, n, a, k, op, who, br),
        Step::Flush(n, parts) => lemma_flush(c, s, s2, n, parts),
        Step::StoreReceive(w, d) => lemma_store_receive(c, s, s2, w, d),
        Step::Sync(n, a) => lemma_sync(c, s, s2, n, a),
        Step::Acquire(n, a) => lemma_acquire(c, s, s2, n, a),
        Step::AcquireAll(n, g) => lemma_acquire_all(c, s, s2, n, g),
        Step::Recover(n, a, f) => lemma_recover(c, s, s2, n, a, f),
        Step::Tick => lemma_tick(c, s, s2),
        Step::StartFire(n, a, j, ap) => lemma_start_fire(c, s, s2, n, a, j, ap),
        Step::Unload(n, a, t) => lemma_unload(c, s, s2, n, a, t),
        Step::Load(n, a) => lemma_load_step(c, s, s2, n, a),
        Step::Deliver(n, a, m) => lemma_deliver(c, s, s2, n, a, m),
        Step::Receive(n, a, m) => lemma_receive(c, s, s2, n, a, m),
        Step::ReceiveReply(n, a, m, ok) => lemma_receive_reply(c, s, s2, n, a, m, ok),
        Step::EndUnknown(n, a, m) => lemma_end_unknown(c, s, s2, n, a, m),
        Step::ClaimResend(n, a) => lemma_claim_resend(c, s, s2, n, a),
        Step::GrantClaim(n, h, ck, a, sl) => lemma_grant_claim(c, s, s2, n, h, ck, a, sl),
        Step::GotClaim(n, a, res) => lemma_got_claim(c, s, s2, n, a, res),
        Step::AskCheck(n, h, ck, a, sl) => lemma_ask_check(c, s, s2, n, h, ck, a, sl),
        Step::AnswerCheck(n, a, ck) => lemma_answer_check(c, s, s2, n, a, ck),
        Step::SettleClaim(n, h, ck, b) => lemma_settle_claim(c, s, s2, n, h, ck, b),
        Step::Adopt(n, v) => lemma_adopt(c, s, s2, n, v),
        Step::Ack(n) => lemma_ack(c, s, s2, n),
        Step::BarrierScan(n, v, a, w, hs) => lemma_barrier_scan(c, s, s2, n, v, a, w, hs),
        Step::LapseScan(n, v, m) => lemma_lapse_scan(c, s, s2, n, v, m),
        Step::Barrier(n, v) => lemma_barrier(c, s, s2, n, v),
        Step::ReadDecide(n, a) => lemma_read_decide(c, s, s2, n, a),
        Step::ReadAnswer(n, a, w, l) => lemma_read_answer(c, s, s2, n, a, w, l),
        Step::Renew(n) => lemma_renew(c, s, s2, n),
        Step::StoreRenew(n, l, w, d) => lemma_store_renew(c, s, s2, n, l, w, d),
        Step::Begin(n, a, q) => lemma_begin(c, s, s2, n, a, q),
        Step::SendCall(n, a, q, j) => lemma_send_call(c, s, s2, n, a, q, j),
        Step::Perform(d, key, j, br) => lemma_perform(c, s, s2, d, key, j, br),
        Step::EndCall(n, a, q, j, res) => lemma_end_call(c, s, s2, n, a, q, j, res),
        Step::Query(n, a, q) => lemma_query(c, s, s2, n, a, q),
        Step::AnswerStatus(d, key, j0, br) => lemma_answer_status(c, s, s2, d, key, j0, br),
        Step::GotStatus(n, a, q, res) => lemma_got_status(c, s, s2, n, a, q, res),
        Step::QueryTimeout(n, a, q) => lemma_query_timeout(c, s, s2, n, a, q),
        Step::Snapshot(n, a, j) => lemma_snapshot(c, s, s2, n, a, j),
        Step::Ship(a, j) => lemma_ship(c, s, s2, a, j),
        Step::Compact(a, j) => lemma_compact(c, s, s2, a, j),
        Step::Crash(n) => lemma_crash(c, s, s2, n),
        Step::Restart(n, o) => lemma_restart(c, s, s2, n, o),
        Step::LoseDisk(n) => lemma_lose_disk(c, s, s2, n),
        Step::Drop(w) => lemma_drop(c, s, s2, w),
        Step::DropNet(x) => lemma_drop_net(c, s, s2, x),
        Step::Skew(n, o) => lemma_skew(c, s, s2, n, o),
        Step::DeployOther => lemma_deploy_other(c, s, s2),
    }
}

/// SC-5(a) as a step property: every step's store.log[a] extends the previous step's, for every
/// actor (no invariant needed).
pub proof fn theorem_step_sc5a<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        next(c, s, s2),
    ensures
        sc5a_step(s, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::StoreReceive(w, d) => {
            if accepts(c, s, w) {
                assert(s2.store.dom() =~= s.store.dom());
                assert forall|a: nat| #[trigger] s.store.contains_key(a) implies is_prefix(s.store[a].log, s2.store[a].log) by {
                    if w.parts.contains_key(a) {
                        assert(s2.store[a].log == s.store[a].log.push(w.parts[a].r));
                    }
                }
            }
        },
        Step::Acquire(n, a) => {
            assert(s2.store.dom() =~= s.store.dom());
        },
        Step::AcquireAll(n, g) => {
            assert(s2.store.dom() =~= s.store.dom());
        },
        Step::Snapshot(n, a, j) => {
            assert(s2.store.dom() =~= s.store.dom());
        },
        Step::Ship(a, j) => {
            assert(s2.store.dom() =~= s.store.dom());
        },
        Step::Compact(a, j) => {
            assert(s2.store.dom() =~= s.store.dom());
        },
        _ => {
            if in_41(step) {
                lemma_keeps_store_41(c, s, s2, step);
            } else if in_43_44(step) {
                lemma_keeps_store_43_44(c, s, s2, step);
            } else if in_45(step) {
                lemma_keeps_store_45(c, s, s2, step);
            } else if in_46(step) {
                lemma_keeps_store_46(c, s, s2, step);
            } else {
                lemma_keeps_store_48(c, s, s2, step);
            }
            assert(s2.store == s.store);
        },
    }
}

// ---- Every other step keeps the store. Split by protocol section, to keep each query small.

pub open spec fn in_41(step: Step) -> bool {
    step is Request || step is Flush || step is Sync || step is Recover || step is Tick || step is StartFire || step is Unload
        || step is Load
}

pub open spec fn in_43_44(step: Step) -> bool {
    step is Deliver || step is Receive || step is ReceiveReply || step is EndUnknown || step is ClaimResend || step is GrantClaim
        || step is GotClaim || step is AskCheck || step is AnswerCheck || step is SettleClaim
}

pub open spec fn in_45(step: Step) -> bool {
    step is Adopt || step is Ack || step is BarrierScan || step is LapseScan || step is Barrier || step is ReadDecide
        || step is ReadAnswer || step is Renew || step is StoreRenew
}

pub open spec fn in_46(step: Step) -> bool {
    step is Begin || step is SendCall || step is Perform || step is EndCall || step is Query || step is AnswerStatus
        || step is GotStatus || step is QueryTimeout
}

pub proof fn lemma_keeps_store_41<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_41(step),
    ensures
        s2.store == s.store,
{
    match step {
        Step::Request(n, a, k, op, who, br) => {},
        Step::Flush(n, parts) => {},
        Step::Sync(n, a) => {},
        Step::Recover(n, a, f) => {},
        Step::Tick => {},
        Step::StartFire(n, a, j, ap) => {},
        Step::Unload(n, a, t) => {},
        Step::Load(n, a) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_store_43_44<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_43_44(step),
    ensures
        s2.store == s.store,
{
    match step {
        Step::Deliver(n, a, m) => {},
        Step::Receive(n, a, m) => {},
        Step::ReceiveReply(n, a, m, ok) => {},
        Step::EndUnknown(n, a, m) => {},
        Step::ClaimResend(n, a) => {},
        Step::GrantClaim(n, h, ck, a, sl) => {},
        Step::GotClaim(n, a, res) => {},
        Step::AskCheck(n, h, ck, a, sl) => {},
        Step::AnswerCheck(n, a, ck) => {},
        Step::SettleClaim(n, h, ck, b) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_store_45<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_45(step),
    ensures
        s2.store == s.store,
{
    match step {
        Step::Adopt(n, v) => {},
        Step::Ack(n) => {},
        Step::BarrierScan(n, v, a, w, hs) => {},
        Step::LapseScan(n, v, m) => {},
        Step::Barrier(n, v) => {},
        Step::ReadDecide(n, a) => {},
        Step::ReadAnswer(n, a, w, l) => {},
        Step::Renew(n) => {},
        Step::StoreRenew(n, l, w, d) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_store_46<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_46(step),
    ensures
        s2.store == s.store,
{
    match step {
        Step::Begin(n, a, q) => {},
        Step::SendCall(n, a, q, j) => {},
        Step::Perform(d, key, j, br) => {},
        Step::EndCall(n, a, q, j, res) => {},
        Step::Query(n, a, q) => {},
        Step::AnswerStatus(d, key, j0, br) => {},
        Step::GotStatus(n, a, q, res) => {},
        Step::QueryTimeout(n, a, q) => {},
        _ => {},
    }
}

/// The faults of 4.8 other than Acquire's takeover: Crash, Restart, LoseDisk, Drop, DropNet, Skew
/// and DeployOther.
pub proof fn lemma_keeps_store_48<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        !in_41(step),
        !in_43_44(step),
        !in_45(step),
        !in_46(step),
        !(step is StoreReceive || step is Acquire || step is AcquireAll || step is Snapshot || step is Ship || step is Compact),
    ensures
        s2.store == s.store,
{
    match step {
        Step::Crash(n) => {},
        Step::Restart(n, o) => {},
        Step::LoseDisk(n) => {},
        Step::Drop(w) => {},
        Step::DropNet(x) => {},
        Step::Skew(n, o) => {},
        Step::DeployOther => {},
        _ => {},
    }
}

/// S-6 BatchWhole as a step property: a StoreReceive appends every part of its Append, or none.
pub proof fn theorem_s6<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        store_receive(c, s, s2, w, d),
    ensures
        s6_step(s, s2, w),
{
    if accepts(c, s, w) {
        assert forall|b: nat| #[trigger] s.store.contains_key(b) implies s2.store[b].log == (if w.parts.contains_key(b) {
            s.store[b].log.push(w.parts[b].r)
        } else {
            s.store[b].log
        }) by {}
    }
}

/// A run: an initial state followed by any number of steps.
pub open spec fn is_run<A>(c: Consts<A>, run: Seq<State<A>>) -> bool {
    &&& run.len() > 0
    &&& init(c, run[0])
    &&& forall|i: int| 0 <= i < run.len() - 1 ==> next(c, #[trigger] run[i], run[i + 1])
}

pub proof fn lemma_run_inv<A>(c: Consts<A>, run: Seq<State<A>>, i: int)
    requires
        is_run(c, run),
        0 <= i < run.len(),
    ensures
        inv(c, run[i]),
    decreases i,
{
    if i == 0 {
        theorem_init(c, run[0]);
    } else {
        lemma_run_inv(c, run, i - 1);
        assert(next(c, run[i - 1], run[(i - 1) + 1]));
        theorem_step(c, run[i - 1], run[i]);
    }
}

/// Every state of every run, of any length, for every value of the constants (any finite sets of
/// nodes and actors, any keys, principals, window, skew, MSG_BOUND, LEASE, CALL_TRIES, MAX_BATCH,
/// LOG_DESIGN, any digests and destinations, and any app), meets the safety core SC-1 to SC-6 for
/// every actor, SC-5(b) on the wire, and S-1(a), S-2(a) and S-3; every step keeps every actor's
/// log in place (SC-5(a)), and every StoreReceive lands whole or not at all (S-6).
pub proof fn theorem_runs<A>(c: Consts<A>, run: Seq<State<A>>)
    requires
        is_run(c, run),
    ensures
        forall|i: int| 0 <= i < run.len() ==> safety_core(c, #[trigger] run[i]),
        forall|i: int| 0 <= i < run.len() ==> sc5b_wire(#[trigger] run[i]),
        forall|i: int| 0 <= i < run.len() ==> s1a(c, #[trigger] run[i]) && s2a(run[i]) && s3(c, run[i]),
        forall|i: int| 0 <= i < run.len() - 1 ==> sc5a_step(#[trigger] run[i], run[i + 1]),
{
    assert forall|i: int| 0 <= i < run.len() implies safety_core(c, #[trigger] run[i]) && sc5b_wire(run[i]) && s1a(c, run[i])
        && s2a(run[i]) && s3(c, run[i]) by {
        lemma_run_inv(c, run, i);
        theorem_core(c, run[i]);
        theorem_wire_replies(c, run[i]);
        theorem_other(c, run[i]);
    }
    assert forall|i: int| 0 <= i < run.len() - 1 implies sc5a_step(#[trigger] run[i], run[i + 1]) by {
        assert(next(c, run[i], run[i + 1]));
        theorem_step_sc5a(c, run[i], run[i + 1]);
    }
}

// =====================================================================================
// 5.2 BR-1 BarrierMoves, both halves. The statement, then binv, the invariant that carries it,
// proved inductive alongside inv (theorem_binv_init, theorem_binv_step). No fact of binv reads a
// clock, so BR-1 rests on none (the clock-free copy proves it too).
// =====================================================================================

/// BR-1, the moves half, for a change answered by Barrier (4.5's answeredSeq): for every change v
/// with a ChangeAnswered(v, lens) answer, every actor a of the app and every position j of a's
/// log filled after that answer (j at least a's length then): store.log[a][j].cp >= v. With 3.8's
/// answeredSeq, which a Receipt of change v's record also sets, see br1_seq_moves (false, F9).
pub open spec fn br1_moves<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|v: nat, lens: Map<nat, nat>, a: nat, j: int|
        #![trigger s.answers.contains(Answer::ChangeAnswered(v, lens)), s.store[a].log[j]]
        s.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, a) && lens.contains_key(a) && lens[a] <= j
            && j < s.store[a].log.len() ==> s.store[a].log[j].cp >= v
}

/// BR-1, the refusals half, for a change answered by Barrier: every Refused(a, _, _, _, _, w)
/// answered after a ChangeAnswered(v) answer (v in the set its ghost answer records) has w >= v.
/// Stated, like the moves half, for the actors of the app. With 3.8's answeredSeq, see
/// br1_seq_refusals (false, F9).
pub open spec fn br1_refusals<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>, v: nat|
        #![trigger s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)), done.contains(v)]
        s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) && app_actor(c, a) && done.contains(v) ==> w >= v
}

/// A part that can still land: it names its actor's current epoch and next position (G-EPOCH,
/// G-POS; an epoch and a log length only grow).
pub open spec fn liveable<A>(s: State<A>, q: Part) -> bool {
    &&& s.store.contains_key(q.a)
    &&& q.e == s.store[q.a].epoch
    &&& q.p == s.store[q.a].log.len()
}

/// The part in node state x's slot for actor a.
pub open spec fn slot_part<A>(a: nat, x: ActSt<A>) -> Part {
    Part { a: a, e: x.epoch, p: (x.inflight->0).0, r: (x.inflight->0).1 }
}

/// The epoch record names its holder: the owner is the grantee of the current epoch, none at 0.
pub open spec fn owner_ok<A>(st: AStore<A>) -> bool {
    if st.epoch == 0 {
        st.owner is None
    } else {
        st.grantee.contains_key(st.epoch) && st.grantee[st.epoch] == st.owner
    }
}

/// Node n is up, and Recovering or Holder for a under a's current epoch.
pub open spec fn active_now<A>(s: State<A>, n: nat, a: nat) -> bool {
    &&& s.nodes.contains_key(n)
    &&& s.nodes[n].up
    &&& s.nodes[n].acts.contains_key(a)
    &&& s.store.contains_key(a)
    &&& active(s.nodes[n].acts[a])
    &&& s.nodes[n].acts[a].epoch == s.store[a].epoch
}

/// Every part for a that can still land, in an outbox, in the wire or in a slot, has cp >= v.
pub open spec fn parts_cp<A>(s: State<A>, a: nat, v: nat) -> bool {
    &&& forall|n: nat, q: Part|
        #![trigger s.nodes[n].outbox.contains(q)]
        s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q) && q.a == a && liveable(s, q) ==> q.r.cp >= v
    &&& forall|w: Append|
        #![trigger s.wire.contains(w)]
        s.wire.contains(w) && w.parts.contains_key(a) && liveable(s, w.parts[a]) ==> w.parts[a].r.cp >= v
    &&& forall|n: nat|
        #![trigger s.nodes[n].acts[a]]
        s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a) && s.nodes[n].acts[a].inflight is Some && liveable(
            s,
            slot_part(a, s.nodes[n].acts[a]),
        ) ==> (s.nodes[n].acts[a].inflight->0).1.cp >= v
}

/// Every node up and Recovering or Holder for a under a's current epoch is Recovering (so it
/// reads the control log before it stages anything, G-ADOPT) or has adopted v.
pub open spec fn holders_ok<A>(s: State<A>, a: nat, v: nat) -> bool {
    forall|m: nat| #[trigger] active_now(s, m, a) ==> s.nodes[m].acts[a].role == Role::Recovering || s.nodes[m].adopted >= v
}

/// The number of changes in the control actor's log.
pub open spec fn ctl_log_ver<A>(c: Consts<A>, s: State<A>) -> nat {
    fold(c, s.store[c.ctl].log).ver
}

/// Actor a is safe for change v: change v is in the control log, every part for a that can still
/// land carries cp >= v, and every node that can stage for a under its current epoch has adopted
/// v or is Recovering.
pub open spec fn safe<A>(c: Consts<A>, s: State<A>, v: nat, a: nat) -> bool {
    &&& s.store.contains_key(c.ctl)
    &&& ctl_log_ver(c, s) >= v
    &&& parts_cp(s, a, v)
    &&& holders_ok(s, a, v)
}

/// What an ack AdoptAck(m, w, H) of (a, e) still gives while e is a's current epoch.
pub open spec fn ack_holds<A>(s: State<A>, m: nat, w: nat, a: nat) -> bool {
    &&& active_now(s, m, a) ==> s.nodes[m].adopted >= w
    &&& parts_cp(s, a, w)
}

/// 5.4 fact 7, for every ack in the wire: each (a, e) in H names an epoch granted to the acking
/// node m, and while e is a's current epoch, m has adopted w if it still holds a, and every part
/// for a that can still land carries cp >= w.
pub open spec fn acks_ok<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|m: nat, w: nat, hs: Set<(nat, nat)>, a: nat, e: nat|
        #![trigger s.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((a, e))]
        s.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((a, e)) && app_actor(c, a) ==> {
            &&& s.store.contains_key(a)
            &&& s.store[a].grantee.contains_key(e)
            &&& s.store[a].grantee[e] == Some(m)
            &&& (e == s.store[a].epoch ==> ack_holds(s, m, w, a))
        }
}

/// 5.4 fact 7's last clause: every outbox part for an actor of the app has cp >= adopted.
pub open spec fn outbox_cp<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|n: nat, q: Part|
        #![trigger s.nodes[n].outbox.contains(q)]
        s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q) && !c.other.contains(q.a) ==> q.r.cp >= s.nodes[n].adopted
}

/// The parts that can still land are tracked by their node's slot: an outbox part that can land
/// is its up, Recovering or Holder node's slot and is not also in the wire; a wire part that can
/// land, while its node still holds its actor under that epoch, is the slot. (Stage fills only an
/// empty slot; G-SETTLE resends the slot's part; with F4's default Adopt clears a slot only when
/// it holds a part Adopt drops.)
pub open spec fn track_ok<A>(s: State<A>) -> bool {
    &&& forall|n: nat, q: Part|
        #![trigger s.nodes[n].outbox.contains(q)]
        s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q) && liveable(s, q) ==> {
            &&& active_now(s, n, q.a)
            &&& s.nodes[n].acts[q.a].inflight == Some((q.p, q.r))
            &&& !in_wire(s, q)
        }
    &&& forall|w: Append, b: nat|
        #![trigger s.wire.contains(w), w.parts.contains_key(b)]
        s.wire.contains(w) && w.parts.contains_key(b) && liveable(s, w.parts[b]) && active_now(s, w.n, b)
            ==> s.nodes[w.n].acts[b].inflight == Some((w.parts[b].p, w.parts[b].r))
}

/// Every count of the barrier scan is safe.
pub open spec fn counted_ok<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|n: nat, v: nat, a: nat|
        #![trigger s.nodes[n].counted.contains((v, a))]
        s.nodes.contains_key(n) && s.nodes[n].counted.contains((v, a)) && app_actor(c, a) ==> safe(c, s, v, a)
}

/// Every answered change v: every record put since has cp >= v, and every actor of the app is
/// still safe for v.
pub open spec fn answered_ok<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|v: nat, lens: Map<nat, nat>, a: nat|
        #![trigger s.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, a)]
        s.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, a) ==> {
            &&& s.store.contains_key(a)
            &&& lens.contains_key(a)
            &&& lens[a] <= s.store[a].log.len()
            &&& (forall|j: int| lens[a] <= j < s.store[a].log.len() ==> (#[trigger] s.store[a].log[j]).cp >= v)
            &&& safe(c, s, v, a)
        }
}

/// The invariant that carries BR-1 (read together with inv).
pub open spec fn binv<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> owner_ok(s.store[a])
    &&& outbox_cp(c, s)
    &&& track_ok(s)
    &&& acks_ok(c, s)
    &&& counted_ok(c, s)
    &&& answered_ok(c, s)
    &&& br1_refusals(c, s)
}

// ---- small lemmas

/// The number of changes only grows along a log.
pub proof fn lemma_ver_prefix<A>(c: Consts<A>, l: Seq<Rec>, l2: Seq<Rec>)
    requires
        is_prefix(l, l2),
    ensures
        fold(c, l).ver <= fold(c, l2).ver,
    decreases l2.len(),
{
    if l2.len() > l.len() {
        let l1 = l2.drop_last();
        assert(is_prefix(l, l1));
        lemma_ver_prefix(c, l, l1);
        assert(fold(c, l2) == apply(c, fold(c, l1), (l2.len() - 1) as nat, l2.last()));
    } else {
        assert(l =~= l2);
    }
}

/// What a node loads of an actor counts every change of its log (SC-6).
pub proof fn lemma_load_ver<A>(c: Consts<A>, st: AStore<A>)
    requires
        sc6_of(c, st),
    ensures
        vfold(c, load_of(st)).ver == fold(c, st.log).ver,
{
    lemma_load(c, st);
    lemma_view(c, load_of(st), st.log);
    assert(st.log.subrange(0, st.log.len() as int) =~= st.log);
}

/// A confirmed view counts at most the log's changes.
pub proof fn lemma_view_ver<A>(c: Consts<A>, v: View<A>, l: Seq<Rec>)
    requires
        view_ok(c, v, l),
    ensures
        vfold(c, v).ver <= fold(c, l).ver,
{
    lemma_view(c, v, l);
    lemma_ver_prefix(c, l.subrange(0, vlen(v) as int), l);
}

/// Every part of inv (outbox, wire, slot) names an epoch granted to its node and a position at
/// most the log's length; every Recovering or Holder node holds an epoch granted to it.
pub proof fn lemma_part_bound<A>(c: Consts<A>, s: State<A>, n: nat, q: Part)
    requires
        inv(c, s),
        part_ok(c, s, n, q),
    ensures
        q.e <= s.store[q.a].epoch,
        q.e >= 1,
        q.p <= s.store[q.a].log.len(),
        s.store[q.a].grantee[q.e] == Some(n),
{
    assert(actor_ok(c, s.store[q.a]));
}

pub proof fn lemma_slot_ok<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        has_act(s, n, a),
        act(s, n, a).inflight is Some,
    ensures
        part_ok(c, s, n, slot_part(a, act(s, n, a))),
        active(act(s, n, a)),
{
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, act(s, n, a), s.nodes[n].up));
}

pub proof fn lemma_active_grant<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        has_act(s, n, a),
        active(act(s, n, a)),
    ensures
        s.store[a].grantee.contains_key(act(s, n, a).epoch),
        s.store[a].grantee[act(s, n, a).epoch] == Some(n),
        1 <= act(s, n, a).epoch <= s.store[a].epoch,
{
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, act(s, n, a), s.nodes[n].up));
    assert(actor_ok(c, s.store[a]));
}

/// Only the grantee of a's current epoch is up and Recovering or Holder for a under it.
pub proof fn lemma_active_now_grantee<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        active_now(s, n, a),
    ensures
        s.store[a].grantee.contains_key(s.store[a].epoch),
        s.store[a].grantee[s.store[a].epoch] == Some(n),
{
    lemma_active_grant(c, s, n, a);
}

/// A part that can land, with node n's epoch for a granted to n, was built by n.
pub proof fn lemma_liveable_owner<A>(c: Consts<A>, s: State<A>, n: nat, n2: nat, q: Part)
    requires
        inv(c, s),
        part_ok(c, s, n2, q),
        liveable(s, q),
        s.store[q.a].grantee.contains_key(s.store[q.a].epoch),
        s.store[q.a].grantee[s.store[q.a].epoch] == Some(n),
    ensures
        n2 == n,
{
    lemma_part_bound(c, s, n2, q);
}

/// parts_cp is monotone in v.
pub proof fn lemma_parts_cp_weaken<A>(s: State<A>, a: nat, v: nat, v2: nat)
    requires
        parts_cp(s, a, v),
        v2 <= v,
    ensures
        parts_cp(s, a, v2),
{
}

// ---- frame lemmas

/// What binv reads of the store: logs, epochs, owners and grants.
pub open spec fn store_core_same<A>(s: State<A>, s2: State<A>) -> bool {
    &&& s2.store.dom() == s.store.dom()
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> {
            &&& s2.store[a].log == s.store[a].log
            &&& s2.store[a].epoch == s.store[a].epoch
            &&& s2.store[a].owner == s.store[a].owner
            &&& s2.store[a].grantee == s.store[a].grantee
        }
}

/// What binv reads of a node's state for one actor.
pub open spec fn act_core_same<A>(x: ActSt<A>, y: ActSt<A>) -> bool {
    &&& x.role == y.role
    &&& x.epoch == y.epoch
    &&& x.inflight == y.inflight
}

/// What binv reads of a node.
pub open spec fn node_core_same<A>(nd: NodeSt<A>, nd2: NodeSt<A>) -> bool {
    &&& nd2.up == nd.up
    &&& nd2.adopted == nd.adopted
    &&& nd2.outbox == nd.outbox
    &&& nd2.counted == nd.counted
    &&& nd2.acts.dom() == nd.acts.dom()
    &&& forall|b: nat| #[trigger] nd.acts.contains_key(b) ==> act_core_same(nd.acts[b], nd2.acts[b])
}

pub open spec fn nodes_core_same<A>(s: State<A>, s2: State<A>) -> bool {
    &&& s2.nodes.dom() == s.nodes.dom()
    &&& forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> node_core_same(s.nodes[n], s2.nodes[n])
}

pub proof fn lemma_liveable_same<A>(s: State<A>, s2: State<A>, q: Part)
    requires
        store_core_same(s, s2),
    ensures
        liveable(s2, q) == liveable(s, q),
{
    if s.store.contains_key(q.a) {
    } else {
        assert(!s2.store.contains_key(q.a));
    }
}

pub proof fn lemma_active_same<A>(s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        store_core_same(s, s2),
        nodes_core_same(s, s2),
    ensures
        active_now(s2, n, a) == active_now(s, n, a),
{
    if s.nodes.contains_key(n) {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        if s.nodes[n].acts.contains_key(a) {
            assert(act_core_same(s.nodes[n].acts[a], s2.nodes[n].acts[a]));
        }
        if s.store.contains_key(a) {
        }
    }
}

pub proof fn lemma_parts_cp_frame<A>(s: State<A>, s2: State<A>, a: nat, v: nat)
    requires
        parts_cp(s, a, v),
        store_core_same(s, s2),
        nodes_core_same(s, s2),
        s2.wire.subset_of(s.wire),
    ensures
        parts_cp(s2, a, v),
{
    assert forall|n: nat, q: Part|
        #![trigger s2.nodes[n].outbox.contains(q)]
        s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) && q.a == a && liveable(s2, q) implies q.r.cp >= v by {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        lemma_liveable_same(s, s2, q);
        assert(s.nodes[n].outbox.contains(q));
    }
    assert forall|w: Append|
        #![trigger s2.wire.contains(w)]
        s2.wire.contains(w) && w.parts.contains_key(a) && liveable(s2, w.parts[a]) implies w.parts[a].r.cp >= v by {
        lemma_liveable_same(s, s2, w.parts[a]);
        assert(s.wire.contains(w));
    }
    assert forall|n: nat|
        #![trigger s2.nodes[n].acts[a]]
        s2.nodes.contains_key(n) && s2.nodes[n].acts.contains_key(a) && s2.nodes[n].acts[a].inflight is Some && liveable(
            s2,
            slot_part(a, s2.nodes[n].acts[a]),
        ) implies (s2.nodes[n].acts[a].inflight->0).1.cp >= v by {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        assert(act_core_same(s.nodes[n].acts[a], s2.nodes[n].acts[a]));
        assert(slot_part(a, s2.nodes[n].acts[a]) == slot_part(a, s.nodes[n].acts[a]));
        lemma_liveable_same(s, s2, slot_part(a, s.nodes[n].acts[a]));
    }
}

pub proof fn lemma_holders_frame<A>(s: State<A>, s2: State<A>, a: nat, v: nat)
    requires
        holders_ok(s, a, v),
        store_core_same(s, s2),
        nodes_core_same(s, s2),
    ensures
        holders_ok(s2, a, v),
{
    assert forall|m: nat| #[trigger] active_now(s2, m, a) implies s2.nodes[m].acts[a].role == Role::Recovering
        || s2.nodes[m].adopted >= v by {
        lemma_active_same(s, s2, m, a);
        assert(active_now(s, m, a));
        assert(node_core_same(s.nodes[m], s2.nodes[m]));
        assert(act_core_same(s.nodes[m].acts[a], s2.nodes[m].acts[a]));
    }
}

pub proof fn lemma_safe_frame<A>(c: Consts<A>, s: State<A>, s2: State<A>, v: nat, a: nat)
    requires
        safe(c, s, v, a),
        store_core_same(s, s2),
        nodes_core_same(s, s2),
        s2.wire.subset_of(s.wire),
    ensures
        safe(c, s2, v, a),
{
    assert(s2.store[c.ctl].log == s.store[c.ctl].log);
    lemma_parts_cp_frame(s, s2, a, v);
    lemma_holders_frame(s, s2, a, v);
}

/// The general frame for binv: a step that keeps what binv reads (the store's logs, epochs,
/// owners and grants; each node's up flag, adopted, outbox and counts, and its role, epoch and
/// slot for each actor), whose wire Appends and acks only shrink, and whose new answers are no
/// ChangeAnswered and only refusals that meet BR-1, keeps binv.
pub proof fn lemma_bframe<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        binv(c, s),
        store_core_same(s, s2),
        nodes_core_same(s, s2),
        s2.wire.subset_of(s.wire),
        forall|m: nat, w: nat, hs: Set<(nat, nat)>|
            #[trigger] s2.net.contains(Net::AdoptAck(m, w, hs)) ==> s.net.contains(Net::AdoptAck(m, w, hs)),
        s.answers.subset_of(s2.answers),
        forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) ==> !(x is ChangeAnswered),
        br1_refusals(c, s2),
    ensures
        binv(c, s2),
{
    assert forall|a: nat| #[trigger] s2.store.contains_key(a) implies owner_ok(s2.store[a]) by {
        assert(s.store.contains_key(a));
    }
    assert forall|n: nat, q: Part|
        #![trigger s2.nodes[n].outbox.contains(q)]
        s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) && !c.other.contains(q.a) implies q.r.cp
        >= s2.nodes[n].adopted by {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        assert(s.nodes[n].outbox.contains(q));
    }
    assert forall|n: nat, q: Part|
        #![trigger s2.nodes[n].outbox.contains(q)]
        s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) && liveable(s2, q) implies {
            &&& active_now(s2, n, q.a)
            &&& s2.nodes[n].acts[q.a].inflight == Some((q.p, q.r))
            &&& !in_wire(s2, q)
        } by {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        lemma_liveable_same(s, s2, q);
        assert(s.nodes[n].outbox.contains(q));
        lemma_active_same(s, s2, n, q.a);
        assert(act_core_same(s.nodes[n].acts[q.a], s2.nodes[n].acts[q.a]));
        if in_wire(s2, q) {
            let w = choose|w: Append| #[trigger] s2.wire.contains(w) && w.parts.contains_key(q.a) && w.parts[q.a] == q;
            assert(s.wire.contains(w));
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(s.wire.contains(w));
        lemma_liveable_same(s, s2, w.parts[b]);
        lemma_active_same(s, s2, w.n, b);
        assert(node_core_same(s.nodes[w.n], s2.nodes[w.n]));
        assert(act_core_same(s.nodes[w.n].acts[b], s2.nodes[w.n].acts[b]));
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, a: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((a, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((a, e)) && app_actor(c, a) implies {
            &&& s2.store.contains_key(a)
            &&& s2.store[a].grantee.contains_key(e)
            &&& s2.store[a].grantee[e] == Some(m)
            &&& (e == s2.store[a].epoch ==> ack_holds(s2, m, w, a))
        } by {
        assert(s.net.contains(Net::AdoptAck(m, w, hs)));
        if e == s2.store[a].epoch {
            lemma_active_same(s, s2, m, a);
            if active_now(s2, m, a) {
                assert(node_core_same(s.nodes[m], s2.nodes[m]));
            }
            lemma_parts_cp_frame(s, s2, a, w);
        }
    }
    assert forall|n: nat, v: nat, a: nat|
        #![trigger s2.nodes[n].counted.contains((v, a))]
        s2.nodes.contains_key(n) && s2.nodes[n].counted.contains((v, a)) && app_actor(c, a) implies safe(c, s2, v, a) by {
        assert(node_core_same(s.nodes[n], s2.nodes[n]));
        assert(s.nodes[n].counted.contains((v, a)));
        lemma_safe_frame(c, s, s2, v, a);
    }
    assert forall|v: nat, lens: Map<nat, nat>, a: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, a)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, a) implies {
            &&& s2.store.contains_key(a)
            &&& lens.contains_key(a)
            &&& lens[a] <= s2.store[a].log.len()
            &&& (forall|j: int| lens[a] <= j < s2.store[a].log.len() ==> (#[trigger] s2.store[a].log[j]).cp >= v)
            &&& safe(c, s2, v, a)
        } by {
        assert(s.answers.contains(Answer::ChangeAnswered(v, lens)));
        assert(s.store.contains_key(a));
        lemma_safe_frame(c, s, s2, v, a);
    }
}

/// The frame for a step that changes no store, wire Append, ack, count or core node field, and
/// adds no ghost answer of BR-1: most steps of 4.3 to 4.6.
pub proof fn lemma_bframe_plain<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        binv(c, s),
        store_core_same(s, s2),
        nodes_core_same(s, s2),
        s2.wire.subset_of(s.wire),
        forall|m: nat, w: nat, hs: Set<(nat, nat)>|
            #[trigger] s2.net.contains(Net::AdoptAck(m, w, hs)) ==> s.net.contains(Net::AdoptAck(m, w, hs)),
        s.answers.subset_of(s2.answers),
        forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) ==> !(x is ChangeAnswered) && !(x is Refused),
    ensures
        binv(c, s2),
{
    assert forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>, v: nat|
        #![trigger s2.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)), done.contains(v)]
        s2.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) && app_actor(c, a) && done.contains(v) implies w >= v by {
        assert(s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)));
    }
    lemma_bframe(c, s, s2);
}

/// A state equal to s but for its answers, node memory, the wire's other messages and the parts of
/// the store binv does not read: the frame holds when nothing binv reads changes.
pub proof fn lemma_store_same_core<A>(s: State<A>, s2: State<A>)
    requires
        s2.store == s.store,
    ensures
        store_core_same(s, s2),
{
}

pub proof fn lemma_nodes_same_core<A>(s: State<A>, s2: State<A>)
    requires
        s2.nodes == s.nodes,
    ensures
        nodes_core_same(s, s2),
{
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies node_core_same(s.nodes[n], s2.nodes[n]) by {
        assert forall|b: nat| #[trigger] s.nodes[n].acts.contains_key(b) implies act_core_same(s.nodes[n].acts[b], s2.nodes[n].acts[b]) by {}
    }
}

/// Node n's new state keeps what binv reads.
pub proof fn lemma_node_core<A>(s: State<A>, n: nat, nd2: NodeSt<A>)
    requires
        s.nodes.contains_key(n),
        node_core_same(s.nodes[n], nd2),
    ensures
        nodes_core_same(s, with_node(s, n, nd2)),
{
    let s2 = with_node(s, n, nd2);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies node_core_same(s.nodes[m], s2.nodes[m]) by {
        if m != n {
            assert(s2.nodes[m] == s.nodes[m]);
            assert forall|b: nat| #[trigger] s.nodes[m].acts.contains_key(b) implies act_core_same(s.nodes[m].acts[b], s2.nodes[m].acts[b]) by {}
        }
    }
}

/// Node n's state for actor a changes, keeping its role, epoch and slot.
pub proof fn lemma_act_core<A>(s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        s.nodes.contains_key(n),
        s.nodes[n].acts.contains_key(a),
        act_core_same(s.nodes[n].acts[a], y),
    ensures
        nodes_core_same(s, with_act(s, n, a, y)),
{
    let nd = s.nodes[n];
    let nd2 = NodeSt { acts: nd.acts.insert(a, y), ..nd };
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|b: nat| #[trigger] nd.acts.contains_key(b) implies act_core_same(nd.acts[b], nd2.acts[b]) by {}
    lemma_node_core(s, n, nd2);
}

// ---- staging

/// Staging a part (stage of section 4) by node n, up and Recovering or Holder for a with an empty
/// slot, with cp = cp_of, keeps binv when n is Holder of a, or has just passed G-ADOPT.
#[verifier::spinoff_prover]
pub proof fn lemma_bstage<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec)
    requires
        inv(c, s),
        binv(c, s),
        has_act(s, n, a),
        s.nodes[n].up,
        act_core_same(act(s, n, a), y),
        y.inflight is None,
        active(y),
        r.cp == cp_of(c, s, n, a),
        y.role == Role::Holder || g_adopt(c, s, n, a),
    ensures
        binv(c, staged(s, n, a, y, r)),
{
    let s2 = staged(s, n, a, y, r);
    let x = act(s, n, a);
    let nd = s.nodes[n];
    let p = vlen(y.view);
    let q = Part { a: a, e: y.epoch, p: p, r: r };
    let y2 = ActSt { inflight: Some((p, r)), ..y };
    let nd2 = s2.nodes[n];
    assert(nd2.outbox == nd.outbox.insert(q));
    assert(nd2.acts == nd.acts.insert(a, y2));
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.net == s.net);
    assert(s2.answers == s.answers);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    lemma_active_grant(c, s, n, a);
    // n's other actors are unchanged; so is every other node
    assert forall|m: nat, b: nat| s.nodes.contains_key(m) && (m != n || b != a) && s.nodes[m].acts.contains_key(b)
        implies #[trigger] s2.nodes[m].acts[b] == s.nodes[m].acts[b] by {}
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {
        if m == n && b == a {
        } else if s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    // when q can land, n holds a under the current epoch, and nothing else for a can land
    if liveable(s, q) {
        assert(active_now(s, n, a));
        assert forall|w: Append| #[trigger] s.wire.contains(w) && w.parts.contains_key(a) implies !liveable(s, w.parts[a]) by {
            if liveable(s, w.parts[a]) {
                assert(append_ok(c, s, w));
                assert(part_ok(c, s, w.n, w.parts[a]));
                lemma_liveable_owner(c, s, n, w.n, w.parts[a]);
                assert(s.nodes[w.n].acts[a].inflight == Some((w.parts[a].p, w.parts[a].r)));
            }
        }
        assert(!in_wire(s, q));
    }
    // no outbox part of n for a can land: it would be in n's slot, which is empty
    assert forall|q2: Part| #[trigger] nd.outbox.contains(q2) && q2.a == a implies !liveable(s, q2) by {
        if liveable(s, q2) {
            assert(s.nodes[n].acts[q2.a].inflight == Some((q2.p, q2.r)));
        }
    }
    // outbox_cp
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        if m == n && q2 == q {
        } else {
            assert(s.nodes[m].outbox.contains(q2));
        }
    }
    // track_ok
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        if m == n && q2 == q {
            assert(liveable(s, q));
        } else {
            assert(s.nodes[m].outbox.contains(q2));
            assert(active_now(s, m, q2.a));
            if m == n {
                assert(q2.a != a);
            }
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
        assert(s.nodes[w.n].acts[b].inflight == Some((w.parts[b].p, w.parts[b].r)));
        if w.n == n && b == a {
            assert(x.inflight is Some);
        }
    }
    // parts_cp, for a: the new part, and n's slot, which is the new part
    assert forall|v: nat| #[trigger] parts_cp(s, a, v) && (liveable(s, q) ==> r.cp >= v) implies parts_cp(s2, a, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == a && liveable(s2, q2) implies q2.r.cp >= v by {
            if !(m == n && q2 == q) {
                assert(s.nodes[m].outbox.contains(q2));
            }
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(a) && liveable(s2, w.parts[a]) implies w.parts[a].r.cp >= v by {
            assert(s.wire.contains(w));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[a]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(a) && s2.nodes[m].acts[a].inflight is Some && liveable(
                s2,
                slot_part(a, s2.nodes[m].acts[a]),
            ) implies (s2.nodes[m].acts[a].inflight->0).1.cp >= v by {
            if m == n {
                assert(slot_part(a, s2.nodes[m].acts[a]) == q);
            } else {
                assert(s2.nodes[m].acts[a] == s.nodes[m].acts[a]);
            }
        }
    }
    // parts_cp, for any other actor: unchanged
    assert forall|b: nat, v: nat| b != a && #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            assert(s.wire.contains(w));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    // holders_ok: unchanged, as roles, epochs and adopted are
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
            if m == n && b == a {
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
            }
        }
    }
    // the new part's cp for a safe v: n is Holder (adopted >= v), or has read the control log
    assert forall|v: nat| #[trigger] safe(c, s, v, a) && liveable(s, q) && !c.other.contains(a) implies r.cp >= v by {
        assert(active_now(s, n, a));
        assert(holders_ok(s, a, v));
        if y.role == Role::Holder {
        } else {
            assert(actor_ok(c, s.store[c.ctl]));
            lemma_load_ver(c, s.store[c.ctl]);
        }
    }
    // acks_ok
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
            if b == a {
                if liveable(s, q) {
                    assert(m == n);
                }
            }
        }
    }
    // counted_ok
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    // answered_ok
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// A loaded Holder staging a kernel record keeps binv.
pub proof fn lemma_bstage_kernel<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, op: Op)
    requires
        inv(c, s),
        binv(c, s),
        holder(s, n, a),
        stage_kernel(c, s, s2, n, a, op),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let r = build(c, s, n, a, kernel_key(op), None, op, None);
    lemma_bstage(c, s, n, a, x, r);
}

// ---- binv: helpers for the steps

/// A node whose new state keeps up, adopted, outbox, counts and acts keeps what binv reads.
pub proof fn lemma_node_mem_core<A>(nd: NodeSt<A>, nd2: NodeSt<A>)
    requires
        nd2.up == nd.up,
        nd2.adopted == nd.adopted,
        nd2.outbox == nd.outbox,
        nd2.counted == nd.counted,
        nd2.acts == nd.acts,
    ensures
        node_core_same(nd, nd2),
{
    assert forall|b: nat| #[trigger] nd.acts.contains_key(b) implies act_core_same(nd.acts[b], nd2.acts[b]) by {}
}

/// A step that changes only node memory binv does not read, and adds wire messages other than
/// acks and answers other than BR-1's ghost answers, keeps binv.
pub proof fn lemma_bmem<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        binv(c, s),
        s2.store == s.store,
        s2.wire == s.wire,
        s2.nodes.dom() =~= s.nodes.dom(),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> {
            &&& s2.nodes[n].up == s.nodes[n].up
            &&& s2.nodes[n].adopted == s.nodes[n].adopted
            &&& s2.nodes[n].outbox == s.nodes[n].outbox
            &&& s2.nodes[n].counted == s.nodes[n].counted
            &&& s2.nodes[n].acts == s.nodes[n].acts
        },
        forall|m: nat, w: nat, hs: Set<(nat, nat)>|
            #[trigger] s2.net.contains(Net::AdoptAck(m, w, hs)) ==> s.net.contains(Net::AdoptAck(m, w, hs)),
        s.answers.subset_of(s2.answers),
        forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) ==> !(x is ChangeAnswered) && !(x is Refused),
    ensures
        binv(c, s2),
{
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies node_core_same(s.nodes[n], s2.nodes[n]) by {
        lemma_node_mem_core(s.nodes[n], s2.nodes[n]);
    }
    lemma_bframe_plain(c, s, s2);
}

/// A refusal answered by node n, Holder of a under a's current epoch (G-FRESH), meets BR-1: for
/// every change answered, a is safe, so n has adopted it.
pub proof fn lemma_refused_new<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        holder(s, n, a),
        s.store[a].epoch == act(s, n, a).epoch,
    ensures
        app_actor(c, a) ==> forall|v: nat| #[trigger] answered_set(s).contains(v) ==> s.nodes[n].adopted >= v,
{
    if app_actor(c, a) {
        assert forall|v: nat| #[trigger] answered_set(s).contains(v) implies s.nodes[n].adopted >= v by {
            let fs = s.answers.filter(|x: Answer| x is ChangeAnswered);
            let x = choose|x: Answer| #[trigger] fs.contains(x) && x->ChangeAnswered_0 == v;
            assert(fs.contains(x));
            let lens = x->ChangeAnswered_1;
            assert(x == Answer::ChangeAnswered(v, lens));
            assert(s.answers.contains(Answer::ChangeAnswered(v, lens)));
            assert(safe(c, s, v, a));
            assert(active_now(s, n, a));
            assert(holders_ok(s, a, v));
        }
    }
}

/// Adding that refusal to a state s1 that keeps what binv reads of s.
pub proof fn lemma_b_refuse<A>(c: Consts<A>, s: State<A>, s1: State<A>, n: nat, a: nat, k: Key, f: Fp, p: nat)
    requires
        inv(c, s),
        binv(c, s),
        binv(c, s1),
        holder(s, n, a),
        s.store[a].epoch == act(s, n, a).epoch,
    ensures
        binv(c, with_answer(s1, Some(refused_answer(c, s, n, a, k, f, p)))),
{
    let s2 = with_answer(s1, Some(refused_answer(c, s, n, a, k, f, p)));
    lemma_refused_new(c, s, n, a);
    assert forall|a2: nat, k2: Key, f2: Fp, p2: nat, t2: int, w2: nat, done2: Set<nat>, nm2: Set<nat>, v: nat|
        #![trigger s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)), done2.contains(v)]
        s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)) && app_actor(c, a2) && done2.contains(v) implies w2
        >= v by {
        if s1.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)) {
        } else {
            assert(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2) == refused_answer(c, s, n, a, k, f, p));
        }
    }
    lemma_store_same_core(s1, s2);
    lemma_nodes_same_core(s1, s2);
    lemma_bframe(c, s1, s2);
}

/// Node n's state for a changes from x to y with the same epoch; its role stays or becomes
/// Follower, and its slot stays or empties. When anything changes, n has no part for a that can
/// land in its outbox, nor, if it stays Recovering or Holder, in the wire.
#[verifier::spinoff_prover]
pub proof fn lemma_bquiet<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        inv(c, s),
        binv(c, s),
        has_act(s, n, a),
        y.epoch == act(s, n, a).epoch,
        y.role == act(s, n, a).role || y.role == Role::Follower,
        y.inflight == act(s, n, a).inflight || y.inflight is None,
        !act_core_same(act(s, n, a), y) ==> forall|q: Part| #[trigger] s.nodes[n].outbox.contains(q) && q.a == a ==> !liveable(s, q),
        !act_core_same(act(s, n, a), y) && active(y) ==> forall|w: Append|
            #[trigger] s.wire.contains(w) && w.n == n && w.parts.contains_key(a) ==> !liveable(s, w.parts[a]),
    ensures
        binv(c, with_act(s, n, a, y)),
{
    let s2 = with_act(s, n, a, y);
    let x = act(s, n, a);
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, b: nat| s.nodes.contains_key(m) && (m != n || b != a) && s.nodes[m].acts.contains_key(b)
        implies #[trigger] s2.nodes[m].acts[b] == s.nodes[m].acts[b] by {}
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].outbox == s.nodes[m].outbox && s2.nodes[m].up
        == s.nodes[m].up && s2.nodes[m].adopted == s.nodes[m].adopted && s2.nodes[m].counted == s.nodes[m].counted by {}
    // active_now only shrinks, and where it holds, the role and the slot are kept
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) implies active_now(s, m, b) && s2.nodes[m].acts[b].role
        == s.nodes[m].acts[b].role by {
        if m == n && b == a {
            assert(active(y));
        } else {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    // owner_ok, outbox_cp
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    // track_ok
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        assert(active_now(s, m, q2.a));
        if m == n && q2.a == a {
            assert(act_core_same(x, y));
        } else {
            assert(s2.nodes[m].acts[q2.a] == s.nodes[m].acts[q2.a]);
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
        if w.n == n && b == a {
            assert(active(y));
            assert(act_core_same(x, y));
        } else {
            assert(s2.nodes[w.n].acts[b] == s.nodes[w.n].acts[b]);
        }
    }
    // parts_cp: every part of s2 is a part of s
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            assert(s.wire.contains(w));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            if m == n && b == a {
                assert(y.inflight == x.inflight);
                assert(s.nodes[m].acts[b] == x);
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
            }
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// Recover makes n Holder of a after G-ADOPT, with the same epoch and an empty slot.
#[verifier::spinoff_prover]
pub proof fn lemma_bholder<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        inv(c, s),
        binv(c, s),
        has_act(s, n, a),
        s.nodes[n].up,
        act(s, n, a).role == Role::Recovering,
        y.role == Role::Holder,
        y.epoch == act(s, n, a).epoch,
        y.inflight == act(s, n, a).inflight,
        g_adopt(c, s, n, a),
    ensures
        binv(c, with_act(s, n, a, y)),
{
    let s2 = with_act(s, n, a, y);
    let x = act(s, n, a);
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, b: nat| s.nodes.contains_key(m) && (m != n || b != a) && s.nodes[m].acts.contains_key(b)
        implies #[trigger] s2.nodes[m].acts[b] == s.nodes[m].acts[b] by {}
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].outbox == s.nodes[m].outbox && s2.nodes[m].up
        == s.nodes[m].up && s2.nodes[m].adopted == s.nodes[m].adopted && s2.nodes[m].counted == s.nodes[m].counted by {}
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {
        if !(m == n && b == a) && s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        if !(m == n && q2.a == a) {
            assert(s2.nodes[m].acts[q2.a] == s.nodes[m].acts[q2.a]);
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
        if !(w.n == n && b == a) {
            assert(s2.nodes[w.n].acts[b] == s.nodes[w.n].acts[b]);
        }
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            assert(s.wire.contains(w));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            if m == n && b == a {
                assert(s.nodes[m].acts[b] == x);
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
            }
        }
    }
    // the new Holder has read the control log, so it has adopted every change in it
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) && app_actor(c, b) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
            if m == n && b == a {
                assert(actor_ok(c, s.store[c.ctl]));
                lemma_load_ver(c, s.store[c.ctl]);
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
                assert(holders_ok(s, b, v));
            }
        }
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// G-SETTLE: Sync sends node n's slot part for a again, while a's epoch is n's and the part is not
/// in n's outbox.
#[verifier::spinoff_prover]
pub proof fn lemma_bresend<A>(c: Consts<A>, s: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        has_act(s, n, a),
        act(s, n, a).inflight is Some,
        !s.nodes[n].outbox.contains(slot_part(a, act(s, n, a))),
    ensures
        binv(c, with_wire(s, Append { n: n, parts: Map::<nat, Part>::empty().insert(a, slot_part(a, act(s, n, a))) })),
{
    let q = slot_part(a, act(s, n, a));
    let w0 = Append { n: n, parts: Map::<nat, Part>::empty().insert(a, q) };
    let s2 = with_wire(s, w0);
    assert(w0.parts.contains_key(a) && w0.parts[a] == q);
    assert forall|b: nat| #[trigger] w0.parts.contains_key(b) implies b == a by {}
    assert(s2.store == s.store);
    assert(s2.nodes == s.nodes);
    // outbox_cp, owner_ok: unchanged
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
    }
    // track_ok
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        if in_wire(s2, q2) {
            let w = choose|w: Append| #[trigger] s2.wire.contains(w) && w.parts.contains_key(q2.a) && w.parts[q2.a] == q2;
            if w == w0 {
                assert(q2 == q);
                // q2 is in an outbox and can land, so it is its node's slot: node n's slot for a
                lemma_slot_ok(c, s, n, a);
                lemma_part_bound(c, s, n, q);
                assert(node_ok_of(c, s, m, s.nodes[m]));
                assert(part_ok(c, s, m, q2));
                lemma_part_bound(c, s, m, q2);
                assert(m == n);
            } else {
                assert(s.wire.contains(w));
            }
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        if w == w0 {
            assert(b == a);
        } else {
            assert(s.wire.contains(w));
        }
    }
    // parts_cp: the new wire part is n's slot part
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            if w == w0 {
                assert(b == a);
                assert(s.nodes[n].acts[a] == act(s, n, a));
            } else {
                assert(s.wire.contains(w));
            }
        }
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
            assert(active_now(s2, m, b) == active_now(s, m, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(safe(c, s, v, b));
        lemma_holders_same(s, s2, b, v);
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
        lemma_holders_same(s, s2, b, v);
    }
}

/// holders_ok reads only the store and the nodes.
pub proof fn lemma_holders_same<A>(s: State<A>, s2: State<A>, a: nat, v: nat)
    requires
        holders_ok(s, a, v),
        s2.store == s.store,
        s2.nodes == s.nodes,
    ensures
        holders_ok(s2, a, v),
{
    assert forall|m: nat| #[trigger] active_now(s2, m, a) implies s2.nodes[m].acts[a].role == Role::Recovering
        || s2.nodes[m].adopted >= v by {
        assert(active_now(s, m, a));
    }
}

// ---- binv: the steps that move parts, take over, adopt, ack, count and answer

/// Flush moves parts from node n's outbox to the wire, unchanged.
#[verifier::spinoff_prover]
pub proof fn lemma_b_flush<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, parts: Map<nat, Part>)
    requires
        inv(c, s),
        binv(c, s),
        flush(c, s, s2, n, parts),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let w0 = Append { n: n, parts: parts };
    let ob2 = nd.outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q));
    assert(s2.store == s.store);
    assert(s2.net == s.net);
    assert(s2.answers == s.answers);
    assert(s2.wire == s.wire.insert(w0));
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].outbox == ob2);
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].acts == s.nodes[m].acts && s2.nodes[m].up
        == s.nodes[m].up && s2.nodes[m].adopted == s.nodes[m].adopted && s2.nodes[m].counted == s.nodes[m].counted
        && s2.nodes[m].outbox.subset_of(s.nodes[m].outbox) by {}
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {}
    // the new Append's parts are outbox parts of n
    assert forall|b: nat| #[trigger] parts.contains_key(b) implies nd.outbox.contains(parts[b]) && parts[b].a == b by {}
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        if in_wire(s2, q2) {
            let w = choose|w: Append| #[trigger] s2.wire.contains(w) && w.parts.contains_key(q2.a) && w.parts[q2.a] == q2;
            if w == w0 {
                // a flushed part leaves the outbox, and a part that can land is in one outbox only
                assert(nd.outbox.contains(q2));
                assert(node_ok_of(c, s, m, s.nodes[m]));
                assert(node_ok_of(c, s, n, nd));
                lemma_part_bound(c, s, m, q2);
                lemma_part_bound(c, s, n, q2);
                assert(m == n);
            } else {
                assert(s.wire.contains(w));
            }
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        if w == w0 {
            assert(nd.outbox.contains(parts[b]));
        } else {
            assert(s.wire.contains(w));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            if w == w0 {
                assert(nd.outbox.contains(parts[b]));
                assert(s.nodes[n].outbox.contains(parts[b]));
            } else {
                assert(s.wire.contains(w));
            }
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// After StoreReceive appends a part for b, no part for b can land: every part's position is at
/// most the log's length before the append.
pub proof fn lemma_sr_dead<A>(c: Consts<A>, s: State<A>, w: Append, d: bool, b: nat, q: Part)
    requires
        inv(c, s),
        s.wire.contains(w),
        accepts(c, s, w),
        w.parts.contains_key(b),
        q.a == b,
        q.p <= s.store[b].log.len(),
    ensures
        !liveable(sr_state(s, w, d), q),
{
    lemma_sr_store(c, s, w, d);
}

/// StoreReceive, accepted: what it keeps of the nodes.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr_nodes<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        sr_state(s, w0, d).wire == s.wire,
        sr_state(s, w0, d).nodes.dom() =~= s.nodes.dom(),
        forall|m: nat| #[trigger] s.nodes.contains_key(m) ==> sr_state(s, w0, d).nodes[m].outbox == s.nodes[m].outbox
            && sr_state(s, w0, d).nodes[m].up == s.nodes[m].up && sr_state(s, w0, d).nodes[m].adopted == s.nodes[m].adopted
            && sr_state(s, w0, d).nodes[m].counted == s.nodes[m].counted && sr_state(s, w0, d).nodes[m].acts.dom()
            == s.nodes[m].acts.dom(),
        forall|m: nat, b: nat| s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) ==> {
            let x = s.nodes[m].acts[b];
            let y = #[trigger] sr_state(s, w0, d).nodes[m].acts[b];
            &&& y.role == x.role
            &&& y.epoch == x.epoch
            &&& (y.inflight == x.inflight || (w0.parts.contains_key(b) && y.inflight is None))
            &&& (!w0.parts.contains_key(b) ==> y == x)
        },
{
    let s2 = sr_state(s, w0, d);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].outbox == s.nodes[m].outbox && s2.nodes[m].up
        == s.nodes[m].up && s2.nodes[m].adopted == s.nodes[m].adopted && s2.nodes[m].counted == s.nodes[m].counted
        && s2.nodes[m].acts.dom() == s.nodes[m].acts.dom() by {
        if m == w0.n {
            assert(s2.nodes[m].acts.dom() =~= s.nodes[m].acts.dom());
        }
    }
}

/// StoreReceive, accepted: the store, and which parts can still land.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr_bounds<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        sr_state(s, w0, d).store.dom() == s.store.dom(),
        forall|b: nat| #[trigger] s.store.contains_key(b) ==> sr_state(s, w0, d).store[b].epoch == s.store[b].epoch
            && sr_state(s, w0, d).store[b].owner == s.store[b].owner && sr_state(s, w0, d).store[b].grantee == s.store[b].grantee
            && (w0.parts.contains_key(b) ==> sr_state(s, w0, d).store[b].log == s.store[b].log.push(w0.parts[b].r)) && (
            !w0.parts.contains_key(b) ==> sr_state(s, w0, d).store[b].log == s.store[b].log),
        forall|q2: Part| #[trigger] liveable(sr_state(s, w0, d), q2) && w0.parts.contains_key(q2.a) ==> q2.p > s.store[q2.a].log.len(),
        forall|q2: Part| !w0.parts.contains_key(q2.a) ==> #[trigger] liveable(sr_state(s, w0, d), q2) == liveable(s, q2),
        forall|m: nat, q2: Part| #[trigger] s.nodes[m].outbox.contains(q2) && s.nodes.contains_key(m) ==> q2.p
            <= s.store[q2.a].log.len() && s.store.contains_key(q2.a),
        forall|w: Append, b: nat| #[trigger] s.wire.contains(w) && #[trigger] w.parts.contains_key(b) ==> w.parts[b].p
            <= s.store[b].log.len() && w.parts[b].a == b,
        forall|m: nat, b: nat| s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) && (#[trigger] s.nodes[m].acts[b]).inflight
            is Some && s.store.contains_key(b) ==> (s.nodes[m].acts[b].inflight->0).0 <= s.store[b].log.len(),
{
    let s2 = sr_state(s, w0, d);
    lemma_sr_store(c, s, w0, d);
    assert forall|b: nat| #[trigger] s.store.contains_key(b) implies s2.store[b].epoch == s.store[b].epoch && s2.store[b].owner
        == s.store[b].owner && s2.store[b].grantee == s.store[b].grantee && (w0.parts.contains_key(b) ==> s2.store[b].log
        == s.store[b].log.push(w0.parts[b].r)) && (!w0.parts.contains_key(b) ==> s2.store[b].log == s.store[b].log) by {}
    assert forall|q2: Part| #[trigger] liveable(s2, q2) && w0.parts.contains_key(q2.a) implies q2.p > s.store[q2.a].log.len() by {}
    assert forall|q2: Part| !w0.parts.contains_key(q2.a) implies #[trigger] liveable(s2, q2) == liveable(s, q2) by {}
    assert forall|m: nat, q2: Part| #[trigger] s.nodes[m].outbox.contains(q2) && s.nodes.contains_key(m) implies q2.p
        <= s.store[q2.a].log.len() && s.store.contains_key(q2.a) by {
        assert(node_ok_of(c, s, m, s.nodes[m]));
        assert(part_ok(c, s, m, q2));
    }
    assert forall|w: Append, b: nat| #[trigger] s.wire.contains(w) && #[trigger] w.parts.contains_key(b) implies w.parts[b].p
        <= s.store[b].log.len() && w.parts[b].a == b by {
        assert(append_ok(c, s, w));
        assert(part_ok(c, s, w.n, w.parts[b]));
    }
    assert forall|m: nat, b: nat| s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) && (#[trigger] s.nodes[m].acts[b]).inflight
        is Some && s.store.contains_key(b) implies (s.nodes[m].acts[b].inflight->0).0 <= s.store[b].log.len() by {
        lemma_slot_ok(c, s, m, b);
    }
}

/// StoreReceive, accepted: owner_ok, outbox_cp and track_ok.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr_track<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        binv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        forall|b: nat| #[trigger] sr_state(s, w0, d).store.contains_key(b) ==> owner_ok(sr_state(s, w0, d).store[b]),
        outbox_cp(c, sr_state(s, w0, d)),
        track_ok(sr_state(s, w0, d)),
        forall|m: nat, b: nat| #[trigger] active_now(sr_state(s, w0, d), m, b) == active_now(s, m, b),
{
    let s2 = sr_state(s, w0, d);
    lemma_b_sr_nodes(c, s, w0, d);
    lemma_b_sr_bounds(c, s, w0, d);
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {
        if s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) {
            assert(s2.nodes[m].acts[b].role == s.nodes[m].acts[b].role);
        }
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies owner_ok(s2.store[b]) by {
        assert(s.store.contains_key(b));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        assert(!w0.parts.contains_key(q2.a));
        assert(liveable(s, q2));
        assert(s2.nodes[m].acts[q2.a] == s.nodes[m].acts[q2.a]);
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(w.parts[b].a == b);
        assert(!w0.parts.contains_key(b));
        assert(liveable(s, w.parts[b]));
        assert(s2.nodes[w.n].acts[b] == s.nodes[w.n].acts[b]);
    }
}

/// StoreReceive, accepted: every safe count and every ack's parts stay safe.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr_safe<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        binv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) ==> parts_cp(sr_state(s, w0, d), b, v),
        forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) ==> safe(c, sr_state(s, w0, d), v, b),
{
    let s2 = sr_state(s, w0, d);
    lemma_b_sr_nodes(c, s, w0, d);
    lemma_b_sr_bounds(c, s, w0, d);
    lemma_b_sr_track(c, s, w0, d);
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            assert(w.parts[b].a == b);
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            if w0.parts.contains_key(b) {
                assert(s.nodes[m].acts[b].inflight is Some);
                assert(s2.nodes[m].acts[b].inflight == s.nodes[m].acts[b].inflight);
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
            }
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    // the control log only grows
    assert(s.store.contains_key(c.ctl) ==> ctl_log_ver(c, s2) >= ctl_log_ver(c, s)) by {
        if s.store.contains_key(c.ctl) {
            let l = s.store[c.ctl].log;
            let l2 = s2.store[c.ctl].log;
            if w0.parts.contains_key(c.ctl) {
                assert(l2 == l.push(w0.parts[c.ctl].r));
                assert forall|i: int| 0 <= i < l.len() implies l[i] == l2[i] by {}
            } else {
                assert(l2 == l);
            }
            assert(is_prefix(l, l2));
            lemma_ver_prefix(c, l, l2);
        }
    }
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {}
}

/// StoreReceive, accepted: it adds no ack and no ghost answer of BR-1.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr_adds<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        forall|m: nat, w: nat, hs: Set<(nat, nat)>|
            #[trigger] sr_state(s, w0, d).net.contains(Net::AdoptAck(m, w, hs)) ==> s.net.contains(Net::AdoptAck(m, w, hs)),
        forall|x: Answer| #[trigger] sr_state(s, w0, d).answers.contains(x) && !s.answers.contains(x) ==> !(x is ChangeAnswered)
            && !(x is Refused),
        s.answers.subset_of(sr_state(s, w0, d).answers),
{
    let s2 = sr_state(s, w0, d);
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>| #[trigger] s2.net.contains(Net::AdoptAck(m, w, hs)) implies s.net.contains(
        Net::AdoptAck(m, w, hs),
    ) by {
        if !s.net.contains(Net::AdoptAck(m, w, hs)) {
            assert(sr_net(s, w0, d).contains(Net::AdoptAck(m, w, hs)));
            let b2 = choose|b2: nat| #![auto] w0.parts.dom().filter(|b2: nat| sr_net_of(s, w0, d, b2)).contains(b2)
                && Net::AdoptAck(m, w, hs) == reply_net(w0.parts[b2].r)->0;
            assert(sr_net_of(s, w0, d, b2));
        }
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) implies !(x is ChangeAnswered) && !(
    x is Refused) by {
        assert(sr_answers(s, w0, d).contains(x));
        let b2 = choose|b2: nat| #![auto] w0.parts.dom().filter(|b2: nat| sr_confirmed(s, w0, d, b2)).contains(b2) && x
            == answer_of(b2, w0.parts[b2].p, w0.parts[b2].r)->0;
        assert(sr_confirmed(s, w0, d, b2));
    }
}

/// StoreReceive, accepted.
#[verifier::spinoff_prover]
pub proof fn lemma_b_sr<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        binv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        binv(c, sr_state(s, w0, d)),
{
    let s2 = sr_state(s, w0, d);
    lemma_b_sr_nodes(c, s, w0, d);
    lemma_b_sr_bounds(c, s, w0, d);
    lemma_b_sr_track(c, s, w0, d);
    lemma_b_sr_safe(c, s, w0, d);
    lemma_b_sr_adds(c, s, w0, d);
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        assert(s.net.contains(Net::AdoptAck(m, w, hs)));
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    // answered_ok: the record appended for b could land, so its cp is at least every safe v
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(s.answers.contains(Answer::ChangeAnswered(v, lens)));
        assert(safe(c, s, v, b));
        assert forall|j: int| lens[b] <= j < s2.store[b].log.len() implies (#[trigger] s2.store[b].log[j]).cp >= v by {
            if j < s.store[b].log.len() {
                assert(s2.store[b].log[j] == s.store[b].log[j]);
            } else {
                assert(w0.parts.contains_key(b));
                assert(s2.store[b].log[j] == w0.parts[b].r);
                assert(w0.parts[b].a == b);
                assert(parts_cp(s, b, v));
            }
        }
    }
    assert forall|a2: nat, k2: Key, f2: Fp, p2: nat, t2: int, w2: nat, done2: Set<nat>, nm2: Set<nat>, v: nat|
        #![trigger s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)), done2.contains(v)]
        s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)) && app_actor(c, a2) && done2.contains(v) implies w2
        >= v by {
        assert(s.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)));
    }
}

/// A takeover's grant of b's next epoch (Acquire, AcquireAll, the seal): nothing for b can land
/// any more, and only the new holder, Recovering, holds b under the new epoch.
pub open spec fn bumped_ok<A>(s: State<A>, s2: State<A>, b: nat) -> bool {
    &&& s2.store[b].epoch == s.store[b].epoch + 1
    &&& s2.store[b].log == s.store[b].log
    &&& forall|e: nat| #[trigger] s.store[b].grantee.contains_key(e) ==> s2.store[b].grantee.contains_key(e) && s2.store[b].grantee[e]
        == s.store[b].grantee[e]
}

/// Acquire and AcquireAll: the actors whose epoch is bumped get a fresh epoch; the nodes keep
/// everything binv reads except the taker's state for the actors it takes, which becomes
/// Recovering under the new epoch with an empty slot.
#[verifier::spinoff_prover]
pub proof fn lemma_btake<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, bumped: spec_fn(nat) -> bool, taken_by: spec_fn(nat) -> bool)
    requires
        inv(c, s),
        binv(c, s),
        s2.store.dom() == s.store.dom(),
        forall|b: nat| #[trigger] s.store.contains_key(b) && bumped(b) ==> bumped_ok(s, s2, b),
        forall|b: nat| #[trigger] s.store.contains_key(b) && !bumped(b) ==> s2.store[b] == s.store[b],
        forall|b: nat| #[trigger] s.store.contains_key(b) && bumped(b) ==> owner_ok(s2.store[b]),
        forall|b: nat| #[trigger] taken_by(b) ==> bumped(b),
        s2.wire == s.wire,
        s2.net == s.net,
        s2.answers == s.answers,
        s2.nodes.dom() == s.nodes.dom(),
        s.nodes.contains_key(n),
        forall|m: nat| #[trigger] s.nodes.contains_key(m) && m != n ==> s2.nodes[m] == s.nodes[m],
        s2.nodes[n].up == s.nodes[n].up,
        s2.nodes[n].adopted == s.nodes[n].adopted,
        s2.nodes[n].outbox == s.nodes[n].outbox,
        s2.nodes[n].counted == s.nodes[n].counted,
        s2.nodes[n].acts.dom() == s.nodes[n].acts.dom(),
        forall|b: nat| #[trigger] s.nodes[n].acts.contains_key(b) && !taken_by(b) ==> s2.nodes[n].acts[b] == s.nodes[n].acts[b],
        forall|b: nat| #[trigger] s.nodes[n].acts.contains_key(b) && taken_by(b) ==> s2.nodes[n].acts[b].role == Role::Recovering
            && s2.nodes[n].acts[b].inflight is None && s2.nodes[n].acts[b].epoch == s2.store[b].epoch,
    ensures
        binv(c, s2),
{
    // parts and Recovering or Holder nodes name epochs at most the store's
    assert forall|m: nat, q2: Part| #[trigger] s.nodes[m].outbox.contains(q2) && s.nodes.contains_key(m) implies q2.e
        <= s.store[q2.a].epoch && s.store.contains_key(q2.a) by {
        assert(node_ok_of(c, s, m, s.nodes[m]));
        lemma_part_bound(c, s, m, q2);
    }
    assert forall|w: Append, b: nat| #[trigger] s.wire.contains(w) && #[trigger] w.parts.contains_key(b) implies w.parts[b].e
        <= s.store[b].epoch && w.parts[b].a == b by {
        assert(append_ok(c, s, w));
        lemma_part_bound(c, s, w.n, w.parts[b]);
    }
    assert forall|m: nat, b: nat| s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(b) && s.store.contains_key(b) && active(
        #[trigger] s.nodes[m].acts[b],
    ) implies s.nodes[m].acts[b].epoch <= s.store[b].epoch by {
        lemma_active_grant(c, s, m, b);
    }
    // liveable is unchanged for an actor not bumped, and false for every old part of a bumped one
    assert forall|q2: Part| s.store.contains_key(q2.a) && !bumped(q2.a) implies #[trigger] liveable(s2, q2) == liveable(s, q2) by {}
    // who is up and Recovering or Holder now
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) implies (bumped(b) ==> m == n && taken_by(b)) && (!bumped(b)
        ==> active_now(s, m, b) && s2.nodes[m].acts[b] == s.nodes[m].acts[b]) by {
        if bumped(b) {
            if m != n || !taken_by(b) {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
                assert(s.nodes[m].acts[b].epoch <= s.store[b].epoch);
            }
        } else {
            if m == n {
                assert(!taken_by(b));
            }
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies owner_ok(s2.store[b]) by {
        assert(s.store.contains_key(b));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        assert(!bumped(q2.a));
        assert(liveable(s, q2));
        assert(active_now(s, m, q2.a));
        if m == n {
            assert(!taken_by(q2.a));
        }
        assert(s2.nodes[m].acts[q2.a] == s.nodes[m].acts[q2.a]);
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(!bumped(b));
        assert(liveable(s, w.parts[b]));
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
            assert(!bumped(b));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {
            assert(!bumped(b));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            if m == n && taken_by(b) {
            } else {
                assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
                if bumped(b) {
                    lemma_slot_ok(c, s, m, b);
                    lemma_part_bound(c, s, m, slot_part(b, s.nodes[m].acts[b]));
                }
            }
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            if !bumped(b) {
                assert(active_now(s, m, b));
            }
        }
    }
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {
        if bumped(c.ctl) {
        } else {
        }
        assert(s2.store[c.ctl].log == s.store[c.ctl].log);
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        assert(actor_ok(c, s.store[b]));
        if e == s2.store[b].epoch {
            assert(!bumped(b));
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
        assert(safe(c, s, v, b));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
        assert(s2.store[b].log == s.store[b].log);
    }
}

/// Adopt(n, v): adopted grows; unsent parts with an older cp leave the outbox; with F4's default
/// a slot empties only when it holds such a part.
#[verifier::spinoff_prover]
pub proof fn lemma_b_adopt<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v0: nat)
    requires
        inv(c, s),
        binv(c, s),
        adopt(c, s, s2, n, v0),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.net == s.net);
    assert(s2.answers == s.answers);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert(node_ok_of(c, s, n, nd));
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) && m != n implies s2.nodes[m] == s.nodes[m] by {}
    assert forall|b: nat| #[trigger] nd.acts.contains_key(b) implies nd2.acts[b].role == nd.acts[b].role && nd2.acts[b].epoch
        == nd.acts[b].epoch && (nd2.acts[b].inflight == nd.acts[b].inflight || (slot_dropped(c, nd, b, v0)
        && nd2.acts[b].inflight is None)) && (!slot_dropped(c, nd, b, v0) ==> nd2.acts[b] == nd.acts[b]) by {}
    assert forall|q2: Part| #[trigger] nd2.outbox.contains(q2) <==> nd.outbox.contains(q2) && !dropped(c, q2, v0) by {}
    // a slot that empties held a dropped outbox part: that very part, which is in no Append
    assert forall|b: nat| #[trigger] nd.acts.contains_key(b) && slot_dropped(c, nd, b, v0) implies nd.outbox.contains(
        slot_part(b, nd.acts[b]),
    ) && dropped(c, slot_part(b, nd.acts[b]), v0) by {
        let q0 = choose|q0: Part| #[trigger] nd.outbox.contains(q0) && q0.a == b && dropped(c, q0, v0) && nd.acts[b].inflight
            == Some((q0.p, q0.r));
        assert(part_ok(c, s, n, q0));
        lemma_slot_ok(c, s, n, b);
        assert(q0 == slot_part(b, nd.acts[b]));
    }
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {
        if m == n && nd.acts.contains_key(b) {
        }
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies owner_ok(s2.store[b]) by {}
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
        assert(active_now(s, m, q2.a));
        if m == n && slot_dropped(c, nd, q2.a, v0) {
            // the slot held a dropped part; q2 is kept, so it is not that part, yet it is the slot's
            assert(part_ok(c, s, n, q2));
            lemma_slot_ok(c, s, n, q2.a);
            assert(q2 == slot_part(q2.a, nd.acts[q2.a]));
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
        assert(s.nodes[w.n].acts[b].inflight == Some((w.parts[b].p, w.parts[b].r)));
        if w.n == n && slot_dropped(c, nd, b, v0) {
            // the slot's part is a dropped outbox part, and an outbox part that can land is in no Append
            assert(append_ok(c, s, w));
            assert(part_ok(c, s, n, w.parts[b]));
            lemma_slot_ok(c, s, n, b);
            assert(w.parts[b] == slot_part(b, nd.acts[b]));
            assert(nd.outbox.contains(w.parts[b]));
            assert(in_wire(s, w.parts[b]));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|w: Append|
            #![trigger s2.wire.contains(w)]
            s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) implies w.parts[b].r.cp >= v by {}
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            assert(s2.nodes[m].acts[b].inflight == s.nodes[m].acts[b].inflight);
            assert(slot_part(b, s2.nodes[m].acts[b]) == slot_part(b, s.nodes[m].acts[b]));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {}
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// A pair (a, e) of holds_set is an actor of the app that n holds as Holder under e.
pub proof fn lemma_holds_set<A>(c: Consts<A>, nd: NodeSt<A>, a: nat, e: nat)
    requires
        holds_set(c, nd).contains((a, e)),
    ensures
        nd.acts.contains_key(a),
        !c.other.contains(a),
        nd.acts[a].role == Role::Holder,
        nd.acts[a].epoch == e,
{
    let dm = nd.acts.dom().filter(|b: nat| !c.other.contains(b) && nd.acts[b].role == Role::Holder);
    let b = choose|b: nat| #[trigger] dm.contains(b) && (b, nd.acts[b].epoch) == (a, e);
    assert(dm.contains(b));
}

/// Ack(n): the new ack meets 5.4 fact 7 (G-DRAIN for sent parts; outbox_cp for unsent ones).
#[verifier::spinoff_prover]
pub proof fn lemma_b_ack<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        binv(c, s),
        ack(c, s, s2, n),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let w0 = nd.adopted;
    let hs0 = holds_set(c, nd);
    assert(s2 == with_net(s, Net::AdoptAck(n, w0, hs0)));
    assert forall|a: nat, e: nat| #[trigger] hs0.contains((a, e)) && app_actor(c, a) implies {
        &&& s.store.contains_key(a)
        &&& s.store[a].grantee.contains_key(e)
        &&& s.store[a].grantee[e] == Some(n)
        &&& (e == s.store[a].epoch ==> ack_holds(s, n, w0, a))
    } by {
        lemma_holds_set(c, nd, a, e);
        lemma_active_grant(c, s, n, a);
        if e == s.store[a].epoch {
            assert(active_now(s, n, a));
            assert forall|m: nat, q2: Part|
                #![trigger s.nodes[m].outbox.contains(q2)]
                s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2) && q2.a == a && liveable(s, q2) implies q2.r.cp >= w0 by {
                assert(active_now(s, m, q2.a));
                lemma_active_now_grantee(c, s, m, a);
            }
            assert forall|w: Append|
                #![trigger s.wire.contains(w)]
                s.wire.contains(w) && w.parts.contains_key(a) && liveable(s, w.parts[a]) implies w.parts[a].r.cp >= w0 by {
                assert(append_ok(c, s, w));
                let q2 = w.parts[a];
                lemma_liveable_owner(c, s, n, w.n, q2);
                assert(s.nodes[n].acts[a].inflight == Some((q2.p, q2.r)));
                lemma_slot_ok(c, s, n, a);
                assert(q2 == slot_part(a, nd.acts[a]));
                if nd.outbox.contains(q2) {
                    assert(in_wire(s, q2));
                }
            }
            assert forall|m: nat|
                #![trigger s.nodes[m].acts[a]]
                s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(a) && s.nodes[m].acts[a].inflight is Some && liveable(
                    s,
                    slot_part(a, s.nodes[m].acts[a]),
                ) implies (s.nodes[m].acts[a].inflight->0).1.cp >= w0 by {
                lemma_slot_ok(c, s, m, a);
                lemma_liveable_owner(c, s, n, m, slot_part(a, s.nodes[m].acts[a]));
                if nd.outbox.contains(slot_part(a, nd.acts[a])) {
                }
            }
        }
    }
    assert(store_core_same(s, s2));
    lemma_nodes_same_core(s, s2);
    // binv(s2): everything as in s, plus the new ack
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {}
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {
        lemma_holders_same(s, s2, b, v);
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(safe(c, s, v, b));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
    assert forall|b: nat| #[trigger] s2.store.contains_key(b) implies owner_ok(s2.store[b]) by {}
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if s.net.contains(Net::AdoptAck(m, w, hs)) {
            if e == s2.store[b].epoch {
                assert(ack_holds(s, m, w, b));
            }
        } else {
            assert(m == n && w == w0 && hs == hs0);
        }
    }
}

/// BarrierScan(n, v, a, w, H): the new count is safe.
#[verifier::spinoff_prover]
pub proof fn lemma_b_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, a: nat, w0: nat, hs0: Set<(nat, nat)>)
    requires
        inv(c, s),
        binv(c, s),
        barrier_scan(c, s, s2, n, v, a, w0, hs0),
    ensures
        binv(c, s2),
{
    let st = s.store[a];
    // change v is in the control log
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, c.ctl, act(s, n, c.ctl), s.nodes[n].up));
    lemma_view_ver(c, act(s, n, c.ctl).view, s.store[c.ctl].log);
    assert(actor_ok(c, st));
    assert(safe(c, s, v, a)) by {
        if st.owner is None {
            // sealed: the current epoch is granted to no one (or is 0), so no part names it and no
            // node holds a under it
            assert forall|m: nat, q2: Part|
                #![trigger s.nodes[m].outbox.contains(q2)]
                s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2) && q2.a == a && liveable(s, q2) implies q2.r.cp >= v by {
                assert(node_ok_of(c, s, m, s.nodes[m]));
                lemma_part_bound(c, s, m, q2);
            }
            assert forall|w: Append|
                #![trigger s.wire.contains(w)]
                s.wire.contains(w) && w.parts.contains_key(a) && liveable(s, w.parts[a]) implies w.parts[a].r.cp >= v by {
                assert(append_ok(c, s, w));
                lemma_part_bound(c, s, w.n, w.parts[a]);
            }
            assert forall|m: nat|
                #![trigger s.nodes[m].acts[a]]
                s.nodes.contains_key(m) && s.nodes[m].acts.contains_key(a) && s.nodes[m].acts[a].inflight is Some && liveable(
                    s,
                    slot_part(a, s.nodes[m].acts[a]),
                ) implies (s.nodes[m].acts[a].inflight->0).1.cp >= v by {
                lemma_slot_ok(c, s, m, a);
                lemma_part_bound(c, s, m, slot_part(a, s.nodes[m].acts[a]));
            }
            assert forall|m: nat| #[trigger] active_now(s, m, a) implies s.nodes[m].acts[a].role == Role::Recovering
                || s.nodes[m].adopted >= v by {
                lemma_active_now_grantee(c, s, m, a);
            }
        } else {
            // the owner acked v for the current epoch
            let o = st.owner->0;
            assert(s.net.contains(Net::AdoptAck(o, w0, hs0)) && hs0.contains((a, st.epoch)));
            assert(ack_holds(s, o, w0, a));
            lemma_parts_cp_weaken(s, a, w0, v);
            assert forall|m: nat| #[trigger] active_now(s, m, a) implies s.nodes[m].acts[a].role == Role::Recovering
                || s.nodes[m].adopted >= v by {
                lemma_active_now_grantee(c, s, m, a);
            }
        }
    }
    let nd2 = NodeSt { counted: s.nodes[n].counted.insert((v, a)), ..s.nodes[n] };
    assert(s2 == with_node(s, n, nd2));
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].up == s.nodes[m].up && s2.nodes[m].adopted
        == s.nodes[m].adopted && s2.nodes[m].outbox == s.nodes[m].outbox && s2.nodes[m].acts == s.nodes[m].acts by {}
    // binv(s2): only the counts of n change, by one safe entry
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) == active_now(s, m, b) by {}
    assert forall|b: nat, v2: nat| #[trigger] parts_cp(s, b, v2) implies parts_cp(s2, b, v2) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v2 by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v2 by {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|b: nat, v2: nat| #[trigger] holders_ok(s, b, v2) implies holders_ok(s2, b, v2) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v2 by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|b: nat, v2: nat| #[trigger] safe(c, s, v2, b) implies safe(c, s2, v2, b) by {}
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v2: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v2, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v2, b)) && app_actor(c, b) implies safe(c, s2, v2, b) by {
        if !(m == n && v2 == v && b == a) {
            assert(s.nodes[m].counted.contains((v2, b)));
        }
    }
    assert forall|v2: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v2, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v2, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v2)
            &&& safe(c, s2, v2, b)
        } by {
        assert(safe(c, s, v2, b));
    }
}

/// Barrier(n, v): the change's receipt, and ChangeAnswered(v): every actor of the app is counted
/// for v, so is safe for v, and no record is put yet after the answer.
#[verifier::spinoff_prover]
pub proof fn lemma_b_barrier<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        binv(c, s),
        barrier(c, s, s2, n, v),
    ensures
        binv(c, s2),
{
    let x = act(s, n, c.ctl);
    let e = vfold(c, x.view).changes[v];
    let rc = Answer::Receipt(c.ctl, e.1, e.2, e.0);
    let ca = Answer::ChangeAnswered(v, log_lens(s));
    let s1 = with_answer(s, Some(rc));
    assert(s2 == with_answer(s1, Some(ca)));
    lemma_store_same_core(s, s1);
    lemma_nodes_same_core(s, s1);
    lemma_bframe_plain(c, s, s1);
    assert forall|b: nat| #[trigger] app_actor(c, b) implies safe(c, s1, v, b) by {
        assert(s.nodes[n].counted.contains((v, b)));
        assert(safe(c, s, v, b));
        assert(safe(c, s1, v, b)) by {
            lemma_holders_same(s, s1, b, v);
        }
    }
    lemma_store_same_core(s1, s2);
    lemma_nodes_same_core(s1, s2);
    assert forall|b: nat, v2: nat| #[trigger] safe(c, s1, v2, b) implies safe(c, s2, v2, b) by {
        lemma_holders_same(s1, s2, b, v2);
    }
    assert forall|v2: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v2, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v2, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v2)
            &&& safe(c, s2, v2, b)
        } by {
        if s1.answers.contains(Answer::ChangeAnswered(v2, lens)) {
            assert(safe(c, s1, v2, b));
        } else {
            assert(v2 == v && lens == log_lens(s));
            assert(s.store.contains_key(b));
            assert(safe(c, s1, v, b));
        }
    }
    assert forall|m: nat, v2: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v2, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v2, b)) && app_actor(c, b) implies safe(c, s2, v2, b) by {
        assert(safe(c, s1, v2, b));
    }
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e2: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e2))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e2)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e2)
            &&& s2.store[b].grantee[e2] == Some(m)
            &&& (e2 == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e2 == s2.store[b].epoch {
            assert(ack_holds(s1, m, w, b));
        }
    }
    assert forall|a2: nat, k2: Key, f2: Fp, p2: nat, t2: int, w2: nat, done2: Set<nat>, nm2: Set<nat>, v2: nat|
        #![trigger s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)), done2.contains(v2)]
        s2.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)) && app_actor(c, a2) && done2.contains(v2) implies w2
        >= v2 by {
        assert(s1.answers.contains(Answer::Refused(a2, k2, f2, p2, t2, w2, done2, nm2)));
    }
}

/// Crash(n): n is down, with an empty outbox, empty slots and no counts.
#[verifier::spinoff_prover]
pub proof fn lemma_b_crash<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        binv(c, s),
        crash(c, s, s2, n),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.net == s.net);
    assert(s2.answers == s.answers);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) && m != n implies s2.nodes[m] == s.nodes[m] by {}
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies nd2.acts[b].inflight is None by {}
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) implies m != n && active_now(s, m, b) by {}
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(m != n);
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(m != n);
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(m != n);
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            assert(m != n);
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {}
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(m != n);
        assert(s.nodes[m].counted.contains((v, b)));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

/// Restart(n): n comes up a Follower of every actor (a down node is a Follower), so it holds
/// nothing; its outbox can hold no part that can land.
#[verifier::spinoff_prover]
pub proof fn lemma_b_restart<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        inv(c, s),
        binv(c, s),
        restart(c, s, s2, n, o),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(node_ok_of(c, s, n, nd));
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.net == s.net);
    assert(s2.answers == s.answers);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) && m != n implies s2.nodes[m] == s.nodes[m] by {}
    assert forall|b: nat| #[trigger] nd2.acts.contains_key(b) implies nd2.acts[b].role == Role::Follower && nd2.acts[b].inflight
        is None && nd.acts[b].inflight is None by {
        assert(act_ok_of(c, s, n, b, nd.acts[b], nd.up));
    }
    assert(nd2.outbox == nd.outbox);
    assert forall|q2: Part| #[trigger] nd.outbox.contains(q2) implies !liveable(s, q2) by {}
    assert forall|m: nat, b: nat| #[trigger] active_now(s2, m, b) implies m != n && active_now(s, m, b) by {}
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && !c.other.contains(q2.a) implies q2.r.cp
        >= s2.nodes[m].adopted by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && liveable(s2, q2) implies {
            &&& active_now(s2, m, q2.a)
            &&& s2.nodes[m].acts[q2.a].inflight == Some((q2.p, q2.r))
            &&& !in_wire(s2, q2)
        } by {
        assert(s.nodes[m].outbox.contains(q2));
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) && liveable(s2, w.parts[b]) && active_now(s2, w.n, b) implies s2.nodes[w.n].acts[b].inflight
        == Some((w.parts[b].p, w.parts[b].r)) by {
        assert(active_now(s, w.n, b));
    }
    assert forall|b: nat, v: nat| #[trigger] parts_cp(s, b, v) implies parts_cp(s2, b, v) by {
        assert forall|m: nat, q2: Part|
            #![trigger s2.nodes[m].outbox.contains(q2)]
            s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) && q2.a == b && liveable(s2, q2) implies q2.r.cp >= v by {
            assert(s.nodes[m].outbox.contains(q2));
        }
        assert forall|m: nat|
            #![trigger s2.nodes[m].acts[b]]
            s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some && liveable(
                s2,
                slot_part(b, s2.nodes[m].acts[b]),
            ) implies (s2.nodes[m].acts[b].inflight->0).1.cp >= v by {
            assert(m != n);
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|b: nat, v: nat| #[trigger] holders_ok(s, b, v) implies holders_ok(s2, b, v) by {
        assert forall|m: nat| #[trigger] active_now(s2, m, b) implies s2.nodes[m].acts[b].role == Role::Recovering
            || s2.nodes[m].adopted >= v by {
            assert(active_now(s, m, b));
        }
    }
    assert forall|b: nat, v: nat| #[trigger] safe(c, s, v, b) implies safe(c, s2, v, b) by {}
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>, b: nat, e: nat|
        #![trigger s2.net.contains(Net::AdoptAck(m, w, hs)), hs.contains((b, e))]
        s2.net.contains(Net::AdoptAck(m, w, hs)) && hs.contains((b, e)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& s2.store[b].grantee.contains_key(e)
            &&& s2.store[b].grantee[e] == Some(m)
            &&& (e == s2.store[b].epoch ==> ack_holds(s2, m, w, b))
        } by {
        if e == s2.store[b].epoch {
            assert(ack_holds(s, m, w, b));
        }
    }
    assert forall|m: nat, v: nat, b: nat|
        #![trigger s2.nodes[m].counted.contains((v, b))]
        s2.nodes.contains_key(m) && s2.nodes[m].counted.contains((v, b)) && app_actor(c, b) implies safe(c, s2, v, b) by {
        assert(s.nodes[m].counted.contains((v, b)));
    }
    assert forall|v: nat, lens: Map<nat, nat>, b: nat|
        #![trigger s2.answers.contains(Answer::ChangeAnswered(v, lens)), app_actor(c, b)]
        s2.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, b) implies {
            &&& s2.store.contains_key(b)
            &&& lens.contains_key(b)
            &&& lens[b] <= s2.store[b].log.len()
            &&& (forall|j: int| lens[b] <= j < s2.store[b].log.len() ==> (#[trigger] s2.store[b].log[j]).cp >= v)
            &&& safe(c, s2, v, b)
        } by {
        assert(safe(c, s, v, b));
    }
}

// ---- binv is kept by every step

/// confirmed(n, a, p, r) adds an answer of answer_of, a wire reply and a began entry: none is
/// read by binv.
pub proof fn lemma_b_confirmed<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, p: nat, r: Rec)
    requires
        binv(c, s),
        s.nodes.contains_key(n),
    ensures
        binv(c, confirmed_state(s, n, a, p, r)),
{
    let s2 = confirmed_state(s, n, a, p, r);
    let s1 = with_answer(s, answer_of(a, p, r));
    let s1b = match reply_net(r) {
        Some(x) => with_net(s1, x),
        None => s1,
    };
    assert(s2.store == s.store);
    assert(s2.wire == s.wire);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    if began_of(a, r) is Some {
        let nd = s1b.nodes[n];
        let nd2 = NodeSt { began: nd.began.insert(began_of(a, r)->0), ..nd };
        assert(s2 == with_node(s1b, n, nd2));
    } else {
        assert(s2 == s1b);
    }
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies {
        &&& s2.nodes[m].up == s.nodes[m].up
        &&& s2.nodes[m].adopted == s.nodes[m].adopted
        &&& s2.nodes[m].outbox == s.nodes[m].outbox
        &&& s2.nodes[m].counted == s.nodes[m].counted
        &&& s2.nodes[m].acts == s.nodes[m].acts
    } by {}
    assert forall|m: nat, w: nat, hs: Set<(nat, nat)>| #[trigger] s2.net.contains(Net::AdoptAck(m, w, hs)) implies s.net.contains(
        Net::AdoptAck(m, w, hs),
    ) by {
        match r.op {
            Op::Apply(_) => {},
            Op::Reject(_) => {},
            Op::Claim(_, _, _) => {},
            Op::Abandon(_) => {},
            _ => {},
        }
    }
    assert forall|x: Answer| #[trigger] s2.answers.contains(x) && !s.answers.contains(x) implies !(x is ChangeAnswered) && !(
    x is Refused) by {
        assert(x == answer_of(a, p, r)->0);
        match r.op {
            Op::Change => {},
            Op::Apply(_) => {},
            Op::Reject(_) => {},
            Op::Claim(_, _, _) => {},
            Op::Abandon(_) => {},
            _ => {},
        }
    }
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_request<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, k: nat, op: Op, who: nat, br: ReqBranch)
    requires
        inv(c, s),
        binv(c, s),
        request(c, s, s2, n, a, k, op, who, br),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let p = vlen(x.view);
    let key = Key::Client(k);
    let f: Fp = Some((op, who));
    if g_dedup(c, st, key, clock(s, n)) {
        lemma_store_same_core(s, s2);
        lemma_nodes_same_core(s, s2);
        lemma_bframe_plain(c, s, s2);
    } else {
        match br {
            ReqBranch::NoCommit => {
                if s2 != s {
                    lemma_b_refuse(c, s, s, n, a, key, f, p);
                }
            },
            ReqBranch::NeedsClaim => {
                let ck = Ck { a: a, k: k, e: x.epoch, p: p };
                let t = claim_target(c, op);
                let y = ActSt { pend: Some(Pend { ck: ck, k: k, op: op, who: who }), ..x };
                let s1 = with_act(s, n, a, y);
                lemma_act_core(s, n, a, y);
                assert(s2 == with_net(s1, Net::ClaimReq(ck, a, t.0, t.1)));
                assert(store_core_same(s, s2));
                lemma_bframe_plain(c, s, s2);
            },
            ReqBranch::Commit => {
                let r = build(c, s, n, a, key, f, op, None);
                lemma_bstage(c, s, n, a, x, r);
            },
        }
    }
}

pub proof fn lemma_b_sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        sync(c, s, s2, n, a),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let lost = st.epoch != x.epoch;
    let v2 = g_load(s, n, a);
    let inf2: Option<(nat, Rec)> = if lost {
        None
    } else {
        match x.inflight {
            Some(pr) => if st.log.len() > pr.0 { None } else { x.inflight },
            None => None,
        }
    };
    let y = ActSt {
        view: v2,
        disk: v2,
        inflight: inf2,
        role: if lost { Role::Follower } else { x.role },
        pend: if lost { None } else { x.pend },
        ..x
    };
    // inv after the act change (as lemma_sync shows)
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, true));
    assert(actor_ok(c, st));
    lemma_load(c, st);
    assert(act_ok_of(c, s, n, a, y, true));
    lemma_set_act(c, s, n, a, y);
    let s1 = with_act(s, n, a, y);
    // binv after the act change: nothing of n for a that can land is lost
    if !act_core_same(x, y) {
        assert forall|q: Part| #[trigger] s.nodes[n].outbox.contains(q) && q.a == a implies !liveable(s, q) by {
            if liveable(s, q) {
                assert(active_now(s, n, q.a));
                assert(s.nodes[n].acts[q.a].inflight == Some((q.p, q.r)));
            }
        }
        if active(y) {
            assert forall|w: Append| #[trigger] s.wire.contains(w) && w.n == n && w.parts.contains_key(a) implies !liveable(
                s,
                w.parts[a],
            ) by {
                if liveable(s, w.parts[a]) {
                    assert(active_now(s, n, a));
                    assert(s.nodes[n].acts[a].inflight == Some((w.parts[a].p, w.parts[a].r)));
                }
            }
        }
    }
    lemma_bquiet(c, s, n, a, y);
    if x.inflight is Some {
        let pr = x.inflight->0;
        let q = Part { a: a, e: x.epoch, p: pr.0, r: pr.1 };
        if st.log.len() > pr.0 {
            if g_ack(st.log, pr.0, pr.1) {
                lemma_b_confirmed(c, s1, n, a, pr.0, pr.1);
            }
        } else if g_settle(s, n, a, q) {
            assert(act(s1, n, a) == y);
            assert(slot_part(a, y) == q);
            lemma_bresend(c, s1, n, a);
        }
    }
}

pub proof fn lemma_b_acquire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        acquire(c, s, s2, n, a),
    ensures
        binv(c, s2),
{
    let bumped: spec_fn(nat) -> bool = |b: nat| b == a || g_seal(c, s, a, b);
    let taken_by: spec_fn(nat) -> bool = |b: nat| b == a;
    assert forall|b: nat| #[trigger] s.store.contains_key(b) && bumped(b) implies bumped_ok(s, s2, b) && owner_ok(s2.store[b]) by {
        assert(actor_ok(c, s.store[b]));
    }
    assert forall|b: nat| #[trigger] s.store.contains_key(b) && !bumped(b) implies s2.store[b] == s.store[b] by {}
    assert(s2.store.dom() =~= s.store.dom());
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_btake(c, s, s2, n, bumped, taken_by);
}

pub proof fn lemma_b_acquire_all<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, g: nat)
    requires
        inv(c, s),
        binv(c, s),
        acquire_all(c, s, s2, n, g),
    ensures
        binv(c, s2),
{
    let bumped: spec_fn(nat) -> bool = |b: nat| on_log(c, b, g);
    let taken_by: spec_fn(nat) -> bool = |b: nat| on_log(c, b, g) && s.store.contains_key(b);
    assert forall|b: nat| #[trigger] s.store.contains_key(b) && bumped(b) implies bumped_ok(s, s2, b) && owner_ok(s2.store[b]) by {
        assert(actor_ok(c, s.store[b]));
    }
    assert forall|b: nat| #[trigger] s.store.contains_key(b) && !bumped(b) implies s2.store[b] == s.store[b] by {}
    assert(s2.store.dom() =~= s.store.dom());
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_btake(c, s, s2, n, bumped, taken_by);
}

pub proof fn lemma_b_recover<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, found: Option<Part>)
    requires
        inv(c, s),
        binv(c, s),
        recover(c, s, s2, n, a, found),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let v2 = g_load(s, n, a);
    let y = ActSt { view: v2, disk: v2, ..x };
    if st.epoch != x.epoch {
        assert forall|q: Part| #[trigger] s.nodes[n].outbox.contains(q) && q.a == a implies !liveable(s, q) by {
            if liveable(s, q) {
                assert(active_now(s, n, q.a));
            }
        }
        lemma_bquiet(c, s, n, a, ActSt { role: Role::Follower, ..y });
    } else {
        match found {
            None => {
                lemma_bholder(c, s, n, a, ActSt { role: Role::Holder, loaded: true, ..y });
            },
            Some(q) => {
                let r = remake(c, s, n, a, q.r);
                lemma_bstage(c, s, n, a, y, r);
            },
        }
    }
}

pub proof fn lemma_b_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        binv(c, s),
        receive(c, s, s2, n, a, m),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let k = Key::Kernel(Digest::Decision(m.id));
    if g_mdedup(c, st, k, clock(s, n)) {
        lemma_store_same_core(s, s2);
        lemma_nodes_same_core(s, s2);
        lemma_bframe_plain(c, s, s2);
    } else {
        let op = if applies(c, s, n, a, st, m) { Op::Apply(m) } else { Op::Reject(m) };
        lemma_bstage_kernel(c, s, s2, n, a, op);
    }
}

pub proof fn lemma_b_grant_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        binv(c, s),
        grant_claim(c, s, s2, n, h, ck, a, sl),
    ensures
        binv(c, s2),
{
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    let kc = Key::Claim(ck);
    if !st.seen.contains_key(kc) && !st.hold.contains_key(sl) {
        lemma_bstage_kernel(c, s, s2, n, h, Op::Claim(ck, a, sl));
    } else {
        lemma_store_same_core(s, s2);
        lemma_nodes_same_core(s, s2);
        lemma_bframe_plain(c, s, s2);
    }
}

pub proof fn lemma_b_got_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, res: ClaimRes)
    requires
        inv(c, s),
        binv(c, s),
        got_claim(c, s, s2, n, a, res),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    let pd = x.pend->0;
    let y = ActSt { pend: None, ..x };
    let st = vfold(c, x.view);
    let key = Key::Client(pd.k);
    let f: Fp = Some((pd.op, pd.who));
    let r = build(c, s, n, a, key, f, pd.op, Some(pd.ck));
    let s1 = with_act(s, n, a, y);
    lemma_act_core(s, n, a, y);
    lemma_store_same_core(s, s1);
    lemma_bframe_plain(c, s, s1);
    if res is Granted && (c.allowed)(st, pd.op, cp_of(c, s, n, a)) && g_claim(st, r) && !g_dedup(c, st, key, clock(s, n)) {
        lemma_bstage(c, s, n, a, y, r);
    } else if res is Granted && !g_dedup(c, st, key, clock(s, n)) && s2 != s1 {
        // answer as Request would: a refusal, after G-FRESH
        lemma_b_refuse(c, s, s1, n, a, key, f, vlen(x.view));
    } else if s2 != s1 {
        // a repeat receipt
        lemma_store_same_core(s1, s2);
        lemma_nodes_same_core(s1, s2);
        lemma_bframe_plain(c, s1, s2);
    }
}

pub proof fn lemma_b_answer_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, ck: Ck)
    requires
        inv(c, s),
        binv(c, s),
        answer_check(c, s, s2, n, a, ck),
    ensures
        binv(c, s2),
{
    let st = vfold(c, act(s, n, a).view);
    if !st.abandoned.contains(ck) && !st.carried.contains(ck) {
        lemma_bstage_kernel(c, s, s2, n, a, Op::Abandon(ck));
    } else {
        lemma_store_same_core(s, s2);
        lemma_nodes_same_core(s, s2);
        lemma_bframe_plain(c, s, s2);
    }
}

pub proof fn lemma_b_got_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, res: StatusRes)
    requires
        inv(c, s),
        binv(c, s),
        got_status(c, s, s2, n, a, q, res),
    ensures
        binv(c, s2),
{
    match res {
        StatusRes::Done => {
            lemma_bstage_kernel(c, s, s2, n, a, Op::Settle(q));
        },
        _ => {
            lemma_bmem(c, s, s2);
        },
    }
}

/// Unload and Load change only a node's view, disk, due and loaded flag for one actor.
pub proof fn lemma_b_act_plain<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        binv(c, s),
        s.nodes.contains_key(n),
        s.nodes[n].acts.contains_key(a),
        act_core_same(s.nodes[n].acts[a], y),
    ensures
        binv(c, with_act(s, n, a, y)),
{
    lemma_act_core(s, n, a, y);
    lemma_store_same_core(s, with_act(s, n, a, y));
    lemma_bframe_plain(c, s, with_act(s, n, a, y));
}

/// LoseDisk changes only a down node's disks.
pub proof fn lemma_b_lose_disk<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        binv(c, s),
        lose_disk(c, s, s2, n),
    ensures
        binv(c, s2),
{
    let nd = s.nodes[n];
    let nd2 = s2.nodes[n];
    assert(nd2.acts.dom() =~= nd.acts.dom());
    assert(node_core_same(nd, nd2));
    lemma_node_core(s, n, nd2);
    lemma_store_same_core(s, s2);
    lemma_bframe_plain(c, s, s2);
}

/// Every step of 4.3 to 4.6 that only sends, records or forgets node memory keeps binv.
pub proof fn lemma_b_store_only<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        binv(c, s),
        store_core_same(s, s2),
        s2.nodes == s.nodes,
        s2.wire == s.wire,
        s2.net == s.net,
        s2.answers == s.answers,
    ensures
        binv(c, s2),
{
    lemma_nodes_same_core(s, s2);
    lemma_bframe_plain(c, s, s2);
}

// ---- one lemma per step that the special lemmas above do not cover

pub proof fn lemma_b_tick<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        binv(c, s),
        tick(c, s, s2),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_start_fire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat, ap: bool)
    requires
        inv(c, s),
        binv(c, s),
        start_fire(c, s, s2, n, a, j, ap),
    ensures
        binv(c, s2),
{
    let r = build(c, s, n, a, Key::Fire(j), None, Op::Fire(j, ap), None);
    lemma_bstage(c, s, n, a, act(s, n, a), r);
}

pub proof fn lemma_b_unload<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, t: Option<nat>)
    requires
        inv(c, s),
        binv(c, s),
        unload(c, s, s2, n, a, t),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    lemma_b_act_plain(c, s, n, a, ActSt { due: t, loaded: false, view: empty_view(c), ..x });
}

pub proof fn lemma_b_load<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        load_step(c, s, s2, n, a),
    ensures
        binv(c, s2),
{
    let x = act(s, n, a);
    lemma_b_act_plain(c, s, n, a, ActSt { view: g_load(s, n, a), loaded: true, ..x });
}

pub proof fn lemma_b_deliver<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        binv(c, s),
        deliver(c, s, s2, n, a, m),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_receive_reply<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message, ok: bool)
    requires
        inv(c, s),
        binv(c, s),
        receive_reply(c, s, s2, n, a, m, ok),
    ensures
        binv(c, s2),
{
    lemma_bstage_kernel(c, s, s2, n, a, Op::Outcome(m, if ok { Res::Applied } else { Res::Refused }));
}

pub proof fn lemma_b_end_unknown<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        binv(c, s),
        end_unknown(c, s, s2, n, a, m),
    ensures
        binv(c, s2),
{
    lemma_bstage_kernel(c, s, s2, n, a, Op::Outcome(m, Res::Unknown));
}

pub proof fn lemma_b_claim_resend<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        claim_resend(c, s, s2, n, a),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_ask_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        binv(c, s),
        ask_check(c, s, s2, n, h, ck, a, sl),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_settle_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, b: bool)
    requires
        inv(c, s),
        binv(c, s),
        settle_claim(c, s, s2, n, h, ck, b),
    ensures
        binv(c, s2),
{
    if b {
        lemma_bstage_kernel(c, s, s2, n, h, Op::Bind(ck));
    } else {
        lemma_bstage_kernel(c, s, s2, n, h, Op::Release(ck));
    }
}

pub proof fn lemma_b_lapse_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, m: nat)
    requires
        inv(c, s),
        binv(c, s),
        lapse_scan(c, s, s2, n, v, m),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_read_decide<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        binv(c, s),
        read_decide(c, s, s2, n, a),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_read_answer<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, w: nat, l: nat)
    requires
        inv(c, s),
        binv(c, s),
        read_answer(c, s, s2, n, a, w, l),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        binv(c, s),
        renew(c, s, s2, n),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_store_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, l: int, w: nat, d: bool)
    requires
        inv(c, s),
        binv(c, s),
        store_renew(c, s, s2, n, l, w, d),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_begin<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        binv(c, s),
        begin(c, s, s2, n, a, q),
    ensures
        binv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    lemma_bstage_kernel(c, s, s2, n, a, Op::Begin(q, e.tries + 1));
}

pub proof fn lemma_b_send_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat)
    requires
        inv(c, s),
        binv(c, s),
        send_call(c, s, s2, n, a, q, j),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_perform<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j: nat, br: PerformBranch)
    requires
        inv(c, s),
        binv(c, s),
        perform(c, s, s2, d, key, j, br),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_end_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat, res: CallRes)
    requires
        inv(c, s),
        binv(c, s),
        end_call(c, s, s2, n, a, q, j, res),
    ensures
        binv(c, s2),
{
    lemma_bstage_kernel(c, s, s2, n, a, Op::End(q, j, res));
}

pub proof fn lemma_b_query<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        binv(c, s),
        query(c, s, s2, n, a, q),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_answer_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j0: nat, br: StatusBranch)
    requires
        inv(c, s),
        binv(c, s),
        answer_status(c, s, s2, d, key, j0, br),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_query_timeout<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        binv(c, s),
        query_timeout(c, s, s2, n, a, q),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_snapshot<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat)
    requires
        inv(c, s),
        binv(c, s),
        snapshot(c, s, s2, n, a, j),
    ensures
        binv(c, s2),
{
    assert(s2.store.dom() =~= s.store.dom());
    lemma_b_store_only(c, s, s2);
}

pub proof fn lemma_b_ship<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        binv(c, s),
        ship(c, s, s2, a, j),
    ensures
        binv(c, s2),
{
    assert(s2.store.dom() =~= s.store.dom());
    lemma_b_store_only(c, s, s2);
}

pub proof fn lemma_b_compact<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        binv(c, s),
        compact(c, s, s2, a, j),
    ensures
        binv(c, s2),
{
    assert(s2.store.dom() =~= s.store.dom());
    lemma_b_store_only(c, s, s2);
}

pub proof fn lemma_b_drop<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append)
    requires
        inv(c, s),
        binv(c, s),
        drop_msg(c, s, s2, w),
    ensures
        binv(c, s2),
{
    lemma_store_same_core(s, s2);
    lemma_nodes_same_core(s, s2);
    lemma_bframe_plain(c, s, s2);
}

pub proof fn lemma_b_drop_net<A>(c: Consts<A>, s: State<A>, s2: State<A>, x: Net)
    requires
        inv(c, s),
        binv(c, s),
        drop_net(c, s, s2, x),
    ensures
        binv(c, s2),
{
    lemma_store_same_core(s, s2);
    lemma_nodes_same_core(s, s2);
    lemma_bframe_plain(c, s, s2);
}

pub proof fn lemma_b_skew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        inv(c, s),
        binv(c, s),
        skew(c, s, s2, n, o),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_deploy_other<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        binv(c, s),
        deploy_other(c, s, s2),
    ensures
        binv(c, s2),
{
    lemma_bmem(c, s, s2);
}

pub proof fn lemma_b_store_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        binv(c, s),
        store_receive(c, s, s2, w, d),
    ensures
        binv(c, s2),
{
    if accepts(c, s, w) {
        lemma_b_sr(c, s, w, d);
    }
}

/// binv(s) and next(s, s2) imply binv(s2), given inv(s).
pub proof fn theorem_binv_step<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        binv(c, s),
        next(c, s, s2),
    ensures
        binv(c, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::Request(n, a, k, op, who, br) => lemma_b_request(c, s, s2, n, a, k, op, who, br),
        Step::Flush(n, parts) => lemma_b_flush(c, s, s2, n, parts),
        Step::StoreReceive(w, d) => lemma_b_store_receive(c, s, s2, w, d),
        Step::Sync(n, a) => lemma_b_sync(c, s, s2, n, a),
        Step::Acquire(n, a) => lemma_b_acquire(c, s, s2, n, a),
        Step::AcquireAll(n, g) => lemma_b_acquire_all(c, s, s2, n, g),
        Step::Recover(n, a, f) => lemma_b_recover(c, s, s2, n, a, f),
        Step::Tick => lemma_b_tick(c, s, s2),
        Step::StartFire(n, a, j, ap) => lemma_b_start_fire(c, s, s2, n, a, j, ap),
        Step::Unload(n, a, t) => lemma_b_unload(c, s, s2, n, a, t),
        Step::Load(n, a) => lemma_b_load(c, s, s2, n, a),
        Step::Deliver(n, a, m) => lemma_b_deliver(c, s, s2, n, a, m),
        Step::Receive(n, a, m) => lemma_b_receive(c, s, s2, n, a, m),
        Step::ReceiveReply(n, a, m, ok) => lemma_b_receive_reply(c, s, s2, n, a, m, ok),
        Step::EndUnknown(n, a, m) => lemma_b_end_unknown(c, s, s2, n, a, m),
        Step::ClaimResend(n, a) => lemma_b_claim_resend(c, s, s2, n, a),
        Step::GrantClaim(n, h, ck, a, sl) => lemma_b_grant_claim(c, s, s2, n, h, ck, a, sl),
        Step::GotClaim(n, a, res) => lemma_b_got_claim(c, s, s2, n, a, res),
        Step::AskCheck(n, h, ck, a, sl) => lemma_b_ask_check(c, s, s2, n, h, ck, a, sl),
        Step::AnswerCheck(n, a, ck) => lemma_b_answer_check(c, s, s2, n, a, ck),
        Step::SettleClaim(n, h, ck, b) => lemma_b_settle_claim(c, s, s2, n, h, ck, b),
        Step::Adopt(n, v) => lemma_b_adopt(c, s, s2, n, v),
        Step::Ack(n) => lemma_b_ack(c, s, s2, n),
        Step::BarrierScan(n, v, a, w, hs) => lemma_b_scan(c, s, s2, n, v, a, w, hs),
        Step::LapseScan(n, v, m) => lemma_b_lapse_scan(c, s, s2, n, v, m),
        Step::Barrier(n, v) => lemma_b_barrier(c, s, s2, n, v),
        Step::ReadDecide(n, a) => lemma_b_read_decide(c, s, s2, n, a),
        Step::ReadAnswer(n, a, w, l) => lemma_b_read_answer(c, s, s2, n, a, w, l),
        Step::Renew(n) => lemma_b_renew(c, s, s2, n),
        Step::StoreRenew(n, l, w, d) => lemma_b_store_renew(c, s, s2, n, l, w, d),
        Step::Begin(n, a, q) => lemma_b_begin(c, s, s2, n, a, q),
        Step::SendCall(n, a, q, j) => lemma_b_send_call(c, s, s2, n, a, q, j),
        Step::Perform(d, key, j, br) => lemma_b_perform(c, s, s2, d, key, j, br),
        Step::EndCall(n, a, q, j, res) => lemma_b_end_call(c, s, s2, n, a, q, j, res),
        Step::Query(n, a, q) => lemma_b_query(c, s, s2, n, a, q),
        Step::AnswerStatus(d, key, j0, br) => lemma_b_answer_status(c, s, s2, d, key, j0, br),
        Step::GotStatus(n, a, q, res) => lemma_b_got_status(c, s, s2, n, a, q, res),
        Step::QueryTimeout(n, a, q) => lemma_b_query_timeout(c, s, s2, n, a, q),
        Step::Snapshot(n, a, j) => lemma_b_snapshot(c, s, s2, n, a, j),
        Step::Ship(a, j) => lemma_b_ship(c, s, s2, a, j),
        Step::Compact(a, j) => lemma_b_compact(c, s, s2, a, j),
        Step::Crash(n) => lemma_b_crash(c, s, s2, n),
        Step::Restart(n, o) => lemma_b_restart(c, s, s2, n, o),
        Step::LoseDisk(n) => lemma_b_lose_disk(c, s, s2, n),
        Step::Drop(w) => lemma_b_drop(c, s, s2, w),
        Step::DropNet(x) => lemma_b_drop_net(c, s, s2, x),
        Step::Skew(n, o) => lemma_b_skew(c, s, s2, n, o),
        Step::DeployOther => lemma_b_deploy_other(c, s, s2),
    }
}

pub proof fn theorem_binv_init<A>(c: Consts<A>, s: State<A>)
    requires
        init(c, s),
    ensures
        binv(c, s),
{
    assert forall|a: nat| #[trigger] s.store.contains_key(a) implies owner_ok(s.store[a]) by {
        assert(s.store[a] == init_store(c));
    }
    assert forall|n: nat, q: Part| #![trigger s.nodes[n].outbox.contains(q)] s.nodes.contains_key(n) implies !s.nodes[n].outbox.contains(q) by {}
    assert forall|n: nat, v: nat, a: nat| #![trigger s.nodes[n].counted.contains((v, a))] s.nodes.contains_key(n) implies !s.nodes[n].counted.contains((v, a)) by {}
}

/// binv gives BR-1, both halves.
pub proof fn theorem_br1<A>(c: Consts<A>, s: State<A>)
    requires
        binv(c, s),
    ensures
        br1_moves(c, s),
        br1_refusals(c, s),
{
    assert forall|v: nat, lens: Map<nat, nat>, a: nat, j: int|
        #![trigger s.answers.contains(Answer::ChangeAnswered(v, lens)), s.store[a].log[j]]
        s.answers.contains(Answer::ChangeAnswered(v, lens)) && app_actor(c, a) && lens.contains_key(a) && lens[a] <= j
            && j < s.store[a].log.len() implies s.store[a].log[j].cp >= v by {
        assert(app_actor(c, a));
    }
}

// =====================================================================================
// More of fold, read off the log directly: out, hold, calls, cp, carried, abandoned
// =====================================================================================

/// fold's out: every entry is the message a record of l stored, at the entry's position.
pub open spec fn out_ok<A>(c: Consts<A>, l: Seq<Rec>, id: nat, e: OutE) -> bool {
    &&& e.m.id == id
    &&& e.pos < l.len()
    &&& msg_of(c, fold(c, l.subrange(0, e.pos as int)), l[e.pos as int]) == Some(e.m)
}

pub proof fn lemma_fold_out<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|id: nat| #[trigger] fold(c, l).out.contains_key(id) ==> out_ok(c, l, id, fold(c, l).out[id]),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        let r = l.last();
        lemma_fold_out(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, r));
        assert(l.subrange(0, i as int) =~= l0);
        assert forall|id: nat| #[trigger] f.out.contains_key(id) implies out_ok(c, l, id, f.out[id]) by {
            match msg_of(c, f0, r) {
                Some(m) => {
                    if id != m.id {
                        let e = f0.out[id];
                        assert(out_ok(c, l0, id, e));
                        assert(l.subrange(0, e.pos as int) =~= l0.subrange(0, e.pos as int));
                        assert(l[e.pos as int] == l0[e.pos as int]);
                    }
                },
                None => {
                    let e0 = f0.out[id];
                    assert(out_ok(c, l0, id, e0));
                    assert(l.subrange(0, e0.pos as int) =~= l0.subrange(0, e0.pos as int));
                    assert(l[e0.pos as int] == l0[e0.pos as int]);
                },
            }
        }
    }
}

/// fold's hold: when every Claim record of l names its claim's own actor, so does every hold.
pub proof fn lemma_fold_hold<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        forall|i: int| 0 <= i < l.len() && (#[trigger] l[i]).op is Claim ==> l[i].op->Claim_0.a == l[i].op->Claim_1,
    ensures
        forall|sl: nat| #[trigger] fold(c, l).hold.contains_key(sl) ==> match fold(c, l).hold[sl] {
            Hold::Claimed(ck, a) => ck.a == a,
            Hold::Bound(ck, a) => ck.a == a,
        },
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        let r = l.last();
        assert forall|i2: int| 0 <= i2 < l0.len() && (#[trigger] l0[i2]).op is Claim implies l0[i2].op->Claim_0.a == l0[i2].op->Claim_1 by {
            assert(l0[i2] == l[i2]);
        }
        lemma_fold_hold(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, r));
        assert(r == l[i as int]);
    }
}

/// fold's calls: every call q is the Call record at position q, with its dest, record and key,
/// and a call started at attempt j has that attempt's Begin in l.
pub open spec fn call_ok<A>(c: Consts<A>, l: Seq<Rec>, q: nat, e: CallE) -> bool {
    &&& q < l.len()
    &&& l[q as int].op == Op::Call(e.x, e.dest)
    &&& e.key == (c.call_key)(l[q as int].key)
    &&& (e.st is Started ==> exists|p: int| 0 <= p < l.len() && (#[trigger] l[p]).op == Op::Begin(q, e.st->Started_0))
}

pub proof fn lemma_fold_calls<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|q: nat| #[trigger] fold(c, l).calls.contains_key(q) ==> call_ok(c, l, q, fold(c, l).calls[q]),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        let r = l.last();
        lemma_fold_calls(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, r));
        assert(r == l[i as int]);
        assert forall|q: nat| #[trigger] f.calls.contains_key(q) implies call_ok(c, l, q, f.calls[q]) by {
            if f0.calls.contains_key(q) {
                let e0 = f0.calls[q];
                assert(call_ok(c, l0, q, e0));
                assert(l[q as int] == l0[q as int]);
                if e0.st is Started {
                    let p = choose|p: int| 0 <= p < l0.len() && (#[trigger] l0[p]).op == Op::Begin(q, e0.st->Started_0);
                    assert(l[p] == l0[p]);
                }
                match r.op {
                    Op::Call(x, d) => {
                        if q == i {
                            assert(q < l0.len());
                        }
                    },
                    Op::Begin(q2, j) => {
                        if q2 == q {
                            assert(l[i as int].op == Op::Begin(q, j));
                        }
                    },
                    _ => {},
                }
            }
        }
    }
}

/// fold's cp is the last record's cp (0 for the empty log).
pub proof fn lemma_fold_cp<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        l.len() > 0 ==> fold(c, l).cp == l.last().cp,
        l.len() == 0 ==> fold(c, l).cp == 0,
{
    if l.len() > 0 {
        assert(fold(c, l) == apply(c, fold(c, l.drop_last()), (l.len() - 1) as nat, l.last()));
    }
}

/// fold's carried holds every claim carried by a record of l; its abandoned holds every claim a
/// record Abandon of l abandons.
pub proof fn lemma_fold_carried<A>(c: Consts<A>, l: Seq<Rec>)
    ensures
        forall|i: int| 0 <= i < l.len() && (#[trigger] l[i]).carries is Some ==> fold(c, l).carried.contains(l[i].carries->0),
        forall|i: int| 0 <= i < l.len() && (#[trigger] l[i]).op is Abandon ==> fold(c, l).abandoned.contains(l[i].op->Abandon_0),
    decreases l.len(),
{
    if l.len() > 0 {
        let l0 = l.drop_last();
        let i = (l.len() - 1) as nat;
        lemma_fold_carried(c, l0);
        let f0 = fold(c, l0);
        let f = fold(c, l);
        assert(f == apply(c, f0, i, l.last()));
        assert forall|i2: int| 0 <= i2 < l.len() && (#[trigger] l[i2]).carries is Some implies f.carried.contains(l[i2].carries->0) by {
            if i2 < i {
                assert(l[i2] == l0[i2]);
            }
        }
        assert forall|i2: int| 0 <= i2 < l.len() && (#[trigger] l[i2]).op is Abandon implies f.abandoned.contains(l[i2].op->Abandon_0) by {
            if i2 < i {
                assert(l[i2] == l0[i2]);
            }
        }
    }
}

// =====================================================================================
// 5.2 M-3, M-4, M-5, U-3, U-4, E-1 (the part a state can say), E-2 and E-5: kinv, the facts about
// records, wire messages and pending claims that carry them, proved inductive alongside inv
// (theorem_kinv_init, theorem_kinv_step). No fact of kinv reads a clock.
// =====================================================================================

/// m is stored by a commit in some actor's log (fold's out, 3.2): the record at j stores m.
pub open spec fn stored<A>(c: Consts<A>, s: State<A>, m: Message) -> bool {
    exists|b: nat, j: int|
        #![trigger s.store[b].log[j]]
        s.store.contains_key(b) && 0 <= j < s.store[b].log.len() && msg_of(c, fold(c, s.store[b].log.subrange(0, j)), s.store[b].log[j])
            == Some(m)
}

/// Actor a's log decides a message with id `id`, applied when ok, refused otherwise.
pub open spec fn decided_in<A>(s: State<A>, a: nat, id: nat, ok: bool) -> bool {
    &&& s.store.contains_key(a)
    &&& exists|p: int| 0 <= p < s.store[a].log.len() && decides(#[trigger] s.store[a].log[p].op, id, ok)
}

/// op is the Claim of claim ck, claimed for ck's own actor.
pub open spec fn is_claim_of(op: Op, ck: Ck) -> bool {
    op is Claim && op->Claim_0 == ck && op->Claim_1 == ck.a
}

/// Claim(ck, ck.a, s) is in some holder actor's log.
pub open spec fn claim_in<A>(s: State<A>, ck: Ck) -> bool {
    exists|h: nat, p: int|
        #![trigger s.store[h].log[p]]
        s.store.contains_key(h) && 0 <= p < s.store[h].log.len() && is_claim_of(s.store[h].log[p].op, ck)
}

/// Abandon(ck) is in the log of ck's own actor, the claiming actor.
pub open spec fn abandon_in<A>(s: State<A>, ck: Ck) -> bool {
    &&& s.store.contains_key(ck.a)
    &&& exists|p: int| 0 <= p < s.store[ck.a].log.len() && (#[trigger] s.store[ck.a].log[p]).op == Op::Abandon(ck)
}

/// Some destination has performed key (3.6, done[d]).
pub open spec fn performed_key<A>(s: State<A>, key: nat) -> bool {
    exists|d: nat| #[trigger] s.done.contains((d, key))
}

/// Call q of actor a is the Call record at position q of a's log, and some destination has
/// performed its key.
pub open spec fn call_done<A>(c: Consts<A>, s: State<A>, a: nat, q: nat) -> bool {
    &&& s.store.contains_key(a)
    &&& q < s.store[a].log.len()
    &&& s.store[a].log[q as int].op is Call
    &&& performed_key(s, (c.call_key)(s.store[a].log[q as int].key))
}

/// A request CallReq(d, key, j): some actor's log holds a Call record for d that stores key, and
/// that call's Begin of attempt j.
pub open spec fn call_sent<A>(c: Consts<A>, s: State<A>, d: nat, key: nat, j: nat) -> bool {
    exists|a: nat, q: int, p: int|
        #![trigger s.store[a].log[q], s.store[a].log[p]]
        s.store.contains_key(a) && 0 <= q < s.store[a].log.len() && 0 <= p < s.store[a].log.len() && s.store[a].log[q].op is Call
            && s.store[a].log[q].op->Call_1 == d && (c.call_key)(s.store[a].log[q].key) == key && s.store[a].log[p].op == Op::Begin(
            q as nat,
            j,
        )
}

/// What one record r of actor a (in its log, or in a part not yet stored) says, and is true.
pub open spec fn kfacts<A>(c: Consts<A>, s: State<A>, a: nat, r: Rec) -> bool {
    &&& match r.op {
            Op::Apply(m) => m.to == a && (app_actor(c, a) ==> r.cp >= m.cp) && stored(c, s, m),
            Op::Reject(m) => m.to == a && (app_actor(c, a) ==> r.cp >= m.cp) && stored(c, s, m),
            Op::Outcome(m, res) => match res {
                Res::Applied => decided_in(s, m.to, m.id, true),
                Res::Refused => decided_in(s, m.to, m.id, false),
                Res::Unknown => true,
            },
            Op::Claim(ck, a2, _) => ck.a == a2,
            Op::Abandon(ck) => ck.a == a,
            Op::Release(ck) => abandon_in(s, ck),
            Op::End(q, _, res) => res == CallRes::Answer ==> call_done(c, s, a, q),
            Op::Settle(q) => call_done(c, s, a, q),
            _ => true,
        }
    &&& match r.carries {
            Some(ck) => needs_claim(r.op) && ck.a == a && claim_in(s, ck),
            None => true,
        }
}

/// What one wire message says, and is true.
pub open spec fn knet<A>(c: Consts<A>, s: State<A>, x: Net) -> bool {
    match x {
        Net::Msg(m) => stored(c, s, m),
        Net::MsgReply(m, ok) => decided_in(s, m.to, m.id, ok),
        Net::ClaimReq(ck, a, _, _) => ck.a == a,
        Net::ClaimAns(ck, r) => r is Granted ==> claim_in(s, ck),
        Net::Check(ck, a) => ck.a == a,
        Net::CheckAns(ck, b) => !b ==> abandon_in(s, ck),
        Net::CallReq(d, key, j) => call_sent(c, s, d, key, j),
        Net::CallAns(key, _, r) => r == CallRes::Answer ==> performed_key(s, key),
        Net::StatusAns(key, _, r) => r is Done ==> performed_key(s, key),
        _ => true,
    }
}

/// A node's pending claim attempt for actor a: its claim id names a, and its move needs a claim.
pub open spec fn pend_ok(a: nat, x: Option<Pend>) -> bool {
    x is Some ==> (x->0).ck.a == a && needs_claim((x->0).op)
}

pub open spec fn kinv<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> kfacts(c, s, a, s.store[a].log[j])
    &&& forall|n: nat, q: Part|
        #![trigger s.nodes[n].outbox.contains(q)]
        s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q) ==> kfacts(c, s, q.a, q.r)
    &&& forall|w: Append, b: nat|
        #![trigger s.wire.contains(w), w.parts.contains_key(b)]
        s.wire.contains(w) && w.parts.contains_key(b) ==> kfacts(c, s, b, w.parts[b].r)
    &&& forall|n: nat, a: nat|
        #![trigger s.nodes[n].acts[a]]
        s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a) ==> (s.nodes[n].acts[a].inflight is Some ==> kfacts(
            c,
            s,
            a,
            (s.nodes[n].acts[a].inflight->0).1,
        )) && pend_ok(a, s.nodes[n].acts[a].pend)
    &&& forall|x: Net| #[trigger] s.net.contains(x) ==> knet(c, s, x)
}

// ---- kinv's facts only grow with the logs and the destinations' done sets

pub open spec fn grows<A>(s: State<A>, s2: State<A>) -> bool {
    &&& s2.store.dom() == s.store.dom()
    &&& forall|a: nat| #[trigger] s.store.contains_key(a) ==> is_prefix(s.store[a].log, s2.store[a].log)
    &&& s.done.subset_of(s2.done)
}

pub proof fn lemma_grows_refl<A>(s: State<A>, s2: State<A>)
    requires
        s2.store == s.store,
        s2.done == s.done,
    ensures
        grows(s, s2),
{
    assert forall|a: nat| #[trigger] s.store.contains_key(a) implies is_prefix(s.store[a].log, s2.store[a].log) by {}
}

pub proof fn lemma_grows_logs<A>(s: State<A>, s2: State<A>)
    requires
        s2.store.dom() == s.store.dom(),
        forall|a: nat| #[trigger] s.store.contains_key(a) ==> s2.store[a].log == s.store[a].log,
        s2.done == s.done,
    ensures
        grows(s, s2),
{
    assert forall|a: nat| #[trigger] s.store.contains_key(a) implies is_prefix(s.store[a].log, s2.store[a].log) by {}
}

pub proof fn lemma_stored_grow<A>(c: Consts<A>, s: State<A>, s2: State<A>, m: Message)
    requires
        grows(s, s2),
        stored(c, s, m),
    ensures
        stored(c, s2, m),
{
    let (b, j) = choose|b: nat, j: int|
        #![trigger s.store[b].log[j]]
        s.store.contains_key(b) && 0 <= j < s.store[b].log.len() && msg_of(c, fold(c, s.store[b].log.subrange(0, j)), s.store[b].log[j])
            == Some(m);
    assert(is_prefix(s.store[b].log, s2.store[b].log));
    assert(s2.store[b].log.subrange(0, j) =~= s.store[b].log.subrange(0, j));
    assert(s2.store[b].log[j] == s.store[b].log[j]);
}

pub proof fn lemma_kfacts_grow<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, r: Rec)
    requires
        grows(s, s2),
        kfacts(c, s, a, r),
    ensures
        kfacts(c, s2, a, r),
{
    match r.op {
        Op::Apply(m) => {
            lemma_stored_grow(c, s, s2, m);
        },
        Op::Reject(m) => {
            lemma_stored_grow(c, s, s2, m);
        },
        Op::Outcome(m, res) => {
            if !(res is Unknown) {
                let ok = res is Applied;
                let p = choose|p: int| 0 <= p < s.store[m.to].log.len() && decides(#[trigger] s.store[m.to].log[p].op, m.id, ok);
                assert(is_prefix(s.store[m.to].log, s2.store[m.to].log));
                assert(s2.store[m.to].log[p] == s.store[m.to].log[p]);
            }
        },
        Op::Release(ck) => {
            let p = choose|p: int| 0 <= p < s.store[ck.a].log.len() && (#[trigger] s.store[ck.a].log[p]).op == Op::Abandon(ck);
            assert(is_prefix(s.store[ck.a].log, s2.store[ck.a].log));
            assert(s2.store[ck.a].log[p] == s.store[ck.a].log[p]);
        },
        Op::End(q, _, res) => {
            if res == CallRes::Answer {
                assert(is_prefix(s.store[a].log, s2.store[a].log));
                assert(s2.store[a].log[q as int] == s.store[a].log[q as int]);
                let d = choose|d: nat| #[trigger] s.done.contains((d, (c.call_key)(s.store[a].log[q as int].key)));
                assert(s2.done.contains((d, (c.call_key)(s2.store[a].log[q as int].key))));
            }
        },
        Op::Settle(q) => {
            assert(is_prefix(s.store[a].log, s2.store[a].log));
            assert(s2.store[a].log[q as int] == s.store[a].log[q as int]);
            let d = choose|d: nat| #[trigger] s.done.contains((d, (c.call_key)(s.store[a].log[q as int].key)));
            assert(s2.done.contains((d, (c.call_key)(s2.store[a].log[q as int].key))));
        },
        _ => {},
    }
    if r.carries is Some {
        let ck = r.carries->0;
        let (h, p) = choose|h: nat, p: int|
            #![trigger s.store[h].log[p]]
            s.store.contains_key(h) && 0 <= p < s.store[h].log.len() && is_claim_of(s.store[h].log[p].op, ck);
        assert(is_prefix(s.store[h].log, s2.store[h].log));
        assert(s2.store[h].log[p] == s.store[h].log[p]);
    }
}

pub proof fn lemma_knet_grow<A>(c: Consts<A>, s: State<A>, s2: State<A>, x: Net)
    requires
        grows(s, s2),
        knet(c, s, x),
    ensures
        knet(c, s2, x),
{
    match x {
        Net::Msg(m) => {
            lemma_stored_grow(c, s, s2, m);
        },
        Net::MsgReply(m, ok) => {
            let p = choose|p: int| 0 <= p < s.store[m.to].log.len() && decides(#[trigger] s.store[m.to].log[p].op, m.id, ok);
            assert(is_prefix(s.store[m.to].log, s2.store[m.to].log));
            assert(s2.store[m.to].log[p] == s.store[m.to].log[p]);
        },
        Net::ClaimAns(ck, r) => {
            if r is Granted {
                let (h, p) = choose|h: nat, p: int|
                    #![trigger s.store[h].log[p]]
                    s.store.contains_key(h) && 0 <= p < s.store[h].log.len() && is_claim_of(s.store[h].log[p].op, ck);
                assert(is_prefix(s.store[h].log, s2.store[h].log));
                assert(s2.store[h].log[p] == s.store[h].log[p]);
            }
        },
        Net::CheckAns(ck, b) => {
            if !b {
                let p = choose|p: int| 0 <= p < s.store[ck.a].log.len() && (#[trigger] s.store[ck.a].log[p]).op == Op::Abandon(ck);
                assert(is_prefix(s.store[ck.a].log, s2.store[ck.a].log));
                assert(s2.store[ck.a].log[p] == s.store[ck.a].log[p]);
            }
        },
        Net::CallReq(d, key, j) => {
            let (a, q, p) = choose|a: nat, q: int, p: int|
                #![trigger s.store[a].log[q], s.store[a].log[p]]
                s.store.contains_key(a) && 0 <= q < s.store[a].log.len() && 0 <= p < s.store[a].log.len() && s.store[a].log[q].op is Call
                    && s.store[a].log[q].op->Call_1 == d && (c.call_key)(s.store[a].log[q].key) == key && s.store[a].log[p].op
                    == Op::Begin(q as nat, j);
            assert(is_prefix(s.store[a].log, s2.store[a].log));
            assert(s2.store[a].log[q] == s.store[a].log[q]);
            assert(s2.store[a].log[p] == s.store[a].log[p]);
        },
        Net::CallAns(key, _, r) => {
            if r == CallRes::Answer {
                let d = choose|d: nat| #[trigger] s.done.contains((d, key));
                assert(s2.done.contains((d, key)));
            }
        },
        Net::StatusAns(key, _, r) => {
            if r is Done {
                let d = choose|d: nat| #[trigger] s.done.contains((d, key));
                assert(s2.done.contains((d, key)));
            }
        },
        _ => {},
    }
}

/// The general frame for kinv: the logs and done sets only grow; every record new to a log,
/// every part new to an outbox, the wire or a slot, every new pending claim and every new wire
/// message meets its facts in s2.
pub proof fn lemma_kframe<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        kinv(c, s),
        grows(s, s2),
        forall|a: nat, j: int|
            #![trigger s2.store[a].log[j]]
            s2.store.contains_key(a) && s.store[a].log.len() <= j < s2.store[a].log.len() ==> kfacts(c, s2, a, s2.store[a].log[j]),
        forall|n: nat, q: Part|
            #![trigger s2.nodes[n].outbox.contains(q)]
            s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) ==> (s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q))
                || kfacts(c, s2, q.a, q.r),
        forall|w: Append, b: nat|
            #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
            s2.wire.contains(w) && w.parts.contains_key(b) ==> s.wire.contains(w) || kfacts(c, s2, b, w.parts[b].r),
        forall|n: nat, a: nat|
            #![trigger s2.nodes[n].acts[a]]
            s2.nodes.contains_key(n) && s2.nodes[n].acts.contains_key(a) && s2.nodes[n].acts[a].inflight is Some ==> (s.nodes.contains_key(n)
                && s.nodes[n].acts.contains_key(a) && s.nodes[n].acts[a].inflight == s2.nodes[n].acts[a].inflight) || kfacts(
                c,
                s2,
                a,
                (s2.nodes[n].acts[a].inflight->0).1,
            ),
        forall|n: nat, a: nat|
            #![trigger s2.nodes[n].acts[a]]
            s2.nodes.contains_key(n) && s2.nodes[n].acts.contains_key(a) ==> pend_ok(a, s2.nodes[n].acts[a].pend),
        forall|x: Net| #[trigger] s2.net.contains(x) ==> s.net.contains(x) || knet(c, s2, x),
    ensures
        kinv(c, s2),
{
    assert forall|a: nat, j: int|
        #![trigger s2.store[a].log[j]]
        s2.store.contains_key(a) && 0 <= j < s2.store[a].log.len() implies kfacts(c, s2, a, s2.store[a].log[j]) by {
        if j < s.store[a].log.len() {
            assert(is_prefix(s.store[a].log, s2.store[a].log));
            assert(s2.store[a].log[j] == s.store[a].log[j]);
            lemma_kfacts_grow(c, s, s2, a, s.store[a].log[j]);
        }
    }
    assert forall|n: nat, q: Part|
        #![trigger s2.nodes[n].outbox.contains(q)]
        s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) implies kfacts(c, s2, q.a, q.r) by {
        if s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q) {
            lemma_kfacts_grow(c, s, s2, q.a, q.r);
        }
    }
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) implies kfacts(c, s2, b, w.parts[b].r) by {
        if s.wire.contains(w) {
            lemma_kfacts_grow(c, s, s2, b, w.parts[b].r);
        }
    }
    assert forall|n: nat, a: nat|
        #![trigger s2.nodes[n].acts[a]]
        s2.nodes.contains_key(n) && s2.nodes[n].acts.contains_key(a) implies (s2.nodes[n].acts[a].inflight is Some ==> kfacts(
            c,
            s2,
            a,
            (s2.nodes[n].acts[a].inflight->0).1,
        )) && pend_ok(a, s2.nodes[n].acts[a].pend) by {
        if s2.nodes[n].acts[a].inflight is Some && s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a)
            && s.nodes[n].acts[a].inflight == s2.nodes[n].acts[a].inflight {
            lemma_kfacts_grow(c, s, s2, a, (s.nodes[n].acts[a].inflight->0).1);
        }
    }
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies knet(c, s2, x) by {
        if s.net.contains(x) {
            lemma_knet_grow(c, s, s2, x);
        }
    }
}

/// The plain frame: logs and done unchanged, parts, slots and pending claims unchanged (or
/// gone), and new wire messages meeting their facts.
pub proof fn lemma_kframe_plain<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        kinv(c, s),
        s2.store == s.store,
        s.done.subset_of(s2.done),
        s2.wire.subset_of(s.wire),
        s2.nodes.dom() =~= s.nodes.dom(),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> s2.nodes[n].outbox.subset_of(s.nodes[n].outbox),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom(),
        forall|n: nat, a: nat|
            #![trigger s2.nodes[n].acts[a]]
            s.nodes.contains_key(n) && s.nodes[n].acts.contains_key(a) ==> (s2.nodes[n].acts[a].inflight is Some
                ==> s2.nodes[n].acts[a].inflight == s.nodes[n].acts[a].inflight) && (s2.nodes[n].acts[a].pend is Some
                ==> s2.nodes[n].acts[a].pend == s.nodes[n].acts[a].pend),
        forall|x: Net| #[trigger] s2.net.contains(x) ==> s.net.contains(x) || knet(c, s2, x),
    ensures
        kinv(c, s2),
{
    assert(grows(s, s2)) by {
        assert forall|a: nat| #[trigger] s.store.contains_key(a) implies is_prefix(s.store[a].log, s2.store[a].log) by {}
    }
    assert forall|n: nat, q: Part|
        #![trigger s2.nodes[n].outbox.contains(q)]
        s2.nodes.contains_key(n) && s2.nodes[n].outbox.contains(q) implies (s.nodes.contains_key(n) && s.nodes[n].outbox.contains(q))
        || kfacts(c, s2, q.a, q.r) by {
        assert(s.nodes.contains_key(n));
    }
    assert forall|n: nat, a: nat|
        #![trigger s2.nodes[n].acts[a]]
        s2.nodes.contains_key(n) && s2.nodes[n].acts.contains_key(a) implies pend_ok(a, s2.nodes[n].acts[a].pend) by {
        assert(s.nodes.contains_key(n));
        assert(s.nodes[n].acts.contains_key(a));
        assert(pend_ok(a, s.nodes[n].acts[a].pend));
    }
    lemma_kframe(c, s, s2);
}

/// A step that changes no log, done set, part, slot, pending claim or wire message.
pub proof fn lemma_kmem<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        kinv(c, s),
        s2.store == s.store,
        s.done.subset_of(s2.done),
        s2.wire.subset_of(s.wire),
        s2.net.subset_of(s.net),
        s2.nodes.dom() =~= s.nodes.dom(),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> s2.nodes[n].outbox == s.nodes[n].outbox && s2.nodes[n].acts
            == s.nodes[n].acts,
    ensures
        kinv(c, s2),
{
    lemma_kframe_plain(c, s, s2);
}

/// Adding one wire message that meets its facts, to a state that otherwise keeps kinv's reads.
pub proof fn lemma_kmem_net<A>(c: Consts<A>, s: State<A>, s1: State<A>, x: Net)
    requires
        kinv(c, s),
        s1.store == s.store,
        s.done.subset_of(s1.done),
        s1.wire.subset_of(s.wire),
        s1.net.subset_of(s.net),
        s1.nodes.dom() =~= s.nodes.dom(),
        forall|n: nat| #[trigger] s.nodes.contains_key(n) ==> s1.nodes[n].outbox == s.nodes[n].outbox && s1.nodes[n].acts
            == s.nodes[n].acts,
        knet(c, with_net(s1, x), x),
    ensures
        kinv(c, with_net(s1, x)),
{
    lemma_kframe_plain(c, s, with_net(s1, x));
}

// ---- kinv: staging, and the facts each staged record meets

/// Staging a record r that meets its facts, with a pending claim that does too.
pub proof fn lemma_kstage<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>, r: Rec)
    requires
        kinv(c, s),
        has_act(s, n, a),
        kfacts(c, s, a, r),
        pend_ok(a, y.pend),
    ensures
        kinv(c, staged(s, n, a, y, r)),
{
    let s2 = staged(s, n, a, y, r);
    let p = vlen(y.view);
    let q = Part { a: a, e: y.epoch, p: p, r: r };
    lemma_grows_refl(s, s2);
    lemma_kfacts_grow(c, s, s2, a, r);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) implies (s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2))
        || kfacts(c, s2, q2.a, q2.r) by {
        if m == n && q2 == q {
        }
    }
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
        && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s2.nodes[m].acts[b].inflight) || kfacts(
        c,
        s2,
        b,
        (s2.nodes[m].acts[b].inflight->0).1,
    ) by {
        if !(m == n && b == a) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
        if !(m == n && b == a) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    lemma_kframe(c, s, s2);
}

/// The message a decision decides is stored (M-4), from the Msg it was received from.
pub proof fn lemma_kstage_kernel<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, op: Op)
    requires
        kinv(c, s),
        holder(s, n, a),
        stage_kernel(c, s, s2, n, a, op),
        kfacts(c, s, a, build(c, s, n, a, kernel_key(op), None, op, None)),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    assert(pend_ok(a, x.pend));
    lemma_kstage(c, s, n, a, x, build(c, s, n, a, kernel_key(op), None, op, None));
}

/// A call of a view, as fold reads it, is a Call record of the log with its key.
pub proof fn lemma_view_call<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        has_act(s, n, a),
        vfold(c, act(s, n, a).view).calls.contains_key(q),
    ensures
        ({
            let e = vfold(c, act(s, n, a).view).calls[q];
            let l = s.store[a].log;
            &&& q < l.len()
            &&& l[q as int].op == Op::Call(e.x, e.dest)
            &&& e.key == (c.call_key)(l[q as int].key)
            &&& (e.st is Started ==> exists|p: int| 0 <= p < l.len() && (#[trigger] l[p]).op == Op::Begin(q, e.st->Started_0))
        }),
{
    let x = act(s, n, a);
    let l = s.store[a].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, s.nodes[n].up));
    lemma_view(c, x.view, l);
    let pre = l.subrange(0, vlen(x.view) as int);
    lemma_fold_calls(c, pre);
    let e = vfold(c, x.view).calls[q];
    assert(call_ok(c, pre, q, e));
    assert(pre[q as int] == l[q as int]);
    if e.st is Started {
        let p = choose|p: int| 0 <= p < pre.len() && (#[trigger] pre[p]).op == Op::Begin(q, e.st->Started_0);
        assert(pre[p] == l[p]);
    }
}

/// A message pending in a view's out was stored by a record of the log (M-4).
pub proof fn lemma_view_stored<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        has_act(s, n, a),
        g_confirmed(vfold(c, act(s, n, a).view), m),
    ensures
        stored(c, s, m),
{
    let x = act(s, n, a);
    let l = s.store[a].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, a, x, s.nodes[n].up));
    lemma_view(c, x.view, l);
    let pre = l.subrange(0, vlen(x.view) as int);
    lemma_fold_out(c, pre);
    let e = vfold(c, x.view).out[m.id];
    assert(out_ok(c, pre, m.id, e));
    assert(pre.subrange(0, e.pos as int) =~= l.subrange(0, e.pos as int));
    assert(pre[e.pos as int] == l[e.pos as int]);
    assert(s.store[a].log[e.pos as int] == l[e.pos as int]);
}

/// A view's hold names the actor of each claim it holds.
pub proof fn lemma_view_hold<A>(c: Consts<A>, s: State<A>, n: nat, h: nat, sl: nat)
    requires
        inv(c, s),
        kinv(c, s),
        has_act(s, n, h),
        vfold(c, act(s, n, h).view).hold.contains_key(sl),
    ensures
        match vfold(c, act(s, n, h).view).hold[sl] {
            Hold::Claimed(ck, a) => ck.a == a,
            Hold::Bound(ck, a) => ck.a == a,
        },
{
    let x = act(s, n, h);
    let l = s.store[h].log;
    assert(node_ok_of(c, s, n, s.nodes[n]));
    assert(act_ok_of(c, s, n, h, x, s.nodes[n].up));
    lemma_view(c, x.view, l);
    let pre = l.subrange(0, vlen(x.view) as int);
    assert forall|i: int| 0 <= i < pre.len() && (#[trigger] pre[i]).op is Claim implies pre[i].op->Claim_0.a == pre[i].op->Claim_1 by {
        assert(pre[i] == l[i]);
        assert(kfacts(c, s, h, l[i]));
    }
    lemma_fold_hold(c, pre);
}

// ---- kinv is kept by every step: one lemma per step

/// A client move's record, carrying no claim, says nothing kinv reads.
pub proof fn lemma_kfacts_client<A>(c: Consts<A>, s: State<A>, a: nat, r: Rec)
    requires
        is_client_op(r.op),
        r.carries is None,
    ensures
        kfacts(c, s, a, r),
{
    match r.op {
        Op::Create(_, _) => {},
        Op::Spawn(_, _) => {},
        Op::Arm(_, _) => {},
        Op::Cancel(_) => {},
        Op::Close(_) => {},
        Op::Send(_, _) => {},
        Op::Call(_, _) => {},
        Op::Spend(_, _) => {},
        Op::Change => {},
        _ => {},
    }
}

/// recoverTail's record keeps the found record's op and claim, with the new holder's cp, which
/// for a decision at an actor of the app is at least the message's (Receive's G-CP).
pub proof fn lemma_kfacts_remake<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, r0: Rec)
    requires
        kfacts(c, s, a, r0),
        (r0.op is Apply || r0.op is Reject) ==> (c.other.contains(a) || g_cp(decided(r0.op).cp, s.nodes[n].adopted)),
    ensures
        kfacts(c, s, a, remake(c, s, n, a, r0)),
{
}

/// confirmed(n, a, p, r) for the log's record at p: its wire reply meets its facts.
pub proof fn lemma_k_confirmed<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, p: nat, r: Rec)
    requires
        kinv(c, s),
        s.store.contains_key(a),
        s.nodes.contains_key(n),
        p < s.store[a].log.len(),
        s.store[a].log[p as int] == r,
    ensures
        kinv(c, confirmed_state(s, n, a, p, r)),
{
    let s2 = confirmed_state(s, n, a, p, r);
    assert(kfacts(c, s, a, s.store[a].log[p as int]));
    assert(s2.store == s.store);
    assert(s2.done == s.done);
    assert(s2.wire == s.wire);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].outbox == s.nodes[m].outbox && s2.nodes[m].acts
        == s.nodes[m].acts by {}
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies s.net.contains(x) || knet(c, s2, x) by {
        if !s.net.contains(x) {
            assert(x == reply_net(r)->0);
            match r.op {
                Op::Apply(m) => {
                    assert(decides(s2.store[a].log[p as int].op, m.id, true));
                },
                Op::Reject(m) => {
                    assert(decides(s2.store[a].log[p as int].op, m.id, false));
                },
                Op::Claim(ck, a2, sl) => {
                    assert(is_claim_of(s2.store[a].log[p as int].op, ck));
                },
                Op::Abandon(ck) => {
                    assert(s2.store[ck.a].log[p as int].op == Op::Abandon(ck));
                },
                _ => {},
            }
        }
    }
    lemma_kframe_plain(c, s, s2);
}

pub proof fn lemma_k_request<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, k: nat, op: Op, who: nat, br: ReqBranch)
    requires
        inv(c, s),
        kinv(c, s),
        request(c, s, s2, n, a, k, op, who, br),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let p = vlen(x.view);
    let key = Key::Client(k);
    let f: Fp = Some((op, who));
    if g_dedup(c, st, key, clock(s, n)) {
        lemma_kmem(c, s, s2);
    } else {
        match br {
            ReqBranch::NoCommit => {
                lemma_kmem(c, s, s2);
            },
            ReqBranch::NeedsClaim => {
                let ck = Ck { a: a, k: k, e: x.epoch, p: p };
                let t = claim_target(c, op);
                let y = ActSt { pend: Some(Pend { ck: ck, k: k, op: op, who: who }), ..x };
                lemma_grows_refl(s, s2);
                assert(s2.nodes.dom() =~= s.nodes.dom());
                assert forall|m: nat, b: nat|
                    #![trigger s2.nodes[m].acts[b]]
                    s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
                    if !(m == n && b == a) {
                        assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
                    }
                }
                assert forall|m: nat, b: nat|
                    #![trigger s2.nodes[m].acts[b]]
                    s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
                    && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s2.nodes[m].acts[b].inflight) || kfacts(
                    c,
                    s2,
                    b,
                    (s2.nodes[m].acts[b].inflight->0).1,
                ) by {
                    if !(m == n && b == a) {
                        assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
                    }
                }
                lemma_kframe(c, s, s2);
            },
            ReqBranch::Commit => {
                let r = build(c, s, n, a, key, f, op, None);
                lemma_kfacts_client(c, s, a, r);
                lemma_kstage(c, s, n, a, x, r);
            },
        }
    }
}

pub proof fn lemma_k_flush<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, parts: Map<nat, Part>)
    requires
        kinv(c, s),
        flush(c, s, s2, n, parts),
    ensures
        kinv(c, s2),
{
    let nd = s.nodes[n];
    let w0 = Append { n: n, parts: parts };
    lemma_grows_refl(s, s2);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) implies (s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2))
        || kfacts(c, s2, q2.a, q2.r) by {}
    assert forall|w: Append, b: nat|
        #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
        s2.wire.contains(w) && w.parts.contains_key(b) implies s.wire.contains(w) || kfacts(c, s2, b, w.parts[b].r) by {
        if w == w0 {
            assert(nd.outbox.contains(parts[b]));
            assert(kfacts(c, s, parts[b].a, parts[b].r));
            lemma_kfacts_grow(c, s, s2, b, parts[b].r);
        }
    }
    assert forall|m: nat| #[trigger] s.nodes.contains_key(m) implies s2.nodes[m].acts == s.nodes[m].acts by {}
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
        assert(s.nodes[m].acts.contains_key(b));
        assert(pend_ok(b, s.nodes[m].acts[b].pend));
    }
    lemma_kframe(c, s, s2);
}

/// StoreReceive, accepted: the logs grow by the Append's parts, which meet their facts.
#[verifier::spinoff_prover]
pub proof fn lemma_k_sr_logs<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        kinv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        grows(s, sr_state(s, w0, d)),
        forall|b: nat, j: int|
            #![trigger sr_state(s, w0, d).store[b].log[j]]
            sr_state(s, w0, d).store.contains_key(b) && s.store[b].log.len() <= j < sr_state(s, w0, d).store[b].log.len() ==> kfacts(
                c,
                sr_state(s, w0, d),
                b,
                sr_state(s, w0, d).store[b].log[j],
            ),
{
    let s2 = sr_state(s, w0, d);
    lemma_sr_store(c, s, w0, d);
    assert(append_ok(c, s, w0));
    assert(grows(s, s2)) by {
        assert forall|b: nat| #[trigger] s.store.contains_key(b) implies is_prefix(s.store[b].log, s2.store[b].log) by {
            if w0.parts.contains_key(b) {
                assert(s2.store[b].log == s.store[b].log.push(w0.parts[b].r));
                assert forall|i: int| 0 <= i < s.store[b].log.len() implies s.store[b].log[i] == s2.store[b].log[i] by {}
            }
        }
    }
    assert forall|b: nat, j: int|
        #![trigger s2.store[b].log[j]]
        s2.store.contains_key(b) && s.store[b].log.len() <= j < s2.store[b].log.len() implies kfacts(c, s2, b, s2.store[b].log[j]) by {
        assert(w0.parts.contains_key(b));
        assert(s2.store[b].log[j] == w0.parts[b].r);
        lemma_kfacts_grow(c, s, s2, b, w0.parts[b].r);
    }
}

/// StoreReceive, accepted: the reply of one confirmed part is about its record, now in the log.
#[verifier::spinoff_prover]
pub proof fn lemma_k_reply_one<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool, b: nat)
    requires
        inv(c, s),
        kinv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
        w0.parts.contains_key(b),
        reply_net(w0.parts[b].r) is Some,
    ensures
        knet(c, sr_state(s, w0, d), reply_net(w0.parts[b].r)->0),
{
    let s2 = sr_state(s, w0, d);
    lemma_sr_store(c, s, w0, d);
    assert(append_ok(c, s, w0));
    let q = w0.parts[b];
    assert(kfacts(c, s, b, q.r));
    let pos = s.store[b].log.len() as int;
    assert(s2.store[b].log[pos] == q.r);
    match q.r.op {
        Op::Apply(m) => {
            assert(decides(s2.store[b].log[pos].op, m.id, true));
        },
        Op::Reject(m) => {
            assert(decides(s2.store[b].log[pos].op, m.id, false));
        },
        Op::Claim(ck, a2, sl) => {
            assert(is_claim_of(s2.store[b].log[pos].op, ck));
        },
        Op::Abandon(ck) => {
            assert(s2.store[ck.a].log[pos].op == Op::Abandon(ck));
        },
        _ => {},
    }
}

/// StoreReceive, accepted: each new reply is about its part's record, now in the log.
#[verifier::spinoff_prover]
pub proof fn lemma_k_sr_net<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        kinv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        forall|x: Net| #[trigger] sr_state(s, w0, d).net.contains(x) ==> s.net.contains(x) || knet(c, sr_state(s, w0, d), x),
{
    let s2 = sr_state(s, w0, d);
    assert forall|x: Net| #[trigger] s2.net.contains(x) implies s.net.contains(x) || knet(c, s2, x) by {
        if !s.net.contains(x) {
            assert(sr_net(s, w0, d).contains(x));
            let b = choose|b: nat| #![auto] w0.parts.dom().filter(|b: nat| sr_net_of(s, w0, d, b)).contains(b) && x == reply_net(
                w0.parts[b].r,
            )->0;
            assert(sr_net_of(s, w0, d, b));
            lemma_k_reply_one(c, s, w0, d, b);
        }
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_k_sr<A>(c: Consts<A>, s: State<A>, w0: Append, d: bool)
    requires
        inv(c, s),
        kinv(c, s),
        s.wire.contains(w0),
        accepts(c, s, w0),
    ensures
        kinv(c, sr_state(s, w0, d)),
{
    let s2 = sr_state(s, w0, d);
    lemma_k_sr_logs(c, s, w0, d);
    lemma_k_sr_net(c, s, w0, d);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) implies (s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2))
        || kfacts(c, s2, q2.a, q2.r) by {}
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
        && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s2.nodes[m].acts[b].inflight) || kfacts(
        c,
        s2,
        b,
        (s2.nodes[m].acts[b].inflight->0).1,
    ) by {}
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
        assert(s.nodes[m].acts.contains_key(b));
        assert(pend_ok(b, s.nodes[m].acts[b].pend));
    }
    lemma_kframe(c, s, s2);
}

pub proof fn lemma_k_store_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        kinv(c, s),
        store_receive(c, s, s2, w, d),
    ensures
        kinv(c, s2),
{
    if accepts(c, s, w) {
        lemma_k_sr(c, s, w, d);
    }
}

pub proof fn lemma_k_sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        kinv(c, s),
        sync(c, s, s2, n, a),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let lost = st.epoch != x.epoch;
    let v2 = g_load(s, n, a);
    let inf2: Option<(nat, Rec)> = if lost {
        None
    } else {
        match x.inflight {
            Some(pr) => if st.log.len() > pr.0 { None } else { x.inflight },
            None => None,
        }
    };
    let y = ActSt {
        view: v2,
        disk: v2,
        inflight: inf2,
        role: if lost { Role::Follower } else { x.role },
        pend: if lost { None } else { x.pend },
        ..x
    };
    let s1 = with_act(s, n, a, y);
    lemma_grows_refl(s, s1);
    assert(s1.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, b: nat|
        #![trigger s1.nodes[m].acts[b]]
        s1.nodes.contains_key(m) && s1.nodes[m].acts.contains_key(b) && s1.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
        && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s1.nodes[m].acts[b].inflight) || kfacts(
        c,
        s1,
        b,
        (s1.nodes[m].acts[b].inflight->0).1,
    ) by {
        if !(m == n && b == a) {
            assert(s1.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|m: nat, b: nat|
        #![trigger s1.nodes[m].acts[b]]
        s1.nodes.contains_key(m) && s1.nodes[m].acts.contains_key(b) implies pend_ok(b, s1.nodes[m].acts[b].pend) by {
        if !(m == n && b == a) {
            assert(s1.nodes[m].acts[b] == s.nodes[m].acts[b]);
        } else {
            assert(pend_ok(a, x.pend));
        }
    }
    lemma_kframe(c, s, s1);
    if x.inflight is Some {
        let pr = x.inflight->0;
        let q = Part { a: a, e: x.epoch, p: pr.0, r: pr.1 };
        if st.log.len() > pr.0 {
            if g_ack(st.log, pr.0, pr.1) {
                lemma_k_confirmed(c, s1, n, a, pr.0, pr.1);
            }
        } else if g_settle(s, n, a, q) {
            let w1 = Append { n: n, parts: Map::<nat, Part>::empty().insert(a, q) };
            assert(s2 == with_wire(s1, w1));
            lemma_grows_refl(s1, s2);
            assert(kfacts(c, s1, a, pr.1)) by {
                assert(s1.nodes[n].acts[a] == y);
            }
            assert forall|w: Append, b: nat|
                #![trigger s2.wire.contains(w), w.parts.contains_key(b)]
                s2.wire.contains(w) && w.parts.contains_key(b) implies s1.wire.contains(w) || kfacts(c, s2, b, w.parts[b].r) by {
                if w == w1 {
                    assert(b == a);
                    lemma_kfacts_grow(c, s1, s2, a, pr.1);
                }
            }
            lemma_kframe(c, s1, s2);
        }
    }
}

/// A takeover (Acquire, AcquireAll, the seal) keeps every log; the taker's states for the actors it
/// takes lose their slot and pending claim.
pub proof fn lemma_k_take<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        kinv(c, s),
        s2.store.dom() == s.store.dom(),
        forall|b: nat| #[trigger] s.store.contains_key(b) ==> s2.store[b].log == s.store[b].log,
        s2.done == s.done,
        s2.wire == s.wire,
        s2.net == s.net,
        s2.nodes.dom() =~= s.nodes.dom(),
        forall|m: nat| #[trigger] s.nodes.contains_key(m) && m != n ==> s2.nodes[m] == s.nodes[m],
        s2.nodes[n].outbox == s.nodes[n].outbox,
        s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom(),
        forall|b: nat|
            #[trigger] s.nodes[n].acts.contains_key(b) ==> s2.nodes[n].acts[b] == s.nodes[n].acts[b] || (s2.nodes[n].acts[b].inflight is None
                && s2.nodes[n].acts[b].pend is None),
        s.nodes.contains_key(n),
    ensures
        kinv(c, s2),
{
    lemma_grows_logs(s, s2);
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
        && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s2.nodes[m].acts[b].inflight) || kfacts(
        c,
        s2,
        b,
        (s2.nodes[m].acts[b].inflight->0).1,
    ) by {}
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
        assert(s.nodes[m].acts.contains_key(b));
        assert(pend_ok(b, s.nodes[m].acts[b].pend));
    }
    assert forall|m: nat, q2: Part|
        #![trigger s2.nodes[m].outbox.contains(q2)]
        s2.nodes.contains_key(m) && s2.nodes[m].outbox.contains(q2) implies (s.nodes.contains_key(m) && s.nodes[m].outbox.contains(q2))
        || kfacts(c, s2, q2.a, q2.r) by {}
    lemma_kframe(c, s, s2);
}

pub proof fn lemma_k_acquire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        kinv(c, s),
        acquire(c, s, s2, n, a),
    ensures
        kinv(c, s2),
{
    assert(s2.store.dom() =~= s.store.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_k_take(c, s, s2, n);
}

pub proof fn lemma_k_acquire_all<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, g: nat)
    requires
        kinv(c, s),
        acquire_all(c, s, s2, n, g),
    ensures
        kinv(c, s2),
{
    assert(s2.store.dom() =~= s.store.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_k_take(c, s, s2, n);
}

/// A step that changes only node n's state for actor a, keeping its slot and pending claim.
pub proof fn lemma_k_act<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, y: ActSt<A>)
    requires
        kinv(c, s),
        has_act(s, n, a),
        y.inflight == act(s, n, a).inflight || y.inflight is None,
        y.pend == act(s, n, a).pend || y.pend is None,
    ensures
        kinv(c, with_act(s, n, a, y)),
{
    let s2 = with_act(s, n, a, y);
    lemma_grows_refl(s, s2);
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) && s2.nodes[m].acts[b].inflight is Some implies (s.nodes.contains_key(m)
        && s.nodes[m].acts.contains_key(b) && s.nodes[m].acts[b].inflight == s2.nodes[m].acts[b].inflight) || kfacts(
        c,
        s2,
        b,
        (s2.nodes[m].acts[b].inflight->0).1,
    ) by {
        if !(m == n && b == a) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        }
    }
    assert forall|m: nat, b: nat|
        #![trigger s2.nodes[m].acts[b]]
        s2.nodes.contains_key(m) && s2.nodes[m].acts.contains_key(b) implies pend_ok(b, s2.nodes[m].acts[b].pend) by {
        if !(m == n && b == a) {
            assert(s2.nodes[m].acts[b] == s.nodes[m].acts[b]);
        } else {
            assert(pend_ok(a, act(s, n, a).pend));
        }
    }
    lemma_kframe(c, s, s2);
}

pub proof fn lemma_k_recover<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, found: Option<Part>)
    requires
        inv(c, s),
        kinv(c, s),
        recover(c, s, s2, n, a, found),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let st = s.store[a];
    let v2 = g_load(s, n, a);
    let y = ActSt { view: v2, disk: v2, ..x };
    if st.epoch != x.epoch {
        lemma_k_act(c, s, n, a, ActSt { role: Role::Follower, ..y });
    } else {
        match found {
            None => {
                lemma_k_act(c, s, n, a, ActSt { role: Role::Holder, loaded: true, ..y });
            },
            Some(q) => {
                let w = choose|w: Append| #[trigger] s.wire.contains(w) && w.parts.contains_key(q.a) && w.parts[q.a] == q;
                assert(kfacts(c, s, q.a, w.parts[q.a].r));
                lemma_kfacts_remake(c, s, n, a, q.r);
                lemma_kstage(c, s, n, a, y, remake(c, s, n, a, q.r));
            },
        }
    }
}

pub proof fn lemma_k_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        kinv(c, s),
        receive(c, s, s2, n, a, m),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let k = Key::Kernel(Digest::Decision(m.id));
    if g_mdedup(c, st, k, clock(s, n)) {
        let e = st.seen[k];
        let ok = decision_at(x.view, e)->0;
        let l = s.store[a].log;
        lemma_entry(c, s, n, a, k);
        lemma_decision_key(l[e.0 as int], m.id);
        assert(decides(l[e.0 as int].op, m.id, ok));
        let s1 = with_net(s, Net::MsgReply(m, ok));
        assert(s2 == with_answer(s1, Some(Answer::MsgReply(a, m, ok, e.0))));
        assert(decides(s2.store[m.to].log[e.0 as int].op, m.id, ok));
        lemma_kframe_plain(c, s, s2);
    } else {
        let op = if applies(c, s, n, a, st, m) { Op::Apply(m) } else { Op::Reject(m) };
        assert(knet(c, s, Net::Msg(m)));
        lemma_kstage_kernel(c, s, s2, n, a, op);
    }
}

pub proof fn lemma_k_receive_reply<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message, ok: bool)
    requires
        kinv(c, s),
        receive_reply(c, s, s2, n, a, m, ok),
    ensures
        kinv(c, s2),
{
    assert(knet(c, s, Net::MsgReply(m, ok)));
    lemma_kstage_kernel(c, s, s2, n, a, Op::Outcome(m, if ok { Res::Applied } else { Res::Refused }));
}

pub proof fn lemma_k_end_unknown<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        kinv(c, s),
        end_unknown(c, s, s2, n, a, m),
    ensures
        kinv(c, s2),
{
    lemma_kstage_kernel(c, s, s2, n, a, Op::Outcome(m, Res::Unknown));
}

pub proof fn lemma_k_grant_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        kinv(c, s),
        grant_claim(c, s, s2, n, h, ck, a, sl),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    let kc = Key::Claim(ck);
    if st.seen.contains_key(kc) {
        if st.hold.contains_key(sl) && names(st.hold[sl], ck) {
            let p = st.seen[kc].0;
            let l = s.store[h].log;
            lemma_entry(c, s, n, h, kc);
            lemma_claim_key(l[p as int], ck);
            assert(kfacts(c, s, h, l[p as int]));
            assert(is_claim_of(s2.store[h].log[p as int].op, ck));
        }
        lemma_kframe_plain(c, s, s2);
    } else if !st.hold.contains_key(sl) {
        assert(knet(c, s, Net::ClaimReq(ck, a, h, sl)));
        lemma_kstage_kernel(c, s, s2, n, h, Op::Claim(ck, a, sl));
    } else if st.hold[sl] is Claimed && st.hold[sl]->Claimed_1 == a {
    } else {
        lemma_kframe_plain(c, s, s2);
    }
}

/// GotClaim's staged move carries its pending claim: a claim of its own actor, granted (its Claim
/// is in a log), on a move that needs one.
pub proof fn lemma_k_got_claim_facts<A>(c: Consts<A>, s: State<A>, a: nat, pd: Pend, r: Rec)
    requires
        pend_ok(a, Some(pd)),
        knet(c, s, Net::ClaimAns(pd.ck, ClaimRes::Granted)),
        r.op == pd.op,
        r.carries == Some(pd.ck),
    ensures
        kfacts(c, s, a, r),
{
    match pd.op {
        Op::Create(_, _) => {},
        Op::Spend(_, _) => {},
        _ => {},
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_k_got_claim_stage<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, r: Rec)
    requires
        inv(c, s),
        kinv(c, s),
        has_act(s, n, a),
        act(s, n, a).pend is Some,
        s.net.contains(Net::ClaimAns((act(s, n, a).pend->0).ck, ClaimRes::Granted)),
        r.op == (act(s, n, a).pend->0).op,
        r.carries == Some((act(s, n, a).pend->0).ck),
    ensures
        kinv(c, staged(s, n, a, ActSt { pend: None, ..act(s, n, a) }, r)),
{
    let x = act(s, n, a);
    let pd = x.pend->0;
    assert(pend_ok(a, x.pend));
    assert(knet(c, s, Net::ClaimAns(pd.ck, ClaimRes::Granted)));
    lemma_k_got_claim_facts(c, s, a, pd, r);
    lemma_kstage(c, s, n, a, ActSt { pend: None, ..x }, r);
}

pub proof fn lemma_k_got_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, res: ClaimRes)
    requires
        inv(c, s),
        kinv(c, s),
        got_claim(c, s, s2, n, a, res),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let pd = x.pend->0;
    let y = ActSt { pend: None, ..x };
    let st = vfold(c, x.view);
    let key = Key::Client(pd.k);
    let f: Fp = Some((pd.op, pd.who));
    let r = build(c, s, n, a, key, f, pd.op, Some(pd.ck));
    let s1 = with_act(s, n, a, y);
    if res is Granted && (c.allowed)(st, pd.op, cp_of(c, s, n, a)) && g_claim(st, r) && !g_dedup(c, st, key, clock(s, n)) {
        lemma_k_got_claim_stage(c, s, n, a, r);
    } else {
        lemma_k_act(c, s, n, a, y);
        if s2 != s1 {
            lemma_kmem(c, s1, s2);
        }
    }
}

pub proof fn lemma_k_answer_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, ck: Ck)
    requires
        inv(c, s),
        kinv(c, s),
        answer_check(c, s, s2, n, a, ck),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let ka = Key::Kernel(Digest::Abandon(ck));
    if st.abandoned.contains(ck) {
        let l = s.store[a].log;
        assert(node_ok_of(c, s, n, s.nodes[n]));
        assert(act_ok_of(c, s, n, a, x, true));
        lemma_view(c, x.view, l);
        let pre = l.subrange(0, vlen(x.view) as int);
        lemma_fold(c, pre);
        lemma_fold_abandoned(c, pre, ck);
        let i = choose|i: int| 0 <= i < pre.len() && (#[trigger] pre[i]).op == Op::Abandon(ck);
        assert(pre[i] == l[i]);
        assert(actor_ok(c, s.store[a]));
        assert(rec_ok(c, s.store[a], i));
        assert(pre[i].key == ka);
        let p = st.seen[ka].0;
        lemma_entry(c, s, n, a, ka);
        lemma_abandon_key(l[p as int], ck);
        assert(kfacts(c, s, a, l[p as int]));
        assert(s2.store[ck.a].log[p as int].op == Op::Abandon(ck));
        lemma_kframe_plain(c, s, s2);
    } else if st.carried.contains(ck) {
        lemma_kframe_plain(c, s, s2);
    } else {
        assert(knet(c, s, Net::Check(ck, a)));
        lemma_kstage_kernel(c, s, s2, n, a, Op::Abandon(ck));
    }
}

pub proof fn lemma_k_settle_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, bound: bool)
    requires
        kinv(c, s),
        settle_claim(c, s, s2, n, h, ck, bound),
    ensures
        kinv(c, s2),
{
    if bound {
        lemma_kstage_kernel(c, s, s2, n, h, Op::Bind(ck));
    } else {
        assert(knet(c, s, Net::CheckAns(ck, false)));
        lemma_kstage_kernel(c, s, s2, n, h, Op::Release(ck));
    }
}

pub proof fn lemma_k_adopt<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        kinv(c, s),
        adopt(c, s, s2, n, v),
    ensures
        kinv(c, s2),
{
    let nd = s.nodes[n];
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= nd.acts.dom());
    lemma_kframe_plain(c, s, s2);
}

pub proof fn lemma_k_end_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat, res: CallRes)
    requires
        inv(c, s),
        kinv(c, s),
        end_call(c, s, s2, n, a, q, j, res),
    ensures
        kinv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    lemma_view_call(c, s, n, a, q);
    if res == CallRes::Answer {
        assert(s.net.contains(Net::CallAns(e.key, j, res)));
        assert(knet(c, s, Net::CallAns(e.key, j, res)));
    }
    lemma_kstage_kernel(c, s, s2, n, a, Op::End(q, j, res));
}

pub proof fn lemma_k_got_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, res: StatusRes)
    requires
        inv(c, s),
        kinv(c, s),
        got_status(c, s, s2, n, a, q, res),
    ensures
        kinv(c, s2),
{
    match res {
        StatusRes::Done => {
            let e = vfold(c, act(s, n, a).view).calls[q];
            lemma_view_call(c, s, n, a, q);
            assert(knet(c, s, Net::StatusAns(e.key, e.tries, res)));
            lemma_kstage_kernel(c, s, s2, n, a, Op::Settle(q));
        },
        _ => {
            lemma_kmem(c, s, s2);
        },
    }
}

pub proof fn lemma_k_send_call<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat, j: nat)
    requires
        inv(c, s),
        kinv(c, s),
        send_call(c, s, s2, n, a, q, j),
    ensures
        kinv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    let nd = s.nodes[n];
    lemma_view_call(c, s, n, a, q);
    let l = s.store[a].log;
    let p = choose|p: int| 0 <= p < l.len() && (#[trigger] l[p]).op == Op::Begin(q, j);
    let s1 = with_node(s, n, NodeSt { began: nd.began.remove((a, q, j)), called: nd.called.insert((a, q, j)), ..nd });
    assert(s2 == with_net(s1, Net::CallReq(e.dest, g_key(e), j)));
    assert(s2.store[a].log[q as int] == l[q as int]);
    assert(s2.store[a].log[p] == l[p]);
    assert(call_sent(c, s2, e.dest, g_key(e), j));
    lemma_kmem_net(c, s, s1, Net::CallReq(e.dest, g_key(e), j));
}

pub proof fn lemma_k_deliver<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        kinv(c, s),
        deliver(c, s, s2, n, a, m),
    ensures
        kinv(c, s2),
{
    lemma_view_stored(c, s, n, a, m);
    lemma_grows_refl(s, s2);
    lemma_stored_grow(c, s, s2, m);
    lemma_kmem_net(c, s, s, Net::Msg(m));
}

pub proof fn lemma_k_ask_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        kinv(c, s),
        ask_check(c, s, s2, n, h, ck, a, sl),
    ensures
        kinv(c, s2),
{
    lemma_view_hold(c, s, n, h, sl);
    lemma_kmem_net(c, s, s, Net::Check(ck, a));
}

pub proof fn lemma_k_perform<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j: nat, br: PerformBranch)
    requires
        kinv(c, s),
        perform(c, s, s2, d, key, j, br),
    ensures
        kinv(c, s2),
{
    let s1 = perform_state(c, s, d, key);
    assert(s.done.subset_of(s1.done));
    assert(s1.done.contains((d, key)));
    assert(with_net(s1, Net::CallAns(key, j, CallRes::Answer)).done.contains((d, key)));
    match br {
        PerformBranch::Answer => {
            lemma_kmem_net(c, s, s1, Net::CallAns(key, j, CallRes::Answer));
        },
        PerformBranch::Silent => {
            lemma_kmem(c, s, s2);
        },
        PerformBranch::Transient => {
            lemma_kmem_net(c, s, s, Net::CallAns(key, j, CallRes::Transient));
        },
    }
}

pub proof fn lemma_k_answer_status<A>(c: Consts<A>, s: State<A>, s2: State<A>, d: nat, key: nat, j0: nat, br: StatusBranch)
    requires
        kinv(c, s),
        answer_status(c, s, s2, d, key, j0, br),
    ensures
        kinv(c, s2),
{
    match br {
        StatusBranch::Truthful => {
            let res = if s.done.contains((d, key)) { StatusRes::Done } else { StatusRes::NotDone };
            if s.done.contains((d, key)) {
                assert(with_net(s, Net::StatusAns(key, j0, res)).done.contains((d, key)));
            }
            lemma_kmem_net(c, s, s, Net::StatusAns(key, j0, res));
        },
        StatusBranch::Failed => {
            lemma_kmem_net(c, s, s, Net::StatusAns(key, j0, StatusRes::Failed));
        },
        StatusBranch::Nothing => {},
    }
}

pub proof fn lemma_k_claim_resend<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        kinv(c, s),
        claim_resend(c, s, s2, n, a),
    ensures
        kinv(c, s2),
{
    let pd = act(s, n, a).pend->0;
    let t = claim_target(c, pd.op);
    assert(pend_ok(a, act(s, n, a).pend));
    lemma_kmem_net(c, s, s, Net::ClaimReq(pd.ck, a, t.0, t.1));
}

/// Snapshot, Ship and Compact keep every log.
pub proof fn lemma_k_store_only<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        kinv(c, s),
        s2.store.dom() =~= s.store.dom(),
        forall|b: nat| #[trigger] s.store.contains_key(b) ==> s2.store[b].log == s.store[b].log,
        s2.nodes == s.nodes,
        s2.wire == s.wire,
        s2.net == s.net,
        s2.done == s.done,
    ensures
        kinv(c, s2),
{
    lemma_grows_logs(s, s2);
    lemma_kframe(c, s, s2);
}

pub proof fn lemma_k_crash<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        kinv(c, s),
        crash(c, s, s2, n),
    ensures
        kinv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_kframe_plain(c, s, s2);
}

pub proof fn lemma_k_restart<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        kinv(c, s),
        restart(c, s, s2, n, o),
    ensures
        kinv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_kframe_plain(c, s, s2);
}

pub proof fn lemma_k_lose_disk<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        kinv(c, s),
        lose_disk(c, s, s2, n),
    ensures
        kinv(c, s2),
{
    assert(s2.nodes.dom() =~= s.nodes.dom());
    assert(s2.nodes[n].acts.dom() =~= s.nodes[n].acts.dom());
    lemma_kframe_plain(c, s, s2);
}

// ---- kinv: one lemma per remaining step, and the step theorem

pub proof fn lemma_k_tick<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
        tick(c, s, s2),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_start_fire<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat, ap: bool)
    requires
        inv(c, s),
        kinv(c, s),
        start_fire(c, s, s2, n, a, j, ap),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    assert(pend_ok(a, x.pend));
    lemma_kstage(c, s, n, a, x, build(c, s, n, a, Key::Fire(j), None, Op::Fire(j, ap), None));
}

pub proof fn lemma_k_unload<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, t: Option<nat>)
    requires
        inv(c, s),
        kinv(c, s),
        unload(c, s, s2, n, a, t),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    lemma_k_act(c, s, n, a, ActSt { due: t, loaded: false, view: empty_view(c), ..x });
}

pub proof fn lemma_k_load<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        kinv(c, s),
        load_step(c, s, s2, n, a),
    ensures
        kinv(c, s2),
{
    let x = act(s, n, a);
    lemma_k_act(c, s, n, a, ActSt { view: g_load(s, n, a), loaded: true, ..x });
}

pub proof fn lemma_k_ack<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        kinv(c, s),
        ack(c, s, s2, n),
    ensures
        kinv(c, s2),
{
    lemma_kmem_net(c, s, s, Net::AdoptAck(n, s.nodes[n].adopted, holds_set(c, s.nodes[n])));
}

pub proof fn lemma_k_barrier_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, a: nat, w: nat, hs: Set<(nat, nat)>)
    requires
        inv(c, s),
        kinv(c, s),
        barrier_scan(c, s, s2, n, v, a, w, hs),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_lapse_scan<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat, m: nat)
    requires
        inv(c, s),
        kinv(c, s),
        lapse_scan(c, s, s2, n, v, m),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_barrier<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        kinv(c, s),
        barrier(c, s, s2, n, v),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_read_decide<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        kinv(c, s),
        read_decide(c, s, s2, n, a),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_read_answer<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, w: nat, l: nat)
    requires
        inv(c, s),
        kinv(c, s),
        read_answer(c, s, s2, n, a, w, l),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat)
    requires
        inv(c, s),
        kinv(c, s),
        renew(c, s, s2, n),
    ensures
        kinv(c, s2),
{
    let nd = s.nodes[n];
    let sv = s.lease_rec[n].1;
    let l = clock(s, n) + c.lease_len;
    lemma_kmem_net(c, s, with_node(s, n, NodeSt { renewing: Some((l, sv)), ..nd }), Net::RenewReq(n, l, sv));
}

pub proof fn lemma_k_store_renew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, l: int, w: nat, d: bool)
    requires
        inv(c, s),
        kinv(c, s),
        store_renew(c, s, s2, n, l, w, d),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_begin<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        kinv(c, s),
        begin(c, s, s2, n, a, q),
    ensures
        kinv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    lemma_kstage_kernel(c, s, s2, n, a, Op::Begin(q, e.tries + 1));
}

pub proof fn lemma_k_query<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        kinv(c, s),
        query(c, s, s2, n, a, q),
    ensures
        kinv(c, s2),
{
    let e = vfold(c, act(s, n, a).view).calls[q];
    lemma_kmem_net(c, s, s, Net::StatusReq(e.dest, e.key, e.tries));
}

pub proof fn lemma_k_query_timeout<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, q: nat)
    requires
        inv(c, s),
        kinv(c, s),
        query_timeout(c, s, s2, n, a, q),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_snapshot<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, j: nat)
    requires
        inv(c, s),
        kinv(c, s),
        snapshot(c, s, s2, n, a, j),
    ensures
        kinv(c, s2),
{
    lemma_k_store_only(c, s, s2);
}

pub proof fn lemma_k_ship<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        kinv(c, s),
        ship(c, s, s2, a, j),
    ensures
        kinv(c, s2),
{
    lemma_k_store_only(c, s, s2);
}

pub proof fn lemma_k_compact<A>(c: Consts<A>, s: State<A>, s2: State<A>, a: nat, j: nat)
    requires
        inv(c, s),
        kinv(c, s),
        compact(c, s, s2, a, j),
    ensures
        kinv(c, s2),
{
    lemma_k_store_only(c, s, s2);
}

pub proof fn lemma_k_drop<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append)
    requires
        inv(c, s),
        kinv(c, s),
        drop_msg(c, s, s2, w),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_drop_net<A>(c: Consts<A>, s: State<A>, s2: State<A>, x: Net)
    requires
        inv(c, s),
        kinv(c, s),
        drop_net(c, s, s2, x),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_skew<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, o: int)
    requires
        inv(c, s),
        kinv(c, s),
        skew(c, s, s2, n, o),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

pub proof fn lemma_k_deploy_other<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
        deploy_other(c, s, s2),
    ensures
        kinv(c, s2),
{
    lemma_kmem(c, s, s2);
}

/// kinv(s) and next(s, s2) imply kinv(s2), given inv(s).
pub proof fn theorem_kinv_step<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
        next(c, s, s2),
    ensures
        kinv(c, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::Request(n, a, k, op, who, br) => lemma_k_request(c, s, s2, n, a, k, op, who, br),
        Step::Flush(n, parts) => lemma_k_flush(c, s, s2, n, parts),
        Step::StoreReceive(w, d) => lemma_k_store_receive(c, s, s2, w, d),
        Step::Sync(n, a) => lemma_k_sync(c, s, s2, n, a),
        Step::Acquire(n, a) => lemma_k_acquire(c, s, s2, n, a),
        Step::AcquireAll(n, g) => lemma_k_acquire_all(c, s, s2, n, g),
        Step::Recover(n, a, f) => lemma_k_recover(c, s, s2, n, a, f),
        Step::Tick => lemma_k_tick(c, s, s2),
        Step::StartFire(n, a, j, ap) => lemma_k_start_fire(c, s, s2, n, a, j, ap),
        Step::Unload(n, a, t) => lemma_k_unload(c, s, s2, n, a, t),
        Step::Load(n, a) => lemma_k_load(c, s, s2, n, a),
        Step::Deliver(n, a, m) => lemma_k_deliver(c, s, s2, n, a, m),
        Step::Receive(n, a, m) => lemma_k_receive(c, s, s2, n, a, m),
        Step::ReceiveReply(n, a, m, ok) => lemma_k_receive_reply(c, s, s2, n, a, m, ok),
        Step::EndUnknown(n, a, m) => lemma_k_end_unknown(c, s, s2, n, a, m),
        Step::ClaimResend(n, a) => lemma_k_claim_resend(c, s, s2, n, a),
        Step::GrantClaim(n, h, ck, a, sl) => lemma_k_grant_claim(c, s, s2, n, h, ck, a, sl),
        Step::GotClaim(n, a, res) => lemma_k_got_claim(c, s, s2, n, a, res),
        Step::AskCheck(n, h, ck, a, sl) => lemma_k_ask_check(c, s, s2, n, h, ck, a, sl),
        Step::AnswerCheck(n, a, ck) => lemma_k_answer_check(c, s, s2, n, a, ck),
        Step::SettleClaim(n, h, ck, b) => lemma_k_settle_claim(c, s, s2, n, h, ck, b),
        Step::Adopt(n, v) => lemma_k_adopt(c, s, s2, n, v),
        Step::Ack(n) => lemma_k_ack(c, s, s2, n),
        Step::BarrierScan(n, v, a, w, hs) => lemma_k_barrier_scan(c, s, s2, n, v, a, w, hs),
        Step::LapseScan(n, v, m) => lemma_k_lapse_scan(c, s, s2, n, v, m),
        Step::Barrier(n, v) => lemma_k_barrier(c, s, s2, n, v),
        Step::ReadDecide(n, a) => lemma_k_read_decide(c, s, s2, n, a),
        Step::ReadAnswer(n, a, w, l) => lemma_k_read_answer(c, s, s2, n, a, w, l),
        Step::Renew(n) => lemma_k_renew(c, s, s2, n),
        Step::StoreRenew(n, l, w, d) => lemma_k_store_renew(c, s, s2, n, l, w, d),
        Step::Begin(n, a, q) => lemma_k_begin(c, s, s2, n, a, q),
        Step::SendCall(n, a, q, j) => lemma_k_send_call(c, s, s2, n, a, q, j),
        Step::Perform(d, key, j, br) => lemma_k_perform(c, s, s2, d, key, j, br),
        Step::EndCall(n, a, q, j, res) => lemma_k_end_call(c, s, s2, n, a, q, j, res),
        Step::Query(n, a, q) => lemma_k_query(c, s, s2, n, a, q),
        Step::AnswerStatus(d, key, j0, br) => lemma_k_answer_status(c, s, s2, d, key, j0, br),
        Step::GotStatus(n, a, q, res) => lemma_k_got_status(c, s, s2, n, a, q, res),
        Step::QueryTimeout(n, a, q) => lemma_k_query_timeout(c, s, s2, n, a, q),
        Step::Snapshot(n, a, j) => lemma_k_snapshot(c, s, s2, n, a, j),
        Step::Ship(a, j) => lemma_k_ship(c, s, s2, a, j),
        Step::Compact(a, j) => lemma_k_compact(c, s, s2, a, j),
        Step::Crash(n) => lemma_k_crash(c, s, s2, n),
        Step::Restart(n, o) => lemma_k_restart(c, s, s2, n, o),
        Step::LoseDisk(n) => lemma_k_lose_disk(c, s, s2, n),
        Step::Drop(w) => lemma_k_drop(c, s, s2, w),
        Step::DropNet(x) => lemma_k_drop_net(c, s, s2, x),
        Step::Skew(n, o) => lemma_k_skew(c, s, s2, n, o),
        Step::DeployOther => lemma_k_deploy_other(c, s, s2),
    }
}

pub proof fn theorem_kinv_init<A>(c: Consts<A>, s: State<A>)
    requires
        init(c, s),
    ensures
        kinv(c, s),
{
    assert forall|n: nat, q: Part| #![trigger s.nodes[n].outbox.contains(q)] s.nodes.contains_key(n) implies !s.nodes[n].outbox.contains(q) by {}
}

// =====================================================================================
// 5.2, the mechanism properties proved here, as stated (see the header for each one's reading)
// =====================================================================================

/// The id of the message a decision decides.
pub open spec fn decision_id(op: Op) -> Option<nat> {
    match op {
        Op::Apply(m) => Some(m.id),
        Op::Reject(m) => Some(m.id),
        _ => None,
    }
}

/// The id of the message an outcome journals.
pub open spec fn outcome_id(op: Op) -> Option<nat> {
    match op {
        Op::Outcome(m, _) => Some(m.id),
        _ => None,
    }
}

/// M-1 MessageOnce, with WINDOW none: each message has at most one decision (Apply or Reject) in
/// its receiver's log. Stated per message id and for every actor's log, which is stronger.
pub open spec fn m1<A>(c: Consts<A>, s: State<A>) -> bool {
    c.window is None ==> forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && decision_id(s.store[a].log[i].op) is Some && decision_id(
            s.store[a].log[i].op,
        ) == decision_id(s.store[a].log[j].op) ==> false
}

/// M-3 OutcomeTrue, as this file can prove it: an Outcome(m, applied) in a log means m's receiver's
/// log applies a message with m's id; Outcome(m, refused), that it rejects one.
pub open spec fn m3_ids<A>(s: State<A>) -> bool {
    forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].op is Outcome ==> {
            let m = s.store[a].log[j].op->Outcome_0;
            let res = s.store[a].log[j].op->Outcome_1;
            &&& (res is Applied ==> decided_in(s, m.to, m.id, true))
            &&& (res is Refused ==> decided_in(s, m.to, m.id, false))
        }
}

/// M-3 OutcomeTrue as the protocol states it: the receiver's log holds Apply(m) itself (or
/// Reject(m)). Not proved: false by finding F7 (kernel_full_witness.rs's id run).
pub open spec fn m3_exact<A>(s: State<A>) -> bool {
    forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].op is Outcome ==> {
            let m = s.store[a].log[j].op->Outcome_0;
            let res = s.store[a].log[j].op->Outcome_1;
            &&& (res is Applied ==> s.store.contains_key(m.to) && exists|p: int|
                0 <= p < s.store[m.to].log.len() && (#[trigger] s.store[m.to].log[p]).op == Op::Apply(m))
            &&& (res is Refused ==> s.store.contains_key(m.to) && exists|p: int|
                0 <= p < s.store[m.to].log.len() && (#[trigger] s.store[m.to].log[p]).op == Op::Reject(m))
        }
}

/// M-3's last clause, with WINDOW none: each message has at most one outcome in its sender's log
/// (stated per message id, for every log).
pub open spec fn m3_once<A>(c: Consts<A>, s: State<A>) -> bool {
    c.window is None ==> forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && outcome_id(s.store[a].log[i].op) is Some && outcome_id(
            s.store[a].log[i].op,
        ) == outcome_id(s.store[a].log[j].op) ==> false
}

/// M-4 MessageAfterConfirm: every Msg(m) in the wire, and every decision of m in any log, comes from
/// a commit in a log that stores m. (A commit stays in its log, so a Msg(m) once in the wire stays
/// covered after it is dropped.)
pub open spec fn m4<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& forall|m: Message| #[trigger] s.net.contains(Net::Msg(m)) ==> stored(c, s, m)
    &&& forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && (s.store[a].log[j].op is Apply || s.store[a].log[j].op is Reject)
            ==> stored(c, s, decided(s.store[a].log[j].op))
}

/// M-5 ControlPositionsForward: along each actor's log cp never decreases; every decision at an
/// actor of the app has cp >= m.cp.
pub open spec fn m5<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() ==> s.store[a].log[i].cp <= s.store[a].log[j].cp
    &&& forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && app_actor(c, a) && 0 <= j < s.store[a].log.len() && (s.store[a].log[j].op is Apply
            || s.store[a].log[j].op is Reject) ==> s.store[a].log[j].cp >= decided(s.store[a].log[j].op).cp
}

/// U-3 ClaimBeforeCommit, state part: every record that carries a claim ck in actor a's log carries
/// a's own claim id, and Claim(ck, a, s) is in a holder actor's log; no Abandon(ck) comes before
/// it in a's log. (theorem_u3_step states the order: the Claim was in the log before the record.)
pub open spec fn u3<A>(s: State<A>) -> bool {
    &&& forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].carries is Some ==> (s.store[a].log[j].carries->0).a
            == a && claim_in(s, s.store[a].log[j].carries->0)
    &&& forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && s.store[a].log[j].carries is Some ==> s.store[a].log[i].op
            != Op::Abandon(s.store[a].log[j].carries->0)
}

/// U-4 ReleaseOnlyRuledOut: for every Release(ck) in any log, Abandon(ck) is in the log of the
/// claiming actor ck.a (whose Claim record names it, U-3), and no record of that log carries ck.
pub open spec fn u4<A>(s: State<A>) -> bool {
    forall|h: nat, j: int|
        #![trigger s.store[h].log[j]]
        s.store.contains_key(h) && 0 <= j < s.store[h].log.len() && s.store[h].log[j].op is Release ==> {
            let ck = s.store[h].log[j].op->Release_0;
            &&& abandon_in(s, ck)
            &&& forall|i: int| 0 <= i < s.store[ck.a].log.len() ==> (#[trigger] s.store[ck.a].log[i]).carries != Some(ck)
        }
}

/// E-2 StoredKey, and E-1 CallAfterConfirm as far as a state can say it: every request
/// CallReq(d, key, j) in the wire is for a Call record, in some actor's log, that names d and stores
/// key, and that call's Begin of attempt j is in the same log. (A record stays in its log, so a
/// request once sent stays covered.)
pub open spec fn e2<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|d: nat, key: nat, j: nat| #[trigger] s.net.contains(Net::CallReq(d, key, j)) ==> call_sent(c, s, d, key, j)
}

/// No two calls of one record are in flight in a folded state.
pub open spec fn one_in_flight<A>(st: Folded<A>) -> bool {
    forall|q1: nat, q2: nat|
        #![trigger st.calls[q1], st.calls[q2]]
        q1 != q2 && st.calls.contains_key(q1) && st.calls.contains_key(q2) && st.calls[q1].x == st.calls[q2].x ==> !(in_flight(
            st.calls[q1],
        ) && in_flight(st.calls[q2]))
}

/// E-3 OneInFlightPerRecord: in no prefix of any actor's log are two calls of one record in flight.
pub open spec fn e3<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, k: int|
        #![trigger fold(c, s.store[a].log.subrange(0, k))]
        s.store.contains_key(a) && 0 <= k <= s.store[a].log.len() ==> one_in_flight(fold(c, s.store[a].log.subrange(0, k)))
}

/// E-5 CallOutcomeTrue: (a) a final outcome stays final: once call q is answered, failed or unknown
/// in a prefix of its actor's log, it is so, the same, in every longer prefix, and no later
/// record is an End or Settle of q, so each call has at most one final outcome; (b) answered comes
/// only from a destination's answer for its key: every End(q, j, answer) and Settle(q) names a call
/// whose stored key some destination has performed (only a performing CallAns, or a StatusAns(done)
/// that reads done, leads to one).
pub open spec fn e5<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& forall|a: nat, q: nat, i: int, k: int|
        #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], fold(c, s.store[a].log.subrange(0, k))]
        s.store.contains_key(a) && 0 <= i <= k <= s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
            && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) ==> fold(c, s.store[a].log.subrange(0, k)).calls.contains_key(q)
            && fold(c, s.store[a].log.subrange(0, k)).calls[q].st == fold(c, s.store[a].log.subrange(0, i)).calls[q].st
    &&& forall|a: nat, q: nat, i: int, j: int|
        #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i <= j < s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
            && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) ==> !(s.store[a].log[j].op is End && s.store[a].log[j].op->End_0 == q)
            && s.store[a].log[j].op != Op::Settle(q)
    &&& forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> match s.store[a].log[j].op {
            Op::End(q, _, res) => res == CallRes::Answer ==> call_done(c, s, a, q),
            Op::Settle(q) => call_done(c, s, a, q),
            _ => true,
        }
}

// ---- proofs

/// A decision's or an outcome's key names the message id.
pub proof fn lemma_dec_key(r: Rec)
    requires
        wf(r),
    ensures
        decision_id(r.op) is Some ==> r.key == Key::Kernel(Digest::Decision(decision_id(r.op)->0)),
        outcome_id(r.op) is Some ==> r.key == Key::Kernel(Digest::Outcome(outcome_id(r.op)->0)),
{
    match r.op {
        Op::Apply(m) => {},
        Op::Reject(m) => {},
        Op::Outcome(m, _) => {},
        _ => {},
    }
}

pub proof fn theorem_m1_m3_once<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        m1(c, s),
        m3_once(c, s),
{
    theorem_core(c, s);
    if c.window is None {
        assert forall|a: nat, i: int, j: int|
            #![trigger s.store[a].log[i], s.store[a].log[j]]
            s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && decision_id(s.store[a].log[i].op) is Some
                && decision_id(s.store[a].log[i].op) == decision_id(s.store[a].log[j].op) implies false by {
            assert(actor_ok(c, s.store[a]));
            assert(rec_ok(c, s.store[a], i));
            assert(rec_ok(c, s.store[a], j));
            lemma_dec_key(s.store[a].log[i]);
            lemma_dec_key(s.store[a].log[j]);
        }
        assert forall|a: nat, i: int, j: int|
            #![trigger s.store[a].log[i], s.store[a].log[j]]
            s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && outcome_id(s.store[a].log[i].op) is Some
                && outcome_id(s.store[a].log[i].op) == outcome_id(s.store[a].log[j].op) implies false by {
            assert(actor_ok(c, s.store[a]));
            assert(rec_ok(c, s.store[a], i));
            assert(rec_ok(c, s.store[a], j));
            lemma_dec_key(s.store[a].log[i]);
            lemma_dec_key(s.store[a].log[j]);
        }
    }
}

/// One record of a valid log has a cp at least the one before it (G-CP in valid).
#[verifier::spinoff_prover]
pub proof fn lemma_cp_step<A>(c: Consts<A>, l: Seq<Rec>, j: int)
    requires
        forall|x: int| 0 <= x < l.len() ==> valid(c, fold(c, l.subrange(0, x)), #[trigger] l[x]),
        0 < j < l.len(),
    ensures
        l[j - 1].cp <= l[j].cp,
{
    let pj = l.subrange(0, j);
    assert(valid(c, fold(c, pj), l[j]));
    assert(l[j].cp >= fold(c, pj).cp);
    lemma_fold_cp(c, pj);
    assert(pj.last() == l[j - 1]);
}

/// cp never decreases along a valid log.
pub proof fn lemma_cp_mono<A>(c: Consts<A>, l: Seq<Rec>, i: int, j: int)
    requires
        forall|x: int| 0 < x < l.len() ==> l[x - 1].cp <= (#[trigger] l[x]).cp,
        0 <= i < j < l.len(),
    ensures
        l[i].cp <= l[j].cp,
    decreases j - i,
{
    assert(l[j - 1].cp <= l[j].cp);
    if i < j - 1 {
        lemma_cp_mono(c, l, i, j - 1);
    }
}

/// carries Some implies the op needs a claim (kinv); then valid's claim part reads the abandoned set.
pub proof fn lemma_carrier_valid<A>(c: Consts<A>, s: State<A>, a: nat, j: int)
    requires
        inv(c, s),
        kinv(c, s),
        s.store.contains_key(a),
        0 <= j < s.store[a].log.len(),
        s.store[a].log[j].carries is Some,
    ensures
        needs_claim(s.store[a].log[j].op),
        !fold(c, s.store[a].log.subrange(0, j)).abandoned.contains(s.store[a].log[j].carries->0),
{
    let r = s.store[a].log[j];
    assert(kfacts(c, s, a, r));
    assert(actor_ok(c, s.store[a]));
    assert(rec_ok(c, s.store[a], j));
    match r.op {
        Op::Create(_, _) => {},
        Op::Spend(_, _) => {},
        _ => {},
    }
}

pub proof fn theorem_mech<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
    ensures
        m3_ids(s),
        m4(c, s),
        m5(c, s),
        u3(s),
        u4(s),
        e2(c, s),
{
    // M-3 (ids), M-4's decisions, M-5's decisions, U-3's first half: the record facts
    assert forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].op is Outcome implies {
            let m = s.store[a].log[j].op->Outcome_0;
            let res = s.store[a].log[j].op->Outcome_1;
            &&& (res is Applied ==> decided_in(s, m.to, m.id, true))
            &&& (res is Refused ==> decided_in(s, m.to, m.id, false))
        } by {
        assert(kfacts(c, s, a, s.store[a].log[j]));
    }
    assert forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && (s.store[a].log[j].op is Apply || s.store[a].log[j].op is Reject)
            implies stored(c, s, decided(s.store[a].log[j].op)) by {
        assert(kfacts(c, s, a, s.store[a].log[j]));
    }
    assert forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() implies s.store[a].log[i].cp <= s.store[a].log[j].cp by {
        assert(actor_ok(c, s.store[a]));
        lemma_actor_log_valid(c, s.store[a]);
        let l = s.store[a].log;
        assert forall|x: int| 0 < x < l.len() implies l[x - 1].cp <= (#[trigger] l[x]).cp by {
            lemma_cp_step(c, l, x);
        }
        lemma_cp_mono(c, l, i, j);
    }
    assert forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && app_actor(c, a) && 0 <= j < s.store[a].log.len() && (s.store[a].log[j].op is Apply
            || s.store[a].log[j].op is Reject) implies s.store[a].log[j].cp >= decided(s.store[a].log[j].op).cp by {
        assert(kfacts(c, s, a, s.store[a].log[j]));
    }
    assert forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].carries is Some implies (s.store[a].log[j].carries->0).a
        == a && claim_in(s, s.store[a].log[j].carries->0) by {
        assert(kfacts(c, s, a, s.store[a].log[j]));
    }
    // U-3's second half: valid's claim part, and an Abandon puts its claim in abandoned
    assert forall|a: nat, i: int, j: int|
        #![trigger s.store[a].log[i], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i < j < s.store[a].log.len() && s.store[a].log[j].carries is Some implies s.store[a].log[i].op
        != Op::Abandon(s.store[a].log[j].carries->0) by {
        lemma_carrier_valid(c, s, a, j);
        let pj = s.store[a].log.subrange(0, j);
        lemma_fold_carried(c, pj);
        assert(pj[i] == s.store[a].log[i]);
    }
    // U-4: the Release's record facts, then no carrier before (G-ABANDON) or after (U-3) the Abandon
    assert forall|h: nat, j: int|
        #![trigger s.store[h].log[j]]
        s.store.contains_key(h) && 0 <= j < s.store[h].log.len() && s.store[h].log[j].op is Release implies {
            let ck = s.store[h].log[j].op->Release_0;
            &&& abandon_in(s, ck)
            &&& forall|i: int| 0 <= i < s.store[ck.a].log.len() ==> (#[trigger] s.store[ck.a].log[i]).carries != Some(ck)
        } by {
        let ck = s.store[h].log[j].op->Release_0;
        assert(kfacts(c, s, h, s.store[h].log[j]));
        let la = s.store[ck.a].log;
        let p = choose|p: int| 0 <= p < la.len() && (#[trigger] la[p]).op == Op::Abandon(ck);
        assert forall|i: int| 0 <= i < la.len() implies (#[trigger] la[i]).carries != Some(ck) by {
            if la[i].carries == Some(ck) {
                if i < p {
                    assert(actor_ok(c, s.store[ck.a]));
                    assert(rec_ok(c, s.store[ck.a], p));
                    let pp = la.subrange(0, p);
                    lemma_fold_carried(c, pp);
                    assert(pp[i] == la[i]);
                } else if i > p {
                    lemma_carrier_valid(c, s, ck.a, i);
                    let pi = la.subrange(0, i);
                    lemma_fold_carried(c, pi);
                    assert(pi[p] == la[p]);
                } else {
                    assert(kfacts(c, s, ck.a, la[i]));
                }
            }
        }
    }
    // M-4's wire half and E-2: the wire facts
    assert forall|m: Message| #[trigger] s.net.contains(Net::Msg(m)) implies stored(c, s, m) by {
        assert(knet(c, s, Net::Msg(m)));
    }
    assert forall|d: nat, key: nat, j: nat| #[trigger] s.net.contains(Net::CallReq(d, key, j)) implies call_sent(c, s, d, key, j) by {
        assert(knet(c, s, Net::CallReq(d, key, j)));
    }
}

// ---- E-3 and E-5 along one valid log

pub open spec fn all_valid<A>(c: Consts<A>, l: Seq<Rec>) -> bool {
    forall|x: int| 0 <= x < l.len() ==> valid(c, fold(c, l.subrange(0, x)), #[trigger] l[x])
}

/// One valid record keeps at most one call of each record in flight (G-ONE in valid).
#[verifier::spinoff_prover]
pub proof fn lemma_e3_step<A>(c: Consts<A>, l: Seq<Rec>)
    requires
        l.len() > 0,
        valid(c, fold(c, l.drop_last()), l.last()),
        one_in_flight(fold(c, l.drop_last())),
    ensures
        one_in_flight(fold(c, l)),
{
    let l0 = l.drop_last();
    let i = (l.len() - 1) as nat;
    let r = l.last();
    let f0 = fold(c, l0);
    let f = fold(c, l);
    assert(f == apply(c, f0, i, r));
    assert(f.calls == calls_step(c, f0, i, r));
    lemma_fold_calls(c, l0);
    assert forall|q1: nat, q2: nat|
        #![trigger f.calls[q1], f.calls[q2]]
        q1 != q2 && f.calls.contains_key(q1) && f.calls.contains_key(q2) && f.calls[q1].x == f.calls[q2].x implies !(in_flight(
        f.calls[q1],
    ) && in_flight(f.calls[q2])) by {
        match r.op {
            Op::Call(x, d) => {
                if q1 != i && q2 != i {
                    assert(f0.calls.contains_key(q1) && f0.calls.contains_key(q2));
                    assert(f0.calls[q1] == f.calls[q1] && f0.calls[q2] == f.calls[q2]);
                }
            },
            Op::Begin(q, j) => {
                assert(one_ok(f0, q));
                assert(f0.calls.contains_key(q1) && f0.calls.contains_key(q2));
                if q1 == q {
                    assert(f0.calls[q2] == f.calls[q2]);
                } else if q2 == q {
                    assert(f0.calls[q1] == f.calls[q1]);
                } else {
                    assert(f0.calls[q1] == f.calls[q1] && f0.calls[q2] == f.calls[q2]);
                }
            },
            Op::End(q, j, res) => {
                assert(f0.calls.contains_key(q1) && f0.calls.contains_key(q2));
                assert(f0.calls[q1].x == f.calls[q1].x && f0.calls[q2].x == f.calls[q2].x);
                if q1 == q {
                    assert(in_flight(f0.calls[q1]));
                    assert(f0.calls[q2] == f.calls[q2]);
                } else if q2 == q {
                    assert(in_flight(f0.calls[q2]));
                    assert(f0.calls[q1] == f.calls[q1]);
                } else {
                    assert(f0.calls[q1] == f.calls[q1] && f0.calls[q2] == f.calls[q2]);
                }
            },
            Op::Settle(q) => {
                assert(f0.calls.contains_key(q1) && f0.calls.contains_key(q2));
                if q1 != q && q2 != q {
                    assert(f0.calls[q1] == f.calls[q1] && f0.calls[q2] == f.calls[q2]);
                }
            },
            _ => {
                assert(f.calls == f0.calls);
            },
        }
    }
}

pub proof fn lemma_e3_prefix<A>(c: Consts<A>, l: Seq<Rec>, k: int)
    requires
        all_valid(c, l),
        0 <= k <= l.len(),
    ensures
        one_in_flight(fold(c, l.subrange(0, k))),
    decreases k,
{
    if k > 0 {
        lemma_e3_prefix(c, l, k - 1);
        let lk = l.subrange(0, k);
        assert(lk.drop_last() =~= l.subrange(0, k - 1));
        assert(lk.last() == l[k - 1]);
        assert(valid(c, fold(c, l.subrange(0, k - 1)), l[k - 1]));
        lemma_e3_step(c, lk);
    } else {
        assert(l.subrange(0, 0) =~= Seq::<Rec>::empty());
        assert(fold(c, l.subrange(0, 0)).calls == Map::<nat, CallE>::empty());
    }
}

/// One valid record keeps an ended call ended, in the same state, and is no End or Settle of it.
#[verifier::spinoff_prover]
pub proof fn lemma_e5_step<A>(c: Consts<A>, l: Seq<Rec>, q: nat)
    requires
        l.len() > 0,
        valid(c, fold(c, l.drop_last()), l.last()),
        fold(c, l.drop_last()).calls.contains_key(q),
        ended(fold(c, l.drop_last()).calls[q].st),
    ensures
        fold(c, l).calls.contains_key(q),
        fold(c, l).calls[q].st == fold(c, l.drop_last()).calls[q].st,
        !(l.last().op is End && l.last().op->End_0 == q),
        l.last().op != Op::Settle(q),
{
    let l0 = l.drop_last();
    let i = (l.len() - 1) as nat;
    let r = l.last();
    let f0 = fold(c, l0);
    let f = fold(c, l);
    assert(f == apply(c, f0, i, r));
    lemma_fold_calls(c, l0);
    assert(q < i);
    match r.op {
        Op::Begin(q2, j) => {
            if q2 == q {
                assert(f0.calls[q].st is Idle);
            }
        },
        Op::End(q2, j, _) => {
            if q2 == q {
                assert(f0.calls[q].st == CallSt::Started(j));
            }
        },
        Op::Settle(q2) => {
            if q2 == q {
                assert(f0.calls[q].st is Idle);
            }
        },
        _ => {},
    }
}

pub proof fn lemma_e5_stays<A>(c: Consts<A>, l: Seq<Rec>, q: nat, i: int, k: int)
    requires
        all_valid(c, l),
        0 <= i <= k <= l.len(),
        fold(c, l.subrange(0, i)).calls.contains_key(q),
        ended(fold(c, l.subrange(0, i)).calls[q].st),
    ensures
        fold(c, l.subrange(0, k)).calls.contains_key(q),
        fold(c, l.subrange(0, k)).calls[q].st == fold(c, l.subrange(0, i)).calls[q].st,
    decreases k - i,
{
    if k > i {
        lemma_e5_stays(c, l, q, i, k - 1);
        let lk = l.subrange(0, k);
        assert(lk.drop_last() =~= l.subrange(0, k - 1));
        assert(lk.last() == l[k - 1]);
        assert(valid(c, fold(c, l.subrange(0, k - 1)), l[k - 1]));
        lemma_e5_step(c, lk, q);
    }
}

pub proof fn lemma_e5_no_more<A>(c: Consts<A>, l: Seq<Rec>, q: nat, i: int, j: int)
    requires
        all_valid(c, l),
        0 <= i <= j < l.len(),
        fold(c, l.subrange(0, i)).calls.contains_key(q),
        ended(fold(c, l.subrange(0, i)).calls[q].st),
    ensures
        !(l[j].op is End && l[j].op->End_0 == q),
        l[j].op != Op::Settle(q),
{
    lemma_e5_stays(c, l, q, i, j);
    let lj = l.subrange(0, j + 1);
    assert(lj.drop_last() =~= l.subrange(0, j));
    assert(lj.last() == l[j]);
    assert(valid(c, fold(c, l.subrange(0, j)), l[j]));
    lemma_e5_step(c, lj, q);
}

pub proof fn lemma_all_valid<A>(c: Consts<A>, s: State<A>, a: nat)
    requires
        inv(c, s),
        s.store.contains_key(a),
    ensures
        all_valid(c, s.store[a].log),
{
    assert(actor_ok(c, s.store[a]));
    lemma_actor_log_valid(c, s.store[a]);
}

#[verifier::spinoff_prover]
pub proof fn lemma_e3_all<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        e3(c, s),
{
    assert forall|a: nat, k: int|
        #![trigger fold(c, s.store[a].log.subrange(0, k))]
        s.store.contains_key(a) && 0 <= k <= s.store[a].log.len() implies one_in_flight(fold(c, s.store[a].log.subrange(0, k))) by {
        lemma_all_valid(c, s, a);
        lemma_e3_prefix(c, s.store[a].log, k);
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_e5_all_stays<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        forall|a: nat, q: nat, i: int, k: int|
            #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], fold(c, s.store[a].log.subrange(0, k))]
            s.store.contains_key(a) && 0 <= i <= k <= s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
                && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) ==> fold(c, s.store[a].log.subrange(0, k)).calls.contains_key(q)
                && fold(c, s.store[a].log.subrange(0, k)).calls[q].st == fold(c, s.store[a].log.subrange(0, i)).calls[q].st,
{
    assert forall|a: nat, q: nat, i: int, k: int|
        #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], fold(c, s.store[a].log.subrange(0, k))]
        s.store.contains_key(a) && 0 <= i <= k <= s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
            && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) implies fold(c, s.store[a].log.subrange(0, k)).calls.contains_key(
        q,
    ) && fold(c, s.store[a].log.subrange(0, k)).calls[q].st == fold(c, s.store[a].log.subrange(0, i)).calls[q].st by {
        lemma_all_valid(c, s, a);
        lemma_e5_stays(c, s.store[a].log, q, i, k);
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_e5_all_no_more<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
    ensures
        forall|a: nat, q: nat, i: int, j: int|
            #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], s.store[a].log[j]]
            s.store.contains_key(a) && 0 <= i <= j < s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
                && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) ==> !(s.store[a].log[j].op is End && s.store[a].log[j].op->End_0
                == q) && s.store[a].log[j].op != Op::Settle(q),
{
    assert forall|a: nat, q: nat, i: int, j: int|
        #![trigger fold(c, s.store[a].log.subrange(0, i)).calls[q], s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= i <= j < s.store[a].log.len() && fold(c, s.store[a].log.subrange(0, i)).calls.contains_key(q)
            && ended(fold(c, s.store[a].log.subrange(0, i)).calls[q].st) implies !(s.store[a].log[j].op is End
        && s.store[a].log[j].op->End_0 == q) && s.store[a].log[j].op != Op::Settle(q) by {
        lemma_all_valid(c, s, a);
        lemma_e5_no_more(c, s.store[a].log, q, i, j);
    }
}

#[verifier::spinoff_prover]
pub proof fn lemma_e5_all_answered<A>(c: Consts<A>, s: State<A>)
    requires
        kinv(c, s),
    ensures
        forall|a: nat, j: int|
            #![trigger s.store[a].log[j]]
            s.store.contains_key(a) && 0 <= j < s.store[a].log.len() ==> match s.store[a].log[j].op {
                Op::End(q, _, res) => res == CallRes::Answer ==> call_done(c, s, a, q),
                Op::Settle(q) => call_done(c, s, a, q),
                _ => true,
            },
{
    assert forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() implies match s.store[a].log[j].op {
            Op::End(q, _, res) => res == CallRes::Answer ==> call_done(c, s, a, q),
            Op::Settle(q) => call_done(c, s, a, q),
            _ => true,
        } by {
        assert(kfacts(c, s, a, s.store[a].log[j]));
    }
}

pub proof fn theorem_e3_e5<A>(c: Consts<A>, s: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
    ensures
        e3(c, s),
        e5(c, s),
{
    lemma_e3_all(c, s);
    lemma_e5_all_stays(c, s);
    lemma_e5_all_no_more(c, s);
    lemma_e5_all_answered(c, s);
}

// ---- U-3's order and S-2(d)'s first clause, as step properties

/// U-3 ClaimBeforeCommit, the order: every record a step puts in actor a's log that carries a claim
/// ck carries a's own claim id, and Claim(ck, a, s) was already in a holder actor's log in the
/// state before (so its putSeq is greater than the Claim's).
pub open spec fn u3_step<A>(s: State<A>, s2: State<A>) -> bool {
    forall|a: nat, j: int|
        #![trigger s2.store[a].log[j]]
        s.store.contains_key(a) && s.store[a].log.len() <= j < s2.store[a].log.len() && s2.store[a].log[j].carries is Some
            ==> (s2.store[a].log[j].carries->0).a == a && claim_in(s, s2.store[a].log[j].carries->0)
}

/// S-2(d) FirstReceipt, its first clause: every ClaimAns(ck, taken(a2)) is sent, for a ClaimReq of ck
/// on slot sl to holder actor h in the wire, while h's log holds a claim or binding for a2 on sl.
pub open spec fn s2d_step<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    forall|ck: Ck, a2: nat|
        #[trigger] s2.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) && !s.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2)))
            ==> exists|a: nat, h: nat, sl: nat|
            #[trigger] s.net.contains(Net::ClaimReq(ck, a, h, sl)) && s.store.contains_key(h) && fold(c, s.store[h].log).hold.contains_key(
                sl,
            ) && hold_actor(fold(c, s.store[h].log).hold[sl]) == a2
}

/// A step that keeps every log keeps u3_step vacuously.
pub proof fn lemma_u3_same_logs<A>(s: State<A>, s2: State<A>)
    requires
        forall|a: nat| #[trigger] s.store.contains_key(a) ==> s2.store[a].log == s.store[a].log,
    ensures
        u3_step(s, s2),
{
}

pub proof fn theorem_u3_step<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        kinv(c, s),
        next(c, s, s2),
    ensures
        u3_step(s, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::StoreReceive(w, d) => {
            if accepts(c, s, w) {
                lemma_sr_store(c, s, w, d);
                assert forall|a: nat, j: int|
                    #![trigger s2.store[a].log[j]]
                    s.store.contains_key(a) && s.store[a].log.len() <= j < s2.store[a].log.len() && s2.store[a].log[j].carries
                        is Some implies (s2.store[a].log[j].carries->0).a == a && claim_in(s, s2.store[a].log[j].carries->0) by {
                    assert(w.parts.contains_key(a));
                    assert(s2.store[a].log[j] == w.parts[a].r);
                    assert(kfacts(c, s, a, w.parts[a].r));
                }
            }
        },
        Step::Acquire(n, a) => {},
        Step::AcquireAll(n, g) => {},
        Step::Snapshot(n, a, j) => {},
        Step::Ship(a, j) => {},
        Step::Compact(a, j) => {},
        _ => {
            if in_41(step) {
                lemma_keeps_store_41(c, s, s2, step);
            } else if in_43_44(step) {
                lemma_keeps_store_43_44(c, s, s2, step);
            } else if in_45(step) {
                lemma_keeps_store_45(c, s, s2, step);
            } else if in_46(step) {
                lemma_keeps_store_46(c, s, s2, step);
            } else {
                lemma_keeps_store_48(c, s, s2, step);
            }
        },
    }
}

/// GrantClaim's taken answer: after G-FRESH the view is the whole log.
pub proof fn lemma_s2d_grant<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        grant_claim(c, s, s2, n, h, ck, a, sl),
    ensures
        s2d_step(c, s, s2),
{
    let x = act(s, n, h);
    let st = vfold(c, x.view);
    let kc = Key::Claim(ck);
    if !st.seen.contains_key(kc) && st.hold.contains_key(sl) && !(st.hold[sl] is Claimed && st.hold[sl]->Claimed_1 == a) {
        assert(node_ok_of(c, s, n, s.nodes[n]));
        assert(act_ok_of(c, s, n, h, x, s.nodes[n].up));
        lemma_view(c, x.view, s.store[h].log);
        assert(s.store[h].log.subrange(0, vlen(x.view) as int) =~= s.store[h].log);
        assert(s.net.contains(Net::ClaimReq(ck, a, h, sl)));
    } else if st.seen.contains_key(kc) {
    } else if !st.hold.contains_key(sl) {
    } else {
    }
}

/// No step but GrantClaim adds a ClaimAns(_, taken(_)).
pub open spec fn no_new_taken<A>(s: State<A>, s2: State<A>) -> bool {
    forall|ck: Ck, a2: nat| #[trigger] s2.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) ==> s.net.contains(
        Net::ClaimAns(ck, ClaimRes::Taken(a2)),
    )
}

pub proof fn lemma_s2d_sr<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        store_receive(c, s, s2, w, d),
    ensures
        no_new_taken(s, s2),
{
    if accepts(c, s, w) {
        assert forall|ck: Ck, a2: nat| #[trigger] s2.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) implies s.net.contains(
            Net::ClaimAns(ck, ClaimRes::Taken(a2)),
        ) by {
            if !s.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) {
                let x = Net::ClaimAns(ck, ClaimRes::Taken(a2));
                assert(sr_net(s, w, d).contains(x));
                let b = choose|b: nat| #![auto] w.parts.dom().filter(|b: nat| sr_net_of(s, w, d, b)).contains(b) && x == reply_net(
                    w.parts[b].r,
                )->0;
                assert(sr_net_of(s, w, d, b));
            }
        }
    }
}

pub proof fn lemma_s2d_sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        sync(c, s, s2, n, a),
    ensures
        no_new_taken(s, s2),
{
    let x = act(s, n, a);
    if x.inflight is Some {
        let pr = x.inflight->0;
        assert forall|ck: Ck, a2: nat| #[trigger] s2.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) implies s.net.contains(
            Net::ClaimAns(ck, ClaimRes::Taken(a2)),
        ) by {
            match pr.1.op {
                Op::Claim(_, _, _) => {},
                _ => {},
            }
        }
    }
}

pub proof fn lemma_s2d_41<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_41(step),
        !(step is Sync),
    ensures
        no_new_taken(s, s2),
{
    match step {
        Step::Request(n, a, k, op, who, br) => {},
        Step::Flush(n, parts) => {},
        Step::Recover(n, a, f) => {},
        Step::Tick => {},
        Step::StartFire(n, a, j, ap) => {},
        Step::Unload(n, a, t) => {},
        Step::Load(n, a) => {},
        _ => {},
    }
}

pub proof fn lemma_s2d_43_44<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_43_44(step),
        !(step is GrantClaim),
    ensures
        no_new_taken(s, s2),
{
    match step {
        Step::Deliver(n, a, m) => {},
        Step::Receive(n, a, m) => {},
        Step::ReceiveReply(n, a, m, ok) => {},
        Step::EndUnknown(n, a, m) => {},
        Step::ClaimResend(n, a) => {},
        Step::GotClaim(n, a, res) => {},
        Step::AskCheck(n, h, ck, a, sl) => {},
        Step::AnswerCheck(n, a, ck) => {},
        Step::SettleClaim(n, h, ck, b) => {},
        _ => {},
    }
}

pub proof fn lemma_s2d_45<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_45(step),
    ensures
        no_new_taken(s, s2),
{
    match step {
        Step::Adopt(n, v) => {},
        Step::Ack(n) => {},
        Step::BarrierScan(n, v, a, w, hs) => {},
        Step::LapseScan(n, v, m) => {},
        Step::Barrier(n, v) => {},
        Step::ReadDecide(n, a) => {},
        Step::ReadAnswer(n, a, w, l) => {},
        Step::Renew(n) => {},
        Step::StoreRenew(n, l, w, d) => {},
        _ => {},
    }
}

pub proof fn lemma_s2d_46<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_46(step),
    ensures
        no_new_taken(s, s2),
{
    match step {
        Step::Begin(n, a, q) => {},
        Step::SendCall(n, a, q, j) => {},
        Step::Perform(d, key, j, br) => {},
        Step::EndCall(n, a, q, j, res) => {},
        Step::Query(n, a, q) => {},
        Step::AnswerStatus(d, key, j0, br) => {},
        Step::GotStatus(n, a, q, res) => {},
        Step::QueryTimeout(n, a, q) => {},
        _ => {},
    }
}

pub proof fn lemma_s2d_48<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        !in_41(step),
        !in_43_44(step),
        !in_45(step),
        !in_46(step),
        !(step is StoreReceive),
    ensures
        no_new_taken(s, s2),
{
    match step {
        Step::Acquire(n, a) => {},
        Step::AcquireAll(n, g) => {},
        Step::Snapshot(n, a, j) => {},
        Step::Ship(a, j) => {},
        Step::Compact(a, j) => {},
        Step::Crash(n) => {},
        Step::Restart(n, o) => {},
        Step::LoseDisk(n) => {},
        Step::Drop(w) => {},
        Step::DropNet(x) => {},
        Step::Skew(n, o) => {},
        Step::DeployOther => {},
        _ => {},
    }
}

pub proof fn theorem_s2d_step<A>(c: Consts<A>, s: State<A>, s2: State<A>)
    requires
        inv(c, s),
        next(c, s, s2),
    ensures
        s2d_step(c, s, s2),
{
    let step = choose|step: Step| next_step(c, s, s2, step);
    match step {
        Step::GrantClaim(n, h, ck, a, sl) => lemma_s2d_grant(c, s, s2, n, h, ck, a, sl),
        Step::StoreReceive(w, d) => lemma_s2d_sr(c, s, s2, w, d),
        Step::Sync(n, a) => lemma_s2d_sync(c, s, s2, n, a),
        _ => {
            if in_41(step) {
                lemma_s2d_41(c, s, s2, step);
            } else if in_43_44(step) {
                lemma_s2d_43_44(c, s, s2, step);
            } else if in_45(step) {
                lemma_s2d_45(c, s, s2, step);
            } else if in_46(step) {
                lemma_s2d_46(c, s, s2, step);
            } else {
                lemma_s2d_48(c, s, s2, step);
            }
        },
    }
}

// ---- every state of every run, and every step of it

pub proof fn lemma_run_minv<A>(c: Consts<A>, run: Seq<State<A>>, i: int)
    requires
        is_run(c, run),
        0 <= i < run.len(),
    ensures
        inv(c, run[i]),
        binv(c, run[i]),
        kinv(c, run[i]),
    decreases i,
{
    lemma_run_inv(c, run, i);
    if i == 0 {
        theorem_binv_init(c, run[0]);
        theorem_kinv_init(c, run[0]);
    } else {
        lemma_run_minv(c, run, i - 1);
        assert(next(c, run[i - 1], run[(i - 1) + 1]));
        theorem_binv_step(c, run[i - 1], run[i]);
        theorem_kinv_step(c, run[i - 1], run[i]);
    }
}

/// Every state of every run, of any length, for every value of the constants, meets BR-1 (both
/// halves), M-1 (with WINDOW none), M-3 (for message ids, and at most one outcome with WINDOW none),
/// M-4, M-5, U-3, U-4, E-2 (and E-1's state part), E-3 and E-5; and every step of it meets U-3's
/// order and S-2(d)'s first clause.
pub proof fn theorem_runs_mech<A>(c: Consts<A>, run: Seq<State<A>>)
    requires
        is_run(c, run),
    ensures
        forall|i: int| 0 <= i < run.len() ==> br1_moves(c, #[trigger] run[i]) && br1_refusals(c, run[i]),
        forall|i: int| 0 <= i < run.len() ==> m1(c, #[trigger] run[i]) && m3_ids(run[i]) && m3_once(c, run[i]) && m4(c, run[i]) && m5(
            c,
            run[i],
        ),
        forall|i: int| 0 <= i < run.len() ==> u3(#[trigger] run[i]) && u4(run[i]),
        forall|i: int| 0 <= i < run.len() ==> e2(c, #[trigger] run[i]) && e3(c, run[i]) && e5(c, run[i]),
        forall|i: int| 0 <= i < run.len() - 1 ==> u3_step(#[trigger] run[i], run[i + 1]) && s2d_step(c, run[i], run[i + 1]),
{
    assert forall|i: int| 0 <= i < run.len() implies br1_moves(c, #[trigger] run[i]) && br1_refusals(c, run[i]) && m1(c, run[i])
        && m3_ids(run[i]) && m3_once(c, run[i]) && m4(c, run[i]) && m5(c, run[i]) && u3(run[i]) && u4(run[i]) && e2(c, run[i])
        && e3(c, run[i]) && e5(c, run[i]) by {
        lemma_run_minv(c, run, i);
        theorem_br1(c, run[i]);
        theorem_m1_m3_once(c, run[i]);
        theorem_mech(c, run[i]);
        theorem_e3_e5(c, run[i]);
    }
    assert forall|i: int| 0 <= i < run.len() - 1 implies u3_step(#[trigger] run[i], run[i + 1]) && s2d_step(c, run[i], run[i + 1]) by {
        lemma_run_minv(c, run, i);
        assert(next(c, run[i], run[i + 1]));
        theorem_u3_step(c, run[i], run[i + 1]);
        theorem_s2d_step(c, run[i], run[i + 1]);
    }
}

// =====================================================================================
// The repair of F9 and F11 (protocol 3.2, 3.8, 4.5, 4.7, R-12, R-19; section 9, "1 November,
// after review"): BR-0 as restated, and BR-1 with protocol 3.8's answeredSeq, both halves. The
// statements, then cinv, the invariant that carries them, proved inductive with inv as a
// hypothesis (theorem_cinv_init, theorem_cinv_step), and the theorem for every run. No fact of
// cinv reads a clock.
// =====================================================================================

/// Position p of the control actor's log holds the record of change v: a Change record, with v
/// changes up to and including it.
pub open spec fn names_change<A>(c: Consts<A>, s: State<A>, p: nat, v: nat) -> bool {
    &&& s.store.contains_key(c.ctl)
    &&& p < s.store[c.ctl].log.len()
    &&& s.store[c.ctl].log[p as int].op == Op::Change
    &&& fold(c, s.store[c.ctl].log.subrange(0, (p + 1) as int)).ver == v
}

/// BR-0 ChangeAnsweredByBarrier, as restated (5.2): every Receipt naming the record of change v
/// is given by a Barrier step that also answers ChangeAnswered(v): the two answers carry one seq.
/// Read over one step s -> s2 taken by `step`: every Receipt naming change v's record that s2's
/// answers hold and s's do not is given by this step, which is Barrier(n, v) for some n, and the
/// same step answers ChangeAnswered(v) with s's log lengths (the model's stand-in for the step's
/// seq: a position filled after the step is at least its actor's length in s). The answers are a
/// set, so a step that gives again an answer already given is not seen here; every Receipt in the
/// answers was given first by such a step (br0, below, and theorem_runs_f9fix).
pub open spec fn br0_step<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step) -> bool {
    forall|k: Key, f: Fp, p: nat, v: nat|
        #![trigger s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)), names_change(c, s2, p, v)]
        s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)) && !s.answers.contains(Answer::Receipt(c.ctl, k, f, p))
            && names_change(c, s2, p, v) ==> step is Barrier && step->Barrier_1 == v && s2.answers.contains(
            Answer::ChangeAnswered(v, log_lens(s)),
        )
}

/// BR-0's state form: every Receipt naming the record of change v (the Change record at position
/// p of the control actor's log, whose change number is v) has a ChangeAnswered(v) answer beside
/// it. This is the form F9's change run broke in kernel_full_proof.rs (br0 false there at state
/// 83); here it holds on every state of every run (theorem_runs_f9fix). With it, 3.8's
/// answeredSeq and 4.5's name the same changes (lemma_named_sub).
pub open spec fn br0<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|k: Key, f: Fp, p: nat|
        #[trigger] s.answers.contains(Answer::Receipt(c.ctl, k, f, p)) && s.store.contains_key(c.ctl) && p < s.store[c.ctl].log.len()
            && s.store[c.ctl].log[p as int].op == Op::Change ==> exists|lens: Map<nat, nat>|
            #[trigger] s.answers.contains(Answer::ChangeAnswered(fold(c, s.store[c.ctl].log.subrange(0, (p + 1) as int)).ver, lens))
}

/// Some answer in s names change v's record, so by protocol 3.8 answeredSeq[v] is set: a
/// ChangeAnswered(v) answer, or a Receipt naming the Change record at a position p of the control
/// actor's log whose change number (the number of changes up to and including p) is v.
pub open spec fn change_named<A>(c: Consts<A>, s: State<A>, v: nat) -> bool {
    named_set(c, s).contains(v)
}

/// BR-1 BarrierMoves, the moves half, with protocol 3.8's answeredSeq, read on a run. The
/// model's answers carry no seq, so seq is read off the run: the step that makes run[i] has seq i.
/// Once run[i] names change v, answeredSeq[v] <= i; a position j of a's log that run[i] does not
/// hold yet (j at least its length there) is filled by a later step, so putSeq[a][j] >
/// answeredSeq[v], and its record must have cp >= v. (Logs only grow along a run, so for the
/// first such i this is exactly 3.8's statement, and for later i it follows from it.) Proved for
/// every run (theorem_runs_f9fix).
pub open spec fn br1_seq_moves<A>(c: Consts<A>, run: Seq<State<A>>) -> bool {
    forall|i: int, t: int, v: nat, a: nat, j: int|
        #![trigger change_named(c, run[i], v), run[t].store[a].log[j]]
        0 <= i <= t < run.len() && change_named(c, run[i], v) && app_actor(c, a) && run[i].store.contains_key(a)
            && run[t].store.contains_key(a) && run[i].store[a].log.len() <= j < run[t].store[a].log.len() ==> run[t].store[a].log[j].cp
            >= v
}

/// BR-1, the refusals half, with protocol 3.8's answeredSeq: every Refused(a, _, _, _, _, w) at an
/// actor of the app given after some answer named change v's record (v in the set its ghost
/// answer records, named_set at the step that gave it) has w >= v. Proved (theorem_br1_seq).
pub open spec fn br1_seq_refusals<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>, v: nat|
        #![trigger s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)), nm.contains(v)]
        s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) && app_actor(c, a) && nm.contains(v) ==> w >= v
}

/// Every refusal's set of changes named by 3.8 is within its set answered by Barrier.
pub open spec fn refusals_named_ok<A>(s: State<A>) -> bool {
    forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>|
        #[trigger] s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) ==> nm.subset_of(done)
}

/// The invariant that carries BR-0 and BR-1 with 3.8's answeredSeq (read together with inv).
pub open spec fn cinv<A>(c: Consts<A>, s: State<A>) -> bool {
    &&& br0(c, s)
    &&& refusals_named_ok(s)
}

/// A refusal a step adds records s's sets: the changes answered by Barrier, and those 3.8 names.
pub open spec fn new_refusals_ok<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>|
        #[trigger] s2.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) && !s.answers.contains(
            Answer::Refused(a, k, f, p, t, w, done, nm),
        ) ==> done == answered_set(s) && nm == named_set(c, s)
}

/// What a step does to the answers: they only grow, a new Receipt naming a change's record comes
/// only from Barrier for that change, with its ChangeAnswered, and a new refusal records s's sets.
pub open spec fn new_ans_ok<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step) -> bool {
    &&& s.answers.subset_of(s2.answers)
    &&& br0_step(c, s, s2, step)
    &&& new_refusals_ok(c, s, s2)
}

// ---- 3.8's set of answered changes is 4.5's

/// With BR-0's state form, every change some answer names has a ChangeAnswered answer.
pub proof fn lemma_named_sub<A>(c: Consts<A>, s: State<A>)
    requires
        br0(c, s),
    ensures
        named_set(c, s).subset_of(answered_set(s)),
{
    let fa = s.answers.filter(|x: Answer| x is ChangeAnswered);
    let fr = s.answers.filter(|x: Answer| change_receipt(c, s, x));
    assert forall|v: nat| #[trigger] named_set(c, s).contains(v) implies answered_set(s).contains(v) by {
        if !answered_set(s).contains(v) {
            assert(fr.map(|x: Answer| receipt_change_no(c, s, x)).contains(v));
            let x = choose|x: Answer| #[trigger] fr.contains(x) && receipt_change_no(c, s, x) == v;
            assert(change_receipt(c, s, x));
            let k = x->Receipt_1;
            let f = x->Receipt_2;
            let p = x->Receipt_3;
            assert(x == Answer::Receipt(c.ctl, k, f, p));
            assert(s.answers.contains(Answer::Receipt(c.ctl, k, f, p)));
            let lens = choose|lens: Map<nat, nat>|
                #[trigger] s.answers.contains(Answer::ChangeAnswered(fold(c, s.store[c.ctl].log.subrange(0, (p + 1) as int)).ver, lens));
            let y = Answer::ChangeAnswered(v, lens);
            assert(s.answers.contains(y));
            assert(fa.contains(y));
            assert(fa.map(|x: Answer| x->ChangeAnswered_0).contains(v));
        }
    }
}

// ---- the frame: what every step keeps

/// A step whose answers grow as new_ans_ok says, and whose logs only grow, keeps cinv.
pub proof fn lemma_cframe<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        inv(c, s),
        cinv(c, s),
        sc5a_step(s, s2),
        new_ans_ok(c, s, s2, step),
    ensures
        cinv(c, s2),
{
    assert forall|k: Key, f: Fp, p: nat|
        #[trigger] s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)) && s2.store.contains_key(c.ctl) && p < s2.store[c.ctl].log.len()
            && s2.store[c.ctl].log[p as int].op == Op::Change implies exists|lens: Map<nat, nat>|
        #[trigger] s2.answers.contains(Answer::ChangeAnswered(fold(c, s2.store[c.ctl].log.subrange(0, (p + 1) as int)).ver, lens)) by {
        let l2 = s2.store[c.ctl].log;
        let v = fold(c, l2.subrange(0, (p + 1) as int)).ver;
        assert(names_change(c, s2, p, v));
        if s.answers.contains(Answer::Receipt(c.ctl, k, f, p)) {
            assert(answer_true(s, Answer::Receipt(c.ctl, k, f, p)));
            let l = s.store[c.ctl].log;
            assert(s.store.contains_key(c.ctl));
            assert(is_prefix(l, l2));
            assert(l[p as int] == l2[p as int]);
            assert(l.subrange(0, (p + 1) as int) =~= l2.subrange(0, (p + 1) as int));
            let lens = choose|lens: Map<nat, nat>|
                #[trigger] s.answers.contains(Answer::ChangeAnswered(fold(c, l.subrange(0, (p + 1) as int)).ver, lens));
            assert(s2.answers.contains(Answer::ChangeAnswered(v, lens)));
        } else {
            assert(s2.answers.contains(Answer::ChangeAnswered(v, log_lens(s))));
        }
    }
    lemma_named_sub(c, s);
    assert forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>|
        #[trigger] s2.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) implies nm.subset_of(done) by {
        if !s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) {
            assert(done == answered_set(s) && nm == named_set(c, s));
        }
    }
}

// ---- the steps that give answers

/// The record a confirmed view's index entry for a client key names: when its fp names a move
/// other than Change, it is no Change record (wf: a client record's fp names its own op).
pub proof fn lemma_entry_not_change<A>(c: Consts<A>, s: State<A>, n: nat, a: nat, key: Key, op: Op, who: nat)
    requires
        inv(c, s),
        has_act(s, n, a),
        vfold(c, act(s, n, a).view).seen.contains_key(key),
        vfold(c, act(s, n, a).view).seen[key].1 == Some((op, who)),
        op != Op::Change,
    ensures
        ({
            let i = vfold(c, act(s, n, a).view).seen[key].0;
            i < s.store[a].log.len() && s.store[a].log[i as int].op != Op::Change
        }),
{
    lemma_entry(c, s, n, a, key);
}

pub proof fn lemma_c_request<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, k: nat, op: Op, who: nat, br: ReqBranch)
    requires
        inv(c, s),
        request(c, s, s2, n, a, k, op, who, br),
    ensures
        new_ans_ok(c, s, s2, Step::Request(n, a, k, op, who, br)),
{
    let x = act(s, n, a);
    let st = vfold(c, x.view);
    let key = Key::Client(k);
    let f: Fp = Some((op, who));
    if g_dedup(c, st, key, clock(s, n)) {
        if g_fp(st.seen[key].1, f) && op != Op::Change {
            lemma_entry_not_change(c, s, n, a, key, op, who);
            assert(s2.store == s.store);
        }
    }
}

pub proof fn lemma_c_got_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, res: ClaimRes)
    requires
        inv(c, s),
        got_claim(c, s, s2, n, a, res),
    ensures
        new_ans_ok(c, s, s2, Step::GotClaim(n, a, res)),
{
    let x = act(s, n, a);
    let pd = x.pend->0;
    let st = vfold(c, x.view);
    let key = Key::Client(pd.k);
    let f: Fp = Some((pd.op, pd.who));
    if res is Granted && !((c.allowed)(st, pd.op, cp_of(c, s, n, a)) && g_claim(st, build(c, s, n, a, key, f, pd.op, Some(pd.ck)))
        && !g_dedup(c, st, key, clock(s, n))) && g_dedup(c, st, key, clock(s, n)) {
        if g_fp(st.seen[key].1, f) && pd.op != Op::Change {
            lemma_entry_not_change(c, s, n, a, key, pd.op, pd.who);
            assert(s2.store == s.store);
        }
    }
}

/// StoreReceive answers a Receipt only for a client move other than Change, at the position it
/// appends.
pub proof fn lemma_c_store_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, w: Append, d: bool)
    requires
        inv(c, s),
        store_receive(c, s, s2, w, d),
    ensures
        new_ans_ok(c, s, s2, Step::StoreReceive(w, d)),
{
    if accepts(c, s, w) {
        let sa = sr_answers(s, w, d);
        let fs = w.parts.dom().filter(|b: nat| sr_confirmed(s, w, d, b));
        assert forall|x: Answer| #[trigger] sa.contains(x) implies {
            &&& !(x is Refused)
            &&& (x is Receipt && x->Receipt_0 == c.ctl) ==> {
                    &&& s2.store.contains_key(c.ctl)
                    &&& x->Receipt_3 < s2.store[c.ctl].log.len()
                    &&& s2.store[c.ctl].log[x->Receipt_3 as int].op != Op::Change
                }
        } by {
            let b = choose|b: nat| #[trigger] fs.contains(b) && answer_of(b, w.parts[b].p, w.parts[b].r)->0 == x;
            let q = w.parts[b];
            assert(answer_of(b, q.p, q.r) is Some);
            if x is Receipt && x->Receipt_0 == c.ctl {
                assert(is_client_op(q.r.op) && q.r.op != Op::Change);
                assert(b == c.ctl);
                assert(g_pos(s.store[b], q));
                assert(s2.store[b].log == s.store[b].log.push(q.r));
            }
        }
        assert forall|k: Key, f: Fp, p: nat, v: nat|
            #![trigger s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)), names_change(c, s2, p, v)]
            s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)) && !s.answers.contains(Answer::Receipt(c.ctl, k, f, p))
                && names_change(c, s2, p, v) implies false by {
            assert(sa.contains(Answer::Receipt(c.ctl, k, f, p)));
        }
        assert forall|a: nat, k: Key, f: Fp, p: nat, t: int, w2: nat, done: Set<nat>, nm: Set<nat>|
            #[trigger] s2.answers.contains(Answer::Refused(a, k, f, p, t, w2, done, nm)) implies s.answers.contains(
            Answer::Refused(a, k, f, p, t, w2, done, nm),
        ) by {
            if !s.answers.contains(Answer::Refused(a, k, f, p, t, w2, done, nm)) {
                assert(sa.contains(Answer::Refused(a, k, f, p, t, w2, done, nm)));
            }
        }
    }
}

/// Sync answers a Receipt only for its own landed record, when that is a client move other than
/// Change.
pub proof fn lemma_c_sync<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat)
    requires
        inv(c, s),
        sync(c, s, s2, n, a),
    ensures
        new_ans_ok(c, s, s2, Step::Sync(n, a)),
{
    let x = act(s, n, a);
    let st = s.store[a];
    assert(s2.store == s.store);
    match x.inflight {
        Some(pr) => {
            if st.log.len() > pr.0 && g_ack(st.log, pr.0, pr.1) {
                assert(st.log[pr.0 as int] == pr.1);
            }
        },
        None => {},
    }
}

/// Barrier(n, v) answers change v's own record, with ChangeAnswered(v).
pub proof fn lemma_c_barrier<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, v: nat)
    requires
        inv(c, s),
        barrier(c, s, s2, n, v),
    ensures
        new_ans_ok(c, s, s2, Step::Barrier(n, v)),
{
    let x = act(s, n, c.ctl);
    let e = vfold(c, x.view).changes[v];
    lemma_change_entry(c, s, n, v);
    assert(s2.store == s.store);
    assert(names_change(c, s2, e.0, v));
    assert forall|k: Key, f: Fp, p: nat, v2: nat|
        #![trigger s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)), names_change(c, s2, p, v2)]
        s2.answers.contains(Answer::Receipt(c.ctl, k, f, p)) && !s.answers.contains(Answer::Receipt(c.ctl, k, f, p))
            && names_change(c, s2, p, v2) implies v2 == v && s2.answers.contains(Answer::ChangeAnswered(v2, log_lens(s))) by {
        assert(p == e.0);
    }
}

pub proof fn lemma_c_receive<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, m: Message)
    requires
        inv(c, s),
        receive(c, s, s2, n, a, m),
    ensures
        new_ans_ok(c, s, s2, Step::Receive(n, a, m)),
{
}

pub proof fn lemma_c_grant_claim<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, h: nat, ck: Ck, a: nat, sl: nat)
    requires
        inv(c, s),
        grant_claim(c, s, s2, n, h, ck, a, sl),
    ensures
        new_ans_ok(c, s, s2, Step::GrantClaim(n, h, ck, a, sl)),
{
}

pub proof fn lemma_c_answer_check<A>(c: Consts<A>, s: State<A>, s2: State<A>, n: nat, a: nat, ck: Ck)
    requires
        inv(c, s),
        answer_check(c, s, s2, n, a, ck),
    ensures
        new_ans_ok(c, s, s2, Step::AnswerCheck(n, a, ck)),
{
}

// ---- every other step keeps the answers. Split by protocol section, to keep each query small.

pub open spec fn gives_answer(step: Step) -> bool {
    step is Request || step is StoreReceive || step is Sync || step is Receive || step is GrantClaim || step is GotClaim
        || step is AnswerCheck || step is Barrier
}

pub proof fn lemma_keeps_answers_41<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_41(step),
        !gives_answer(step),
    ensures
        s2.answers == s.answers,
{
    match step {
        Step::Flush(n, parts) => {},
        Step::Recover(n, a, f) => {},
        Step::Tick => {},
        Step::StartFire(n, a, j, ap) => {},
        Step::Unload(n, a, t) => {},
        Step::Load(n, a) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_answers_43_44<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_43_44(step),
        !gives_answer(step),
    ensures
        s2.answers == s.answers,
{
    match step {
        Step::Deliver(n, a, m) => {},
        Step::ReceiveReply(n, a, m, ok) => {},
        Step::EndUnknown(n, a, m) => {},
        Step::ClaimResend(n, a) => {},
        Step::AskCheck(n, h, ck, a, sl) => {},
        Step::SettleClaim(n, h, ck, b) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_answers_45<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_45(step),
        !gives_answer(step),
    ensures
        s2.answers == s.answers,
{
    match step {
        Step::Adopt(n, v) => {},
        Step::Ack(n) => {},
        Step::BarrierScan(n, v, a, w, hs) => {},
        Step::LapseScan(n, v, m) => {},
        Step::ReadDecide(n, a) => {},
        Step::ReadAnswer(n, a, w, l) => {},
        Step::Renew(n) => {},
        Step::StoreRenew(n, l, w, d) => {},
        _ => {},
    }
}

pub proof fn lemma_keeps_answers_46<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        in_46(step),
    ensures
        s2.answers == s.answers,
{
    match step {
        Step::Begin(n, a, q) => {},
        Step::SendCall(n, a, q, j) => {},
        Step::Perform(d, key, j, br) => {},
        Step::EndCall(n, a, q, j, res) => {},
        Step::Query(n, a, q) => {},
        Step::AnswerStatus(d, key, j0, br) => {},
        Step::GotStatus(n, a, q, res) => {},
        Step::QueryTimeout(n, a, q) => {},
        _ => {},
    }
}

/// The store steps of 4.1 and 4.7 that give no answer, and the faults of 4.8.
pub proof fn lemma_keeps_answers_48<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        next_step(c, s, s2, step),
        !in_41(step),
        !in_43_44(step),
        !in_45(step),
        !in_46(step),
        !gives_answer(step),
    ensures
        s2.answers == s.answers,
{
    match step {
        Step::Acquire(n, a) => {},
        Step::AcquireAll(n, g) => {},
        Step::Snapshot(n, a, j) => {},
        Step::Ship(a, j) => {},
        Step::Compact(a, j) => {},
        Step::Crash(n) => {},
        Step::Restart(n, o) => {},
        Step::LoseDisk(n) => {},
        Step::Drop(w) => {},
        Step::DropNet(x) => {},
        Step::Skew(n, o) => {},
        Step::DeployOther => {},
        _ => {},
    }
}

/// Every step's answers meet new_ans_ok.
pub proof fn lemma_c_new<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        inv(c, s),
        next_step(c, s, s2, step),
    ensures
        new_ans_ok(c, s, s2, step),
{
    match step {
        Step::Request(n, a, k, op, who, br) => lemma_c_request(c, s, s2, n, a, k, op, who, br),
        Step::StoreReceive(w, d) => lemma_c_store_receive(c, s, s2, w, d),
        Step::Sync(n, a) => lemma_c_sync(c, s, s2, n, a),
        Step::Receive(n, a, m) => lemma_c_receive(c, s, s2, n, a, m),
        Step::GrantClaim(n, h, ck, a, sl) => lemma_c_grant_claim(c, s, s2, n, h, ck, a, sl),
        Step::GotClaim(n, a, res) => lemma_c_got_claim(c, s, s2, n, a, res),
        Step::AnswerCheck(n, a, ck) => lemma_c_answer_check(c, s, s2, n, a, ck),
        Step::Barrier(n, v) => lemma_c_barrier(c, s, s2, n, v),
        _ => {
            if in_41(step) {
                lemma_keeps_answers_41(c, s, s2, step);
            } else if in_43_44(step) {
                lemma_keeps_answers_43_44(c, s, s2, step);
            } else if in_45(step) {
                lemma_keeps_answers_45(c, s, s2, step);
            } else if in_46(step) {
                lemma_keeps_answers_46(c, s, s2, step);
            } else {
                lemma_keeps_answers_48(c, s, s2, step);
            }
            assert(s2.answers == s.answers);
        },
    }
}

// ---- cinv is inductive; BR-0 and BR-1 with 3.8's answeredSeq follow

pub proof fn theorem_cinv_init<A>(c: Consts<A>, s: State<A>)
    requires
        init(c, s),
    ensures
        cinv(c, s),
{
}

/// Every step keeps cinv and meets BR-0's step form.
pub proof fn theorem_cinv_step<A>(c: Consts<A>, s: State<A>, s2: State<A>, step: Step)
    requires
        inv(c, s),
        cinv(c, s),
        next_step(c, s, s2, step),
    ensures
        cinv(c, s2),
        br0_step(c, s, s2, step),
{
    assert(next(c, s, s2));
    theorem_step_sc5a(c, s, s2);
    lemma_c_new(c, s, s2, step);
    lemma_cframe(c, s, s2, step);
}

/// binv and cinv give BR-1's refusals half with 3.8's answeredSeq.
pub proof fn theorem_br1_seq<A>(c: Consts<A>, s: State<A>)
    requires
        binv(c, s),
        cinv(c, s),
    ensures
        br1_seq_refusals(c, s),
{
    assert forall|a: nat, k: Key, f: Fp, p: nat, t: int, w: nat, done: Set<nat>, nm: Set<nat>, v: nat|
        #![trigger s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)), nm.contains(v)]
        s.answers.contains(Answer::Refused(a, k, f, p, t, w, done, nm)) && app_actor(c, a) && nm.contains(v) implies w >= v by {
        assert(nm.subset_of(done));
        assert(done.contains(v));
    }
}

/// inv, binv, kinv and cinv on every state of every run.
pub proof fn lemma_run_cinv<A>(c: Consts<A>, run: Seq<State<A>>, i: int)
    requires
        is_run(c, run),
        0 <= i < run.len(),
    ensures
        inv(c, run[i]),
        binv(c, run[i]),
        kinv(c, run[i]),
        cinv(c, run[i]),
    decreases i,
{
    lemma_run_minv(c, run, i);
    if i == 0 {
        theorem_cinv_init(c, run[0]);
    } else {
        lemma_run_cinv(c, run, i - 1);
        assert(next(c, run[i - 1], run[(i - 1) + 1]));
        let step = choose|step: Step| #[trigger] next_step(c, run[i - 1], run[i], step);
        theorem_cinv_step(c, run[i - 1], run[i], step);
    }
}

/// Along a run the answers only grow, and every actor's log only grows.
pub proof fn lemma_run_grow<A>(c: Consts<A>, run: Seq<State<A>>, i: int, t: int)
    requires
        is_run(c, run),
        0 <= i <= t < run.len(),
    ensures
        run[i].answers.subset_of(run[t].answers),
        run[t].store.dom() == run[i].store.dom(),
        forall|a: nat| #[trigger] run[i].store.contains_key(a) ==> is_prefix(run[i].store[a].log, run[t].store[a].log),
    decreases t - i,
{
    if t > i {
        lemma_run_grow(c, run, i, t - 1);
        lemma_run_inv(c, run, t - 1);
        assert(next(c, run[t - 1], run[(t - 1) + 1]));
        let step = choose|step: Step| #[trigger] next_step(c, run[t - 1], run[t], step);
        lemma_c_new(c, run[t - 1], run[t], step);
        theorem_step_sc5a(c, run[t - 1], run[t]);
        assert forall|a: nat| #[trigger] run[i].store.contains_key(a) implies is_prefix(run[i].store[a].log, run[t].store[a].log) by {
            assert(run[t - 1].store.contains_key(a));
            assert(is_prefix(run[i].store[a].log, run[t - 1].store[a].log));
            assert(is_prefix(run[t - 1].store[a].log, run[t].store[a].log));
        }
    }
}

/// BR-0 as restated, for a step s -> s2 of a run: it is taken by some step that meets br0_step.
pub open spec fn br0_by_step<A>(c: Consts<A>, s: State<A>, s2: State<A>) -> bool {
    exists|step: Step| #[trigger] next_step(c, s, s2, step) && br0_step(c, s, s2, step)
}

/// Every state of every run, of any length, for every value of the constants, meets BR-0 in its
/// state form and BR-1's refusals half with 3.8's answeredSeq; every step of it meets BR-0 as
/// restated (its step form: a Receipt naming change v's record is given only by a Barrier step
/// for v, which also answers ChangeAnswered(v)); and the run meets BR-1's moves half with 3.8's
/// answeredSeq.
pub proof fn theorem_runs_f9fix<A>(c: Consts<A>, run: Seq<State<A>>)
    requires
        is_run(c, run),
    ensures
        forall|i: int| 0 <= i < run.len() ==> br0(c, #[trigger] run[i]) && br1_seq_refusals(c, run[i]),
        forall|i: int| 0 <= i < run.len() - 1 ==> br0_by_step(c, #[trigger] run[i], run[i + 1]),
        br1_seq_moves(c, run),
{
    assert forall|i: int| 0 <= i < run.len() implies br0(c, #[trigger] run[i]) && br1_seq_refusals(c, run[i]) by {
        lemma_run_cinv(c, run, i);
        theorem_br1_seq(c, run[i]);
    }
    assert forall|i: int| 0 <= i < run.len() - 1 implies br0_by_step(c, #[trigger] run[i], run[i + 1]) by {
        lemma_run_cinv(c, run, i);
        assert(next(c, run[i], run[i + 1]));
        let step = choose|step: Step| #[trigger] next_step(c, run[i], run[i + 1], step);
        theorem_cinv_step(c, run[i], run[i + 1], step);
    }
    assert forall|i: int, t: int, v: nat, a: nat, j: int|
        #![trigger change_named(c, run[i], v), run[t].store[a].log[j]]
        0 <= i <= t < run.len() && change_named(c, run[i], v) && app_actor(c, a) && run[i].store.contains_key(a)
            && run[t].store.contains_key(a) && run[i].store[a].log.len() <= j < run[t].store[a].log.len() implies run[t].store[a].log[j].cp
        >= v by {
        lemma_run_cinv(c, run, i);
        lemma_named_sub(c, run[i]);
        assert(answered_set(run[i]).contains(v));
        let fa = run[i].answers.filter(|x: Answer| x is ChangeAnswered);
        let y = choose|y: Answer| #[trigger] fa.contains(y) && y->ChangeAnswered_0 == v;
        let lens = y->ChangeAnswered_1;
        assert(y == Answer::ChangeAnswered(v, lens));
        assert(run[i].answers.contains(Answer::ChangeAnswered(v, lens)));
        assert(lens.contains_key(a) && lens[a] <= run[i].store[a].log.len());
        lemma_run_grow(c, run, i, t);
        assert(run[t].answers.contains(Answer::ChangeAnswered(v, lens)));
        lemma_run_minv(c, run, t);
        theorem_br1(c, run[t]);
    }
}

// =====================================================================================
// Properties of 5.2 that this model does not meet, stated as the protocol states them. Each is
// false on a checked run of kernel_full_witness.rs; the header names the finding for each.
// =====================================================================================

/// The claim part of valid as protocol 3.2 writes it, with U-3's holder actor and slot: every
/// record that carries a claim ck in actor a's log has, in the log of its claim target's holder
/// actor h (reg for a value u, c for a use s; claim_target), the record Claim(ck, a, slot) on its
/// own slot: "a granted claim ck on s" (a claim is granted once its Claim record is in the log).
/// valid here (claim_ok) asks only for a claim not abandoned, since no fold of a's log can read
/// h's. Not proved: false by finding F10 (the claim-id run).
pub open spec fn claim_on_slot<A>(c: Consts<A>, s: State<A>) -> bool {
    forall|a: nat, j: int|
        #![trigger s.store[a].log[j]]
        s.store.contains_key(a) && 0 <= j < s.store[a].log.len() && s.store[a].log[j].carries is Some ==> {
            let r = s.store[a].log[j];
            let h = claim_target(c, r.op).0;
            let sl = claim_target(c, r.op).1;
            &&& s.store.contains_key(h)
            &&& exists|q: int| 0 <= q < s.store[h].log.len() && (#[trigger] s.store[h].log[q]).op == Op::Claim(r.carries->0, a, sl)
        }
}

/// U-2 OneSpendPerUse: at most one Spend commits for each grant use, over all actors' logs. False
/// by finding F10.
pub open spec fn u2<A>(s: State<A>) -> bool {
    forall|a1: nat, i: int, a2: nat, j: int|
        #![trigger s.store[a1].log[i], s.store[a2].log[j]]
        s.store.contains_key(a1) && s.store.contains_key(a2) && 0 <= i < s.store[a1].log.len() && 0 <= j < s.store[a2].log.len()
            && (a1 != a2 || i != j) && s.store[a1].log[i].op is Spend && s.store[a2].log[j].op is Spend && s.store[a1].log[i].op->Spend_1
            == s.store[a2].log[j].op->Spend_1 ==> false
}

/// S-2(d)'s second clause: in every ClaimAns(ck, taken(a2)), a2 is not the claiming actor (ck's
/// own actor). False: a use bound to the claiming actor's own earlier spend gives taken(a).
pub open spec fn s2d_not_self<A>(s: State<A>) -> bool {
    forall|ck: Ck, a2: nat| #[trigger] s.net.contains(Net::ClaimAns(ck, ClaimRes::Taken(a2))) ==> a2 != ck.a
}

fn main() {
}

} // verus!
