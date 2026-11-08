// Witnesses that the step relations of kernel_f9fix_proof.rs are not vacuous.
//
// THIS COPY (1 November) is kernel_full_witness.rs over kernel_f9fix_proof.rs, the proof with the
// protocol's repair for findings F9 and F11. Three things changed, and nothing else:
//   - The main run's Barrier step (w77) is Barrier(0, 1), with no key: it reads change 1's entry in
//     c's changes and gives the same receipt as before, the record at position 4.
//   - The change run is replaced by the change run, blocked: the same first 81 states; then Unload
//     of c is not a step (c is never unloaded); Sync loads c from the snapshot instead, so c's view
//     starts past both changes; and the only Barrier step there gives change 1's own receipt. So
//     the old run's Barrier step, which gave change 2's receipt, is not a step, and the state it
//     reached is in no run (brun_ok). theorem_runs, theorem_runs_mech and theorem_runs_f9fix hold
//     on the new run.
//   - The window run is new: the review's run in which change 1's key, retried after its window,
//     commits as change 2; the barrier for change 1 is still enabled and gives change 1's receipt
//     (fwrun_ok).
// The rest of this header is kernel_full_witness.rs's, changed only where those three make it
// untrue.
//
// An inductive proof says nothing about a step whose relation can never hold. This file builds
// twelve concrete runs from an initial state, proves each step is next_step of the state before
// it, that each sequence is_run, and applies theorem_runs and theorem_runs_mech to each. Three
// runs also show protocol findings: on each, a property of 5.2 as the protocol states it is false
// at a named state, while everything kernel_f9fix_proof.rs proves holds. Four short branch runs
// (added 1 November, at the end of the file) take branches the others do not. Constants: actors 0, 1 (the
// control actor c, also the registry actor) and 2; keys 0 to 9; one principal; WINDOW none; SKEW
// 0; MAX_BATCH 2; MSG_BOUND 1; LEASE 100; CALL_TRIES 2; one destination, 0, that honours keys and
// has a status query; message ids and call keys a digest of the commit's client key only; an app
// whose rules allow every move except Spend(7, 8). Each state is opaque, and a facts lemma per
// state (st_ok) says what the next step reads. wK, vK and qK are the states after step K.
//
//   Main run (ZoneFollowers, one node, 90 steps): every step kind but AcquireAll.
//     Setup (w1 to w9): Acquire and Recover of c; LapseScan of node 0's own lease, which revokes
//     it (G-REVOKE); Renew after the revoke (G-CATCHUP) and StoreRenew delivered; Acquire and
//     Recover of actors 0 and 2.
//     Messages and a call (w10 to w34): Request stages Send(0, Arm(5, 0)) on actor 0 and Call(4, 0)
//     on actor 2; one Flush of the two; StoreReceive confirms both (w13); Deliver of m0 (w14);
//     Receive stages Apply(m0) (w15); Begin of attempt 1 (w16); StoreReceive confirms both, sending
//     MsgReply(m0, applied) and noting the Begin in began (w18); Receive of m0 again, answered from
//     the index (G-MDEDUP, w19); ReceiveReply stages Outcome(m0, applied) (w20); SendCall (w21);
//     Perform with no reply (w22); EndCall(unknown), as the attempt was sent and no answer came
//     (w23); StartFire of the arming the Apply made (w26); Query (w27); QueryTimeout (w28);
//     AnswerStatus failed and done (w29, w30); GotStatus failed (w31) and done, which stages
//     Settle (w32).
//     Claims (w35 to w63): Request needs a claim on use 9 (w35); DropNet of the ClaimReq (w36);
//     ClaimResend (w37); GrantClaim stages Claim(ck1) on c (w38); it lands with its reply lost
//     (w40) and Sync confirms it, sending ClaimAns(ck1, granted) (w41); GotClaim stages the Spend
//     carrying ck1 (w42); AskCheck (w43); AnswerCheck answers bound, as a record carries ck1 (w46);
//     SettleClaim stages Bind (w47). A second claim on use 8 (w48): GrantClaim stages Claim(ck2)
//     (w51), confirmed (w53); GrantClaim of ck1 again answers granted from the index (w54);
//     GotClaim of ck2 finds the app refuses Spend(7, 8) and answers as Request would, after
//     G-FRESH (w55); AskCheck (w56); AnswerCheck stages Abandon(ck2) (w57), confirmed, sending
//     CheckAns(ck2, abandoned) (w59); SettleClaim stages Release (w60); AnswerCheck again answers
//     abandoned from the fold (w61).
//     A message never delivered, and the barrier (w64 to w79): actor 2 sends Ping to actor 0
//     (w64); Tick (w67); EndUnknown stages Outcome(m1, unknown) (w68); Request stages Change on c
//     (w69), confirmed with no answer (w71); Adopt(0, 1) (w72); Ack (w73); BarrierScan of each of
//     the three actors (w74 to w76); Barrier(0, 1) gives the change's receipt, from changes[1],
//     and ChangeAnswered(1) (w77); ReadDecide and ReadAnswer (w78, w79).
//     The rest (w80 to w90): Unload of the idle actor 2 and Load (w80, w81); Snapshot, Ship and
//     Compact at position 6 (w82 to w84); Skew; Drop; DeployOther; Crash, LoseDisk and Restart.
//   Raft run (two nodes, 5 steps): AcquireAll takes every actor at once (q1); Recover of each;
//     a second election by node 1 (q5).
//   Id run (finding F7; the main run's first ten states, then 12 steps): actor 2 also commits a
//     Send under client key 0, so its message m2 gets m0's id (v11); both are delivered; actor 0
//     applies m0 (v17), then answers m2 from its index with m0's decision, applied (v19), and
//     actor 2 journals Outcome(m2, applied) (v22). Actor 0's log never decides m2. xrun_ok states
//     this, and that the reply's record is Apply(m0), not Apply(m2), while SC-5(b) as
//     kernel_f9fix_proof.rs states it holds.
//   Key run (finding F8; the main run's first nine states, then 16 steps): actors 0 and 2 each
//     commit Call(4, 0) under client key 5, so both calls get key 5 (u10 to u13); both attempts
//     begin, and their two SendCalls put one and the same CallReq on the wire (u18, u19); the
//     destination honours keys, so it performs key 5 once and a second Perform changes nothing
//     (u20, u21); both calls journal answered (u25). krun_ok states that two committed calls
//     ended answered while key 5 was performed once.
//   Change run, blocked (finding F9's run; the main run's first 77 states, then 6 steps): the
//     control holder commits a second change under client key 0 (b1 to b3) and snapshots c at 6,
//     past both changes (b4). In kernel_full_witness.rs it then unloaded c, loaded it from the
//     snapshot, and Barrier for change 1 gave change 2's receipt (its state 83, br0 false). Here
//     Unload of c is no step at all (bblock_unload). Sync re-reads c from the store instead (b5),
//     so c's view is the snapshot at 6 with no records after it; the only Barrier step from b5 is
//     Barrier(0, 1), which gives change 1's own receipt, the record at position 4, from changes in
//     the snapshot's state (b6; bf_6_only). The old run's Barrier step, to b7bad (change 2's
//     receipt with ChangeAnswered(1)), is not a step; and b7bad is in no run, since br0 holds on
//     every state of every run (theorem_runs_f9fix) and fails at b7bad (brun_bad). On the run,
//     BR-0 in both forms and BR-1 with 3.8's answeredSeq, both halves, hold (brun_ok).
//   Claim-id run (finding F10, U-2; the main run's first 56 states, then 4 steps): after GotClaim
//     refused key 2's Spend(7, 8) (w55), the client retries key 2 with Spend(7, 9); at the same
//     epoch and position the attempt gets the same claim id ck2 (g1), GotClaim takes ck2's old
//     grant, for use 8, and stages Spend(7, 9) carrying ck2 (g2), which lands (g4). Use 9 is now
//     spent twice in actor 0's log (u2 false), while U-3 and U-4 hold. valid's claim part as 3.2
//     writes it ("a granted claim ck on s"), with U-3's holder actor and slot, is false at the
//     end too (claim_on_slot; grun_slot_false): the Spend(7, 9) at position 5 carries ck2, and
//     the control actor's log holds Claim(ck2, 0, 8) only.
//   Taken run (S-2(d)'s second clause; the main run's first 56 states, then 2 steps): actor 0 asks
//     for use 9 under key 3 (t1), which its own key 1 Spend holds bound, and GrantClaim answers
//     taken(0), naming the claiming actor itself (t2): s2d_not_self is false, s2d_step holds.
//   On the id run, M-3 as the protocol states it (m3_exact) is false at its end; m3_ids holds.
//   Branch runs (1 November): Y, off w13: StoreReceive of ap1 again, refused on G-POS, then the
//     client's retry of key 0 answered by Request's repeat branch with the first receipt (G-FP).
//     Z, off w12: Sync's G-SETTLE resend of actor 0's part in flight, alone; the copy lands; then
//     the original two-part Append ap1 is refused whole while its actor-2 part's position is still
//     free (S-6's refused case). A, off w71: a part staged under cp 0 after change 1 commits and
//     before node 0 adopts it; Adopt(0, 1) drops it and clears its slot (F4's clearing branch).
//     Q, the Raft run and one step: Sync after node 1's election, so node 0 loses the epoch and
//     becomes a Follower (Sync's lost-epoch branch).
//   Window run (the review's finite-window run; its own constants: one node, actor c only, key k1,
//     WINDOW 6, SKEW 0, MAX_BATCH 1, LEASE 7, CHANGES 2 as the app's rule, PerNodeLogSealed; 20
//     steps): Acquire and Recover of c, Renew and StoreRenew (fw1 to fw4); change 1 commits under k1
//     at time 0 (fw5 to fw7); six Ticks (fw8 to fw13); the client's retry of k1 at time 6 finds the
//     key expired, so it commits as change 2 (fw14 to fw16), and k1's index entry now names change
//     2's record; Adopt(0, 1), Ack, BarrierScan of c (fw17 to fw19); and Barrier for change 1 is
//     enabled and gives change 1's own receipt with ChangeAnswered(1) (fw20). fwrun_ok also states
//     that from fw16 no entry of c's dedup index names change 1's record, while changes[1] does.
//
// WHAT NO RUN HERE TAKES (each is a branch or a section 6 case that a mistyped guard could hide
// in): GotClaim's repeat receipt (it needs a key expired at Request and live at GotClaim, so a
// finite WINDOW and a clock set back), GotClaim's taken and released answers; GrantClaim's
// released branch and its no-op for the claim's own earlier Claim; recoverTail finding a part
// (every Recover here has found = None); Adopt's F4 keeping branch (a slot whose part was sent,
// while an older unsent part of that actor is dropped); Receive's F5 branch that reads the
// decision from the index entry before the view's snapshot base; a seal (the window run is under
// PerNodeLogSealed, but with one node and one actor it seals nothing); EndCall's "neither began nor called" branch; Perform's
// transient answer. Section 6 cases not reached: two nodes active at once with the older one's
// append refused (SC-1, SC-2); a repeat reaching a holder that took over (SC-3, S-2(a)); a load
// from a snapshot after a Compact (SC-6); a Reject or an Outcome(refused), so m3_ids's refused
// half; a decision with m.cp >= 1 (M-5's second clause); two calls of one record (E-3); a call
// answered after a retry, Begin(q, 2) (E-5); BR-1 with two nodes at the barrier. Some of these
// are reached by the prefix of a plant's control run (full-plant-*/counterexample/control/),
// where every step but the planted last one is checked as a step of the unplanted model, but
// those prefixes are not checked as runs and no theorem is applied to them: P5's control, with an
// app that refuses one message, reaches Receive's Reject branch; G-ONE's, two calls of one record; P10's, Begin(q, 2) after a failed
// status query; P9's and G-BARRIER's, two nodes at the barrier with a lapse; G-ADOPT's, three
// nodes and a takeover after a crash and restart. kernel_witness.rs (the first kernel proof's
// witness) has a PerNodeLogSealed run with a seal, a load from a snapshot after a compaction,
// recoverTail with a found part and both F4 branches, but over that file's abstract steps.
//
// It is a separate crate root that includes kernel_f9fix_proof.rs as a module, so copies of that
// file carry no witness obligations. Check it with
//   verus --no-cheating kernel/kernel_f9fix_witness.rs
// (which also checks every proof in kernel_f9fix_proof.rs), or with --verify-root for the witness
// obligations only.

use vstd::prelude::*;

#[path = "kernel_f9fix_proof.rs"]
#[allow(dead_code)]
mod kernel_f9fix_proof;

use kernel_f9fix_proof::*;
use kernel_f9fix_proof::View;

verus! {

// =====================================================================================
// Constants and helpers
// =====================================================================================

/// The digest the witness uses for message ids and call keys: the client key's number. It reads
/// the key only, as the protocol's digest of the commit's key and step does (step fixed).
pub open spec fn key_nat(k: Key) -> nat {
    match k {
        Key::Client(i) => i,
        _ => 1000,
    }
}

/// The witness's constants: actors 0, 1 (the control actor, also the registry actor) and 2;
/// keys 0 to 9; one principal; WINDOW none; SKEW 0; MAX_BATCH 2; MSG_BOUND 1; LEASE 100;
/// CALL_TRIES 2; one destination 0 that honours keys and has a status query. The app: every
/// rule allows every move except Spend(7, 8), so one granted claim is refused at GotClaim.
pub open spec fn wc(d: LogDesign, nodes: Set<nat>) -> Consts<()> {
    Consts {
        nodes: nodes,
        actors: Set::empty().insert(0nat).insert(1nat).insert(2nat),
        other: Set::empty(),
        ctl: 1,
        reg: 1,
        keys: Set::empty().insert(0nat).insert(1nat).insert(2nat).insert(3nat).insert(5nat).insert(9nat),
        whos: Set::empty().insert(0nat),
        window: None,
        skew: 0,
        max_batch: 2,
        msg_bound: Some(1nat),
        lease_len: 100,
        call_tries: 2,
        design: d,
        raft_log: |b: nat| 0nat,
        app0: (),
        app_step: |x: (), i: nat, r: Rec| (),
        allowed: |st: Folded<()>, op: Op, v: nat| op != Op::Spend(7nat, 8nat),
        msg_allowed: |st: Folded<()>, op: MsgOp, v: nat| true,
        held: |x: (), i: nat| None::<nat>,
        actor_of: |y: nat| y,
        path_of: |y: nat, op: MsgOp| false,
        accepts: |w: nat, op: MsgOp| true,
        msg_id: |k: Key| key_nat(k),
        call_key: |k: Key| key_nat(k),
        honours: |d: nat| true,
        has_query: |d: nat| true,
        at_most_once: |d: nat| false,
    }
}

/// The main run: ZoneFollowers, one node.
pub open spec fn mc() -> Consts<()> {
    wc(LogDesign::ZoneFollowers, Set::empty().insert(0nat))
}

pub open spec fn bact() -> ActSt<()> {
    ActSt {
        role: Role::Follower,
        epoch: 0,
        view: empty_view(mc()),
        disk: empty_view(mc()),
        loaded: false,
        due: None,
        inflight: None,
        pend: None,
    }
}

pub open spec fn acts3(x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>) -> Map<nat, ActSt<()>> {
    Map::empty().insert(0nat, x0).insert(1nat, x1).insert(2nat, x2)
}

pub open spec fn bnode() -> NodeSt<()> {
    NodeSt {
        up: true,
        off: 0,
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
        acts: acts3(bact(), bact(), bact()),
    }
}

pub open spec fn init_stores() -> Map<nat, AStore<()>> {
    Map::empty().insert(0nat, init_store(mc())).insert(1nat, init_store(mc())).insert(2nat, init_store(mc()))
}

#[verifier::opaque]
pub open spec fn w0() -> State<()> {
    State {
        store: init_stores(),
        sealed: Map::empty(),
        ver2: 0,
        lease_rec: Map::empty().insert(0nat, (0int, 0nat)),
        nodes: Map::empty().insert(0nat, bnode()),
        wire: Set::empty(),
        net: Set::empty(),
        done: Set::empty(),
        performed: Map::empty(),
        now: 0,
        answers: Set::empty(),
    }
}

pub proof fn wit_init()
    ensures
        init(mc(), w0()),
{
    reveal(w0);
    let c = mc();
    let s = w0();
    assert(s.store.dom() =~= c.actors);
    assert(s.nodes.dom() =~= c.nodes);
    assert(s.lease_rec.dom() =~= c.nodes);
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies s.nodes[n].acts.dom() == c.actors by {
        assert(s.nodes[n].acts.dom() =~= c.actors);
    }
}

/// One more record folded at the end.
pub proof fn lemma_fold_push<A>(c: Consts<A>, st: Folded<A>, i0: nat, l: Seq<Rec>, r: Rec)
    ensures
        fold_from(c, st, i0, l.push(r)) == apply(c, fold_from(c, st, i0, l), i0 + l.len(), r),
{
    assert(l.push(r).drop_last() =~= l);
}

pub proof fn lemma_acts0(x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>, y: ActSt<()>)
    ensures
        acts3(x0, x1, x2).insert(0nat, y) == acts3(y, x1, x2),
{
    assert(acts3(x0, x1, x2).insert(0nat, y) =~= acts3(y, x1, x2));
}

pub proof fn lemma_acts1(x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>, y: ActSt<()>)
    ensures
        acts3(x0, x1, x2).insert(1nat, y) == acts3(x0, y, x2),
{
    assert(acts3(x0, x1, x2).insert(1nat, y) =~= acts3(x0, y, x2));
}

pub proof fn lemma_acts2(x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>, y: ActSt<()>)
    ensures
        acts3(x0, x1, x2).insert(2nat, y) == acts3(x0, x1, y),
{
    assert(acts3(x0, x1, x2).insert(2nat, y) =~= acts3(x0, x1, y));
}

pub proof fn lemma_one_node(m: Map<nat, NodeSt<()>>, x: NodeSt<()>, y: NodeSt<()>)
    requires
        m == Map::<nat, NodeSt<()>>::empty().insert(0nat, x),
    ensures
        m.insert(0nat, y) == Map::<nat, NodeSt<()>>::empty().insert(0nat, y),
{
    assert(m.insert(0nat, y) =~= Map::<nat, NodeSt<()>>::empty().insert(0nat, y));
}

pub open spec fn opt_set<T>(o: Option<T>) -> Set<T> {
    match o {
        Some(x) => Set::empty().insert(x),
        None => Set::empty(),
    }
}

/// The sets a StoreReceive of a one-part append adds, when its node confirms the part.
pub proof fn lemma_sr1(s: State<()>, w: Append, d: bool, b: nat, q: Part)
    requires
        w.parts == Map::<nat, Part>::empty().insert(b, q),
        confirms(s, w.n, b, q, d),
    ensures
        sr_net(s, w, d) == opt_set(reply_net(q.r)),
        sr_began(s, w, d) == opt_set(began_of(b, q.r)),
{
    let dm = w.parts.dom();
    assert(dm =~= Set::empty().insert(b));
    let fnet = dm.filter(|x: nat| sr_net_of(s, w, d, x));
    let fbeg = dm.filter(|x: nat| sr_began_of(s, w, d, x));
    if reply_net(q.r) is Some {
        assert(fnet =~= Set::empty().insert(b));
        assert(fnet.contains(b));
        assert(sr_net(s, w, d).contains(reply_net(w.parts[b].r)->0));
        assert forall|x: Net| sr_net(s, w, d).contains(x) implies x == reply_net(q.r)->0 by {
            let y = choose|y: nat| fnet.contains(y) && reply_net(w.parts[y].r)->0 == x;
        }
        assert(sr_net(s, w, d) =~= opt_set(reply_net(q.r)));
    } else {
        assert(fnet =~= Set::empty());
        assert forall|x: Net| !sr_net(s, w, d).contains(x) by {
            if sr_net(s, w, d).contains(x) {
                let y = choose|y: nat| fnet.contains(y) && reply_net(w.parts[y].r)->0 == x;
            }
        }
        assert(sr_net(s, w, d) =~= opt_set(reply_net(q.r)));
    }
    if began_of(b, q.r) is Some {
        assert(fbeg =~= Set::empty().insert(b));
        assert(fbeg.contains(b));
        assert(sr_began(s, w, d).contains(began_of(b, w.parts[b].r)->0));
        assert forall|x: (nat, nat, nat)| sr_began(s, w, d).contains(x) implies x == began_of(b, q.r)->0 by {
            let y = choose|y: nat| fbeg.contains(y) && began_of(y, w.parts[y].r)->0 == x;
        }
        assert(sr_began(s, w, d) =~= opt_set(began_of(b, q.r)));
    } else {
        assert(fbeg =~= Set::empty());
        assert forall|x: (nat, nat, nat)| !sr_began(s, w, d).contains(x) by {
            if sr_began(s, w, d).contains(x) {
                let y = choose|y: nat| fbeg.contains(y) && began_of(y, w.parts[y].r)->0 == x;
            }
        }
        assert(sr_began(s, w, d) =~= opt_set(began_of(b, q.r)));
    }
}

/// The sets a StoreReceive of a one-part append adds when the reply is lost: none.
pub proof fn lemma_sr1_lost(s: State<()>, w: Append, b: nat, q: Part)
    requires
        w.parts == Map::<nat, Part>::empty().insert(b, q),
    ensures
        sr_net(s, w, false) == Set::<Net>::empty(),
        sr_began(s, w, false) == Set::<(nat, nat, nat)>::empty(),
{
    let dm = w.parts.dom();
    let fnet = dm.filter(|x: nat| sr_net_of(s, w, false, x));
    let fbeg = dm.filter(|x: nat| sr_began_of(s, w, false, x));
    assert(fnet =~= Set::empty());
    assert(fbeg =~= Set::empty());
    assert forall|x: Net| !sr_net(s, w, false).contains(x) by {
        if sr_net(s, w, false).contains(x) {
            let y = choose|y: nat| fnet.contains(y) && reply_net(w.parts[y].r)->0 == x;
        }
    }
    assert forall|x: (nat, nat, nat)| !sr_began(s, w, false).contains(x) by {
        if sr_began(s, w, false).contains(x) {
            let y = choose|y: nat| fbeg.contains(y) && began_of(y, w.parts[y].r)->0 == x;
        }
    }
    assert(sr_net(s, w, false) =~= Set::<Net>::empty());
    assert(sr_began(s, w, false) =~= Set::<(nat, nat, nat)>::empty());
}

/// The sets a StoreReceive of a two-part append adds, when its node confirms both parts.
pub proof fn lemma_sr2(s: State<()>, w: Append, d: bool, b1: nat, q1: Part, b2: nat, q2: Part)
    requires
        b1 != b2,
        w.parts == Map::<nat, Part>::empty().insert(b1, q1).insert(b2, q2),
        confirms(s, w.n, b1, q1, d),
        confirms(s, w.n, b2, q2, d),
    ensures
        sr_net(s, w, d) == opt_set(reply_net(q1.r)).union(opt_set(reply_net(q2.r))),
        sr_began(s, w, d) == opt_set(began_of(b1, q1.r)).union(opt_set(began_of(b2, q2.r))),
{
    let dm = w.parts.dom();
    assert(dm =~= Set::empty().insert(b1).insert(b2));
    assert(w.parts[b1] == q1);
    assert(w.parts[b2] == q2);
    let fnet = dm.filter(|x: nat| sr_net_of(s, w, d, x));
    let fbeg = dm.filter(|x: nat| sr_began_of(s, w, d, x));
    assert forall|x: Net| sr_net(s, w, d).contains(x) implies opt_set(reply_net(q1.r)).union(opt_set(reply_net(q2.r))).contains(x) by {
        let y = choose|y: nat| fnet.contains(y) && reply_net(w.parts[y].r)->0 == x;
    }
    if reply_net(q1.r) is Some {
        assert(fnet.contains(b1));
        assert(sr_net(s, w, d).contains(reply_net(w.parts[b1].r)->0));
    }
    if reply_net(q2.r) is Some {
        assert(fnet.contains(b2));
        assert(sr_net(s, w, d).contains(reply_net(w.parts[b2].r)->0));
    }
    assert(sr_net(s, w, d) =~= opt_set(reply_net(q1.r)).union(opt_set(reply_net(q2.r))));
    assert forall|x: (nat, nat, nat)| sr_began(s, w, d).contains(x) implies opt_set(began_of(b1, q1.r)).union(
        opt_set(began_of(b2, q2.r)),
    ).contains(x) by {
        let y = choose|y: nat| fbeg.contains(y) && began_of(y, w.parts[y].r)->0 == x;
    }
    if began_of(b1, q1.r) is Some {
        assert(fbeg.contains(b1));
        assert(sr_began(s, w, d).contains(began_of(b1, w.parts[b1].r)->0));
    }
    if began_of(b2, q2.r) is Some {
        assert(fbeg.contains(b2));
        assert(sr_began(s, w, d).contains(began_of(b2, w.parts[b2].r)->0));
    }
    assert(sr_began(s, w, d) =~= opt_set(began_of(b1, q1.r)).union(opt_set(began_of(b2, q2.r))));
}

// =====================================================================================
// The records of the main run (node 0 holds every actor under epoch 1)
// =====================================================================================

pub open spec fn rec(key: Key, fp: Fp, op: Op, carries: Option<Ck>, at: int, cp: nat) -> Rec {
    Rec { epoch: 1, key: key, fp: fp, op: op, carries: carries, at: at, cp: cp, by: 0, leased: true }
}

pub open spec fn cl(op: Op) -> Fp {
    Some((op, 0nat))
}

pub open spec fn m0() -> Message {
    Message { id: 0, to: 0, op: MsgOp::Arm(5, 0), path: false, cp: 0, at: 0 }
}

pub open spec fn m1() -> Message {
    Message { id: 3, to: 0, op: MsgOp::Ping, path: false, cp: 0, at: 0 }
}

pub open spec fn ck1() -> Ck {
    Ck { a: 0, k: 1, e: 1, p: 4 }
}

pub open spec fn ck2() -> Ck {
    Ck { a: 0, k: 2, e: 1, p: 5 }
}

pub open spec fn op_s0() -> Op { Op::Send(0, MsgOp::Arm(5, 0)) }
pub open spec fn op_s1() -> Op { Op::Send(0, MsgOp::Ping) }

// actor 0: messages to itself, a timer, and claims as the claiming actor
pub open spec fn r00() -> Rec { rec(Key::Client(0), cl(op_s0()), op_s0(), None, 0, 0) }
pub open spec fn r01() -> Rec { rec(Key::Kernel(Digest::Decision(0)), None, Op::Apply(m0()), None, 0, 0) }
pub open spec fn r02() -> Rec { rec(Key::Kernel(Digest::Outcome(0)), None, Op::Outcome(m0(), Res::Applied), None, 0, 0) }
pub open spec fn r03() -> Rec { rec(Key::Fire(1), None, Op::Fire(1, true), None, 0, 0) }
pub open spec fn r04() -> Rec { rec(Key::Client(1), cl(Op::Spend(7, 9)), Op::Spend(7, 9), Some(ck1()), 0, 0) }
pub open spec fn r05() -> Rec { rec(Key::Kernel(Digest::Abandon(ck2())), None, Op::Abandon(ck2()), None, 0, 0) }
// actor 1, the control actor c, also the holder actor of the two claims
pub open spec fn r10() -> Rec { rec(Key::Claim(ck1()), None, Op::Claim(ck1(), 0, 9), None, 0, 0) }
pub open spec fn r11() -> Rec { rec(Key::Kernel(Digest::Bind(ck1())), None, Op::Bind(ck1()), None, 0, 0) }
pub open spec fn r12() -> Rec { rec(Key::Claim(ck2()), None, Op::Claim(ck2(), 0, 8), None, 0, 0) }
pub open spec fn r13() -> Rec { rec(Key::Kernel(Digest::Release(ck2())), None, Op::Release(ck2()), None, 0, 0) }
pub open spec fn r14() -> Rec { rec(Key::Client(9), cl(Op::Change), Op::Change, None, 1, 0) }
// actor 2: an outside call, and a message to actor 0 that is never delivered
pub open spec fn r20() -> Rec { rec(Key::Client(5), cl(Op::Call(4, 0)), Op::Call(4, 0), None, 0, 0) }
pub open spec fn r21() -> Rec { rec(Key::Kernel(Digest::Begin(0, 1)), None, Op::Begin(0, 1), None, 0, 0) }
pub open spec fn r22() -> Rec { rec(Key::Kernel(Digest::End(0, 1)), None, Op::End(0, 1, CallRes::Unknown), None, 0, 0) }
pub open spec fn r23() -> Rec { rec(Key::Kernel(Digest::Settle(0)), None, Op::Settle(0), None, 0, 0) }
pub open spec fn r24() -> Rec { rec(Key::Client(3), cl(op_s1()), op_s1(), None, 0, 0) }
pub open spec fn r25() -> Rec { rec(Key::Kernel(Digest::Outcome(3)), None, Op::Outcome(m1(), Res::Unknown), None, 1, 0) }

// the logs, record by record
pub open spec fn l0_0() -> Seq<Rec> { Seq::empty() }
pub open spec fn l0_1() -> Seq<Rec> { l0_0().push(r00()) }
pub open spec fn l0_2() -> Seq<Rec> { l0_1().push(r01()) }
pub open spec fn l0_3() -> Seq<Rec> { l0_2().push(r02()) }
pub open spec fn l0_4() -> Seq<Rec> { l0_3().push(r03()) }
pub open spec fn l0_5() -> Seq<Rec> { l0_4().push(r04()) }
pub open spec fn l0_6() -> Seq<Rec> { l0_5().push(r05()) }
pub open spec fn l1_0() -> Seq<Rec> { Seq::empty() }
pub open spec fn l1_1() -> Seq<Rec> { l1_0().push(r10()) }
pub open spec fn l1_2() -> Seq<Rec> { l1_1().push(r11()) }
pub open spec fn l1_3() -> Seq<Rec> { l1_2().push(r12()) }
pub open spec fn l1_4() -> Seq<Rec> { l1_3().push(r13()) }
pub open spec fn l1_5() -> Seq<Rec> { l1_4().push(r14()) }
pub open spec fn l2_0() -> Seq<Rec> { Seq::empty() }
pub open spec fn l2_1() -> Seq<Rec> { l2_0().push(r20()) }
pub open spec fn l2_2() -> Seq<Rec> { l2_1().push(r21()) }
pub open spec fn l2_3() -> Seq<Rec> { l2_2().push(r22()) }
pub open spec fn l2_4() -> Seq<Rec> { l2_3().push(r23()) }
pub open spec fn l2_5() -> Seq<Rec> { l2_4().push(r24()) }
pub open spec fn l2_6() -> Seq<Rec> { l2_5().push(r25()) }

// their folded states
pub open spec fn f0_0() -> Folded<()> { empty_fold(mc()) }
pub open spec fn f0_1() -> Folded<()> { apply(mc(), f0_0(), 0, r00()) }
pub open spec fn f0_2() -> Folded<()> { apply(mc(), f0_1(), 1, r01()) }
pub open spec fn f0_3() -> Folded<()> { apply(mc(), f0_2(), 2, r02()) }
pub open spec fn f0_4() -> Folded<()> { apply(mc(), f0_3(), 3, r03()) }
pub open spec fn f0_5() -> Folded<()> { apply(mc(), f0_4(), 4, r04()) }
pub open spec fn f0_6() -> Folded<()> { apply(mc(), f0_5(), 5, r05()) }
pub open spec fn f1_0() -> Folded<()> { empty_fold(mc()) }
pub open spec fn f1_1() -> Folded<()> { apply(mc(), f1_0(), 0, r10()) }
pub open spec fn f1_2() -> Folded<()> { apply(mc(), f1_1(), 1, r11()) }
pub open spec fn f1_3() -> Folded<()> { apply(mc(), f1_2(), 2, r12()) }
pub open spec fn f1_4() -> Folded<()> { apply(mc(), f1_3(), 3, r13()) }
pub open spec fn f1_5() -> Folded<()> { apply(mc(), f1_4(), 4, r14()) }
pub open spec fn f2_0() -> Folded<()> { empty_fold(mc()) }
pub open spec fn f2_1() -> Folded<()> { apply(mc(), f2_0(), 0, r20()) }
pub open spec fn f2_2() -> Folded<()> { apply(mc(), f2_1(), 1, r21()) }
pub open spec fn f2_3() -> Folded<()> { apply(mc(), f2_2(), 2, r22()) }
pub open spec fn f2_4() -> Folded<()> { apply(mc(), f2_3(), 3, r23()) }
pub open spec fn f2_5() -> Folded<()> { apply(mc(), f2_4(), 4, r24()) }
pub open spec fn f2_6() -> Folded<()> { apply(mc(), f2_5(), 5, r25()) }

pub open spec fn vw(l: Seq<Rec>) -> View<()> {
    View { j0: 0, st: empty_fold(mc()), recs: l }
}

/// Each view of the run folds to the folded state of its log.
pub proof fn lemma_folds()
    ensures
        vfold(mc(), vw(l0_0())) == f0_0(),
        vfold(mc(), vw(l0_1())) == f0_1(),
        vfold(mc(), vw(l0_2())) == f0_2(),
        vfold(mc(), vw(l0_3())) == f0_3(),
        vfold(mc(), vw(l0_4())) == f0_4(),
        vfold(mc(), vw(l0_5())) == f0_5(),
        vfold(mc(), vw(l0_6())) == f0_6(),
        vfold(mc(), vw(l1_0())) == f1_0(),
        vfold(mc(), vw(l1_1())) == f1_1(),
        vfold(mc(), vw(l1_2())) == f1_2(),
        vfold(mc(), vw(l1_3())) == f1_3(),
        vfold(mc(), vw(l1_4())) == f1_4(),
        vfold(mc(), vw(l1_5())) == f1_5(),
        vfold(mc(), vw(l2_0())) == f2_0(),
        vfold(mc(), vw(l2_1())) == f2_1(),
        vfold(mc(), vw(l2_2())) == f2_2(),
        vfold(mc(), vw(l2_3())) == f2_3(),
        vfold(mc(), vw(l2_4())) == f2_4(),
        vfold(mc(), vw(l2_5())) == f2_5(),
        vfold(mc(), vw(l2_6())) == f2_6(),
        l0_6().len() == 6 && l1_5().len() == 5 && l2_6().len() == 6,
{
    let c = mc();
    let e = empty_fold(c);
    lemma_fold_push(c, e, 0, l0_0(), r00());
    lemma_fold_push(c, e, 0, l0_1(), r01());
    lemma_fold_push(c, e, 0, l0_2(), r02());
    lemma_fold_push(c, e, 0, l0_3(), r03());
    lemma_fold_push(c, e, 0, l0_4(), r04());
    lemma_fold_push(c, e, 0, l0_5(), r05());
    lemma_fold_push(c, e, 0, l1_0(), r10());
    lemma_fold_push(c, e, 0, l1_1(), r11());
    lemma_fold_push(c, e, 0, l1_2(), r12());
    lemma_fold_push(c, e, 0, l1_3(), r13());
    lemma_fold_push(c, e, 0, l1_4(), r14());
    lemma_fold_push(c, e, 0, l2_0(), r20());
    lemma_fold_push(c, e, 0, l2_1(), r21());
    lemma_fold_push(c, e, 0, l2_2(), r22());
    lemma_fold_push(c, e, 0, l2_3(), r23());
    lemma_fold_push(c, e, 0, l2_4(), r24());
    lemma_fold_push(c, e, 0, l2_5(), r25());
}

// the parts and appends
pub open spec fn qp(a: nat, p: nat, r: Rec) -> Part { Part { a: a, e: 1, p: p, r: r } }
pub open spec fn ap(parts: Map<nat, Part>) -> Append { Append { n: 0, parts: parts } }
pub open spec fn one(a: nat, q: Part) -> Map<nat, Part> { Map::empty().insert(a, q) }
pub open spec fn two(a: nat, q: Part, b: nat, q2: Part) -> Map<nat, Part> { Map::empty().insert(a, q).insert(b, q2) }

pub open spec fn ap1() -> Append { ap(two(0, qp(0, 0, r00()), 2, qp(2, 0, r20()))) }
pub open spec fn ap2() -> Append { ap(two(0, qp(0, 1, r01()), 2, qp(2, 1, r21()))) }
pub open spec fn ap3() -> Append { ap(two(0, qp(0, 2, r02()), 2, qp(2, 2, r22()))) }
pub open spec fn ap4() -> Append { ap(two(0, qp(0, 3, r03()), 2, qp(2, 3, r23()))) }
pub open spec fn ap5() -> Append { ap(one(1, qp(1, 0, r10()))) }
pub open spec fn ap6() -> Append { ap(one(0, qp(0, 4, r04()))) }
pub open spec fn ap7() -> Append { ap(one(1, qp(1, 1, r11()))) }
pub open spec fn ap8() -> Append { ap(one(1, qp(1, 2, r12()))) }
pub open spec fn ap9() -> Append { ap(one(0, qp(0, 5, r05()))) }
pub open spec fn ap10() -> Append { ap(one(1, qp(1, 3, r13()))) }
pub open spec fn ap11() -> Append { ap(one(2, qp(2, 4, r24()))) }
pub open spec fn ap12() -> Append { ap(two(1, qp(1, 4, r14()), 2, qp(2, 5, r25()))) }

// =====================================================================================
// The shape of a main-run state once node 0 holds every actor with its lease
// =====================================================================================

/// Node 0 holds actor a under epoch 1, loaded, with view and disk the given records.
pub open spec fn hx(l: Seq<Rec>, inf: Option<(nat, Rec)>, pend: Option<Pend>) -> ActSt<()> {
    ActSt { role: Role::Holder, epoch: 1, view: vw(l), disk: vw(l), loaded: true, due: None, inflight: inf, pend: pend }
}

/// Node 0: up, offset 0, lease 100 at version 2 (after the revoke at step 3), and what varies.
pub open spec fn nd(
    ob: Set<Part>,
    adopted: nat,
    began: Set<(nat, nat, nat)>,
    called: Set<(nat, nat, nat)>,
    counted: Set<(nat, nat)>,
    queried: Map<(nat, nat), nat>,
    reads: Set<(nat, nat, nat)>,
    x0: ActSt<()>,
    x1: ActSt<()>,
    x2: ActSt<()>,
) -> NodeSt<()> {
    NodeSt {
        up: true,
        off: 0,
        outbox: ob,
        adopted: adopted,
        lease: 100,
        lease_w: 2,
        renewing: None,
        began: began,
        called: called,
        counted: counted,
        lapsed: Set::empty().insert((0nat, 0nat)),
        queried: queried,
        reads: reads,
        acts: acts3(x0, x1, x2),
    }
}

/// An actor's store: held by node 0 under epoch 1, with log l, nothing snapshotted or copied.
pub open spec fn stored(st: AStore<()>, l: Seq<Rec>) -> bool {
    &&& st.log == l
    &&& st.epoch == 1
    &&& st.owner == Some(0nat)
    &&& st.base == 0
    &&& st.snap_pos == 0
    &&& st.snap_state == empty_fold(mc())
    &&& st.copy.len() == 0
}

pub open spec fn st_ok(
    s: State<()>,
    l0: Seq<Rec>,
    l1: Seq<Rec>,
    l2: Seq<Rec>,
    n0: NodeSt<()>,
    wire: Set<Append>,
    net: Set<Net>,
    now: nat,
    done: Set<(nat, nat)>,
) -> bool {
    &&& s.store.dom() == Set::empty().insert(0nat).insert(1nat).insert(2nat)
    &&& stored(s.store[0], l0)
    &&& stored(s.store[1], l1)
    &&& stored(s.store[2], l2)
    &&& s.nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n0)
    &&& s.wire == wire
    &&& s.net == net
    &&& s.now == now
    &&& s.done == done
    &&& s.lease_rec == Map::empty().insert(0nat, (100int, 2nat))
    &&& s.ver2 == 0
    &&& s.sealed == Map::<nat, bool>::empty()
}

// =====================================================================================
// The main run (ZoneFollowers, one node). wK is the state after step K.
// =====================================================================================

// ---- setup: node 0 takes c, revokes and renews its own lease, and takes actors 0 and 2

#[verifier::opaque]
pub open spec fn w1() -> State<()> { acquire_state(mc(), w0(), 0, 1) }                      // Acquire(0, 1): c
#[verifier::opaque]
pub open spec fn w2() -> State<()> {                                                         // Recover(0, 1)
    with_act(w1(), 0, 1, ActSt { role: Role::Holder, loaded: true, view: g_load(w1(), 0, 1), disk: g_load(w1(), 0, 1), ..act(w1(), 0, 1) })
}
#[verifier::opaque]
pub open spec fn w3() -> State<()> {                                                         // LapseScan(0, 0, 0)
    with_node(
        State { lease_rec: w2().lease_rec.insert(0nat, (w2().lease_rec[0].0, g_revoke(w2().lease_rec[0].1))), ..w2() },
        0,
        NodeSt { lapsed: w2().nodes[0].lapsed.insert((0nat, 0nat)), ..w2().nodes[0] },
    )
}
#[verifier::opaque]
pub open spec fn w4() -> State<()> {                                                         // Renew(0): after the revoke, G-CATCHUP
    with_net(with_node(w3(), 0, NodeSt { renewing: Some((100int, 1nat)), ..w3().nodes[0] }), Net::RenewReq(0, 100, 1))
}
#[verifier::opaque]
pub open spec fn w5() -> State<()> {                                                         // StoreRenew(0, 100, 1): delivered
    let s1 = State { lease_rec: w4().lease_rec.insert(0nat, (100int, 2nat)), ..w4() };
    with_node(s1, 0, NodeSt { lease: 100, lease_w: 2, renewing: None, ..w4().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w6() -> State<()> { acquire_state(mc(), w5(), 0, 0) }                      // Acquire(0, 0)
#[verifier::opaque]
pub open spec fn w7() -> State<()> {                                                         // Recover(0, 0)
    with_act(w6(), 0, 0, ActSt { role: Role::Holder, loaded: true, view: g_load(w6(), 0, 0), disk: g_load(w6(), 0, 0), ..act(w6(), 0, 0) })
}
#[verifier::opaque]
pub open spec fn w8() -> State<()> { acquire_state(mc(), w7(), 0, 2) }                      // Acquire(0, 2)
#[verifier::opaque]
pub open spec fn w9() -> State<()> {                                                         // Recover(0, 2)
    with_act(w8(), 0, 2, ActSt { role: Role::Holder, loaded: true, view: g_load(w8(), 0, 2), disk: g_load(w8(), 0, 2), ..act(w8(), 0, 2) })
}

/// The actor state a takeover and a recovery from an empty log give.
pub open spec fn hx0() -> ActSt<()> { hx(Seq::empty(), None, None) }
pub open spec fn tk() -> ActSt<()> { ActSt { epoch: 1, role: Role::Recovering, inflight: None, pend: None, ..bact() } }

pub proof fn lemma_store_init(st: AStore<()>)
    requires
        st == init_store(mc()),
    ensures
        load_of(grant(st, Some(0nat))) == vw(Seq::empty()),
        stored(grant(st, Some(0nat)), Seq::empty()),
{
    let g = grant(st, Some(0nat));
    assert(g.log.subrange(0, 0) =~= Seq::<Rec>::empty());
}

pub proof fn pf_1()
    ensures
        next_step(mc(), w0(), w1(), Step::Acquire(0, 1)),
{
    reveal(w0);
    reveal(w1);
}

pub proof fn facts_w1()
    ensures
        w1().store == init_stores().insert(1nat, grant(init_store(mc()), Some(0nat))),
        w1().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, NodeSt { acts: acts3(bact(), tk(), bact()), ..bnode() }),
        w1().lease_rec == Map::empty().insert(0nat, (0int, 0nat)),
        w1().net == Set::<Net>::empty(),
        w1().now == 0,
{
    reveal(w0);
    reveal(w1);
    let s = w0();
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if b == 1 {
            grant(s.store[1], Some(0nat))
        } else if g_seal(mc(), s, 1, b) {
            grant(s.store[b], None)
        } else {
            s.store[b]
        },
    );
    assert(store2 =~= init_stores().insert(1nat, grant(init_store(mc()), Some(0nat))));
    lemma_acts1(bact(), bact(), bact(), tk());
    lemma_one_node(s.nodes, bnode(), NodeSt { acts: acts3(bact(), tk(), bact()), ..bnode() });
}

pub open spec fn gst() -> AStore<()> { grant(init_store(mc()), Some(0nat)) }

pub open spec fn n_setup(x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>) -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), x0, x1, x2)
}

pub open spec fn nt4() -> Set<Net> { Set::empty().insert(Net::RenewReq(0, 100, 1)) }

pub proof fn pf_2()
    ensures
        next_step(mc(), w1(), w2(), Step::Recover(0, 1, None)),
{
    reveal(w2);
    facts_w1();
    lemma_store_init(init_store(mc()));
    lemma_folds();
}

pub proof fn facts_w2()
    ensures
        w2().store == init_stores().insert(1nat, gst()),
        w2().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, NodeSt { acts: acts3(bact(), hx0(), bact()), ..bnode() }),
        w2().lease_rec == Map::empty().insert(0nat, (0int, 0nat)),
        w2().net == Set::<Net>::empty(),
        w2().now == 0,
{
    reveal(w2);
    facts_w1();
    lemma_store_init(init_store(mc()));
    lemma_acts1(bact(), tk(), bact(), hx0());
    lemma_one_node(w1().nodes, NodeSt { acts: acts3(bact(), tk(), bact()), ..bnode() }, NodeSt { acts: acts3(bact(), hx0(), bact()), ..bnode() });
}

pub proof fn pf_3()
    ensures
        next_step(mc(), w2(), w3(), Step::LapseScan(0, 0, 0)),
{
    reveal(w3);
    facts_w2();
    lemma_folds();
}

pub proof fn facts_w3()
    ensures
        w3().store == init_stores().insert(1nat, gst()),
        w3().nodes == Map::<nat, NodeSt<()>>::empty().insert(
            0nat,
            NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), ..bnode() },
        ),
        w3().lease_rec == Map::empty().insert(0nat, (0int, 1nat)),
        w3().net == Set::<Net>::empty(),
        w3().now == 0,
{
    reveal(w3);
    facts_w2();
    assert(w3().lease_rec =~= Map::empty().insert(0nat, (0int, 1nat)));
    lemma_one_node(
        w2().nodes,
        NodeSt { acts: acts3(bact(), hx0(), bact()), ..bnode() },
        NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), ..bnode() },
    );
}

pub proof fn pf_4()
    ensures
        next_step(mc(), w3(), w4(), Step::Renew(0)),
{
    reveal(w4);
    facts_w3();
    lemma_store_init(init_store(mc()));
    lemma_folds();
}

pub proof fn facts_w4()
    ensures
        w4().store == init_stores().insert(1nat, gst()),
        w4().nodes == Map::<nat, NodeSt<()>>::empty().insert(
            0nat,
            NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), renewing: Some((100int, 1nat)), ..bnode() },
        ),
        w4().lease_rec == Map::empty().insert(0nat, (0int, 1nat)),
        w4().net == nt4(),
        w4().now == 0,
{
    reveal(w4);
    facts_w3();
    lemma_one_node(
        w3().nodes,
        NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), ..bnode() },
        NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), renewing: Some((100int, 1nat)), ..bnode() },
    );
}

pub proof fn pf_5()
    ensures
        next_step(mc(), w4(), w5(), Step::StoreRenew(0, 100, 1, true)),
{
    reveal(w5);
    facts_w4();
}

pub proof fn facts_w5()
    ensures
        w5().store == init_stores().insert(1nat, gst()),
        w5().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n_setup(bact(), hx0(), bact())),
        w5().lease_rec == Map::empty().insert(0nat, (100int, 2nat)),
        w5().net == nt4(),
        w5().now == 0,
        w5().wire == Set::<Append>::empty(),
        w5().done == Set::<(nat, nat)>::empty(),
        w5().ver2 == 0,
        w5().sealed == Map::<nat, bool>::empty(),
{
    reveal(w0);
    reveal(w1);
    reveal(w2);
    reveal(w3);
    reveal(w4);
    reveal(w5);
    facts_w4();
    assert(w5().lease_rec =~= Map::empty().insert(0nat, (100int, 2nat)));
    lemma_one_node(
        w4().nodes,
        NodeSt { acts: acts3(bact(), hx0(), bact()), lapsed: Set::empty().insert((0nat, 0nat)), renewing: Some((100int, 1nat)), ..bnode() },
        n_setup(bact(), hx0(), bact()),
    );
}

pub proof fn pf_6()
    ensures
        next_step(mc(), w5(), w6(), Step::Acquire(0, 0)),
{
    reveal(w6);
    facts_w5();
}

pub proof fn facts_w6()
    ensures
        w6().store == init_stores().insert(1nat, gst()).insert(0nat, gst()),
        w6().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n_setup(tk(), hx0(), bact())),
        w6().lease_rec == Map::empty().insert(0nat, (100int, 2nat)),
        w6().net == nt4(),
        w6().now == 0,
        w6().wire == Set::<Append>::empty(),
        w6().done == Set::<(nat, nat)>::empty(),
        w6().ver2 == 0,
        w6().sealed == Map::<nat, bool>::empty(),
{
    reveal(w6);
    facts_w5();
    let s = w5();
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if b == 0 {
            grant(s.store[0], Some(0nat))
        } else if g_seal(mc(), s, 0, b) {
            grant(s.store[b], None)
        } else {
            s.store[b]
        },
    );
    assert(store2 =~= init_stores().insert(1nat, gst()).insert(0nat, gst()));
    lemma_acts0(bact(), hx0(), bact(), tk());
    lemma_one_node(s.nodes, n_setup(bact(), hx0(), bact()), n_setup(tk(), hx0(), bact()));
}

pub proof fn pf_7()
    ensures
        next_step(mc(), w6(), w7(), Step::Recover(0, 0, None)),
{
    reveal(w7);
    facts_w6();
    lemma_store_init(init_store(mc()));
    lemma_folds();
}

pub proof fn facts_w7()
    ensures
        w7().store == init_stores().insert(1nat, gst()).insert(0nat, gst()),
        w7().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n_setup(hx0(), hx0(), bact())),
        w7().lease_rec == Map::empty().insert(0nat, (100int, 2nat)),
        w7().net == nt4(),
        w7().now == 0,
        w7().wire == Set::<Append>::empty(),
        w7().done == Set::<(nat, nat)>::empty(),
        w7().ver2 == 0,
        w7().sealed == Map::<nat, bool>::empty(),
{
    reveal(w7);
    facts_w6();
    lemma_store_init(init_store(mc()));
    lemma_acts0(tk(), hx0(), bact(), hx0());
    lemma_one_node(w6().nodes, n_setup(tk(), hx0(), bact()), n_setup(hx0(), hx0(), bact()));
}

pub proof fn pf_8()
    ensures
        next_step(mc(), w7(), w8(), Step::Acquire(0, 2)),
{
    reveal(w8);
    facts_w7();
}

pub proof fn facts_w8()
    ensures
        w8().store == init_stores().insert(1nat, gst()).insert(0nat, gst()).insert(2nat, gst()),
        w8().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n_setup(hx0(), hx0(), tk())),
        w8().lease_rec == Map::empty().insert(0nat, (100int, 2nat)),
        w8().net == nt4(),
        w8().now == 0,
        w8().wire == Set::<Append>::empty(),
        w8().done == Set::<(nat, nat)>::empty(),
        w8().ver2 == 0,
        w8().sealed == Map::<nat, bool>::empty(),
{
    reveal(w8);
    facts_w7();
    let s = w7();
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if b == 2 {
            grant(s.store[2], Some(0nat))
        } else if g_seal(mc(), s, 2, b) {
            grant(s.store[b], None)
        } else {
            s.store[b]
        },
    );
    assert(store2 =~= init_stores().insert(1nat, gst()).insert(0nat, gst()).insert(2nat, gst()));
    lemma_acts2(hx0(), hx0(), bact(), tk());
    lemma_one_node(s.nodes, n_setup(hx0(), hx0(), bact()), n_setup(hx0(), hx0(), tk()));
}

pub proof fn pf_9()
    ensures
        next_step(mc(), w8(), w9(), Step::Recover(0, 2, None)),
{
    reveal(w9);
    facts_w8();
    lemma_store_init(init_store(mc()));
    lemma_folds();
}

pub proof fn facts_w9()
    ensures
        st_ok(w9(), l0_0(), l1_0(), l2_0(), n_setup(hx0(), hx0(), hx0()), Set::empty(), nt4(), 0, Set::empty()),
{
    reveal(w9);
    facts_w8();
    lemma_store_init(init_store(mc()));
    lemma_acts2(hx0(), hx0(), tk(), hx0());
    lemma_one_node(w8().nodes, n_setup(hx0(), hx0(), tk()), n_setup(hx0(), hx0(), hx0()));
    assert(w9().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

// ---- a message from actor 0 to itself, and an outside call on actor 2

#[verifier::opaque]
pub open spec fn w10() -> State<()> { staged(w9(), 0, 0, act(w9(), 0, 0), r00()) }           // Request(0, 0, k0, Send(0, Arm(5, 0)))
#[verifier::opaque]
pub open spec fn w11() -> State<()> { staged(w10(), 0, 2, act(w10(), 0, 2), r20()) }         // Request(0, 2, k5, Call(4, 0))
#[verifier::opaque]
pub open spec fn w12() -> State<()> { flush_state(w11(), 0, ap1().parts) }                   // Flush(0): a batch of two actors
#[verifier::opaque]
pub open spec fn w13() -> State<()> { sr_state(w12(), ap1(), true) }                         // StoreReceive: both land, both confirmed

pub proof fn pf_10()
    ensures
        next_step(mc(), w9(), w10(), Step::Request(0, 0, 0, op_s0(), 0, ReqBranch::Commit)),
{
    reveal(w10);
    facts_w9();
    lemma_folds();
}

pub proof fn facts_w10()
    ensures
        st_ok(
            w10(),
            l0_0(),
            l1_0(),
            l2_0(),
            nd(Set::empty().insert(qp(0, 0, r00())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
                hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0()),
            Set::empty(),
            nt4(),
            0,
            Set::empty(),
        ),
{
    reveal(w10);
    facts_w9();
    lemma_folds();
    lemma_acts0(hx0(), hx0(), hx0(), hx(l0_0(), Some((0nat, r00())), None));
    lemma_one_node(w9().nodes, n_setup(hx0(), hx0(), hx0()),
        nd(Set::empty().insert(qp(0, 0, r00())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
            hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0()));
}

pub open spec fn nd11() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 0, r00())).insert(qp(2, 0, r20())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(),
        Set::empty(), hx(l0_0(), Some((0nat, r00())), None), hx0(), hx(l2_0(), Some((0nat, r20())), None))
}

pub proof fn pf_11()
    ensures
        next_step(mc(), w10(), w11(), Step::Request(0, 2, 5, Op::Call(4, 0), 0, ReqBranch::Commit)),
{
    reveal(w11);
    facts_w10();
    lemma_folds();
}

pub proof fn facts_w11()
    ensures
        st_ok(w11(), l0_0(), l1_0(), l2_0(), nd11(), Set::empty(), nt4(), 0, Set::empty()),
{
    reveal(w11);
    facts_w10();
    lemma_folds();
    lemma_acts2(hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0(), hx(l2_0(), Some((0nat, r20())), None));
    lemma_one_node(w10().nodes,
        nd(Set::empty().insert(qp(0, 0, r00())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
            hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0()),
        nd11());
}

pub open spec fn nd12() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), hx(l0_0(), Some((0nat, r00())), None),
        hx0(), hx(l2_0(), Some((0nat, r20())), None))
}

pub proof fn pf_12()
    ensures
        next_step(mc(), w11(), w12(), Step::Flush(0, ap1().parts)),
{
    reveal(w12);
    facts_w11();
    assert(ap1().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn facts_w12()
    ensures
        st_ok(w12(), l0_0(), l1_0(), l2_0(), nd12(), Set::empty().insert(ap1()), nt4(), 0, Set::empty()),
{
    reveal(w12);
    facts_w11();
    let parts = ap1().parts;
    assert(nd11().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w11().nodes, nd11(), nd12());
}

pub open spec fn nd13() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), hx(l0_1(), None, None), hx0(),
        hx(l2_1(), None, None))
}

pub proof fn pf_13()
    ensures
        next_step(mc(), w12(), w13(), Step::StoreReceive(ap1(), true)),
{
    reveal(w13);
    facts_w12();
}

pub proof fn facts_w13()
    ensures
        st_ok(w13(), l0_1(), l1_0(), l2_1(), nd13(), Set::empty().insert(ap1()), nt4(), 0, Set::empty()),
{
    reveal(w13);
    facts_w12();
    let s = w12();
    let w = ap1();
    lemma_sr2(s, w, true, 0, qp(0, 0, r00()), 2, qp(2, 0, r20()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_1(), None, None), hx0(), hx(l2_1(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt4());
    lemma_one_node(s.nodes, nd12(), nd13());
    assert(w13().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

// ---- deliver, decide, answer again from the index, journal the outcome; the call's first attempt

pub open spec fn nt14() -> Set<Net> { nt4().insert(Net::Msg(m0())) }
pub open spec fn nt18() -> Set<Net> { nt14().insert(Net::MsgReply(m0(), true)) }
pub open spec fn nt21() -> Set<Net> { nt18().insert(Net::CallReq(0, 5, 1)) }
pub open spec fn nt27() -> Set<Net> { nt21().insert(Net::StatusReq(0, 5, 1)) }
pub open spec fn nt29() -> Set<Net> { nt27().insert(Net::StatusAns(5, 1, StatusRes::Failed)) }
pub open spec fn nt30() -> Set<Net> { nt29().insert(Net::StatusAns(5, 1, StatusRes::Done)) }
pub open spec fn wr1() -> Set<Append> { Set::empty().insert(ap1()) }
pub open spec fn wr2() -> Set<Append> { wr1().insert(ap2()) }
pub open spec fn wr3() -> Set<Append> { wr2().insert(ap3()) }
pub open spec fn wr4() -> Set<Append> { wr3().insert(ap4()) }
pub open spec fn bg1() -> Set<(nat, nat, nat)> { Set::empty().insert((2nat, 0nat, 1nat)) }
pub open spec fn qr1() -> Map<(nat, nat), nat> { Map::empty().insert((2nat, 0nat), 1nat) }
pub open spec fn dn1() -> Set<(nat, nat)> { Set::empty().insert((0nat, 5nat)) }

#[verifier::opaque]
pub open spec fn w14() -> State<()> { with_net(w13(), Net::Msg(m0())) }                     // Deliver(0, 0, m0)
#[verifier::opaque]
pub open spec fn w15() -> State<()> { staged(w14(), 0, 0, act(w14(), 0, 0), r01()) }         // Receive(0, 0, m0): Apply
#[verifier::opaque]
pub open spec fn w16() -> State<()> { staged(w15(), 0, 2, act(w15(), 0, 2), r21()) }         // Begin(0, 2, q0): attempt 1
#[verifier::opaque]
pub open spec fn w17() -> State<()> { flush_state(w16(), 0, ap2().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w18() -> State<()> { sr_state(w17(), ap2(), true) }                         // StoreReceive: MsgReply, began
#[verifier::opaque]
pub open spec fn w19() -> State<()> {                                                        // Receive(0, 0, m0) again: G-MDEDUP
    with_answer(with_net(w18(), Net::MsgReply(m0(), true)), Some(Answer::MsgReply(0, m0(), true, 1)))
}
#[verifier::opaque]
pub open spec fn w20() -> State<()> { staged(w19(), 0, 0, act(w19(), 0, 0), r02()) }         // ReceiveReply(0, 0, m0, applied)
#[verifier::opaque]
pub open spec fn w21() -> State<()> {                                                        // SendCall(0, 2, q0, 1)
    let nd = w20().nodes[0];
    with_net(
        with_node(w20(), 0, NodeSt { began: nd.began.remove((2nat, 0nat, 1nat)), called: nd.called.insert((2nat, 0nat, 1nat)), ..nd }),
        Net::CallReq(0, 5, 1),
    )
}
#[verifier::opaque]
pub open spec fn w22() -> State<()> { perform_state(mc(), w21(), 0, 5) }                     // Perform(0, key 5, 1): no reply
#[verifier::opaque]
pub open spec fn w23() -> State<()> { staged(w22(), 0, 2, act(w22(), 0, 2), r22()) }         // EndCall(0, 2, q0, 1, unknown)
#[verifier::opaque]
pub open spec fn w24() -> State<()> { flush_state(w23(), 0, ap3().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w25() -> State<()> { sr_state(w24(), ap3(), true) }                         // StoreReceive
#[verifier::opaque]
pub open spec fn w26() -> State<()> { staged(w25(), 0, 0, act(w25(), 0, 0), r03()) }         // StartFire(0, 0, arming 1)
#[verifier::opaque]
pub open spec fn w27() -> State<()> { with_net(w26(), Net::StatusReq(0, 5, 1)) }            // Query(0, 2, q0)
#[verifier::opaque]
pub open spec fn w28() -> State<()> {                                                        // QueryTimeout(0, 2, q0)
    with_node(w27(), 0, NodeSt { queried: w27().nodes[0].queried.insert((2nat, 0nat), 1nat), ..w27().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w29() -> State<()> { with_net(w28(), Net::StatusAns(5, 1, StatusRes::Failed)) }  // AnswerStatus: failed
#[verifier::opaque]
pub open spec fn w30() -> State<()> { with_net(w29(), Net::StatusAns(5, 1, StatusRes::Done)) }    // AnswerStatus: done
#[verifier::opaque]
pub open spec fn w31() -> State<()> {                                                        // GotStatus(0, 2, q0, failed)
    with_node(w30(), 0, NodeSt { queried: w30().nodes[0].queried.insert((2nat, 0nat), 1nat), ..w30().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w32() -> State<()> { staged(w31(), 0, 2, act(w31(), 0, 2), r23()) }         // GotStatus(0, 2, q0, done): Settle
#[verifier::opaque]
pub open spec fn w33() -> State<()> { flush_state(w32(), 0, ap4().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w34() -> State<()> { sr_state(w33(), ap4(), true) }                         // StoreReceive

pub proof fn pf_14()
    ensures
        next_step(mc(), w13(), w14(), Step::Deliver(0, 0, m0())),
{
    reveal(w14);
    facts_w13();
    lemma_folds();
}

pub proof fn facts_w14()
    ensures
        st_ok(w14(), l0_1(), l1_0(), l2_1(), nd13(), wr1(), nt14(), 0, Set::empty()),
{
    reveal(w14);
    facts_w13();
}

pub open spec fn nd15() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 1, r01())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
        hx(l0_1(), Some((1nat, r01())), None), hx0(), hx(l2_1(), None, None))
}

pub proof fn pf_15()
    ensures
        next_step(mc(), w14(), w15(), Step::Receive(0, 0, m0())),
{
    reveal(w15);
    facts_w14();
    lemma_folds();
}

pub proof fn facts_w15()
    ensures
        st_ok(w15(), l0_1(), l1_0(), l2_1(), nd15(), wr1(), nt14(), 0, Set::empty()),
{
    reveal(w15);
    facts_w14();
    lemma_folds();
    lemma_acts0(hx(l0_1(), None, None), hx0(), hx(l2_1(), None, None), hx(l0_1(), Some((1nat, r01())), None));
    lemma_one_node(w14().nodes, nd13(), nd15());
}

pub open spec fn nd16() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 1, r01())).insert(qp(2, 1, r21())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(),
        Set::empty(), hx(l0_1(), Some((1nat, r01())), None), hx0(), hx(l2_1(), Some((1nat, r21())), None))
}

pub proof fn pf_16()
    ensures
        next_step(mc(), w15(), w16(), Step::Begin(0, 2, 0)),
{
    reveal(w16);
    facts_w15();
    lemma_folds();
}

pub proof fn facts_w16()
    ensures
        st_ok(w16(), l0_1(), l1_0(), l2_1(), nd16(), wr1(), nt14(), 0, Set::empty()),
{
    reveal(w16);
    facts_w15();
    lemma_folds();
    lemma_acts2(hx(l0_1(), Some((1nat, r01())), None), hx0(), hx(l2_1(), None, None), hx(l2_1(), Some((1nat, r21())), None));
    lemma_one_node(w15().nodes, nd15(), nd16());
}

pub open spec fn nd17() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), hx(l0_1(), Some((1nat, r01())), None),
        hx0(), hx(l2_1(), Some((1nat, r21())), None))
}

pub proof fn pf_17()
    ensures
        next_step(mc(), w16(), w17(), Step::Flush(0, ap2().parts)),
{
    reveal(w17);
    facts_w16();
    assert(ap2().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn facts_w17()
    ensures
        st_ok(w17(), l0_1(), l1_0(), l2_1(), nd17(), wr2(), nt14(), 0, Set::empty()),
{
    reveal(w17);
    facts_w16();
    let parts = ap2().parts;
    assert(nd16().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w16().nodes, nd16(), nd17());
}

pub open spec fn nd18() -> NodeSt<()> {
    nd(Set::empty(), 0, bg1(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), hx(l0_2(), None, None), hx0(),
        hx(l2_2(), None, None))
}

pub proof fn pf_18()
    ensures
        next_step(mc(), w17(), w18(), Step::StoreReceive(ap2(), true)),
{
    reveal(w18);
    facts_w17();
}

pub proof fn facts_w18()
    ensures
        st_ok(w18(), l0_2(), l1_0(), l2_2(), nd18(), wr2(), nt18(), 0, Set::empty()),
        w18().answers.contains(Answer::MsgReply(0, m0(), true, 1)),
{
    reveal(w18);
    facts_w17();
    let s = w17();
    let w = ap2();
    lemma_sr2(s, w, true, 0, qp(0, 1, r01()), 2, qp(2, 1, r21()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_2(), None, None), hx0(), hx(l2_2(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= bg1());
    assert(s.net.union(sr_net(s, w, true)) =~= nt18());
    lemma_one_node(s.nodes, nd17(), nd18());
    assert(w18().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
    assert(sr_confirmed(s, w, true, 0));
    assert(w.parts.dom().filter(|b: nat| sr_confirmed(s, w, true, b)).contains(0nat));
    assert(sr_answers(s, w, true).contains(answer_of(0, w.parts[0].p, w.parts[0].r)->0));
}

pub proof fn pf_19()
    ensures
        next_step(mc(), w18(), w19(), Step::Receive(0, 0, m0())),
{
    reveal(w19);
    facts_w18();
    lemma_folds();
    assert(l0_2()[1] == r01());
}

pub proof fn facts_w19()
    ensures
        st_ok(w19(), l0_2(), l1_0(), l2_2(), nd18(), wr2(), nt18(), 0, Set::empty()),
{
    reveal(w19);
    facts_w18();
    assert(nt18().insert(Net::MsgReply(m0(), true)) =~= nt18());
}

pub open spec fn nd20() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 2, r02())), 0, bg1(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
        hx(l0_2(), Some((2nat, r02())), None), hx0(), hx(l2_2(), None, None))
}

pub proof fn pf_20()
    ensures
        next_step(mc(), w19(), w20(), Step::ReceiveReply(0, 0, m0(), true)),
{
    reveal(w20);
    facts_w19();
    lemma_folds();
}

pub proof fn facts_w20()
    ensures
        st_ok(w20(), l0_2(), l1_0(), l2_2(), nd20(), wr2(), nt18(), 0, Set::empty()),
{
    reveal(w20);
    facts_w19();
    lemma_folds();
    lemma_acts0(hx(l0_2(), None, None), hx0(), hx(l2_2(), None, None), hx(l0_2(), Some((2nat, r02())), None));
    lemma_one_node(w19().nodes, nd18(), nd20());
}

pub open spec fn nd21() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 2, r02())), 0, Set::empty(), bg1(), Set::empty(), Map::empty(), Set::empty(),
        hx(l0_2(), Some((2nat, r02())), None), hx0(), hx(l2_2(), None, None))
}

pub proof fn pf_21()
    ensures
        next_step(mc(), w20(), w21(), Step::SendCall(0, 2, 0, 1)),
{
    reveal(w21);
    facts_w20();
    lemma_folds();
}

pub proof fn facts_w21()
    ensures
        st_ok(w21(), l0_2(), l1_0(), l2_2(), nd21(), wr2(), nt21(), 0, Set::empty()),
{
    reveal(w21);
    facts_w20();
    assert(bg1().remove((2nat, 0nat, 1nat)) =~= Set::<(nat, nat, nat)>::empty());
    assert(Set::<(nat, nat, nat)>::empty().insert((2nat, 0nat, 1nat)) == bg1());
    lemma_one_node(w20().nodes, nd20(), nd21());
}

pub proof fn pf_22()
    ensures
        next_step(mc(), w21(), w22(), Step::Perform(0, 5, 1, PerformBranch::Silent)),
{
    reveal(w22);
    facts_w21();
}

pub proof fn facts_w22()
    ensures
        st_ok(w22(), l0_2(), l1_0(), l2_2(), nd21(), wr2(), nt21(), 0, dn1()),
{
    reveal(w22);
    facts_w21();
}

pub open spec fn nd23() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 2, r02())).insert(qp(2, 2, r22())), 0, Set::empty(), bg1(), Set::empty(), Map::empty(),
        Set::empty(), hx(l0_2(), Some((2nat, r02())), None), hx0(), hx(l2_2(), Some((2nat, r22())), None))
}

pub proof fn pf_23()
    ensures
        next_step(mc(), w22(), w23(), Step::EndCall(0, 2, 0, 1, CallRes::Unknown)),
{
    reveal(w23);
    facts_w22();
    lemma_folds();
    assert forall|r2: CallRes| !#[trigger] nt21().contains(Net::CallAns(5, 1, r2)) by {}
}

pub proof fn facts_w23()
    ensures
        st_ok(w23(), l0_2(), l1_0(), l2_2(), nd23(), wr2(), nt21(), 0, dn1()),
{
    reveal(w23);
    facts_w22();
    lemma_folds();
    lemma_acts2(hx(l0_2(), Some((2nat, r02())), None), hx0(), hx(l2_2(), None, None), hx(l2_2(), Some((2nat, r22())), None));
    lemma_one_node(w22().nodes, nd21(), nd23());
}

pub open spec fn nd24() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), bg1(), Set::empty(), Map::empty(), Set::empty(), hx(l0_2(), Some((2nat, r02())), None),
        hx0(), hx(l2_2(), Some((2nat, r22())), None))
}

pub proof fn pf_24()
    ensures
        next_step(mc(), w23(), w24(), Step::Flush(0, ap3().parts)),
{
    reveal(w24);
    facts_w23();
    assert(ap3().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn facts_w24()
    ensures
        st_ok(w24(), l0_2(), l1_0(), l2_2(), nd24(), wr3(), nt21(), 0, dn1()),
{
    reveal(w24);
    facts_w23();
    let parts = ap3().parts;
    assert(nd23().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w23().nodes, nd23(), nd24());
}

pub open spec fn nd25() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), bg1(), Set::empty(), Map::empty(), Set::empty(), hx(l0_3(), None, None), hx0(),
        hx(l2_3(), None, None))
}

pub proof fn pf_25()
    ensures
        next_step(mc(), w24(), w25(), Step::StoreReceive(ap3(), true)),
{
    reveal(w25);
    facts_w24();
}

pub proof fn facts_w25()
    ensures
        st_ok(w25(), l0_3(), l1_0(), l2_3(), nd25(), wr3(), nt21(), 0, dn1()),
{
    reveal(w25);
    facts_w24();
    let s = w24();
    let w = ap3();
    lemma_sr2(s, w, true, 0, qp(0, 2, r02()), 2, qp(2, 2, r22()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_3(), None, None), hx0(), hx(l2_3(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt21());
    lemma_one_node(s.nodes, nd24(), nd25());
    assert(w25().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub open spec fn nd26() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 3, r03())), 0, Set::empty(), bg1(), Set::empty(), Map::empty(), Set::empty(),
        hx(l0_3(), Some((3nat, r03())), None), hx0(), hx(l2_3(), None, None))
}

pub proof fn pf_26()
    ensures
        next_step(mc(), w25(), w26(), Step::StartFire(0, 0, 1, true)),
{
    reveal(w26);
    facts_w25();
    lemma_folds();
}

pub proof fn facts_w26()
    ensures
        st_ok(w26(), l0_3(), l1_0(), l2_3(), nd26(), wr3(), nt21(), 0, dn1()),
{
    reveal(w26);
    facts_w25();
    lemma_folds();
    lemma_acts0(hx(l0_3(), None, None), hx0(), hx(l2_3(), None, None), hx(l0_3(), Some((3nat, r03())), None));
    lemma_one_node(w25().nodes, nd25(), nd26());
}

pub proof fn pf_27()
    ensures
        next_step(mc(), w26(), w27(), Step::Query(0, 2, 0)),
{
    reveal(w27);
    facts_w26();
    lemma_folds();
}

pub proof fn facts_w27()
    ensures
        st_ok(w27(), l0_3(), l1_0(), l2_3(), nd26(), wr3(), nt27(), 0, dn1()),
{
    reveal(w27);
    facts_w26();
}

pub open spec fn nd28() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 3, r03())), 0, Set::empty(), bg1(), Set::empty(), qr1(), Set::empty(),
        hx(l0_3(), Some((3nat, r03())), None), hx0(), hx(l2_3(), None, None))
}

pub proof fn pf_28()
    ensures
        next_step(mc(), w27(), w28(), Step::QueryTimeout(0, 2, 0)),
{
    reveal(w28);
    facts_w27();
    lemma_folds();
}

pub proof fn facts_w28()
    ensures
        st_ok(w28(), l0_3(), l1_0(), l2_3(), nd28(), wr3(), nt27(), 0, dn1()),
{
    reveal(w28);
    facts_w27();
    lemma_one_node(w27().nodes, nd26(), nd28());
}

pub proof fn pf_29()
    ensures
        next_step(mc(), w28(), w29(), Step::AnswerStatus(0, 5, 1, StatusBranch::Failed)),
{
    reveal(w29);
    facts_w28();
}

pub proof fn facts_w29()
    ensures
        st_ok(w29(), l0_3(), l1_0(), l2_3(), nd28(), wr3(), nt29(), 0, dn1()),
{
    reveal(w29);
    facts_w28();
}

pub proof fn pf_30()
    ensures
        next_step(mc(), w29(), w30(), Step::AnswerStatus(0, 5, 1, StatusBranch::Truthful)),
{
    reveal(w30);
    facts_w29();
}

pub proof fn facts_w30()
    ensures
        st_ok(w30(), l0_3(), l1_0(), l2_3(), nd28(), wr3(), nt30(), 0, dn1()),
{
    reveal(w30);
    facts_w29();
}

pub proof fn pf_31()
    ensures
        next_step(mc(), w30(), w31(), Step::GotStatus(0, 2, 0, StatusRes::Failed)),
{
    reveal(w31);
    facts_w30();
    lemma_folds();
}

pub proof fn facts_w31()
    ensures
        st_ok(w31(), l0_3(), l1_0(), l2_3(), nd28(), wr3(), nt30(), 0, dn1()),
{
    reveal(w31);
    facts_w30();
    assert(qr1().insert((2nat, 0nat), 1nat) =~= qr1());
    lemma_one_node(w30().nodes, nd28(), nd28());
}

pub open spec fn nd32() -> NodeSt<()> {
    nd(Set::empty().insert(qp(0, 3, r03())).insert(qp(2, 3, r23())), 0, Set::empty(), bg1(), Set::empty(), qr1(), Set::empty(),
        hx(l0_3(), Some((3nat, r03())), None), hx0(), hx(l2_3(), Some((3nat, r23())), None))
}

pub proof fn pf_32()
    ensures
        next_step(mc(), w31(), w32(), Step::GotStatus(0, 2, 0, StatusRes::Done)),
{
    reveal(w32);
    facts_w31();
    lemma_folds();
}

pub proof fn facts_w32()
    ensures
        st_ok(w32(), l0_3(), l1_0(), l2_3(), nd32(), wr3(), nt30(), 0, dn1()),
{
    reveal(w32);
    facts_w31();
    lemma_folds();
    lemma_acts2(hx(l0_3(), Some((3nat, r03())), None), hx0(), hx(l2_3(), None, None), hx(l2_3(), Some((3nat, r23())), None));
    lemma_one_node(w31().nodes, nd28(), nd32());
}

pub open spec fn nd33() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), bg1(), Set::empty(), qr1(), Set::empty(), hx(l0_3(), Some((3nat, r03())), None), hx0(),
        hx(l2_3(), Some((3nat, r23())), None))
}

pub proof fn pf_33()
    ensures
        next_step(mc(), w32(), w33(), Step::Flush(0, ap4().parts)),
{
    reveal(w33);
    facts_w32();
    assert(ap4().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn facts_w33()
    ensures
        st_ok(w33(), l0_3(), l1_0(), l2_3(), nd33(), wr4(), nt30(), 0, dn1()),
{
    reveal(w33);
    facts_w32();
    let parts = ap4().parts;
    assert(nd32().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w32().nodes, nd32(), nd33());
}

pub open spec fn nd34() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), bg1(), Set::empty(), qr1(), Set::empty(), hx(l0_4(), None, None), hx0(),
        hx(l2_4(), None, None))
}

pub proof fn pf_34()
    ensures
        next_step(mc(), w33(), w34(), Step::StoreReceive(ap4(), true)),
{
    reveal(w34);
    facts_w33();
}

pub proof fn facts_w34()
    ensures
        st_ok(w34(), l0_4(), l1_0(), l2_4(), nd34(), wr4(), nt30(), 0, dn1()),
{
    reveal(w34);
    facts_w33();
    let s = w33();
    let w = ap4();
    lemma_sr2(s, w, true, 0, qp(0, 3, r03()), 2, qp(2, 3, r23()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_4(), None, None), hx0(), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt30());
    lemma_one_node(s.nodes, nd33(), nd34());
    assert(w34().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

// ---- claims: a granted claim carried by a Spend and bound; a granted claim the app refuses at
// GotClaim, then abandoned by its actor and released by c

pub open spec fn pend1() -> Pend { Pend { ck: ck1(), k: 1, op: Op::Spend(7, 9), who: 0 } }
pub open spec fn pend2() -> Pend { Pend { ck: ck2(), k: 2, op: Op::Spend(7, 8), who: 0 } }
pub open spec fn nt35() -> Set<Net> { nt30().insert(Net::ClaimReq(ck1(), 0, 1, 9)) }
pub open spec fn nt41() -> Set<Net> { nt35().insert(Net::ClaimAns(ck1(), ClaimRes::Granted)) }
pub open spec fn nt43() -> Set<Net> { nt41().insert(Net::Check(ck1(), 0)) }
pub open spec fn nt46() -> Set<Net> { nt43().insert(Net::CheckAns(ck1(), true)) }
pub open spec fn nt48() -> Set<Net> { nt46().insert(Net::ClaimReq(ck2(), 0, 1, 8)) }
pub open spec fn nt53() -> Set<Net> { nt48().insert(Net::ClaimAns(ck2(), ClaimRes::Granted)) }
pub open spec fn nt56() -> Set<Net> { nt53().insert(Net::Check(ck2(), 0)) }
pub open spec fn nt59() -> Set<Net> { nt56().insert(Net::CheckAns(ck2(), false)) }
pub open spec fn wr5() -> Set<Append> { wr4().insert(ap5()) }
pub open spec fn wr6() -> Set<Append> { wr5().insert(ap6()) }
pub open spec fn wr7() -> Set<Append> { wr6().insert(ap7()) }
pub open spec fn wr8() -> Set<Append> { wr7().insert(ap8()) }
pub open spec fn wr9() -> Set<Append> { wr8().insert(ap9()) }
pub open spec fn wr10() -> Set<Append> { wr9().insert(ap10()) }

/// Node 0 in the claims phase: no outbox unless given, called {(2, 0, 1)}, queried {(2, 0): 1}.
pub open spec fn ndc(ob: Set<Part>, x0: ActSt<()>, x1: ActSt<()>, x2: ActSt<()>) -> NodeSt<()> {
    nd(ob, 0, Set::empty(), bg1(), Set::empty(), qr1(), Set::empty(), x0, x1, x2)
}

#[verifier::opaque]
pub open spec fn w35() -> State<()> {                                                        // Request(0, 0, k1, Spend(7, 9)): a claim
    with_net(with_act(w34(), 0, 0, ActSt { pend: Some(pend1()), ..act(w34(), 0, 0) }), Net::ClaimReq(ck1(), 0, 1, 9))
}
#[verifier::opaque]
pub open spec fn w36() -> State<()> { State { net: w35().net.remove(Net::ClaimReq(ck1(), 0, 1, 9)), ..w35() } }  // DropNet
#[verifier::opaque]
pub open spec fn w37() -> State<()> { with_net(w36(), Net::ClaimReq(ck1(), 0, 1, 9)) }      // ClaimResend(0, 0)
#[verifier::opaque]
pub open spec fn w38() -> State<()> { staged(w37(), 0, 1, act(w37(), 0, 1), r10()) }         // GrantClaim(0, c, ck1): Claim
#[verifier::opaque]
pub open spec fn w39() -> State<()> { flush_state(w38(), 0, ap5().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w40() -> State<()> { sr_state(w39(), ap5(), false) }                        // StoreReceive: lands, reply lost
#[verifier::opaque]
pub open spec fn w41() -> State<()> { sync_state(w40(), 0, 1) }                              // Sync(0, c): it landed; ClaimAns
#[verifier::opaque]
pub open spec fn w42() -> State<()> { staged(w41(), 0, 0, ActSt { pend: None, ..act(w41(), 0, 0) }, r04()) }  // GotClaim: Spend
#[verifier::opaque]
pub open spec fn w43() -> State<()> { with_net(w42(), Net::Check(ck1(), 0)) }               // AskCheck(0, c, ck1)
#[verifier::opaque]
pub open spec fn w44() -> State<()> { flush_state(w43(), 0, ap6().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w45() -> State<()> { sr_state(w44(), ap6(), true) }                         // StoreReceive: the Spend's receipt
#[verifier::opaque]
pub open spec fn w46() -> State<()> { with_net(w45(), Net::CheckAns(ck1(), true)) }         // AnswerCheck(0, 0, ck1): bound
#[verifier::opaque]
pub open spec fn w47() -> State<()> { staged(w46(), 0, 1, act(w46(), 0, 1), r11()) }         // SettleClaim(0, c, ck1, bound)
#[verifier::opaque]
pub open spec fn w48() -> State<()> {                                                        // Request(0, 0, k2, Spend(7, 8)): a claim
    with_net(with_act(w47(), 0, 0, ActSt { pend: Some(pend2()), ..act(w47(), 0, 0) }), Net::ClaimReq(ck2(), 0, 1, 8))
}
#[verifier::opaque]
pub open spec fn w49() -> State<()> { flush_state(w48(), 0, ap7().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w50() -> State<()> { sr_state(w49(), ap7(), true) }                         // StoreReceive: Bind
#[verifier::opaque]
pub open spec fn w51() -> State<()> { staged(w50(), 0, 1, act(w50(), 0, 1), r12()) }         // GrantClaim(0, c, ck2): Claim
#[verifier::opaque]
pub open spec fn w52() -> State<()> { flush_state(w51(), 0, ap8().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w53() -> State<()> { sr_state(w52(), ap8(), true) }                         // StoreReceive: ClaimAns(ck2, granted)
#[verifier::opaque]
pub open spec fn w54() -> State<()> {                                                        // GrantClaim(0, c, ck1) again: from the index
    with_answer(with_net(w53(), Net::ClaimAns(ck1(), ClaimRes::Granted)), Some(Answer::ClaimGranted(1, ck1(), 0)))
}
#[verifier::opaque]
pub open spec fn w55() -> State<()> { with_act(w54(), 0, 0, ActSt { pend: None, ..act(w54(), 0, 0) }) }  // GotClaim: refused
#[verifier::opaque]
pub open spec fn w56() -> State<()> { with_net(w55(), Net::Check(ck2(), 0)) }               // AskCheck(0, c, ck2)
#[verifier::opaque]
pub open spec fn w57() -> State<()> { staged(w56(), 0, 0, act(w56(), 0, 0), r05()) }         // AnswerCheck(0, 0, ck2): Abandon
#[verifier::opaque]
pub open spec fn w58() -> State<()> { flush_state(w57(), 0, ap9().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn w59() -> State<()> { sr_state(w58(), ap9(), true) }                         // StoreReceive: CheckAns(ck2, abandoned)
#[verifier::opaque]
pub open spec fn w60() -> State<()> { staged(w59(), 0, 1, act(w59(), 0, 1), r13()) }         // SettleClaim(0, c, ck2, abandoned)
#[verifier::opaque]
pub open spec fn w61() -> State<()> {                                                        // AnswerCheck(0, 0, ck2) again: abandoned
    with_answer(with_net(w60(), Net::CheckAns(ck2(), false)), Some(Answer::Abandoned(0, ck2(), 5)))
}
#[verifier::opaque]
pub open spec fn w62() -> State<()> { flush_state(w61(), 0, ap10().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn w63() -> State<()> { sr_state(w62(), ap10(), true) }                        // StoreReceive: Release

pub proof fn pf_35()
    ensures
        next_step(mc(), w34(), w35(), Step::Request(0, 0, 1, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)),
{
    reveal(w35);
    facts_w34();
    lemma_folds();
}

pub proof fn facts_w35()
    ensures
        st_ok(w35(), l0_4(), l1_0(), l2_4(), ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None)), wr4(),
            nt35(), 0, dn1()),
{
    reveal(w35);
    facts_w34();
    lemma_acts0(hx(l0_4(), None, None), hx0(), hx(l2_4(), None, None), hx(l0_4(), None, Some(pend1())));
    lemma_one_node(w34().nodes, nd34(), ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None)));
}

pub proof fn pf_36()
    ensures
        next_step(mc(), w35(), w36(), Step::DropNet(Net::ClaimReq(ck1(), 0, 1, 9))),
{
    reveal(w36);
    facts_w35();
}

pub proof fn facts_w36()
    ensures
        st_ok(w36(), l0_4(), l1_0(), l2_4(), ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None)), wr4(),
            nt30(), 0, dn1()),
{
    reveal(w36);
    facts_w35();
    assert(nt35().remove(Net::ClaimReq(ck1(), 0, 1, 9)) =~= nt30());
}

pub proof fn pf_37()
    ensures
        next_step(mc(), w36(), w37(), Step::ClaimResend(0, 0)),
{
    reveal(w37);
    facts_w36();
}

pub proof fn facts_w37()
    ensures
        st_ok(w37(), l0_4(), l1_0(), l2_4(), ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None)), wr4(),
            nt35(), 0, dn1()),
{
    reveal(w37);
    facts_w36();
}

pub open spec fn nd38() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(1, 0, r10())), hx(l0_4(), None, Some(pend1())), hx(l1_0(), Some((0nat, r10())), None), hx(l2_4(), None, None))
}

pub proof fn pf_38()
    ensures
        next_step(mc(), w37(), w38(), Step::GrantClaim(0, 1, ck1(), 0, 9)),
{
    reveal(w38);
    facts_w37();
    lemma_folds();
}

pub proof fn facts_w38()
    ensures
        st_ok(w38(), l0_4(), l1_0(), l2_4(), nd38(), wr4(), nt35(), 0, dn1()),
{
    reveal(w38);
    facts_w37();
    lemma_acts1(hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None), hx(l1_0(), Some((0nat, r10())), None));
    lemma_one_node(w37().nodes, ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx0(), hx(l2_4(), None, None)), nd38());
}

pub open spec fn nd39() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx(l1_0(), Some((0nat, r10())), None), hx(l2_4(), None, None))
}

pub proof fn pf_39()
    ensures
        next_step(mc(), w38(), w39(), Step::Flush(0, ap5().parts)),
{
    reveal(w39);
    facts_w38();
    assert(ap5().parts.dom() =~= Set::empty().insert(1nat));
}

pub proof fn facts_w39()
    ensures
        st_ok(w39(), l0_4(), l1_0(), l2_4(), nd39(), wr5(), nt35(), 0, dn1()),
{
    reveal(w39);
    facts_w38();
    let parts = ap5().parts;
    assert(nd38().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w38().nodes, nd38(), nd39());
}

pub proof fn pf_40()
    ensures
        next_step(mc(), w39(), w40(), Step::StoreReceive(ap5(), false)),
{
    reveal(w40);
    facts_w39();
}

pub proof fn facts_w40()
    ensures
        st_ok(w40(), l0_4(), l1_1(), l2_4(), nd39(), wr5(), nt35(), 0, dn1()),
{
    reveal(w40);
    facts_w39();
    let s = w39();
    let w = ap5();
    lemma_sr1_lost(s, w, 1, qp(1, 0, r10()));
    assert(sr_acts(s, w, false) =~= s.nodes[0].acts);
    assert(s.nodes[0].began.union(sr_began(s, w, false)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, false)) =~= nt35());
    lemma_one_node(s.nodes, nd39(), nd39());
    assert(w40().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub open spec fn nd41() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_4(), None, Some(pend1())), hx(l1_1(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_41()
    ensures
        next_step(mc(), w40(), w41(), Step::Sync(0, 1)),
{
    reveal(w41);
    facts_w40();
}

pub proof fn facts_w41()
    ensures
        st_ok(w41(), l0_4(), l1_1(), l2_4(), nd41(), wr5(), nt41(), 0, dn1()),
        w41().answers.contains(Answer::ClaimGranted(1, ck1(), 0)),
{
    reveal(w41);
    facts_w40();
    let s = w40();
    assert(s.store[1].log.subrange(0, 1) =~= l1_1());
    assert(load_of(s.store[1]) == vw(l1_1()));
    let y = ActSt { view: vw(l1_1()), disk: vw(l1_1()), inflight: None, ..hx(l1_0(), Some((0nat, r10())), None) };
    assert(y == hx(l1_1(), None, None));
    lemma_acts1(hx(l0_4(), None, Some(pend1())), hx(l1_0(), Some((0nat, r10())), None), hx(l2_4(), None, None), hx(l1_1(), None, None));
    lemma_one_node(s.nodes, nd39(), nd41());
}

pub open spec fn nd42() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(0, 4, r04())), hx(l0_4(), Some((4nat, r04())), None), hx(l1_1(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_42()
    ensures
        next_step(mc(), w41(), w42(), Step::GotClaim(0, 0, ClaimRes::Granted)),
{
    reveal(w42);
    facts_w41();
    lemma_folds();
}

pub proof fn facts_w42()
    ensures
        st_ok(w42(), l0_4(), l1_1(), l2_4(), nd42(), wr5(), nt41(), 0, dn1()),
{
    reveal(w42);
    facts_w41();
    lemma_acts0(hx(l0_4(), None, Some(pend1())), hx(l1_1(), None, None), hx(l2_4(), None, None), hx(l0_4(), Some((4nat, r04())), None));
    lemma_one_node(w41().nodes, nd41(), nd42());
}

pub proof fn pf_43()
    ensures
        next_step(mc(), w42(), w43(), Step::AskCheck(0, 1, ck1(), 0, 9)),
{
    reveal(w43);
    facts_w42();
    lemma_folds();
}

pub proof fn facts_w43()
    ensures
        st_ok(w43(), l0_4(), l1_1(), l2_4(), nd42(), wr5(), nt43(), 0, dn1()),
{
    reveal(w43);
    facts_w42();
}

pub open spec fn nd44() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_4(), Some((4nat, r04())), None), hx(l1_1(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_44()
    ensures
        next_step(mc(), w43(), w44(), Step::Flush(0, ap6().parts)),
{
    reveal(w44);
    facts_w43();
    assert(ap6().parts.dom() =~= Set::empty().insert(0nat));
}

pub proof fn facts_w44()
    ensures
        st_ok(w44(), l0_4(), l1_1(), l2_4(), nd44(), wr6(), nt43(), 0, dn1()),
{
    reveal(w44);
    facts_w43();
    let parts = ap6().parts;
    assert(nd42().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w43().nodes, nd42(), nd44());
}

pub open spec fn nd45() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, None), hx(l1_1(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_45()
    ensures
        next_step(mc(), w44(), w45(), Step::StoreReceive(ap6(), true)),
{
    reveal(w45);
    facts_w44();
}

pub proof fn facts_w45()
    ensures
        st_ok(w45(), l0_5(), l1_1(), l2_4(), nd45(), wr6(), nt43(), 0, dn1()),
{
    reveal(w45);
    facts_w44();
    let s = w44();
    let w = ap6();
    lemma_sr1(s, w, true, 0, qp(0, 4, r04()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_5(), None, None), hx(l1_1(), None, None), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt43());
    lemma_one_node(s.nodes, nd44(), nd45());
    assert(w45().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn pf_46()
    ensures
        next_step(mc(), w45(), w46(), Step::AnswerCheck(0, 0, ck1())),
{
    reveal(w46);
    facts_w45();
    lemma_folds();
}

pub proof fn facts_w46()
    ensures
        st_ok(w46(), l0_5(), l1_1(), l2_4(), nd45(), wr6(), nt46(), 0, dn1()),
{
    reveal(w46);
    facts_w45();
}

pub open spec fn nd47() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(1, 1, r11())), hx(l0_5(), None, None), hx(l1_1(), Some((1nat, r11())), None), hx(l2_4(), None, None))
}

pub proof fn pf_47()
    ensures
        next_step(mc(), w46(), w47(), Step::SettleClaim(0, 1, ck1(), true)),
{
    reveal(w47);
    facts_w46();
    lemma_folds();
    assert(f1_1().hold.contains_key(9) && claimed_by(f1_1().hold[9], ck1()));
}

pub proof fn facts_w47()
    ensures
        st_ok(w47(), l0_5(), l1_1(), l2_4(), nd47(), wr6(), nt46(), 0, dn1()),
{
    reveal(w47);
    facts_w46();
    lemma_acts1(hx(l0_5(), None, None), hx(l1_1(), None, None), hx(l2_4(), None, None), hx(l1_1(), Some((1nat, r11())), None));
    lemma_one_node(w46().nodes, nd45(), nd47());
}

pub open spec fn nd48() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(1, 1, r11())), hx(l0_5(), None, Some(pend2())), hx(l1_1(), Some((1nat, r11())), None), hx(l2_4(), None, None))
}

pub proof fn pf_48()
    ensures
        next_step(mc(), w47(), w48(), Step::Request(0, 0, 2, Op::Spend(7, 8), 0, ReqBranch::NeedsClaim)),
{
    reveal(w48);
    facts_w47();
    lemma_folds();
}

pub proof fn facts_w48()
    ensures
        st_ok(w48(), l0_5(), l1_1(), l2_4(), nd48(), wr6(), nt48(), 0, dn1()),
{
    reveal(w48);
    facts_w47();
    lemma_acts0(hx(l0_5(), None, None), hx(l1_1(), Some((1nat, r11())), None), hx(l2_4(), None, None), hx(l0_5(), None, Some(pend2())));
    lemma_one_node(w47().nodes, nd47(), nd48());
}

pub open spec fn nd49() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, Some(pend2())), hx(l1_1(), Some((1nat, r11())), None), hx(l2_4(), None, None))
}

pub proof fn pf_49()
    ensures
        next_step(mc(), w48(), w49(), Step::Flush(0, ap7().parts)),
{
    reveal(w49);
    facts_w48();
    assert(ap7().parts.dom() =~= Set::empty().insert(1nat));
}

pub proof fn facts_w49()
    ensures
        st_ok(w49(), l0_5(), l1_1(), l2_4(), nd49(), wr7(), nt48(), 0, dn1()),
{
    reveal(w49);
    facts_w48();
    let parts = ap7().parts;
    assert(nd48().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w48().nodes, nd48(), nd49());
}

pub open spec fn nd50() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, Some(pend2())), hx(l1_2(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_50()
    ensures
        next_step(mc(), w49(), w50(), Step::StoreReceive(ap7(), true)),
{
    reveal(w50);
    facts_w49();
}

pub proof fn facts_w50()
    ensures
        st_ok(w50(), l0_5(), l1_2(), l2_4(), nd50(), wr7(), nt48(), 0, dn1()),
{
    reveal(w50);
    facts_w49();
    let s = w49();
    let w = ap7();
    lemma_sr1(s, w, true, 1, qp(1, 1, r11()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_5(), None, Some(pend2())), hx(l1_2(), None, None), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt48());
    lemma_one_node(s.nodes, nd49(), nd50());
    assert(w50().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub open spec fn nd51() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(1, 2, r12())), hx(l0_5(), None, Some(pend2())), hx(l1_2(), Some((2nat, r12())), None), hx(l2_4(), None, None))
}

pub proof fn pf_51()
    ensures
        next_step(mc(), w50(), w51(), Step::GrantClaim(0, 1, ck2(), 0, 8)),
{
    reveal(w51);
    facts_w50();
    lemma_folds();
}

pub proof fn facts_w51()
    ensures
        st_ok(w51(), l0_5(), l1_2(), l2_4(), nd51(), wr7(), nt48(), 0, dn1()),
{
    reveal(w51);
    facts_w50();
    lemma_acts1(hx(l0_5(), None, Some(pend2())), hx(l1_2(), None, None), hx(l2_4(), None, None), hx(l1_2(), Some((2nat, r12())), None));
    lemma_one_node(w50().nodes, nd50(), nd51());
}

pub open spec fn nd52() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, Some(pend2())), hx(l1_2(), Some((2nat, r12())), None), hx(l2_4(), None, None))
}

pub proof fn pf_52()
    ensures
        next_step(mc(), w51(), w52(), Step::Flush(0, ap8().parts)),
{
    reveal(w52);
    facts_w51();
    assert(ap8().parts.dom() =~= Set::empty().insert(1nat));
}

pub proof fn facts_w52()
    ensures
        st_ok(w52(), l0_5(), l1_2(), l2_4(), nd52(), wr8(), nt48(), 0, dn1()),
{
    reveal(w52);
    facts_w51();
    let parts = ap8().parts;
    assert(nd51().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w51().nodes, nd51(), nd52());
}

pub open spec fn nd53() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, Some(pend2())), hx(l1_3(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_53()
    ensures
        next_step(mc(), w52(), w53(), Step::StoreReceive(ap8(), true)),
{
    reveal(w53);
    facts_w52();
}

pub proof fn facts_w53()
    ensures
        st_ok(w53(), l0_5(), l1_3(), l2_4(), nd53(), wr8(), nt53(), 0, dn1()),
{
    reveal(w53);
    facts_w52();
    let s = w52();
    let w = ap8();
    lemma_sr1(s, w, true, 1, qp(1, 2, r12()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_5(), None, Some(pend2())), hx(l1_3(), None, None), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt53());
    lemma_one_node(s.nodes, nd52(), nd53());
    assert(w53().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn pf_54()
    ensures
        next_step(mc(), w53(), w54(), Step::GrantClaim(0, 1, ck1(), 0, 9)),
{
    reveal(w54);
    facts_w53();
    lemma_folds();
}

pub proof fn facts_w54()
    ensures
        st_ok(w54(), l0_5(), l1_3(), l2_4(), nd53(), wr8(), nt53(), 0, dn1()),
{
    reveal(w54);
    facts_w53();
    assert(nt53().insert(Net::ClaimAns(ck1(), ClaimRes::Granted)) =~= nt53());
}

pub open spec fn nd55() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_55()
    ensures
        next_step(mc(), w54(), w55(), Step::GotClaim(0, 0, ClaimRes::Granted)),
{
    reveal(w55);
    facts_w54();
    lemma_folds();
}

pub proof fn facts_w55()
    ensures
        st_ok(w55(), l0_5(), l1_3(), l2_4(), nd55(), wr8(), nt53(), 0, dn1()),
{
    reveal(w55);
    facts_w54();
    lemma_acts0(hx(l0_5(), None, Some(pend2())), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l0_5(), None, None));
    lemma_one_node(w54().nodes, nd53(), nd55());
}

pub proof fn pf_56()
    ensures
        next_step(mc(), w55(), w56(), Step::AskCheck(0, 1, ck2(), 0, 8)),
{
    reveal(w56);
    facts_w55();
    lemma_folds();
}

pub proof fn facts_w56()
    ensures
        st_ok(w56(), l0_5(), l1_3(), l2_4(), nd55(), wr8(), nt56(), 0, dn1()),
{
    reveal(w56);
    facts_w55();
}

pub open spec fn nd57() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(0, 5, r05())), hx(l0_5(), Some((5nat, r05())), None), hx(l1_3(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_57()
    ensures
        next_step(mc(), w56(), w57(), Step::AnswerCheck(0, 0, ck2())),
{
    reveal(w57);
    facts_w56();
    lemma_folds();
}

pub proof fn facts_w57()
    ensures
        st_ok(w57(), l0_5(), l1_3(), l2_4(), nd57(), wr8(), nt56(), 0, dn1()),
{
    reveal(w57);
    facts_w56();
    lemma_acts0(hx(l0_5(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l0_5(), Some((5nat, r05())), None));
    lemma_one_node(w56().nodes, nd55(), nd57());
}

pub open spec fn nd58() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_5(), Some((5nat, r05())), None), hx(l1_3(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_58()
    ensures
        next_step(mc(), w57(), w58(), Step::Flush(0, ap9().parts)),
{
    reveal(w58);
    facts_w57();
    assert(ap9().parts.dom() =~= Set::empty().insert(0nat));
}

pub proof fn facts_w58()
    ensures
        st_ok(w58(), l0_5(), l1_3(), l2_4(), nd58(), wr9(), nt56(), 0, dn1()),
{
    reveal(w58);
    facts_w57();
    let parts = ap9().parts;
    assert(nd57().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w57().nodes, nd57(), nd58());
}

pub open spec fn nd59() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_59()
    ensures
        next_step(mc(), w58(), w59(), Step::StoreReceive(ap9(), true)),
{
    reveal(w59);
    facts_w58();
}

pub proof fn facts_w59()
    ensures
        st_ok(w59(), l0_6(), l1_3(), l2_4(), nd59(), wr9(), nt59(), 0, dn1()),
        w59().answers.contains(Answer::Abandoned(0, ck2(), 5)),
{
    reveal(w59);
    facts_w58();
    let s = w58();
    let w = ap9();
    lemma_sr1(s, w, true, 0, qp(0, 5, r05()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_6(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt59());
    lemma_one_node(s.nodes, nd58(), nd59());
    assert(w59().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
    assert(sr_confirmed(s, w, true, 0));
    assert(w.parts.dom().filter(|b: nat| sr_confirmed(s, w, true, b)).contains(0nat));
    assert(sr_answers(s, w, true).contains(answer_of(0, w.parts[0].p, w.parts[0].r)->0));
}

pub open spec fn nd60() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(1, 3, r13())), hx(l0_6(), None, None), hx(l1_3(), Some((3nat, r13())), None), hx(l2_4(), None, None))
}

pub proof fn pf_60()
    ensures
        next_step(mc(), w59(), w60(), Step::SettleClaim(0, 1, ck2(), false)),
{
    reveal(w60);
    facts_w59();
    lemma_folds();
    assert(f1_3().hold.contains_key(8) && claimed_by(f1_3().hold[8], ck2()));
}

pub proof fn facts_w60()
    ensures
        st_ok(w60(), l0_6(), l1_3(), l2_4(), nd60(), wr9(), nt59(), 0, dn1()),
{
    reveal(w60);
    facts_w59();
    lemma_acts1(hx(l0_6(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l1_3(), Some((3nat, r13())), None));
    lemma_one_node(w59().nodes, nd59(), nd60());
}

pub proof fn pf_61()
    ensures
        next_step(mc(), w60(), w61(), Step::AnswerCheck(0, 0, ck2())),
{
    reveal(w61);
    facts_w60();
    lemma_folds();
}

pub proof fn facts_w61()
    ensures
        st_ok(w61(), l0_6(), l1_3(), l2_4(), nd60(), wr9(), nt59(), 0, dn1()),
{
    reveal(w61);
    facts_w60();
    assert(nt59().insert(Net::CheckAns(ck2(), false)) =~= nt59());
}

pub open spec fn nd62() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_3(), Some((3nat, r13())), None), hx(l2_4(), None, None))
}

pub proof fn pf_62()
    ensures
        next_step(mc(), w61(), w62(), Step::Flush(0, ap10().parts)),
{
    reveal(w62);
    facts_w61();
    assert(ap10().parts.dom() =~= Set::empty().insert(1nat));
}

pub proof fn facts_w62()
    ensures
        st_ok(w62(), l0_6(), l1_3(), l2_4(), nd62(), wr10(), nt59(), 0, dn1()),
{
    reveal(w62);
    facts_w61();
    let parts = ap10().parts;
    assert(nd60().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w61().nodes, nd60(), nd62());
}

pub open spec fn nd63() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_4(), None, None))
}

pub proof fn pf_63()
    ensures
        next_step(mc(), w62(), w63(), Step::StoreReceive(ap10(), true)),
{
    reveal(w63);
    facts_w62();
}

pub proof fn facts_w63()
    ensures
        st_ok(w63(), l0_6(), l1_4(), l2_4(), nd63(), wr10(), nt59(), 0, dn1()),
{
    reveal(w63);
    facts_w62();
    let s = w62();
    let w = ap10();
    lemma_sr1(s, w, true, 1, qp(1, 3, r13()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_4(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt59());
    lemma_one_node(s.nodes, nd62(), nd63());
    assert(w63().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

// ---- a message actor 2 sends that is never delivered ends unknown; then the barrier

pub open spec fn wr11() -> Set<Append> { wr10().insert(ap11()) }
pub open spec fn wr12() -> Set<Append> { wr11().insert(ap12()) }
pub open spec fn hs3() -> Set<(nat, nat)> { Set::empty().insert((0nat, 1nat)).insert((1nat, 1nat)).insert((2nat, 1nat)) }
pub open spec fn nt73() -> Set<Net> { nt59().insert(Net::AdoptAck(0, 1, hs3())) }
pub open spec fn cnt1() -> Set<(nat, nat)> { Set::empty().insert((1nat, 0nat)) }
pub open spec fn cnt2() -> Set<(nat, nat)> { cnt1().insert((1nat, 1nat)) }
pub open spec fn cnt3() -> Set<(nat, nat)> { cnt2().insert((1nat, 2nat)) }

/// Node 0 once it has adopted change 1.
pub open spec fn ndb(counted: Set<(nat, nat)>, reads: Set<(nat, nat, nat)>) -> NodeSt<()> {
    nd(Set::empty(), 1, Set::empty(), bg1(), counted, qr1(), reads, hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None))
}

#[verifier::opaque]
pub open spec fn w64() -> State<()> { staged(w63(), 0, 2, act(w63(), 0, 2), r24()) }         // Request(0, 2, k3, Send(0, Ping))
#[verifier::opaque]
pub open spec fn w65() -> State<()> { flush_state(w64(), 0, ap11().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn w66() -> State<()> { sr_state(w65(), ap11(), true) }                        // StoreReceive
#[verifier::opaque]
pub open spec fn w67() -> State<()> { State { now: w66().now + 1, ..w66() } }               // Tick
#[verifier::opaque]
pub open spec fn w68() -> State<()> { staged(w67(), 0, 2, act(w67(), 0, 2), r25()) }         // EndUnknown(0, 2, m1)
#[verifier::opaque]
pub open spec fn w69() -> State<()> { staged(w68(), 0, 1, act(w68(), 0, 1), r14()) }         // Request(0, c, k9, Change)
#[verifier::opaque]
pub open spec fn w70() -> State<()> { flush_state(w69(), 0, ap12().parts) }                  // Flush(0): two actors
#[verifier::opaque]
pub open spec fn w71() -> State<()> { sr_state(w70(), ap12(), true) }                        // StoreReceive: no answer for Change
#[verifier::opaque]
pub open spec fn w72() -> State<()> { adopt_state(mc(), w71(), 0, 1) }                      // Adopt(0, 1)
#[verifier::opaque]
pub open spec fn w73() -> State<()> { with_net(w72(), Net::AdoptAck(0, 1, hs3())) }         // Ack(0)
#[verifier::opaque]
pub open spec fn w74() -> State<()> {                                                        // BarrierScan(0, 1, actor 0)
    with_node(w73(), 0, NodeSt { counted: w73().nodes[0].counted.insert((1nat, 0nat)), ..w73().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w75() -> State<()> {                                                        // BarrierScan(0, 1, actor c)
    with_node(w74(), 0, NodeSt { counted: w74().nodes[0].counted.insert((1nat, 1nat)), ..w74().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w76() -> State<()> {                                                        // BarrierScan(0, 1, actor 2)
    with_node(w75(), 0, NodeSt { counted: w75().nodes[0].counted.insert((1nat, 2nat)), ..w75().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w77() -> State<()> {                                                        // Barrier(0, 1, k9): the change's receipt
    with_answer(
        with_answer(w76(), Some(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4))),
        Some(Answer::ChangeAnswered(1, log_lens(w76()))),
    )
}
#[verifier::opaque]
pub open spec fn w78() -> State<()> {                                                        // ReadDecide(0, 0)
    with_node(w77(), 0, NodeSt { reads: w77().nodes[0].reads.insert((0nat, 1nat, 6nat)), ..w77().nodes[0] })
}
#[verifier::opaque]
pub open spec fn w79() -> State<()> {                                                        // ReadAnswer(0, 0, 1, 6)
    with_node(w78(), 0, NodeSt { reads: w78().nodes[0].reads.remove((0nat, 1nat, 6nat)), ..w78().nodes[0] })
}

pub open spec fn nd64() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(2, 4, r24())), hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_4(), Some((4nat, r24())), None))
}

pub proof fn pf_64()
    ensures
        next_step(mc(), w63(), w64(), Step::Request(0, 2, 3, op_s1(), 0, ReqBranch::Commit)),
{
    reveal(w64);
    facts_w63();
    lemma_folds();
}

pub proof fn facts_w64()
    ensures
        st_ok(w64(), l0_6(), l1_4(), l2_4(), nd64(), wr10(), nt59(), 0, dn1()),
{
    reveal(w64);
    facts_w63();
    lemma_acts2(hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_4(), None, None), hx(l2_4(), Some((4nat, r24())), None));
    lemma_one_node(w63().nodes, nd63(), nd64());
}

pub open spec fn nd65() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_4(), Some((4nat, r24())), None))
}

pub proof fn pf_65()
    ensures
        next_step(mc(), w64(), w65(), Step::Flush(0, ap11().parts)),
{
    reveal(w65);
    facts_w64();
    assert(ap11().parts.dom() =~= Set::empty().insert(2nat));
}

pub proof fn facts_w65()
    ensures
        st_ok(w65(), l0_6(), l1_4(), l2_4(), nd65(), wr11(), nt59(), 0, dn1()),
{
    reveal(w65);
    facts_w64();
    let parts = ap11().parts;
    assert(nd64().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w64().nodes, nd64(), nd65());
}

pub open spec fn nd66() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_5(), None, None))
}

pub proof fn pf_66()
    ensures
        next_step(mc(), w65(), w66(), Step::StoreReceive(ap11(), true)),
{
    reveal(w66);
    facts_w65();
}

pub proof fn facts_w66()
    ensures
        st_ok(w66(), l0_6(), l1_4(), l2_5(), nd66(), wr11(), nt59(), 0, dn1()),
{
    reveal(w66);
    facts_w65();
    let s = w65();
    let w = ap11();
    lemma_sr1(s, w, true, 2, qp(2, 4, r24()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_5(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt59());
    lemma_one_node(s.nodes, nd65(), nd66());
    assert(w66().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn pf_67()
    ensures
        next_step(mc(), w66(), w67(), Step::Tick),
{
    reveal(w67);
}

pub proof fn facts_w67()
    ensures
        st_ok(w67(), l0_6(), l1_4(), l2_5(), nd66(), wr11(), nt59(), 1, dn1()),
{
    reveal(w67);
    facts_w66();
}

pub open spec fn nd68() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(2, 5, r25())), hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_5(), Some((5nat, r25())), None))
}

pub proof fn pf_68()
    ensures
        next_step(mc(), w67(), w68(), Step::EndUnknown(0, 2, m1())),
{
    reveal(w68);
    facts_w67();
    lemma_folds();
}

pub proof fn facts_w68()
    ensures
        st_ok(w68(), l0_6(), l1_4(), l2_5(), nd68(), wr11(), nt59(), 1, dn1()),
{
    reveal(w68);
    facts_w67();
    lemma_acts2(hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_5(), None, None), hx(l2_5(), Some((5nat, r25())), None));
    lemma_one_node(w67().nodes, nd66(), nd68());
}

pub open spec fn nd69() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(2, 5, r25())).insert(qp(1, 4, r14())), hx(l0_6(), None, None), hx(l1_4(), Some((4nat, r14())), None),
        hx(l2_5(), Some((5nat, r25())), None))
}

pub proof fn pf_69()
    ensures
        next_step(mc(), w68(), w69(), Step::Request(0, 1, 9, Op::Change, 0, ReqBranch::Commit)),
{
    reveal(w69);
    facts_w68();
    lemma_folds();
}

pub proof fn facts_w69()
    ensures
        st_ok(w69(), l0_6(), l1_4(), l2_5(), nd69(), wr11(), nt59(), 1, dn1()),
{
    reveal(w69);
    facts_w68();
    lemma_acts1(hx(l0_6(), None, None), hx(l1_4(), None, None), hx(l2_5(), Some((5nat, r25())), None), hx(l1_4(), Some((4nat, r14())), None));
    lemma_one_node(w68().nodes, nd68(), nd69());
}

pub open spec fn nd70() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_4(), Some((4nat, r14())), None), hx(l2_5(), Some((5nat, r25())), None))
}

pub proof fn pf_70()
    ensures
        next_step(mc(), w69(), w70(), Step::Flush(0, ap12().parts)),
{
    reveal(w70);
    facts_w69();
    assert(ap12().parts.dom() =~= Set::empty().insert(1nat).insert(2nat));
    assert(Set::<nat>::empty().insert(1nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(1nat).len() == 1);
    }
}

pub proof fn facts_w70()
    ensures
        st_ok(w70(), l0_6(), l1_4(), l2_5(), nd70(), wr12(), nt59(), 1, dn1()),
{
    reveal(w70);
    facts_w69();
    let parts = ap12().parts;
    assert(nd69().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(w69().nodes, nd69(), nd70());
}

pub open spec fn nd71() -> NodeSt<()> {
    ndc(Set::empty(), hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None))
}

pub proof fn pf_71()
    ensures
        next_step(mc(), w70(), w71(), Step::StoreReceive(ap12(), true)),
{
    reveal(w71);
    facts_w70();
}

pub proof fn facts_w71()
    ensures
        st_ok(w71(), l0_6(), l1_5(), l2_6(), nd71(), wr12(), nt59(), 1, dn1()),
{
    reveal(w71);
    facts_w70();
    let s = w70();
    let w = ap12();
    lemma_sr2(s, w, true, 1, qp(1, 4, r14()), 2, qp(2, 5, r25()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt59());
    lemma_one_node(s.nodes, nd70(), nd71());
    assert(w71().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn pf_72()
    ensures
        next_step(mc(), w71(), w72(), Step::Adopt(0, 1)),
{
    reveal(w72);
    facts_w71();
    lemma_folds();
    assert(w71().store[1].log.subrange(0, 5) =~= l1_5());
}

pub proof fn facts_w72()
    ensures
        st_ok(w72(), l0_6(), l1_5(), l2_6(), ndb(Set::empty(), Set::empty()), wr12(), nt59(), 1, dn1()),
{
    reveal(w72);
    facts_w71();
    let nd0 = nd71();
    assert(nd0.outbox.filter(|q: Part| !dropped(mc(), q, 1)) =~= Set::<Part>::empty());
    let acts2 = Map::new(
        nd0.acts.dom(),
        |b: nat| if slot_dropped(mc(), nd0, b, 1) { ActSt { inflight: None, ..nd0.acts[b] } } else { nd0.acts[b] },
    );
    assert(acts2 =~= nd0.acts);
    lemma_one_node(w71().nodes, nd71(), ndb(Set::empty(), Set::empty()));
}

/// The holding set node 0 acks: every actor of the app under epoch 1.
pub proof fn lemma_hs3()
    ensures
        holds_set(mc(), ndb(Set::empty(), Set::empty())) == hs3(),
{
    let nd0 = ndb(Set::empty(), Set::empty());
    let dm = nd0.acts.dom().filter(|b: nat| !mc().other.contains(b) && nd0.acts[b].role == Role::Holder);
    assert(dm =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
    let hs = dm.map(|b: nat| (b, nd0.acts[b].epoch));
    assert(dm.contains(0nat) && dm.contains(1nat) && dm.contains(2nat));
    assert(hs.contains((0nat, nd0.acts[0nat].epoch)));
    assert(hs.contains((1nat, nd0.acts[1nat].epoch)));
    assert(hs.contains((2nat, nd0.acts[2nat].epoch)));
    assert forall|x: (nat, nat)| hs.contains(x) implies hs3().contains(x) by {
        let y = choose|y: nat| dm.contains(y) && (y, nd0.acts[y].epoch) == x;
    }
    assert(hs =~= hs3());
}

pub proof fn pf_73()
    ensures
        next_step(mc(), w72(), w73(), Step::Ack(0)),
{
    reveal(w73);
    facts_w72();
    lemma_hs3();
}

pub proof fn facts_w73()
    ensures
        st_ok(w73(), l0_6(), l1_5(), l2_6(), ndb(Set::empty(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w73);
    facts_w72();
}

pub proof fn pf_74()
    ensures
        next_step(mc(), w73(), w74(), Step::BarrierScan(0, 1, 0, 1, hs3())),
{
    reveal(w74);
    facts_w73();
    lemma_folds();
}

pub proof fn facts_w74()
    ensures
        st_ok(w74(), l0_6(), l1_5(), l2_6(), ndb(cnt1(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w74);
    facts_w73();
    lemma_one_node(w73().nodes, ndb(Set::empty(), Set::empty()), ndb(cnt1(), Set::empty()));
}

pub proof fn pf_75()
    ensures
        next_step(mc(), w74(), w75(), Step::BarrierScan(0, 1, 1, 1, hs3())),
{
    reveal(w75);
    facts_w74();
    lemma_folds();
}

pub proof fn facts_w75()
    ensures
        st_ok(w75(), l0_6(), l1_5(), l2_6(), ndb(cnt2(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w75);
    facts_w74();
    lemma_one_node(w74().nodes, ndb(cnt1(), Set::empty()), ndb(cnt2(), Set::empty()));
}

pub proof fn pf_76()
    ensures
        next_step(mc(), w75(), w76(), Step::BarrierScan(0, 1, 2, 1, hs3())),
{
    reveal(w76);
    facts_w75();
    lemma_folds();
}

pub proof fn facts_w76()
    ensures
        st_ok(w76(), l0_6(), l1_5(), l2_6(), ndb(cnt3(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w76);
    facts_w75();
    lemma_one_node(w75().nodes, ndb(cnt2(), Set::empty()), ndb(cnt3(), Set::empty()));
}

pub proof fn pf_77()
    ensures
        next_step(mc(), w76(), w77(), Step::Barrier(0, 1)),
{
    reveal(w77);
    facts_w76();
    lemma_folds();
    assert(w76().net.contains(Net::AdoptAck(0, 1, hs3())));
    assert(l1_5().subrange(0, 5) =~= l1_5());
    assert forall|a: nat| #[trigger] app_actor(mc(), a) implies w76().nodes[0].counted.contains((1nat, a)) by {}
}

pub proof fn facts_w77()
    ensures
        st_ok(w77(), l0_6(), l1_5(), l2_6(), ndb(cnt3(), Set::empty()), wr12(), nt73(), 1, dn1()),
        w77().answers.contains(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4)),
        w77().answers.contains(Answer::ChangeAnswered(1, log_lens(w76()))),
{
    reveal(w77);
    facts_w76();
}

pub proof fn pf_78()
    ensures
        next_step(mc(), w77(), w78(), Step::ReadDecide(0, 0)),
{
    reveal(w78);
    facts_w77();
    lemma_folds();
}

pub proof fn facts_w78()
    ensures
        st_ok(w78(), l0_6(), l1_5(), l2_6(), ndb(cnt3(), Set::empty().insert((0nat, 1nat, 6nat))), wr12(), nt73(), 1, dn1()),
{
    reveal(w78);
    facts_w77();
    lemma_one_node(w77().nodes, ndb(cnt3(), Set::empty()), ndb(cnt3(), Set::empty().insert((0nat, 1nat, 6nat))));
}

pub proof fn pf_79()
    ensures
        next_step(mc(), w78(), w79(), Step::ReadAnswer(0, 0, 1, 6)),
{
    reveal(w79);
    facts_w78();
}

pub proof fn facts_w79()
    ensures
        st_ok(w79(), l0_6(), l1_5(), l2_6(), ndb(cnt3(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w79);
    facts_w78();
    assert(Set::<(nat, nat, nat)>::empty().insert((0nat, 1nat, 6nat)).remove((0nat, 1nat, 6nat)) =~= Set::<(nat, nat, nat)>::empty());
    lemma_one_node(w78().nodes, ndb(cnt3(), Set::empty().insert((0nat, 1nat, 6nat))), ndb(cnt3(), Set::empty()));
}

// ---- unload and load actor 2, snapshot it, copy it and compact it; then faults

pub open spec fn ux2() -> ActSt<()> { ActSt { due: None, loaded: false, view: empty_view(mc()), ..hx(l2_6(), None, None) } }

pub open spec fn ndu() -> NodeSt<()> {
    nd(Set::empty(), 1, Set::empty(), bg1(), cnt3(), qr1(), Set::empty(), hx(l0_6(), None, None), hx(l1_5(), None, None), ux2())
}

#[verifier::opaque]
pub open spec fn w80() -> State<()> {                                                        // Unload(0, 2): idle
    with_act(w79(), 0, 2, ActSt { due: None, loaded: false, view: empty_view(mc()), ..act(w79(), 0, 2) })
}
#[verifier::opaque]
pub open spec fn w81() -> State<()> {                                                        // Load(0, 2)
    with_act(w80(), 0, 2, ActSt { view: g_load(w80(), 0, 2), loaded: true, ..act(w80(), 0, 2) })
}
#[verifier::opaque]
pub open spec fn w82() -> State<()> { snapshot_state(mc(), w81(), 0, 2, 6) }                // Snapshot(0, 2, 6)
#[verifier::opaque]
pub open spec fn w83() -> State<()> { ship_state(w82(), 2, 6) }                             // Ship(2, 6)
#[verifier::opaque]
pub open spec fn w84() -> State<()> { compact_state(w83(), 2, 6) }                          // Compact(2, 6)
#[verifier::opaque]
pub open spec fn w85() -> State<()> { with_node(w84(), 0, NodeSt { off: 0, ..w84().nodes[0] }) }  // Skew(0, 0)
#[verifier::opaque]
pub open spec fn w86() -> State<()> { State { wire: w85().wire.remove(ap1()), ..w85() } }   // Drop(ap1)
#[verifier::opaque]
pub open spec fn w87() -> State<()> { State { ver2: w86().ver2 + 1, ..w86() } }             // DeployOther
#[verifier::opaque]
pub open spec fn w88() -> State<()> { crash_state(mc(), w87(), 0) }                         // Crash(0)
#[verifier::opaque]
pub open spec fn w89() -> State<()> { lose_disk_state(mc(), w88(), 0) }                     // LoseDisk(0)
#[verifier::opaque]
pub open spec fn w90() -> State<()> { restart_state(w89(), 0, 0) }                          // Restart(0, 0)

pub proof fn pf_80()
    ensures
        next_step(mc(), w79(), w80(), Step::Unload(0, 2, None)),
{
    reveal(w80);
    facts_w79();
    lemma_folds();
    assert forall|j: nat| !(#[trigger] f2_6().live.contains_key(j)) by {}
}

pub proof fn facts_w80()
    ensures
        st_ok(w80(), l0_6(), l1_5(), l2_6(), ndu(), wr12(), nt73(), 1, dn1()),
{
    reveal(w80);
    facts_w79();
    lemma_acts2(hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None), ux2());
    lemma_one_node(w79().nodes, ndb(cnt3(), Set::empty()), ndu());
}

pub proof fn pf_81()
    ensures
        next_step(mc(), w80(), w81(), Step::Load(0, 2)),
{
    reveal(w81);
    facts_w80();
}

pub proof fn facts_w81()
    ensures
        st_ok(w81(), l0_6(), l1_5(), l2_6(), ndb(cnt3(), Set::empty()), wr12(), nt73(), 1, dn1()),
{
    reveal(w81);
    facts_w80();
    assert(w80().store[2].log.subrange(0, 6) =~= l2_6());
    assert(g_load(w80(), 0, 2) == vw(l2_6()));
    assert(ActSt { view: vw(l2_6()), loaded: true, ..ux2() } == hx(l2_6(), None, None));
    lemma_acts2(hx(l0_6(), None, None), hx(l1_5(), None, None), ux2(), hx(l2_6(), None, None));
    lemma_one_node(w80().nodes, ndu(), ndb(cnt3(), Set::empty()));
}

pub proof fn pf_82()
    ensures
        next_step(mc(), w81(), w82(), Step::Snapshot(0, 2, 6)),
{
    reveal(w82);
    facts_w81();
    lemma_folds();
}

pub proof fn facts_w82()
    ensures
        w82().store.contains_key(2),
        w82().store[2].log == l2_6(),
        w82().store[2].snap_pos == 6,
        w82().store[2].copy.len() == 0,
        w82().nodes == w81().nodes,
        w82().wire == wr12(),
{
    reveal(w82);
    facts_w81();
}

pub proof fn pf_83()
    ensures
        next_step(mc(), w82(), w83(), Step::Ship(2, 6)),
{
    reveal(w83);
    facts_w82();
    lemma_folds();
}

pub proof fn facts_w83()
    ensures
        w83().store.contains_key(2),
        w83().store[2].snap_pos == 6,
        w83().store[2].copy.len() == 6,
        w83().nodes == w81().nodes,
        w83().wire == wr12(),
{
    reveal(w83);
    facts_w82();
    lemma_folds();
}

pub proof fn pf_84()
    ensures
        next_step(mc(), w83(), w84(), Step::Compact(2, 6)),
{
    reveal(w84);
    facts_w83();
}

pub proof fn facts_w84()
    ensures
        w84().nodes == w81().nodes,
        w84().wire == wr12(),
{
    reveal(w84);
    facts_w83();
}

pub proof fn pf_85()
    ensures
        next_step(mc(), w84(), w85(), Step::Skew(0, 0)),
{
    reveal(w85);
    facts_w84();
    facts_w81();
}

pub proof fn facts_w85()
    ensures
        w85().nodes == w81().nodes,
        w85().wire == wr12(),
{
    reveal(w85);
    facts_w84();
    facts_w81();
    assert(NodeSt { off: 0, ..w84().nodes[0] } == w84().nodes[0]);
    lemma_one_node(w84().nodes, ndb(cnt3(), Set::empty()), ndb(cnt3(), Set::empty()));
}

pub proof fn pf_86()
    ensures
        next_step(mc(), w85(), w86(), Step::Drop(ap1())),
{
    reveal(w86);
    facts_w85();
}

pub proof fn pf_87()
    ensures
        next_step(mc(), w86(), w87(), Step::DeployOther),
{
    reveal(w87);
}

pub proof fn facts_w87()
    ensures
        w87().nodes == w81().nodes,
{
    reveal(w87);
    reveal(w86);
    facts_w85();
}

pub proof fn pf_88()
    ensures
        next_step(mc(), w87(), w88(), Step::Crash(0)),
{
    reveal(w88);
    facts_w87();
    facts_w81();
}

pub proof fn pf_89()
    ensures
        next_step(mc(), w88(), w89(), Step::LoseDisk(0)),
{
    reveal(w89);
    reveal(w88);
    facts_w87();
    facts_w81();
}

pub proof fn pf_90()
    ensures
        next_step(mc(), w89(), w90(), Step::Restart(0, 0)),
{
    reveal(w90);
    reveal(w89);
    reveal(w88);
    facts_w87();
    facts_w81();
}

// ---- the main run as one sequence of states

pub open spec fn ws(i: int) -> State<()> {
    if i == 0 { w0() } else if i == 1 { w1() } else if i == 2 { w2() } else if i == 3 { w3() } else if i == 4 { w4() } else if i == 5 { w5() } else if i == 6 { w6() } else if i == 7 { w7() } else if i == 8 { w8() } else if i == 9 { w9() } else if i == 10 { w10() } else if i == 11 { w11() } else if i == 12 { w12() } else if i == 13 { w13() } else if i == 14 { w14() } else if i == 15 { w15() } else if i == 16 { w16() } else if i == 17 { w17() } else if i == 18 { w18() } else if i == 19 { w19() } else if i == 20 { w20() } else if i == 21 { w21() } else if i == 22 { w22() } else if i == 23 { w23() } else if i == 24 { w24() } else if i == 25 { w25() } else if i == 26 { w26() } else if i == 27 { w27() } else if i == 28 { w28() } else if i == 29 { w29() } else if i == 30 { w30() } else if i == 31 { w31() } else if i == 32 { w32() } else if i == 33 { w33() } else if i == 34 { w34() } else if i == 35 { w35() } else if i == 36 { w36() } else if i == 37 { w37() } else if i == 38 { w38() } else if i == 39 { w39() } else if i == 40 { w40() } else if i == 41 { w41() } else if i == 42 { w42() } else if i == 43 { w43() } else if i == 44 { w44() } else if i == 45 { w45() } else if i == 46 { w46() } else if i == 47 { w47() } else if i == 48 { w48() } else if i == 49 { w49() } else if i == 50 { w50() } else if i == 51 { w51() } else if i == 52 { w52() } else if i == 53 { w53() } else if i == 54 { w54() } else if i == 55 { w55() } else if i == 56 { w56() } else if i == 57 { w57() } else if i == 58 { w58() } else if i == 59 { w59() } else if i == 60 { w60() } else if i == 61 { w61() } else if i == 62 { w62() } else if i == 63 { w63() } else if i == 64 { w64() } else if i == 65 { w65() } else if i == 66 { w66() } else if i == 67 { w67() } else if i == 68 { w68() } else if i == 69 { w69() } else if i == 70 { w70() } else if i == 71 { w71() } else if i == 72 { w72() } else if i == 73 { w73() } else if i == 74 { w74() } else if i == 75 { w75() } else if i == 76 { w76() } else if i == 77 { w77() } else if i == 78 { w78() } else if i == 79 { w79() } else if i == 80 { w80() } else if i == 81 { w81() } else if i == 82 { w82() } else if i == 83 { w83() } else if i == 84 { w84() } else if i == 85 { w85() } else if i == 86 { w86() } else if i == 87 { w87() } else if i == 88 { w88() } else if i == 89 { w89() } else { w90() }
}

pub open spec fn mrun() -> Seq<State<()>> {
    Seq::new(91, |i: int| ws(i))
}

/// Step K of the main run, from state K - 1 to state K, is a step of the model.
pub proof fn lemma_mstep(i: int)
    requires
        0 <= i < 90,
    ensures
        next(mc(), ws(i), ws(i + 1)),
{
    if i == 0 {
        pf_1();
        assert(next_step(mc(), w0(), w1(), Step::Acquire(0, 1)));
    } else if i == 1 {
        pf_2();
        assert(next_step(mc(), w1(), w2(), Step::Recover(0, 1, None)));
    } else if i == 2 {
        pf_3();
        assert(next_step(mc(), w2(), w3(), Step::LapseScan(0, 0, 0)));
    } else if i == 3 {
        pf_4();
        assert(next_step(mc(), w3(), w4(), Step::Renew(0)));
    } else if i == 4 {
        pf_5();
        assert(next_step(mc(), w4(), w5(), Step::StoreRenew(0, 100, 1, true)));
    } else if i == 5 {
        pf_6();
        assert(next_step(mc(), w5(), w6(), Step::Acquire(0, 0)));
    } else if i == 6 {
        pf_7();
        assert(next_step(mc(), w6(), w7(), Step::Recover(0, 0, None)));
    } else if i == 7 {
        pf_8();
        assert(next_step(mc(), w7(), w8(), Step::Acquire(0, 2)));
    } else if i == 8 {
        pf_9();
        assert(next_step(mc(), w8(), w9(), Step::Recover(0, 2, None)));
    } else if i == 9 {
        pf_10();
        assert(next_step(mc(), w9(), w10(), Step::Request(0, 0, 0, op_s0(), 0, ReqBranch::Commit)));
    } else if i == 10 {
        pf_11();
        assert(next_step(mc(), w10(), w11(), Step::Request(0, 2, 5, Op::Call(4, 0), 0, ReqBranch::Commit)));
    } else if i == 11 {
        pf_12();
        assert(next_step(mc(), w11(), w12(), Step::Flush(0, ap1().parts)));
    } else if i == 12 {
        pf_13();
        assert(next_step(mc(), w12(), w13(), Step::StoreReceive(ap1(), true)));
    } else if i == 13 {
        pf_14();
        assert(next_step(mc(), w13(), w14(), Step::Deliver(0, 0, m0())));
    } else if i == 14 {
        pf_15();
        assert(next_step(mc(), w14(), w15(), Step::Receive(0, 0, m0())));
    } else if i == 15 {
        pf_16();
        assert(next_step(mc(), w15(), w16(), Step::Begin(0, 2, 0)));
    } else if i == 16 {
        pf_17();
        assert(next_step(mc(), w16(), w17(), Step::Flush(0, ap2().parts)));
    } else if i == 17 {
        pf_18();
        assert(next_step(mc(), w17(), w18(), Step::StoreReceive(ap2(), true)));
    } else if i == 18 {
        pf_19();
        assert(next_step(mc(), w18(), w19(), Step::Receive(0, 0, m0())));
    } else if i == 19 {
        pf_20();
        assert(next_step(mc(), w19(), w20(), Step::ReceiveReply(0, 0, m0(), true)));
    } else if i == 20 {
        pf_21();
        assert(next_step(mc(), w20(), w21(), Step::SendCall(0, 2, 0, 1)));
    } else if i == 21 {
        pf_22();
        assert(next_step(mc(), w21(), w22(), Step::Perform(0, 5, 1, PerformBranch::Silent)));
    } else if i == 22 {
        pf_23();
        assert(next_step(mc(), w22(), w23(), Step::EndCall(0, 2, 0, 1, CallRes::Unknown)));
    } else if i == 23 {
        pf_24();
        assert(next_step(mc(), w23(), w24(), Step::Flush(0, ap3().parts)));
    } else if i == 24 {
        pf_25();
        assert(next_step(mc(), w24(), w25(), Step::StoreReceive(ap3(), true)));
    } else if i == 25 {
        pf_26();
        assert(next_step(mc(), w25(), w26(), Step::StartFire(0, 0, 1, true)));
    } else if i == 26 {
        pf_27();
        assert(next_step(mc(), w26(), w27(), Step::Query(0, 2, 0)));
    } else if i == 27 {
        pf_28();
        assert(next_step(mc(), w27(), w28(), Step::QueryTimeout(0, 2, 0)));
    } else if i == 28 {
        pf_29();
        assert(next_step(mc(), w28(), w29(), Step::AnswerStatus(0, 5, 1, StatusBranch::Failed)));
    } else if i == 29 {
        pf_30();
        assert(next_step(mc(), w29(), w30(), Step::AnswerStatus(0, 5, 1, StatusBranch::Truthful)));
    } else if i == 30 {
        pf_31();
        assert(next_step(mc(), w30(), w31(), Step::GotStatus(0, 2, 0, StatusRes::Failed)));
    } else if i == 31 {
        pf_32();
        assert(next_step(mc(), w31(), w32(), Step::GotStatus(0, 2, 0, StatusRes::Done)));
    } else if i == 32 {
        pf_33();
        assert(next_step(mc(), w32(), w33(), Step::Flush(0, ap4().parts)));
    } else if i == 33 {
        pf_34();
        assert(next_step(mc(), w33(), w34(), Step::StoreReceive(ap4(), true)));
    } else if i == 34 {
        pf_35();
        assert(next_step(mc(), w34(), w35(), Step::Request(0, 0, 1, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)));
    } else if i == 35 {
        pf_36();
        assert(next_step(mc(), w35(), w36(), Step::DropNet(Net::ClaimReq(ck1(), 0, 1, 9))));
    } else if i == 36 {
        pf_37();
        assert(next_step(mc(), w36(), w37(), Step::ClaimResend(0, 0)));
    } else if i == 37 {
        pf_38();
        assert(next_step(mc(), w37(), w38(), Step::GrantClaim(0, 1, ck1(), 0, 9)));
    } else if i == 38 {
        pf_39();
        assert(next_step(mc(), w38(), w39(), Step::Flush(0, ap5().parts)));
    } else if i == 39 {
        pf_40();
        assert(next_step(mc(), w39(), w40(), Step::StoreReceive(ap5(), false)));
    } else if i == 40 {
        pf_41();
        assert(next_step(mc(), w40(), w41(), Step::Sync(0, 1)));
    } else if i == 41 {
        pf_42();
        assert(next_step(mc(), w41(), w42(), Step::GotClaim(0, 0, ClaimRes::Granted)));
    } else if i == 42 {
        pf_43();
        assert(next_step(mc(), w42(), w43(), Step::AskCheck(0, 1, ck1(), 0, 9)));
    } else if i == 43 {
        pf_44();
        assert(next_step(mc(), w43(), w44(), Step::Flush(0, ap6().parts)));
    } else if i == 44 {
        pf_45();
        assert(next_step(mc(), w44(), w45(), Step::StoreReceive(ap6(), true)));
    } else if i == 45 {
        pf_46();
        assert(next_step(mc(), w45(), w46(), Step::AnswerCheck(0, 0, ck1())));
    } else if i == 46 {
        pf_47();
        assert(next_step(mc(), w46(), w47(), Step::SettleClaim(0, 1, ck1(), true)));
    } else if i == 47 {
        pf_48();
        assert(next_step(mc(), w47(), w48(), Step::Request(0, 0, 2, Op::Spend(7, 8), 0, ReqBranch::NeedsClaim)));
    } else if i == 48 {
        pf_49();
        assert(next_step(mc(), w48(), w49(), Step::Flush(0, ap7().parts)));
    } else if i == 49 {
        pf_50();
        assert(next_step(mc(), w49(), w50(), Step::StoreReceive(ap7(), true)));
    } else if i == 50 {
        pf_51();
        assert(next_step(mc(), w50(), w51(), Step::GrantClaim(0, 1, ck2(), 0, 8)));
    } else if i == 51 {
        pf_52();
        assert(next_step(mc(), w51(), w52(), Step::Flush(0, ap8().parts)));
    } else if i == 52 {
        pf_53();
        assert(next_step(mc(), w52(), w53(), Step::StoreReceive(ap8(), true)));
    } else if i == 53 {
        pf_54();
        assert(next_step(mc(), w53(), w54(), Step::GrantClaim(0, 1, ck1(), 0, 9)));
    } else if i == 54 {
        pf_55();
        assert(next_step(mc(), w54(), w55(), Step::GotClaim(0, 0, ClaimRes::Granted)));
    } else if i == 55 {
        pf_56();
        assert(next_step(mc(), w55(), w56(), Step::AskCheck(0, 1, ck2(), 0, 8)));
    } else if i == 56 {
        pf_57();
        assert(next_step(mc(), w56(), w57(), Step::AnswerCheck(0, 0, ck2())));
    } else if i == 57 {
        pf_58();
        assert(next_step(mc(), w57(), w58(), Step::Flush(0, ap9().parts)));
    } else if i == 58 {
        pf_59();
        assert(next_step(mc(), w58(), w59(), Step::StoreReceive(ap9(), true)));
    } else if i == 59 {
        pf_60();
        assert(next_step(mc(), w59(), w60(), Step::SettleClaim(0, 1, ck2(), false)));
    } else if i == 60 {
        pf_61();
        assert(next_step(mc(), w60(), w61(), Step::AnswerCheck(0, 0, ck2())));
    } else if i == 61 {
        pf_62();
        assert(next_step(mc(), w61(), w62(), Step::Flush(0, ap10().parts)));
    } else if i == 62 {
        pf_63();
        assert(next_step(mc(), w62(), w63(), Step::StoreReceive(ap10(), true)));
    } else if i == 63 {
        pf_64();
        assert(next_step(mc(), w63(), w64(), Step::Request(0, 2, 3, op_s1(), 0, ReqBranch::Commit)));
    } else if i == 64 {
        pf_65();
        assert(next_step(mc(), w64(), w65(), Step::Flush(0, ap11().parts)));
    } else if i == 65 {
        pf_66();
        assert(next_step(mc(), w65(), w66(), Step::StoreReceive(ap11(), true)));
    } else if i == 66 {
        pf_67();
        assert(next_step(mc(), w66(), w67(), Step::Tick));
    } else if i == 67 {
        pf_68();
        assert(next_step(mc(), w67(), w68(), Step::EndUnknown(0, 2, m1())));
    } else if i == 68 {
        pf_69();
        assert(next_step(mc(), w68(), w69(), Step::Request(0, 1, 9, Op::Change, 0, ReqBranch::Commit)));
    } else if i == 69 {
        pf_70();
        assert(next_step(mc(), w69(), w70(), Step::Flush(0, ap12().parts)));
    } else if i == 70 {
        pf_71();
        assert(next_step(mc(), w70(), w71(), Step::StoreReceive(ap12(), true)));
    } else if i == 71 {
        pf_72();
        assert(next_step(mc(), w71(), w72(), Step::Adopt(0, 1)));
    } else if i == 72 {
        pf_73();
        assert(next_step(mc(), w72(), w73(), Step::Ack(0)));
    } else if i == 73 {
        pf_74();
        assert(next_step(mc(), w73(), w74(), Step::BarrierScan(0, 1, 0, 1, hs3())));
    } else if i == 74 {
        pf_75();
        assert(next_step(mc(), w74(), w75(), Step::BarrierScan(0, 1, 1, 1, hs3())));
    } else if i == 75 {
        pf_76();
        assert(next_step(mc(), w75(), w76(), Step::BarrierScan(0, 1, 2, 1, hs3())));
    } else if i == 76 {
        pf_77();
        assert(next_step(mc(), w76(), w77(), Step::Barrier(0, 1)));
    } else if i == 77 {
        pf_78();
        assert(next_step(mc(), w77(), w78(), Step::ReadDecide(0, 0)));
    } else if i == 78 {
        pf_79();
        assert(next_step(mc(), w78(), w79(), Step::ReadAnswer(0, 0, 1, 6)));
    } else if i == 79 {
        pf_80();
        assert(next_step(mc(), w79(), w80(), Step::Unload(0, 2, None)));
    } else if i == 80 {
        pf_81();
        assert(next_step(mc(), w80(), w81(), Step::Load(0, 2)));
    } else if i == 81 {
        pf_82();
        assert(next_step(mc(), w81(), w82(), Step::Snapshot(0, 2, 6)));
    } else if i == 82 {
        pf_83();
        assert(next_step(mc(), w82(), w83(), Step::Ship(2, 6)));
    } else if i == 83 {
        pf_84();
        assert(next_step(mc(), w83(), w84(), Step::Compact(2, 6)));
    } else if i == 84 {
        pf_85();
        assert(next_step(mc(), w84(), w85(), Step::Skew(0, 0)));
    } else if i == 85 {
        pf_86();
        assert(next_step(mc(), w85(), w86(), Step::Drop(ap1())));
    } else if i == 86 {
        pf_87();
        assert(next_step(mc(), w86(), w87(), Step::DeployOther));
    } else if i == 87 {
        pf_88();
        assert(next_step(mc(), w87(), w88(), Step::Crash(0)));
    } else if i == 88 {
        pf_89();
        assert(next_step(mc(), w88(), w89(), Step::LoseDisk(0)));
    } else {
        pf_90();
        assert(next_step(mc(), w89(), w90(), Step::Restart(0, 0)));
    }
}

/// The main run is a run, so theorem_runs applies to it: every one of its states meets the safety
/// core, SC-5(b) on the wire, S-1(a), S-2(a) and S-3, and every step keeps every log in place.
pub proof fn mrun_ok()
    ensures
        is_run(mc(), mrun()),
        forall|i: int| 0 <= i < mrun().len() ==> safety_core(mc(), #[trigger] mrun()[i]),
        forall|i: int| 0 <= i < mrun().len() ==> sc5b_wire(#[trigger] mrun()[i]),
        // answers the replaced abstract steps used to give, now given by the protocol's own steps
        mrun()[18].answers.contains(Answer::MsgReply(0, m0(), true, 1)),       // StoreReceive confirms Apply(m0)
        mrun()[41].answers.contains(Answer::ClaimGranted(1, ck1(), 0)),        // Sync confirms Claim(ck1)
        mrun()[59].answers.contains(Answer::Abandoned(0, ck2(), 5)),           // StoreReceive confirms Abandon(ck2)
        mrun()[77].answers.contains(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4)),  // Barrier's receipt
        mrun()[77].answers.contains(Answer::ChangeAnswered(1, log_lens(w76()))),     // and ChangeAnswered(1)
        forall|i: int| 0 <= i < mrun().len() ==> br1_moves(mc(), #[trigger] mrun()[i]) && br1_refusals(mc(), mrun()[i]),
{
    let r = mrun();
    assert(r.len() == 91);
    wit_init();
    assert(r[0] == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_mstep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    facts_w18();
    facts_w41();
    facts_w59();
    facts_w77();
    assert(r[18] == w18() && r[41] == w41() && r[59] == w59() && r[77] == w77());
}

// =====================================================================================
// The Raft run: one election takes every actor on the Raft log, then a second one
// =====================================================================================

pub open spec fn rc() -> Consts<()> {
    wc(LogDesign::Raft, Set::empty().insert(0nat).insert(1nat))
}

pub open spec fn q0() -> State<()> {
    State {
        store: init_stores(),
        sealed: Map::empty(),
        ver2: 0,
        lease_rec: Map::empty().insert(0nat, (0int, 0nat)).insert(1nat, (0int, 0nat)),
        nodes: Map::empty().insert(0nat, bnode()).insert(1nat, bnode()),
        wire: Set::empty(),
        net: Set::empty(),
        done: Set::empty(),
        performed: Map::empty(),
        now: 0,
        answers: Set::empty(),
    }
}

pub open spec fn recov(s: State<()>, a: nat) -> State<()> {
    with_act(s, 0, a, ActSt { role: Role::Holder, loaded: true, view: g_load(s, 0, a), disk: g_load(s, 0, a), ..act(s, 0, a) })
}

pub open spec fn q1() -> State<()> { acquire_all_state(rc(), q0(), 0, 0) }          // AcquireAll(0, log 0): every actor, epoch 1
pub open spec fn q2() -> State<()> { recov(q1(), 0) }                               // Recover(0, 0)
pub open spec fn q3() -> State<()> { recov(q2(), 1) }                               // Recover(0, 1)
pub open spec fn q4() -> State<()> { recov(q3(), 2) }                               // Recover(0, 2)
pub open spec fn q5() -> State<()> { acquire_all_state(rc(), q4(), 1, 0) }          // AcquireAll(1, log 0): a second election, epoch 2

pub proof fn rwit_init()
    ensures
        init(rc(), q0()),
{
    let c = rc();
    let s = q0();
    assert(s.store.dom() =~= c.actors);
    assert(s.nodes.dom() =~= c.nodes);
    assert(s.lease_rec.dom() =~= c.nodes);
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies s.nodes[n].acts.dom() == c.actors by {
        assert(s.nodes[n].acts.dom() =~= c.actors);
    }
    assert(empty_view(mc()) == empty_view(rc()));
}

pub proof fn rf_1()
    ensures
        next_step(rc(), q0(), q1(), Step::AcquireAll(0, 0)),
{
    assert(on_log(rc(), 0, 0) && q0().store.contains_key(0) && q0().nodes[0].acts.contains_key(0));
    assert(!active(q0().nodes[0].acts[0]));
}

pub proof fn facts_q1()
    ensures
        q1().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat),
        forall|a: nat| #[trigger] q1().store.contains_key(a) ==> q1().store[a] == gst(),
        forall|a: nat| q1().nodes[0].acts.contains_key(a) <==> (a == 0 || a == 1 || a == 2),
        forall|a: nat| #![trigger q1().nodes[0].acts[a]] q1().nodes[0].acts.contains_key(a) ==> q1().nodes[0].acts[a] == tk(),
        q1().nodes[0].up,
        q1().nodes[0].adopted == 0,
        q1().nodes.contains_key(0) && q1().nodes.contains_key(1),
        q1().nodes[1] == bnode(),
{
    assert forall|a: nat| #[trigger] q1().store.contains_key(a) implies q1().store[a] == gst() by {
        assert(on_log(rc(), a, 0));
    }
}

pub proof fn rf_2()
    ensures
        next_step(rc(), q1(), q2(), Step::Recover(0, 0, None)),
{
    facts_q1();
    lemma_store_init(init_store(mc()));
}

pub proof fn rf_3()
    ensures
        next_step(rc(), q2(), q3(), Step::Recover(0, 1, None)),
{
    facts_q1();
    lemma_store_init(init_store(mc()));
}

pub proof fn rf_4()
    ensures
        next_step(rc(), q3(), q4(), Step::Recover(0, 2, None)),
{
    facts_q1();
    lemma_store_init(init_store(mc()));
}

pub proof fn rf_5()
    ensures
        next_step(rc(), q4(), q5(), Step::AcquireAll(1, 0)),
{
    facts_q1();
    assert(on_log(rc(), 0, 0) && q4().store.contains_key(0) && q4().nodes[1].acts.contains_key(0));
    assert(!active(q4().nodes[1].acts[0]));
}

pub open spec fn rrun() -> Seq<State<()>> {
    seq![q0(), q1(), q2(), q3(), q4(), q5()]
}

/// The Raft run is a run, so theorem_runs applies to it.
pub proof fn rrun_ok()
    ensures
        is_run(rc(), rrun()),
        forall|i: int| 0 <= i < rrun().len() ==> safety_core(rc(), #[trigger] rrun()[i]),
        rrun()[1].store[0].epoch == 1 && rrun()[1].store[1].epoch == 1 && rrun()[1].store[2].epoch == 1,
        rrun()[5].store[0].owner == Some(1nat) && rrun()[5].store[2].owner == Some(1nat),
{
    let r = rrun();
    assert(r.len() == 6);
    rwit_init();
    facts_q1();
    assert(r[0] == q0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(rc(), #[trigger] r[i], r[i + 1]) by {
        if i == 0 { rf_1(); assert(next_step(rc(), r[i], r[i + 1], Step::AcquireAll(0, 0))); }
        else if i == 1 { rf_2(); assert(next_step(rc(), r[i], r[i + 1], Step::Recover(0, 0, None))); }
        else if i == 2 { rf_3(); assert(next_step(rc(), r[i], r[i + 1], Step::Recover(0, 1, None))); }
        else if i == 3 { rf_4(); assert(next_step(rc(), r[i], r[i + 1], Step::Recover(0, 2, None))); }
        else { rf_5(); assert(next_step(rc(), r[i], r[i + 1], Step::AcquireAll(1, 0))); }
    }
    theorem_runs(rc(), r);
}

// =====================================================================================
// The id run (finding F7): two actors commit one client key, and each sends a message to actor 0.
// The message id is a digest of the commit's key (and its fixed step) only, as 3.2 and S-COMMIT-03
// write it, so the two messages share one id. The second is answered from actor 0's index with
// the first one's decision and is never applied, and its sender journals it applied. The run
// shares its first ten states with the main run.
// =====================================================================================

/// Actor 2's message to actor 0: the same id as m0, a different message.
pub open spec fn m2() -> Message {
    Message { id: 0, to: 0, op: MsgOp::Ping, path: false, cp: 0, at: 0 }
}

pub open spec fn r2x() -> Rec { rec(Key::Client(0), cl(op_s1()), op_s1(), None, 0, 0) }
pub open spec fn r2y() -> Rec { rec(Key::Kernel(Digest::Outcome(0)), None, Op::Outcome(m2(), Res::Applied), None, 0, 0) }
pub open spec fn lx2_1() -> Seq<Rec> { Seq::<Rec>::empty().push(r2x()) }
pub open spec fn lx2_2() -> Seq<Rec> { lx2_1().push(r2y()) }
pub open spec fn fx2_1() -> Folded<()> { apply(mc(), empty_fold(mc()), 0, r2x()) }
pub open spec fn fx2_2() -> Folded<()> { apply(mc(), fx2_1(), 1, r2y()) }

pub proof fn lemma_folds_x()
    ensures
        vfold(mc(), vw(lx2_1())) == fx2_1(),
        vfold(mc(), vw(lx2_2())) == fx2_2(),
{
    let c = mc();
    lemma_fold_push(c, empty_fold(c), 0, Seq::<Rec>::empty(), r2x());
    lemma_fold_push(c, empty_fold(c), 0, lx2_1(), r2y());
}

pub open spec fn apx1() -> Append { ap(two(0, qp(0, 0, r00()), 2, qp(2, 0, r2x()))) }
pub open spec fn apx2() -> Append { ap(one(0, qp(0, 1, r01()))) }
pub open spec fn apx3() -> Append { ap(one(2, qp(2, 1, r2y()))) }
pub open spec fn wx1() -> Set<Append> { Set::empty().insert(apx1()) }
pub open spec fn wx2() -> Set<Append> { wx1().insert(apx2()) }
pub open spec fn wx3() -> Set<Append> { wx2().insert(apx3()) }
pub open spec fn ntx18() -> Set<Net> { nt14().insert(Net::MsgReply(m0(), true)) }
pub open spec fn ntx19() -> Set<Net> { ntx18().insert(Net::Msg(m2())) }
pub open spec fn ntx20() -> Set<Net> { ntx19().insert(Net::MsgReply(m2(), true)) }

pub open spec fn ndx(ob: Set<Part>, x0: ActSt<()>, x2: ActSt<()>) -> NodeSt<()> {
    nd(ob, 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), x0, hx0(), x2)
}

#[verifier::opaque]
pub open spec fn v11() -> State<()> { staged(w10(), 0, 2, act(w10(), 0, 2), r2x()) }         // Request(0, 2, k0, Send(0, Ping))
#[verifier::opaque]
pub open spec fn v12() -> State<()> { flush_state(v11(), 0, apx1().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn v13() -> State<()> { sr_state(v12(), apx1(), true) }                        // StoreReceive
#[verifier::opaque]
pub open spec fn v14() -> State<()> { with_net(v13(), Net::Msg(m0())) }                     // Deliver(0, 0, m0)
#[verifier::opaque]
pub open spec fn v15() -> State<()> { staged(v14(), 0, 0, act(v14(), 0, 0), r01()) }         // Receive(0, 0, m0): Apply(m0)
#[verifier::opaque]
pub open spec fn v16() -> State<()> { flush_state(v15(), 0, apx2().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn v17() -> State<()> { sr_state(v16(), apx2(), true) }                        // StoreReceive: MsgReply(m0, applied)
#[verifier::opaque]
pub open spec fn v18() -> State<()> { with_net(v17(), Net::Msg(m2())) }                     // Deliver(0, 2, m2)
#[verifier::opaque]
pub open spec fn v19() -> State<()> {                                                        // Receive(0, 0, m2): G-MDEDUP on id 0
    with_answer(with_net(v18(), Net::MsgReply(m2(), true)), Some(Answer::MsgReply(0, m2(), true, 1)))
}
#[verifier::opaque]
pub open spec fn v20() -> State<()> { staged(v19(), 0, 2, act(v19(), 0, 2), r2y()) }         // ReceiveReply(0, 2, m2, applied)
#[verifier::opaque]
pub open spec fn v21() -> State<()> { flush_state(v20(), 0, apx3().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn v22() -> State<()> { sr_state(v21(), apx3(), true) }                        // StoreReceive: Outcome(m2, applied)

pub open spec fn ndx11() -> NodeSt<()> {
    ndx(Set::empty().insert(qp(0, 0, r00())).insert(qp(2, 0, r2x())), hx(l0_0(), Some((0nat, r00())), None), hx(l2_0(), Some((0nat, r2x())), None))
}

pub proof fn xf_11()
    ensures
        next_step(mc(), w10(), v11(), Step::Request(0, 2, 0, op_s1(), 0, ReqBranch::Commit)),
{
    reveal(v11);
    facts_w10();
    lemma_folds();
}

pub proof fn xfacts_11()
    ensures
        st_ok(v11(), l0_0(), l1_0(), l2_0(), ndx11(), Set::empty(), nt4(), 0, Set::empty()),
{
    reveal(v11);
    facts_w10();
    lemma_acts2(hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0(), hx(l2_0(), Some((0nat, r2x())), None));
    lemma_one_node(w10().nodes,
        nd(Set::empty().insert(qp(0, 0, r00())), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(),
            hx(l0_0(), Some((0nat, r00())), None), hx0(), hx0()),
        ndx11());
}

pub open spec fn ndx12() -> NodeSt<()> {
    ndx(Set::empty(), hx(l0_0(), Some((0nat, r00())), None), hx(l2_0(), Some((0nat, r2x())), None))
}

pub proof fn xf_12()
    ensures
        next_step(mc(), v11(), v12(), Step::Flush(0, apx1().parts)),
{
    reveal(v12);
    xfacts_11();
    assert(apx1().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn xfacts_12()
    ensures
        st_ok(v12(), l0_0(), l1_0(), l2_0(), ndx12(), wx1(), nt4(), 0, Set::empty()),
{
    reveal(v12);
    xfacts_11();
    let parts = apx1().parts;
    assert(ndx11().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(v11().nodes, ndx11(), ndx12());
}

pub open spec fn ndx13() -> NodeSt<()> {
    ndx(Set::empty(), hx(l0_1(), None, None), hx(lx2_1(), None, None))
}

pub proof fn xf_13()
    ensures
        next_step(mc(), v12(), v13(), Step::StoreReceive(apx1(), true)),
{
    reveal(v13);
    xfacts_12();
}

pub proof fn xfacts_13()
    ensures
        st_ok(v13(), l0_1(), l1_0(), lx2_1(), ndx13(), wx1(), nt4(), 0, Set::empty()),
{
    reveal(v13);
    xfacts_12();
    let s = v12();
    let w = apx1();
    lemma_sr2(s, w, true, 0, qp(0, 0, r00()), 2, qp(2, 0, r2x()));
    assert(l2_0().push(r2x()) == lx2_1());
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_1(), None, None), hx0(), hx(lx2_1(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt4());
    lemma_one_node(s.nodes, ndx12(), ndx13());
    assert(v13().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn xf_14()
    ensures
        next_step(mc(), v13(), v14(), Step::Deliver(0, 0, m0())),
{
    reveal(v14);
    xfacts_13();
    lemma_folds();
}

pub proof fn xfacts_14()
    ensures
        st_ok(v14(), l0_1(), l1_0(), lx2_1(), ndx13(), wx1(), nt14(), 0, Set::empty()),
{
    reveal(v14);
    xfacts_13();
}

pub open spec fn ndx15() -> NodeSt<()> {
    ndx(Set::empty().insert(qp(0, 1, r01())), hx(l0_1(), Some((1nat, r01())), None), hx(lx2_1(), None, None))
}

pub proof fn xf_15()
    ensures
        next_step(mc(), v14(), v15(), Step::Receive(0, 0, m0())),
{
    reveal(v15);
    xfacts_14();
    lemma_folds();
}

pub proof fn xfacts_15()
    ensures
        st_ok(v15(), l0_1(), l1_0(), lx2_1(), ndx15(), wx1(), nt14(), 0, Set::empty()),
{
    reveal(v15);
    xfacts_14();
    lemma_acts0(hx(l0_1(), None, None), hx0(), hx(lx2_1(), None, None), hx(l0_1(), Some((1nat, r01())), None));
    lemma_one_node(v14().nodes, ndx13(), ndx15());
}

pub open spec fn ndx16() -> NodeSt<()> {
    ndx(Set::empty(), hx(l0_1(), Some((1nat, r01())), None), hx(lx2_1(), None, None))
}

pub proof fn xf_16()
    ensures
        next_step(mc(), v15(), v16(), Step::Flush(0, apx2().parts)),
{
    reveal(v16);
    xfacts_15();
    assert(apx2().parts.dom() =~= Set::empty().insert(0nat));
}

pub proof fn xfacts_16()
    ensures
        st_ok(v16(), l0_1(), l1_0(), lx2_1(), ndx16(), wx2(), nt14(), 0, Set::empty()),
{
    reveal(v16);
    xfacts_15();
    let parts = apx2().parts;
    assert(ndx15().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(v15().nodes, ndx15(), ndx16());
}

pub open spec fn ndx17() -> NodeSt<()> {
    ndx(Set::empty(), hx(l0_2(), None, None), hx(lx2_1(), None, None))
}

pub proof fn xf_17()
    ensures
        next_step(mc(), v16(), v17(), Step::StoreReceive(apx2(), true)),
{
    reveal(v17);
    xfacts_16();
}

pub proof fn xfacts_17()
    ensures
        st_ok(v17(), l0_2(), l1_0(), lx2_1(), ndx17(), wx2(), ntx18(), 0, Set::empty()),
{
    reveal(v17);
    xfacts_16();
    let s = v16();
    let w = apx2();
    lemma_sr1(s, w, true, 0, qp(0, 1, r01()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_2(), None, None), hx0(), hx(lx2_1(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= ntx18());
    lemma_one_node(s.nodes, ndx16(), ndx17());
    assert(v17().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn xf_18()
    ensures
        next_step(mc(), v17(), v18(), Step::Deliver(0, 2, m2())),
{
    reveal(v18);
    xfacts_17();
    lemma_folds_x();
}

pub proof fn xfacts_18()
    ensures
        st_ok(v18(), l0_2(), l1_0(), lx2_1(), ndx17(), wx2(), ntx19(), 0, Set::empty()),
{
    reveal(v18);
    xfacts_17();
}

pub proof fn xf_19()
    ensures
        next_step(mc(), v18(), v19(), Step::Receive(0, 0, m2())),
{
    reveal(v19);
    xfacts_18();
    lemma_folds();
    assert(l0_2()[1] == r01());
}

pub proof fn xfacts_19()
    ensures
        st_ok(v19(), l0_2(), l1_0(), lx2_1(), ndx17(), wx2(), ntx20(), 0, Set::empty()),
{
    reveal(v19);
    xfacts_18();
}

pub open spec fn ndx20() -> NodeSt<()> {
    ndx(Set::empty().insert(qp(2, 1, r2y())), hx(l0_2(), None, None), hx(lx2_1(), Some((1nat, r2y())), None))
}

pub proof fn xf_20()
    ensures
        next_step(mc(), v19(), v20(), Step::ReceiveReply(0, 2, m2(), true)),
{
    reveal(v20);
    xfacts_19();
    lemma_folds_x();
}

pub proof fn xfacts_20()
    ensures
        st_ok(v20(), l0_2(), l1_0(), lx2_1(), ndx20(), wx2(), ntx20(), 0, Set::empty()),
{
    reveal(v20);
    xfacts_19();
    lemma_acts2(hx(l0_2(), None, None), hx0(), hx(lx2_1(), None, None), hx(lx2_1(), Some((1nat, r2y())), None));
    lemma_one_node(v19().nodes, ndx17(), ndx20());
}

pub open spec fn ndx21() -> NodeSt<()> {
    ndx(Set::empty(), hx(l0_2(), None, None), hx(lx2_1(), Some((1nat, r2y())), None))
}

pub proof fn xf_21()
    ensures
        next_step(mc(), v20(), v21(), Step::Flush(0, apx3().parts)),
{
    reveal(v21);
    xfacts_20();
    assert(apx3().parts.dom() =~= Set::empty().insert(2nat));
}

pub proof fn xfacts_21()
    ensures
        st_ok(v21(), l0_2(), l1_0(), lx2_1(), ndx21(), wx3(), ntx20(), 0, Set::empty()),
{
    reveal(v21);
    xfacts_20();
    let parts = apx3().parts;
    assert(ndx20().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(v20().nodes, ndx20(), ndx21());
}

pub proof fn xf_22()
    ensures
        next_step(mc(), v21(), v22(), Step::StoreReceive(apx3(), true)),
{
    reveal(v22);
    xfacts_21();
}

pub proof fn xfacts_22()
    ensures
        v22().store[0].log == l0_2(),
        v22().store[2].log == lx2_2(),
        v22().answers.contains(Answer::MsgReply(0, m2(), true, 1)),
{
    reveal(v22);
    reveal(v21);
    reveal(v20);
    reveal(v19);
    xfacts_21();
}

pub open spec fn ws_x(i: int) -> State<()> {
    if i <= 10 { ws(i) } else if i == 11 { v11() } else if i == 12 { v12() } else if i == 13 { v13() } else if i == 14 { v14() }
    else if i == 15 { v15() } else if i == 16 { v16() } else if i == 17 { v17() } else if i == 18 { v18() }
    else if i == 19 { v19() } else if i == 20 { v20() } else if i == 21 { v21() } else { v22() }
}

pub open spec fn xrun() -> Seq<State<()>> {
    Seq::new(23, |i: int| ws_x(i))
}

pub proof fn lemma_xstep(i: int)
    requires
        0 <= i < 22,
    ensures
        next(mc(), ws_x(i), ws_x(i + 1)),
{
    if i < 10 {
        lemma_mstep(i);
    } else if i == 10 {
        xf_11();
        assert(next_step(mc(), w10(), v11(), Step::Request(0, 2, 0, op_s1(), 0, ReqBranch::Commit)));
    } else if i == 11 {
        xf_12();
        assert(next_step(mc(), v11(), v12(), Step::Flush(0, apx1().parts)));
    } else if i == 12 {
        xf_13();
        assert(next_step(mc(), v12(), v13(), Step::StoreReceive(apx1(), true)));
    } else if i == 13 {
        xf_14();
        assert(next_step(mc(), v13(), v14(), Step::Deliver(0, 0, m0())));
    } else if i == 14 {
        xf_15();
        assert(next_step(mc(), v14(), v15(), Step::Receive(0, 0, m0())));
    } else if i == 15 {
        xf_16();
        assert(next_step(mc(), v15(), v16(), Step::Flush(0, apx2().parts)));
    } else if i == 16 {
        xf_17();
        assert(next_step(mc(), v16(), v17(), Step::StoreReceive(apx2(), true)));
    } else if i == 17 {
        xf_18();
        assert(next_step(mc(), v17(), v18(), Step::Deliver(0, 2, m2())));
    } else if i == 18 {
        xf_19();
        assert(next_step(mc(), v18(), v19(), Step::Receive(0, 0, m2())));
    } else if i == 19 {
        xf_20();
        assert(next_step(mc(), v19(), v20(), Step::ReceiveReply(0, 2, m2(), true)));
    } else if i == 20 {
        xf_21();
        assert(next_step(mc(), v20(), v21(), Step::Flush(0, apx3().parts)));
    } else {
        xf_22();
        assert(next_step(mc(), v21(), v22(), Step::StoreReceive(apx3(), true)));
    }
}

/// The id run is a run. At its end actor 0's log decided m0 only (Send, Apply(m0)), yet actor 0
/// answered m2 with m0's decision, applied, and actor 2's log journals m2 applied. So M-3 fails
/// on this run, and the stronger message-reply claim of kernel_core_proof.rs (the record is the
/// decision of that very message) is false here, while this file's SC-5(b) holds.
pub proof fn xrun_ok()
    ensures
        is_run(mc(), xrun()),
        forall|i: int| 0 <= i < xrun().len() ==> safety_core(mc(), #[trigger] xrun()[i]),
        m2() != m0() && m2().id == m0().id,
        xrun()[22].store[0].log == Seq::<Rec>::empty().push(r00()).push(r01()),
        forall|j: int| 0 <= j < xrun()[22].store[0].log.len() ==> xrun()[22].store[0].log[j].op != Op::Apply(m2())
            && xrun()[22].store[0].log[j].op != Op::Reject(m2()),
        xrun()[22].store[2].log[1].op == Op::Outcome(m2(), Res::Applied),
        xrun()[22].answers.contains(Answer::MsgReply(0, m2(), true, 1)),
        answer_true(xrun()[22], Answer::MsgReply(0, m2(), true, 1)),
        xrun()[22].store[0].log[1].op != Op::Apply(m2()),
        !m3_exact(xrun()[22]),
        m3_ids(xrun()[22]),
{
    let r = xrun();
    assert(r.len() == 23);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_xstep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    xfacts_22();
    assert(r[22] == v22());
    assert(l0_2() =~= Seq::<Rec>::empty().push(r00()).push(r01()));
    assert(r[22].answers.contains(Answer::MsgReply(0, m2(), true, 1)));
    assert(sc5b(r[22])) by {
        assert(safety_core(mc(), r[22]));
    }
    // M-3 as stated: actor 2's Outcome(m2, applied) at position 1, and no Apply(m2) in actor 0's log
    let s = r[22];
    assert(s.store[2].log[1] == r2y());
    assert(s.store[0].log[0] == r00() && s.store[0].log[1] == r01());
    assert(s.store.contains_key(2nat)) by {
        assert(s.store.contains_key(0nat) || true);
    }
    if m3_exact(s) {
        assert(s.store[2].log[1].op is Outcome);
        let p = choose|p: int| 0 <= p < s.store[0].log.len() && (#[trigger] s.store[0].log[p]).op == Op::Apply(m2());
        assert(p == 0 || p == 1);
    }
}

// =====================================================================================
// The key run (finding F8): actors 0 and 2 each commit Call(4, 0) under client key 5. A call's
// key is a digest of its move's key (and fixed step) only, as 3.1 and S-WORK-07 write it, so both
// calls get key 5 and their first attempts are one CallReq. The destination honours keys, so it
// performs once, and both calls journal answered. The run shares its first nine states with the
// main run.
// =====================================================================================

pub open spec fn rk3() -> Rec { rec(Key::Kernel(Digest::End(0, 1)), None, Op::End(0, 1, CallRes::Answer), None, 0, 0) }
pub open spec fn lk_3() -> Seq<Rec> { l2_2().push(rk3()) }

pub open spec fn apk1() -> Append { ap(two(0, qp(0, 0, r20()), 2, qp(2, 0, r20()))) }
pub open spec fn apk2() -> Append { ap(two(0, qp(0, 1, r21()), 2, qp(2, 1, r21()))) }
pub open spec fn apk3() -> Append { ap(two(0, qp(0, 2, rk3()), 2, qp(2, 2, rk3()))) }
pub open spec fn wk1() -> Set<Append> { Set::empty().insert(apk1()) }
pub open spec fn wk2() -> Set<Append> { wk1().insert(apk2()) }
pub open spec fn wk3() -> Set<Append> { wk2().insert(apk3()) }
pub open spec fn ntk18() -> Set<Net> { nt4().insert(Net::CallReq(0, 5, 1)) }
pub open spec fn ntk20() -> Set<Net> { ntk18().insert(Net::CallAns(5, 1, CallRes::Answer)) }
pub open spec fn bgk() -> Set<(nat, nat, nat)> { Set::empty().insert((0nat, 0nat, 1nat)).insert((2nat, 0nat, 1nat)) }

pub open spec fn ndk(ob: Set<Part>, began: Set<(nat, nat, nat)>, called: Set<(nat, nat, nat)>, x0: ActSt<()>, x2: ActSt<()>) -> NodeSt<()> {
    nd(ob, 0, began, called, Set::empty(), Map::empty(), Set::empty(), x0, hx0(), x2)
}

pub proof fn lemma_folds_k()
    ensures
        vfold(mc(), vw(lk_3())) == apply(mc(), f2_2(), 2, rk3()),
{
    lemma_folds();
    lemma_fold_push(mc(), empty_fold(mc()), 0, l2_2(), rk3());
}

#[verifier::opaque]
pub open spec fn u10() -> State<()> { staged(w9(), 0, 0, act(w9(), 0, 0), r20()) }           // Request(0, 0, k5, Call(4, 0))
#[verifier::opaque]
pub open spec fn u11() -> State<()> { staged(u10(), 0, 2, act(u10(), 0, 2), r20()) }         // Request(0, 2, k5, Call(4, 0))
#[verifier::opaque]
pub open spec fn u12() -> State<()> { flush_state(u11(), 0, apk1().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn u13() -> State<()> { sr_state(u12(), apk1(), true) }                        // StoreReceive: both Calls commit
#[verifier::opaque]
pub open spec fn u14() -> State<()> { staged(u13(), 0, 0, act(u13(), 0, 0), r21()) }         // Begin(0, 0, q0)
#[verifier::opaque]
pub open spec fn u15() -> State<()> { staged(u14(), 0, 2, act(u14(), 0, 2), r21()) }         // Begin(0, 2, q0)
#[verifier::opaque]
pub open spec fn u16() -> State<()> { flush_state(u15(), 0, apk2().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn u17() -> State<()> { sr_state(u16(), apk2(), true) }                        // StoreReceive: both Begins noted
#[verifier::opaque]
pub open spec fn u18() -> State<()> {                                                        // SendCall(0, 0, q0, 1)
    let nd = u17().nodes[0];
    with_net(
        with_node(u17(), 0, NodeSt { began: nd.began.remove((0nat, 0nat, 1nat)), called: nd.called.insert((0nat, 0nat, 1nat)), ..nd }),
        Net::CallReq(0, 5, 1),
    )
}
#[verifier::opaque]
pub open spec fn u19() -> State<()> {                                                        // SendCall(0, 2, q0, 1): the same CallReq
    let nd = u18().nodes[0];
    with_net(
        with_node(u18(), 0, NodeSt { began: nd.began.remove((2nat, 0nat, 1nat)), called: nd.called.insert((2nat, 0nat, 1nat)), ..nd }),
        Net::CallReq(0, 5, 1),
    )
}
#[verifier::opaque]
pub open spec fn u20() -> State<()> { with_net(perform_state(mc(), u19(), 0, 5), Net::CallAns(5, 1, CallRes::Answer)) }  // Perform: answers
#[verifier::opaque]
pub open spec fn u21() -> State<()> { with_net(perform_state(mc(), u20(), 0, 5), Net::CallAns(5, 1, CallRes::Answer)) }  // Perform again: no new effect
#[verifier::opaque]
pub open spec fn u22() -> State<()> { staged(u21(), 0, 0, act(u21(), 0, 0), rk3()) }         // EndCall(0, 0, q0, 1, answer)
#[verifier::opaque]
pub open spec fn u23() -> State<()> { staged(u22(), 0, 2, act(u22(), 0, 2), rk3()) }         // EndCall(0, 2, q0, 1, answer)
#[verifier::opaque]
pub open spec fn u24() -> State<()> { flush_state(u23(), 0, apk3().parts) }                  // Flush(0)
#[verifier::opaque]
pub open spec fn u25() -> State<()> { sr_state(u24(), apk3(), true) }                        // StoreReceive: both calls answered

pub proof fn kf_10()
    ensures
        next_step(mc(), w9(), u10(), Step::Request(0, 0, 5, Op::Call(4, 0), 0, ReqBranch::Commit)),
{
    reveal(u10);
    facts_w9();
    lemma_folds();
}

pub open spec fn ndk10() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 0, r20())), Set::empty(), Set::empty(), hx(l2_0(), Some((0nat, r20())), None), hx0())
}

pub proof fn kfacts_10()
    ensures
        st_ok(u10(), l2_0(), l1_0(), l2_0(), ndk10(), Set::empty(), nt4(), 0, Set::empty()),
{
    reveal(u10);
    facts_w9();
    lemma_acts0(hx0(), hx0(), hx0(), hx(l2_0(), Some((0nat, r20())), None));
    lemma_one_node(w9().nodes, n_setup(hx0(), hx0(), hx0()), ndk10());
}

pub open spec fn ndk11() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 0, r20())).insert(qp(2, 0, r20())), Set::empty(), Set::empty(), hx(l2_0(), Some((0nat, r20())), None),
        hx(l2_0(), Some((0nat, r20())), None))
}

pub proof fn kf_11()
    ensures
        next_step(mc(), u10(), u11(), Step::Request(0, 2, 5, Op::Call(4, 0), 0, ReqBranch::Commit)),
{
    reveal(u11);
    kfacts_10();
    lemma_folds();
}

pub proof fn kfacts_11()
    ensures
        st_ok(u11(), l2_0(), l1_0(), l2_0(), ndk11(), Set::empty(), nt4(), 0, Set::empty()),
{
    reveal(u11);
    kfacts_10();
    lemma_acts2(hx(l2_0(), Some((0nat, r20())), None), hx0(), hx0(), hx(l2_0(), Some((0nat, r20())), None));
    lemma_one_node(u10().nodes, ndk10(), ndk11());
}

pub open spec fn ndk12() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty(), Set::empty(), hx(l2_0(), Some((0nat, r20())), None), hx(l2_0(), Some((0nat, r20())), None))
}

pub proof fn kf_12()
    ensures
        next_step(mc(), u11(), u12(), Step::Flush(0, apk1().parts)),
{
    reveal(u12);
    kfacts_11();
    assert(apk1().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn kfacts_12()
    ensures
        st_ok(u12(), l2_0(), l1_0(), l2_0(), ndk12(), wk1(), nt4(), 0, Set::empty()),
{
    reveal(u12);
    kfacts_11();
    let parts = apk1().parts;
    assert(ndk11().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(u11().nodes, ndk11(), ndk12());
}

pub open spec fn ndk13() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty(), Set::empty(), hx(l2_1(), None, None), hx(l2_1(), None, None))
}

pub proof fn kf_13()
    ensures
        next_step(mc(), u12(), u13(), Step::StoreReceive(apk1(), true)),
{
    reveal(u13);
    kfacts_12();
}

pub proof fn kfacts_13()
    ensures
        st_ok(u13(), l2_1(), l1_0(), l2_1(), ndk13(), wk1(), nt4(), 0, Set::empty()),
{
    reveal(u13);
    kfacts_12();
    let s = u12();
    let w = apk1();
    lemma_sr2(s, w, true, 0, qp(0, 0, r20()), 2, qp(2, 0, r20()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l2_1(), None, None), hx0(), hx(l2_1(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt4());
    lemma_one_node(s.nodes, ndk12(), ndk13());
    assert(u13().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub open spec fn ndk14() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 1, r21())), Set::empty(), Set::empty(), hx(l2_1(), Some((1nat, r21())), None), hx(l2_1(), None, None))
}

pub proof fn kf_14()
    ensures
        next_step(mc(), u13(), u14(), Step::Begin(0, 0, 0)),
{
    reveal(u14);
    kfacts_13();
    lemma_folds();
}

pub proof fn kfacts_14()
    ensures
        st_ok(u14(), l2_1(), l1_0(), l2_1(), ndk14(), wk1(), nt4(), 0, Set::empty()),
{
    reveal(u14);
    kfacts_13();
    lemma_acts0(hx(l2_1(), None, None), hx0(), hx(l2_1(), None, None), hx(l2_1(), Some((1nat, r21())), None));
    lemma_one_node(u13().nodes, ndk13(), ndk14());
}

pub open spec fn ndk15() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 1, r21())).insert(qp(2, 1, r21())), Set::empty(), Set::empty(), hx(l2_1(), Some((1nat, r21())), None),
        hx(l2_1(), Some((1nat, r21())), None))
}

pub proof fn kf_15()
    ensures
        next_step(mc(), u14(), u15(), Step::Begin(0, 2, 0)),
{
    reveal(u15);
    kfacts_14();
    lemma_folds();
}

pub proof fn kfacts_15()
    ensures
        st_ok(u15(), l2_1(), l1_0(), l2_1(), ndk15(), wk1(), nt4(), 0, Set::empty()),
{
    reveal(u15);
    kfacts_14();
    lemma_acts2(hx(l2_1(), Some((1nat, r21())), None), hx0(), hx(l2_1(), None, None), hx(l2_1(), Some((1nat, r21())), None));
    lemma_one_node(u14().nodes, ndk14(), ndk15());
}

pub open spec fn ndk16() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty(), Set::empty(), hx(l2_1(), Some((1nat, r21())), None), hx(l2_1(), Some((1nat, r21())), None))
}

pub proof fn kf_16()
    ensures
        next_step(mc(), u15(), u16(), Step::Flush(0, apk2().parts)),
{
    reveal(u16);
    kfacts_15();
    assert(apk2().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn kfacts_16()
    ensures
        st_ok(u16(), l2_1(), l1_0(), l2_1(), ndk16(), wk2(), nt4(), 0, Set::empty()),
{
    reveal(u16);
    kfacts_15();
    let parts = apk2().parts;
    assert(ndk15().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(u15().nodes, ndk15(), ndk16());
}

pub open spec fn ndk17() -> NodeSt<()> {
    ndk(Set::empty(), bgk(), Set::empty(), hx(l2_2(), None, None), hx(l2_2(), None, None))
}

pub proof fn kf_17()
    ensures
        next_step(mc(), u16(), u17(), Step::StoreReceive(apk2(), true)),
{
    reveal(u17);
    kfacts_16();
}

pub proof fn kfacts_17()
    ensures
        st_ok(u17(), l2_2(), l1_0(), l2_2(), ndk17(), wk2(), nt4(), 0, Set::empty()),
{
    reveal(u17);
    kfacts_16();
    let s = u16();
    let w = apk2();
    lemma_sr2(s, w, true, 0, qp(0, 1, r21()), 2, qp(2, 1, r21()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l2_2(), None, None), hx0(), hx(l2_2(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= bgk());
    assert(s.net.union(sr_net(s, w, true)) =~= nt4());
    lemma_one_node(s.nodes, ndk16(), ndk17());
    assert(u17().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub open spec fn ndk18() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty().insert((2nat, 0nat, 1nat)), Set::empty().insert((0nat, 0nat, 1nat)), hx(l2_2(), None, None),
        hx(l2_2(), None, None))
}

pub proof fn kf_18()
    ensures
        next_step(mc(), u17(), u18(), Step::SendCall(0, 0, 0, 1)),
{
    reveal(u18);
    kfacts_17();
    lemma_folds();
}

pub proof fn kfacts_18()
    ensures
        st_ok(u18(), l2_2(), l1_0(), l2_2(), ndk18(), wk2(), ntk18(), 0, Set::empty()),
{
    reveal(u18);
    kfacts_17();
    assert(bgk().remove((0nat, 0nat, 1nat)) =~= Set::<(nat, nat, nat)>::empty().insert((2nat, 0nat, 1nat)));
    lemma_one_node(u17().nodes, ndk17(), ndk18());
}

pub open spec fn ndk19() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty(), Set::empty().insert((0nat, 0nat, 1nat)).insert((2nat, 0nat, 1nat)), hx(l2_2(), None, None),
        hx(l2_2(), None, None))
}

pub proof fn kf_19()
    ensures
        next_step(mc(), u18(), u19(), Step::SendCall(0, 2, 0, 1)),
{
    reveal(u19);
    kfacts_18();
    lemma_folds();
}

pub proof fn kfacts_19()
    ensures
        st_ok(u19(), l2_2(), l1_0(), l2_2(), ndk19(), wk2(), ntk18(), 0, Set::empty()),
{
    reveal(u19);
    kfacts_18();
    assert(Set::<(nat, nat, nat)>::empty().insert((2nat, 0nat, 1nat)).remove((2nat, 0nat, 1nat)) =~= Set::<(nat, nat, nat)>::empty());
    assert(ntk18().insert(Net::CallReq(0, 5, 1)) =~= ntk18());
    lemma_one_node(u18().nodes, ndk18(), ndk19());
}

pub proof fn kf_20()
    ensures
        next_step(mc(), u19(), u20(), Step::Perform(0, 5, 1, PerformBranch::Answer)),
{
    reveal(u20);
    kfacts_19();
}

pub proof fn kfacts_20()
    ensures
        st_ok(u20(), l2_2(), l1_0(), l2_2(), ndk19(), wk2(), ntk20(), 0, dn1()),
        u20().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u20);
    kfacts_19();
    reveal(u19);
    reveal(u18);
    reveal(u17);
    reveal(u16);
    reveal(u15);
    reveal(u14);
    reveal(u13);
    reveal(u12);
    reveal(u11);
    reveal(u10);
    reveal(w9);
    reveal(w8);
    reveal(w7);
    reveal(w6);
    reveal(w5);
    reveal(w4);
    reveal(w3);
    reveal(w2);
    reveal(w1);
    reveal(w0);
}

pub proof fn kf_21()
    ensures
        next_step(mc(), u20(), u21(), Step::Perform(0, 5, 1, PerformBranch::Answer)),
{
    reveal(u21);
    kfacts_20();
}

pub proof fn kfacts_21()
    ensures
        st_ok(u21(), l2_2(), l1_0(), l2_2(), ndk19(), wk2(), ntk20(), 0, dn1()),
        u21().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u21);
    kfacts_20();
    assert(ntk20().insert(Net::CallAns(5, 1, CallRes::Answer)) =~= ntk20());
}

pub open spec fn ndk22() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 2, rk3())), Set::empty(), Set::empty().insert((0nat, 0nat, 1nat)).insert((2nat, 0nat, 1nat)),
        hx(l2_2(), Some((2nat, rk3())), None), hx(l2_2(), None, None))
}

pub proof fn kf_22()
    ensures
        next_step(mc(), u21(), u22(), Step::EndCall(0, 0, 0, 1, CallRes::Answer)),
{
    reveal(u22);
    kfacts_21();
    lemma_folds();
}

pub proof fn kfacts_22()
    ensures
        st_ok(u22(), l2_2(), l1_0(), l2_2(), ndk22(), wk2(), ntk20(), 0, dn1()),
        u22().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u22);
    kfacts_21();
    lemma_acts0(hx(l2_2(), None, None), hx0(), hx(l2_2(), None, None), hx(l2_2(), Some((2nat, rk3())), None));
    lemma_one_node(u21().nodes, ndk19(), ndk22());
}

pub open spec fn ndk23() -> NodeSt<()> {
    ndk(Set::empty().insert(qp(0, 2, rk3())).insert(qp(2, 2, rk3())), Set::empty(),
        Set::empty().insert((0nat, 0nat, 1nat)).insert((2nat, 0nat, 1nat)), hx(l2_2(), Some((2nat, rk3())), None),
        hx(l2_2(), Some((2nat, rk3())), None))
}

pub proof fn kf_23()
    ensures
        next_step(mc(), u22(), u23(), Step::EndCall(0, 2, 0, 1, CallRes::Answer)),
{
    reveal(u23);
    kfacts_22();
    lemma_folds();
}

pub proof fn kfacts_23()
    ensures
        st_ok(u23(), l2_2(), l1_0(), l2_2(), ndk23(), wk2(), ntk20(), 0, dn1()),
        u23().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u23);
    kfacts_22();
    lemma_acts2(hx(l2_2(), Some((2nat, rk3())), None), hx0(), hx(l2_2(), None, None), hx(l2_2(), Some((2nat, rk3())), None));
    lemma_one_node(u22().nodes, ndk22(), ndk23());
}

pub open spec fn ndk24() -> NodeSt<()> {
    ndk(Set::empty(), Set::empty(), Set::empty().insert((0nat, 0nat, 1nat)).insert((2nat, 0nat, 1nat)), hx(l2_2(), Some((2nat, rk3())), None),
        hx(l2_2(), Some((2nat, rk3())), None))
}

pub proof fn kf_24()
    ensures
        next_step(mc(), u23(), u24(), Step::Flush(0, apk3().parts)),
{
    reveal(u24);
    kfacts_23();
    assert(apk3().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(Set::<nat>::empty().insert(0nat).insert(2nat).len() == 2) by {
        assert(Set::<nat>::empty().insert(0nat).len() == 1);
    }
}

pub proof fn kfacts_24()
    ensures
        st_ok(u24(), l2_2(), l1_0(), l2_2(), ndk24(), wk3(), ntk20(), 0, dn1()),
        u24().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u24);
    kfacts_23();
    let parts = apk3().parts;
    assert(ndk23().outbox.filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(u23().nodes, ndk23(), ndk24());
}

pub proof fn kf_25()
    ensures
        next_step(mc(), u24(), u25(), Step::StoreReceive(apk3(), true)),
{
    reveal(u25);
    kfacts_24();
}

pub proof fn kfacts_25()
    ensures
        u25().store[0].log == lk_3(),
        u25().store[2].log == lk_3(),
        u25().performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    reveal(u25);
    kfacts_24();
}

pub open spec fn ws_k(i: int) -> State<()> {
    if i <= 9 { ws(i) } else if i == 10 { u10() } else if i == 11 { u11() } else if i == 12 { u12() } else if i == 13 { u13() }
    else if i == 14 { u14() } else if i == 15 { u15() } else if i == 16 { u16() } else if i == 17 { u17() }
    else if i == 18 { u18() } else if i == 19 { u19() } else if i == 20 { u20() } else if i == 21 { u21() }
    else if i == 22 { u22() } else if i == 23 { u23() } else if i == 24 { u24() } else { u25() }
}

pub open spec fn krun() -> Seq<State<()>> {
    Seq::new(26, |i: int| ws_k(i))
}

pub proof fn lemma_kstep(i: int)
    requires
        0 <= i < 25,
    ensures
        next(mc(), ws_k(i), ws_k(i + 1)),
{
    if i < 9 {
        lemma_mstep(i);
    } else if i == 9 {
        kf_10();
        assert(next_step(mc(), w9(), u10(), Step::Request(0, 0, 5, Op::Call(4, 0), 0, ReqBranch::Commit)));
    } else if i == 10 {
        kf_11();
        assert(next_step(mc(), u10(), u11(), Step::Request(0, 2, 5, Op::Call(4, 0), 0, ReqBranch::Commit)));
    } else if i == 11 {
        kf_12();
        assert(next_step(mc(), u11(), u12(), Step::Flush(0, apk1().parts)));
    } else if i == 12 {
        kf_13();
        assert(next_step(mc(), u12(), u13(), Step::StoreReceive(apk1(), true)));
    } else if i == 13 {
        kf_14();
        assert(next_step(mc(), u13(), u14(), Step::Begin(0, 0, 0)));
    } else if i == 14 {
        kf_15();
        assert(next_step(mc(), u14(), u15(), Step::Begin(0, 2, 0)));
    } else if i == 15 {
        kf_16();
        assert(next_step(mc(), u15(), u16(), Step::Flush(0, apk2().parts)));
    } else if i == 16 {
        kf_17();
        assert(next_step(mc(), u16(), u17(), Step::StoreReceive(apk2(), true)));
    } else if i == 17 {
        kf_18();
        assert(next_step(mc(), u17(), u18(), Step::SendCall(0, 0, 0, 1)));
    } else if i == 18 {
        kf_19();
        assert(next_step(mc(), u18(), u19(), Step::SendCall(0, 2, 0, 1)));
    } else if i == 19 {
        kf_20();
        assert(next_step(mc(), u19(), u20(), Step::Perform(0, 5, 1, PerformBranch::Answer)));
    } else if i == 20 {
        kf_21();
        assert(next_step(mc(), u20(), u21(), Step::Perform(0, 5, 1, PerformBranch::Answer)));
    } else if i == 21 {
        kf_22();
        assert(next_step(mc(), u21(), u22(), Step::EndCall(0, 0, 0, 1, CallRes::Answer)));
    } else if i == 22 {
        kf_23();
        assert(next_step(mc(), u22(), u23(), Step::EndCall(0, 2, 0, 1, CallRes::Answer)));
    } else if i == 23 {
        kf_24();
        assert(next_step(mc(), u23(), u24(), Step::Flush(0, apk3().parts)));
    } else {
        kf_25();
        assert(next_step(mc(), u24(), u25(), Step::StoreReceive(apk3(), true)));
    }
}

/// The key run is a run. At its end two actors' logs each hold a committed Call(4, 0) whose one
/// attempt ended answered, while the destination performed key 5 once: one of the two outside
/// effects was never performed.
pub proof fn krun_ok()
    ensures
        is_run(mc(), krun()),
        forall|i: int| 0 <= i < krun().len() ==> safety_core(mc(), #[trigger] krun()[i]),
        krun()[25].store[0].log[0].op == Op::Call(4, 0) && krun()[25].store[2].log[0].op == Op::Call(4, 0),
        krun()[25].store[0].log[2].op == Op::End(0, 1, CallRes::Answer),
        krun()[25].store[2].log[2].op == Op::End(0, 1, CallRes::Answer),
        krun()[25].performed == Map::<(nat, nat), nat>::empty().insert((0nat, 5nat), 1nat),
{
    let r = krun();
    assert(r.len() == 26);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_kstep(i);
    }
    theorem_runs(mc(), r);
    kfacts_25();
    assert(r[25] == u25());
}

// =====================================================================================
// The change run, blocked (finding F9's run, on the repaired model). In kernel_full_witness.rs the
// control holder commits a second change, takes a snapshot of c past both changes, unloads c and
// loads it from the snapshot, and Barrier for change 1 answers change 2's receipt (its state 83;
// br0 false). Here the run keeps its first 81 states (the main run's first 77, then Request of
// change 2, Flush, StoreReceive and the Snapshot), and then: Unload of c is not a step; Sync loads
// c from the snapshot instead, so c's view starts at position 6, past both changes; and the only
// Barrier step there gives change 1's own receipt, the record at position 4. So the old run's
// Barrier step is not a step, and the state it reached is in no run (brun_ok).
// =====================================================================================

pub open spec fn rb5() -> Rec { rec(Key::Client(0), cl(Op::Change), Op::Change, None, 1, 1) }
pub open spec fn l1_6() -> Seq<Rec> { l1_5().push(rb5()) }
pub open spec fn f1_6() -> Folded<()> { apply(mc(), f1_5(), 5, rb5()) }
pub open spec fn apb() -> Append { ap(one(1, qp(1, 5, rb5()))) }
pub open spec fn wrb() -> Set<Append> { wr12().insert(apb()) }
pub open spec fn vsnap() -> View<()> { View { j0: 6, st: f1_6(), recs: Seq::empty() } }

/// Node 0 in the change run: the barrier phase's node, with c's state as given.
pub open spec fn nbb(ob: Set<Part>, x1: ActSt<()>) -> NodeSt<()> {
    nd(ob, 1, Set::empty(), bg1(), cnt3(), qr1(), Set::empty(), hx(l0_6(), None, None), x1, hx(l2_6(), None, None))
}

pub proof fn lemma_folds_b()
    ensures
        vfold(mc(), vw(l1_6())) == f1_6(),
        fold(mc(), l1_6()) == f1_6(),
        l1_6().len() == 6,
        f1_5().ver == 1,
        f1_6().ver == 2,
        f1_6().cp == 1,
        f1_6().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)),
        f1_3().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)).insert(8nat, Hold::Claimed(ck2(), 0)),
        f1_6().out =~= Map::<nat, OutE>::empty(),
        f1_6().calls =~= Map::<nat, CallE>::empty(),
        f1_6().live =~= Map::<nat, (nat, nat)>::empty(),
        f1_6().seen.contains_key(Key::Client(0)),
        f1_6().seen[Key::Client(0)] == (5nat, cl(Op::Change), 1int, None::<(Message, bool)>),
        !f1_5().seen.contains_key(Key::Client(0)),
        !f1_3().seen.contains_key(Key::Claim(Ck { a: 0, k: 3, e: 1, p: 5 })),
        f1_5().changes.contains_key(1) && f1_5().changes[1] == (4nat, Key::Client(9), cl(Op::Change)),
        f1_6().changes.contains_key(1) && f1_6().changes[1] == (4nat, Key::Client(9), cl(Op::Change)),
        f1_6().changes.contains_key(2) && f1_6().changes[2] == (5nat, Key::Client(0), cl(Op::Change)),
{
    let c = mc();
    lemma_folds();
    lemma_fold_push(c, empty_fold(c), 0, l1_5(), rb5());
    assert(f1_1().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Claimed(ck1(), 0)));
    assert(f1_2().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)));
    assert(f1_3().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)).insert(8nat, Hold::Claimed(ck2(), 0)));
    assert(f1_4().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)));
    assert(f1_5().hold =~= Map::<nat, Hold>::empty().insert(9nat, Hold::Bound(ck1(), 0)));
    assert(f1_1().seen.dom() =~= Set::empty().insert(Key::Claim(ck1())));
    assert(f1_2().seen.dom() =~= f1_1().seen.dom().insert(Key::Kernel(Digest::Bind(ck1()))));
    assert(f1_3().seen.dom() =~= f1_2().seen.dom().insert(Key::Claim(ck2())));
    assert(f1_4().seen.dom() =~= f1_3().seen.dom().insert(Key::Kernel(Digest::Release(ck2()))));
    assert(f1_5().seen.dom() =~= f1_4().seen.dom().insert(Key::Client(9)));
}

#[verifier::opaque]
pub open spec fn b1() -> State<()> { staged(w76(), 0, 1, act(w76(), 0, 1), rb5()) }        // Request(0, c, k0, Change)
#[verifier::opaque]
pub open spec fn b2() -> State<()> { flush_state(b1(), 0, apb().parts) }                     // Flush(0)
#[verifier::opaque]
pub open spec fn b3() -> State<()> { sr_state(b2(), apb(), true) }                           // StoreReceive: no answer for Change
#[verifier::opaque]
pub open spec fn b4() -> State<()> { snapshot_state(mc(), b3(), 0, 1, 6) }                  // Snapshot(0, c, 6): past both changes
/// c's state for node 0 once Sync has re-read c from the store: its view and disk are load(c),
/// the snapshot at 6 with no records after it.
pub open spec fn us1() -> ActSt<()> { ActSt { view: vsnap(), disk: vsnap(), ..hx(l1_6(), None, None) } }

#[verifier::opaque]
pub open spec fn b5() -> State<()> { sync_state(b4(), 0, 1) }                                // Sync(0, c): loads c from the snapshot
#[verifier::opaque]
pub open spec fn b6() -> State<()> {                                                         // Barrier(0, 1): change 1's own receipt
    with_answer(
        with_answer(b5(), Some(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4))),
        Some(Answer::ChangeAnswered(1, log_lens(b5()))),
    )
}

/// The state kernel_full_witness.rs's change run reached with its Barrier step (its state 83, from
/// the same view of c): change 2's receipt, given with ChangeAnswered(1).
pub open spec fn b7bad() -> State<()> {
    with_answer(
        with_answer(b5(), Some(Answer::Receipt(1, Key::Client(0), cl(Op::Change), 5))),
        Some(Answer::ChangeAnswered(1, log_lens(b5()))),
    )
}

/// Unload of c is not a step, at b4 or anywhere: c is never unloaded (4.2).
pub proof fn bblock_unload()
    ensures
        forall|s: State<()>, s2: State<()>, n: nat, t: Option<nat>| !#[trigger] next_step(mc(), s, s2, Step::Unload(n, 1, t)),
{
}

pub proof fn bf_1()
    ensures
        next_step(mc(), w76(), b1(), Step::Request(0, 1, 0, Op::Change, 0, ReqBranch::Commit)),
{
    reveal(b1);
    facts_w76();
    lemma_folds();
    lemma_folds_b();
}

pub proof fn bfacts_1()
    ensures
        st_ok(b1(), l0_6(), l1_5(), l2_6(), nbb(Set::empty().insert(qp(1, 5, rb5())), hx(l1_5(), Some((5nat, rb5())), None)), wr12(), nt73(), 1, dn1()),
{
    reveal(b1);
    facts_w76();
    lemma_acts1(hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None), hx(l1_5(), Some((5nat, rb5())), None));
    lemma_one_node(w76().nodes, ndb(cnt3(), Set::empty()), nbb(Set::empty().insert(qp(1, 5, rb5())), hx(l1_5(), Some((5nat, rb5())), None)));
}

pub proof fn bf_2()
    ensures
        next_step(mc(), b1(), b2(), Step::Flush(0, apb().parts)),
{
    reveal(b2);
    bfacts_1();
    assert(apb().parts.dom() =~= Set::empty().insert(1nat));
    assert(Set::<nat>::empty().insert(1nat).len() == 1);
}

pub proof fn bfacts_2()
    ensures
        st_ok(b2(), l0_6(), l1_5(), l2_6(), nbb(Set::empty(), hx(l1_5(), Some((5nat, rb5())), None)), wrb(), nt73(), 1, dn1()),
{
    reveal(b2);
    bfacts_1();
    let parts = apb().parts;
    assert(Set::empty().insert(qp(1, 5, rb5())).filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(b1().nodes, nbb(Set::empty().insert(qp(1, 5, rb5())), hx(l1_5(), Some((5nat, rb5())), None)), nbb(Set::empty(), hx(l1_5(), Some((5nat, rb5())), None)));
}

pub proof fn bf_3()
    ensures
        next_step(mc(), b2(), b3(), Step::StoreReceive(apb(), true)),
{
    reveal(b3);
    bfacts_2();
}

pub proof fn bfacts_3()
    ensures
        st_ok(b3(), l0_6(), l1_6(), l2_6(), nbb(Set::empty(), hx(l1_6(), None, None)), wrb(), nt73(), 1, dn1()),
{
    reveal(b3);
    bfacts_2();
    let s = b2();
    let w = apb();
    lemma_sr1(s, w, true, 1, qp(1, 5, rb5()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_6(), None, None), hx(l1_6(), None, None), hx(l2_6(), None, None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= nt73());
    lemma_one_node(s.nodes, nbb(Set::empty(), hx(l1_5(), Some((5nat, rb5())), None)), nbb(Set::empty(), hx(l1_6(), None, None)));
    assert(b3().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

pub proof fn bf_4()
    ensures
        next_step(mc(), b3(), b4(), Step::Snapshot(0, 1, 6)),
{
    reveal(b4);
    bfacts_3();
    lemma_folds_b();
}

/// After the snapshot: c's store holds the snapshot at 6, the fold of its whole log.
pub proof fn bfacts_4()
    ensures
        b4().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat),
        b4().store[0] == b3().store[0],
        b4().store[2] == b3().store[2],
        b4().store[1] == (AStore { snap_state: f1_6(), snap_pos: 6, ..b3().store[1] }),
        b4().nodes == b3().nodes,
        b4().wire == b3().wire,
        b4().net == b3().net,
        b4().now == b3().now,
        b4().lease_rec == b3().lease_rec,
        b4().answers == b3().answers,
{
    reveal(b4);
    bfacts_3();
    lemma_folds_b();
    assert(l1_6().subrange(0, 6) =~= l1_6());
    assert(fold_from(mc(), empty_fold(mc()), 0, l1_6()) == f1_6());
}

pub proof fn bf_5()
    ensures
        next_step(mc(), b4(), b5(), Step::Sync(0, 1)),
{
    reveal(b5);
    bfacts_4();
    bfacts_3();
    assert(b4().store.contains_key(1nat));
}

pub proof fn bfacts_5()
    ensures
        b5().store == b4().store,
        b5().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, nbb(Set::empty(), us1())),
        b5().wire == b4().wire,
        b5().net == b4().net,
        b5().now == b4().now,
        b5().answers == b4().answers,
        act(b5(), 0, 1).view == vsnap(),
        act(b5(), 0, 1).loaded,
{
    reveal(b5);
    bfacts_4();
    bfacts_3();
    lemma_folds_b();
    assert(b4().store[1].log.subrange(6, 6) =~= Seq::<Rec>::empty());
    assert(g_load(b4(), 0, 1) == vsnap());
    lemma_acts1(hx(l0_6(), None, None), hx(l1_6(), None, None), hx(l2_6(), None, None), us1());
    lemma_one_node(b4().nodes, nbb(Set::empty(), hx(l1_6(), None, None)), nbb(Set::empty(), us1()));
}

/// The only Barrier step at b5: node 0, for change 1 (the only change counted), and it gives
/// change 1's own receipt, the record at position 4, read from changes in the snapshot's state.
pub proof fn bf_6_only(s2: State<()>, n: nat, v: nat)
    requires
        next_step(mc(), b5(), s2, Step::Barrier(n, v)),
    ensures
        n == 0,
        v == 1,
        s2 == b6(),
{
    reveal(b6);
    bfacts_5();
    bfacts_4();
    bfacts_3();
    lemma_folds_b();
    assert(b5().nodes.contains_key(n));
    assert(n == 0);
    assert(app_actor(mc(), 0));
    assert(b5().nodes[0].counted.contains((v, 0nat)));
    assert(vfold(mc(), vsnap()) == f1_6());
}

pub proof fn bf_6()
    ensures
        next_step(mc(), b5(), b6(), Step::Barrier(0, 1)),
{
    reveal(b6);
    bfacts_5();
    bfacts_4();
    bfacts_3();
    lemma_folds_b();
    assert(vfold(mc(), vsnap()) == f1_6());
    assert(b5().net.contains(Net::AdoptAck(0, 1, hs3())));
    assert forall|a: nat| #[trigger] app_actor(mc(), a) implies b5().nodes[0].counted.contains((1nat, a)) by {}
}

pub open spec fn ws_b(i: int) -> State<()> {
    if i <= 76 { ws(i) } else if i == 77 { b1() } else if i == 78 { b2() } else if i == 79 { b3() } else if i == 80 { b4() }
    else if i == 81 { b5() } else { b6() }
}

/// The change run on the repaired model: the main run's first 77 states, then Request of change 2,
/// Flush, StoreReceive, Snapshot past both changes, Sync of c (in place of Unload and Load), and
/// Barrier for change 1.
pub open spec fn brun() -> Seq<State<()>> {
    Seq::new(83, |i: int| ws_b(i))
}

pub proof fn lemma_bstep_run(i: int)
    requires
        0 <= i < 82,
    ensures
        next(mc(), ws_b(i), ws_b(i + 1)),
{
    if i < 76 {
        lemma_mstep(i);
    } else if i == 76 {
        bf_1();
        assert(next_step(mc(), w76(), b1(), Step::Request(0, 1, 0, Op::Change, 0, ReqBranch::Commit)));
    } else if i == 77 {
        bf_2();
        assert(next_step(mc(), b1(), b2(), Step::Flush(0, apb().parts)));
    } else if i == 78 {
        bf_3();
        assert(next_step(mc(), b2(), b3(), Step::StoreReceive(apb(), true)));
    } else if i == 79 {
        bf_4();
        assert(next_step(mc(), b3(), b4(), Step::Snapshot(0, 1, 6)));
    } else if i == 80 {
        bf_5();
        assert(next_step(mc(), b4(), b5(), Step::Sync(0, 1)));
    } else {
        bf_6();
        assert(next_step(mc(), b5(), b6(), Step::Barrier(0, 1)));
    }
}

/// The change run is a run.
pub proof fn brun_is_run()
    ensures
        is_run(mc(), brun()),
        brun().len() == 83,
        brun()[81] == b5(),
        brun()[82] == b6(),
{
    let r = brun();
    assert(r.len() == 83);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_bstep_run(i);
    }
}

/// No ChangeAnswered(2) in b5 or b6: binv, on every state of every run, says change 2 is answered
/// only once every actor is safe for it, and node 0 holds actor 0 under its current epoch having
/// adopted change 1 only.
pub proof fn brun_no_ca2()
    ensures
        forall|lens: Map<nat, nat>| !#[trigger] b5().answers.contains(Answer::ChangeAnswered(2, lens)),
        forall|lens: Map<nat, nat>| !#[trigger] b6().answers.contains(Answer::ChangeAnswered(2, lens)),
{
    let r = brun();
    brun_is_run();
    lemma_run_minv(mc(), r, 81);
    lemma_run_minv(mc(), r, 82);
    bfacts_5();
    bfacts_4();
    bfacts_3();
    reveal(b6);
    let s = b5();
    let s6 = b6();
    assert(s6.store == s.store);
    assert(s6.nodes == s.nodes);
    assert forall|lens: Map<nat, nat>| !#[trigger] s.answers.contains(Answer::ChangeAnswered(2, lens)) by {
        if s.answers.contains(Answer::ChangeAnswered(2, lens)) {
            assert(app_actor(mc(), 0));
            assert(safe(mc(), s, 2, 0));
            assert(active_now(s, 0, 0));
            assert(holders_ok(s, 0, 2));
        }
    }
    assert forall|lens: Map<nat, nat>| !#[trigger] s6.answers.contains(Answer::ChangeAnswered(2, lens)) by {
        if s6.answers.contains(Answer::ChangeAnswered(2, lens)) {
            assert(app_actor(mc(), 0));
            assert(safe(mc(), s6, 2, 0));
            assert(active_now(s6, 0, 0));
            assert(holders_ok(s6, 0, 2));
        }
    }
}

/// The F9 change run is blocked on the repaired model, and its bad state is unreachable.
///   - Unload of c, the old run's step 81, is not a step (bblock_unload).
///   - Loaded from the snapshot by Sync instead (b5), c's view starts at position 6, past both
///     changes. The only Barrier step there is Barrier(0, 1), and it gives change 1's own receipt,
///     the record at position 4 (bf_6_only), so the old run's Barrier step, which gave change 2's
///     receipt with ChangeAnswered(1) (b7bad), is not a step: no Barrier(n, v) takes b5 to b7bad.
///   - b7bad is in no run at all: BR-0's state form holds on every state of every run
///     (theorem_runs_f9fix), and fails at b7bad, which holds change 2's receipt and no
///     ChangeAnswered(2).
///   - On the run to b6, BR-0 holds in both forms, and BR-1 with 3.8's answeredSeq, both halves
///     (theorem_runs_f9fix); b6 holds no receipt naming change 2's record.
pub proof fn brun_ok()
    ensures
        is_run(mc(), brun()),
        forall|s: State<()>, s2: State<()>, n: nat, t: Option<nat>| !#[trigger] next_step(mc(), s, s2, Step::Unload(n, 1, t)),
        act(b5(), 0, 1).view.j0 == 6 && act(b5(), 0, 1).loaded,
        b5().store[1].log.len() == 6,
        b5().store[1].log[4].op == Op::Change && fold(mc(), b5().store[1].log.subrange(0, 5)).ver == 1,
        b5().store[1].log[5].op == Op::Change && fold(mc(), b5().store[1].log.subrange(0, 6)).ver == 2,
        forall|s2: State<()>, n: nat, v: nat| #[trigger] next_step(mc(), b5(), s2, Step::Barrier(n, v)) ==> s2 == b6(),
        b6().answers.contains(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4)),
        !b6().answers.contains(Answer::Receipt(1, Key::Client(0), cl(Op::Change), 5)),
        forall|n: nat, v: nat| !#[trigger] next_step(mc(), b5(), b7bad(), Step::Barrier(n, v)),
        !br0(mc(), b7bad()),
        forall|run: Seq<State<()>>, i: int| is_run(mc(), run) && 0 <= i < run.len() ==> #[trigger] run[i] != b7bad(),
        forall|i: int| 0 <= i < brun().len() ==> br0(mc(), #[trigger] brun()[i]) && br1_seq_refusals(mc(), brun()[i]),
        forall|i: int| 0 <= i < brun().len() - 1 ==> br0_by_step(mc(), #[trigger] brun()[i], brun()[i + 1]),
        br1_seq_moves(mc(), brun()),
{
    let c = mc();
    let r = brun();
    brun_is_run();
    bblock_unload();
    theorem_runs(c, r);
    theorem_runs_mech(c, r);
    theorem_runs_f9fix(c, r);
    brun_logs();
    brun_receipts();
    assert forall|s2: State<()>, n: nat, v: nat| #[trigger] next_step(mc(), b5(), s2, Step::Barrier(n, v)) implies s2 == b6() by {
        bf_6_only(s2, n, v);
    }
    brun_bad();
}

/// c's log at b5: change 1 at position 4, change 2 at position 5.
pub proof fn brun_logs()
    ensures
        act(b5(), 0, 1).view.j0 == 6 && act(b5(), 0, 1).loaded,
        b5().store[1].log.len() == 6,
        b5().store[1].log[4].op == Op::Change && fold(mc(), b5().store[1].log.subrange(0, 5)).ver == 1,
        b5().store[1].log[5].op == Op::Change && fold(mc(), b5().store[1].log.subrange(0, 6)).ver == 2,
{
    bfacts_5();
    bfacts_4();
    bfacts_3();
    lemma_folds();
    lemma_folds_b();
    assert(b5().store[1].log == l1_6());
    assert(l1_6().subrange(0, 5) =~= l1_5());
    assert(l1_6().subrange(0, 6) =~= l1_6());
    assert(l1_6()[4] == r14());
    assert(l1_6()[5] == rb5());
}

/// BR-0's state form at b6, from theorem_runs_f9fix.
pub proof fn brun_br0_b6()
    ensures
        br0(mc(), b6()),
{
    let r = brun();
    brun_is_run();
    theorem_runs_f9fix(mc(), r);
    assert(br0(mc(), r[82]));
}

/// b6 holds change 1's receipt, and none naming change 2's record: BR-0 holds at b6, and b6 has no
/// ChangeAnswered(2).
#[verifier::spinoff_prover]
pub proof fn brun_receipts()
    ensures
        b6().answers.contains(Answer::Receipt(1, Key::Client(9), cl(Op::Change), 4)),
        !b6().answers.contains(Answer::Receipt(1, Key::Client(0), cl(Op::Change), 5)),
{
    let c = mc();
    brun_br0_b6();
    brun_logs();
    brun_no_ca2();
    bfacts_5();
    bfacts_4();
    reveal(b6);
    let s = b6();
    let l = s.store[1].log;
    assert(c.ctl == 1);
    assert(s.store == b5().store);
    assert(s.store.contains_key(1));
    assert(5 < l.len() && l[5].op == Op::Change);
    assert(fold(c, l.subrange(0, 6)).ver == 2);
    if s.answers.contains(Answer::Receipt(1, Key::Client(0), cl(Op::Change), 5)) {
        assert(s.answers.contains(Answer::Receipt(c.ctl, Key::Client(0), cl(Op::Change), 5)));
        assert(exists|lens: Map<nat, nat>| #[trigger] s.answers.contains(Answer::ChangeAnswered(fold(c, s.store[c.ctl].log.subrange(0, 6)).ver, lens)));
        let lens = choose|lens: Map<nat, nat>| #[trigger] s.answers.contains(Answer::ChangeAnswered(fold(c, s.store[c.ctl].log.subrange(0, 6)).ver, lens));
        assert(s.answers.contains(Answer::ChangeAnswered(2, lens)));
    }
}

/// No state of any run is b7bad: BR-0's state form holds on every state of every run.
pub proof fn brun_bad_in_run(run: Seq<State<()>>, i: int)
    requires
        is_run(mc(), run),
        0 <= i < run.len(),
        !br0(mc(), b7bad()),
    ensures
        run[i] != b7bad(),
{
    theorem_runs_f9fix(mc(), run);
    assert(br0(mc(), run[i]));
}

/// The old run's Barrier step is not a step here, and its state is in no run.
pub proof fn brun_bad()
    ensures
        forall|n: nat, v: nat| !#[trigger] next_step(mc(), b5(), b7bad(), Step::Barrier(n, v)),
        !br0(mc(), b7bad()),
        forall|run: Seq<State<()>>, i: int| is_run(mc(), run) && 0 <= i < run.len() ==> #[trigger] run[i] != b7bad(),
{
    let c = mc();
    brun_receipts();
    brun_logs();
    brun_no_ca2();
    let s = b7bad();
    let r5 = Answer::Receipt(1, Key::Client(0), cl(Op::Change), 5);
    assert(s.answers.contains(r5));
    assert(s.store == b5().store);
    assert forall|n: nat, v: nat| !#[trigger] next_step(mc(), b5(), b7bad(), Step::Barrier(n, v)) by {
        if next_step(mc(), b5(), b7bad(), Step::Barrier(n, v)) {
            bf_6_only(b7bad(), n, v);
            assert(b6().answers.contains(r5));
        }
    }
    assert forall|lens: Map<nat, nat>| !#[trigger] s.answers.contains(Answer::ChangeAnswered(2, lens)) by {
        assert(!b5().answers.contains(Answer::ChangeAnswered(2, lens)));
    }
    bfacts_5();
    bfacts_4();
    assert(c.ctl == 1);
    assert(s.store.contains_key(1));
    assert(s.store.contains_key(c.ctl) && 5 < s.store[c.ctl].log.len() && s.store[c.ctl].log[5].op == Op::Change);
    assert(fold(c, s.store[c.ctl].log.subrange(0, 6)).ver == 2);
    assert(!br0(c, s));
    assert forall|run: Seq<State<()>>, i: int| is_run(mc(), run) && 0 <= i < run.len() implies #[trigger] run[i] != b7bad() by {
        brun_bad_in_run(run, i);
    }
}

// =====================================================================================
// The claim-id run (finding F10; U-2 fails). A claim id is digest(a, k, epoch, p): it names no
// slot and no operation. In the main run actor 0's client key 2 asked for use 8 (claim ck2,
// granted) and its Spend(7, 8) was refused at GotClaim; the client then retries key 2 with
// Spend(7, 9) at the same epoch and position, so the new attempt gets the same claim id ck2, and
// GotClaim takes ck2's old grant (for use 8) for it. Spend(7, 9) commits carrying ck2, while use 9
// is already spent by key 1's Spend. The run shares its first 56 states with the main run.
// =====================================================================================

pub open spec fn pendg() -> Pend { Pend { ck: ck2(), k: 2, op: Op::Spend(7, 9), who: 0 } }
pub open spec fn rg5() -> Rec { rec(Key::Client(2), cl(Op::Spend(7, 9)), Op::Spend(7, 9), Some(ck2()), 0, 0) }
pub open spec fn lg_6() -> Seq<Rec> { l0_5().push(rg5()) }
pub open spec fn apg() -> Append { ap(one(0, qp(0, 5, rg5()))) }
pub open spec fn ntg1() -> Set<Net> { nt53().insert(Net::ClaimReq(ck2(), 0, 1, 9)) }

#[verifier::opaque]
pub open spec fn g1() -> State<()> {                                                         // Request(0, 0, k2, Spend(7, 9)): claim ck2 again
    with_net(with_act(w55(), 0, 0, ActSt { pend: Some(pendg()), ..act(w55(), 0, 0) }), Net::ClaimReq(ck2(), 0, 1, 9))
}
#[verifier::opaque]
pub open spec fn g2() -> State<()> { staged(g1(), 0, 0, ActSt { pend: None, ..act(g1(), 0, 0) }, rg5()) }  // GotClaim: ck2's old grant
#[verifier::opaque]
pub open spec fn g3() -> State<()> { flush_state(g2(), 0, apg().parts) }                     // Flush(0)
#[verifier::opaque]
pub open spec fn g4() -> State<()> { sr_state(g3(), apg(), true) }                           // StoreReceive: a second Spend of use 9

pub proof fn gf_1()
    ensures
        next_step(mc(), w55(), g1(), Step::Request(0, 0, 2, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)),
{
    reveal(g1);
    facts_w55();
    lemma_folds();
}

pub proof fn gfacts_1()
    ensures
        st_ok(g1(), l0_5(), l1_3(), l2_4(), ndc(Set::empty(), hx(l0_5(), None, Some(pendg())), hx(l1_3(), None, None), hx(l2_4(), None, None)), wr8(), ntg1(), 0, dn1()),
{
    reveal(g1);
    facts_w55();
    lemma_acts0(hx(l0_5(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l0_5(), None, Some(pendg())));
    lemma_one_node(w55().nodes, nd55(), ndc(Set::empty(), hx(l0_5(), None, Some(pendg())), hx(l1_3(), None, None), hx(l2_4(), None, None)));
}

pub proof fn gf_2()
    ensures
        next_step(mc(), g1(), g2(), Step::GotClaim(0, 0, ClaimRes::Granted)),
{
    reveal(g2);
    gfacts_1();
    lemma_folds();
    assert(ntg1().contains(Net::ClaimAns(ck2(), ClaimRes::Granted)));
}

pub proof fn gfacts_2()
    ensures
        st_ok(g2(), l0_5(), l1_3(), l2_4(), ndc(Set::empty().insert(qp(0, 5, rg5())), hx(l0_5(), Some((5nat, rg5())), None), hx(l1_3(), None, None), hx(l2_4(), None, None)), wr8(), ntg1(), 0, dn1()),
{
    reveal(g2);
    gfacts_1();
    lemma_acts0(hx(l0_5(), None, Some(pendg())), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l0_5(), Some((5nat, rg5())), None));
    lemma_one_node(g1().nodes, ndc(Set::empty(), hx(l0_5(), None, Some(pendg())), hx(l1_3(), None, None), hx(l2_4(), None, None)), ndc(Set::empty().insert(qp(0, 5, rg5())), hx(l0_5(), Some((5nat, rg5())), None), hx(l1_3(), None, None), hx(l2_4(), None, None)));
}

pub proof fn gf_3()
    ensures
        next_step(mc(), g2(), g3(), Step::Flush(0, apg().parts)),
{
    reveal(g3);
    gfacts_2();
    assert(apg().parts.dom() =~= Set::empty().insert(0nat));
    assert(Set::<nat>::empty().insert(0nat).len() == 1);
}

pub proof fn gfacts_3()
    ensures
        st_ok(g3(), l0_5(), l1_3(), l2_4(), ndc(Set::empty(), hx(l0_5(), Some((5nat, rg5())), None), hx(l1_3(), None, None), hx(l2_4(), None, None)), wr8().insert(apg()), ntg1(), 0, dn1()),
{
    reveal(g3);
    gfacts_2();
    let parts = apg().parts;
    assert(Set::empty().insert(qp(0, 5, rg5())).filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_one_node(g2().nodes, ndc(Set::empty().insert(qp(0, 5, rg5())), hx(l0_5(), Some((5nat, rg5())), None), hx(l1_3(), None, None), hx(l2_4(), None, None)), ndc(Set::empty(), hx(l0_5(), Some((5nat, rg5())), None), hx(l1_3(), None, None), hx(l2_4(), None, None)));
}

pub proof fn gf_4()
    ensures
        next_step(mc(), g3(), g4(), Step::StoreReceive(apg(), true)),
{
    reveal(g4);
    gfacts_3();
}

pub proof fn gfacts_4()
    ensures
        g4().store.contains_key(0) && g4().store.contains_key(1),
        g4().store[0].log == lg_6(),
        g4().store[1].log == l1_3(),
{
    reveal(g4);
    gfacts_3();
}

pub open spec fn ws_g(i: int) -> State<()> {
    if i <= 55 { ws(i) } else if i == 56 { g1() } else if i == 57 { g2() } else if i == 58 { g3() } else { g4() }
}

pub open spec fn grun() -> Seq<State<()>> {
    Seq::new(60, |i: int| ws_g(i))
}

pub proof fn lemma_gstep(i: int)
    requires
        0 <= i < 59,
    ensures
        next(mc(), ws_g(i), ws_g(i + 1)),
{
    if i < 55 {
        lemma_mstep(i);
    } else if i == 55 {
        gf_1();
        assert(next_step(mc(), w55(), g1(), Step::Request(0, 0, 2, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)));
    } else if i == 56 {
        gf_2();
        assert(next_step(mc(), g1(), g2(), Step::GotClaim(0, 0, ClaimRes::Granted)));
    } else if i == 57 {
        gf_3();
        assert(next_step(mc(), g2(), g3(), Step::Flush(0, apg().parts)));
    } else {
        gf_4();
        assert(next_step(mc(), g3(), g4(), Step::StoreReceive(apg(), true)));
    }
}

/// The claim-id run is a run. At its end actor 0's log holds Spend(7, 9) twice, at positions 4
/// (carrying ck1, the claim on use 9) and 5 (carrying ck2, whose Claim in the control actor's log
/// is on use 8). So U-2 is false on this run (finding F10). With two values of a unique key the
/// same run gives two records open with one value (U-1). Every property kernel_f9fix_proof.rs
/// proves holds on it.
pub proof fn grun_ok()
    ensures
        is_run(mc(), grun()),
        grun()[59].store[0].log[4].op == Op::Spend(7, 9) && grun()[59].store[0].log[4].carries == Some(ck1()),
        grun()[59].store[0].log[5].op == Op::Spend(7, 9) && grun()[59].store[0].log[5].carries == Some(ck2()),
        grun()[59].store[1].log[2].op == Op::Claim(ck2(), 0, 8),
        !u2(grun()[59]),
        u3(grun()[59]) && u4(grun()[59]),
{
    let r = grun();
    assert(r.len() == 60);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_gstep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    assert(r[59] == g4());
    gfacts_4();
    let s = g4();
    assert(s.store[0].log[4] == r04());
    assert(s.store[0].log[5] == rg5());
    assert(s.store[1].log[2] == r12());
}

/// valid's claim part as protocol 3.2 writes it, with U-3's holder actor and slot (claim_on_slot),
/// is false at the end of the claim-id run (finding F10): the Spend(7, 9) at position 5 of actor
/// 0's log carries ck2, its claim target is use 9 at the control actor 1, and actor 1's log holds
/// Claim(ck1, 0, 9), Bind(ck1) and Claim(ck2, 0, 8), but no Claim(ck2, 0, 9). So Spend(7, 9)
/// committed holding no claim on use 9, against SPEC S-COMMIT-04 and S-POLICY-04.
pub proof fn grun_slot_false()
    ensures
        !claim_on_slot(mc(), grun()[59]),
{
    grun_ok();
    let r = grun();
    assert(r[59] == g4());
    gfacts_4();
    let s = g4();
    let c = mc();
    assert(s.store[0].log[5] == rg5());
    assert(claim_target(c, Op::Spend(7, 9)) == (1nat, 9nat));
    assert(l1_3().len() == 3);
    assert(l1_3()[0] == r10());
    assert(l1_3()[1] == r11());
    assert(l1_3()[2] == r12());
    if claim_on_slot(c, s) {
        assert(s.store[0].log[5].carries is Some);
        let q = choose|q: int| 0 <= q < s.store[1].log.len() && (#[trigger] s.store[1].log[q]).op == Op::Claim(ck2(), 0, 9);
        assert(0 <= q < 3);
        assert(s.store[1].log[q].op == Op::Claim(ck2(), 0, 9));
        assert(false);
    }
}

// =====================================================================================
// The taken run (S-2(d)'s second clause fails; the claims model's Finding 2). Actor 0 asks for
// use 9, which its own Spend under key 1 holds bound. GrantClaim answers taken(0): a2 is the
// claiming actor, and the answer is true. S-2(d)'s first clause holds: the control actor's log
// binds use 9 to actor 0. The run shares its first 56 states with the main run.
// =====================================================================================

pub open spec fn ck3() -> Ck { Ck { a: 0, k: 3, e: 1, p: 5 } }
pub open spec fn pendt() -> Pend { Pend { ck: ck3(), k: 3, op: Op::Spend(7, 9), who: 0 } }
pub open spec fn ntt1() -> Set<Net> { nt53().insert(Net::ClaimReq(ck3(), 0, 1, 9)) }

#[verifier::opaque]
pub open spec fn t1() -> State<()> {                                                         // Request(0, 0, k3, Spend(7, 9)): a claim
    with_net(with_act(w55(), 0, 0, ActSt { pend: Some(pendt()), ..act(w55(), 0, 0) }), Net::ClaimReq(ck3(), 0, 1, 9))
}
#[verifier::opaque]
pub open spec fn t2() -> State<()> { with_net(t1(), Net::ClaimAns(ck3(), ClaimRes::Taken(0))) }  // GrantClaim(0, c, ck3): taken(0)

pub proof fn tf_1()
    ensures
        next_step(mc(), w55(), t1(), Step::Request(0, 0, 3, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)),
{
    reveal(t1);
    facts_w55();
    lemma_folds();
}

pub proof fn tfacts_1()
    ensures
        st_ok(t1(), l0_5(), l1_3(), l2_4(), ndc(Set::empty(), hx(l0_5(), None, Some(pendt())), hx(l1_3(), None, None), hx(l2_4(), None, None)), wr8(), ntt1(), 0, dn1()),
{
    reveal(t1);
    facts_w55();
    lemma_acts0(hx(l0_5(), None, None), hx(l1_3(), None, None), hx(l2_4(), None, None), hx(l0_5(), None, Some(pendt())));
    lemma_one_node(w55().nodes, nd55(), ndc(Set::empty(), hx(l0_5(), None, Some(pendt())), hx(l1_3(), None, None), hx(l2_4(), None, None)));
}

pub proof fn tf_2()
    ensures
        next_step(mc(), t1(), t2(), Step::GrantClaim(0, 1, ck3(), 0, 9)),
{
    reveal(t2);
    tfacts_1();
    lemma_folds();
    lemma_folds_b();
}

pub open spec fn ws_t(i: int) -> State<()> {
    if i <= 55 { ws(i) } else if i == 56 { t1() } else { t2() }
}

pub open spec fn trun() -> Seq<State<()>> {
    Seq::new(58, |i: int| ws_t(i))
}

pub proof fn lemma_tstep(i: int)
    requires
        0 <= i < 57,
    ensures
        next(mc(), ws_t(i), ws_t(i + 1)),
{
    if i < 55 {
        lemma_mstep(i);
    } else if i == 55 {
        tf_1();
        assert(next_step(mc(), w55(), t1(), Step::Request(0, 0, 3, Op::Spend(7, 9), 0, ReqBranch::NeedsClaim)));
    } else {
        tf_2();
        assert(next_step(mc(), t1(), t2(), Step::GrantClaim(0, 1, ck3(), 0, 9)));
    }
}

/// The taken run is a run. At its end the wire holds ClaimAns(ck3, taken(0)) for actor 0's own
/// claim ck3: S-2(d)'s second clause is false, while its first clause holds on the step.
pub proof fn trun_ok()
    ensures
        is_run(mc(), trun()),
        trun()[57].net.contains(Net::ClaimAns(ck3(), ClaimRes::Taken(0))),
        ck3().a == 0,
        !s2d_not_self(trun()[57]),
        s2d_step(mc(), trun()[56], trun()[57]),
{
    let r = trun();
    assert(r.len() == 58);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_tstep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    assert(r[57] == t2());
    reveal(t2);
    assert(t2().net.contains(Net::ClaimAns(ck3(), ClaimRes::Taken(0))));
}

// =====================================================================================
// Branch runs (added 1 November): short runs off the main run and the Raft run that take
// branches those runs do not. Each is checked as a run, and theorem_runs and theorem_runs_mech
// apply to it.
//   Run Y, off w13 (16 states): StoreReceive of the batch ap1 again, refused on G-POS (a stutter);
//     then the client's retry of key 0: Request's repeat branch gives the first receipt from the
//     index (G-FP).
//   Run Z, off w12 (16 states): Sync(0, 0) while actor 0's part is in flight and not in the
//     outbox: G-SETTLE sends the same part again, alone (z1); that copy lands and is confirmed
//     (z2); the original two-part Append ap1 is then refused whole, though its actor-2 part's
//     position is still free (S-6's refused case, z2 again).
//   Run A, off w71 (74 states): after change 1 is committed and before node 0 adopts it, Request
//     stages a part for actor 0 under cp 0 and does not send it (a1); Adopt(0, 1) drops it and
//     clears its slot, since the slot holds the part it drops (F4's clearing branch, a2).
//   Run Q, the Raft run and one step (7 states): Sync(0, 0) after node 1's election finds the
//     store's epoch moved on, so node 0 becomes a Follower of actor 0 (Sync's lost-epoch branch).
// =====================================================================================

// ---- Run Y: a refused StoreReceive, then Request's repeat branch

/// The first receipt of key 0's move, given again for the client's retry.
pub open spec fn rcpt0() -> Answer {
    Answer::Receipt(0, Key::Client(0), cl(op_s0()), 0)
}

#[verifier::opaque]
pub open spec fn y2() -> State<()> { with_answer(w13(), Some(rcpt0())) }                    // Request(0, 0, k0, Send(0, Arm(5, 0))) again

/// StoreReceive of ap1 again: its actor-0 part names position 0, which is filled, so the whole
/// Append is refused and nothing changes.
pub proof fn yf_1()
    ensures
        next_step(mc(), w13(), w13(), Step::StoreReceive(ap1(), true)),
        !accepts(mc(), w13(), ap1()),
{
    facts_w13();
    assert(ap1().parts.contains_key(0nat));
    assert(ap1().parts[0nat] == qp(0, 0, r00()));
    assert(l0_1().len() == 1);
    assert(!g_pos(w13().store[0nat], ap1().parts[0nat]));
}

/// The retry of key 0 with the same fingerprint: the index has key 0 at position 0 (G-DEDUP),
/// the fingerprints match (G-FP), so Request gives the first receipt again.
pub proof fn yf_2()
    ensures
        next_step(mc(), w13(), y2(), Step::Request(0, 0, 0, op_s0(), 0, ReqBranch::Commit)),
        g_dedup(mc(), vfold(mc(), act(w13(), 0, 0).view), Key::Client(0), clock(w13(), 0)),
        y2().answers.contains(rcpt0()),
{
    reveal(y2);
    facts_w13();
    lemma_folds();
    assert(f0_1().seen.contains_key(Key::Client(0)));
    assert(f0_1().seen[Key::Client(0)] == (0nat, cl(op_s0()), 0int, None::<(Message, bool)>));
}

pub open spec fn ws_y(i: int) -> State<()> {
    if i <= 13 { ws(i) } else if i == 14 { w13() } else { y2() }
}

pub open spec fn yrun() -> Seq<State<()>> {
    Seq::new(16, |i: int| ws_y(i))
}

pub proof fn lemma_ystep(i: int)
    requires
        0 <= i < 15,
    ensures
        next(mc(), ws_y(i), ws_y(i + 1)),
{
    if i < 13 {
        lemma_mstep(i);
    } else if i == 13 {
        yf_1();
        assert(next_step(mc(), w13(), w13(), Step::StoreReceive(ap1(), true)));
    } else {
        yf_2();
        assert(next_step(mc(), w13(), y2(), Step::Request(0, 0, 0, op_s0(), 0, ReqBranch::Commit)));
    }
}

/// Run Y is a run, and every property kernel_f9fix_proof.rs proves holds on it.
pub proof fn yrun_ok()
    ensures
        is_run(mc(), yrun()),
        yrun()[15].answers.contains(rcpt0()),
{
    let r = yrun();
    assert(r.len() == 16);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_ystep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    yf_2();
    assert(r[15] == y2());
}

// ---- Run Z: G-SETTLE's resend, its copy lands, and the original batch is refused whole

/// Sync's resend of actor 0's part in flight, alone.
pub open spec fn aps() -> Append { ap(one(0, qp(0, 0, r00()))) }

pub open spec fn ndz2() -> NodeSt<()> {
    nd(Set::empty(), 0, Set::empty(), Set::empty(), Set::empty(), Map::empty(), Set::empty(), hx(l0_1(), None, None), hx0(),
        hx(l2_0(), Some((0nat, r20())), None))
}

#[verifier::opaque]
pub open spec fn z1() -> State<()> { sync_state(w12(), 0, 0) }                              // Sync(0, 0): G-SETTLE
#[verifier::opaque]
pub open spec fn z2() -> State<()> { sr_state(z1(), aps(), true) }                          // StoreReceive of the resend

pub proof fn zf_1()
    ensures
        next_step(mc(), w12(), z1(), Step::Sync(0, 0)),
{
    reveal(z1);
    facts_w12();
}

/// After the Sync: node 0 and every store as in w12, and the resend in the wire.
pub proof fn zfacts_1()
    ensures
        st_ok(z1(), l0_0(), l1_0(), l2_0(), nd12(), wr1().insert(aps()), nt4(), 0, Set::empty()),
        !wr1().contains(aps()),
        z1().answers == w12().answers,
{
    reveal(z1);
    facts_w12();
    let s = w12();
    let x = act(s, 0, 0);
    assert(x == hx(l0_0(), Some((0nat, r00())), None));
    assert(g_load(s, 0, 0) == vw(l0_0())) by {
        assert(s.store[0nat].log.subrange(0, 0) =~= l0_0());
    }
    assert(!s.nodes[0nat].outbox.contains(qp(0, 0, r00())));
    assert(g_settle(s, 0, 0, qp(0, 0, r00())));
    let y = ActSt { view: g_load(s, 0, 0), disk: g_load(s, 0, 0), inflight: x.inflight, role: x.role, pend: x.pend, ..x };
    assert(y == x);
    lemma_acts0(hx(l0_0(), Some((0nat, r00())), None), hx0(), hx(l2_0(), Some((0nat, r20())), None), x);
    lemma_one_node(s.nodes, nd12(), nd12());
    assert(with_act(s, 0, 0, y) == s) by {
        assert(s.nodes.insert(0nat, nd12()) =~= s.nodes);
    }
    assert(Append { n: 0, parts: Map::<nat, Part>::empty().insert(0nat, qp(0, 0, r00())) } == aps());
    assert(ap1().parts.dom() =~= Set::empty().insert(0nat).insert(2nat));
    assert(ap1() != aps()) by {
        assert(ap1().parts.contains_key(2nat));
        assert(!aps().parts.contains_key(2nat));
    }
}

pub proof fn zf_2()
    ensures
        next_step(mc(), z1(), z2(), Step::StoreReceive(aps(), true)),
{
    reveal(z2);
    zfacts_1();
}

/// After the resend lands: actor 0's log holds r00, confirmed; actor 2's part is still in flight.
pub proof fn zfacts_2()
    ensures
        st_ok(z2(), l0_1(), l1_0(), l2_0(), ndz2(), wr1().insert(aps()), nt4(), 0, Set::empty()),
{
    reveal(z2);
    zfacts_1();
    let s = z1();
    let w = aps();
    lemma_sr1(s, w, true, 0, qp(0, 0, r00()));
    assert(sr_acts(s, w, true) =~= acts3(hx(l0_1(), None, None), hx0(), hx(l2_0(), Some((0nat, r20())), None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= Set::<(nat, nat, nat)>::empty());
    assert(s.net.union(sr_net(s, w, true)) =~= nt4());
    lemma_one_node(s.nodes, nd12(), ndz2());
    assert(z2().store.dom() =~= Set::empty().insert(0nat).insert(1nat).insert(2nat));
}

/// ap1 again: its actor-0 part's position is filled, so the whole two-part Append is refused,
/// though its actor-2 part names actor 2's next position (S-6: whole or none).
pub proof fn zf_3()
    ensures
        next_step(mc(), z2(), z2(), Step::StoreReceive(ap1(), true)),
        !accepts(mc(), z2(), ap1()),
        g_epoch(z2().store[2nat], ap1().parts[2nat]) && g_pos(z2().store[2nat], ap1().parts[2nat]),
{
    zfacts_2();
    assert(ap1().parts.contains_key(0nat));
    assert(ap1().parts[0nat] == qp(0, 0, r00()));
    assert(ap1().parts[2nat] == qp(2, 0, r20()));
    assert(l0_1().len() == 1);
    assert(!g_pos(z2().store[0nat], ap1().parts[0nat]));
}

pub open spec fn ws_z(i: int) -> State<()> {
    if i <= 12 { ws(i) } else if i == 13 { z1() } else { z2() }
}

pub open spec fn zrun() -> Seq<State<()>> {
    Seq::new(16, |i: int| ws_z(i))
}

pub proof fn lemma_zstep(i: int)
    requires
        0 <= i < 15,
    ensures
        next(mc(), ws_z(i), ws_z(i + 1)),
{
    if i < 12 {
        lemma_mstep(i);
    } else if i == 12 {
        zf_1();
        assert(next_step(mc(), w12(), z1(), Step::Sync(0, 0)));
    } else if i == 13 {
        zf_2();
        assert(next_step(mc(), z1(), z2(), Step::StoreReceive(aps(), true)));
    } else {
        zf_3();
        assert(next_step(mc(), z2(), z2(), Step::StoreReceive(ap1(), true)));
    }
}

/// Run Z is a run, and every property kernel_f9fix_proof.rs proves holds on it.
pub proof fn zrun_ok()
    ensures
        is_run(mc(), zrun()),
        zrun()[13].wire.contains(aps()) && !zrun()[12].wire.contains(aps()),
{
    let r = zrun();
    assert(r.len() == 16);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_zstep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    zfacts_1();
    facts_w12();
    assert(r[12] == w12() && r[13] == z1());
}

// ---- Run A: Adopt drops an unsent part and clears its slot (F4)

/// A move on actor 0 staged under cp 0 after change 1 is committed, before node 0 adopts it.
pub open spec fn ra0() -> Rec { rec(Key::Client(5), cl(Op::Arm(6, 2)), Op::Arm(6, 2), None, 1, 0) }

pub open spec fn nda1() -> NodeSt<()> {
    ndc(Set::empty().insert(qp(0, 6, ra0())), hx(l0_6(), Some((6nat, ra0())), None), hx(l1_5(), None, None), hx(l2_6(), None, None))
}

#[verifier::opaque]
pub open spec fn a1() -> State<()> { staged(w71(), 0, 0, act(w71(), 0, 0), ra0()) }         // Request(0, 0, k5, Arm(6, 2)): cp 0
#[verifier::opaque]
pub open spec fn a2() -> State<()> { adopt_state(mc(), a1(), 0, 1) }                       // Adopt(0, 1): drops it, clears its slot

/// Actor 0's index at w71 has no key 5, and its cp is 0.
pub proof fn lemma_folds_a()
    ensures
        !f0_6().seen.contains_key(Key::Client(5)),
        f0_6().cp == 0,
{
    lemma_folds();
    assert(f0_1().seen.dom() =~= Set::empty().insert(Key::Client(0)));
    assert(f0_2().seen.dom() =~= f0_1().seen.dom().insert(Key::Kernel(Digest::Decision(0))));
    assert(f0_3().seen.dom() =~= f0_2().seen.dom().insert(Key::Kernel(Digest::Outcome(0))));
    assert(f0_4().seen.dom() =~= f0_3().seen.dom().insert(Key::Fire(1)));
    assert(f0_5().seen.dom() =~= f0_4().seen.dom().insert(Key::Client(1)));
    assert(f0_6().seen.dom() =~= f0_5().seen.dom().insert(Key::Kernel(Digest::Abandon(ck2()))));
}

pub proof fn af_1()
    ensures
        next_step(mc(), w71(), a1(), Step::Request(0, 0, 5, Op::Arm(6, 2), 0, ReqBranch::Commit)),
{
    reveal(a1);
    facts_w71();
    lemma_folds();
    lemma_folds_a();
}

pub proof fn afacts_1()
    ensures
        st_ok(a1(), l0_6(), l1_5(), l2_6(), nda1(), wr12(), nt59(), 1, dn1()),
{
    reveal(a1);
    facts_w71();
    lemma_acts0(hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None), hx(l0_6(), Some((6nat, ra0())), None));
    lemma_one_node(w71().nodes, nd71(), nda1());
}

pub proof fn af_2()
    ensures
        next_step(mc(), a1(), a2(), Step::Adopt(0, 1)),
{
    reveal(a2);
    afacts_1();
    lemma_folds();
    assert(a1().store[1].log.subrange(0, 5) =~= l1_5());
}

/// After Adopt: the part is gone from the outbox and its slot is clear, as in w72.
pub proof fn afacts_2()
    ensures
        st_ok(a2(), l0_6(), l1_5(), l2_6(), ndb(Set::empty(), Set::empty()), wr12(), nt59(), 1, dn1()),
        slot_dropped(mc(), nda1(), 0, 1),
{
    reveal(a2);
    afacts_1();
    let nd0 = nda1();
    let q = qp(0, 6, ra0());
    assert(nd0.outbox.contains(q) && dropped(mc(), q, 1) && nd0.acts[0nat].inflight == Some((q.p, q.r)));
    assert(slot_dropped(mc(), nd0, 0, 1));
    assert(!slot_dropped(mc(), nd0, 1, 1));
    assert(!slot_dropped(mc(), nd0, 2, 1));
    assert(nd0.outbox.filter(|q: Part| !dropped(mc(), q, 1)) =~= Set::<Part>::empty());
    let acts2 = Map::new(
        nd0.acts.dom(),
        |b: nat| if slot_dropped(mc(), nd0, b, 1) { ActSt { inflight: None, ..nd0.acts[b] } } else { nd0.acts[b] },
    );
    assert(acts2 =~= acts3(hx(l0_6(), None, None), hx(l1_5(), None, None), hx(l2_6(), None, None)));
    lemma_one_node(a1().nodes, nda1(), ndb(Set::empty(), Set::empty()));
}

pub open spec fn ws_a(i: int) -> State<()> {
    if i <= 71 { ws(i) } else if i == 72 { a1() } else { a2() }
}

pub open spec fn arun() -> Seq<State<()>> {
    Seq::new(74, |i: int| ws_a(i))
}

pub proof fn lemma_astep(i: int)
    requires
        0 <= i < 73,
    ensures
        next(mc(), ws_a(i), ws_a(i + 1)),
{
    if i < 71 {
        lemma_mstep(i);
    } else if i == 71 {
        af_1();
        assert(next_step(mc(), w71(), a1(), Step::Request(0, 0, 5, Op::Arm(6, 2), 0, ReqBranch::Commit)));
    } else {
        af_2();
        assert(next_step(mc(), a1(), a2(), Step::Adopt(0, 1)));
    }
}

/// Run A is a run, and every property kernel_f9fix_proof.rs proves holds on it. Before Adopt the
/// part is in the outbox and in its slot; after it, neither.
pub proof fn arun_ok()
    ensures
        is_run(mc(), arun()),
        arun()[72].nodes[0].outbox.contains(qp(0, 6, ra0())) && arun()[72].nodes[0].acts[0].inflight == Some((6nat, ra0())),
        !arun()[73].nodes[0].outbox.contains(qp(0, 6, ra0())) && arun()[73].nodes[0].acts[0].inflight is None,
        arun()[73].nodes[0].adopted == 1,
{
    let r = arun();
    assert(r.len() == 74);
    wit_init();
    assert(r[0] == ws(0));
    assert(ws(0) == w0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(mc(), #[trigger] r[i], r[i + 1]) by {
        lemma_astep(i);
    }
    theorem_runs(mc(), r);
    theorem_runs_mech(mc(), r);
    afacts_1();
    afacts_2();
    assert(r[72] == a1() && r[73] == a2());
}

// ---- Run Q: Sync's lost-epoch branch, after the Raft run's second election

#[verifier::opaque]
pub open spec fn q6() -> State<()> { sync_state(q5(), 0, 0) }                              // Sync(0, 0): epoch moved on

pub proof fn rf_6()
    ensures
        next_step(rc(), q5(), q6(), Step::Sync(0, 0)),
        q5().store[0nat].epoch == 2 && q5().nodes[0nat].acts[0nat].epoch == 1,
        q6().nodes[0nat].acts[0nat].role == Role::Follower,
{
    reveal(q6);
    facts_q1();
    assert(on_log(rc(), 0, 0));
    assert(q2().nodes[0nat].acts[0nat].role == Role::Holder);
    assert(q4().nodes[0nat].acts[0nat] == q2().nodes[0nat].acts[0nat]);
    assert(q4().store[0nat] == gst());
    assert(q5().nodes[0nat] == q4().nodes[0nat]);
}

pub open spec fn qrun() -> Seq<State<()>> {
    rrun().push(q6())
}

/// Run Q is a run, and every property kernel_f9fix_proof.rs proves holds on it.
pub proof fn qrun_ok()
    ensures
        is_run(rc(), qrun()),
        qrun()[6].nodes[0nat].acts[0nat].role == Role::Follower,
{
    let r = qrun();
    rrun_ok();
    rf_6();
    assert(r.len() == 7);
    assert(r[0] == rrun()[0]);
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(rc(), #[trigger] r[i], r[i + 1]) by {
        if i < 5 {
            assert(r[i] == rrun()[i] && r[i + 1] == rrun()[i + 1]);
        } else {
            assert(r[i] == q5() && r[i + 1] == q6());
            assert(next_step(rc(), q5(), q6(), Step::Sync(0, 0)));
        }
    }
    theorem_runs(rc(), r);
    theorem_runs_mech(rc(), r);
}

// =====================================================================================
// The window run (the review of 1 November: review-runs/adversarial-0.md and consistency-0.md).
// At S2's constants (WINDOW 6, CHANGES 2), change 1 commits under key k1 at time 0 and its
// barrier waits; the client's retry of k1 at time 6 finds the key expired, so it commits as
// change 2, and that commit replaces k1's entry in the dedup index. Read through the index, the
// barrier for change 1 was then never enabled (L-7). On the repaired model the same run reaches
// Barrier for change 1, which reads change 1's entry in changes and gives change 1's own receipt.
// Constants: one node, 0; one actor, the control actor c = 1 (also the registry actor), so the
// app's only actor is c; key 1 (k1); one principal; WINDOW 6; SKEW 0; MAX_BATCH 1; LEASE 7, so the
// one renewal at time 0 covers the run (the review renews a lease of 2 between ticks; the lease
// plays no part in the finding); CHANGES 2 as the app's rule for Change (ver < 2);
// PerNodeLogSealed, as in the review (with one node and one actor nothing is ever sealed).
// fwK is the state after step K.
// =====================================================================================

pub open spec fn fwc() -> Consts<()> {
    Consts {
        nodes: Set::empty().insert(0nat),
        actors: Set::empty().insert(1nat),
        other: Set::empty(),
        ctl: 1,
        reg: 1,
        keys: Set::empty().insert(1nat),
        whos: Set::empty().insert(0nat),
        window: Some(6nat),
        skew: 0,
        max_batch: 1,
        msg_bound: None,
        lease_len: 7,
        call_tries: 1,
        design: LogDesign::PerNodeLogSealed,
        raft_log: |b: nat| 0nat,
        app0: (),
        app_step: |x: (), i: nat, r: Rec| (),
        allowed: |st: Folded<()>, op: Op, v: nat| op != Op::Change || st.ver < 2,
        msg_allowed: |st: Folded<()>, op: MsgOp, v: nat| true,
        held: |x: (), i: nat| None::<nat>,
        actor_of: |y: nat| y,
        path_of: |y: nat, op: MsgOp| false,
        accepts: |w: nat, op: MsgOp| true,
        msg_id: |k: Key| key_nat(k),
        call_key: |k: Key| key_nat(k),
        honours: |d: nat| true,
        has_query: |d: nat| false,
        at_most_once: |d: nat| false,
    }
}

pub open spec fn fwcl() -> Fp { Some((Op::Change, 0nat)) }
/// A Change under k1, at time at, by node 0 under epoch 1 and cp 0.
pub open spec fn fwr(at: int) -> Rec {
    Rec { epoch: 1, key: Key::Client(1), fp: fwcl(), op: Op::Change, carries: None, at: at, cp: 0, by: 0, leased: true }
}
pub open spec fn fwr1() -> Rec { fwr(0) }                                                      // change 1, at time 0
pub open spec fn fwr2() -> Rec { fwr(6) }                                                      // change 2: k1 again, at time 6
pub open spec fn fwl1() -> Seq<Rec> { Seq::empty().push(fwr1()) }
pub open spec fn fwl2() -> Seq<Rec> { fwl1().push(fwr2()) }
pub open spec fn fwvw(l: Seq<Rec>) -> View<()> { View { j0: 0, st: empty_fold(fwc()), recs: l } }
pub open spec fn fwf1() -> Folded<()> { apply(fwc(), empty_fold(fwc()), 0, fwr1()) }
pub open spec fn fwf2() -> Folded<()> { apply(fwc(), fwf1(), 1, fwr2()) }
pub open spec fn fwq1() -> Part { Part { a: 1, e: 1, p: 0, r: fwr1() } }
pub open spec fn fwq2() -> Part { Part { a: 1, e: 1, p: 1, r: fwr2() } }
pub open spec fn fwap1() -> Append { Append { n: 0, parts: Map::empty().insert(1nat, fwq1()) } }
pub open spec fn fwap2() -> Append { Append { n: 0, parts: Map::empty().insert(1nat, fwq2()) } }
pub open spec fn fwhs() -> Set<(nat, nat)> { Set::empty().insert((1nat, 1nat)) }
pub open spec fn fwnet4() -> Set<Net> { Set::empty().insert(Net::RenewReq(0, 7, 0)) }
pub open spec fn fwnet18() -> Set<Net> { fwnet4().insert(Net::AdoptAck(0, 1, fwhs())) }

pub open spec fn fwbact() -> ActSt<()> {
    ActSt { role: Role::Follower, epoch: 0, view: empty_view(fwc()), disk: empty_view(fwc()), loaded: false, due: None, inflight: None, pend: None }
}
pub open spec fn fwtk() -> ActSt<()> { ActSt { epoch: 1, role: Role::Recovering, inflight: None, pend: None, ..fwbact() } }
/// c at node 0, once node 0 holds it: Holder under epoch 1, loaded, with the view of log l.
pub open spec fn fwact(l: Seq<Rec>, inf: Option<(nat, Rec)>) -> ActSt<()> {
    ActSt { role: Role::Holder, epoch: 1, view: fwvw(l), disk: fwvw(l), loaded: true, due: None, inflight: inf, pend: None }
}
pub open spec fn fwnode(ob: Set<Part>, adopted: nat, lease: int, lease_w: nat, renewing: Option<(int, nat)>, counted: Set<(nat, nat)>, x: ActSt<()>) -> NodeSt<()> {
    NodeSt {
        up: true,
        off: 0,
        outbox: ob,
        adopted: adopted,
        lease: lease,
        lease_w: lease_w,
        renewing: renewing,
        began: Set::empty(),
        called: Set::empty(),
        counted: counted,
        lapsed: Set::empty(),
        queried: Map::empty(),
        reads: Set::empty(),
        acts: Map::empty().insert(1nat, x),
    }
}
pub open spec fn fwnode0() -> NodeSt<()> { fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwbact()) }
/// Node 0 with its lease renewed to 7 at version 1.
pub open spec fn fwnl(ob: Set<Part>, adopted: nat, counted: Set<(nat, nat)>, x: ActSt<()>) -> NodeSt<()> {
    fwnode(ob, adopted, 7, 1, None, counted, x)
}

/// c's store: held by node 0 under epoch 1, with log l, nothing snapshotted or copied.
pub open spec fn fwstored(st: AStore<()>, l: Seq<Rec>) -> bool {
    &&& st.log == l
    &&& st.epoch == 1
    &&& st.owner == Some(0nat)
    &&& st.base == 0
    &&& st.snap_pos == 0
    &&& st.snap_state == empty_fold(fwc())
    &&& st.copy.len() == 0
}

pub open spec fn fwst(s: State<()>, l: Seq<Rec>, n0: NodeSt<()>, wire: Set<Append>, net: Set<Net>, now: nat, lr: (int, nat)) -> bool {
    &&& s.store.dom() == Set::empty().insert(1nat)
    &&& fwstored(s.store[1], l)
    &&& s.nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, n0)
    &&& s.wire == wire
    &&& s.net == net
    &&& s.now == now
    &&& s.done == Set::<(nat, nat)>::empty()
    &&& s.lease_rec == Map::empty().insert(0nat, lr)
    &&& s.ver2 == 0
    &&& s.sealed == Map::<nat, bool>::empty()
}

pub proof fn lemma_fwone_node(m: Map<nat, NodeSt<()>>, x: NodeSt<()>, y: NodeSt<()>)
    requires
        m == Map::<nat, NodeSt<()>>::empty().insert(0nat, x),
    ensures
        m.insert(0nat, y) == Map::<nat, NodeSt<()>>::empty().insert(0nat, y),
{
    assert(m.insert(0nat, y) =~= Map::<nat, NodeSt<()>>::empty().insert(0nat, y));
}

pub proof fn lemma_fwacts(x: ActSt<()>, y: ActSt<()>)
    ensures
        Map::<nat, ActSt<()>>::empty().insert(1nat, x).insert(1nat, y) == Map::<nat, ActSt<()>>::empty().insert(1nat, y),
{
    assert(Map::<nat, ActSt<()>>::empty().insert(1nat, x).insert(1nat, y) =~= Map::<nat, ActSt<()>>::empty().insert(1nat, y));
}

/// The folds of c's log: change 1 enters changes[1] and k1's index entry; change 2, k1 again
/// after its window, enters changes[2] and replaces k1's entry, so the index no longer names
/// change 1's record, while changes[1] still does.
pub proof fn lemma_fwfolds()
    ensures
        vfold(fwc(), fwvw(Seq::empty())) == empty_fold(fwc()),
        vfold(fwc(), fwvw(fwl1())) == fwf1(),
        vfold(fwc(), fwvw(fwl2())) == fwf2(),
        fold(fwc(), fwl2()) == fwf2(),
        fwl1().len() == 1 && fwl2().len() == 2,
        fwf1().ver == 1 && fwf1().cp == 0,
        fwf1().seen.contains_key(Key::Client(1)) && fwf1().seen[Key::Client(1)] == (0nat, fwcl(), 0int, None::<(Message, bool)>),
        fwf2().ver == 2 && fwf2().cp == 0,
        fwf2().seen.dom() == Set::empty().insert(Key::Client(1)),
        fwf2().seen[Key::Client(1)] == (1nat, fwcl(), 6int, None::<(Message, bool)>),
        fwf2().changes.dom() == Set::empty().insert(1nat).insert(2nat),
        fwf2().changes[1] == (0nat, Key::Client(1), fwcl()),
        fwf2().changes[2] == (1nat, Key::Client(1), fwcl()),
        fwf2().live =~= Map::<nat, (nat, nat)>::empty(),
        fwf2().out =~= Map::<nat, OutE>::empty(),
        fwf2().calls =~= Map::<nat, CallE>::empty(),
        fwf2().hold =~= Map::<nat, Hold>::empty(),
{
    let c = fwc();
    let e = empty_fold(c);
    lemma_fold_push(c, e, 0, Seq::empty(), fwr1());
    lemma_fold_push(c, e, 0, fwl1(), fwr2());
    assert(Seq::<Rec>::empty().push(fwr1()) == fwl1());
    assert(fwf1().seen.dom() =~= Set::empty().insert(Key::Client(1)));
    assert(fwf2().seen.dom() =~= Set::empty().insert(Key::Client(1)));
    assert(fwf2().changes.dom() =~= Set::empty().insert(1nat).insert(2nat));
}

#[verifier::opaque]
pub open spec fn fw0() -> State<()> {
    State {
        store: Map::empty().insert(1nat, init_store(fwc())),
        sealed: Map::empty(),
        ver2: 0,
        lease_rec: Map::empty().insert(0nat, (0int, 0nat)),
        nodes: Map::empty().insert(0nat, fwnode0()),
        wire: Set::empty(),
        net: Set::empty(),
        done: Set::empty(),
        performed: Map::empty(),
        now: 0,
        answers: Set::empty(),
    }
}
#[verifier::opaque]
pub open spec fn fw1() -> State<()> { acquire_state(fwc(), fw0(), 0, 1) }                      // Acquire(0, c)
#[verifier::opaque]
pub open spec fn fw2() -> State<()> {                                                         // Recover(0, c)
    with_act(fw1(), 0, 1, ActSt { role: Role::Holder, loaded: true, view: g_load(fw1(), 0, 1), disk: g_load(fw1(), 0, 1), ..act(fw1(), 0, 1) })
}
#[verifier::opaque]
pub open spec fn fw3() -> State<()> {                                                         // Renew(0): G-CATCHUP
    with_net(with_node(fw2(), 0, NodeSt { renewing: Some((7int, 0nat)), ..fw2().nodes[0] }), Net::RenewReq(0, 7, 0))
}
#[verifier::opaque]
pub open spec fn fw4() -> State<()> {                                                         // StoreRenew(0, 7, 0): delivered
    let s1 = State { lease_rec: fw3().lease_rec.insert(0nat, (7int, 1nat)), ..fw3() };
    with_node(s1, 0, NodeSt { lease: 7, lease_w: 1, renewing: None, ..fw3().nodes[0] })
}
#[verifier::opaque]
pub open spec fn fw5() -> State<()> { staged(fw4(), 0, 1, act(fw4(), 0, 1), fwr1()) }           // Request(0, c, k1, Change): change 1
#[verifier::opaque]
pub open spec fn fw6() -> State<()> { flush_state(fw5(), 0, fwap1().parts) }                   // Flush(0)
#[verifier::opaque]
pub open spec fn fw7() -> State<()> { sr_state(fw6(), fwap1(), true) }                         // StoreReceive: no answer for Change
#[verifier::opaque]
pub open spec fn fw8() -> State<()> { State { now: fw7().now + 1, ..fw7() } }                  // Tick
#[verifier::opaque]
pub open spec fn fw9() -> State<()> { State { now: fw8().now + 1, ..fw8() } }                  // Tick
#[verifier::opaque]
pub open spec fn fw10() -> State<()> { State { now: fw9().now + 1, ..fw9() } }                 // Tick
#[verifier::opaque]
pub open spec fn fw11() -> State<()> { State { now: fw10().now + 1, ..fw10() } }               // Tick
#[verifier::opaque]
pub open spec fn fw12() -> State<()> { State { now: fw11().now + 1, ..fw11() } }               // Tick
#[verifier::opaque]
pub open spec fn fw13() -> State<()> { State { now: fw12().now + 1, ..fw12() } }               // Tick: now 6
#[verifier::opaque]
pub open spec fn fw14() -> State<()> { staged(fw13(), 0, 1, act(fw13(), 0, 1), fwr2()) }        // Request(0, c, k1, Change): expired, so change 2
#[verifier::opaque]
pub open spec fn fw15() -> State<()> { flush_state(fw14(), 0, fwap2().parts) }                 // Flush(0)
#[verifier::opaque]
pub open spec fn fw16() -> State<()> { sr_state(fw15(), fwap2(), true) }                       // StoreReceive: k1's entry now names change 2
#[verifier::opaque]
pub open spec fn fw17() -> State<()> { adopt_state(fwc(), fw16(), 0, 1) }                      // Adopt(0, 1)
#[verifier::opaque]
pub open spec fn fw18() -> State<()> { with_net(fw17(), Net::AdoptAck(0, 1, holds_set(fwc(), fw17().nodes[0]))) }  // Ack(0)
#[verifier::opaque]
pub open spec fn fw19() -> State<()> {                                                        // BarrierScan(0, 1, c)
    with_node(fw18(), 0, NodeSt { counted: fw18().nodes[0].counted.insert((1nat, 1nat)), ..fw18().nodes[0] })
}
#[verifier::opaque]
pub open spec fn fw20() -> State<()> {                                                        // Barrier(0, 1): change 1's own receipt
    with_answer(
        with_answer(fw19(), Some(Answer::Receipt(1, Key::Client(1), fwcl(), 0))),
        Some(Answer::ChangeAnswered(1, log_lens(fw19()))),
    )
}

pub proof fn fwwit_init()
    ensures
        init(fwc(), fw0()),
{
    reveal(fw0);
    let c = fwc();
    let s = fw0();
    assert(s.store.dom() =~= c.actors);
    assert(s.nodes.dom() =~= c.nodes);
    assert(s.lease_rec.dom() =~= c.nodes);
    assert forall|n: nat| #[trigger] s.nodes.contains_key(n) implies s.nodes[n].acts.dom() == c.actors by {
        assert(s.nodes[n].acts.dom() =~= c.actors);
    }
}

pub proof fn fwpf_1()
    ensures
        next_step(fwc(), fw0(), fw1(), Step::Acquire(0, 1)),
{
    reveal(fw0);
    reveal(fw1);
}

pub open spec fn fwgst() -> AStore<()> { grant(init_store(fwc()), Some(0nat)) }

pub proof fn fwfacts_1()
    ensures
        fw1().store == Map::<nat, AStore<()>>::empty().insert(1nat, fwgst()),
        fw1().nodes == Map::<nat, NodeSt<()>>::empty().insert(0nat, fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwtk())),
        fw1().lease_rec == Map::empty().insert(0nat, (0int, 0nat)),
        fw1().net == Set::<Net>::empty(),
        fw1().wire == Set::<Append>::empty(),
        fw1().done == Set::<(nat, nat)>::empty(),
        fw1().now == 0,
        fw1().ver2 == 0,
        fw1().sealed == Map::<nat, bool>::empty(),
{
    reveal(fw0);
    reveal(fw1);
    let s = fw0();
    let store2 = Map::new(
        s.store.dom(),
        |b: nat| if b == 1 {
            grant(s.store[1], Some(0nat))
        } else if g_seal(fwc(), s, 1, b) {
            grant(s.store[b], None)
        } else {
            s.store[b]
        },
    );
    assert(store2 =~= Map::<nat, AStore<()>>::empty().insert(1nat, fwgst()));
    lemma_fwacts(fwbact(), fwtk());
    lemma_fwone_node(s.nodes, fwnode0(), fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwtk()));
}

pub proof fn fwpf_2()
    ensures
        next_step(fwc(), fw1(), fw2(), Step::Recover(0, 1, None)),
{
    reveal(fw2);
    fwfacts_1();
    let g = fwgst();
    assert(g.log.subrange(0, 0) =~= Seq::<Rec>::empty());
    assert(g_load(fw1(), 0, 1) == fwvw(Seq::empty()));
    lemma_fwfolds();
}

pub proof fn fwfacts_2()
    ensures
        fwst(fw2(), Seq::empty(), fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwact(Seq::empty(), None)), Set::empty(), Set::empty(), 0, (0int, 0nat)),
{
    reveal(fw2);
    fwfacts_1();
    let g = fwgst();
    assert(g.log.subrange(0, 0) =~= Seq::<Rec>::empty());
    assert(g_load(fw1(), 0, 1) == fwvw(Seq::empty()));
    assert(fw1().store.dom() =~= Set::empty().insert(1nat));
    lemma_fwacts(fwtk(), fwact(Seq::empty(), None));
    lemma_fwone_node(fw1().nodes, fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwtk()), fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwact(Seq::empty(), None)));
}

pub proof fn fwpf_3()
    ensures
        next_step(fwc(), fw2(), fw3(), Step::Renew(0)),
{
    reveal(fw3);
    fwfacts_2();
    lemma_fwfolds();
    assert(fw2().store[1].log.subrange(0, 0) =~= Seq::<Rec>::empty());
    assert(g_load(fw2(), 0, 1) == fwvw(Seq::empty()));
}

pub proof fn fwfacts_3()
    ensures
        fwst(fw3(), Seq::empty(), fwnode(Set::empty(), 0, 0, 0, Some((7int, 0nat)), Set::empty(), fwact(Seq::empty(), None)), Set::empty(), fwnet4(), 0, (0int, 0nat)),
{
    reveal(fw3);
    fwfacts_2();
    lemma_fwone_node(fw2().nodes, fwnode(Set::empty(), 0, 0, 0, None, Set::empty(), fwact(Seq::empty(), None)), fwnode(Set::empty(), 0, 0, 0, Some((7int, 0nat)), Set::empty(), fwact(Seq::empty(), None)));
}

pub proof fn fwpf_4()
    ensures
        next_step(fwc(), fw3(), fw4(), Step::StoreRenew(0, 7, 0, true)),
{
    reveal(fw4);
    fwfacts_3();
}

pub proof fn fwfacts_4()
    ensures
        fwst(fw4(), Seq::empty(), fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), None)), Set::empty(), fwnet4(), 0, (7int, 1nat)),
{
    reveal(fw4);
    fwfacts_3();
    assert(Map::empty().insert(0nat, (0int, 0nat)).insert(0nat, (7int, 1nat)) =~= Map::empty().insert(0nat, (7int, 1nat)));
    lemma_fwone_node(fw3().nodes, fwnode(Set::empty(), 0, 0, 0, Some((7int, 0nat)), Set::empty(), fwact(Seq::empty(), None)), fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), None)));
}

pub proof fn fwpf_5()
    ensures
        next_step(fwc(), fw4(), fw5(), Step::Request(0, 1, 1, Op::Change, 0, ReqBranch::Commit)),
{
    reveal(fw5);
    fwfacts_4();
    lemma_fwfolds();
}

pub proof fn fwfacts_5()
    ensures
        fwst(fw5(), Seq::empty(), fwnl(Set::empty().insert(fwq1()), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))), Set::empty(), fwnet4(), 0, (7int, 1nat)),
{
    reveal(fw5);
    fwfacts_4();
    lemma_fwacts(fwact(Seq::empty(), None), fwact(Seq::empty(), Some((0nat, fwr1()))));
    lemma_fwone_node(fw4().nodes, fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), None)), fwnl(Set::empty().insert(fwq1()), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))));
}

pub proof fn fwpf_6()
    ensures
        next_step(fwc(), fw5(), fw6(), Step::Flush(0, fwap1().parts)),
{
    reveal(fw6);
    fwfacts_5();
    assert(fwap1().parts.dom() =~= Set::empty().insert(1nat));
    assert(Set::<nat>::empty().insert(1nat).len() == 1);
}

pub proof fn fwfacts_6()
    ensures
        fwst(fw6(), Seq::empty(), fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))), Set::empty().insert(fwap1()), fwnet4(), 0, (7int, 1nat)),
{
    reveal(fw6);
    fwfacts_5();
    let parts = fwap1().parts;
    assert(Set::empty().insert(fwq1()).filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_fwone_node(fw5().nodes, fwnl(Set::empty().insert(fwq1()), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))), fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))));
}

pub proof fn fwpf_7()
    ensures
        next_step(fwc(), fw6(), fw7(), Step::StoreReceive(fwap1(), true)),
{
    reveal(fw7);
    fwfacts_6();
}

pub proof fn fwfacts_7()
    ensures
        fwst(fw7(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 0, (7int, 1nat)),
{
    reveal(fw7);
    fwfacts_6();
    let s = fw6();
    let w = fwap1();
    lemma_sr1(s, w, true, 1, fwq1());
    assert(Seq::<Rec>::empty().push(fwr1()) == fwl1());
    assert(sr_acts(s, w, true) =~= Map::<nat, ActSt<()>>::empty().insert(1nat, fwact(fwl1(), None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= fwnet4());
    lemma_fwone_node(s.nodes, fwnl(Set::empty(), 0, Set::empty(), fwact(Seq::empty(), Some((0nat, fwr1())))), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)));
    assert(fw7().store.dom() =~= Set::empty().insert(1nat));
}

/// The six Ticks: from fw7 to fw13, only the time moves, from 0 to 6.
pub proof fn fwfacts_ticks()
    ensures
        fwst(fw8(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 1, (7int, 1nat)),
        fwst(fw9(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 2, (7int, 1nat)),
        fwst(fw10(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 3, (7int, 1nat)),
        fwst(fw11(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 4, (7int, 1nat)),
        fwst(fw12(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 5, (7int, 1nat)),
        fwst(fw13(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), Set::empty().insert(fwap1()), fwnet4(), 6, (7int, 1nat)),
        next_step(fwc(), fw7(), fw8(), Step::Tick),
        next_step(fwc(), fw8(), fw9(), Step::Tick),
        next_step(fwc(), fw9(), fw10(), Step::Tick),
        next_step(fwc(), fw10(), fw11(), Step::Tick),
        next_step(fwc(), fw11(), fw12(), Step::Tick),
        next_step(fwc(), fw12(), fw13(), Step::Tick),
{
    reveal(fw8);
    reveal(fw9);
    reveal(fw10);
    reveal(fw11);
    reveal(fw12);
    reveal(fw13);
    fwfacts_7();
}

pub proof fn fwpf_14()
    ensures
        next_step(fwc(), fw13(), fw14(), Step::Request(0, 1, 1, Op::Change, 0, ReqBranch::Commit)),
{
    reveal(fw14);
    fwfacts_ticks();
    lemma_fwfolds();
}

pub proof fn fwfacts_14()
    ensures
        fwst(fw14(), fwl1(), fwnl(Set::empty().insert(fwq2()), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))), Set::empty().insert(fwap1()), fwnet4(), 6, (7int, 1nat)),
{
    reveal(fw14);
    fwfacts_ticks();
    lemma_fwfolds();
    lemma_fwacts(fwact(fwl1(), None), fwact(fwl1(), Some((1nat, fwr2()))));
    lemma_fwone_node(fw13().nodes, fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), None)), fwnl(Set::empty().insert(fwq2()), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))));
}

pub proof fn fwpf_15()
    ensures
        next_step(fwc(), fw14(), fw15(), Step::Flush(0, fwap2().parts)),
{
    reveal(fw15);
    fwfacts_14();
    assert(fwap2().parts.dom() =~= Set::empty().insert(1nat));
    assert(Set::<nat>::empty().insert(1nat).len() == 1);
}

pub proof fn fwfacts_15()
    ensures
        fwst(fw15(), fwl1(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))), Set::empty().insert(fwap1()).insert(fwap2()), fwnet4(), 6, (7int, 1nat)),
{
    reveal(fw15);
    fwfacts_14();
    let parts = fwap2().parts;
    assert(Set::empty().insert(fwq2()).filter(|q: Part| !(parts.contains_key(q.a) && parts[q.a] == q)) =~= Set::<Part>::empty());
    lemma_fwone_node(fw14().nodes, fwnl(Set::empty().insert(fwq2()), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))));
}

pub proof fn fwpf_16()
    ensures
        next_step(fwc(), fw15(), fw16(), Step::StoreReceive(fwap2(), true)),
{
    reveal(fw16);
    fwfacts_15();
    lemma_fwfolds();
}

pub proof fn fwfacts_16()
    ensures
        fwst(fw16(), fwl2(), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl2(), None)), Set::empty().insert(fwap1()).insert(fwap2()), fwnet4(), 6, (7int, 1nat)),
{
    reveal(fw16);
    fwfacts_15();
    lemma_fwfolds();
    let s = fw15();
    let w = fwap2();
    lemma_sr1(s, w, true, 1, fwq2());
    assert(sr_acts(s, w, true) =~= Map::<nat, ActSt<()>>::empty().insert(1nat, fwact(fwl2(), None)));
    assert(s.nodes[0].began.union(sr_began(s, w, true)) =~= s.nodes[0].began);
    assert(s.net.union(sr_net(s, w, true)) =~= fwnet4());
    lemma_fwone_node(s.nodes, fwnl(Set::empty(), 0, Set::empty(), fwact(fwl1(), Some((1nat, fwr2())))), fwnl(Set::empty(), 0, Set::empty(), fwact(fwl2(), None)));
    assert(fw16().store.dom() =~= Set::empty().insert(1nat));
}

pub proof fn fwpf_17()
    ensures
        next_step(fwc(), fw16(), fw17(), Step::Adopt(0, 1)),
{
    reveal(fw17);
    fwfacts_16();
    lemma_fwfolds();
    assert(fw16().store[1].log.subrange(0, 2) =~= fwl2());
    assert(g_load(fw16(), 0, 1) == fwvw(fwl2()));
}

pub proof fn fwfacts_17()
    ensures
        fwst(fw17(), fwl2(), fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None)), Set::empty().insert(fwap1()).insert(fwap2()), fwnet4(), 6, (7int, 1nat)),
{
    reveal(fw17);
    fwfacts_16();
    let nd = fw16().nodes[0];
    assert(nd.outbox.filter(|q: Part| !dropped(fwc(), q, 1)) =~= Set::<Part>::empty());
    assert(!slot_dropped(fwc(), nd, 1, 1));
    let acts2 = Map::new(
        nd.acts.dom(),
        |b: nat| if slot_dropped(fwc(), nd, b, 1) { ActSt { inflight: None, ..nd.acts[b] } } else { nd.acts[b] },
    );
    assert(acts2 =~= nd.acts);
    lemma_fwone_node(fw16().nodes, nd, fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None)));
}

pub proof fn fwfacts_holds()
    ensures
        holds_set(fwc(), fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None))) == fwhs(),
{
    let nd = fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None));
    let f = nd.acts.dom().filter(|b: nat| !fwc().other.contains(b) && nd.acts[b].role == Role::Holder);
    assert(f =~= Set::empty().insert(1nat));
    let g = f.map(|b: nat| (b, nd.acts[b].epoch));
    assert(f.contains(1nat));
    assert(nd.acts[1nat].epoch == 1);
    assert(g.contains((1nat, nd.acts[1nat].epoch)));
    assert(g.contains((1nat, 1nat)));
    assert forall|x: (nat, nat)| #[trigger] g.contains(x) implies x == (1nat, 1nat) by {
        let b = choose|b: nat| #[trigger] f.contains(b) && (b, nd.acts[b].epoch) == x;
    }
    assert(holds_set(fwc(), nd) =~= fwhs());
}

pub proof fn fwpf_18()
    ensures
        next_step(fwc(), fw17(), fw18(), Step::Ack(0)),
{
    reveal(fw18);
    fwfacts_17();
    fwfacts_holds();
}

pub proof fn fwfacts_18()
    ensures
        fwst(fw18(), fwl2(), fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None)), Set::empty().insert(fwap1()).insert(fwap2()), fwnet18(), 6, (7int, 1nat)),
{
    reveal(fw18);
    fwfacts_17();
    fwfacts_holds();
}

pub proof fn fwpf_19()
    ensures
        next_step(fwc(), fw18(), fw19(), Step::BarrierScan(0, 1, 1, 1, fwhs())),
{
    reveal(fw19);
    fwfacts_18();
    lemma_fwfolds();
}

pub proof fn fwfacts_19()
    ensures
        fwst(fw19(), fwl2(), fwnl(Set::empty(), 1, Set::empty().insert((1nat, 1nat)), fwact(fwl2(), None)), Set::empty().insert(fwap1()).insert(fwap2()), fwnet18(), 6, (7int, 1nat)),
{
    reveal(fw19);
    fwfacts_18();
    lemma_fwone_node(fw18().nodes, fwnl(Set::empty(), 1, Set::empty(), fwact(fwl2(), None)), fwnl(Set::empty(), 1, Set::empty().insert((1nat, 1nat)), fwact(fwl2(), None)));
}

/// Barrier for change 1 is enabled at fw19, after change 1's key committed again past its window
/// as change 2: it reads change 1's entry in changes and gives change 1's own receipt.
pub proof fn fwpf_20()
    ensures
        next_step(fwc(), fw19(), fw20(), Step::Barrier(0, 1)),
{
    reveal(fw20);
    fwfacts_19();
    lemma_fwfolds();
    assert(fw19().net.contains(Net::AdoptAck(0, 1, fwhs())));
    assert forall|a: nat| #[trigger] app_actor(fwc(), a) implies fw19().nodes[0].counted.contains((1nat, a)) by {}
}

pub open spec fn fws(i: int) -> State<()> {
    if i == 0 { fw0() } else if i == 1 { fw1() } else if i == 2 { fw2() } else if i == 3 { fw3() } else if i == 4 { fw4() }
    else if i == 5 { fw5() } else if i == 6 { fw6() } else if i == 7 { fw7() } else if i == 8 { fw8() } else if i == 9 { fw9() }
    else if i == 10 { fw10() } else if i == 11 { fw11() } else if i == 12 { fw12() } else if i == 13 { fw13() }
    else if i == 14 { fw14() } else if i == 15 { fw15() } else if i == 16 { fw16() } else if i == 17 { fw17() }
    else if i == 18 { fw18() } else if i == 19 { fw19() } else { fw20() }
}

pub open spec fn fwrun() -> Seq<State<()>> {
    Seq::new(21, |i: int| fws(i))
}

pub proof fn lemma_fwstep(i: int)
    requires
        0 <= i < 20,
    ensures
        next(fwc(), fws(i), fws(i + 1)),
{
    if i == 0 {
        fwpf_1();
        assert(next_step(fwc(), fw0(), fw1(), Step::Acquire(0, 1)));
    } else if i == 1 {
        fwpf_2();
        assert(next_step(fwc(), fw1(), fw2(), Step::Recover(0, 1, None)));
    } else if i == 2 {
        fwpf_3();
        assert(next_step(fwc(), fw2(), fw3(), Step::Renew(0)));
    } else if i == 3 {
        fwpf_4();
        assert(next_step(fwc(), fw3(), fw4(), Step::StoreRenew(0, 7, 0, true)));
    } else if i == 4 {
        fwpf_5();
        assert(next_step(fwc(), fw4(), fw5(), Step::Request(0, 1, 1, Op::Change, 0, ReqBranch::Commit)));
    } else if i == 5 {
        fwpf_6();
        assert(next_step(fwc(), fw5(), fw6(), Step::Flush(0, fwap1().parts)));
    } else if i == 6 {
        fwpf_7();
        assert(next_step(fwc(), fw6(), fw7(), Step::StoreReceive(fwap1(), true)));
    } else if i == 7 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw7(), fw8(), Step::Tick));
    } else if i == 8 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw8(), fw9(), Step::Tick));
    } else if i == 9 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw9(), fw10(), Step::Tick));
    } else if i == 10 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw10(), fw11(), Step::Tick));
    } else if i == 11 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw11(), fw12(), Step::Tick));
    } else if i == 12 {
        fwfacts_ticks();
        assert(next_step(fwc(), fw12(), fw13(), Step::Tick));
    } else if i == 13 {
        fwpf_14();
        assert(next_step(fwc(), fw13(), fw14(), Step::Request(0, 1, 1, Op::Change, 0, ReqBranch::Commit)));
    } else if i == 14 {
        fwpf_15();
        assert(next_step(fwc(), fw14(), fw15(), Step::Flush(0, fwap2().parts)));
    } else if i == 15 {
        fwpf_16();
        assert(next_step(fwc(), fw15(), fw16(), Step::StoreReceive(fwap2(), true)));
    } else if i == 16 {
        fwpf_17();
        assert(next_step(fwc(), fw16(), fw17(), Step::Adopt(0, 1)));
    } else if i == 17 {
        fwpf_18();
        assert(next_step(fwc(), fw17(), fw18(), Step::Ack(0)));
    } else if i == 18 {
        fwpf_19();
        assert(next_step(fwc(), fw18(), fw19(), Step::BarrierScan(0, 1, 1, 1, fwhs())));
    } else {
        fwpf_20();
        assert(next_step(fwc(), fw19(), fw20(), Step::Barrier(0, 1)));
    }
}

pub proof fn fwrun_is_run()
    ensures
        is_run(fwc(), fwrun()),
        fwrun().len() == 21,
        fwrun()[16] == fw16(),
        fwrun()[19] == fw19(),
        fwrun()[20] == fw20(),
{
    let r = fwrun();
    assert(r.len() == 21);
    fwwit_init();
    assert(r[0] == fw0());
    assert forall|i: int| 0 <= i < r.len() - 1 implies next(fwc(), #[trigger] r[i], r[i + 1]) by {
        lemma_fwstep(i);
    }
}

/// The window run is closed on the repaired model.
///   - At fw16, c's log holds change 1 at position 0 (time 0) and change 2 at position 1, both under
///     key k1: the client's retry at time 6 found k1 expired (WINDOW 6) and committed again.
///   - From fw16 on, c's dedup index names change 2's record only: its one entry, k1's, is position
///     1. So a barrier that reads change 1 from the index has nothing to read (the review's run).
///   - changes keeps both: changes[1] is change 1's record at position 0, changes[2] change 2's.
///   - Barrier for change 1 is enabled at fw19, and gives change 1's own receipt with
///     ChangeAnswered(1) (fw20).
///   - Every property kernel_f9fix_proof.rs proves holds on the run, BR-0 and BR-1 with 3.8's
///     answeredSeq among them.
pub proof fn fwrun_ok()
    ensures
        is_run(fwc(), fwrun()),
        fwrun()[16].store[1].log == fwl2(),
        fwl2()[0] == fwr1() && fwl2()[1] == fwr2() && fwr1().key == fwr2().key && fwr2().at >= fwr1().at + 6,
        fold(fwc(), fwrun()[16].store[1].log.subrange(0, 1)).ver == 1,
        fold(fwc(), fwrun()[16].store[1].log.subrange(0, 2)).ver == 2,
        forall|k: Key| #[trigger] vfold(fwc(), act(fwrun()[19], 0, 1).view).seen.contains_key(k) ==> vfold(fwc(), act(fwrun()[19], 0, 1).view).seen[k].0 == 1,
        vfold(fwc(), act(fwrun()[19], 0, 1).view).changes[1] == (0nat, Key::Client(1), fwcl()),
        vfold(fwc(), act(fwrun()[19], 0, 1).view).changes[2] == (1nat, Key::Client(1), fwcl()),
        next_step(fwc(), fwrun()[19], fwrun()[20], Step::Barrier(0, 1)),
        fwrun()[20].answers.contains(Answer::Receipt(1, Key::Client(1), fwcl(), 0)),
        fwrun()[20].answers.contains(Answer::ChangeAnswered(1, log_lens(fwrun()[19]))),
        forall|i: int| 0 <= i < fwrun().len() ==> br0(fwc(), #[trigger] fwrun()[i]) && br1_seq_refusals(fwc(), fwrun()[i]),
        forall|i: int| 0 <= i < fwrun().len() - 1 ==> br0_by_step(fwc(), #[trigger] fwrun()[i], fwrun()[i + 1]),
        br1_seq_moves(fwc(), fwrun()),
        forall|i: int| 0 <= i < fwrun().len() ==> br1_moves(fwc(), #[trigger] fwrun()[i]) && br1_refusals(fwc(), fwrun()[i]),
{
    let c = fwc();
    let r = fwrun();
    fwrun_is_run();
    theorem_runs(c, r);
    theorem_runs_mech(c, r);
    theorem_runs_f9fix(c, r);
    fwfacts_16();
    fwfacts_19();
    lemma_fwfolds();
    fwpf_20();
    reveal(fw20);
    assert(fwl2().subrange(0, 1) =~= fwl1());
    assert(fwl2().subrange(0, 2) =~= fwl2());
    assert(fold(c, fwl1()) == fwf1()) by {
        lemma_fold_push(c, empty_fold(c), 0, Seq::empty(), fwr1());
        assert(Seq::<Rec>::empty().push(fwr1()) == fwl1());
    }
    assert(act(fw19(), 0, 1).view == fwvw(fwl2()));
}

fn main() {
}

} // verus!
