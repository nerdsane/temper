//! What the steps keep for the search, beside the protocol's own state. Nothing here is a step of
//! the protocol. The steps call it in one line each, so they read as the protocol's conditions and
//! effects: the check bounds, which only make the search finite; the ghost bits a property reads,
//! each set by the step at which its condition is read; the witnesses only a step can see; and the
//! retry bits that liveness judges each client's request by.

use crate::model::ClaimsModel;
use crate::state::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

// ------------------------------------------------------------------ check bounds

impl ClaimsModel {
    /// A check bound, named in every label: one more step of this kind (CRASHES, STEALS, ...) may be taken.
    pub fn bound_left(&self, state: &KernelState, kind: usize) -> bool {
        state.bounded_steps_taken[kind] < self.config.bounded_step_limits[kind]
    }
    /// MAX_LOG, a check bound of safety checks only: this log may still grow.
    pub fn log_bound_left(&self, view_len: Position) -> bool {
        self.checks_liveness() || view_len < self.config.max_log
    }
    /// CLIENT_RETRY's second value: each send is a new key, up to SENDS sends of an item.
    pub fn fresh_send_id(&self, state: &KernelState, next: &mut KernelState, item: WorkItem) -> Option<ClientKey> {
        let used = state.sends_used[item as usize];
        if used >= self.config.max_sends { return None }
        next.sends_used[item as usize] += 1;
        Some(item + 8 * used)
    }
}

pub fn count_bounded_step(next: &mut KernelState, kind: usize) { next.bounded_steps_taken[kind] += 1 }

// ------------------------------------------------------------------ R-21's attempt bit

impl ClaimsModel {
    /// asked[n][a] + 1: every earlier attempt's t, kept as one bit (state.rs), is now older. Under
    /// ATTEMPT_TAKEN = Off no step reads the bit, and it is the proposed S-2(g)'s ghost instead: a taken
    /// answer keeps its bit while the slot still names its actor, since it is then true of this attempt too.
    pub fn mark_earlier_attempts_older(&self, next: &mut KernelState, claim: ClaimId, slot: Slot) {
        let holder_actor = slot.holder_actor();
        let hold_now = self.fold(holder_actor, next.log_of(holder_actor)).hold[slot.index()];
        let reads_only_for_truth = self.config.attempt_taken == AttemptTaken::Off;
        let is_still_true = |named_actor: Actor| reads_only_for_truth && hold_now.claim().is_some_and(|held| held.actor == named_actor);
        next.wire = Set(next.wire.iter().map(|&message| match message {
            Message::ClaimRequest(other, slot, LATEST_ATTEMPT) if other == claim => Message::ClaimRequest(other, slot, OLDER_ATTEMPT),
            Message::ClaimAnswer(other, ClaimResult::Taken(named_actor, LATEST_ATTEMPT)) if other == claim && !is_still_true(named_actor) => {
                reached(StepWitness::LaterAttemptMeetsAnEarlierTakenAnswer);
                Message::ClaimAnswer(other, ClaimResult::Taken(named_actor, OLDER_ATTEMPT))
            }
            message => message,
        }).collect());
        next.wire.0.sort();
        next.wire.0.dedup();
    }
}

// ------------------------------------------------------------------ the rounds of retries liveness judges

impl KernelState {
    pub fn is_still_retried(&self, item: usize) -> bool { self.still_retried & (1 << item) != 0 }
    pub fn is_excused(&self, item: usize) -> bool { self.excused & (1 << item) != 0 }
}

impl ClaimsModel {
    /// Every workload item starts as retried, in liveness checks.
    pub fn all_items_retried(&self) -> u8 {
        if self.checks_liveness() { ((1u16 << self.config.workload.len()) - 1) as u8 } else { 0 }
    }
    /// Liveness checks stop a client's retries once it is answered; in safety checks it sends at any time.
    pub fn client_still_sends(&self, state: &KernelState, item: WorkItem) -> bool {
        !self.checks_liveness() || state.is_still_retried(item as usize)
    }
    /// ROUNDS, a bound of liveness checks: the item's client was answered and has one more round.
    pub fn second_round_may_begin(&self, state: &KernelState, item: WorkItem) -> bool {
        let has_a_round_left = self.config.rounds >= 2 && state.second_round_from[item as usize].is_none();
        self.checks_liveness() && has_a_round_left && self.repeats_are_keyed()
            && !state.is_still_retried(item as usize) && state.now <= self.config.max_time
    }
    /// The workload item this answer answers.
    fn workload_item_of(&self, actor: Actor, key: ClientKey, op: ClientOp) -> Option<usize> {
        if self.repeats_are_keyed() {
            self.config.workload.iter().position(|&request| request == (actor, key, op))
        } else {
            Some((key % 8) as usize)
        }
    }
    /// An answer ends its item's retries, and may excuse it from L-8 (`note_if_answer_breaks_premise`).
    pub fn note_answered_item(&self, next: &mut KernelState, answer: Answer) {
        let (Answer::Receipt(actor, key, op, _) | Answer::Conflict(actor, key, op, _) | Answer::Refused(actor, key, op, _, _)) = answer;
        if let Some(item) = self.workload_item_of(actor, key, op) {
            next.still_retried &= !(1 << item);
            self.note_if_answer_breaks_premise(next, item, answer);
        }
    }
    /// L-8's premise is false for this create: its record exists, or another actor claimed u during
    /// this round of retries (the first round starts with reg's log empty; a second, at length `from`).
    fn note_if_answer_breaks_premise(&self, next: &mut KernelState, item: usize, answer: Answer) {
        let (true, Answer::Conflict(actor, _, ClientOp::Create(Some(value)), reason)) = (self.checks_liveness(), answer) else { return };
        let registry_log = next.log_of(Actor::Registry);
        let from = next.second_round_from.get(item).copied().flatten().map_or(0, |len| (len as usize).min(registry_log.len()));
        let hold_at_round_start = self.fold(Actor::Registry, &registry_log[..from]).hold[value as usize];
        let claimed_this_round = |other: Actor| hold_at_round_start.claim().is_some_and(|claim| claim.actor == other)
            || registry_log[from..].iter().any(|record| matches!(record.op, RecordOp::Claim(claim, Slot::Value(claimed)) if claimed == value && claim.actor == other));
        let premise_broke = reason == ConflictReason::Exists || reason == ConflictReason::Different
            || matches!(reason, ConflictReason::HeldBy(other) if other != actor && claimed_this_round(other));
        if premise_broke { next.excused |= 1 << item }
    }
}

/// A new round of retries until answered, judged on its own by L-2 and L-8.
pub fn begin_second_round(next: &mut KernelState, item: WorkItem) {
    next.still_retried |= 1 << item;
    next.excused &= !(1 << item);
    next.second_round_from[item as usize] = Some(next.log_of(Actor::Registry).len() as u8);
}

// ------------------------------------------------------------------ ghost bits, read by props.rs

pub const CARRIED_CLAIM_NOT_IN_HOLDER_LOG: u8 = 1; // U-3: a record carrying a claim landed while its holder actor's log had no Claim for it
pub const TAKEN_ANSWER_BREAKS_S2D: u8 = 2; // S-2(d): a ClaimAnswer(claim, taken(a2)) was sent that S-2(d) does not allow
pub const HELD_BY_ANSWER_TO_A_KEY_IN_THE_LOG: u8 = 4; // S-2(f): a Conflict(held by a2) answered while a's log held the key, unexpired
pub const REPLY_NAMES_NO_ACCEPTED_RECORD: u8 = 8; // SC-5(b): a granted, abandoned or message reply was sent that names no accepted record
pub const HELD_BY_ANOTHER_NOT_TRUE_OF_ITS_ATTEMPT: u8 = 32; // proposed S-2(g): a Conflict(held by a2) for another actor that was no longer true when its attempt asked
pub const EXISTS_ANSWER_TO_A_KEY_IN_THE_LOG: u8 = 64; // claims-held's S-2(h): a Conflict(exists) answered while a's log held the key, unexpired

impl KernelState {
    pub fn is_broken(&self, condition: u8) -> bool { self.broken_conditions & condition != 0 }
}

/// StoreReceive: U-3 is read when a record carrying a claim lands.
pub fn note_part_landing(state: &KernelState, next: &mut KernelState, record: Record) {
    if let Some((claim, slot)) = record.carried_claim()
        && !state.log_of(slot.holder_actor()).iter().any(|logged| logged.op == RecordOp::Claim(claim, slot))
    {
        next.broken_conditions |= CARRIED_CLAIM_NOT_IN_HOLDER_LOG
    }
}

/// M-3's witness: a Drop lost a GiveUp's reply.
pub fn note_message_dropped(next: &mut KernelState, message: Message) {
    if matches!(message, Message::GiveUpReply(_)) { next.give_up_reply_lost = true }
}

/// M-3's witness: the store took an Apply, and the reply that would have sent its GiveUp's reply was lost.
pub fn note_part_reply_lost(next: &mut KernelState, record: Record) {
    if matches!(record.op, RecordOp::Apply(_)) { next.give_up_reply_lost = true }
}

impl ClaimsModel {
    /// SC-5(b): records, when a reply is sent, whether it names an accepted record.
    pub fn note_whether_reply_names_an_accepted_record(&self, next: &mut KernelState, reply: Message) {
        let names_an_accepted_record = match reply {
            Message::GiveUpReply(give_up) => next.log_of(Actor::Registry).iter().any(|record| record.key == RecordKey::Decide(give_up)),
            Message::ClaimAnswer(claim, ClaimResult::Granted) => self.slots().iter().any(|&slot| {
                next.log_of(slot.holder_actor()).iter().any(|record| record.op == RecordOp::Claim(claim, slot))
            }),
            Message::CheckAnswer(claim, ABANDONED) => next.log_of(claim.actor).iter().any(|record| record.op == RecordOp::Abandon(claim)),
            _ => true,
        };
        if !names_an_accepted_record { next.broken_conditions |= REPLY_NAMES_NO_ACCEPTED_RECORD }
    }

    /// GrantClaim: S-2(d) is read when a `taken` answer is sent, and W-S2d is reached.
    pub fn note_taken_answer(&self, state: &KernelState, next: &mut KernelState, claim: ClaimId, slot: Slot, named_actor: Actor) {
        let holder_actor = slot.holder_actor();
        let in_holder_log = self.fold(holder_actor, state.log_of(holder_actor)).hold[slot.index()];
        let log_names_that_actor = in_holder_log.claim().is_some_and(|logged| logged.actor == named_actor);
        let names_another_actor = named_actor != claim.actor;
        let log_bound_the_slot = matches!(in_holder_log, Hold::Bound(_));
        if !(log_names_that_actor && (names_another_actor || log_bound_the_slot)) { next.broken_conditions |= TAKEN_ANSWER_BREAKS_S2D }
        reached(StepWitness::TakenAnswerSent);
        if !names_another_actor && log_bound_the_slot { reached(StepWitness::TakenAnswerToTheBindingActor) }
    }

    /// GotClaim: W-S2f, the taken branch reached, up to its G-FRESH, for a key already in a's log.
    pub fn note_taken_branch_reached(&self, state: &KernelState, actor: Actor, key: ClientKey, now: ClockTime) {
        if self.seen_unexpired(&self.fold(actor, state.log_of(actor)), RecordKey::Client(key), now).is_some() { reached(StepWitness::TakenBranchForKeyInLog) }
    }

    /// GotClaim: S-2(f) reads whether a's log holds the key, and the proposed S-2(g) whether the taken
    /// answer was still true of this attempt: sent after its request, or naming who the slot still held
    /// when it asked (S-2(d) reads that it was true when sent).
    pub fn note_held_by_answer(&self, state: &KernelState, next: &mut KernelState, claim: ClaimId, named_actor: Actor, attempt_is_latest: bool, now: ClockTime) {
        let actor = claim.actor;
        if self.seen_unexpired(&self.fold(actor, state.log_of(actor)), RecordKey::Client(claim.key), now).is_some() {
            next.broken_conditions |= HELD_BY_ANSWER_TO_A_KEY_IN_THE_LOG
        }
        if named_actor != actor {
            reached(StepWitness::HeldByAnotherAnswered);
            if !attempt_is_latest { next.broken_conditions |= HELD_BY_ANOTHER_NOT_TRUE_OF_ITS_ATTEMPT }
        }
    }
}

// ------------------------------------------------------------------ step witnesses

/// A witness only a step can see, reached when the step takes the branch it names. Reached is kept
/// outside the state, so it adds no states; props.rs lists each with its text.
#[derive(Clone, Copy)]
pub enum StepWitness {
    RepeatAtLaterHolder,
    SecondCopyAfterDecision,
    TakeoverOfRegistryWithPendingClaim,
    GotClaimFallback,
    GotClaimFallbackReceipt,
    GotClaimFallbackNoAnswer,
    TakenBranchForKeyInLog,
    TakenAnswerSent,
    LeaseRanOutWhileHolder,
    ReloadSawLaterEpoch,
    AdoptClearedSentPart,
    TakenAnswerToTheBindingActor,
    HeldByAnotherAnswered,
    SameKeyWithAnotherSlot,
    LatePartLanded,
    RestoreHoldsARecordNoOneRechecked,
    SnapDroppedAStoredRecord,
    LoadHoldsARecordNoOneRechecked,
    LaterAttemptMeetsAnEarlierTakenAnswer,
}

/// The witness ids, in the order of `StepWitness`.
const STEP_WITNESS_IDS: [&str; 19] = ["W-SC3", "W-M1", "W-REGTAKE", "W-FB", "W-FB-RECEIPT", "W-FB-NONE", "W-S2f", "W-S2d", "W-LS1", "W-RELOAD", "W-F4", "W-S2d-SELF", "W-S2g", "W-U2-SLOT", "W-LATE", "W-RESTORED", "W-DROPPED", "W-LOAD-UNCHECKED", "W-R21"];
static STEP_WITNESS_REACHED: [AtomicBool; 19] = [const { AtomicBool::new(false) }; 19];

pub fn reached(witness: StepWitness) { STEP_WITNESS_REACHED[witness as usize].store(true, Relaxed) }

/// Whether some step in this run reached the witness with this id.
pub fn step_witness_was_reached(id: &str) -> bool {
    STEP_WITNESS_IDS.iter().position(|&known| known == id).is_some_and(|index| STEP_WITNESS_REACHED[index].load(Relaxed))
}

/// claims-held, S-2(h) (plant round 2's CL-4): a Conflict(exists) is read when it is answered, against a's log
/// as it is (restore(a)), not the answering node's view: S-COMMIT-03, "a repeat that matches all three returns
/// the first receipt ... before any check", and S-COMMIT-04, "(a repeat of the same create is answered by
/// S-COMMIT-03)". So an exists conflict answered for a key whose move a's log holds, unexpired at the answering
/// node's clock, is a repeat refused by a check it should have come before.
impl ClaimsModel {
    pub fn note_exists_answer(&self, state: &KernelState, next: &mut KernelState, actor: Actor, key: ClientKey, now: ClockTime) {
        if self.seen_unexpired(&self.fold(actor, state.log_of(actor)), RecordKey::Client(key), now).is_some() {
            next.broken_conditions |= EXISTS_ANSWER_TO_A_KEY_IN_THE_LOG
        }
    }
}

/// Request, and in claims-held GotClaim too (plant round 2's CL-4): W-SC3, the first receipt given by a holder
/// whose epoch is later than the record's, wherever a repeat gets its first receipt.
pub fn note_repeat_answered(state: &KernelState, actor: Actor, position: Position, holder_epoch: Epoch) {
    if state.log_of(actor).get(position as usize).is_some_and(|record| holder_epoch > record.epoch) { reached(StepWitness::RepeatAtLaterHolder) }
}

/// Request: W-U2-SLOT, one key sent with another slot at the same epoch and position, while the wire
/// still holds the first attempt's request or answer (section 6: U-2's second witness).
pub fn note_same_key_with_another_slot(state: &KernelState, claim: ClaimId, slot: Slot) {
    let same_attempt_place = |other: ClaimId| (other.actor, other.key, other.epoch, other.position) == (claim.actor, claim.key, claim.epoch, claim.position);
    let another_slot_was_asked = state.wire.iter().any(|message| match *message {
        Message::ClaimRequest(other, other_slot, _) => same_attempt_place(other) && other_slot != slot,
        Message::ClaimAnswer(other, _) => same_attempt_place(other) && other.slot != claim.slot,
        _ => false,
    });
    if another_slot_was_asked { reached(StepWitness::SameKeyWithAnotherSlot) }
}

/// StoreReceive under FENCE's second value: W-LATE, a part lands after its epoch has passed; W-DROPPED,
/// a Snap lands whose list is shorter than the restore it replaces.
pub fn note_part_landing_in_its_area(state: &KernelState, actor: Actor, epoch: Epoch, record: Record) {
    if epoch < state.store_of(actor).epoch { reached(StepWitness::LatePartLanded) }
    if let RecordOp::Snap(_, length) = record.op
        && (length as usize) < state.log_of(actor).len()
    {
        reached(StepWitness::SnapDroppedAStoredRecord)
    }
}

/// Recover under FENCE's second value: W-RESTORED, the list a new owner restores holds a record whose
/// own Recheck never passed, so no one was told of it.
pub fn note_restored_records_no_one_rechecked(state: &KernelState, actor: Actor) {
    if state.log_of(actor).iter().any(|record| !state.rechecked.contains(&(actor, record.key))) {
        reached(StepWitness::RestoreHoldsARecordNoOneRechecked)
    }
}

/// Reload: W-RELOAD, a holder whose epoch has passed loads a view holding a later epoch's record;
/// W-LOAD-UNCHECKED, under FENCE's second value, that view holds a record whose Recheck never passed.
pub fn note_reload(state: &KernelState, actor: Actor, holder_epoch: Epoch) {
    let log = state.log_of(actor);
    if log.iter().any(|record| record.epoch > holder_epoch) { reached(StepWitness::ReloadSawLaterEpoch) }
    if !state.store_of(actor).areas.is_empty() && log.iter().any(|record| !state.rechecked.contains(&(actor, record.key))) {
        reached(StepWitness::LoadHoldsARecordNoOneRechecked)
    }
}

impl ClaimsModel {
    /// Acquire, AcquireAll: W-REGTAKE, a takeover of reg while a claim is pending there.
    pub fn note_registry_takeover(&self, state: &KernelState) {
        let hold = self.fold(Actor::Registry, state.log_of(Actor::Registry)).hold;
        if hold.iter().any(|hold| matches!(hold, Hold::Claimed(_))) { reached(StepWitness::TakeoverOfRegistryWithPendingClaim) }
    }
    /// Lapse: W-LS1, a node's lease ran out while it is still Holder.
    pub fn note_lease_lapsing(&self, state: &KernelState, node: Node) {
        if self.config.actors.iter().any(|&actor| self.is_holder(state, node, actor)) { reached(StepWitness::LeaseRanOutWhileHolder) }
    }
}
