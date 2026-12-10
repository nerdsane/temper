// The Temper v2 kernel on a host: the safety proof for any size, over what the host promises.
//
// WHY THIS FILE. kernel_f9fix_proof.rs proves the kernel over a store that refuses an old epoch, so
// half of it is about epochs, seals, views, leases and in-flight parts. The kernel now runs as actors on
// a host whose fence is at the reply: a replaced holder can go on writing. No reply or unconfirmed send of it
// leaves. What it stores after the next holder's first snapshot never becomes visible, and what it stored
// before that can become visible through a restore, though no client was answered. This file states what the
// host promises as an abstract host, and proves the kernel's own mechanisms over it. Nothing here reads an epoch, a node, a lease or a seal. The protocol is
// kernel-protocol.md; names like SC-3 and R-13 are its own.
//
// THE MACHINE. `decide` is the one thing that decides: a pure step from an actor's state and one input
// to one commit and one item. `fold` and `valid` are 3.2's. A plant is a small change to one rule.
//
// THE HOST'S FACTS (the seam), each stated by one part of the abstract host. The last column is the
// plant in kernel_on_host_plants.py that removes it. Each plant breaks the proof.
//   fact                                            stated by                            plant
//   one handler at a time; each sees its holder's   state_a_handler_reads                host_reads_stale_state
//     earlier writes, durable or not
//   all-or-nothing                                  work_after_transaction, Refused      host_sends_without_the_write
//   a reply and its sends leave only once durable   g_durable_before_leaving             host_replies_before_durable
//   ... and only if the holder still owns the actor g_holder_still_owns                  host_lets_a_replaced_holder_reply
//   every answered write is in every later restore  g_restore_holds_what_is_durable      host_restore_loses_an_answered_write
//     a restore may read a replaced holder's late write (take_over), but only with the
//     owner's durable part, at the same positions                                        host_restores_a_replaced_holder
//   no restore after a later holder's first snapshot not in this file: it allows more, and no theorem here needs it. kernel_on_host_restore.rs
//     holds what a replaced holder stored after it  proves it for any size from areas and first snapshots
//   a restore is a whole prefix, with no hole       restored_history                     host_restore_has_a_hole
//   a restore reads the snapshot of the area it     g_restore_reads_its_own_area, load   host_restore_reads_another_areas_snapshot,
//     takes, and a snapshot and a copy of a stored                                       host_restore_cuts_below_its_snapshot,
//     prefix are in that restore                                                         host_restore_cuts_below_its_copy
//   a timer is delivered at least once while set,   input_has_arrived (safety: delivery  (liveness: no plant)
//     and a give-up is recorded                     may repeat), Input::TimerGaveUp,
//                                                   timer_is_delivered_while_set
//   a lost node's actors with pending work are      Step::TakeOver (it can happen at     (liveness: no plant)
//     taken over with nothing else asking           any time), lost_holder_is_taken_over
// One step of a replaced holder is a step like any other: run_handler takes any generation. It reads and
// extends that holder's own work, and a later restore can read that work. Every property reads `history_of`,
// the history of the newest holder to have listed, and the invariant covers every holder's work.
// THE RESTORE. kernel_on_host_restore.rs builds `take_over`'s guards from the host's own files for any size: a claim, a
// later listing, a later first snapshot, and a replaced holder's write landing at any time among them. barrier-on-host's
// DESIGN.md section 8 asked whether the proof covers that. It did not: its restore read only the current owner, and two
// listings in flight can leave no one history behind a restore (witness_a_restore_shrinks_then_grows there). So `take_over`
// now reads any holder's whole history that holds the owner's durable part, and the owner is the newest holder to list.
//
// WHAT IS PROVEN, with `verus --no-cheating`: no assume, admit or external_body. For any finite set of
// actors in any apps of any tenants, any value of every constant, any app (its state, fold and rules are
// arbitrary functions), and runs of any length: theorem_every_run says every state of every run has
// all_properties, with theorem_step saying each step keeps what is durable (SC-5(a)). That covers:
//   one commit per key     SC-3 each_key_commits_once (stored times, no clock), S-2(c)
//   commit time            each commit's time is at or after the last, whatever `now` does: commit_time_never_goes_back (new)
//   a fire applies once    SC-4, S-5(a) each_timer_fires_at_most_once; a delivered timer ends: theorem_a_delivered_timer_ends
//   messages               M-1 each_message_is_decided_at_most_once, per message, also with a finite WINDOW (the old
//                          proof had WINDOW none only); M-3 outcome_is_true for the very message, each_message_has_at_most_one_outcome;
//                          M-4 message_rests_on_durable_commit; M-5 control_position_never_goes_back, each_decision_follows_its_sender
//   claims                 ids carry the slot and the attempt: each_attempt_has_its_own_claim_id; U-3 claimed_move_holds_its_claim on the
//                          move's own slot; U-4 release_is_ruled_out; U-1 each_slot_is_held_by_one_record; U-2 each_use_is_spent_at_most_once
//                          (U-1 and U-2 are false in the old proof by its F10); S-2(d) and R-21 taken_answer_is_true
//   call journal           E-1, E-2 call_request_rests_on_its_begin (the call's own stored key, per call); E-3 one_call_in_flight_per_record;
//                          E-4 each_attempt_leaves_at_most_once, one attempt at an at-most-once destination; E-5 final_outcomes_stay,
//                          answered_call_was_performed; E-6 resend_follows_its_query; attempts_stay_within_call_tries
//   ids                    R-13: message_rests_on_durable_commit (a message's id is its sender's actor and log position, and names
//                          one commit, so two copies with one id are one message: lemma_one_message_per_id); timers and calls alike
//   answers                SC-5(b), S-1(c), S-2(a), (b), (f): sent_ok, answer_is_true, justified. S-1(a) is the invariant itself (history_is_valid)
//   compaction             SC-6, S-LOG-10 for every holder's work: compaction_keeps_facts, every_move_stays_readable. What is compacted is behind its
//                          own snapshot and in the copy, the copy is a prefix of the log, a snapshot is the state of the prefix it names, and in every state a
//                          load through the snapshot gives the state a handler decides on (`load`). Plants: host_compacts_without_the_copy,
//                          host_compacts_without_a_snapshot, host_snapshot_loses_the_dedup_index, host_load_ignores_the_log_after_the_snapshot and others
//   a move's scope         theorem_a_move_reads_only_its_scope, theorem_a_move_writes_only_its_scope (new): a move at a scope reads
//                          and writes only that scope; commit_read_its_own_mail; item_stays_in_its_tenant; theorem_tenants_stay_apart
// Clocks. Only three results read one, each saying so: M-1 with a finite WINDOW (window_is_safe_for_messages: every `now` within SKEW
// and MSG_BOUND + 2 * SKEW < WINDOW), S-5(b) theorem_fire_is_not_early_in_true_time, and R-2 theorem_no_decision_after_unknown.
// With clocks_within_skew false the rest still holds, so this file needs no clock-free copy.
//
// WHAT IS NOT PROVEN.
//   - Liveness: L-1 to L-9. Only theorem_a_delivered_timer_ends, one step of L-3. The seam's timer and takeover facts are stated
//     (timer_is_delivered_while_set, lost_holder_is_taken_over) and no theorem here rests on them.
//   - The barrier: BR-0, BR-1, BR-2, S-4's adoption clauses, LS-1. A change is an app move here, and a move's control position is a free
//     input, so M-5 is all this file says of control positions. The barrier for a fence at the reply is its own design, modelled first.
//   - M-2, message order. G-ORDER is left out of Deliver, which only allows more runs. Checked to a size by the messages model.
//   - M-3's rejection-path clause, S-1(b), S-2(e) and M-6: they read the app's own records, which are opaque here.
//   - That the host keeps its facts. They are assumptions, for the conformance scenarios. SC-1, SC-2, S-3, S-4, S-6 and LD-1 say
//     how a store and a holder fence, and now belong to the host; they are not stated here, and kernel_on_host_restore.rs proves
//     FENCE's replacements of SC-2 and SC-5 from the host's files.
//   - S-LOG-10's window and its columnar copy as an object: `copy` is the off-path copy as a prefix of the log. Nothing here deletes a file, or
//     reads a record it has deleted: `history` keeps every record so a property can name it, as 3.3's log does.
//   - That the program implements `decide`, that the Stateright models match it, or any second value of 2.2.
//   - A commit stores at most one message or call here, as in 3.1. Several in one commit would need R-13's step in the id.
//   - A digest is taken to be what it digests: no two inputs share one.
//
// WHERE THIS DIFFERS FROM THE PROTOCOL, each because the host carries it or a handler sees no other memory:
//   - Sends in the commit's own transaction. A call's request is the Begin's own send, so the recheck lets it out once, durable, from
//     the holder that journaled it: R-7 with no began or called. A claim's request is the send of a new Ask commit, whose count gives the
//     attempt number: `asked` and `pend` become durable, at one more commit per attempt (B-03). A status query's end is a Queried commit, not memory.
//   - No G-FRESH. A reply that writes nothing waits at the recheck for the whole history it read, so it leaves only if that is durable and the
//     holder still owns the actor. ClaimResend and a resend of a lost item need no step: the wire never shrinks, and one entry can be read often.
//   - Claim ids carry the attempt, and no epoch or position. A GiveUp names its claim, where 3.2 names the record's actor.
//   - G-CLAIM also asks that the claim was asked for here and not carried before, since a key can commit again after its window.
//   - Commit time is `now`, kept from going back, and G-DUE, G-STALE and EndUnknown read it, not the clock.
//   - A give-up has its own key, Key::GiveUp, as S-WORK-03's default line says, where 3.2 has no such record yet (F-T1). It is `Fire` with
//     the outcome GaveUp here, valid like a fire.
//   - Ids are the actor and position. R-13 also digests the key and step; this proof does not need them.
//   - AnswerCheck does not wait for a live attempt: that is for liveness, and leaving it out only allows more runs.
//
// FINDINGS, for the seam and the conformance scenarios. Each is now in the seam's facts (protocol 4.9, SPEC section 0):
//   F-H1 "A restore is a whole prefix of the history, with no hole". All-or-nothing makes each transaction whole,
//        not the sequence. A restore with a hole breaks the proof (host_restore_has_a_hole).
//   F-H2 "Leave only once durable" must mean: once everything the handler read is durable, not only what it wrote. A repeat's receipt or a
//        refusal read from a tail that is lost at a takeover would otherwise answer a client about a history that no longer exists
//        (host_lets_a_read_only_reply_out_at_once).
//   F-H3 "One handler at a time" must include that a handler sees its holder's earlier writes before they are durable.
//   F-H4 Ids from the actor and position are safe here only with the recheck: a lost tail's position can hold another commit later, and its
//        sends must never have left. On this host they cannot. Without the recheck an id can name two commits.
//   F-H5 `now` can go back across a takeover, so the machine, not the host, must keep commit time from going back.
//
// CORRESPONDENCE. Request (4.1) request; StartFire (4.2) start_fire; Deliver, Receive, ReceiveReply, EndUnknown (4.3) deliver, receive,
// receive_reply, the Input::EndUnknown arm of decide; GrantClaim, GotClaim, AskCheck, AnswerCheck, SettleClaim (4.4) grant_claim, got_claim,
// ask_check, answer_check, the CheckAnswer arm; Begin, EndCall, Query, GotStatus, QueryTimeout (4.6) begin_call, the End arms, query, the Status
// arm, the StatusRequest arm; Perform, AnswerStatus destination_performs, destination_answers_status. Host steps: run_handler, make_durable,
// release, take_over, and Snapshot, Ship, Compact (4.7) cache_snapshot, ship, compact. Acquire, Recover, Sync, Flush, StoreReceive, Load, Unload and
// Crash belong to the host and appear only as take_over and make_durable. G-CP, G-LIVE, G-DUE, G-ABANDON are marked in `valid` and kernel_rule; the
// others are g_ functions.

use vstd::prelude::*;

verus! {

// =====================================================================================
// Names and what moves between actors (3.2, 3.5)
// =====================================================================================

/// S-TENANT-01: the scope all of an actor's state is keyed by.
pub struct Scope { pub tenant: nat, pub app: nat, pub actor: nat }

/// R-13: the id of work a commit stores (a timer, a message, an outside call): its actor and log
/// position. A digest is written as what it digests, so two ids are equal only if those are.
pub struct WorkId { pub actor: Scope, pub position: nat }

/// OPEN-6 and R-21: a claim id names the claiming actor, the client key, the holder actor, the slot
/// and the attempt.
pub struct ClaimId { pub actor: Scope, pub key: nat, pub holder: Scope, pub slot: nat, pub attempt: nat }

/// What a message asks of its receiver (3.1).
pub enum MessageBody { AppMove(nat), Arm { due: int, target: nat }, GiveUp { claim: ClaimId } }

/// A client move (3.1). The app's own effect is opaque (Consts.app_step); these are the kernel
/// effects a move can ask for. Take is a Create that gives a unique value, or a Spend: it needs a
/// claim on the slot. GiveUp is a Close of a record that holds a value: it gives it back by message.
pub enum ClientMove {
    Plain(nat),
    Arm { due: int, target: nat },
    Cancel { timer: WorkId },
    Send { to: Scope, body: MessageBody, rejection_path: bool },
    Call { dest: nat, record: nat },
    Take { holder: Scope, slot: nat, what: nat },
    GiveUp { claim: ClaimId, what: nat },
}

/// S-COMMIT-03: what a repeat of a key must match: action, params and principal.
pub struct Fingerprint { pub mv: ClientMove, pub who: nat }

/// A message stored in a commit (3.2).
pub struct Message { pub id: WorkId, pub to: Scope, pub body: MessageBody, pub rejection_path: bool, pub control_position: nat, pub at: int }

/// An answer to a client (3.8). Positions and times name the facts it rests on. HeldBy is Conflict(held
/// by a2); taken_from and taken_after are ghost and name the very answer it read, to this attempt.
pub enum Answer {
    Receipt { key: nat, fingerprint: Fingerprint, position: nat },
    Different { key: nat, fingerprint: Fingerprint, position: nat },
    Refused { key: nat, fingerprint: Fingerprint, time: int, control_position: nat },
    HeldBy { claim: ClaimId, fingerprint: Fingerprint, other: Scope, time: int, taken_from: Scope, taken_after: nat },
}

pub enum ClaimResult { Granted { position: nat }, Taken { other: Scope }, Released }

/// What a move can send (3.5). Every item leaves through the recheck.
pub enum Item {
    Answer(Answer),
    Message(Message),
    Reply { message: Message, applied: bool, position: nat },
    ClaimRequest(ClaimId),
    ClaimAnswer { claim: ClaimId, result: ClaimResult },
    Check(ClaimId),
    CheckAnswer { claim: ClaimId, bound: bool },
    CallRequest { dest: nat, call: WorkId, attempt: nat },
    StatusRequest { dest: nat, call: WorkId, attempt: nat },
}

/// One item and where it comes from. `after` is ghost: the length of the sender's history it rests on.
pub struct Sent { pub from: Scope, pub after: nat, pub item: Item }

pub enum CallResult { Answer, Transient, Unknown }

/// A destination's answer (4.6), naming the request it answers.
pub enum EgressAnswer { Call { request: Sent, result: CallResult }, Status { request: Sent, done: bool } }

/// Ghost: what a commit was decided from. No step reads it. The proof ties a commit to its cause.
pub enum Cause { Nothing, Wire(Sent), Egress(EgressAnswer) }

pub enum FireOutcome { Applied, Refused, GaveUp }

pub enum MessageResult { Applied, Refused, Unknown }

/// The operation of one commit: a client move, or one of the kernel's records (3.2).
#[allow(inconsistent_fields)]
pub enum Op {
    Client(ClientMove),
    Fire { timer: WorkId, outcome: FireOutcome },
    Apply(Message),
    Reject(Message),
    Outcome { message: Message, result: MessageResult },
    Ask { claim: ClaimId, fingerprint: Fingerprint },
    Claim { claim: ClaimId },
    Bind { claim: ClaimId },
    Release { claim: ClaimId },
    Abandon { claim: ClaimId },
    Begin { call: WorkId, attempt: nat },
    End { call: WorkId, attempt: nat, result: CallResult },
    Queried { call: WorkId, attempt: nat },
    Settle { call: WorkId },
    Unsettled { call: WorkId },
}

/// S-COMMIT-03: a client key, or a fixed digest of a kernel move's cause that no caller can send.
pub enum Key {
    Client(nat),
    Fire(WorkId),
    GiveUp(WorkId),
    Decision(WorkId),
    Outcome(WorkId),
    Ask(ClaimId),
    Claim(ClaimId),
    Bind(ClaimId),
    Release(ClaimId),
    Abandon(ClaimId),
    Begin(WorkId, nat),
    End(WorkId, nat),
    Queried(WorkId, nat),
    Settle(WorkId),
    Unsettled(WorkId),
}

/// One record of an actor's history (3.2). `put_at`, the true time it landed, and `cause` are ghost.
pub struct Commit {
    pub key: Key,
    pub fingerprint: Option<Fingerprint>,
    pub op: Op,
    pub carries: Option<ClaimId>,
    pub at: int,
    pub control_position: nat,
    pub put_at: int,
    pub cause: Cause,
}

/// The app's own state, encoded as a number. Its rules and its fold are arbitrary below.
pub type AppState = nat;

/// 2.1: every value is arbitrary, so the proofs hold for all of them. `scopes` is any finite set of
/// actors of any apps of any tenants. `clocks_within_skew`: the host's `now` stays within SKEW of true
/// time; only the theorems that say so ask for it. `holds_uses`: a holder actor whose slots are grant
/// uses, spent once and never given back (4.4).
pub struct Consts {
    pub scopes: Set<Scope>,
    pub window: Option<nat>,
    pub message_bound: Option<nat>,
    pub skew: nat,
    pub clocks_within_skew: bool,
    pub call_tries: nat,
    pub app_start: AppState,
    pub app_step: spec_fn(AppState, nat, Commit) -> AppState,
    pub app_allows: spec_fn(AppState, ClientMove, nat) -> bool,
    pub app_allows_message: spec_fn(AppState, MessageBody, nat) -> bool,
    pub app_allows_touch: spec_fn(AppState, nat, nat) -> bool,
    pub holds_uses: spec_fn(Scope) -> bool,
    pub has_status_query: spec_fn(nat) -> bool,
    pub at_most_once: spec_fn(nat) -> bool,
}

// =====================================================================================
// 3.2 What a history means: fold
// =====================================================================================

/// One entry of the dedup index, with what the record settled (R-12).
pub struct SeenEntry { pub position: nat, pub fingerprint: Option<Fingerprint>, pub at: int, pub decision: Option<(Message, bool)> }

pub struct Timer { pub due: int, pub target: nat }

/// A message in its sender's commit: `ended` is none while it is pending.
pub struct OutEntry { pub message: Message, pub ended: Option<MessageResult> }

pub enum CallState { Idle, Started(nat), Answered, Failed, Unknown }

/// A call in its actor's commit. `queried` is the attempt whose status query has ended. The protocol
/// keeps that in node memory; here it is journaled, since a handler sees no other memory.
pub struct CallEntry { pub dest: nat, pub record: nat, pub tries: nat, pub state: CallState, pub last: Option<CallResult>, pub queried: nat }

/// A claimed or bound slot at a holder actor. A slot with no entry is free.
pub struct Hold { pub claim: ClaimId, pub bound: bool }

/// fold(L) of 3.2: the state a history gives. The host keeps nothing else for the actor.
pub struct ActorState {
    pub app: AppState,
    pub seen: Map<Key, SeenEntry>,
    pub live: Map<WorkId, Timer>,
    pub out: Map<WorkId, OutEntry>,
    pub calls: Map<WorkId, CallEntry>,
    pub attempts: nat,
    pub asking: Map<ClaimId, Fingerprint>,
    pub carried: Set<ClaimId>,
    pub abandoned: Set<ClaimId>,
    pub given_up: Set<ClaimId>,
    pub holds: Map<nat, Hold>,
    pub control_position: nat,
    pub last_at: int,
}

pub open spec fn start_state(c: Consts) -> ActorState {
    ActorState {
        app: c.app_start, seen: Map::empty(), live: Map::empty(), out: Map::empty(), calls: Map::empty(), attempts: 0, asking: Map::empty(),
        carried: Set::empty(), abandoned: Set::empty(), given_up: Set::empty(), holds: Map::empty(), control_position: 0, last_at: 0,
    }
}

/// `key` is in the index and has not left the window by `time`.
pub open spec fn unexpired(c: Consts, s: ActorState, key: Key, time: int) -> bool {
    s.seen.contains_key(key) && match c.window {
        Some(window) => s.seen[key].at + window > time,
        None => true,
    }
}

/// decision(r) of 3.2 (R-12).
pub open spec fn decision_of(op: Op) -> Option<(Message, bool)> {
    match op {
        Op::Apply(m) => Some((m, true)),
        Op::Reject(m) => Some((m, false)),
        _ => None,
    }
}

/// R-13: ids come from the actor and the log position, and from nothing else.
pub open spec fn work_id(a: Scope, position: nat) -> WorkId {
    WorkId { actor: a, position }
}

/// The timer a commit sets: Arm, or Apply of an Arm message.
pub open spec fn timer_made(op: Op) -> Option<Timer> {
    match op {
        Op::Client(ClientMove::Arm { due, target }) => Some(Timer { due, target }),
        Op::Apply(m) => match m.body {
            MessageBody::Arm { due, target } => Some(Timer { due, target }),
            _ => None,
        },
        _ => None,
    }
}

/// The message a commit stores: a Send, or the give-back a GiveUp carries.
pub open spec fn stored_message(a: Scope, position: nat, r: Commit) -> Option<Message> {
    let id = work_id(a, position);
    match r.op {
        Op::Client(ClientMove::Send { to, body, rejection_path }) =>
            Some(Message { id, to, body, rejection_path, control_position: r.control_position, at: r.at }),
        Op::Client(ClientMove::GiveUp { claim, what }) =>
            Some(Message { id, to: claim.holder, body: MessageBody::GiveUp { claim }, rejection_path: false, control_position: r.control_position, at: r.at }),
        _ => None,
    }
}

pub open spec fn live_after(a: Scope, s: ActorState, position: nat, r: Commit) -> Map<WorkId, Timer> {
    match timer_made(r.op) {
        Some(timer) => s.live.insert(work_id(a, position), timer),
        None => match r.op {
            Op::Client(ClientMove::Cancel { timer }) => s.live.remove(timer),
            Op::Fire { timer, outcome } => s.live.remove(timer),
            _ => s.live,
        },
    }
}

pub open spec fn out_after(a: Scope, s: ActorState, position: nat, r: Commit) -> Map<WorkId, OutEntry> {
    match stored_message(a, position, r) {
        Some(m) => s.out.insert(m.id, OutEntry { message: m, ended: None }),
        None => match r.op {
            Op::Outcome { message, result } => s.out.insert(message.id, OutEntry { message: s.out[message.id].message, ended: Some(result) }),
            _ => s.out,
        },
    }
}

/// End(q, j, res) of 3.2: the state an attempt's end leaves its call in.
pub open spec fn state_after_end(c: Consts, e: CallEntry, attempt: nat, result: CallResult) -> CallState {
    match result {
        CallResult::Answer => CallState::Answered,
        CallResult::Transient =>
            if (c.at_most_once)(e.dest) { CallState::Failed } else if attempt == c.call_tries { CallState::Unknown } else { CallState::Idle },
        CallResult::Unknown =>
            if (c.at_most_once)(e.dest) || (attempt == c.call_tries && !(c.has_status_query)(e.dest)) { CallState::Unknown } else { CallState::Idle },
    }
}

pub open spec fn calls_after(c: Consts, a: Scope, s: ActorState, position: nat, r: Commit) -> Map<WorkId, CallEntry> {
    match r.op {
        Op::Client(ClientMove::Call { dest, record }) =>
            s.calls.insert(work_id(a, position), CallEntry { dest, record, tries: 0, state: CallState::Idle, last: None, queried: 0 }),
        Op::Begin { call, attempt } => s.calls.insert(call, CallEntry { state: CallState::Started(attempt), tries: attempt, ..s.calls[call] }),
        Op::End { call, attempt, result } =>
            s.calls.insert(call, CallEntry { state: state_after_end(c, s.calls[call], attempt, result), last: Some(result), ..s.calls[call] }),
        Op::Queried { call, attempt } => s.calls.insert(call, CallEntry { queried: attempt, ..s.calls[call] }),
        Op::Settle { call } => s.calls.insert(call, CallEntry { state: CallState::Answered, ..s.calls[call] }),
        Op::Unsettled { call } => s.calls.insert(call, CallEntry { state: CallState::Unknown, ..s.calls[call] }),
        _ => s.calls,
    }
}

pub open spec fn holds_after(s: ActorState, r: Commit) -> Map<nat, Hold> {
    match r.op {
        Op::Claim { claim } => s.holds.insert(claim.slot, Hold { claim, bound: false }),
        Op::Bind { claim } => s.holds.insert(claim.slot, Hold { claim, bound: true }),
        Op::Release { claim } => s.holds.remove(claim.slot),
        Op::Apply(m) => match m.body {
            MessageBody::GiveUp { claim } =>
                if s.holds.contains_key(claim.slot) && s.holds[claim.slot].claim == claim { s.holds.remove(claim.slot) } else { s.holds },
            _ => s.holds,
        },
        _ => s.holds,
    }
}

/// One commit at `position`, applied to a state (3.2).
pub open spec fn fold_commit(c: Consts, a: Scope, s: ActorState, position: nat, r: Commit) -> ActorState {
    ActorState {
        app: (c.app_step)(s.app, position, r),
        seen: if unexpired(c, s, r.key, r.at) {
            s.seen
        } else {
            s.seen.insert(r.key, SeenEntry { position, fingerprint: r.fingerprint, at: r.at, decision: decision_of(r.op) })
        },
        live: live_after(a, s, position, r),
        out: out_after(a, s, position, r),
        calls: calls_after(c, a, s, position, r),
        attempts: if r.op is Ask { s.attempts + 1 } else { s.attempts },
        asking: match r.op {
            Op::Ask { claim, fingerprint } => s.asking.insert(claim, fingerprint),
            _ => s.asking,
        },
        carried: match r.carries {
            Some(claim) => s.carried.insert(claim),
            None => s.carried,
        },
        abandoned: match r.op {
            Op::Abandon { claim } => s.abandoned.insert(claim),
            _ => s.abandoned,
        },
        given_up: match r.op {
            Op::Client(ClientMove::GiveUp { claim, what }) => s.given_up.insert(claim),
            _ => s.given_up,
        },
        holds: holds_after(s, r),
        control_position: r.control_position,
        last_at: r.at,
    }
}

/// fold(L) of 3.2.
pub open spec fn fold(c: Consts, a: Scope, history: Seq<Commit>) -> ActorState
    decreases history.len(),
{
    if history.len() == 0 {
        start_state(c)
    } else {
        fold_commit(c, a, fold(c, a, history.drop_last()), (history.len() - 1) as nat, history.last())
    }
}

// =====================================================================================
// 3.2 and 4.10 The rules. A plant is a small change to one rule. Properties never call `valid` or a
// g_ function, so a plant changes the protocol and never the property that catches it. The one property
// that reads a rule is S-1(c), a refusal, which is about client_rule.
// =====================================================================================

/// The commit time a handler uses: `now`, kept from going back. The host's `now` can go back across a
/// takeover or a clock step; a commit's time cannot.
pub open spec fn g_commit_time(s: ActorState, now: int) -> int {
    if now >= s.last_at { now } else { s.last_at }
}

/// G-DEDUP and G-MDEDUP: a key in the window is a repeat. Request, GotClaim, Receive and `valid` ask.
pub open spec fn g_is_repeat(c: Consts, s: ActorState, key: Key, time: int) -> bool {
    unexpired(c, s, key, time)
}

/// `valid`'s use of it. A fire needs no help from dedup (G-LIVE), and a claim's key stays out for good,
/// expired or not.
pub open spec fn g_key_is_new(c: Consts, s: ActorState, r: Commit) -> bool {
    match r.op {
        Op::Fire { .. } => true,
        Op::Claim { .. } => !s.seen.contains_key(r.key),
        _ => !g_is_repeat(c, s, r.key, r.at),
    }
}

/// G-STALE: a copy past MSG_BOUND is dropped. Deliver's resend bound is the same test.
pub open spec fn g_copy_is_fresh(c: Consts, m: Message, at: int) -> bool {
    match c.message_bound {
        Some(bound) => at < m.at + bound,
        None => true,
    }
}

/// EndUnknown's wait: the bound and twice the skew have passed.
pub open spec fn g_bound_has_passed(c: Consts, m: Message, at: int) -> bool {
    match c.message_bound {
        Some(bound) => at >= m.at + bound + 2 * c.skew,
        None => false,
    }
}

/// G-FP: a repeat matches the key's first fingerprint.
pub open spec fn g_same_fingerprint(first: Option<Fingerprint>, fingerprint: Fingerprint) -> bool {
    first == Some(fingerprint)
}

/// G-CLAIM: a Take carries a claim, its own, for its key, on that very slot, asked for here, not
/// abandoned and not carried before. Nothing else carries a claim.
pub open spec fn g_claim(a: Scope, s: ActorState, r: Commit) -> bool {
    match r.op {
        Op::Client(ClientMove::Take { holder, slot, what }) => match r.carries {
            Some(claim) => claim.actor == a && r.key == Key::Client(claim.key) && claim.holder == holder && claim.slot == slot
                && s.asking.contains_key(claim) && !s.abandoned.contains(claim) && !s.carried.contains(claim),
            None => false,
        },
        _ => r.carries is None,
    }
}

/// A call is in flight while it is started, or idle with tries at least 1 (3.2).
pub open spec fn in_flight(e: CallEntry) -> bool {
    e.state is Started || (e.state is Idle && e.tries >= 1)
}

/// G-ONE: no other call of the same record is in flight.
pub open spec fn g_one_call_per_record(s: ActorState, call: WorkId) -> bool {
    forall|other: WorkId| #[trigger] s.calls.contains_key(other) && other != call && s.calls[other].record == s.calls[call].record ==> !in_flight(s.calls[other])
}

/// G-QUERY: resend after an unknown, or end unsettled, only after that attempt's status query ended.
pub open spec fn g_query_ended(c: Consts, e: CallEntry) -> bool {
    e.tries == 0 || e.last != Some(CallResult::Unknown) || !(c.has_status_query)(e.dest) || e.queried == e.tries
}

/// The call is idle after its attempt `attempt` ended unknown: it waits for that status query.
pub open spec fn waits_for_query(s: ActorState, call: WorkId, attempt: nat) -> bool {
    s.calls.contains_key(call) && s.calls[call].state is Idle && s.calls[call].tries == attempt && s.calls[call].last == Some(CallResult::Unknown)
}

/// The app's rule for a client move, with the kernel's own part (3.2's allowed). A client cannot forge
/// a give-back; a message stays inside its sender's tenant (G-19); a holder actor is of the claimer's
/// app (R-9); a value is given back only by the actor holding it, once; a grant use never is (4.4).
pub open spec fn client_rule(c: Consts, a: Scope, s: ActorState, mv: ClientMove, control_position: nat) -> bool {
    (c.app_allows)(s.app, mv, control_position) && match mv {
        ClientMove::Cancel { timer } => s.live.contains_key(timer),
        ClientMove::Send { to, body, rejection_path } => to.tenant == a.tenant && !(body is GiveUp),
        ClientMove::Take { holder, slot, what } => holder.tenant == a.tenant && holder.app == a.app,
        ClientMove::GiveUp { claim, what } => claim.actor == a && claim.holder.tenant == a.tenant && s.carried.contains(claim) && !s.given_up.contains(claim) && !(c.holds_uses)(claim.holder),
        _ => true,
    }
}

/// The app's rule for a message at its receiver. A give-back's rule is always true (3.2).
pub open spec fn message_rule(c: Consts, s: ActorState, m: Message, control_position: nat) -> bool {
    match m.body {
        MessageBody::GiveUp { claim } => true,
        _ => (c.app_allows_message)(s.app, m.body, control_position),
    }
}

/// What every decision of a message needs: it is for this actor, from this tenant; G-STALE; and G-CP at
/// Receive: a message of the same app waits for its sender's control position.
pub open spec fn decision_rule(c: Consts, a: Scope, m: Message, r: Commit) -> bool {
    &&& m.to == a
    &&& m.id.actor.tenant == a.tenant
    &&& g_copy_is_fresh(c, m, r.at)
    &&& m.id.actor.app == a.app ==> r.control_position >= m.control_position
}

/// The fixed key of a kernel record (3.2).
pub open spec fn kernel_key(op: Op) -> Option<Key> {
    match op {
        Op::Client(_) => None,
        Op::Fire { timer, outcome: FireOutcome::GaveUp } => Some(Key::GiveUp(timer)), // S-WORK-03: its own key, valid like a fire
        Op::Fire { timer, .. } => Some(Key::Fire(timer)),
        Op::Apply(m) => Some(Key::Decision(m.id)),
        Op::Reject(m) => Some(Key::Decision(m.id)),
        Op::Outcome { message, .. } => Some(Key::Outcome(message.id)),
        Op::Ask { claim, .. } => Some(Key::Ask(claim)),
        Op::Claim { claim } => Some(Key::Claim(claim)),
        Op::Bind { claim } => Some(Key::Bind(claim)),
        Op::Release { claim } => Some(Key::Release(claim)),
        Op::Abandon { claim } => Some(Key::Abandon(claim)),
        Op::Begin { call, attempt } => Some(Key::Begin(call, attempt)),
        Op::End { call, attempt, .. } => Some(Key::End(call, attempt)),
        Op::Queried { call, attempt } => Some(Key::Queried(call, attempt)),
        Op::Settle { call } => Some(Key::Settle(call)),
        Op::Unsettled { call } => Some(Key::Unsettled(call)),
    }
}

/// An attempt's fingerprint is a Take of the very slot its claim id names.
pub open spec fn asks_for(fingerprint: Fingerprint, claim: ClaimId) -> bool {
    match fingerprint.mv {
        ClientMove::Take { holder, slot, what } => holder == claim.holder && slot == claim.slot,
        _ => false,
    }
}

/// The holder actor's hold on the slot is this claim, not yet bound.
pub open spec fn is_claimed(s: ActorState, claim: ClaimId) -> bool {
    s.holds.contains_key(claim.slot) && s.holds[claim.slot] == (Hold { claim, bound: false })
}

/// The rule of each kernel record (3.2).
pub open spec fn kernel_rule(c: Consts, a: Scope, s: ActorState, r: Commit) -> bool {
    match r.op {
        Op::Client(_) => true,
        Op::Fire { timer, outcome } =>
            s.live.contains_key(timer) // G-LIVE
            && (outcome is GaveUp || r.at >= s.live[timer].due), // G-DUE
        Op::Apply(m) => decision_rule(c, a, m, r) && message_rule(c, s, m, r.control_position),
        Op::Reject(m) => decision_rule(c, a, m, r),
        Op::Outcome { message, result } =>
            s.out.contains_key(message.id) && s.out[message.id].message == message && s.out[message.id].ended is None
            && (result is Unknown ==> g_bound_has_passed(c, message, r.at)),
        Op::Ask { claim, fingerprint } =>
            claim.actor == a && claim.attempt == s.attempts + 1 // each asked claim takes the next attempt number, read from the history
            && claim.holder.tenant == a.tenant && claim.holder.app == a.app && asks_for(fingerprint, claim),
        Op::Claim { claim } => claim.holder == a && claim.actor.tenant == a.tenant && !s.holds.contains_key(claim.slot),
        Op::Bind { claim } => claim.holder == a && is_claimed(s, claim),
        Op::Release { claim } => claim.holder == a && is_claimed(s, claim),
        Op::Abandon { claim } => claim.actor == a && !s.abandoned.contains(claim) && !s.carried.contains(claim), // G-ABANDON
        Op::Begin { call, attempt } =>
            s.calls.contains_key(call) && s.calls[call].state is Idle && attempt == s.calls[call].tries + 1 && attempt <= c.call_tries
            && g_one_call_per_record(s, call) && g_query_ended(c, s.calls[call]),
        Op::End { call, attempt, result } => s.calls.contains_key(call) && s.calls[call].state == CallState::Started(attempt),
        Op::Queried { call, attempt } => waits_for_query(s, call, attempt),
        Op::Settle { call } => s.calls.contains_key(call) && waits_for_query(s, call, s.calls[call].tries),
        Op::Unsettled { call } => waits_for_query(s, call, c.call_tries) && g_query_ended(c, s.calls[call]),
    }
}

/// valid(S, r) of 3.2: the check of a commit against the state at the position it fills.
pub open spec fn valid(c: Consts, a: Scope, s: ActorState, r: Commit) -> bool {
    &&& r.control_position >= s.control_position // G-CP
    &&& r.at >= s.last_at // commit time never goes back
    &&& g_key_is_new(c, s, r)
    &&& g_claim(a, s, r)
    &&& kernel_rule(c, a, s, r)
    &&& match r.op {
        Op::Client(mv) => r.key is Client && r.fingerprint is Some && r.fingerprint->0.mv == mv && client_rule(c, a, s, mv, r.control_position),
        _ => kernel_key(r.op) == Some(r.key),
    }
}

// =====================================================================================
// 4 The machine: one pure step for each input. It reads only the state of its own scope.
// =====================================================================================

/// `decide` returns Refused, and then nothing takes effect, or one commit and one item, which take
/// effect together.
pub enum Decision { Refused, Effects { commit: Option<Commit>, leaving: Option<Item> } }

/// What a move is told when it runs: `now` from the host, the control position its holder has adopted,
/// and the true time, ghost.
pub struct Moment { pub now: int, pub control_position: nat, pub true_time: int }

/// One request, one due timer, or one piece of the kernel's own work, as the seam runs it.
pub enum Input {
    Request { key: nat, mv: ClientMove, who: nat },
    DueTimer { timer: WorkId },
    TimerGaveUp { timer: WorkId },
    Deliver { id: WorkId },
    EndUnknown { id: WorkId },
    AskCheck { slot: nat },
    BeginCall { call: WorkId },
    CallUnanswered { call: WorkId, attempt: nat },
    Query { call: WorkId },
    Arrived(Sent),
    EgressAnswered(EgressAnswer),
}

/// What a handler knows.
pub struct Handler { pub actor: Scope, pub position: nat, pub time: int, pub control_position: nat, pub put_at: int, pub cause: Cause }

/// stage of section 4: a commit goes out only if it is valid at the end of the history.
pub open spec fn stage(c: Consts, h: Handler, s: ActorState, key: Key, fingerprint: Option<Fingerprint>, op: Op, carries: Option<ClaimId>, leaving: Option<Item>) -> Decision {
    let r = Commit { key, fingerprint, op, carries, at: h.time, control_position: h.control_position, put_at: h.put_at, cause: h.cause };
    if valid(c, h.actor, s, r) { Decision::Effects { commit: Some(r), leaving } } else { Decision::Refused }
}

/// A kernel record with no item.
pub open spec fn stage_record(c: Consts, h: Handler, s: ActorState, op: Op) -> Decision {
    stage(c, h, s, kernel_key(op)->0, None, op, None, None)
}

/// A handler that writes nothing and sends one item. The item waits for the history it read.
pub open spec fn reply(item: Item) -> Decision {
    Decision::Effects { commit: None, leaving: Some(item) }
}

/// The first answer again, for a repeat of a key (4.1): G-FP.
pub open spec fn answer_repeat(s: ActorState, key: nat, fingerprint: Fingerprint) -> Decision {
    let entry = s.seen[Key::Client(key)];
    if g_same_fingerprint(entry.fingerprint, fingerprint) {
        reply(Item::Answer(Answer::Receipt { key, fingerprint, position: entry.position }))
    } else {
        reply(Item::Answer(Answer::Different { key, fingerprint, position: entry.position }))
    }
}

/// The refusal of a client move under the app's rule (S-1(c)).
pub open spec fn refuse(h: Handler, key: nat, fingerprint: Fingerprint) -> Decision {
    reply(Item::Answer(Answer::Refused { key, fingerprint, time: h.time, control_position: h.control_position }))
}

/// A client move with its receipt.
pub open spec fn stage_move(c: Consts, h: Handler, s: ActorState, key: nat, fingerprint: Fingerprint, carries: Option<ClaimId>) -> Decision {
    stage(c, h, s, Key::Client(key), Some(fingerprint), Op::Client(fingerprint.mv), carries, Some(Item::Answer(Answer::Receipt { key, fingerprint, position: h.position })))
}

/// Request of 4.1. A move that needs a claim first journals its attempt and asks.
pub open spec fn request(c: Consts, h: Handler, s: ActorState, key: nat, mv: ClientMove, who: nat) -> Decision {
    let fingerprint = Fingerprint { mv, who };
    if g_is_repeat(c, s, Key::Client(key), h.time) {
        answer_repeat(s, key, fingerprint)
    } else if !client_rule(c, h.actor, s, mv, h.control_position) {
        refuse(h, key, fingerprint)
    } else {
        match mv {
            ClientMove::Take { holder, slot, what } => {
                let claim = ClaimId { actor: h.actor, key, holder, slot, attempt: s.attempts + 1 };
                stage(c, h, s, Key::Ask(claim), None, Op::Ask { claim, fingerprint }, None, Some(Item::ClaimRequest(claim)))
            },
            _ => stage_move(c, h, s, key, fingerprint, None),
        }
    }
}

/// StartFire of 4.2. A delivery may be late or repeated: the check is G-LIVE and G-DUE, in valid.
pub open spec fn start_fire(c: Consts, h: Handler, s: ActorState, timer: WorkId) -> Decision {
    let outcome = if (c.app_allows_touch)(s.app, s.live[timer].target, h.control_position) { FireOutcome::Applied } else { FireOutcome::Refused };
    stage_record(c, h, s, Op::Fire { timer, outcome })
}

/// Deliver of 4.3. The copy waits for the history it read, so it leaves only once that is durable
/// (G-CONFIRMED) and only while the holder still owns the actor. G-ORDER is left out: no property here
/// rests on it (M-2 is not proved here), and without it this step allows more runs.
pub open spec fn deliver(c: Consts, h: Handler, s: ActorState, id: WorkId) -> Decision {
    let entry = s.out[id];
    if s.out.contains_key(id) && entry.ended is None && g_copy_is_fresh(c, entry.message, h.time) {
        reply(Item::Message(entry.message))
    } else {
        Decision::Refused
    }
}

/// Receive of 4.3.
pub open spec fn receive(c: Consts, h: Handler, s: ActorState, m: Message) -> Decision {
    let key = Key::Decision(m.id);
    if m.to != h.actor || !g_copy_is_fresh(c, m, h.time) {
        Decision::Refused
    } else if g_is_repeat(c, s, key, h.time) {
        match s.seen[key].decision {
            Some((first, applied)) => reply(Item::Reply { message: first, applied, position: s.seen[key].position }),
            None => Decision::Refused,
        }
    } else if message_rule(c, s, m, h.control_position) {
        stage(c, h, s, key, None, Op::Apply(m), None, Some(Item::Reply { message: m, applied: true, position: h.position }))
    } else {
        stage(c, h, s, key, None, Op::Reject(m), None, Some(Item::Reply { message: m, applied: false, position: h.position }))
    }
}

/// ReceiveReply of 4.3: the sender journals what the receiver decided.
pub open spec fn receive_reply(c: Consts, h: Handler, s: ActorState, m: Message, applied: bool) -> Decision {
    stage_record(c, h, s, Op::Outcome { message: m, result: if applied { MessageResult::Applied } else { MessageResult::Refused } })
}

/// GrantClaim of 4.4.
pub open spec fn grant_claim(c: Consts, h: Handler, s: ActorState, claim: ClaimId) -> Decision {
    let slot = claim.slot;
    if claim.holder != h.actor || claim.actor.tenant != h.actor.tenant {
        Decision::Refused
    } else if s.seen.contains_key(Key::Claim(claim)) {
        if s.holds.contains_key(slot) && s.holds[slot].claim == claim {
            reply(Item::ClaimAnswer { claim, result: ClaimResult::Granted { position: s.seen[Key::Claim(claim)].position } })
        } else {
            reply(Item::ClaimAnswer { claim, result: ClaimResult::Released })
        }
    } else if !s.holds.contains_key(slot) {
        stage(c, h, s, Key::Claim(claim), None, Op::Claim { claim }, None, Some(Item::ClaimAnswer { claim, result: ClaimResult::Granted { position: h.position } }))
    } else if !s.holds[slot].bound && s.holds[slot].claim.actor == claim.actor {
        Decision::Effects { commit: None, leaving: None }
    } else {
        reply(Item::ClaimAnswer { claim, result: ClaimResult::Taken { other: s.holds[slot].claim.actor } })
    }
}

/// GotClaim of 4.4. An answer names its claim id, and so its attempt: only that attempt reads it (R-21).
pub open spec fn got_claim(c: Consts, h: Handler, s: ActorState, sent: Sent, claim: ClaimId, result: ClaimResult) -> Decision {
    let fingerprint = s.asking[claim];
    let key = claim.key;
    if claim.actor != h.actor || !s.asking.contains_key(claim) {
        Decision::Refused
    } else if result is Released {
        Decision::Effects { commit: None, leaving: None }
    } else if g_is_repeat(c, s, Key::Client(key), h.time) {
        answer_repeat(s, key, fingerprint)
    } else {
        match result {
            ClaimResult::Taken { other } =>
                reply(Item::Answer(Answer::HeldBy { claim, fingerprint, other, time: h.time, taken_from: sent.from, taken_after: sent.after })),
            _ => if client_rule(c, h.actor, s, fingerprint.mv, h.control_position) {
                stage_move(c, h, s, key, fingerprint, Some(claim))
            } else {
                refuse(h, key, fingerprint)
            },
        }
    }
}

/// AskCheck of 4.4.
pub open spec fn ask_check(h: Handler, s: ActorState, slot: nat) -> Decision {
    let claim = s.holds[slot].claim;
    if s.holds.contains_key(slot) && !s.holds[slot].bound && claim.holder == h.actor && claim.slot == slot && claim.actor.tenant == h.actor.tenant {
        reply(Item::Check(claim))
    } else {
        Decision::Refused
    }
}

/// AnswerCheck of 4.4. Safety does not need the protocol's wait for a live attempt, so it is left out:
/// this step allows more runs than the protocol does.
pub open spec fn answer_check(c: Consts, h: Handler, s: ActorState, claim: ClaimId) -> Decision {
    if claim.actor != h.actor || claim.holder.tenant != h.actor.tenant {
        Decision::Refused
    } else if s.abandoned.contains(claim) {
        reply(Item::CheckAnswer { claim, bound: false })
    } else if s.carried.contains(claim) {
        reply(Item::CheckAnswer { claim, bound: true })
    } else {
        stage(c, h, s, Key::Abandon(claim), None, Op::Abandon { claim }, None, Some(Item::CheckAnswer { claim, bound: false }))
    }
}

/// Begin of 4.6. The attempt's request is a send of the Begin's own transaction, so the host lets it out
/// once, only once the Begin is durable, and only while this holder owns the actor. That is R-7 with no
/// node memory: a later holder never sends this attempt.
pub open spec fn begin_call(c: Consts, h: Handler, s: ActorState, call: WorkId) -> Decision {
    let e = s.calls[call];
    let attempt = e.tries + 1;
    if !s.calls.contains_key(call) || !g_query_ended(c, e) {
        Decision::Refused
    } else if e.tries == c.call_tries {
        stage_record(c, h, s, Op::Unsettled { call })
    } else {
        stage(c, h, s, Key::Begin(call, attempt), None, Op::Begin { call, attempt }, None, Some(Item::CallRequest { dest: e.dest, call, attempt }))
    }
}

/// Query of 4.6.
pub open spec fn query(c: Consts, h: Handler, s: ActorState, call: WorkId) -> Decision {
    let e = s.calls[call];
    if s.calls.contains_key(call) && waits_for_query(s, call, e.tries) && (c.has_status_query)(e.dest) && !(c.at_most_once)(e.dest) {
        reply(Item::StatusRequest { dest: e.dest, call, attempt: e.tries })
    } else {
        Decision::Refused
    }
}

/// What a commit made from this input was decided from.
pub open spec fn cause_of(input: Input) -> Cause {
    match input {
        Input::Arrived(sent) => Cause::Wire(sent),
        Input::EgressAnswered(answer) => Cause::Egress(answer),
        _ => Cause::Nothing,
    }
}

/// The machine: one pure step `(state, input) -> effects`. `position` is the history's length.
pub open spec fn decide(c: Consts, a: Scope, s: ActorState, position: nat, input: Input, moment: Moment) -> Decision {
    let h = Handler { actor: a, position, time: g_commit_time(s, moment.now), control_position: moment.control_position, put_at: moment.true_time, cause: cause_of(input) };
    match input {
        Input::Request { key, mv, who } => request(c, h, s, key, mv, who),
        Input::DueTimer { timer } => start_fire(c, h, s, timer),
        Input::TimerGaveUp { timer } => stage_record(c, h, s, Op::Fire { timer, outcome: FireOutcome::GaveUp }),
        Input::Deliver { id } => deliver(c, h, s, id),
        Input::EndUnknown { id } => stage_record(c, h, s, Op::Outcome { message: s.out[id].message, result: MessageResult::Unknown }), // EndUnknown of 4.3
        Input::AskCheck { slot } => ask_check(h, s, slot),
        Input::BeginCall { call } => begin_call(c, h, s, call),
        Input::CallUnanswered { call, attempt } => stage_record(c, h, s, Op::End { call, attempt, result: CallResult::Unknown }), // EndCall of 4.6
        Input::Query { call } => query(c, h, s, call),
        Input::Arrived(sent) => match sent.item {
            Item::Message(m) => receive(c, h, s, m),
            Item::Reply { message, applied, position } => receive_reply(c, h, s, message, applied),
            Item::ClaimRequest(claim) => grant_claim(c, h, s, claim),
            Item::ClaimAnswer { claim, result } => got_claim(c, h, s, sent, claim, result),
            Item::Check(claim) => answer_check(c, h, s, claim),
            Item::CheckAnswer { claim, bound } => // SettleClaim of 4.4
                stage_record(c, h, s, if bound { Op::Bind { claim } } else { Op::Release { claim } }),
            Item::StatusRequest { dest, call, attempt } => stage_record(c, h, s, Op::Queried { call, attempt }), // QueryTimeout of 4.6
            _ => Decision::Refused,
        },
        Input::EgressAnswered(answer) => match answer {
            EgressAnswer::Call { request: sent, result } => match sent.item {
                Item::CallRequest { dest, call, attempt } => stage_record(c, h, s, Op::End { call, attempt, result }), // EndCall of 4.6
                _ => Decision::Refused,
            },
            EgressAnswer::Status { request: sent, done } => match sent.item {
                Item::StatusRequest { dest, call, attempt } => // GotStatus of 4.6
                    if s.calls[call].tries != attempt { Decision::Refused }
                    else { stage_record(c, h, s, if done { Op::Settle { call } } else { Op::Queried { call, attempt } }) },
                _ => Decision::Refused,
            },
        },
    }
}

// =====================================================================================
// The abstract host: the facts of the seam, stated as its steps. The machine sees only `decide`.
// =====================================================================================

/// What one holder of one actor has done. Its handlers read and extend `history`. `history` up to `durable`
/// is in every later restore. `waiting` is what its handlers sent, for the recheck. The rest is 4.7, in this holder's
/// own area: `snapshot` is its cached state at `snapshot_at`, `copy` what the off-path copy holds, and `base` how far its
/// log is compacted. `history` keeps every record, as 3.3's log does, so a property can name one. A handler
/// reads no position below `snapshot_at`, and a position below `base` can be read only from `copy`.
pub struct Work {
    pub history: Seq<Commit>,
    pub durable: nat,
    pub waiting: Set<Sent>,
    pub snapshot: ActorState,
    pub snapshot_at: nat,
    pub copy: Seq<Commit>,
    pub base: nat,
}

/// One actor on the host: who owns it now, and the work of everyone who ever held it. `owner` is the
/// newest holder to have listed what its restore reads (take_over). A replaced holder's work stays here
/// and can go on growing: no step lets it out, and a later restore can read it (take_over).
pub struct ActorOnHost { pub owner: nat, pub work: Map<nat, Work> }

/// The whole system. `wire` is everything that ever left. It never shrinks, so one entry models loss
/// (never read), delay, reordering and repetition (read late or often) (3.5). `attempts_sent` is ghost.
pub struct State {
    pub actors: Map<Scope, ActorOnHost>,
    pub wire: Set<Sent>,
    pub egress: Set<EgressAnswer>,
    pub performed: Set<(nat, WorkId)>,
    pub attempts_sent: Seq<Sent>,
    pub true_time: nat,
}

/// The current holder's work.
pub open spec fn current(s: State, a: Scope) -> Work {
    s.actors[a].work[s.actors[a].owner]
}

/// The history every property reads: what the current holder's handlers read and extend.
pub open spec fn history_of(s: State, a: Scope) -> Seq<Commit> {
    current(s, a).history
}

pub open spec fn durable_of(s: State, a: Scope) -> nat {
    current(s, a).durable
}

/// S-TENANT-01: the scope handle the host mints for a move: from the actor the move runs on, never from
/// a value the input supplies. Every read and write of the move goes through it.
pub open spec fn mint_scope_handle(a: Scope, input: Input) -> Scope {
    a
}

/// A snapshot's state, with the records after it folded on.
pub open spec fn fold_on(c: Consts, a: Scope, snapshot: ActorState, snapshot_at: nat, records: Seq<Commit>) -> ActorState
    decreases records.len(),
{
    if records.len() == 0 {
        snapshot
    } else {
        fold_commit(c, a, fold_on(c, a, snapshot, snapshot_at, records.drop_last()), (snapshot_at + records.len() - 1) as nat, records.last())
    }
}

/// `load(a)` of 3.3, up to a position: the holder's own snapshot and its log after that, and nothing below it.
pub open spec fn load(c: Consts, a: Scope, work: Work, to: nat) -> ActorState {
    fold_on(c, a, work.snapshot, work.snapshot_at, work.history.subrange(work.snapshot_at as int, to as int))
}

/// Seam, "one handler at a time": a handler reads the state of its whole history, its holder's last write
/// included, and its commit fills the very next position, in one step. In every state of every run a load
/// through the holder's snapshot gives that same state (every_move_stays_readable).
pub open spec fn state_a_handler_reads(c: Consts, a: Scope, work: Work) -> ActorState {
    fold(c, a, work.history)
}

/// What a handler decides, with everything it reads.
pub open spec fn decision_at(c: Consts, s: State, a: Scope, generation: nat, input: Input, moment: Moment) -> Decision {
    let work = s.actors[mint_scope_handle(a, input)].work[generation];
    decide(c, a, state_a_handler_reads(c, a, work), work.history.len(), input, moment)
}

/// Seam, "all-or-nothing": the commit and the item land in one step, or neither does (Refused).
pub open spec fn work_after_transaction(a: Scope, work: Work, commit: Option<Commit>, leaving: Option<Item>) -> Work {
    let history = match commit {
        Some(r) => work.history.push(r),
        None => work.history,
    };
    let waiting = match leaving {
        Some(item) => work.waiting.insert(Sent { from: a, after: history.len(), item }),
        None => work.waiting,
    };
    Work { history, waiting, ..work }
}

/// Seam, "only if the holder still owns the actor": the fence at the reply. Nothing a replaced holder's
/// recheck holds ever leaves, though what it stored can become visible through a restore (take_over).
pub open spec fn g_holder_still_owns(actor: ActorOnHost, generation: nat) -> bool {
    generation == actor.owner
}

/// Seam, "leave only once durable".
pub open spec fn g_durable_before_leaving(work: Work, sent: Sent) -> bool {
    sent.after <= work.durable
}

/// Seam, "every answered write is in every later restore": what a restore reads holds the owner's
/// durable part, at the same positions. The holder it reads may be a replaced one.
pub open spec fn g_restore_holds_what_is_durable(owner: Work, read: Work, keep: nat) -> bool {
    &&& owner.durable <= keep
    &&& read.history.take(owner.durable as int) == owner.history.take(owner.durable as int)
}

/// Seam, "a restore is a whole prefix of the actor's history, in order, with no hole". All-or-nothing
/// says only that each transaction is whole.
pub open spec fn restored_history(read: Work, keep: nat) -> Seq<Commit> {
    read.history.take(keep as int)
}

/// 4.7: a restore reads the snapshot of the area it takes and that area's log after it. A cached snapshot and a
/// copy are of a stored prefix, so a restore of that area holds them (kernel_on_host_restore.rs shows this).
pub open spec fn g_restore_reads_its_own_area(read: Work, keep: nat) -> bool {
    read.snapshot_at <= keep && read.copy.len() <= keep
}

/// G-SNAPCOVER of 4.7: only behind the area's own snapshot and the off-path copy.
pub open spec fn g_snapcover(work: Work, to: nat) -> bool {
    to <= work.snapshot_at && to <= work.copy.len()
}

/// The host's `now`: any value, or within SKEW of true time when the clocks are assumed.
pub open spec fn g_now(c: Consts, s: State, moment: Moment) -> bool {
    &&& moment.true_time == s.true_time
    &&& c.clocks_within_skew ==> s.true_time - c.skew <= moment.now <= s.true_time + c.skew
}

/// What may be run: a request or a timer at any time, any number of times, late or repeated; a wire item
/// or a destination's answer only if it was sent. Seam, "delivered at least once": a timer's delivery
/// may repeat, so the machine, not the host, makes a fire once.
pub open spec fn input_has_arrived(s: State, input: Input) -> bool {
    match input {
        Input::Arrived(sent) => s.wire.contains(sent),
        Input::EgressAnswered(answer) => s.egress.contains(answer),
        _ => true,
    }
}

/// The host runs one input as one transaction (seam: "one request or one due timer in one transaction").
/// A replaced holder may run handlers too: they read and extend its own work, and go no further.
pub open spec fn run_handler(c: Consts, s: State, s2: State, a: Scope, generation: nat, input: Input, moment: Moment) -> bool {
    let handle = mint_scope_handle(a, input);
    let actor = s.actors[handle];
    &&& c.scopes.contains(a) && c.scopes.contains(handle) && actor.work.contains_key(generation)
    &&& input_has_arrived(s, input)
    &&& g_now(c, s, moment)
    &&& match decision_at(c, s, a, generation, input, moment) {
        Decision::Refused => s2 == s,
        Decision::Effects { commit, leaving } => s2 == State {
            actors: s.actors.insert(handle, ActorOnHost { owner: actor.owner, work: actor.work.insert(generation, work_after_transaction(a, actor.work[generation], commit, leaving)) }),
            ..s
        },
    }
}

/// More of a holder's history becomes durable.
pub open spec fn make_durable(c: Consts, s: State, s2: State, a: Scope, generation: nat, durable: nat) -> bool {
    let actor = s.actors[a];
    let work = actor.work[generation];
    &&& c.scopes.contains(a) && actor.work.contains_key(generation)
    &&& work.durable <= durable <= work.history.len()
    &&& s2 == State {
        actors: s.actors.insert(a, ActorOnHost { owner: actor.owner, work: actor.work.insert(generation, Work { durable, ..work }) }),
        ..s
    }
}

/// The recheck: one waiting item leaves, once, and a call request is counted (E-4).
pub open spec fn release(c: Consts, s: State, s2: State, a: Scope, generation: nat, sent: Sent) -> bool {
    let actor = s.actors[a];
    let work = actor.work[generation];
    &&& c.scopes.contains(a) && actor.work.contains_key(generation)
    &&& work.waiting.contains(sent)
    &&& g_holder_still_owns(actor, generation)
    &&& g_durable_before_leaving(work, sent)
    &&& s2 == State {
        actors: s.actors.insert(a, ActorOnHost { owner: actor.owner, work: actor.work.insert(generation, Work { waiting: work.waiting.remove(sent), ..work }) }),
        wire: s.wire.insert(sent),
        attempts_sent: if sent.item is CallRequest { s.attempts_sent.push(sent) } else { s.attempts_sent },
        ..s
    }
}

/// A takeover: a new holder lists what its restore reads, `keep` commits of `from`'s history, and owns the
/// actor unless a later holder has already listed. `from` may be a replaced holder: its late write can be
/// restored, with no failure if it lands before this listing (section 0's restore window). The old holder's
/// work stays, and whatever waits at its recheck never leaves. kernel_on_host_restore.rs shows that areas, a
/// conditional claim and a first snapshot give this step for any size.
pub open spec fn take_over(c: Consts, s: State, s2: State, a: Scope, from: nat, keep: nat, new_generation: nat) -> bool {
    let actor = s.actors[a];
    let read = actor.work[from];
    let owner = actor.work[actor.owner];
    &&& c.scopes.contains(a) && actor.work.contains_key(from) && !actor.work.contains_key(new_generation)
    &&& g_restore_holds_what_is_durable(owner, read, keep)
    &&& g_restore_reads_its_own_area(read, keep)
    &&& keep <= read.history.len()
    &&& s2 == State {
        actors: s.actors.insert(a, ActorOnHost {
            owner: if new_generation > actor.owner { new_generation } else { actor.owner },
            work: actor.work.insert(new_generation, Work {
                history: restored_history(read, keep),
                durable: owner.durable,
                waiting: Set::empty(),
                snapshot: load(c, a, read, keep), // its first snapshot
                snapshot_at: keep,
                copy: read.copy,
                base: read.base,
            }),
        }),
        ..s
    }
}

/// One holder's snapshot, copy or base changes, and nothing else does. Whoever may have replaced it (4.7).
pub open spec fn with_files(s: State, a: Scope, generation: nat, work: Work) -> State {
    let actor = s.actors[a];
    State { actors: s.actors.insert(a, ActorOnHost { owner: actor.owner, work: actor.work.insert(generation, work) }), ..s }
}

/// Snapshot of 4.7: a holder caches the state at a later position of its own history.
pub open spec fn cache_snapshot(c: Consts, s: State, s2: State, a: Scope, generation: nat, at: nat) -> bool {
    let work = s.actors[a].work[generation];
    &&& c.scopes.contains(a) && s.actors[a].work.contains_key(generation)
    &&& work.snapshot_at <= at <= work.history.len()
    &&& s2 == with_files(s, a, generation, Work { snapshot: load(c, a, work, at), snapshot_at: at, ..work })
}

/// Ship of 4.7: the off-path copy gets a longer prefix.
pub open spec fn ship(c: Consts, s: State, s2: State, a: Scope, generation: nat, to: nat) -> bool {
    let work = s.actors[a].work[generation];
    &&& c.scopes.contains(a) && s.actors[a].work.contains_key(generation)
    &&& work.copy.len() <= to <= work.history.len()
    &&& s2 == with_files(s, a, generation, Work { copy: work.history.take(to as int), ..work })
}

/// Compact of 4.7: the log's start is removed, behind what G-SNAPCOVER asks. Off the answer path.
pub open spec fn compact(c: Consts, s: State, s2: State, a: Scope, generation: nat, to: nat) -> bool {
    let work = s.actors[a].work[generation];
    &&& c.scopes.contains(a) && s.actors[a].work.contains_key(generation)
    &&& g_snapcover(work, to)
    &&& s2 == with_files(s, a, generation, Work { base: if to > work.base { to } else { work.base }, ..work })
}

/// Perform of 4.6: performs and answers, performs and says nothing, or performs nothing and says transient.
pub open spec fn destination_performs(s: State, s2: State, request: Sent, performs: bool, answer: Option<CallResult>) -> bool {
    &&& s.wire.contains(request) && request.item is CallRequest
    &&& (performs && (answer == Some(CallResult::Answer) || answer is None)) || (!performs && answer == Some(CallResult::Transient))
    &&& s2 == State {
        performed: if performs { s.performed.insert((request.item->CallRequest_dest, request.item->CallRequest_call)) } else { s.performed },
        egress: match answer {
            Some(result) => s.egress.insert(EgressAnswer::Call { request, result }),
            None => s.egress,
        },
        ..s
    }
}

/// AnswerStatus of 4.6: `done` only if the destination has performed the call.
pub open spec fn destination_answers_status(s: State, s2: State, request: Sent, done: bool) -> bool {
    &&& s.wire.contains(request) && request.item is StatusRequest
    &&& done ==> s.performed.contains((request.item->StatusRequest_dest, request.item->StatusRequest_call))
    &&& s2 == State { egress: s.egress.insert(EgressAnswer::Status { request, done }), ..s }
}

/// One step of the whole system.
pub enum Step {
    RunHandler { a: Scope, generation: nat, input: Input, moment: Moment },
    MakeDurable { a: Scope, generation: nat, durable: nat },
    Release { a: Scope, generation: nat, sent: Sent },
    TakeOver { a: Scope, from: nat, keep: nat, new_generation: nat },
    CacheSnapshot { a: Scope, generation: nat, at: nat },
    Ship { a: Scope, generation: nat, to: nat },
    Compact { a: Scope, generation: nat, to: nat },
    DestinationPerforms { request: Sent, performs: bool, answer: Option<CallResult> },
    DestinationAnswersStatus { request: Sent, done: bool },
    Tick,
}

pub open spec fn next_step(c: Consts, s: State, s2: State, step: Step) -> bool {
    match step {
        Step::RunHandler { a, generation, input, moment } => run_handler(c, s, s2, a, generation, input, moment),
        Step::MakeDurable { a, generation, durable } => make_durable(c, s, s2, a, generation, durable),
        Step::Release { a, generation, sent } => release(c, s, s2, a, generation, sent),
        Step::TakeOver { a, from, keep, new_generation } => take_over(c, s, s2, a, from, keep, new_generation),
        Step::CacheSnapshot { a, generation, at } => cache_snapshot(c, s, s2, a, generation, at),
        Step::Ship { a, generation, to } => ship(c, s, s2, a, generation, to),
        Step::Compact { a, generation, to } => compact(c, s, s2, a, generation, to),
        Step::DestinationPerforms { request, performs, answer } => destination_performs(s, s2, request, performs, answer),
        Step::DestinationAnswersStatus { request, done } => destination_answers_status(s, s2, request, done),
        Step::Tick => s2 == State { true_time: s.true_time + 1, ..s },
    }
}

pub open spec fn next(c: Consts, s: State, s2: State) -> bool {
    exists|step: Step| #[trigger] next_step(c, s, s2, step)
}

pub open spec fn start_actor(c: Consts) -> ActorOnHost {
    let first = Work { history: Seq::empty(), durable: 0, waiting: Set::empty(), snapshot: start_state(c), snapshot_at: 0, copy: Seq::empty(), base: 0 };
    ActorOnHost { owner: 0, work: Map::empty().insert(0nat, first) }
}

/// 3.9: every history is empty and nothing has been sent.
pub open spec fn init(c: Consts, s: State) -> bool {
    &&& s.actors.dom() == c.scopes
    &&& forall|a: Scope| #[trigger] c.scopes.contains(a) ==> s.actors[a] == start_actor(c)
    &&& s.wire == Set::<Sent>::empty() && s.egress == Set::<EgressAnswer>::empty() && s.performed == Set::<(nat, WorkId)>::empty()
    &&& s.attempts_sent == Seq::<Sent>::empty()
}

/// Seam, "a timer is delivered at least once while set, even on an unloaded actor, and a give-up is
/// recorded". For liveness (L-3): stated for the conformance scenarios, and no theorem here rests on it.
/// `theorem_a_delivered_timer_ends` is the one step of L-3 this proof does carry.
pub open spec fn timer_is_delivered_while_set(c: Consts, run: spec_fn(nat) -> State, steps: spec_fn(nat) -> Step) -> bool {
    forall|i: nat, a: Scope, timer: WorkId| #[trigger] fold(c, a, history_of(run(i), a)).live.contains_key(timer) ==> exists|j: nat| j >= i && match #[trigger] steps(j) {
        Step::RunHandler { a: b, generation, input, moment } =>
            b == a && generation == run(j).actors[a].owner && (input == (Input::DueTimer { timer }) || input == (Input::TimerGaveUp { timer })),
        _ => false,
    }
}

/// Seam, "a lost node's actors with pending work are taken over with nothing else asking". For
/// liveness: stated for the conformance scenarios, and no theorem here rests on it.
pub open spec fn lost_holder_is_taken_over(lost: spec_fn(nat, Scope) -> bool, steps: spec_fn(nat) -> Step) -> bool {
    forall|i: nat, a: Scope| #[trigger] lost(i, a) ==> exists|j: nat| j >= i && match #[trigger] steps(j) {
        Step::TakeOver { a: b, from, keep, new_generation } => b == a,
        _ => false,
    }
}

// =====================================================================================
// One history on its own: what `valid` at every position gives, for any length.
// =====================================================================================

/// S-1(a) at one position.
pub open spec fn valid_at(c: Consts, a: Scope, history: Seq<Commit>, i: int) -> bool {
    valid(c, a, fold(c, a, history.take(i)), history[i])
}

/// S-1(a): every commit is valid at the exact prefix it extends.
pub open spec fn history_is_valid(c: Consts, a: Scope, history: Seq<Commit>) -> bool {
    forall|i: int| 0 <= i < history.len() ==> #[trigger] valid_at(c, a, history, i)
}

pub proof fn lemma_prefix_valid(c: Consts, a: Scope, history: Seq<Commit>, n: int)
    requires
        history_is_valid(c, a, history),
        0 <= n <= history.len(),
    ensures
        history_is_valid(c, a, history.take(n)),
{
    let prefix = history.take(n);
    assert forall|i: int| 0 <= i < prefix.len() implies #[trigger] valid_at(c, a, prefix, i) by {
        assert(prefix.take(i) =~= history.take(i));
        assert(valid_at(c, a, history, i));
    }
}

/// A history is valid when the part before its last commit is, and the last commit is valid there.
pub proof fn lemma_last(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
        history.len() > 0,
    ensures
        history_is_valid(c, a, history.drop_last()),
        valid(c, a, fold(c, a, history.drop_last()), history.last()),
{
    assert(history.take(history.len() - 1) =~= history.drop_last());
    lemma_prefix_valid(c, a, history, history.len() - 1);
    assert(valid_at(c, a, history, history.len() - 1));
}

pub proof fn lemma_push(c: Consts, a: Scope, history: Seq<Commit>, r: Commit)
    requires
        history_is_valid(c, a, history),
        valid(c, a, fold(c, a, history), r),
    ensures
        history_is_valid(c, a, history.push(r)),
        fold(c, a, history.push(r)) == fold_commit(c, a, fold(c, a, history), history.len(), r),
{
    let longer = history.push(r);
    assert(longer.drop_last() =~= history);
    assert forall|i: int| 0 <= i < longer.len() implies #[trigger] valid_at(c, a, longer, i) by {
        if i < history.len() {
            assert(longer.take(i) =~= history.take(i));
            assert(valid_at(c, a, history, i));
        } else {
            assert(longer.take(i) =~= history);
        }
    }
}

/// Commit times and control positions grow along a history, and the state knows the last of each.
pub proof fn lemma_times(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        fold(c, a, history).last_at == (if history.len() == 0 { 0int } else { history.last().at }),
        fold(c, a, history).control_position == (if history.len() == 0 { 0nat } else { history.last().control_position }),
        commit_time_never_goes_back(history),
        control_position_never_goes_back(history),
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_times(c, a, shorter);
        assert forall|i: int, j: int| #![auto] 0 <= i <= j < history.len() implies history[i].at <= history[j].at && history[i].control_position <= history[j].control_position by {
            assert(i < history.len() - 1 ==> history[i] == shorter[i]);
            assert(j < history.len() - 1 ==> history[j] == shorter[j]);
            if i < history.len() - 1 && j == history.len() - 1 {
                assert(shorter.last() == shorter[shorter.len() - 1]);
                assert(shorter[i].at <= shorter[shorter.len() - 1].at);
                assert(shorter[i].control_position <= shorter[shorter.len() - 1].control_position);
            }
        }
        assert(commit_time_never_goes_back(history));
        assert(control_position_never_goes_back(history));
    }
}

/// Commit time never goes back along an actor's history. New in this proof.
pub open spec fn commit_time_never_goes_back(history: Seq<Commit>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < history.len() ==> #[trigger] history[i].at <= #[trigger] history[j].at
}

/// M-5's first half: the control position never goes back along an actor's history.
pub open spec fn control_position_never_goes_back(history: Seq<Commit>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < history.len() ==> #[trigger] history[i].control_position <= #[trigger] history[j].control_position
}

/// The timer a commit ends: its Fire or its Cancel.
pub open spec fn timer_ended(op: Op) -> Option<WorkId> {
    match op {
        Op::Fire { timer, .. } => Some(timer),
        Op::Client(ClientMove::Cancel { timer }) => Some(timer),
        _ => None,
    }
}

/// What the state's live timers say about the history.
pub proof fn lemma_live(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        forall|t: WorkId| #[trigger] fold(c, a, history).live.contains_key(t) ==> {
            &&& t.actor == a
            &&& t.position < history.len()
            &&& timer_made(history[t.position as int].op) == Some(fold(c, a, history).live[t])
        },
        forall|i: int| 0 <= i < history.len() && (#[trigger] timer_ended(history[i].op)) is Some ==> {
            let t = timer_ended(history[i].op)->0;
            t.position < i && !fold(c, a, history).live.contains_key(t)
        },
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_live(c, a, shorter);
        let s = fold(c, a, shorter);
        let r = history.last();
        assert forall|t: WorkId| #[trigger] fold(c, a, history).live.contains_key(t) implies {
            &&& t.actor == a
            &&& t.position < history.len()
            &&& timer_made(history[t.position as int].op) == Some(fold(c, a, history).live[t])
        } by {
            if s.live.contains_key(t) && t != work_id(a, shorter.len()) {
                assert(history[t.position as int] == shorter[t.position as int]);
            }
        }
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] timer_ended(history[i].op)) is Some implies {
            let t = timer_ended(history[i].op)->0;
            t.position < i && !fold(c, a, history).live.contains_key(t)
        } by {
            if i < shorter.len() {
                assert(history[i] == shorter[i]);
            }
        }
    }
}

/// Every commit but a fire is checked against the index, and a fire's key cannot be there, since
/// its timer is live. So a valid commit's key is never unexpired where it lands.
pub proof fn lemma_key_is_new(c: Consts, a: Scope, history: Seq<Commit>, r: Commit)
    requires
        history_is_valid(c, a, history),
        valid(c, a, fold(c, a, history), r),
        seen_entries_name_commits(c, a, history),
    ensures
        !unexpired(c, fold(c, a, history), r.key, r.at),
{
    if r.op is Fire && fold(c, a, history).seen.contains_key(r.key) {
        lemma_live(c, a, history);
        let position = fold(c, a, history).seen[r.key].position as int;
        assert(valid_at(c, a, history, position));
        assert(timer_ended(history[position].op) == Some(r.op->timer));
    }
}

/// An index entry names a commit of the history, with its time, fingerprint and decision.
pub open spec fn seen_entries_name_commits(c: Consts, a: Scope, history: Seq<Commit>) -> bool {
    forall|k: Key| #[trigger] fold(c, a, history).seen.contains_key(k) ==> {
        let e = fold(c, a, history).seen[k];
        &&& e.position < history.len()
        &&& history[e.position as int].key == k
        &&& history[e.position as int].at == e.at
        &&& history[e.position as int].fingerprint == e.fingerprint
        &&& decision_of(history[e.position as int].op) == e.decision
    }
}

/// The index against the history: every entry names a commit, and every commit's key is there,
/// no older than that commit.
pub proof fn lemma_seen(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        seen_entries_name_commits(c, a, history),
        forall|i: int| 0 <= i < history.len() ==> {
            &&& fold(c, a, history).seen.contains_key(#[trigger] history[i].key)
            &&& history[i].at <= fold(c, a, history).seen[history[i].key].at
        },
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_seen(c, a, shorter);
        lemma_times(c, a, shorter);
        let s = fold(c, a, shorter);
        let r = history.last();
        lemma_key_is_new(c, a, shorter, r);
        assert(fold(c, a, history).seen == s.seen.insert(r.key, SeenEntry { position: shorter.len(), fingerprint: r.fingerprint, at: r.at, decision: decision_of(r.op) }));
        assert forall|k: Key| #[trigger] fold(c, a, history).seen.contains_key(k) implies {
            let e = fold(c, a, history).seen[k];
            &&& e.position < history.len()
            &&& history[e.position as int].key == k
            &&& history[e.position as int].at == e.at
            &&& history[e.position as int].fingerprint == e.fingerprint
            &&& decision_of(history[e.position as int].op) == e.decision
        } by {
            if k != r.key {
                assert(history[s.seen[k].position as int] == shorter[s.seen[k].position as int]);
            }
        }
        assert forall|i: int| 0 <= i < history.len() implies {
            &&& fold(c, a, history).seen.contains_key(#[trigger] history[i].key)
            &&& history[i].at <= fold(c, a, history).seen[history[i].key].at
        } by {
            if i < shorter.len() {
                assert(history[i] == shorter[i]);
                if shorter.len() > 0 {
                    assert(shorter.last() == shorter[shorter.len() - 1]);
                    assert(shorter[i].at <= shorter[shorter.len() - 1].at);
                }
            }
        }
    }
}

/// SC-3 OneCommitPerMove: two commits of one key are at least the window apart in stored time.
/// With no window, no two commits share a key.
pub open spec fn each_key_commits_once(c: Consts, history: Seq<Commit>) -> bool {
    forall|i: int, j: int| 0 <= i < j < history.len() && #[trigger] history[i].key == #[trigger] history[j].key ==> match c.window {
        Some(window) => history[j].at >= history[i].at + window,
        None => false,
    }
}

pub proof fn lemma_each_key_commits_once(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        each_key_commits_once(c, history),
{
    assert forall|i: int, j: int| 0 <= i < j < history.len() && #[trigger] history[i].key == #[trigger] history[j].key implies match c.window {
        Some(window) => history[j].at >= history[i].at + window,
        None => false,
    } by {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_seen(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
        lemma_key_is_new(c, a, prefix, history[j]);
    }
}

/// SC-4 OneFirePerArming and S-5(a): a fire needs its timer set earlier in this history; it is not
/// early; and no timer ends twice, so none fires twice and none fires after it was cancelled.
pub open spec fn each_timer_fires_at_most_once(a: Scope, history: Seq<Commit>) -> bool {
    &&& forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] timer_ended(history[i].op)) is Some
        ==> timer_ended(history[i].op) != #[trigger] timer_ended(history[j].op)
    &&& forall|j: int| 0 <= j < history.len() && (#[trigger] history[j].op) is Fire ==> {
        let timer = history[j].op->timer;
        &&& timer.actor == a
        &&& timer.position < j
        &&& timer_made(history[timer.position as int].op) is Some
        &&& (history[j].op->outcome is GaveUp || history[j].at >= timer_made(history[timer.position as int].op)->0.due)
    }
}

pub proof fn lemma_each_timer_fires_at_most_once(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        each_timer_fires_at_most_once(a, history),
{
    assert forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] timer_ended(history[i].op)) is Some implies timer_ended(history[i].op)
        != #[trigger] timer_ended(history[j].op) by {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_live(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
    }
    assert forall|j: int| 0 <= j < history.len() && (#[trigger] history[j].op) is Fire implies {
        let timer = history[j].op->timer;
        &&& timer.actor == a
        &&& timer.position < j
        &&& timer_made(history[timer.position as int].op) is Some
        &&& (history[j].op->outcome is GaveUp || history[j].at >= timer_made(history[timer.position as int].op)->0.due)
    } by {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_live(c, a, prefix);
        assert(valid_at(c, a, history, j));
        let timer = history[j].op->timer;
        assert(prefix[timer.position as int] == history[timer.position as int]);
    }
}

/// The messages a state holds against the history.
pub proof fn lemma_out(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        forall|id: WorkId| #[trigger] fold(c, a, history).out.contains_key(id) ==> {
            &&& id.actor == a
            &&& id.position < history.len()
            &&& stored_message(a, id.position, history[id.position as int]) == Some(fold(c, a, history).out[id].message)
            &&& fold(c, a, history).out[id].message.id == id
        },
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Outcome ==> {
            let id = history[i].op->message.id;
            &&& id.position < i
            &&& fold(c, a, history).out.contains_key(id)
            &&& fold(c, a, history).out[id].ended is Some
        },
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_out(c, a, shorter);
        let s = fold(c, a, shorter);
        let r = history.last();
        assert forall|id: WorkId| #[trigger] fold(c, a, history).out.contains_key(id) implies {
            &&& id.actor == a
            &&& id.position < history.len()
            &&& stored_message(a, id.position, history[id.position as int]) == Some(fold(c, a, history).out[id].message)
            &&& fold(c, a, history).out[id].message.id == id
        } by {
            if s.out.contains_key(id) && id != work_id(a, shorter.len()) {
                assert(history[id.position as int] == shorter[id.position as int]);
            }
        }
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Outcome implies {
            let id = history[i].op->message.id;
            &&& id.position < i
            &&& fold(c, a, history).out.contains_key(id)
            &&& fold(c, a, history).out[id].ended is Some
        } by {
            if i < shorter.len() {
                assert(history[i] == shorter[i]);
            }
        }
    }
}

/// M-3's last clause: each message has at most one outcome in its sender's history, whatever the
/// window, since an outcome needs its message pending.
pub open spec fn each_message_has_at_most_one_outcome(history: Seq<Commit>) -> bool {
    forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] history[i].op) is Outcome && (#[trigger] history[j].op) is Outcome
        ==> history[i].op->message.id != history[j].op->message.id
}

pub proof fn lemma_each_message_has_at_most_one_outcome(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        each_message_has_at_most_one_outcome(history),
{
    assert forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] history[i].op) is Outcome && (#[trigger] history[j].op) is Outcome implies history[i].op->message.id
        != history[j].op->message.id by {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_out(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
    }
}

/// A commit gives back a claim.
pub open spec fn gives_up(op: Op, claim: ClaimId) -> bool {
    match op {
        Op::Client(ClientMove::GiveUp { claim: given, what }) => given == claim,
        _ => false,
    }
}

/// The sets of claims a state holds against the history.
pub proof fn lemma_claim_sets(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].carries) is Some ==> fold(c, a, history).carried.contains(history[i].carries->0),
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Abandon ==> fold(c, a, history).abandoned.contains(history[i].op->Abandon_claim),
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Ask ==> history[i].op->Ask_claim.attempt <= fold(c, a, history).attempts,
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Ask ==> fold(c, a, history).asking.contains_key(history[i].op->Ask_claim),
        forall|claim: ClaimId| #[trigger] fold(c, a, history).abandoned.contains(claim) ==> exists|p: int| 0 <= p < history.len() && #[trigger] history[p].op == (Op::Abandon { claim }),
        forall|claim: ClaimId| #[trigger] fold(c, a, history).carried.contains(claim) ==> exists|p: int| 0 <= p < history.len() && #[trigger] history[p].carries == Some(claim),
        forall|claim: ClaimId| #[trigger] fold(c, a, history).asking.contains_key(claim) ==> exists|p: int| 0 <= p < history.len() && (#[trigger] history[p].op) is Ask && history[p].op->Ask_claim == claim,
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_claim_sets(c, a, shorter);
        let s = fold(c, a, shorter);
        let r = history.last();
        let n = shorter.len() as int;
        assert(history[n] == r);
        assert(forall|i: int| 0 <= i < n ==> history[i] == #[trigger] shorter[i]);
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].carries) is Some implies fold(c, a, history).carried.contains(history[i].carries->0) by {
            if i < n {
                assert(shorter[i] == history[i]);
            }
        }
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Abandon implies fold(c, a, history).abandoned.contains(history[i].op->Abandon_claim) by {
            if i < n {
                assert(shorter[i] == history[i]);
            }
        }
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Ask implies history[i].op->Ask_claim.attempt <= fold(c, a, history).attempts
            && fold(c, a, history).asking.contains_key(history[i].op->Ask_claim) by {
            if i < n {
                assert(shorter[i] == history[i]);
            }
        }
        assert forall|claim: ClaimId| #[trigger] fold(c, a, history).abandoned.contains(claim) implies exists|p: int| 0 <= p < history.len() && #[trigger] history[p].op == (Op::Abandon { claim }) by {
            if !s.abandoned.contains(claim) {
                assert(history[n].op == (Op::Abandon { claim }));
            } else {
                let p = choose|p: int| 0 <= p < shorter.len() && #[trigger] shorter[p].op == (Op::Abandon { claim });
                assert(history[p] == shorter[p]);
            }
        }
        assert forall|claim: ClaimId| #[trigger] fold(c, a, history).carried.contains(claim) implies exists|p: int| 0 <= p < history.len() && #[trigger] history[p].carries == Some(claim) by {
            if !s.carried.contains(claim) {
                assert(history[n].carries == Some(claim));
            } else {
                let p = choose|p: int| 0 <= p < shorter.len() && #[trigger] shorter[p].carries == Some(claim);
                assert(history[p] == shorter[p]);
            }
        }
        assert forall|claim: ClaimId| #[trigger] fold(c, a, history).asking.contains_key(claim) implies exists|p: int| 0 <= p < history.len() && (#[trigger] history[p].op) is Ask && history[p].op->Ask_claim == claim by {
            if !s.asking.contains_key(claim) {
                assert(history[n].op is Ask && history[n].op->Ask_claim == claim);
            } else {
                let p = choose|p: int| 0 <= p < shorter.len() && (#[trigger] shorter[p].op) is Ask && shorter[p].op->Ask_claim == claim;
                assert(history[p] == shorter[p]);
            }
        }
    }
}

/// A slot stays held by a claim until that claim's own release or give-back.
pub proof fn lemma_claim_stays_held(c: Consts, a: Scope, history: Seq<Commit>, claim: ClaimId, p: int)
    requires
        history_is_valid(c, a, history),
        0 <= p < history.len(),
        history[p].op == (Op::Claim { claim }),
        forall|i: int| 0 <= i < history.len() ==> #[trigger] history[i].op != (Op::Release { claim }),
        forall|i: int| 0 <= i < history.len() ==> !applies_give_back(#[trigger] history[i].op, claim),
    ensures
        fold(c, a, history).holds.contains_key(claim.slot),
        fold(c, a, history).holds[claim.slot].claim == claim,
    decreases history.len(),
{
    let shorter = history.drop_last();
    lemma_last(c, a, history);
    if p < shorter.len() {
        assert(forall|i: int| 0 <= i < shorter.len() ==> shorter[i] == #[trigger] history[i]);
        assert(shorter[p] == history[p]);
        assert forall|i: int| 0 <= i < shorter.len() implies #[trigger] shorter[i].op != (Op::Release { claim }) by {
            assert(shorter[i] == history[i]);
        }
        assert forall|i: int| 0 <= i < shorter.len() implies !applies_give_back(#[trigger] shorter[i].op, claim) by {
            assert(shorter[i] == history[i]);
        }
        lemma_claim_stays_held(c, a, shorter, claim, p);
        assert(history[shorter.len() as int] == history.last());
    }
}

/// An Apply of a message that gives this claim back.
pub open spec fn applies_give_back(op: Op, claim: ClaimId) -> bool {
    match op {
        Op::Apply(m) => m.body == (MessageBody::GiveUp { claim }),
        _ => false,
    }
}

/// E-3: no record has two calls in flight.
pub open spec fn one_call_in_flight_per_record(s: ActorState) -> bool {
    forall|one: WorkId, other: WorkId|
        #[trigger] s.calls.contains_key(one) && #[trigger] s.calls.contains_key(other) && one != other && s.calls[one].record == s.calls[other].record
            ==> !(in_flight(s.calls[one]) && in_flight(s.calls[other]))
}

/// The calls a state holds against the history.
pub proof fn lemma_calls(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        forall|q: WorkId| #[trigger] fold(c, a, history).calls.contains_key(q) ==> {
            let e = fold(c, a, history).calls[q];
            &&& q.actor == a
            &&& q.position < history.len()
            &&& history[q.position as int].op == Op::Client(ClientMove::Call { dest: e.dest, record: e.record })
            &&& ((c.at_most_once)(e.dest) ==> e.tries <= 1 && (e.state is Idle ==> e.tries == 0))
            &&& (e.queried >= 1 ==> exists|p: int| 0 <= p < history.len() && #[trigger] history[p].op == (Op::Queried { call: q, attempt: e.queried }))
        },
        one_call_in_flight_per_record(fold(c, a, history)),
        forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Begin ==> {
            let q = history[i].op->Begin_call;
            &&& fold(c, a, history).calls.contains_key(q)
            &&& fold(c, a, history).calls[q].tries >= history[i].op->Begin_attempt
            &&& history[i].op->Begin_attempt >= 1
        },
    decreases history.len(),
{
    if history.len() > 0 {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        lemma_calls(c, a, shorter);
        let s = fold(c, a, shorter);
        let r = history.last();
        let n = shorter.len() as int;
        assert(history[n] == r);
        assert(forall|i: int| 0 <= i < n ==> history[i] == #[trigger] shorter[i]);
        let s2 = fold(c, a, history);
        assert forall|q: WorkId| #[trigger] s2.calls.contains_key(q) implies {
            let e = s2.calls[q];
            &&& q.actor == a
            &&& q.position < history.len()
            &&& history[q.position as int].op == Op::Client(ClientMove::Call { dest: e.dest, record: e.record })
            &&& ((c.at_most_once)(e.dest) ==> e.tries <= 1 && (e.state is Idle ==> e.tries == 0))
            &&& (e.queried >= 1 ==> exists|p: int| 0 <= p < history.len() && #[trigger] history[p].op == (Op::Queried { call: q, attempt: e.queried }))
        } by {
            let e = s2.calls[q];
            if q == work_id(a, n as nat) && r.op is Client {
            } else {
                assert(s.calls.contains_key(q));
                assert(history[q.position as int] == shorter[q.position as int]);
                let old = s.calls[q];
                if e.queried >= 1 {
                    if r.op == (Op::Queried { call: q, attempt: e.queried }) {
                        assert(history[n].op == (Op::Queried { call: q, attempt: e.queried }));
                    } else {
                        assert(old.queried == e.queried);
                        let p = choose|p: int| 0 <= p < shorter.len() && #[trigger] shorter[p].op == (Op::Queried { call: q, attempt: e.queried });
                        assert(history[p] == shorter[p]);
                    }
                }
            }
        }
        assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Begin implies {
            let q = history[i].op->Begin_call;
            &&& s2.calls.contains_key(q)
            &&& s2.calls[q].tries >= history[i].op->Begin_attempt
            &&& history[i].op->Begin_attempt >= 1
        } by {
            if i < n {
                assert(history[i] == shorter[i]);
            }
        }
    }
}

// =====================================================================================
// What each item that leaves rests on, and what each commit was decided from.
// =====================================================================================

/// SC-5(b), S-1(c), S-2(a), (b), (f): what an answer to a client says of the history before it.
pub open spec fn answer_is_true(c: Consts, a: Scope, prefix: Seq<Commit>, answer: Answer) -> bool {
    match answer {
        Answer::Receipt { key, fingerprint, position } => {
            &&& position < prefix.len()
            &&& prefix[position as int].key == Key::Client(key)
            &&& prefix[position as int].fingerprint == Some(fingerprint)
        },
        Answer::Different { key, fingerprint, position } => {
            &&& position < prefix.len()
            &&& prefix[position as int].key == Key::Client(key)
            &&& prefix[position as int].fingerprint != Some(fingerprint)
        },
        Answer::Refused { key, fingerprint, time, control_position } => {
            &&& !unexpired(c, fold(c, a, prefix), Key::Client(key), time)
            &&& !client_rule(c, a, fold(c, a, prefix), fingerprint.mv, control_position)
        },
        Answer::HeldBy { claim, fingerprint, other, time, taken_from, taken_after } => {
            &&& claim.actor == a
            &&& !unexpired(c, fold(c, a, prefix), Key::Client(claim.key), time)
            &&& fold(c, a, prefix).asking.contains_key(claim)
            &&& fold(c, a, prefix).asking[claim] == fingerprint
        },
    }
}

/// What an item says of the history of the actor it leaves from, up to `after`. An item leaves
/// only once that history is durable, so what it says stays true.
pub open spec fn justified(c: Consts, a: Scope, prefix: Seq<Commit>, item: Item) -> bool {
    let s = fold(c, a, prefix);
    match item {
        Item::Answer(answer) => answer_is_true(c, a, prefix, answer),
        Item::Message(m) => {
            &&& m.id.actor == a
            &&& m.id.position < prefix.len()
            &&& stored_message(a, m.id.position, prefix[m.id.position as int]) == Some(m)
        },
        Item::Reply { message, applied, position } => {
            &&& position < prefix.len()
            &&& prefix[position as int].op == (if applied { Op::Apply(message) } else { Op::Reject(message) })
        },
        Item::ClaimRequest(claim) => prefix.len() > 0 && prefix.last().op is Ask && prefix.last().op->Ask_claim == claim,
        Item::ClaimAnswer { claim, result } => {
            &&& claim.holder == a
            &&& claim.actor.tenant == a.tenant
            &&& match result {
                ClaimResult::Granted { position } => position < prefix.len() && prefix[position as int].op == (Op::Claim { claim }),
                ClaimResult::Taken { other } => {
                    &&& s.holds.contains_key(claim.slot)
                    &&& s.holds[claim.slot].claim.actor == other
                    &&& (other == claim.actor ==> s.holds[claim.slot].bound)
                },
                ClaimResult::Released => true,
            }
        },
        Item::Check(claim) => {
            &&& claim.holder == a
            &&& claim.actor.tenant == a.tenant
            &&& s.holds.contains_key(claim.slot)
            &&& s.holds[claim.slot] == (Hold { claim, bound: false })
        },
        Item::CheckAnswer { claim, bound } => {
            &&& claim.actor == a
            &&& claim.holder.tenant == a.tenant
            &&& (if bound { s.carried.contains(claim) } else { s.abandoned.contains(claim) })
        },
        Item::CallRequest { dest, call, attempt } => {
            &&& prefix.len() > 0
            &&& prefix.last().op == (Op::Begin { call, attempt })
            &&& call.actor == a
            &&& s.calls.contains_key(call)
            &&& s.calls[call].dest == dest
        },
        Item::StatusRequest { dest, call, attempt } => {
            &&& call.actor == a
            &&& s.calls.contains_key(call)
            &&& s.calls[call].dest == dest
            &&& s.calls[call].tries == attempt
        },
    }
}

/// The wire item a commit was decided from.
pub open spec fn item_read(r: Commit) -> Option<Item> {
    match r.cause {
        Cause::Wire(sent) => Some(sent.item),
        _ => None,
    }
}

/// A status query a commit rests on: its own request read back, or the answer to it.
pub open spec fn status_request_read(r: Commit) -> Option<Sent> {
    match r.cause {
        Cause::Wire(sent) => Some(sent),
        Cause::Egress(EgressAnswer::Status { request, done }) => Some(request),
        _ => None,
    }
}

/// How each commit that rests on another actor's word names the item it read.
pub open spec fn op_matches_cause(r: Commit) -> bool {
    match r.op {
        Op::Client(_) => match r.carries {
            Some(claim) => match item_read(r) {
                Some(Item::ClaimAnswer { claim: answered, result: ClaimResult::Granted { position } }) => answered == claim,
                _ => false,
            },
            None => item_read(r) is None,
        },
        Op::Apply(m) => item_read(r) == Some(Item::Message(m)),
        Op::Reject(m) => item_read(r) == Some(Item::Message(m)),
        Op::Outcome { message, result } => match result {
            MessageResult::Unknown => item_read(r) is None,
            _ => match item_read(r) {
                Some(Item::Reply { message: replied, applied, position }) => replied == message && applied == (result is Applied),
                _ => false,
            },
        },
        Op::Claim { claim } => item_read(r) == Some(Item::ClaimRequest(claim)),
        Op::Bind { claim } => item_read(r) == Some(Item::CheckAnswer { claim, bound: true }),
        Op::Release { claim } => item_read(r) == Some(Item::CheckAnswer { claim, bound: false }),
        Op::Abandon { claim } => item_read(r) == Some(Item::Check(claim)),
        Op::End { call, attempt, result } => item_read(r) is None && (result is Answer ==> match r.cause {
            Cause::Egress(EgressAnswer::Call { request, result: answered }) => {
                &&& answered is Answer
                &&& request.item is CallRequest
                &&& request.item->CallRequest_call == call
            },
            _ => false,
        }),
        Op::Settle { call } => match r.cause {
            Cause::Egress(EgressAnswer::Status { request, done }) => {
                &&& done
                &&& request.item is StatusRequest
                &&& request.item->StatusRequest_call == call
            },
            _ => false,
        },
        Op::Queried { call, attempt } => match status_request_read(r) {
            Some(request) => {
                &&& request.item is StatusRequest
                &&& request.item->StatusRequest_call == call
                &&& request.item->StatusRequest_attempt == attempt
            },
            None => false,
        },
        _ => item_read(r) is None,
    }
}

pub open spec fn history_after(history: Seq<Commit>, commit: Option<Commit>) -> Seq<Commit> {
    match commit {
        Some(r) => history.push(r),
        None => history,
    }
}

/// What the proof asks of the machine, for one input at the end of a valid history: the commit is
/// valid there and says what it read, and the item is true of the history with the commit in it.
pub open spec fn decision_is_sound(c: Consts, a: Scope, history: Seq<Commit>, input: Input, moment: Moment) -> bool {
    let s = fold(c, a, history);
    match decide(c, a, s, history.len(), input, moment) {
        Decision::Refused => true,
        Decision::Effects { commit, leaving } => {
            &&& match commit {
                Some(r) => {
                    &&& valid(c, a, s, r)
                    &&& r.at == g_commit_time(s, moment.now)
                    &&& r.put_at == moment.true_time
                    &&& r.control_position == moment.control_position
                    &&& r.cause == cause_of(input)
                    &&& op_matches_cause(r)
                },
                None => true,
            }
            &&& match leaving {
                Some(item) => justified(c, a, history_after(history, commit), item),
                None => true,
            }
        },
    }
}

/// What every case of the machine's soundness starts from.
pub proof fn lemma_history_facts(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        seen_entries_name_commits(c, a, history),
        forall|id: WorkId| #[trigger] fold(c, a, history).out.contains_key(id) ==> {
            &&& id.actor == a
            &&& id.position < history.len()
            &&& stored_message(a, id.position, history[id.position as int]) == Some(fold(c, a, history).out[id].message)
            &&& fold(c, a, history).out[id].message.id == id
        },
        forall|q: WorkId| #[trigger] fold(c, a, history).calls.contains_key(q) ==> q.actor == a,
{
    lemma_seen(c, a, history);
    lemma_out(c, a, history);
    lemma_calls(c, a, history);
}

/// A commit goes on the end of the history, and the facts carry over.
pub proof fn lemma_commit_on_the_end(c: Consts, a: Scope, history: Seq<Commit>, r: Commit)
    requires
        history_is_valid(c, a, history),
        valid(c, a, fold(c, a, history), r),
    ensures
        fold(c, a, history.push(r)) == fold_commit(c, a, fold(c, a, history), history.len(), r),
        history.push(r)[history.len() as int] == r,
        history.push(r).last() == r,
        forall|i: int| 0 <= i < history.len() ==> #[trigger] history.push(r)[i] == history[i],
{
    lemma_push(c, a, history, r);
    assert(forall|i: int| 0 <= i < history.len() ==> #[trigger] history.push(r)[i] == history[i]);
}

/// Soundness when the input is a request or the kernel's own work.
pub proof fn lemma_decide_on_request_or_work(c: Consts, a: Scope, history: Seq<Commit>, input: Input, moment: Moment)
    requires
        history_is_valid(c, a, history),
        !(input is Arrived) && !(input is EgressAnswered),
    ensures
        decision_is_sound(c, a, history, input, moment),
{
    lemma_history_facts(c, a, history);
    if let Decision::Effects { commit: Some(r), leaving } = decide(c, a, fold(c, a, history), history.len(), input, moment) {
        lemma_commit_on_the_end(c, a, history, r);
    }
}

/// Soundness when the input is an item that arrived.
pub proof fn lemma_decide_on_arrival(c: Consts, a: Scope, history: Seq<Commit>, input: Input, moment: Moment)
    requires
        history_is_valid(c, a, history),
        input is Arrived,
    ensures
        decision_is_sound(c, a, history, input, moment),
{
    let s = fold(c, a, history);
    lemma_history_facts(c, a, history);
    lemma_claim_sets(c, a, history);
    if let Decision::Effects { commit: Some(r), leaving } = decide(c, a, s, history.len(), input, moment) {
        lemma_commit_on_the_end(c, a, history, r);
    }
    if let Input::Arrived(Sent { from, after, item: Item::ClaimRequest(claim) }) = input {
        if s.seen.contains_key(Key::Claim(claim)) {
            assert(valid_at(c, a, history, s.seen[Key::Claim(claim)].position as int));
        }
    }
}

/// Soundness when the input is a destination's answer.
pub proof fn lemma_decide_on_egress_answer(c: Consts, a: Scope, history: Seq<Commit>, input: Input, moment: Moment)
    requires
        history_is_valid(c, a, history),
        input is EgressAnswered,
    ensures
        decision_is_sound(c, a, history, input, moment),
{
    lemma_history_facts(c, a, history);
    if let Decision::Effects { commit: Some(r), leaving } = decide(c, a, fold(c, a, history), history.len(), input, moment) {
        lemma_commit_on_the_end(c, a, history, r);
    }
}

/// The machine's soundness.
pub proof fn lemma_decide(c: Consts, a: Scope, history: Seq<Commit>, input: Input, moment: Moment)
    requires
        history_is_valid(c, a, history),
    ensures
        decision_is_sound(c, a, history, input, moment),
{
    match input {
        Input::Arrived(_) => lemma_decide_on_arrival(c, a, history, input, moment),
        Input::EgressAnswered(_) => lemma_decide_on_egress_answer(c, a, history, input, moment),
        _ => lemma_decide_on_request_or_work(c, a, history, input, moment),
    }
}

// =====================================================================================
// The invariant over the host. Everything across actors rests on two simple things: what left is true
// of a durable prefix, and a durable prefix does not change.
// =====================================================================================

/// The wire item or egress answer a commit read was really sent.
pub open spec fn cause_is_in(s: State, cause: Cause) -> bool {
    match cause {
        Cause::Nothing => true,
        Cause::Wire(sent) => s.wire.contains(sent),
        Cause::Egress(answer) => s.egress.contains(answer),
    }
}

/// The message a commit decides.
pub open spec fn decided_message(op: Op) -> Option<Message> {
    match op {
        Op::Apply(m) => Some(m),
        Op::Reject(m) => Some(m),
        _ => None,
    }
}

/// The clock assumption, per commit. M-1 with a window, S-5(b) and the unknown ending read it.
pub open spec fn clock_facts(c: Consts, s: State, r: Commit) -> bool {
    c.clocks_within_skew ==> {
        &&& r.at <= r.put_at + c.skew
        &&& r.put_at - c.skew <= r.at
        &&& r.put_at <= s.true_time
        &&& (decided_message(r.op) is Some ==> decided_message(r.op)->0.at <= r.put_at + c.skew)
    }
}

pub open spec fn commit_ok(c: Consts, s: State, r: Commit) -> bool {
    cause_is_in(s, r.cause) && op_matches_cause(r) && clock_facts(c, s, r)
}

/// A HeldBy answer read an answer on the wire, sent to this very attempt.
pub open spec fn read_a_real_answer(s: State, item: Item) -> bool {
    match item {
        Item::Answer(Answer::HeldBy { claim, fingerprint, other, time, taken_from, taken_after }) =>
            s.wire.contains(Sent { from: taken_from, after: taken_after, item: Item::ClaimAnswer { claim, result: ClaimResult::Taken { other } } }),
        _ => true,
    }
}

pub open spec fn waiting_ok(c: Consts, s: State, a: Scope, work: Work, sent: Sent) -> bool {
    &&& sent.from == a
    &&& sent.after <= work.history.len()
    &&& justified(c, a, work.history.take(sent.after as int), sent.item)
    &&& read_a_real_answer(s, sent.item)
}

/// SC-6 (S-LOG-10), for one holder's area: what is compacted is behind its own snapshot and in the copy, the copy
/// is a prefix of its log, and the snapshot is the state of the prefix it names.
pub open spec fn compaction_keeps_facts(c: Consts, a: Scope, work: Work) -> bool {
    &&& work.base <= work.snapshot_at <= work.history.len()
    &&& work.base <= work.copy.len() <= work.history.len()
    &&& work.copy == work.history.take(work.copy.len() as int)
    &&& work.snapshot == fold(c, a, work.history.take(work.snapshot_at as int))
}

pub open spec fn work_ok(c: Consts, s: State, a: Scope, work: Work) -> bool {
    &&& work.durable <= work.history.len()
    &&& compaction_keeps_facts(c, a, work)
    &&& history_is_valid(c, a, work.history)
    &&& forall|i: int| 0 <= i < work.history.len() ==> #[trigger] commit_ok(c, s, work.history[i])
    &&& forall|sent: Sent| #[trigger] work.waiting.contains(sent) ==> waiting_ok(c, s, a, work, sent)
}

/// Every holder's work is right, a replaced holder's too, since a later restore can read it.
pub open spec fn actor_ok(c: Consts, s: State, a: Scope) -> bool {
    &&& s.actors[a].work.contains_key(s.actors[a].owner) && work_ok(c, s, a, current(s, a))
    &&& forall|g: nat| #[trigger] s.actors[a].work.contains_key(g) ==> work_ok(c, s, a, s.actors[a].work[g])
}

/// SC-5(b) on the wire: what left is true of a durable prefix of its sender's history.
pub open spec fn sent_ok(c: Consts, s: State, sent: Sent) -> bool {
    &&& c.scopes.contains(sent.from)
    &&& sent.after <= durable_of(s, sent.from)
    &&& justified(c, sent.from, history_of(s, sent.from).take(sent.after as int), sent.item)
    &&& read_a_real_answer(s, sent.item)
}

pub open spec fn authorized(s: State, answer: EgressAnswer) -> bool {
    match answer {
        EgressAnswer::Call { request, result } => s.wire.contains(request) && request.item is CallRequest
            && (result is Answer ==> s.performed.contains((request.item->CallRequest_dest, request.item->CallRequest_call))),
        EgressAnswer::Status { request, done } => s.wire.contains(request) && request.item is StatusRequest
            && (done ==> s.performed.contains((request.item->StatusRequest_dest, request.item->StatusRequest_call))),
    }
}

/// The attempt a call request is for.
pub open spec fn attempt_of(item: Item) -> Option<(WorkId, nat)> {
    match item {
        Item::CallRequest { dest, call, attempt } => Some((call, attempt)),
        _ => None,
    }
}

/// E-4: each attempt leaves at most once.
pub open spec fn each_attempt_leaves_at_most_once(s: State) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.attempts_sent.len() ==> attempt_of(#[trigger] s.attempts_sent[i].item) != attempt_of(#[trigger] s.attempts_sent[j].item)
}

/// E-4's ledger: every send of an attempt, none twice, and none still waiting to go.
pub open spec fn attempts_ok(c: Consts, s: State) -> bool {
    &&& forall|i: int| 0 <= i < s.attempts_sent.len() ==> s.wire.contains(#[trigger] s.attempts_sent[i]) && attempt_of(s.attempts_sent[i].item) is Some
    &&& each_attempt_leaves_at_most_once(s)
    &&& forall|a: Scope, sent: Sent, i: int|
        c.scopes.contains(a) && #[trigger] current(s, a).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s.attempts_sent.len()
            ==> attempt_of(#[trigger] s.attempts_sent[i].item) != attempt_of(sent.item)
}

pub open spec fn inv(c: Consts, s: State) -> bool {
    &&& s.actors.dom() == c.scopes
    &&& forall|a: Scope| #[trigger] c.scopes.contains(a) ==> actor_ok(c, s, a)
    &&& forall|sent: Sent| #[trigger] s.wire.contains(sent) ==> sent_ok(c, s, sent)
    &&& forall|answer: EgressAnswer| #[trigger] s.egress.contains(answer) ==> authorized(s, answer)
    &&& attempts_ok(c, s)
}

pub proof fn theorem_init(c: Consts, s: State)
    requires
        init(c, s),
    ensures
        inv(c, s),
{
    assert forall|a: Scope| #[trigger] c.scopes.contains(a) implies actor_ok(c, s, a) by {
        assert(s.actors[a] == start_actor(c));
        let first = start_actor(c).work[0nat];
        assert(first.history =~= Seq::<Commit>::empty());
        assert(first.history.take(0) =~= first.history);
    }
}

/// What only grows.
pub open spec fn only_grows(s: State, s2: State) -> bool {
    s.wire.subset_of(s2.wire) && s.egress.subset_of(s2.egress) && s.performed.subset_of(s2.performed) && s.true_time <= s2.true_time
}

/// SC-5(a) at one actor: what is durable stays, at the same positions.
pub open spec fn durable_part_is_kept(s: State, s2: State, a: Scope) -> bool {
    &&& durable_of(s, a) <= durable_of(s2, a)
    &&& durable_of(s, a) <= history_of(s, a).len()
    &&& durable_of(s, a) <= history_of(s2, a).len()
    &&& history_of(s2, a).take(durable_of(s, a) as int) == history_of(s, a).take(durable_of(s, a) as int)
}

/// SC-5(a): each step's history extends the durable part of the last.
pub open spec fn durable_history_is_kept(c: Consts, s: State, s2: State) -> bool {
    forall|a: Scope| #[trigger] c.scopes.contains(a) ==> durable_part_is_kept(s, s2, a)
}

/// A true item stays true.
pub proof fn lemma_sent_stays_true(c: Consts, s: State, s2: State, sent: Sent)
    requires
        sent_ok(c, s, sent),
        durable_history_is_kept(c, s, s2),
        only_grows(s, s2),
    ensures
        sent_ok(c, s2, sent),
{
    let a = sent.from;
    let d = durable_of(s, a) as int;
    assert(durable_part_is_kept(s, s2, a));
    assert(history_of(s2, a).take(d).take(sent.after as int) =~= history_of(s2, a).take(sent.after as int));
    assert(history_of(s, a).take(d).take(sent.after as int) =~= history_of(s, a).take(sent.after as int));
    lemma_real_answer_stays(s, s2, sent.item);
}

pub proof fn lemma_real_answer_stays(s: State, s2: State, item: Item)
    requires
        read_a_real_answer(s, item),
        only_grows(s, s2),
    ensures
        read_a_real_answer(s2, item),
{
    if let Item::Answer(Answer::HeldBy { claim, fingerprint, other, time, taken_from, taken_after }) = item {
        assert(s2.wire.contains(Sent { from: taken_from, after: taken_after, item: Item::ClaimAnswer { claim, result: ClaimResult::Taken { other } } }));
    }
}

/// A commit's cause was sent, and stays sent.
pub proof fn lemma_commit_stays_ok(c: Consts, s: State, s2: State, r: Commit)
    requires
        commit_ok(c, s, r),
        only_grows(s, s2),
    ensures
        commit_ok(c, s2, r),
{
    match r.cause {
        Cause::Nothing => {},
        Cause::Wire(sent) => assert(s2.wire.contains(sent)),
        Cause::Egress(answer) => assert(s2.egress.contains(answer)),
    }
}

/// Right work stays right as the wire, the egress adapter and time grow.
pub proof fn lemma_work_stays_ok(c: Consts, s: State, s2: State, a: Scope, work: Work)
    requires
        work_ok(c, s, a, work),
        only_grows(s, s2),
    ensures
        work_ok(c, s2, a, work),
{
    assert forall|i: int| 0 <= i < work.history.len() implies #[trigger] commit_ok(c, s2, work.history[i]) by {
        assert(commit_ok(c, s, work.history[i]));
        lemma_commit_stays_ok(c, s, s2, work.history[i]);
    }
    assert forall|sent: Sent| #[trigger] work.waiting.contains(sent) implies waiting_ok(c, s2, a, work, sent) by {
        assert(waiting_ok(c, s, a, work, sent));
        lemma_real_answer_stays(s, s2, sent.item);
    }
}

/// An actor the step did not touch stays right, and keeps its durable part.
pub proof fn lemma_actor_stays_ok(c: Consts, s: State, s2: State, a: Scope)
    requires
        actor_ok(c, s, a),
        s2.actors[a] == s.actors[a],
        only_grows(s, s2),
    ensures
        actor_ok(c, s2, a),
        durable_part_is_kept(s, s2, a),
{
    lemma_work_stays_ok(c, s, s2, a, current(s, a));
    assert forall|g: nat| #[trigger] s2.actors[a].work.contains_key(g) implies work_ok(c, s2, a, s2.actors[a].work[g]) by {
        lemma_work_stays_ok(c, s, s2, a, s.actors[a].work[g]);
    }
}

/// When a step changes one holder's work of an actor, every other holder's work stays right.
pub proof fn lemma_other_work_stays_ok(c: Consts, s: State, s2: State, a: Scope, changed: nat)
    requires
        actor_ok(c, s, a),
        only_grows(s, s2),
        s2.actors[a].work == s.actors[a].work.insert(changed, s2.actors[a].work[changed]),
    ensures
        forall|g: nat| #[trigger] s2.actors[a].work.contains_key(g) && g != changed ==> work_ok(c, s2, a, s2.actors[a].work[g]),
{
    assert forall|g: nat| #[trigger] s2.actors[a].work.contains_key(g) && g != changed implies work_ok(c, s2, a, s2.actors[a].work[g]) by {
        assert(s2.actors[a].work[g] == s.actors[a].work[g]);
        lemma_work_stays_ok(c, s, s2, a, s.actors[a].work[g]);
    }
}

/// Items and egress answers already out stay right when what is durable is kept.
pub proof fn lemma_what_left_stays_right(c: Consts, s: State, s2: State)
    requires
        inv(c, s),
        durable_history_is_kept(c, s, s2),
        only_grows(s, s2),
    ensures
        forall|sent: Sent| #[trigger] s.wire.contains(sent) ==> sent_ok(c, s2, sent),
        forall|answer: EgressAnswer| #[trigger] s.egress.contains(answer) ==> authorized(s2, answer),
{
    assert forall|sent: Sent| #[trigger] s.wire.contains(sent) implies sent_ok(c, s2, sent) by {
        lemma_sent_stays_true(c, s, s2, sent);
    }
    assert forall|answer: EgressAnswer| #[trigger] s.egress.contains(answer) implies authorized(s2, answer) by {
        assert(authorized(s, answer));
        match answer {
            EgressAnswer::Call { request, result } => {
                assert(s2.wire.contains(request));
                if result is Answer {
                    assert(s2.performed.contains((request.item->CallRequest_dest, request.item->CallRequest_call)));
                }
            },
            EgressAnswer::Status { request, done } => {
                assert(s2.wire.contains(request));
                if done {
                    assert(s2.performed.contains((request.item->StatusRequest_dest, request.item->StatusRequest_call)));
                }
            },
        }
    }
}

/// A step that leaves every actor alone keeps the invariant: a destination, and time. New egress answers
/// must be right.
pub proof fn lemma_no_work_changed(c: Consts, s: State, s2: State)
    requires
        inv(c, s),
        s2.actors.dom() == s.actors.dom(),
        forall|a: Scope| #[trigger] c.scopes.contains(a) ==> s2.actors[a] == s.actors[a],
        only_grows(s, s2),
        s2.wire == s.wire,
        s2.attempts_sent == s.attempts_sent,
        forall|answer: EgressAnswer| #[trigger] s2.egress.contains(answer) && !s.egress.contains(answer) ==> authorized(s2, answer),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    assert forall|a: Scope| #[trigger] c.scopes.contains(a) implies actor_ok(c, s2, a) && durable_part_is_kept(s, s2, a) by {
        lemma_actor_stays_ok(c, s, s2, a);
    }
    lemma_what_left_stays_right(c, s, s2);
    assert forall|a: Scope, sent: Sent, i: int|
        c.scopes.contains(a) && #[trigger] current(s2, a).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, a).waiting.contains(sent));
    }
}

/// A step that changes the current work of one actor: all others stay right.
pub proof fn lemma_others_stay_ok(c: Consts, s: State, s2: State, a: Scope)
    requires
        inv(c, s),
        c.scopes.contains(a),
        s2.actors.dom() == c.scopes,
        s2.actors == s.actors.insert(a, s2.actors[a]),
        durable_part_is_kept(s, s2, a),
        only_grows(s, s2),
    ensures
        forall|b: Scope| #[trigger] c.scopes.contains(b) && b != a ==> actor_ok(c, s2, b),
        durable_history_is_kept(c, s, s2),
        forall|sent: Sent| #[trigger] s.wire.contains(sent) ==> sent_ok(c, s2, sent),
        forall|answer: EgressAnswer| #[trigger] s.egress.contains(answer) ==> authorized(s2, answer),
{
    assert forall|b: Scope| #[trigger] c.scopes.contains(b) implies (b != a ==> actor_ok(c, s2, b)) && durable_part_is_kept(s, s2, b) by {
        if b != a {
            lemma_actor_stays_ok(c, s, s2, b);
        }
    }
    lemma_what_left_stays_right(c, s, s2);
}

/// One Begin per attempt in a history.
pub proof fn lemma_one_begin_per_attempt(c: Consts, a: Scope, history: Seq<Commit>, i: int, j: int)
    requires
        history_is_valid(c, a, history),
        0 <= i <= j < history.len(),
        history[i].op is Begin,
        history[j].op == history[i].op,
    ensures
        i == j,
{
    if i < j {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_calls(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
    }
}

/// A new commit's clock facts: its time is `now` or the last commit's, and a decision comes after the
/// message it decides was stored.
pub proof fn lemma_new_commit_is_ok(c: Consts, s: State, a: Scope, history: Seq<Commit>, input: Input, moment: Moment, r: Commit)
    requires
        inv(c, s),
        c.scopes.contains(a),
        input_has_arrived(s, input),
        g_now(c, s, moment),
        history_is_valid(c, a, history),
        forall|i: int| 0 <= i < history.len() ==> #[trigger] commit_ok(c, s, history[i]),
        r.at == g_commit_time(fold(c, a, history), moment.now),
        r.put_at == moment.true_time,
        r.cause == cause_of(input),
        op_matches_cause(r),
    ensures
        commit_ok(c, s, r),
{
    lemma_times(c, a, history);
    if c.clocks_within_skew {
        if history.len() > 0 {
            assert(history.last() == history[history.len() - 1]);
            assert(commit_ok(c, s, history[history.len() - 1]));
        }
        if let Some(m) = decided_message(r.op) {
            let sent = r.cause->Wire_0;
            assert(s.wire.contains(sent));
            assert(sent_ok(c, s, sent));
            assert(actor_ok(c, s, sent.from));
            assert(history_of(s, sent.from).take(sent.after as int)[m.id.position as int] == history_of(s, sent.from)[m.id.position as int]);
            assert(commit_ok(c, s, history_of(s, sent.from)[m.id.position as int]));
        }
    }
}

/// E-4's ledger: a new attempt was not sent before, since a sent one has its Begin in the history.
pub proof fn lemma_new_attempt_was_not_sent(c: Consts, s: State, a: Scope, r: Commit, call: WorkId, attempt: nat, earlier: Sent)
    requires
        inv(c, s),
        c.scopes.contains(a),
        valid(c, a, fold(c, a, history_of(s, a)), r),
        r.op == (Op::Begin { call, attempt }),
        s.wire.contains(earlier),
    ensures
        attempt_of(earlier.item) != Some((call, attempt)),
{
    let history = history_of(s, a);
    assert(actor_ok(c, s, a));
    assert(sent_ok(c, s, earlier));
    lemma_calls(c, a, history);
    if attempt_of(earlier.item) == Some((call, attempt)) {
        let prefix = history.take(earlier.after as int);
        assert(prefix.last() == history[earlier.after - 1]);
    }
}

/// What a handler leaves is right, whichever holder runs it. The machine's soundness (lemma_decide) gives
/// the new commit and item.
pub proof fn lemma_work_after_handler(c: Consts, s: State, s2: State, a: Scope, work: Work, input: Input, moment: Moment, commit: Option<Commit>, leaving: Option<Item>)
    requires
        inv(c, s),
        c.scopes.contains(a),
        work_ok(c, s, a, work),
        input_has_arrived(s, input),
        g_now(c, s, moment),
        decide(c, a, fold(c, a, work.history), work.history.len(), input, moment) == (Decision::Effects { commit, leaving }),
        only_grows(s, s2),
    ensures
        work_ok(c, s2, a, work_after_transaction(a, work, commit, leaving)),
        work.history.take(work.durable as int) =~= work_after_transaction(a, work, commit, leaving).history.take(work.durable as int),
{
    let history = work.history;
    lemma_decide(c, a, history, input, moment);
    let new_work = work_after_transaction(a, work, commit, leaving);
    let history2 = new_work.history;
    assert(history2 == history_after(history, commit));
    assert(history2.take(work.durable as int) =~= history.take(work.durable as int));
    assert(history2.take(work.snapshot_at as int) =~= history.take(work.snapshot_at as int));
    assert(history2.take(work.copy.len() as int) =~= history.take(work.copy.len() as int));
    assert(forall|i: int| 0 <= i < history.len() ==> #[trigger] history2[i] == history[i]);
    if let Some(r) = commit {
        lemma_push(c, a, history, r);
        assert(history2 == history.push(r));
        assert(history2[history.len() as int] == r);
        lemma_new_commit_is_ok(c, s, a, history, input, moment, r);
        lemma_commit_stays_ok(c, s, s2, r);
    }
    assert forall|i: int| 0 <= i < history2.len() implies #[trigger] commit_ok(c, s2, history2[i]) by {
        if i < history.len() {
            assert(commit_ok(c, s, history[i]));
            lemma_commit_stays_ok(c, s, s2, history[i]);
        }
    }
    assert forall|sent: Sent| #[trigger] new_work.waiting.contains(sent) implies waiting_ok(c, s2, a, new_work, sent) by {
        if work.waiting.contains(sent) {
            assert(waiting_ok(c, s, a, work, sent));
            assert(history2.take(sent.after as int) =~= history.take(sent.after as int));
            lemma_real_answer_stays(s, s2, sent.item);
        } else {
            assert(history2.take(history2.len() as int) =~= history2);
            if let Item::Answer(Answer::HeldBy { claim, fingerprint, other, time, taken_from, taken_after }) = sent.item {
                assert(s.wire.contains(Sent { from: taken_from, after: taken_after, item: Item::ClaimAnswer { claim, result: ClaimResult::Taken { other } } }));
            }
        }
    }
}

/// A handler of the current holder keeps the invariant. lemma_work_after_handler gives the new work;
/// "what is durable stays" gives everything already on the wire.
pub proof fn lemma_current_holder_runs(c: Consts, s: State, s2: State, a: Scope, input: Input, moment: Moment, commit: Option<Commit>, leaving: Option<Item>)
    requires
        inv(c, s),
        c.scopes.contains(a),
        input_has_arrived(s, input),
        g_now(c, s, moment),
        decide(c, a, fold(c, a, history_of(s, a)), history_of(s, a).len(), input, moment) == (Decision::Effects { commit, leaving }),
        s2 == (State {
            actors: s.actors.insert(a, ActorOnHost { owner: s.actors[a].owner, work: s.actors[a].work.insert(s.actors[a].owner, work_after_transaction(a, current(s, a), commit, leaving)) }),
            ..s
        }),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    let work = current(s, a);
    assert(actor_ok(c, s, a));
    let new_work = work_after_transaction(a, work, commit, leaving);
    assert(current(s2, a) == new_work);
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(only_grows(s, s2));
    lemma_work_after_handler(c, s, s2, a, work, input, moment, commit, leaving);
    assert(durable_part_is_kept(s, s2, a));
    lemma_others_stay_ok(c, s, s2, a);
    lemma_other_work_stays_ok(c, s, s2, a, s.actors[a].owner);
    assert(actor_ok(c, s2, a));
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        if !current(s, b).waiting.contains(sent) {
            let (call, attempt) = attempt_of(sent.item)->0;
            lemma_new_attempt_was_not_sent(c, s, a, commit->0, call, attempt, s.attempts_sent[i]);
        }
    }
}

/// The current holder's history becomes durable up to a later point.
pub proof fn lemma_make_durable(c: Consts, s: State, s2: State, a: Scope, durable: nat)
    requires
        inv(c, s),
        make_durable(c, s, s2, a, s.actors[a].owner, durable),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(only_grows(s, s2));
    assert(actor_ok(c, s, a));
    lemma_others_stay_ok(c, s, s2, a);
    lemma_work_stays_ok(c, s, s2, a, current(s, a));
    lemma_other_work_stays_ok(c, s, s2, a, s.actors[a].owner);
    assert(actor_ok(c, s2, a));
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, b).waiting.contains(sent));
    }
}

/// The recheck: an item leaves once what it rests on is durable, and only from the owner.
pub proof fn lemma_release(c: Consts, s: State, s2: State, a: Scope, generation: nat, leaving: Sent)
    requires
        inv(c, s),
        release(c, s, s2, a, generation, leaving),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    let work = current(s, a);
    let new_work = Work { waiting: work.waiting.remove(leaving), ..work };
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(current(s2, a) == new_work);
    assert(only_grows(s, s2));
    assert(actor_ok(c, s, a));
    assert(waiting_ok(c, s, a, work, leaving));
    lemma_others_stay_ok(c, s, s2, a);
    lemma_work_stays_ok(c, s, s2, a, work);
    lemma_real_answer_stays(s, s2, leaving.item);
    lemma_other_work_stays_ok(c, s, s2, a, s.actors[a].owner);
    assert(actor_ok(c, s2, a));
    assert forall|sent: Sent| #[trigger] s2.wire.contains(sent) implies sent_ok(c, s2, sent) by {
        if sent != leaving {
            assert(s.wire.contains(sent));
        }
    }
    lemma_attempts_after_release(c, s, s2, a, leaving);
}

/// E-4's ledger across the recheck: one Begin per attempt, so one waiting request per attempt.
pub proof fn lemma_attempts_after_release(c: Consts, s: State, s2: State, a: Scope, leaving: Sent)
    requires
        inv(c, s),
        release(c, s, s2, a, s.actors[a].owner, leaving),
        s2.actors.dom() == c.scopes,
    ensures
        attempts_ok(c, s2),
{
    let work = current(s, a);
    assert(actor_ok(c, s, a));
    assert(waiting_ok(c, s, a, work, leaving));
    assert(current(s2, a).waiting == work.waiting.remove(leaving));
    assert forall|i: int| 0 <= i < s2.attempts_sent.len() implies s2.wire.contains(#[trigger] s2.attempts_sent[i]) && attempt_of(s2.attempts_sent[i].item) is Some by {
        if i < s.attempts_sent.len() {
            assert(s2.attempts_sent[i] == s.attempts_sent[i]);
        }
    }
    assert forall|i: int, j: int| 0 <= i < j < s2.attempts_sent.len() implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(#[trigger] s2.attempts_sent[j].item) by {
        assert(s2.attempts_sent[i] == s.attempts_sent[i]);
        if j < s.attempts_sent.len() {
            assert(s2.attempts_sent[j] == s.attempts_sent[j]);
        } else {
            assert(s2.attempts_sent[j] == leaving);
            assert(attempt_of(s.attempts_sent[i].item) != attempt_of(leaving.item));
        }
    }
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, b).waiting.contains(sent));
        if i < s.attempts_sent.len() {
            assert(s2.attempts_sent[i] == s.attempts_sent[i]);
        } else {
            assert(s2.attempts_sent[i] == leaving);
            if attempt_of(leaving.item) == attempt_of(sent.item) {
                assert(b == a);
                assert(waiting_ok(c, s, a, work, sent));
                let history = work.history;
                assert(history.take(sent.after as int).last() == history[sent.after - 1]);
                assert(history.take(leaving.after as int).last() == history[leaving.after - 1]);
                if sent.after <= leaving.after {
                    lemma_one_begin_per_attempt(c, a, history, sent.after - 1, leaving.after - 1);
                } else {
                    lemma_one_begin_per_attempt(c, a, history, leaving.after - 1, sent.after - 1);
                }
            }
        }
    }
}

/// A snapshot's state with the records after it folded on is the state of the longer prefix.
pub proof fn lemma_fold_on(c: Consts, a: Scope, history: Seq<Commit>, start: nat, to: nat)
    requires
        start <= to <= history.len(),
    ensures
        fold_on(c, a, fold(c, a, history.take(start as int)), start, history.subrange(start as int, to as int)) == fold(c, a, history.take(to as int)),
    decreases to - start,
{
    let snapshot = fold(c, a, history.take(start as int));
    let records = history.subrange(start as int, to as int);
    if to == start {
        assert(records.len() == 0);
    } else {
        lemma_fold_on(c, a, history, start, (to - 1) as nat);
        assert(records.drop_last() =~= history.subrange(start as int, to - 1));
        assert(history.take(to as int).drop_last() =~= history.take(to - 1));
        assert(records.last() == history[to - 1]);
        assert(history.take(to as int).last() == history[to - 1]);
        assert(fold_on(c, a, snapshot, start, records) == fold_commit(c, a, fold_on(c, a, snapshot, start, records.drop_last()), (start + records.len() - 1) as nat, records.last()));
        assert((start + records.len() - 1) as nat == (to - 1) as nat);
    }
}

/// Every load gives the state its positions hold, whatever the snapshot and whatever is compacted.
pub proof fn lemma_load(c: Consts, a: Scope, work: Work, to: nat)
    requires
        compaction_keeps_facts(c, a, work),
        work.snapshot_at <= to <= work.history.len(),
    ensures
        load(c, a, work, to) == fold(c, a, work.history.take(to as int)),
{
    lemma_fold_on(c, a, work.history, work.snapshot_at, to);
}

/// A load of the whole history, through the snapshot, is what a handler decides on: the fold of that history.
pub proof fn lemma_load_gives_the_fold(c: Consts, a: Scope, work: Work)
    requires
        compaction_keeps_facts(c, a, work),
    ensures
        load(c, a, work, work.history.len()) == fold(c, a, work.history),
{
    lemma_load(c, a, work, work.history.len());
    assert(work.history.take(work.history.len() as int) =~= work.history);
}

/// A holder's snapshot, copy or base changes: its history, what is durable and what waits stay, and so does all else.
pub proof fn lemma_files_change(c: Consts, s: State, s2: State, a: Scope, generation: nat, new_work: Work)
    requires
        inv(c, s),
        c.scopes.contains(a),
        s.actors[a].work.contains_key(generation),
        s2 == with_files(s, a, generation, new_work),
        new_work.history == s.actors[a].work[generation].history,
        new_work.durable == s.actors[a].work[generation].durable,
        new_work.waiting == s.actors[a].work[generation].waiting,
        compaction_keeps_facts(c, a, new_work),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    let work = s.actors[a].work[generation];
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(only_grows(s, s2));
    assert(actor_ok(c, s, a));
    assert(s2.actors[a].owner == s.actors[a].owner);
    assert(history_of(s2, a) == history_of(s, a));
    assert(durable_of(s2, a) == durable_of(s, a));
    assert(history_of(s, a).take(durable_of(s, a) as int) =~= history_of(s2, a).take(durable_of(s, a) as int));
    assert(durable_part_is_kept(s, s2, a));
    lemma_others_stay_ok(c, s, s2, a);
    lemma_other_work_stays_ok(c, s, s2, a, generation);
    assert(work_ok(c, s, a, work));
    assert forall|i: int| 0 <= i < new_work.history.len() implies #[trigger] commit_ok(c, s2, new_work.history[i]) by {
        assert(commit_ok(c, s, work.history[i]));
    }
    assert forall|sent: Sent| #[trigger] new_work.waiting.contains(sent) implies waiting_ok(c, s2, a, new_work, sent) by {
        assert(waiting_ok(c, s, a, work, sent));
    }
    assert(work_ok(c, s2, a, new_work));
    assert(s2.actors[a].work[generation] == new_work);
    assert(actor_ok(c, s2, a));
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, b).waiting.contains(sent));
    }
}

/// A takeover: the new holder's history is a prefix that holds what is durable, and nothing waits. It may
/// read a replaced holder's work, which is right too. A holder older than the owner lists without owning.
pub proof fn lemma_take_over(c: Consts, s: State, s2: State, a: Scope, from: nat, keep: nat, new_generation: nat)
    requires
        inv(c, s),
        take_over(c, s, s2, a, from, keep, new_generation),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    let actor = s.actors[a];
    let owner = current(s, a);
    let read = actor.work[from];
    let history2 = restored_history(read, keep);
    let new_work = Work {
        history: history2,
        durable: owner.durable,
        waiting: Set::empty(),
        snapshot: load(c, a, read, keep),
        snapshot_at: keep,
        copy: read.copy,
        base: read.base,
    };
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(only_grows(s, s2));
    assert(actor_ok(c, s, a));
    assert(work_ok(c, s, a, read));
    lemma_prefix_valid(c, a, read.history, keep as int);
    assert(history2.take(owner.durable as int) =~= read.history.take(owner.durable as int));
    assert(s2.actors[a].work[new_generation] == new_work);
    lemma_load(c, a, read, keep);
    assert(history2.take(keep as int) =~= history2);
    assert(history2.take(read.copy.len() as int) =~= read.history.take(read.copy.len() as int));
    assert(durable_part_is_kept(s, s2, a));
    lemma_others_stay_ok(c, s, s2, a);
    assert forall|i: int| 0 <= i < history2.len() implies #[trigger] commit_ok(c, s2, history2[i]) by {
        assert(commit_ok(c, s, read.history[i]));
        lemma_commit_stays_ok(c, s, s2, read.history[i]);
    }
    assert(work_ok(c, s2, a, new_work));
    lemma_other_work_stays_ok(c, s, s2, a, new_generation);
    lemma_work_stays_ok(c, s, s2, a, owner);
    assert(actor_ok(c, s2, a));
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, b).waiting.contains(sent));
    }
}

/// A replaced holder's work changes, by its handler or by more of it becoming durable. Nothing leaves and
/// no holder's current work changes, but a later restore can read it, so it must stay right.
pub proof fn lemma_replaced_work_changes(c: Consts, s: State, s2: State, a: Scope, generation: nat)
    requires
        inv(c, s),
        c.scopes.contains(a),
        generation != s.actors[a].owner,
        s2 == (State { actors: s.actors.insert(a, ActorOnHost { owner: s.actors[a].owner, work: s.actors[a].work.insert(generation, s2.actors[a].work[generation]) }), ..s }),
        work_ok(c, s2, a, s2.actors[a].work[generation]),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    assert(s2.actors.dom() =~= c.scopes);
    assert(s2.actors =~= s.actors.insert(a, s2.actors[a]));
    assert(only_grows(s, s2));
    assert(actor_ok(c, s, a));
    assert(current(s2, a) == current(s, a));
    assert(durable_part_is_kept(s, s2, a));
    lemma_others_stay_ok(c, s, s2, a);
    lemma_work_stays_ok(c, s, s2, a, current(s, a));
    lemma_other_work_stays_ok(c, s, s2, a, generation);
    assert(actor_ok(c, s2, a));
    assert forall|b: Scope, sent: Sent, i: int|
        c.scopes.contains(b) && #[trigger] current(s2, b).waiting.contains(sent) && attempt_of(sent.item) is Some && 0 <= i < s2.attempts_sent.len()
            implies attempt_of(#[trigger] s2.attempts_sent[i].item) != attempt_of(sent.item) by {
        assert(current(s, b).waiting.contains(sent));
    }
}

/// Every step keeps the invariant, and what is durable stays (SC-5(a)). A replaced holder's handlers
/// change only its own work, and a later restore can read that work.
pub proof fn theorem_step(c: Consts, s: State, s2: State, step: Step)
    requires
        inv(c, s),
        next_step(c, s, s2, step),
    ensures
        inv(c, s2),
        durable_history_is_kept(c, s, s2),
{
    if let Step::RunHandler { a, generation, input, moment } = step {
        let actor = s.actors[a];
        assert(actor_ok(c, s, a));
        assert(work_ok(c, s, a, actor.work[generation]));
        if let Decision::Effects { commit, leaving } = decision_at(c, s, a, generation, input, moment) {
            if generation == actor.owner {
                lemma_current_holder_runs(c, s, s2, a, input, moment, commit, leaving);
                return;
            }
            let work = actor.work[generation];
            assert(work_ok(c, s, a, work));
            assert(only_grows(s, s2));
            lemma_work_after_handler(c, s, s2, a, work, input, moment, commit, leaving);
            assert(s2.actors[a].work[generation] == work_after_transaction(a, work, commit, leaving));
            lemma_replaced_work_changes(c, s, s2, a, generation);
            return;
        }
    }
    if let Step::MakeDurable { a, generation, durable } = step {
        if generation == s.actors[a].owner {
            lemma_make_durable(c, s, s2, a, durable);
            return;
        }
        assert(actor_ok(c, s, a));
        let work = s.actors[a].work[generation];
        let new_work = Work { durable, ..work };
        assert(work_ok(c, s, a, work));
        assert(only_grows(s, s2));
        lemma_work_stays_ok(c, s, s2, a, work);
        assert forall|sent: Sent| #[trigger] new_work.waiting.contains(sent) implies waiting_ok(c, s2, a, new_work, sent) by {
            assert(waiting_ok(c, s2, a, work, sent));
        }
        assert forall|i: int| 0 <= i < new_work.history.len() implies #[trigger] commit_ok(c, s2, new_work.history[i]) by {
            assert(commit_ok(c, s2, work.history[i]));
        }
        assert(s2.actors[a].work[generation] == new_work);
        lemma_replaced_work_changes(c, s, s2, a, generation);
        return;
    }
    if let Step::Release { a, generation, sent } = step {
        lemma_release(c, s, s2, a, generation, sent);
        return;
    }
    if let Step::TakeOver { a, from, keep, new_generation } = step {
        lemma_take_over(c, s, s2, a, from, keep, new_generation);
        return;
    }
    if let Step::CacheSnapshot { a, generation, at } = step {
        let work = s.actors[a].work[generation];
        assert(actor_ok(c, s, a));
        assert(work_ok(c, s, a, work));
        lemma_load(c, a, work, at);
        lemma_files_change(c, s, s2, a, generation, Work { snapshot: load(c, a, work, at), snapshot_at: at, ..work });
        return;
    }
    if let Step::Ship { a, generation, to } = step {
        let work = s.actors[a].work[generation];
        assert(actor_ok(c, s, a));
        assert(work_ok(c, s, a, work));
        assert(work.history.take(to as int).len() == to);
        lemma_files_change(c, s, s2, a, generation, Work { copy: work.history.take(to as int), ..work });
        return;
    }
    if let Step::Compact { a, generation, to } = step {
        let work = s.actors[a].work[generation];
        assert(actor_ok(c, s, a));
        assert(work_ok(c, s, a, work));
        lemma_files_change(c, s, s2, a, generation, Work { base: if to > work.base { to } else { work.base }, ..work });
        return;
    }
    // What is left changes no holder's work.
    assert(s2.actors.dom() =~= s.actors.dom());
    lemma_no_work_changed(c, s, s2);
}

// =====================================================================================
// 5 The properties, over the current histories of the host. Each is stated by positions, wire
// items and fold, never by `valid` or a g_ function.
// =====================================================================================

/// The holder actor's or receiver's durable history holds this operation.
pub open spec fn durable_op(s: State, a: Scope, op: Op) -> bool {
    exists|p: int| 0 <= p < durable_of(s, a) && #[trigger] history_of(s, a)[p].op == op
}

/// M-4: a message rests on the commit that stores it, in the durable part of its sender's history,
/// at the position its id names. So its id comes from the actor and log position (R-13).
pub open spec fn message_rests_on_durable_commit(c: Consts, s: State, m: Message) -> bool {
    &&& c.scopes.contains(m.id.actor)
    &&& m.id.position < durable_of(s, m.id.actor)
    &&& stored_message(m.id.actor, m.id.position, history_of(s, m.id.actor)[m.id.position as int]) == Some(m)
}

pub proof fn lemma_prefix_index(history: Seq<Commit>, after: int, p: int)
    requires
        0 <= p < after <= history.len(),
    ensures
        history.take(after)[p] == history[p],
{
}

/// M-4 on the wire.
pub proof fn lemma_sent_message_rests_on_durable_commit(c: Consts, s: State, sent: Sent, m: Message)
    requires
        inv(c, s),
        s.wire.contains(sent),
        sent.item == Item::Message(m),
    ensures
        sent.from == m.id.actor,
        message_rests_on_durable_commit(c, s, m),
{
    assert(sent_ok(c, s, sent));
    assert(actor_ok(c, s, sent.from));
    lemma_prefix_index(history_of(s, sent.from), sent.after as int, m.id.position as int);
}

/// M-4 for a decision: every decision of m comes from the commit that stores m.
pub proof fn lemma_decision_rests_on_durable_commit(c: Consts, s: State, a: Scope, i: int, m: Message)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
        decided_message(history_of(s, a)[i].op) == Some(m),
    ensures
        message_rests_on_durable_commit(c, s, m),
{
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, history_of(s, a)[i]));
    lemma_sent_message_rests_on_durable_commit(c, s, history_of(s, a)[i].cause->Wire_0, m);
}

/// M-1 needs its window to be safe: with no window it needs nothing; with one it needs the clocks
/// within SKEW and MSG_BOUND + 2 * SKEW < WINDOW (2.1).
pub open spec fn window_is_safe_for_messages(c: Consts) -> bool {
    match c.window {
        None => true,
        Some(window) => c.clocks_within_skew && c.message_bound is Some && c.message_bound->0 + 2 * c.skew < window,
    }
}

/// M-1 MessageOnce: each message has at most one decision in its receiver's history. The ids are
/// the sender's actor and position, so this is per message, and across senders too.
pub open spec fn each_message_is_decided_at_most_once(history: Seq<Commit>) -> bool {
    forall|i: int, j: int|
        0 <= i < j < history.len() && (#[trigger] decided_message(history[i].op)) is Some && (#[trigger] decided_message(history[j].op)) is Some
            ==> decided_message(history[i].op)->0.id != decided_message(history[j].op)->0.id
}

pub proof fn lemma_each_message_is_decided_at_most_once(c: Consts, s: State, a: Scope)
    requires
        inv(c, s),
        c.scopes.contains(a),
        window_is_safe_for_messages(c),
    ensures
        each_message_is_decided_at_most_once(history_of(s, a)),
{
    let history = history_of(s, a);
    assert(actor_ok(c, s, a));
    lemma_each_key_commits_once(c, a, history);
    assert forall|i: int, j: int|
        0 <= i < j < history.len() && (#[trigger] decided_message(history[i].op)) is Some && (#[trigger] decided_message(history[j].op)) is Some
            implies decided_message(history[i].op)->0.id != decided_message(history[j].op)->0.id by {
        let first = decided_message(history[i].op)->0;
        let second = decided_message(history[j].op)->0;
        assert(valid_at(c, a, history, i));
        assert(valid_at(c, a, history, j));
        if first.id == second.id {
            assert(history[i].key == history[j].key);
            if c.window is Some {
                lemma_decision_rests_on_durable_commit(c, s, a, i, first);
                lemma_decision_rests_on_durable_commit(c, s, a, j, second);
                assert(first == second);
                assert(commit_ok(c, s, history[i]));
            }
        }
    }
}

/// M-3 OutcomeTrue, one commit: an outcome of applied or refused names the receiver's own decision
/// of this very message, durable there.
pub open spec fn outcome_is_true(c: Consts, s: State, r: Commit) -> bool {
    match r.op {
        Op::Outcome { message, result } => match result {
            MessageResult::Applied => c.scopes.contains(message.to) && durable_op(s, message.to, Op::Apply(message)),
            MessageResult::Refused => c.scopes.contains(message.to) && durable_op(s, message.to, Op::Reject(message)),
            MessageResult::Unknown => true,
        },
        _ => true,
    }
}

pub proof fn lemma_each_outcome_is_true(c: Consts, s: State, a: Scope, i: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
    ensures
        outcome_is_true(c, s, history_of(s, a)[i]),
{
    let r = history_of(s, a)[i];
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, r));
    if let Op::Outcome { message, result } = r.op {
        if !(result is Unknown) {
            let sent = r.cause->Wire_0;
            assert(sent_ok(c, s, sent));
            let from = sent.from;
            let position = sent.item->Reply_position as int;
            assert(actor_ok(c, s, from));
            lemma_prefix_index(history_of(s, from), sent.after as int, position);
            assert(valid_at(c, from, history_of(s, from), position));
            assert(history_of(s, from)[position].op == (if result is Applied { Op::Apply(message) } else { Op::Reject(message) }));
        }
    }
}

/// R-13: two copies with one id are one message.
pub proof fn lemma_one_message_per_id(c: Consts, s: State, one: Sent, other: Sent, m1: Message, m2: Message)
    requires
        inv(c, s),
        s.wire.contains(one),
        s.wire.contains(other),
        one.item == Item::Message(m1),
        other.item == Item::Message(m2),
        m1.id == m2.id,
    ensures
        m1 == m2,
{
    lemma_sent_message_rests_on_durable_commit(c, s, one, m1);
    lemma_sent_message_rests_on_durable_commit(c, s, other, m2);
}

/// M-5's second half: a decision of a message of the same app runs at or after its sender's control position.
pub open spec fn each_decision_follows_its_sender(a: Scope, history: Seq<Commit>) -> bool {
    forall|i: int| 0 <= i < history.len() && (#[trigger] decided_message(history[i].op)) is Some && decided_message(history[i].op)->0.id.actor.app == a.app
        ==> history[i].control_position >= decided_message(history[i].op)->0.control_position
}

pub proof fn lemma_each_decision_follows_its_sender(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        each_decision_follows_its_sender(a, history),
{
    assert forall|i: int| 0 <= i < history.len() && (#[trigger] decided_message(history[i].op)) is Some && decided_message(history[i].op)->0.id.actor.app == a.app
        implies history[i].control_position >= decided_message(history[i].op)->0.control_position by {
        assert(valid_at(c, a, history, i));
    }
}

/// A commit cannot both carry a claim and have it abandoned anywhere in one history.
pub proof fn lemma_carry_excludes_abandon(c: Consts, a: Scope, history: Seq<Commit>, i: int, p: int, claim: ClaimId)
    requires
        history_is_valid(c, a, history),
        0 <= i < history.len(),
        0 <= p < history.len(),
        history[i].carries == Some(claim),
        history[p].op == (Op::Abandon { claim }),
    ensures
        false,
{
    assert(valid_at(c, a, history, i));
    assert(valid_at(c, a, history, p));
    if i < p {
        let prefix = history.take(p);
        lemma_prefix_valid(c, a, history, p);
        lemma_claim_sets(c, a, prefix);
        assert(prefix[i] == history[i]);
    } else {
        let prefix = history.take(i);
        lemma_prefix_valid(c, a, history, i);
        lemma_claim_sets(c, a, prefix);
        assert(prefix[p] == history[p]);
    }
}

/// One commit per carried claim in one history.
pub proof fn lemma_one_carry_per_claim(c: Consts, a: Scope, history: Seq<Commit>, i: int, j: int, claim: ClaimId)
    requires
        history_is_valid(c, a, history),
        0 <= i <= j < history.len(),
        history[i].carries == Some(claim),
        history[j].carries == Some(claim),
    ensures
        i == j,
{
    if i < j {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_claim_sets(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
    }
}

/// U-3 ClaimBeforeCommit, one commit: a move that gives a value or spends a use carries its own
/// actor's claim on that very slot, for that attempt's key; the holder actor's durable history
/// holds the Claim; and the claim was never abandoned here.
pub open spec fn claimed_move_holds_its_claim(c: Consts, s: State, a: Scope, r: Commit) -> bool {
    match r.op {
        Op::Client(ClientMove::Take { holder, slot, what }) => match r.carries {
            Some(claim) => {
                &&& claim.actor == a
                &&& claim.holder == holder
                &&& claim.slot == slot
                &&& r.key == Key::Client(claim.key)
                &&& c.scopes.contains(holder)
                &&& durable_op(s, holder, Op::Claim { claim })
                &&& forall|p: int| 0 <= p < history_of(s, a).len() ==> #[trigger] history_of(s, a)[p].op != (Op::Abandon { claim })
            },
            None => false,
        },
        _ => r.carries is None,
    }
}

pub proof fn lemma_carried_claim_rests_on_holder(c: Consts, s: State, a: Scope, i: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
    ensures
        claimed_move_holds_its_claim(c, s, a, history_of(s, a)[i]),
{
    let history = history_of(s, a);
    let r = history[i];
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, r));
    assert(valid_at(c, a, history, i));
    if let Some(claim) = r.carries {
        let sent = r.cause->Wire_0;
        assert(sent_ok(c, s, sent));
        let position = sent.item->ClaimAnswer_result->Granted_position as int;
        assert(actor_ok(c, s, sent.from));
        lemma_prefix_index(history_of(s, sent.from), sent.after as int, position);
        assert(history_of(s, claim.holder)[position].op == (Op::Claim { claim }));
        assert forall|p: int| 0 <= p < history.len() implies #[trigger] history[p].op != (Op::Abandon { claim }) by {
            if history[p].op == (Op::Abandon { claim }) {
                lemma_carry_excludes_abandon(c, a, history, i, p, claim);
            }
        }
    }
}

/// U-4 ReleaseOnlyRuledOut, one commit: a Release means the claiming actor's durable history holds
/// the Abandon, and no commit of that history carries the claim, now or ever.
pub open spec fn release_is_ruled_out(c: Consts, s: State, r: Commit) -> bool {
    match r.op {
        Op::Release { claim } => {
            &&& c.scopes.contains(claim.actor)
            &&& durable_op(s, claim.actor, Op::Abandon { claim })
            &&& forall|q: int| 0 <= q < history_of(s, claim.actor).len() ==> #[trigger] history_of(s, claim.actor)[q].carries != Some(claim)
        },
        _ => true,
    }
}

pub proof fn lemma_release_is_ruled_out(c: Consts, s: State, a: Scope, i: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
    ensures
        release_is_ruled_out(c, s, history_of(s, a)[i]),
{
    let r = history_of(s, a)[i];
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, r));
    if let Op::Release { claim } = r.op {
        let sent = r.cause->Wire_0;
        assert(sent_ok(c, s, sent));
        let from = sent.from;
        assert(from == claim.actor);
        assert(actor_ok(c, s, from));
        let history = history_of(s, from);
        let prefix = history.take(sent.after as int);
        lemma_prefix_valid(c, from, history, sent.after as int);
        lemma_claim_sets(c, from, prefix);
        assert(fold(c, from, prefix).abandoned.contains(claim));
        let p = choose|p: int| 0 <= p < prefix.len() && #[trigger] prefix[p].op == (Op::Abandon { claim });
        assert(prefix[p] == history[p]);
        assert(history[p].op == (Op::Abandon { claim }));
        assert forall|q: int| 0 <= q < history.len() implies #[trigger] history[q].carries != Some(claim) by {
            if history[q].carries == Some(claim) {
                lemma_carry_excludes_abandon(c, from, history, q, p, claim);
            }
        }
    }
}

/// U-1, its core: while a record holds a slot (its move carried the claim, and no GiveUp of it has
/// committed here), the holder actor's hold on the slot is that very claim.
pub proof fn lemma_held_claim_is_named(c: Consts, s: State, a: Scope, i: int, claim: ClaimId)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
        history_of(s, a)[i].carries == Some(claim),
        forall|j: int| 0 <= j < history_of(s, a).len() ==> !gives_up(#[trigger] history_of(s, a)[j].op, claim),
    ensures
        c.scopes.contains(claim.holder),
        fold(c, claim.holder, history_of(s, claim.holder)).holds.contains_key(claim.slot),
        fold(c, claim.holder, history_of(s, claim.holder)).holds[claim.slot].claim == claim,
{
    let history = history_of(s, a);
    let h = claim.holder;
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, history[i]));
    assert(valid_at(c, a, history, i));
    let granted = history[i].cause->Wire_0;
    assert(sent_ok(c, s, granted));
    assert(granted.from == h);
    assert(actor_ok(c, s, h));
    let holder_history = history_of(s, h);
    let position = granted.item->ClaimAnswer_result->Granted_position as int;
    lemma_prefix_index(holder_history, granted.after as int, position);
    assert forall|j: int| 0 <= j < holder_history.len() implies #[trigger] holder_history[j].op != (Op::Release { claim }) by {
        if holder_history[j].op == (Op::Release { claim }) {
            lemma_release_is_ruled_out(c, s, h, j);
            assert(release_is_ruled_out(c, s, holder_history[j]));
            assert(history_of(s, claim.actor)[i].carries == Some(claim));
        }
    }
    assert forall|j: int| 0 <= j < holder_history.len() implies !applies_give_back(#[trigger] holder_history[j].op, claim) by {
        if applies_give_back(holder_history[j].op, claim) {
            let m = holder_history[j].op->Apply_0;
            lemma_decision_rests_on_durable_commit(c, s, h, j, m);
            let sender = m.id.actor;
            assert(actor_ok(c, s, sender));
            let r = history_of(s, sender)[m.id.position as int];
            assert(valid_at(c, sender, history_of(s, sender), m.id.position as int));
            assert(r.op is Client);
            assert(gives_up(r.op, claim));
            assert(sender == a);
        }
    }
    lemma_claim_stays_held(c, h, holder_history, claim, position);
}

/// A record holds a slot from the move that carried its claim until that record's GiveUp.
pub open spec fn holds_slot(s: State, a: Scope, i: int) -> bool {
    &&& 0 <= i < history_of(s, a).len()
    &&& history_of(s, a)[i].carries is Some
    &&& forall|j: int| 0 <= j < history_of(s, a).len() ==> !gives_up(#[trigger] history_of(s, a)[j].op, history_of(s, a)[i].carries->0)
}

/// U-1 OneRecordPerValue, read for the kernel, since the app's records are opaque here: two records
/// that hold one slot, over all actors, are one; and the holder actor's hold names that record's claim.
pub open spec fn each_slot_is_held_by_one_record(c: Consts, s: State) -> bool {
    &&& forall|a: Scope, i: int| c.scopes.contains(a) && #[trigger] holds_slot(s, a, i) ==> {
        let claim = history_of(s, a)[i].carries->0;
        &&& c.scopes.contains(claim.holder)
        &&& fold(c, claim.holder, history_of(s, claim.holder)).holds.contains_key(claim.slot)
        &&& fold(c, claim.holder, history_of(s, claim.holder)).holds[claim.slot].claim == claim
    }
    &&& forall|a1: Scope, i1: int, a2: Scope, i2: int|
        c.scopes.contains(a1) && c.scopes.contains(a2) && #[trigger] holds_slot(s, a1, i1) && #[trigger] holds_slot(s, a2, i2)
        && history_of(s, a1)[i1].carries->0.holder == history_of(s, a2)[i2].carries->0.holder
        && history_of(s, a1)[i1].carries->0.slot == history_of(s, a2)[i2].carries->0.slot
            ==> a1 == a2 && i1 == i2
}

/// U-2 OneSpendPerUse: at most one move, over all actors' histories, spends one use.
pub open spec fn each_use_is_spent_at_most_once(c: Consts, s: State) -> bool {
    forall|a1: Scope, i1: int, a2: Scope, i2: int|
        c.scopes.contains(a1) && c.scopes.contains(a2) && 0 <= i1 < history_of(s, a1).len() && 0 <= i2 < history_of(s, a2).len()
        && (#[trigger] history_of(s, a1)[i1]).carries is Some && (#[trigger] history_of(s, a2)[i2]).carries is Some
        && (c.holds_uses)(history_of(s, a1)[i1].carries->0.holder)
        && history_of(s, a1)[i1].carries->0.holder == history_of(s, a2)[i2].carries->0.holder
        && history_of(s, a1)[i1].carries->0.slot == history_of(s, a2)[i2].carries->0.slot
            ==> a1 == a2 && i1 == i2
}

/// Two records that hold one slot are one.
pub proof fn lemma_each_slot_is_held_by_one_record(c: Consts, s: State, a1: Scope, i1: int, claim1: ClaimId, a2: Scope, i2: int, claim2: ClaimId)
    requires
        inv(c, s),
        c.scopes.contains(a1),
        c.scopes.contains(a2),
        0 <= i1 < history_of(s, a1).len(),
        0 <= i2 < history_of(s, a2).len(),
        history_of(s, a1)[i1].carries == Some(claim1),
        history_of(s, a2)[i2].carries == Some(claim2),
        forall|j: int| 0 <= j < history_of(s, a1).len() ==> !gives_up(#[trigger] history_of(s, a1)[j].op, claim1),
        forall|j: int| 0 <= j < history_of(s, a2).len() ==> !gives_up(#[trigger] history_of(s, a2)[j].op, claim2),
        claim1.holder == claim2.holder,
        claim1.slot == claim2.slot,
    ensures
        a1 == a2,
        i1 == i2,
{
    lemma_held_claim_is_named(c, s, a1, i1, claim1);
    lemma_held_claim_is_named(c, s, a2, i2, claim2);
    assert(actor_ok(c, s, a1));
    assert(valid_at(c, a1, history_of(s, a1), i1));
    assert(valid_at(c, a2, history_of(s, a2), i2));
    assert(claim1 == claim2);
    assert(a1 == a2);
    if i1 <= i2 {
        lemma_one_carry_per_claim(c, a1, history_of(s, a1), i1, i2, claim1);
    } else {
        lemma_one_carry_per_claim(c, a1, history_of(s, a1), i2, i1, claim1);
    }
}

/// A use is never given back, so nothing ever ends its hold.
pub proof fn lemma_use_is_never_given_up(c: Consts, a: Scope, history: Seq<Commit>, claim: ClaimId)
    requires
        history_is_valid(c, a, history),
        (c.holds_uses)(claim.holder),
    ensures
        forall|j: int| 0 <= j < history.len() ==> !gives_up(#[trigger] history[j].op, claim),
{
    assert forall|j: int| 0 <= j < history.len() implies !gives_up(#[trigger] history[j].op, claim) by {
        assert(valid_at(c, a, history, j));
    }
}

/// Two moves that spend one use are one.
pub proof fn lemma_each_use_is_spent_at_most_once(c: Consts, s: State, a1: Scope, i1: int, claim1: ClaimId, a2: Scope, i2: int, claim2: ClaimId)
    requires
        inv(c, s),
        c.scopes.contains(a1),
        c.scopes.contains(a2),
        0 <= i1 < history_of(s, a1).len(),
        0 <= i2 < history_of(s, a2).len(),
        history_of(s, a1)[i1].carries == Some(claim1),
        history_of(s, a2)[i2].carries == Some(claim2),
        (c.holds_uses)(claim1.holder),
        claim1.holder == claim2.holder,
        claim1.slot == claim2.slot,
    ensures
        a1 == a2,
        i1 == i2,
{
    assert(actor_ok(c, s, a1));
    assert(actor_ok(c, s, a2));
    lemma_use_is_never_given_up(c, a1, history_of(s, a1), claim1);
    lemma_use_is_never_given_up(c, a2, history_of(s, a2), claim2);
    lemma_each_slot_is_held_by_one_record(c, s, a1, i1, claim1, a2, i2, claim2);
}

/// The attempt number: in one history each asked attempt has a higher number than the last, and so
/// its own claim id.
pub open spec fn each_attempt_has_its_own_claim_id(history: Seq<Commit>) -> bool {
    forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] history[i].op) is Ask && (#[trigger] history[j].op) is Ask
        ==> history[i].op->Ask_claim.attempt < history[j].op->Ask_claim.attempt
}

pub proof fn lemma_each_attempt_has_its_own_claim_id(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        each_attempt_has_its_own_claim_id(history),
{
    assert forall|i: int, j: int| 0 <= i < j < history.len() && (#[trigger] history[i].op) is Ask && (#[trigger] history[j].op) is Ask
        implies history[i].op->Ask_claim.attempt < history[j].op->Ask_claim.attempt by {
        let prefix = history.take(j);
        lemma_prefix_valid(c, a, history, j);
        lemma_claim_sets(c, a, prefix);
        assert(prefix[i] == history[i]);
        assert(valid_at(c, a, history, j));
    }
}

/// S-2(d) and R-21, one item. A `taken` answer is true of the holder actor's durable history, and
/// names the claiming actor only if that history bound the slot to it. A HeldBy answer reads the
/// `taken` answer to its own attempt only.
pub open spec fn taken_answer_is_true(c: Consts, s: State, sent: Sent) -> bool {
    match sent.item {
        Item::ClaimAnswer { claim, result: ClaimResult::Taken { other } } => {
            let holds = fold(c, claim.holder, history_of(s, claim.holder).take(sent.after as int)).holds;
            &&& sent.from == claim.holder
            &&& sent.after <= durable_of(s, claim.holder)
            &&& holds.contains_key(claim.slot)
            &&& holds[claim.slot].claim.actor == other
            &&& (other == claim.actor ==> holds[claim.slot].bound)
        },
        Item::Answer(Answer::HeldBy { claim, fingerprint, other, time, taken_from, taken_after }) => {
            let prefix = history_of(s, sent.from).take(sent.after as int);
            &&& claim.actor == sent.from
            &&& s.wire.contains(Sent { from: taken_from, after: taken_after, item: Item::ClaimAnswer { claim, result: ClaimResult::Taken { other } } })
            &&& fold(c, claim.actor, prefix).asking.contains_key(claim)
            &&& fold(c, claim.actor, prefix).asking[claim] == fingerprint
            &&& !unexpired(c, fold(c, claim.actor, prefix), Key::Client(claim.key), time)
        },
        _ => true,
    }
}

pub proof fn lemma_taken_answer_is_true(c: Consts, s: State, sent: Sent)
    requires
        inv(c, s),
        s.wire.contains(sent),
    ensures
        taken_answer_is_true(c, s, sent),
{
    assert(sent_ok(c, s, sent));
}

/// E-1 and E-2, one item: a call request rests on its own Begin, durable in the history of the actor
/// its call id names, sent by that actor; and it carries the key stored in that history's Call
/// commit, to the destination stored there. R-7: it leaves from the holder that journaled the Begin.
pub open spec fn call_request_rests_on_its_begin(c: Consts, s: State, sent: Sent) -> bool {
    match sent.item {
        Item::CallRequest { dest, call, attempt } => {
            &&& sent.from == call.actor
            &&& c.scopes.contains(call.actor)
            &&& 0 < sent.after <= durable_of(s, call.actor)
            &&& history_of(s, call.actor)[sent.after - 1].op == (Op::Begin { call, attempt })
            &&& call.position < history_of(s, call.actor).len()
            &&& stores_call_to(history_of(s, call.actor)[call.position as int].op, dest)
            &&& ((c.at_most_once)(dest) ==> attempt == 1)
        },
        _ => true,
    }
}

/// The Call commit this operation is, to this destination.
pub open spec fn stores_call_to(op: Op, dest: nat) -> bool {
    match op {
        Op::Client(ClientMove::Call { dest: to, record }) => to == dest,
        _ => false,
    }
}

pub proof fn lemma_call_request_rests_on_its_begin(c: Consts, s: State, sent: Sent)
    requires
        inv(c, s),
        s.wire.contains(sent),
    ensures
        call_request_rests_on_its_begin(c, s, sent),
{
    assert(sent_ok(c, s, sent));
    if let Item::CallRequest { dest, call, attempt } = sent.item {
        let a = sent.from;
        assert(actor_ok(c, s, a));
        let history = history_of(s, a);
        let prefix = history.take(sent.after as int);
        lemma_prefix_valid(c, a, history, sent.after as int);
        lemma_calls(c, a, prefix);
        assert(prefix.last() == prefix[prefix.len() - 1]);
        assert(prefix[prefix.len() - 1] == history[sent.after - 1]);
        assert(prefix[call.position as int] == history[call.position as int]);
        assert(prefix[prefix.len() - 1].op is Begin);
    }
}

/// A call's final outcome: answered, failed or unknown.
pub open spec fn is_final(state: CallState) -> bool {
    state is Answered || state is Failed || state is Unknown
}

/// The call a commit journals a step of.
pub open spec fn call_step_of(op: Op) -> Option<WorkId> {
    match op {
        Op::Begin { call, attempt } => Some(call),
        Op::End { call, attempt, result } => Some(call),
        Op::Queried { call, attempt } => Some(call),
        Op::Settle { call } => Some(call),
        Op::Unsettled { call } => Some(call),
        _ => None,
    }
}

/// E-5, the journal part: once a prefix has a call final, every longer prefix has it the same, and
/// no later commit journals another step of it. So a call has at most one final outcome.
pub proof fn lemma_final_outcome_stays(c: Consts, a: Scope, history: Seq<Commit>, n: int, call: WorkId)
    requires
        history_is_valid(c, a, history),
        0 <= n <= history.len(),
        fold(c, a, history.take(n)).calls.contains_key(call),
        is_final(fold(c, a, history.take(n)).calls[call].state),
    ensures
        fold(c, a, history).calls.contains_key(call),
        fold(c, a, history).calls[call].state == fold(c, a, history.take(n)).calls[call].state,
        forall|j: int| n <= j < history.len() ==> call_step_of(#[trigger] history[j].op) != Some(call),
    decreases history.len(),
{
    if n == history.len() {
        assert(history.take(n) =~= history);
    } else {
        let shorter = history.drop_last();
        lemma_last(c, a, history);
        assert(shorter.take(n) =~= history.take(n));
        lemma_final_outcome_stays(c, a, shorter, n, call);
        lemma_calls(c, a, shorter);
        assert forall|j: int| n <= j < history.len() implies call_step_of(#[trigger] history[j].op) != Some(call) by {
            if j < shorter.len() {
                assert(history[j] == shorter[j]);
            }
        }
    }
}

/// E-5, the outside part: an attempt that ended with an answer, and a status query that said done,
/// each rest on a destination that really performed the call, named by this call's own key.
pub open spec fn answered_call_was_performed(s: State, r: Commit) -> bool {
    match r.op {
        Op::End { call, attempt, result: CallResult::Answer } => exists|dest: nat| s.performed.contains((dest, call)),
        Op::Settle { call } => exists|dest: nat| s.performed.contains((dest, call)),
        _ => true,
    }
}

pub proof fn lemma_answered_call_was_performed(c: Consts, s: State, a: Scope, i: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
    ensures
        answered_call_was_performed(s, history_of(s, a)[i]),
{
    let r = history_of(s, a)[i];
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, r));
    match r.op {
        Op::End { call, attempt, result } => {
            if result is Answer {
                let answer = r.cause->Egress_0;
                assert(authorized(s, answer));
                let request = answer->Call_request;
                assert(s.performed.contains((request.item->CallRequest_dest, call)));
            }
        },
        Op::Settle { call } => {
            let answer = r.cause->Egress_0;
            assert(authorized(s, answer));
            let request = answer->Status_request;
            assert(s.performed.contains((request.item->StatusRequest_dest, call)));
        },
        _ => {},
    }
}

/// The bound on attempts is counted from the history, so it survives a takeover (4.6).
pub open spec fn attempts_stay_within_call_tries(c: Consts, history: Seq<Commit>) -> bool {
    forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Begin ==> history[i].op->Begin_attempt <= c.call_tries
}

/// E-5 over one history: a final outcome stays, and no later commit journals another step of the call.
pub open spec fn final_outcomes_stay(c: Consts, a: Scope, history: Seq<Commit>) -> bool {
    forall|n: int, call: WorkId|
        0 <= n <= history.len() && #[trigger] fold(c, a, history.take(n)).calls.contains_key(call) && is_final(fold(c, a, history.take(n)).calls[call].state) ==> {
            &&& fold(c, a, history).calls.contains_key(call)
            &&& fold(c, a, history).calls[call].state == fold(c, a, history.take(n)).calls[call].state
            &&& forall|j: int| n <= j < history.len() ==> call_step_of(#[trigger] history[j].op) != Some(call)
        }
}

/// That attempt's status query was sent.
pub open spec fn query_came_first(s: State, call: WorkId, attempt: nat) -> bool {
    exists|request: Sent| #[trigger] s.wire.contains(request) && request.item is StatusRequest && request.item->StatusRequest_call == call && request.item->StatusRequest_attempt == attempt
}

/// E-6 QueryBeforeResend, one commit: a resend after an unknown end at a destination with a status
/// query, and an Unsettled, come only after that attempt's status query was sent.
pub open spec fn resend_follows_its_query(c: Consts, s: State, a: Scope, i: int) -> bool {
    let history = history_of(s, a);
    let call = call_step_of(history[i].op)->0;
    let e = fold(c, a, history.take(i)).calls[call];
    (history[i].op is Begin || history[i].op is Unsettled) && fold(c, a, history.take(i)).calls.contains_key(call)
        && e.tries >= 1 && e.last == Some(CallResult::Unknown) && (c.has_status_query)(e.dest)
        ==> query_came_first(s, call, e.tries)
}

pub proof fn lemma_query_came_first(c: Consts, s: State, a: Scope, history: Seq<Commit>, i: int, call: WorkId)
    requires
        inv(c, s),
        c.scopes.contains(a),
        history == history_of(s, a),
        0 <= i < history.len(),
        fold(c, a, history.take(i)).calls.contains_key(call),
        history[i].op is Begin || history[i].op is Unsettled,
        call_step_of(history[i].op) == Some(call),
        ({
            let e = fold(c, a, history.take(i)).calls[call];
            e.tries >= 1 && e.last == Some(CallResult::Unknown) && (c.has_status_query)(e.dest)
        }),
    ensures
        query_came_first(s, call, fold(c, a, history.take(i)).calls[call].tries),
{
    let prefix = history.take(i);
    let e = fold(c, a, prefix).calls[call];
    assert(actor_ok(c, s, a));
    assert(valid_at(c, a, history, i));
    lemma_prefix_valid(c, a, history, i);
    lemma_calls(c, a, prefix);
    assert(e.queried == e.tries);
    let p = choose|p: int| 0 <= p < prefix.len() && #[trigger] prefix[p].op == (Op::Queried { call, attempt: e.queried });
    assert(prefix[p] == history[p]);
    assert(commit_ok(c, s, history[p]));
    let request = status_request_read(history[p])->0;
    match history[p].cause {
        Cause::Wire(sent) => assert(s.wire.contains(request)),
        Cause::Egress(answer) => {
            assert(authorized(s, answer));
            assert(s.wire.contains(request));
        },
        Cause::Nothing => {},
    }
}

// =====================================================================================
// The scope of a move (S-TENANT-01, S-WORK-06). New in this proof.
// =====================================================================================

/// A move at a scope reads only that scope: two hosts that agree on this holder's history, whatever
/// else differs, give the same input the same decision.
pub proof fn theorem_a_move_reads_only_its_scope(c: Consts, s1: State, s2: State, a: Scope, generation: nat, input: Input, moment: Moment)
    requires
        s1.actors[a].work[generation].history == s2.actors[a].work[generation].history,
    ensures
        decision_at(c, s1, a, generation, input, moment) == decision_at(c, s2, a, generation, input, moment),
{
}

/// A move at a scope writes only that scope: every other actor stays exactly as it was, and what it
/// sends waits at its own recheck. The wire, the destinations and the clock do not change.
pub proof fn theorem_a_move_writes_only_its_scope(c: Consts, s: State, s2: State, a: Scope, generation: nat, input: Input, moment: Moment)
    requires
        run_handler(c, s, s2, a, generation, input, moment),
    ensures
        s2.wire == s.wire,
        s2.egress == s.egress,
        s2.performed == s.performed,
        s2.true_time == s.true_time,
        forall|b: Scope| b != a ==> #[trigger] s2.actors.dom().contains(b) == s.actors.dom().contains(b),
        forall|b: Scope| b != a && #[trigger] s.actors.contains_key(b) ==> s2.actors[b] == s.actors[b],
{
}

/// Who an item between actors is for.
pub open spec fn receiver_of(item: Item) -> Option<Scope> {
    match item {
        Item::Message(m) => Some(m.to),
        Item::Reply { message, applied, position } => Some(message.id.actor),
        Item::ClaimRequest(claim) => Some(claim.holder),
        Item::ClaimAnswer { claim, result } => Some(claim.actor),
        Item::Check(claim) => Some(claim.actor),
        Item::CheckAnswer { claim, bound } => Some(claim.holder),
        _ => None,
    }
}

/// S-TENANT-01 and G-19: nothing on the wire crosses a tenant.
pub open spec fn item_stays_in_its_tenant(sent: Sent) -> bool {
    match receiver_of(sent.item) {
        Some(to) => to.tenant == sent.from.tenant,
        None => true,
    }
}

pub proof fn lemma_every_item_stays_in_its_tenant(c: Consts, s: State, sent: Sent)
    requires
        inv(c, s),
        s.wire.contains(sent),
    ensures
        item_stays_in_its_tenant(sent),
{
    let a = sent.from;
    assert(sent_ok(c, s, sent));
    assert(actor_ok(c, s, a));
    let history = history_of(s, a);
    let prefix = history.take(sent.after as int);
    match sent.item {
        Item::Message(m) => {
            assert(prefix[m.id.position as int] == history[m.id.position as int]);
            assert(valid_at(c, a, history, m.id.position as int));
        },
        Item::Reply { message, applied, position } => {
            assert(prefix[position as int] == history[position as int]);
            assert(valid_at(c, a, history, position as int));
        },
        Item::ClaimRequest(claim) => {
            assert(prefix.last() == prefix[prefix.len() - 1]);
            assert(prefix[prefix.len() - 1] == history[prefix.len() - 1]);
            assert(valid_at(c, a, history, prefix.len() - 1));
        },
        _ => {},
    }
}

/// A move reads only items addressed to it: what a commit read from the wire was for this actor.
pub open spec fn commit_read_its_own_mail(a: Scope, r: Commit) -> bool {
    match item_read(r) {
        Some(item) => match receiver_of(item) {
            Some(to) => to == a,
            None => true,
        },
        None => true,
    }
}

pub proof fn lemma_every_commit_read_its_own_mail(c: Consts, a: Scope, history: Seq<Commit>, i: int)
    requires
        history_is_valid(c, a, history),
        0 <= i < history.len(),
        op_matches_cause(history[i]),
    ensures
        commit_read_its_own_mail(a, history[i]),
{
    assert(valid_at(c, a, history, i));
    if history[i].op is Outcome {
        lemma_prefix_valid(c, a, history, i);
        lemma_out(c, a, history.take(i));
    }
}

/// A step at a scope in one tenant leaves every actor of every other tenant exactly as it was, and
/// addresses nothing new to them.
pub proof fn theorem_tenants_stay_apart(c: Consts, s: State, s2: State, a: Scope, generation: nat, input: Input, moment: Moment, b: Scope)
    requires
        run_handler(c, s, s2, a, generation, input, moment),
        s.actors.contains_key(b),
        b.tenant != a.tenant,
    ensures
        s2.actors[b] == s.actors[b],
        s2.wire == s.wire,
{
    theorem_a_move_writes_only_its_scope(c, s, s2, a, generation, input, moment);
}

// =====================================================================================
// Every state of every run.
// =====================================================================================

/// Every state a run reaches from init by any number of steps, of any length.
pub open spec fn is_run(c: Consts, run: Seq<State>) -> bool {
    &&& run.len() > 0
    &&& init(c, run[0])
    &&& forall|i: int| 0 <= i < run.len() - 1 ==> next(c, #[trigger] run[i], run[i + 1])
}

pub proof fn lemma_every_state_keeps_inv(c: Consts, run: Seq<State>, i: int)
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
        lemma_every_state_keeps_inv(c, run, i - 1);
        let (before, after) = (run[i - 1], run[i]);
        assert(next(c, run[i - 1], run[i - 1 + 1]));
        assert(next(c, before, after));
        let step = choose|step: Step| #[trigger] next_step(c, before, after, step);
        theorem_step(c, before, after, step);
    }
}

/// What holds of one actor's history alone, for every history a host can reach.
pub open spec fn history_properties(c: Consts, a: Scope, history: Seq<Commit>) -> bool {
    &&& each_key_commits_once(c, history)
    &&& commit_time_never_goes_back(history)
    &&& control_position_never_goes_back(history)
    &&& each_timer_fires_at_most_once(a, history)
    &&& each_message_has_at_most_one_outcome(history)
    &&& each_decision_follows_its_sender(a, history)
    &&& each_attempt_has_its_own_claim_id(history)
    &&& forall|n: int| 0 <= n <= history.len() ==> one_call_in_flight_per_record(#[trigger] fold(c, a, history.take(n)))
    &&& final_outcomes_stay(c, a, history)
    &&& attempts_stay_within_call_tries(c, history)
}

pub proof fn lemma_history_properties(c: Consts, a: Scope, history: Seq<Commit>)
    requires
        history_is_valid(c, a, history),
    ensures
        history_properties(c, a, history),
{
    lemma_each_key_commits_once(c, a, history);
    lemma_times(c, a, history);
    lemma_each_timer_fires_at_most_once(c, a, history);
    lemma_each_message_has_at_most_one_outcome(c, a, history);
    lemma_each_decision_follows_its_sender(c, a, history);
    lemma_each_attempt_has_its_own_claim_id(c, a, history);
    assert forall|i: int| 0 <= i < history.len() && (#[trigger] history[i].op) is Begin implies history[i].op->Begin_attempt <= c.call_tries by {
        assert(valid_at(c, a, history, i));
    }
    assert forall|n: int| 0 <= n <= history.len() implies one_call_in_flight_per_record(#[trigger] fold(c, a, history.take(n))) by {
        lemma_prefix_valid(c, a, history, n);
        lemma_calls(c, a, history.take(n));
    }
    assert forall|n: int, call: WorkId|
        0 <= n <= history.len() && #[trigger] fold(c, a, history.take(n)).calls.contains_key(call) && is_final(fold(c, a, history.take(n)).calls[call].state) implies {
            &&& fold(c, a, history).calls.contains_key(call)
            &&& fold(c, a, history).calls[call].state == fold(c, a, history.take(n)).calls[call].state
            &&& forall|j: int| n <= j < history.len() ==> call_step_of(#[trigger] history[j].op) != Some(call)
        } by {
        lemma_final_outcome_stays(c, a, history, n, call);
    }
}

/// Everything proved of a state: for each actor and commit, and for each item on the wire. A clock
/// assumption is named where it is used: M-1 needs window_is_safe_for_messages, and the two theorems
/// on true time after this one need clocks_within_skew. Nothing else reads a clock.
/// A position's record, as S-LOG-10 reads it: from the log, or below the compacted prefix from the copy.
pub open spec fn history_at(work: Work, position: int) -> Commit {
    if position < work.base { work.copy[position] } else { work.history[position] }
}

/// S-LOG-10: every confirmed move stays readable, its state from a snapshot and the log after it, and its history
/// from the log or the copy. Held by every holder's work, since a later restore can read a replaced holder's.
pub open spec fn every_move_stays_readable(c: Consts, a: Scope, work: Work) -> bool {
    &&& compaction_keeps_facts(c, a, work)
    &&& load(c, a, work, work.history.len()) == state_a_handler_reads(c, a, work)
    &&& forall|p: int| 0 <= p < work.history.len() ==> #[trigger] history_at(work, p) == work.history[p]
}

pub open spec fn all_properties(c: Consts, s: State) -> bool {
    &&& forall|a: Scope| #[trigger] c.scopes.contains(a) ==> history_properties(c, a, history_of(s, a))
    &&& forall|a: Scope, g: nat| #[trigger] c.scopes.contains(a) && #[trigger] s.actors[a].work.contains_key(g) ==> every_move_stays_readable(c, a, s.actors[a].work[g])
    &&& window_is_safe_for_messages(c) ==> forall|a: Scope| #[trigger] c.scopes.contains(a) ==> each_message_is_decided_at_most_once(history_of(s, a))
    &&& forall|a: Scope, i: int| #[trigger] c.scopes.contains(a) && 0 <= i < history_of(s, a).len() ==> commit_properties(c, s, a, #[trigger] history_of(s, a)[i]) && resend_follows_its_query(c, s, a, i)
    &&& forall|sent: Sent| #[trigger] s.wire.contains(sent) ==> sent_properties(c, s, sent)
    &&& each_attempt_leaves_at_most_once(s)
    &&& each_slot_is_held_by_one_record(c, s)
    &&& each_use_is_spent_at_most_once(c, s)
}

pub open spec fn commit_properties(c: Consts, s: State, a: Scope, r: Commit) -> bool {
    &&& outcome_is_true(c, s, r)
    &&& claimed_move_holds_its_claim(c, s, a, r)
    &&& release_is_ruled_out(c, s, r)
    &&& answered_call_was_performed(s, r)
    &&& commit_read_its_own_mail(a, r)
    &&& (decided_message(r.op) is Some ==> message_rests_on_durable_commit(c, s, decided_message(r.op)->0))
}

pub open spec fn sent_properties(c: Consts, s: State, sent: Sent) -> bool {
    &&& sent_ok(c, s, sent) // SC-5(b): every receipt, reply, grant and check answer is true of a durable prefix
    &&& taken_answer_is_true(c, s, sent)
    &&& call_request_rests_on_its_begin(c, s, sent)
    &&& item_stays_in_its_tenant(sent)
    &&& (sent.item is Message ==> message_rests_on_durable_commit(c, s, sent.item->Message_0))
}

pub proof fn lemma_commit_properties(c: Consts, s: State, a: Scope, i: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        0 <= i < history_of(s, a).len(),
    ensures
        commit_properties(c, s, a, history_of(s, a)[i]),
        resend_follows_its_query(c, s, a, i),
{
    let history = history_of(s, a);
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, history[i]));
    lemma_each_outcome_is_true(c, s, a, i);
    lemma_carried_claim_rests_on_holder(c, s, a, i);
    lemma_release_is_ruled_out(c, s, a, i);
    lemma_answered_call_was_performed(c, s, a, i);
    lemma_every_commit_read_its_own_mail(c, a, history, i);
    if decided_message(history[i].op) is Some {
        lemma_decision_rests_on_durable_commit(c, s, a, i, decided_message(history[i].op)->0);
    }
    let call = call_step_of(history[i].op)->0;
    if (history[i].op is Begin || history[i].op is Unsettled) && fold(c, a, history.take(i)).calls.contains_key(call) {
        let e = fold(c, a, history.take(i)).calls[call];
        if e.tries >= 1 && e.last == Some(CallResult::Unknown) && (c.has_status_query)(e.dest) {
            lemma_query_came_first(c, s, a, history, i, call);
        }
    }
}

pub proof fn lemma_sent_properties(c: Consts, s: State, sent: Sent)
    requires
        inv(c, s),
        s.wire.contains(sent),
    ensures
        sent_properties(c, s, sent),
{
    lemma_taken_answer_is_true(c, s, sent);
    lemma_call_request_rests_on_its_begin(c, s, sent);
    lemma_every_item_stays_in_its_tenant(c, s, sent);
    assert(sent_ok(c, s, sent));
    if sent.item is Message {
        lemma_sent_message_rests_on_durable_commit(c, s, sent, sent.item->Message_0);
    }
}

pub proof fn lemma_each_slot_is_held(c: Consts, s: State)
    requires
        inv(c, s),
    ensures
        each_slot_is_held_by_one_record(c, s),
{
    assert forall|a: Scope, i: int| c.scopes.contains(a) && #[trigger] holds_slot(s, a, i) implies {
        let claim = history_of(s, a)[i].carries->0;
        &&& c.scopes.contains(claim.holder)
        &&& fold(c, claim.holder, history_of(s, claim.holder)).holds.contains_key(claim.slot)
        &&& fold(c, claim.holder, history_of(s, claim.holder)).holds[claim.slot].claim == claim
    } by {
        lemma_held_claim_is_named(c, s, a, i, history_of(s, a)[i].carries->0);
    }
    assert forall|a1: Scope, i1: int, a2: Scope, i2: int|
        c.scopes.contains(a1) && c.scopes.contains(a2) && #[trigger] holds_slot(s, a1, i1) && #[trigger] holds_slot(s, a2, i2)
        && history_of(s, a1)[i1].carries->0.holder == history_of(s, a2)[i2].carries->0.holder
        && history_of(s, a1)[i1].carries->0.slot == history_of(s, a2)[i2].carries->0.slot
            implies a1 == a2 && i1 == i2 by {
        lemma_each_slot_is_held_by_one_record(c, s, a1, i1, history_of(s, a1)[i1].carries->0, a2, i2, history_of(s, a2)[i2].carries->0);
    }
}

pub proof fn lemma_each_use_is_spent(c: Consts, s: State)
    requires
        inv(c, s),
    ensures
        each_use_is_spent_at_most_once(c, s),
{
    assert forall|a1: Scope, i1: int, a2: Scope, i2: int|
        c.scopes.contains(a1) && c.scopes.contains(a2) && 0 <= i1 < history_of(s, a1).len() && 0 <= i2 < history_of(s, a2).len()
        && (#[trigger] history_of(s, a1)[i1]).carries is Some && (#[trigger] history_of(s, a2)[i2]).carries is Some
        && (c.holds_uses)(history_of(s, a1)[i1].carries->0.holder)
        && history_of(s, a1)[i1].carries->0.holder == history_of(s, a2)[i2].carries->0.holder
        && history_of(s, a1)[i1].carries->0.slot == history_of(s, a2)[i2].carries->0.slot
            implies a1 == a2 && i1 == i2 by {
        lemma_each_use_is_spent_at_most_once(c, s, a1, i1, history_of(s, a1)[i1].carries->0, a2, i2, history_of(s, a2)[i2].carries->0);
    }
}

pub proof fn theorem_all_properties(c: Consts, s: State)
    requires
        inv(c, s),
    ensures
        all_properties(c, s),
{
    assert forall|a: Scope| #[trigger] c.scopes.contains(a) implies history_properties(c, a, history_of(s, a)) by {
        assert(actor_ok(c, s, a));
        lemma_history_properties(c, a, history_of(s, a));
    }
    assert forall|a: Scope, g: nat| #[trigger] c.scopes.contains(a) && #[trigger] s.actors[a].work.contains_key(g) implies every_move_stays_readable(c, a, s.actors[a].work[g]) by {
        let work = s.actors[a].work[g];
        assert(actor_ok(c, s, a));
        assert(work_ok(c, s, a, work));
        lemma_load_gives_the_fold(c, a, work);
        assert forall|p: int| 0 <= p < work.history.len() implies #[trigger] history_at(work, p) == work.history[p] by {
            if p < work.base {
                assert(work.copy[p] == work.history.take(work.copy.len() as int)[p]);
            }
        }
    }
    if window_is_safe_for_messages(c) {
        assert forall|a: Scope| #[trigger] c.scopes.contains(a) implies each_message_is_decided_at_most_once(history_of(s, a)) by {
            lemma_each_message_is_decided_at_most_once(c, s, a);
        }
    }
    assert forall|a: Scope, i: int| #[trigger] c.scopes.contains(a) && 0 <= i < history_of(s, a).len() implies commit_properties(c, s, a, #[trigger] history_of(s, a)[i]) && resend_follows_its_query(c, s, a, i) by {
        lemma_commit_properties(c, s, a, i);
    }
    assert forall|sent: Sent| #[trigger] s.wire.contains(sent) implies sent_properties(c, s, sent) by {
        lemma_sent_properties(c, s, sent);
    }
    lemma_each_slot_is_held(c, s);
    lemma_each_use_is_spent(c, s);
}

/// The main result: every state of every run, for any size, has every property.
pub proof fn theorem_every_run(c: Consts, run: Seq<State>, i: int)
    requires
        is_run(c, run),
        0 <= i < run.len(),
    ensures
        all_properties(c, run[i]),
{
    lemma_every_state_keeps_inv(c, run, i);
    theorem_all_properties(c, run[i]);
}

/// S-5(b): a fire is not more than SKEW early in true time. Assumes the clocks.
pub proof fn theorem_fire_is_not_early_in_true_time(c: Consts, s: State, a: Scope, j: int)
    requires
        inv(c, s),
        c.scopes.contains(a),
        c.clocks_within_skew,
        0 <= j < history_of(s, a).len(),
        history_of(s, a)[j].op is Fire,
        !(history_of(s, a)[j].op->outcome is GaveUp),
    ensures
        ({
            let timer = history_of(s, a)[j].op->timer;
            history_of(s, a)[j].put_at >= timer_made(history_of(s, a)[timer.position as int].op)->0.due - c.skew
        }),
{
    assert(actor_ok(c, s, a));
    assert(commit_ok(c, s, history_of(s, a)[j]));
    lemma_each_timer_fires_at_most_once(c, a, history_of(s, a));
}

/// R-2: the sender waits past the bound and twice the skew before it journals unknown, so no
/// decision of the message lands at or after that moment in true time. Assumes the clocks.
pub proof fn theorem_no_decision_after_unknown(c: Consts, s: State, sender: Scope, i: int, receiver: Scope, j: int)
    requires
        inv(c, s),
        c.scopes.contains(sender),
        c.scopes.contains(receiver),
        c.clocks_within_skew,
        0 <= i < history_of(s, sender).len(),
        0 <= j < history_of(s, receiver).len(),
        history_of(s, sender)[i].op is Outcome,
        history_of(s, sender)[i].op->Outcome_result is Unknown,
        decided_message(history_of(s, receiver)[j].op) == Some(history_of(s, sender)[i].op->message),
    ensures
        history_of(s, receiver)[j].put_at < history_of(s, sender)[i].put_at,
{
    assert(actor_ok(c, s, sender));
    assert(actor_ok(c, s, receiver));
    assert(commit_ok(c, s, history_of(s, sender)[i]));
    assert(commit_ok(c, s, history_of(s, receiver)[j]));
    assert(valid_at(c, sender, history_of(s, sender), i));
    assert(valid_at(c, receiver, history_of(s, receiver), j));
}

/// One step of L-3, the step this proof can carry: a live timer the host delivers once due, or gives
/// up on, commits, and is no longer live. The machine never turns it away. The rest of L-3 (the host
/// delivers it at all, and what commits becomes durable) rests on the seam's liveness facts.
pub proof fn theorem_a_delivered_timer_ends(c: Consts, a: Scope, history: Seq<Commit>, timer: WorkId, m: Moment, gave_up: bool)
    requires
        history_is_valid(c, a, history),
        fold(c, a, history).live.contains_key(timer),
        m.control_position >= fold(c, a, history).control_position,
        gave_up || m.now >= fold(c, a, history).live[timer].due,
    ensures
        decide(c, a, fold(c, a, history), history.len(), if gave_up { Input::TimerGaveUp { timer } } else { Input::DueTimer { timer } }, m) matches Decision::Effects { commit: Some(r), leaving: None }
            && !fold(c, a, history.push(r)).live.contains_key(timer),
{
    let input = if gave_up { Input::TimerGaveUp { timer } } else { Input::DueTimer { timer } };
    lemma_times(c, a, history);
    if let Decision::Effects { commit: Some(r), leaving: None } = decide(c, a, fold(c, a, history), history.len(), input, m) {
        lemma_push(c, a, history, r);
    }
}

fn main() {
}

} // verus!
