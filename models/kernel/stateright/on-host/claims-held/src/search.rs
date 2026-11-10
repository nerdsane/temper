//! What Stateright needs in order to search the model, and nothing the protocol says: the start
//! states, the list of steps to try, the removal of what no later step can use, the symmetry over
//! nodes, the test for the end of a run, and the wiring of the properties into the checker.

use crate::model::{ClaimsModel, Step};
use crate::props::{DIAGNOSTICS, GOALS, GOAL_WITNESS_IDS, PROPERTIES, WITNESSES, run_had_a_crash_or_steal};
use crate::state::*;
use stateright::Property;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

impl ClaimsModel {
    pub fn clock_offsets(&self) -> Vec<ClockTime> {
        if self.config.window.is_some() { (-self.config.skew..=self.config.skew).collect() } else { vec![0] }
    }

    /// 3.9, reduced (README, reduction 12): every assignment of actors to holders at epoch 1
    /// (Raft: one leader for all of them), under every assignment of clock offsets to nodes.
    pub fn start_states(&self) -> Vec<KernelState> {
        let config = &self.config;
        let blank = KernelState {
            store: vec![ActorInStore::default(); 4],
            nodes: vec![NodeState { up: true, leased: true, clock_offset: 0, actors: [NodeActor::default(); 4] }; config.nodes as usize],
            wire: Set::default(),
            now: 0,
            answers: Set::default(),
            still_retried: self.all_items_retried(),
            excused: 0,
            second_round_from: [None; 3],
            sends_used: [0; 6],
            bounded_steps_taken: [0; 7],
            broken_conditions: 0,
            give_up_reply_lost: false,
            rechecked: Set::default(),
        };
        let mut starts = vec![blank.clone()];
        if config.start_held {
            starts = vec![];
            let is_raft = config.log_design == LogDesign::Raft;
            let node_count = config.nodes as u32;
            let assignments = if is_raft { node_count } else { node_count.pow(config.actors.len() as u32) };
            for assignment in 0..assignments {
                let mut start = blank.clone();
                for (digit, &actor) in config.actors.iter().enumerate() {
                    let holder = if is_raft { assignment } else { (assignment / node_count.pow(digit as u32)) % node_count } as Node;
                    let in_store = &mut start.store[actor.index()];
                    in_store.epoch = 1;
                    in_store.owner = Some(holder);
                    if config.records_start_open && matches!(actor, Actor::G | Actor::B) {
                        let create = RecordOp::Client(ClientOp::Create(None), None);
                        in_store.log.push(Record { epoch: 1, key: RecordKey::Client(255), op: create, at: 0, under_lease: true });
                        if self.fences_at_the_reply() { start.rechecked.insert((actor, RecordKey::Client(255))) }
                    }
                    let in_store = &mut start.store[actor.index()];
                    let view_area = if self.fences_at_the_reply() { 1 } else { 0 };
                    if self.fences_at_the_reply() { // the epoch's Snap, and what it was recovered to
                        let snap = Record { epoch: 1, key: RecordKey::Snap(1), op: RecordOp::Snap(0, 0), at: 0, under_lease: true };
                        let mut records = vec![snap];
                        records.extend_from_slice(&in_store.log);
                        in_store.areas = vec![StoreArea { epoch: 1, records }];
                    }
                    let view_len = in_store.log.len() as Position;
                    start.nodes[holder as usize].actors[actor.index()] = NodeActor { role: Role::Holder, epoch: 1, view_len, view_area, ..NodeActor::default() };
                }
                starts.push(start);
            }
        }
        let mut states = vec![];
        for start in starts {
            let mut offset_lists: Vec<Vec<ClockTime>> = vec![vec![]];
            for _ in 0..config.nodes {
                offset_lists = offset_lists.into_iter().flat_map(|list| {
                    self.clock_offsets().into_iter().map(move |offset| {
                        let mut longer = list.clone();
                        longer.push(offset);
                        longer
                    })
                }).collect();
            }
            for offsets in offset_lists {
                let mut state = start.clone();
                for (node, &offset) in offsets.iter().enumerate() { state.nodes[node].clock_offset = offset }
                states.push(state);
            }
        }
        states
    }

    /// Every step to try from this state. The order is part of how a search runs and a run replays.
    pub fn possible_steps(&self, state: &KernelState, steps: &mut Vec<Step>) {
        let config = &self.config;
        let workload_items = 0..config.workload.len() as WorkItem;
        for node in 0..config.nodes {
            for item in workload_items.clone() { steps.push(Step::Request(node, item)) }
            for &actor in &config.actors {
                steps.extend([
                    Step::Sync(node, actor),
                    Step::Acquire(node, actor),
                    Step::Recover(node, actor, None),
                    Step::ClaimResend(node, actor),
                    Step::Deliver(node, actor),
                    Step::Adopt(node, actor, false),
                    Step::Adopt(node, actor, true),
                    Step::Reload(node, actor),
                ]);
                if self.has_a_recover_tail() {
                    for &message in state.wire.iter() {
                        if matches!(message, Message::Append(_, part_actor, ..) if part_actor == actor) {
                            steps.push(Step::Recover(node, actor, Some(message)))
                        }
                    }
                }
            }
            steps.push(Step::AcquireAll(node));
            for slot in self.slots() { steps.push(Step::AskCheck(node, slot)) }
            steps.extend([Step::Crash(node), Step::Lapse(node), Step::Renew(node)]);
            for offset in self.clock_offsets() { steps.extend([Step::Restart(node, offset), Step::Skew(node, offset)]) }
            for &message in state.wire.iter() {
                match message {
                    Message::ClaimRequest(..) => steps.push(Step::GrantClaim(node, message)),
                    Message::ClaimAnswer(..) => steps.push(Step::GotClaim(node, message)),
                    Message::Check(_) => steps.push(Step::AnswerCheck(node, message)),
                    Message::CheckAnswer(..) => {
                        for slot in self.slots() { steps.push(Step::SettleClaim(node, slot, message)) }
                    }
                    Message::GiveUp(_) => steps.push(Step::Receive(node, message)),
                    Message::GiveUpReply(_) => steps.push(Step::ReceiveReply(node, message)),
                    Message::Append(..) => {}
                }
            }
        }
        for &message in state.wire.iter() {
            if matches!(message, Message::Append(..)) {
                steps.push(Step::StoreReceive(message, true));
                if !self.fences_at_the_reply() { steps.push(Step::StoreReceive(message, false)) }
            }
            steps.push(Step::Drop(message));
        }
        if self.fences_at_the_reply() {
            for node in 0..config.nodes {
                for &actor in &config.actors { steps.push(Step::Recheck(node, actor)) }
            }
        }
        steps.push(Step::Tick);
        if config.rounds > 1 {
            for item in workload_items { steps.push(Step::Retry(item)) }
        }
    }

    /// The state a step leads to, once what no later step can use is removed; None if the step is
    /// not enabled or changes nothing.
    pub fn state_after(&self, state: &KernelState, step: Step) -> Option<KernelState> {
        let mut next = self.take_step(state, step)?;
        self.remove_what_no_step_can_use(&mut next);
        (next != *state).then_some(next)
    }

    /// Reductions, each argued in README.md: a part whose position is filled, or (with no
    /// recoverTail) whose epoch is passed, can never land or be staged again; a ClaimAnswer whose
    /// attempt's epoch no node holds can never meet its pending claim; a ClaimRequest already decided
    /// in the holder actor's log, for such an attempt, only brings such a ClaimAnswer; a Check or
    /// CheckAnswer for a claim the holder actor's log has settled, and a GiveUp or GiveUpReply once
    /// its sender's log has its outcome, can lead only to a refused append by a node whose epoch has
    /// passed; a Follower's or a down node's unread fields are cleared.
    ///
    /// Under FENCE's second value a part in an area a later Snap has passed can land nowhere a restore
    /// reads. A restore can still lose its tail while a later epoch has stored no Snap yet, so only a
    /// log whose restored area is its current epoch's counts as having a record for good.
    pub fn remove_what_no_step_can_use(&self, next: &mut KernelState) {
        let fences_at_the_reply = self.fences_at_the_reply();
        let is_sealed_design = self.config.log_design == LogDesign::PerNodeLogSealed;
        // The attempt can still meet a ClaimAnswer: some node of its epoch has it pending, or is still
        // at its position, where Request makes the same claim id again.
        let attempt_is_live = |claim: ClaimId| next.nodes.iter().any(|node| {
            let node_actor = node.actors[claim.actor.index()];
            node.up && node_actor.role != Role::Follower && node_actor.epoch == claim.epoch
                && (node_actor.pending_claim.is_some_and(|pending| pending.claim == claim) || node_actor.view_len == claim.position)
        });
        let log_is_final = |actor: Actor| !fences_at_the_reply || next.store_of(actor).restored_area() == next.store_of(actor).epoch;
        let log_has_key = |actor: Actor, key: RecordKey| log_is_final(actor) && next.log_of(actor).iter().any(|record| record.key == key);
        let holds: Vec<(Slot, Hold)> = self.slots().iter().map(|&slot| {
            let holder_actor = slot.holder_actor();
            (slot, self.fold(holder_actor, next.log_of(holder_actor)).hold[slot.index()])
        }).collect();
        // Settled: the claim's own slot, in its holder actor's log, no longer holds it as claimed.
        let claim_is_settled = |claim: ClaimId| holds.iter().any(|&(slot, hold)| {
            hold != Hold::Claimed(claim) && log_is_final(slot.holder_actor()) && next.log_of(slot.holder_actor()).iter().any(|record| record.op == RecordOp::Claim(claim, slot))
        });
        let give_up_has_ended = |give_up: GiveUpId| log_has_key(give_up.from, RecordKey::Outcome(give_up));
        let makes_acquire_fair = self.config.takeover == Takeover::WhenNextNeeded; // a GiveUp, ClaimRequest or Check makes Acquire fair
        let keep: Vec<bool> = next.wire.iter().map(|message| match *message {
            Message::Append(_, actor, epoch, position, record) if fences_at_the_reply => {
                epoch >= next.store_of(actor).restored_area() && self.part_fills_next_place_of_its_area(next, actor, epoch, position, record)
            }
            Message::Append(_, actor, epoch, position, _) => {
                position as usize == next.log_of(actor).len() && !(is_sealed_design && epoch < next.store_of(actor).epoch)
            }
            Message::ClaimAnswer(_, ClaimResult::Taken(_, OLDER_ATTEMPT)) if self.config.attempt_taken == AttemptTaken::On => false, // an older attempt's taken answer: no GotClaim takes it (R-21)
            Message::ClaimAnswer(claim, _) => attempt_is_live(claim),
            Message::ClaimRequest(claim, slot, _) => {
                makes_acquire_fair || attempt_is_live(claim) || !log_has_key(slot.holder_actor(), RecordKey::Claim(claim))
            }
            Message::Check(claim) => makes_acquire_fair || !claim_is_settled(claim),
            Message::CheckAnswer(claim, _) => !claim_is_settled(claim),
            Message::GiveUp(give_up) => makes_acquire_fair || !give_up_has_ended(give_up),
            Message::GiveUpReply(give_up) => !give_up_has_ended(give_up),
        }).collect();
        let mut keep_next = keep.iter();
        next.wire.0.retain(|_| *keep_next.next().unwrap());
        if fences_at_the_reply { self.remove_area_records_nothing_reads(next) }
        for node in next.nodes.iter_mut() {
            if !node.up { node.clock_offset = 0 }
            for node_actor in node.actors.iter_mut() {
                if node_actor.role == Role::Follower { *node_actor = NodeActor::default() }
            }
        }
    }

    /// Under FENCE's second value: a record of a passed area that no Snap's list, no node's view and no
    /// part on the wire reaches can never be read again, so two states that differ only in it are one.
    fn remove_area_records_nothing_reads(&self, next: &mut KernelState) {
        for &actor in &self.config.actors {
            let in_store = next.store_of(actor);
            let restored_area = in_store.restored_area();
            let mut lists_still_read: Vec<(Epoch, Position)> = vec![];
            for node in &next.nodes {
                let node_actor = node.actors[actor.index()];
                if node.up && node_actor.role != Role::Follower { lists_still_read.push((node_actor.view_area, node_actor.view_len)) }
                if let Some(Inflight { record: Record { op: RecordOp::Snap(area, length), .. }, .. }) = node_actor.inflight { lists_still_read.push((area, length)) }
            }
            for message in next.wire.iter() {
                if let Message::Append(_, part_actor, _, _, Record { op: RecordOp::Snap(area, length), .. }) = *message && part_actor == actor {
                    lists_still_read.push((area, length))
                }
            }
            if let Some(RecordOp::Snap(area, length)) = in_store.area(restored_area).first().map(|record| record.op) { lists_still_read.push((area, length)) }
            let mut records_read: Vec<(Epoch, usize)> = vec![];
            while let Some((area, length)) = lists_still_read.pop() {
                let records = in_store.area(area);
                let Some(RecordOp::Snap(earlier_area, carried)) = records.first().map(|record| record.op) else { continue };
                let count = 1 + (length as usize).saturating_sub(carried as usize);
                records_read.push((area, count));
                lists_still_read.push((earlier_area, carried));
            }
            let in_store = &mut next.store[actor.index()];
            in_store.areas.retain_mut(|area| {
                if area.epoch >= restored_area { return true }
                let count = records_read.iter().filter(|read| read.0 == area.epoch).map(|read| read.1).max().unwrap_or(0);
                area.records.truncate(count);
                count > 0
            });
        }
    }

    /// No step is enabled but, perhaps, a client's second round (Retry): the client need not send again,
    /// so such a state ends a run too, and the first round is judged there.
    pub fn run_ends_at(&self, state: &KernelState) -> bool {
        let mut steps = Vec::new();
        self.possible_steps(state, &mut steps);
        steps.into_iter().all(|step| matches!(step, Step::Retry(_)) || self.state_after(state, step).is_none())
    }
}

/// Symmetry over nodes: nodes are renamed in an order read off their own state.
pub fn representative(state: &KernelState) -> KernelState {
    let node_count = state.nodes.len();
    let mut old_names: Vec<usize> = (0..node_count).collect();
    old_names.sort_by_key(|&name| {
        let node = &state.nodes[name];
        (node.up, node.leased, node.clock_offset, node.actors.map(|node_actor| (
            node_actor.role,
            node_actor.epoch,
            (node_actor.view_len, node_actor.view_area),
            node_actor.inflight.map(|inflight| (inflight.position, inflight.record.epoch, inflight.record.key, inflight.record.op)),
            node_actor.pending_claim,
        )))
    });
    let mut new_name_of = vec![0u8; node_count];
    for (new_name, &old_name) in old_names.iter().enumerate() { new_name_of[old_name] = new_name as Node }
    let mut renamed = state.clone();
    for (old_name, node) in state.nodes.iter().enumerate() { renamed.nodes[new_name_of[old_name] as usize] = node.clone() }
    for in_store in renamed.store.iter_mut() { in_store.owner = in_store.owner.map(|owner| new_name_of[owner as usize]) }
    let mut wire: Vec<Message> = state.wire.iter().map(|&message| match message {
        Message::Append(sender, actor, epoch, position, record) => Message::Append(new_name_of[sender as usize], actor, epoch, position, record),
        message => message,
    }).collect();
    wire.sort();
    renamed.wire = Set(wire);
    renamed
}

impl stateright::Model for ClaimsModel {
    type State = KernelState;
    type Action = Step;
    fn init_states(&self) -> Vec<KernelState> { self.start_states() }
    fn actions(&self, state: &KernelState, steps: &mut Vec<Step>) { self.possible_steps(state, steps) }
    fn next_state(&self, state: &KernelState, step: Step) -> Option<KernelState> { self.state_after(state, step) }
    fn properties(&self) -> Vec<Property<Self>> { stateright_properties(self) }
}

// ------------------------------------------------------------------ the properties, wired into Stateright

type StateTest = fn(&ClaimsModel, &KernelState) -> bool;

/// One state's end-of-run test, kept for the properties that ask for it in turn.
fn run_ends_at_remembered(model: &ClaimsModel, state: &KernelState) -> bool {
    use std::hash::{DefaultHasher, Hash, Hasher};
    thread_local! { static LAST_ANSWER: std::cell::Cell<(u64, bool)> = const { std::cell::Cell::new((0, false)) }; }
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    let fingerprint = hasher.finish();
    LAST_ANSWER.with(|last| {
        let (last_fingerprint, last_answer) = last.get();
        if last_fingerprint == fingerprint { return last_answer }
        let answer = model.run_ends_at(state);
        last.set((fingerprint, answer));
        answer
    })
}

/// Quiescence: every state with no enabled step meets the goal.
fn goal_holds_where_a_run_ends<const GOAL: usize>(model: &ClaimsModel, state: &KernelState) -> bool {
    (GOALS[GOAL].goal)(model, state) || !run_ends_at_remembered(model, state)
}
/// The goal's witness: a run with a crash or a steal ends with the goal met.
fn goal_met_where_a_faulty_run_ends<const GOAL: usize>(model: &ClaimsModel, state: &KernelState) -> bool {
    run_had_a_crash_or_steal(state) && (GOALS[GOAL].goal)(model, state) && (GOALS[GOAL].ending)(model, state) && run_ends_at_remembered(model, state)
}

macro_rules! one_for_each { ($function:ident, $($index:literal)*) => { [$($function::<$index>),*] } }
const GOAL_TESTS: [StateTest; 7] = one_for_each!(goal_holds_where_a_run_ends, 0 1 2 3 4 5 6);
const GOAL_WITNESS_TESTS: [StateTest; 7] = one_for_each!(goal_met_where_a_faulty_run_ends, 0 1 2 3 4 5 6);

/// The test at this index: PROPERTIES, then DIAGNOSTICS, then GOAL_TESTS.
fn test_at(index: usize) -> StateTest {
    let (properties, diagnostics) = (PROPERTIES.len(), DIAGNOSTICS.len());
    if index < properties {
        PROPERTIES[index].holds
    } else if index < properties + diagnostics {
        DIAGNOSTICS[index - properties].holds
    } else {
        GOAL_TESTS[index - properties - diagnostics]
    }
}

static ALREADY_FAILED: [AtomicBool; 36] = [const { AtomicBool::new(false) }; 36];
// claims-held added U-5 and S-2(h), so the table is two longer than ../claims's; the build says if it is too short
const _: () = assert!(PROPERTIES.len() + DIAGNOSTICS.len() + GOAL_TESTS.len() <= 36);

/// Stateright keeps the last failing path it meets; each property reports only its first failure,
/// so the printed run is the first found (with BFS on one thread, a shortest one).
fn fails_only_once<const INDEX: usize>(model: &ClaimsModel, state: &KernelState) -> bool {
    if ALREADY_FAILED[INDEX].load(Relaxed) || (test_at(INDEX))(model, state) { return true }
    ALREADY_FAILED[INDEX].store(true, Relaxed);
    false
}
const FIRST_FAILURE_TESTS: [StateTest; 36] =
    one_for_each!(fails_only_once, 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35);

/// The properties and witnesses a run asks Stateright to check, by which question it asks.
fn stateright_properties(model: &ClaimsModel) -> Vec<Property<ClaimsModel>> {
    let mut checked = vec![];
    let tests_before_goals = PROPERTIES.len() + DIAGNOSTICS.len();
    if model.config.check == CheckKind::Safety {
        for (index, property) in PROPERTIES.iter().chain(DIAGNOSTICS).enumerate().filter(|(_, property)| (property.applies)(model)) {
            checked.push(Property::always(property.id, FIRST_FAILURE_TESTS[index]))
        }
        for witness in WITNESSES.iter().filter(|witness| (witness.applies)(model)) {
            if let Some(reached_at) = witness.reached_at { checked.push(Property::sometimes(witness.id, reached_at)) }
        }
    } else {
        for (index, goal) in GOALS.iter().enumerate() {
            if (goal.applies)(model) {
                checked.push(Property::always(goal.id, FIRST_FAILURE_TESTS[tests_before_goals + index]));
                checked.push(Property::sometimes(GOAL_WITNESS_IDS[index], GOAL_WITNESS_TESTS[index]));
            }
        }
    }
    checked
}
