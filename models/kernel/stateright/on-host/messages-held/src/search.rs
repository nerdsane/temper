//! Search machinery: what the checker needs and the protocol does not say. Nothing here
//! decides what a step may do, except the marked pruning of R14 and R15, which RESULTS.md
//! argues loses no behaviour.
//!
//! messages-held (plant round 2's MF-2): a merge that is sound only because of a rule asks the step
//! that keeps the rule, on a copy of the state, whether it would let through what the merge throws
//! away (section 3b), so the merge rests on what the step does, not on what it is meant to do: a
//! plant of the rule, in its definition in steps.rs or at its call in the step, takes the merge out
//! with it, and the plant acts. R13, R18, R15 and R11's drop of a cut-off part rest on G-RECHECK, and
//! ask Recheck; R11's drop of a part whose position is filled rests on G-POS, and asks StoreReceive.
//! With both rules in, each step refuses exactly what its merge throws away, so each merge fires
//! where it fired before and every state count with no plant is the original's.
//!
//! 1. Which steps the search tries, and what a transition is.
//! 2. State identity: which fields make two states one state.
//! 3. Canonical form (R11 to R14), run after every step.
//! 4. Pruning read inside the steps (R14, R15).
//! 5. Node symmetry (R17).
//! 6. Ghost bookkeeping: what only witnesses and second-value promises read.

use crate::config::*;
use crate::properties;
use crate::records::*;
use crate::state::*;
use crate::steps::Step;
use std::hash::{Hash, Hasher};

// ------------------------------------------------------------ 1. the steps the search tries

impl MessagesModel {
    /// Every step that might be enabled in `state`, in a fixed order: section 4's "choose",
    /// written out. `take_step` then tests each one's guards.
    pub fn candidate_steps(&self, state: &KernelState, steps: &mut Vec<Step>) {
        use Step::*;
        let config = &self.config;
        let raft = config.log_design_applies(LogDesign::Raft);
        let recover_tail_acts = config.log_design_applies(LogDesign::ZoneFollowers) || raft;
        let rechecks = config.holder_rechecks_before_reply();
        for node in 0..config.nodes {
            steps.extend((0..config.workload.len() as u8).map(|key| Request(node, key)));
            steps.extend([Adopt(node), Poll(node)]);
            if raft {
                steps.push(AcquireAll(node));
            }
            for &actor in &self.actors {
                steps.push(Sync(node, actor));
                if !raft {
                    steps.push(Acquire(node, actor));
                }
                steps.extend([Recover(node, actor, None), Reload(node, actor)]);
                if rechecks {
                    steps.push(Recheck(node, actor));
                }
                if recover_tail_acts {
                    let parts_of_actor = state.wire.iter().filter(|entry| matches!(entry, WireEntry::Append { actor: a, .. } if *a == actor));
                    steps.extend(parts_of_actor.map(|&part| Recover(node, actor, Some(part))));
                }
                if config.snapshots && self.receivers.contains(&actor) {
                    steps.extend((1..=state.actor_on(node, actor).view.length).map(|position| Snapshot(node, actor, position)));
                }
            }
            if self.is_holder(state, node, SENDER) {
                let view = state.store(SENDER).records_of(state.actor_on(node, SENDER).view);
                for (position, record) in view.iter().enumerate() {
                    if let Operation::Client(key) = record.operation
                        && config.workload[key as usize].receiver().is_some()
                    {
                        let id = MessageId { key, commit_position: position as Position };
                        steps.extend([Deliver(node, id), EndUnknown(node, id)]);
                    }
                }
            }
            if config.at_most_once() {
                steps.extend(self.view(state, node, SENDER).resend_armings.iter().map(|armed| StartFire(node, armed.position)));
            }
            steps.push(Crash(node));
            for offset in -config.skew..=config.skew {
                steps.extend([Restart(node, offset), Skew(node, offset)]);
            }
        }
        for &entry in &state.wire {
            match entry {
                WireEntry::Append { .. } => {
                    steps.push(StoreReceive { part: entry, reply_delivered: true });
                    if !rechecks {
                        steps.push(StoreReceive { part: entry, reply_delivered: false });
                    }
                }
                WireEntry::Message(message) => {
                    steps.extend((0..config.nodes).map(|node| Receive(node, config.receiver_of(message.id), message)))
                }
                WireEntry::Reply(message, outcome) => steps.extend((0..config.nodes).map(|node| ReceiveReply(node, message, outcome))),
            }
            steps.push(Drop(entry));
        }
        steps.extend(self.receivers.iter().map(|&actor| Compact(actor)));
        steps.extend([RequestChange, CommitChange, Tick, DeployOther]);
    }

    /// A step that changes nothing is a stutter, so it is not a transition.
    pub fn next_state(&self, state: &KernelState, step: Step) -> Option<KernelState> {
        self.take_step(state, step).filter(|next| next != state)
    }

    pub fn no_step_enabled(&self, state: &KernelState) -> bool {
        let mut steps = Vec::new();
        self.candidate_steps(state, &mut steps);
        steps.into_iter().all(|step| self.next_state(state, step).is_none())
    }
}

// ------------------------------------------------------------ 2. state identity

impl KernelState {
    /// What makes two states one state for the search. The witness ghost is left out unless
    /// WITNESS=exact, so it can only make a witness look unreached, never reached when it was
    /// not.
    fn identity(&self) -> impl Eq + Hash + '_ {
        let counters_and_promises = (
            self.crashes,
            self.steals,
            self.drops,
            self.skews,
            self.deploys,
            &self.kernel_sends,
            self.change_confirmed_at,
            self.change_requested,
            self.wire_violations,
            self.unknown_journaled,
            self.decided_after_unknown,
        );
        let real_epochs =
            if self.witness_ghost_in_identity || self.real_epochs_in_identity { self.witness.real_epochs } else { [0; 3] };
        let ghost = &self.witness;
        // granted_at too: ANSWERED_AFTER_TAKEOVER reads it, so with events in identity it must be (or counts vary)
        let witness = self.witness_ghost_in_identity.then_some((ghost.events, ghost.replies_lost, ghost.delivered, ghost.granted_at, ghost.decisions_cut));
        (self.now, self.control_version, self.other_app_version, &self.stores, &self.nodes, &self.wire, counters_and_promises, witness, real_epochs)
    }
}

impl PartialEq for KernelState {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}
impl Eq for KernelState {}
impl Hash for KernelState {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        self.identity().hash(hasher)
    }
}

// ------------------------------------------------------------ 3. canonical form (R11 to R14)

/// R12: an actor's epochs are kept as stale (1) or current (2).
const STALE_EPOCH: Epoch = 1;
const CURRENT_EPOCH: Epoch = 2;

/// R13's in-flight part that can never be confirmed: Sync only drops it.
const NEVER_CONFIRMED_PART: InFlightPart = InFlightPart {
    position: Position::MAX,
    record: Record { key: Key::Client(0), operation: Operation::Client(0), at: 0, control_position: 0 },
};

impl MessagesModel {
    /// What every step ends with. The wire properties first see what the step added (S-2m,
    /// M-4), then the state takes its canonical form, which drops or merges what no step reads.
    pub fn finish_step(&self, mut next: KernelState) -> KernelState {
        next.wire_violations |= properties::wire_violations(self, &next);
        if self.config.every_reply_and_send_rechecks() {
            forget_what_a_later_snap_cut_off(self, &mut next);
        }
        self.drop_dead_wire_entries(&mut next);
        if self.config.holder_rechecks_before_reply() {
            relabel_epochs_by_rank(self, &mut next);
        } else {
            relabel_epochs_stale_or_current(&mut next);
        }
        next.wire.sort();
        next.wire.dedup();
        self.clear_unread_node_fields(&mut next);
        next
    }

    /// R11: drops wire entries no step can use.
    fn drop_dead_wire_entries(&self, state: &mut KernelState) {
        let config = &self.config;
        let (sealed, rechecks) = (config.log_design_applies(LogDesign::PerNodeLogSealed), config.holder_rechecks_before_reply());
        // an outcome the next restore may still lose ends nothing yet
        let ended: Vec<MessageId> = if state.store(SENDER).history_is_settled() {
            self.fold(state.log_of(SENDER)).outbox.iter().filter(|entry| entry.outcome.is_some()).map(|entry| entry.message.id).collect()
        } else {
            vec![]
        };
        let now = state.now;
        // MF-2: a filled position never lands again only while G-POS holds, and a cut-off area's part is
        // confirmed only past G-RECHECK, so R11 asks StoreReceive and Recheck (section 3b)
        let (store_takes, let_through) = if rechecks { (self.parts_the_store_would_take(state), self.epochs_recheck_lets_through(state)) } else { (vec![], vec![]) };
        let KernelState { stores, wire, .. } = state;
        wire.retain(|entry| match *entry {
            // a part no step can use: its position is filled, or it is fenced and nothing finds it
            WireEntry::Append { actor, epoch, position, record, .. } if rechecks => {
                let store = &stores[actor as usize];
                let position_is_free = match (record.operation, store.area(epoch)) {
                    (Operation::Snap(_), area) => area.is_none(),
                    (_, area) => area.is_none_or(|area| position as usize >= area.records.len()),
                };
                let can_still_land = position_is_free || store_takes.contains(entry);
                can_still_land && !(store.is_cut_off(epoch) && !let_through.contains(&(actor, epoch)))
            }
            WireEntry::Append { actor, epoch, position, .. } => {
                let store = &stores[actor as usize];
                position as usize >= store.log.len() && !(sealed && epoch < store.epoch)
            }
            // no clock can come back under the bound, so neither Receive nor Deliver reads it
            WireEntry::Message(message) => config.message_bound.is_none_or(|bound| now - config.skew < message.at + bound),
            // its message ended in the store, so no ReceiveReply can stage from it
            WireEntry::Reply(message, _) => !ended.contains(&message.id),
        });
    }

    /// R14: times no step reads are 0. R2: unread fields of Followers are cleared.
    fn clear_unread_node_fields(&self, state: &mut KernelState) {
        let no_step_reads_clocks = !self.config.reads_clocks();
        for node in state.nodes.iter_mut() {
            if !node.up || no_step_reads_clocks {
                (node.clock_offset, node.last_poll) = (0, 0);
            }
            for local in node.actors.iter_mut().filter(|local| local.role == Role::Follower) {
                *local = ActorOnNode::FOLLOWER;
            }
        }
    }
}

/// R12: epochs meet only in = and <, and only the current one can land, so each actor's epochs
/// are kept as stale or current.
fn relabel_epochs_stale_or_current(state: &mut KernelState) {
    for actor_index in 0..3 {
        let (current, log_length) = (state.stores[actor_index].epoch, state.stores[actor_index].log.len());
        if current == 0 {
            continue;
        }
        let relabelled = |epoch: Epoch| if epoch == current { CURRENT_EPOCH } else { STALE_EPOCH };
        state.stores[actor_index].epoch = CURRENT_EPOCH;
        let actor_on_nodes = state.nodes.iter_mut().map(|node| &mut node.actors[actor_index]);
        for local in actor_on_nodes.filter(|local| local.is_recovering_or_holder()) {
            local.epoch = relabelled(local.epoch);
            // R13: a stale holder's part that had not landed when its epoch moved never
            // will, and no record of a later epoch is it, so Sync can only drop it.
            if local.epoch == STALE_EPOCH && local.in_flight.is_some_and(|part| part.position as usize >= log_length) {
                local.in_flight = Some(NEVER_CONFIRMED_PART);
            }
        }
        for entry in state.wire.iter_mut() {
            if let WireEntry::Append { actor, epoch, .. } = entry
                && *actor as usize == actor_index
            {
                *epoch = relabelled(*epoch);
            }
        }
    }
}

/// R12 under FENCE's second value: a restore reads which area has the highest epoch, so the order
/// of epochs counts and their numbers do not. Each actor's epochs in use are renumbered from 1.
fn relabel_epochs_by_rank(model: &MessagesModel, state: &mut KernelState) {
    for actor_index in 0..3 {
        // R13 rests on G-RECHECK, so it asks Recheck about each stale node with a part (MF-2, section 3b)
        let let_through: Vec<bool> = (0..state.nodes.len())
            .map(|node| {
                let local = state.nodes[node].actors[actor_index];
                let is_stale_with_a_part = local.is_recovering_or_holder() && local.epoch != state.stores[actor_index].epoch && local.in_flight.is_some();
                is_stale_with_a_part && model.recheck_would_let_through(state, node as Node, ACTORS[actor_index])
            })
            .collect();
        let is_part_of_actor = |entry: &WireEntry| matches!(entry, WireEntry::Append { actor, .. } if *actor as usize == actor_index);
        let mut in_use = EpochSet::default();
        in_use.add(state.stores[actor_index].epoch);
        state.stores[actor_index].areas.iter().for_each(|area| in_use.add(area.epoch));
        for local in state.nodes.iter().map(|node| &node.actors[actor_index]).filter(|local| local.is_recovering_or_holder()) {
            in_use.add(local.epoch);
            in_use.add(local.view.area_epoch);
            if let Some(part) = local.in_flight {
                in_use.add_source_of(&part.record);
            }
        }
        for entry in state.wire.iter().filter(|entry| is_part_of_actor(entry)) {
            if let WireEntry::Append { epoch, record, .. } = entry {
                in_use.add(*epoch);
                in_use.add_source_of(record);
            }
        }
        let rank = |epoch: Epoch| in_use.rank_of(epoch);
        let renumber_snap = |record: &mut Record| {
            if let Operation::Snap(restored) = &mut record.operation {
                restored.area_epoch = rank(restored.area_epoch);
            }
        };
        let store = &mut state.stores[actor_index];
        store.epoch = rank(store.epoch);
        store.areas.iter_mut().for_each(|area| area.epoch = rank(area.epoch));
        let current = store.epoch;
        for (node, local) in state.nodes.iter_mut().map(|node| &mut node.actors[actor_index]).enumerate().filter(|(_, local)| local.is_recovering_or_holder()) {
            (local.epoch, local.view.area_epoch) = (rank(local.epoch), rank(local.view.area_epoch));
            if let Some(part) = local.in_flight.as_mut() {
                renumber_snap(&mut part.record);
            }
            // R13: a stale node's part can never pass Recheck, whether or not it lands: Sync only drops it.
            // That is G-RECHECK, so R13 holds only where Recheck refuses the node (MF-2).
            if local.epoch != current && local.in_flight.is_some() && !let_through[node] {
                local.in_flight = Some(NEVER_CONFIRMED_PART);
            }
        }
        for entry in state.wire.iter_mut().filter(|entry| is_part_of_actor(entry)) {
            if let WireEntry::Append { epoch, record, .. } = entry {
                *epoch = rank(*epoch);
                renumber_snap(record);
            }
        }
    }
}

/// A set of an actor's epochs. Epoch 0 stands for no epoch, or no area, and is never renumbered.
#[derive(Clone, Copy, Default)]
struct EpochSet(u32);

impl EpochSet {
    fn add(&mut self, epoch: Epoch) {
        self.0 |= 1 << epoch;
    }
    /// The area a Snap's list is read from.
    fn add_source_of(&mut self, record: &Record) {
        if let Operation::Snap(restored) = record.operation {
            self.add(restored.area_epoch);
        }
    }
    fn contains(self, epoch: Epoch) -> bool {
        self.0 & (1 << epoch) != 0
    }
    /// How many epochs in the set, leaving out 0, are at or below this one.
    fn rank_of(self, epoch: Epoch) -> Epoch {
        (self.0 & !1 & ((1u32 << epoch) | ((1u32 << epoch) - 1))).count_ones() as Epoch
    }
}

/// R18: once a later Snap is stored, no restore reads an earlier area, and a node of that area's
/// epoch gets no record, reply or send past G-RECHECK. All it can still do is find out, so it is
/// a Follower at once (R2), and the area is gone unless a Snap on the way was read from it.
/// messages-held (MF-2): it asks Recheck, so a node Recheck would let through stays as it is, and an
/// area stays while a node still at it, or viewing it, is Recovering or Holder. With G-RECHECK in,
/// Recheck refuses every node of a cut-off epoch, so the merge is the original's.
fn forget_what_a_later_snap_cut_off(model: &MessagesModel, state: &mut KernelState) {
    for actor_index in 0..3 {
        let Some(newest) = state.stores[actor_index].areas.last().map(|area| area.epoch) else { continue };
        // R18 rests on G-RECHECK, so it asks Recheck about each cut-off node (MF-2, section 3b)
        let let_through: Vec<bool> = (0..state.nodes.len())
            .map(|node| {
                let local = state.nodes[node].actors[actor_index];
                let is_cut_off = local.is_recovering_or_holder() && local.epoch < newest;
                is_cut_off && model.recheck_would_let_through(state, node as Node, ACTORS[actor_index])
            })
            .collect();
        let mut read_by_a_snap_on_the_way = EpochSet::default();
        let mut still_read = EpochSet::default();
        for (node, node_state) in state.nodes.iter_mut().enumerate() {
            let local = &mut node_state.actors[actor_index];
            if local.is_recovering_or_holder() && local.epoch < newest && !let_through[node] {
                *local = ActorOnNode::FOLLOWER;
            }
            if local.is_recovering_or_holder() {
                still_read.add(local.epoch);
                still_read.add(local.view.area_epoch);
            }
            if local.is_recovering_or_holder()
                && let Some(part) = local.in_flight
            {
                read_by_a_snap_on_the_way.add_source_of(&part.record);
            }
        }
        for entry in &state.wire {
            if let WireEntry::Append { actor, epoch, record, .. } = entry
                && *actor as usize == actor_index
                && *epoch > newest
            {
                read_by_a_snap_on_the_way.add_source_of(record);
            }
        }
        state.stores[actor_index]
            .areas
            .retain(|area| area.epoch >= newest || read_by_a_snap_on_the_way.contains(area.epoch) || still_read.contains(area.epoch));
    }
}

// ------------------------------------------------------------ 3b. what the merges ask the steps (MF-2)

/// Actors by their index in `stores` and `actors`.
const ACTORS: [Actor; 3] = [Actor::B, Actor::G, Actor::O];

impl MessagesModel {
    /// Would Recheck let this node through, if the store held its record? Asked by the merges that rest on
    /// G-RECHECK (R11's cut-off part, R13, R15, R18), of Recheck itself, on a copy of the state whose only
    /// change is that the node's part is a Snap its area holds: so they rest on whatever Recheck does, and a
    /// plant of G-RECHECK, in `recheck_finds_its_own_epoch` or at its call, takes them out with it (plant
    /// round 2's MF-2). With the rule in, a node of an older epoch is never let through, and epochs only
    /// grow, so a merge that throws away what such a node holds loses nothing.
    pub fn recheck_would_let_through(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        let local = *state.actor_on(node, actor);
        if !state.is_up(node) || !local.is_recovering_or_holder() {
            return false;
        }
        let mut probe = state.clone();
        let stored_snap = InFlightPart { position: local.view.length, record: Record::snap_of(EMPTY_VIEW) };
        probe.actor_on_mut(node, actor).in_flight = Some(stored_snap);
        if probe.store(actor).area(local.epoch).is_none() {
            probe.store_mut(actor).areas.push(Area { epoch: local.epoch, records: vec![] });
        }
        self.recheck(&probe, node, actor).is_some()
    }

    /// Each actor's epochs of the cut-off nodes Recheck would let through (R11, for a cut-off area's part).
    fn epochs_recheck_lets_through(&self, state: &KernelState) -> Vec<(Actor, Epoch)> {
        let cut_off_part_on_the_wire =
            state.wire.iter().any(|entry| matches!(*entry, WireEntry::Append { actor, epoch, .. } if state.store(actor).is_cut_off(epoch)));
        if !cut_off_part_on_the_wire {
            return vec![];
        }
        let mut let_through = vec![];
        for node in 0..self.config.nodes {
            for &actor in &self.actors {
                let local = state.actor_on(node, actor);
                if state.store(actor).is_cut_off(local.epoch) && self.recheck_would_let_through(state, node, actor) {
                    let_through.push((actor, local.epoch));
                }
            }
        }
        let_through
    }

    /// The parts whose position is filled that StoreReceive would take now. R11 drops such a part because,
    /// under G-POS, a filled position never lands again; it asks StoreReceive itself, so a plant of G-POS, in
    /// `part_lands_at_its_position` or at its call, keeps the part (MF-2). With the rule in, StoreReceive
    /// takes none of them, so R11 drops what it dropped before.
    fn parts_the_store_would_take(&self, state: &KernelState) -> Vec<WireEntry> {
        let position_is_filled = |entry: &WireEntry| match *entry {
            WireEntry::Append { actor, epoch, position, record, .. } => match (record.operation, state.store(actor).area(epoch)) {
                (Operation::Snap(_), area) => area.is_some(),
                (_, area) => area.is_some_and(|area| (position as usize) < area.records.len()),
            },
            _ => false,
        };
        let filled: Vec<WireEntry> = state.wire.iter().filter(|entry| position_is_filled(entry)).copied().collect();
        filled.into_iter().filter(|part| self.store_receive(state, *part, true).is_some()).collect()
    }
}

// ------------------------------------------------------------ 4. pruning read inside the steps

impl MessagesModel {
    /// R15, in stage: a part that can never land nor be found, or that only lands where no restore
    /// reads it, only blocks its node.
    pub fn part_would_only_block_its_node(&self, state: &KernelState, node: Node, actor: Actor, local: &ActorOnNode) -> bool {
        let store = state.store(actor);
        if self.config.holder_rechecks_before_reply() {
            // a cut-off node's part is confirmed only past G-RECHECK, so R15 asks Recheck (MF-2, section 3b)
            return store.is_cut_off(local.epoch) && !self.recheck_would_let_through(state, node, actor);
        }
        local.epoch != store.epoch
            && (self.config.log_design_applies(LogDesign::PerNodeLogSealed) || local.view.length as usize != store.log.len())
    }

    /// R14: a record's at, kept only where a step reads it: a Send's (m.at), a decision's (its
    /// dedup entry's window), a resend fire's (its next due time), and every record's when some
    /// key can commit again after its window (Config::key_can_commit_again).
    pub fn stored_time(&self, clock: Time, operation: &Operation) -> Time {
        let config = &self.config;
        let some_step_reads_it = match operation {
            Operation::Client(key) => config.key_can_commit_again() || config.workload[*key as usize].receiver().is_some(),
            Operation::Apply(_) | Operation::Reject(_) | Operation::Fire { .. } => true,
            Operation::Outcome(..) => config.key_can_commit_again(),
            Operation::Snap(_) => false,
        };
        if config.reads_clocks() && some_step_reads_it { clock } else { 0 }
    }

    /// The last true time Tick may reach (2.1): MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, LEASE
    /// taken as 1, and further, when MSG_BOUND is not none, while some message pending in a
    /// confirmed commit has now < m.at + MSG_BOUND + 3 * SKEW. The other MSG_SEND's resend armings
    /// wait 2 more. TICK_TO=first-bound is F-M2's text, the first bound alone.
    pub fn last_tick_time(&self, state: &KernelState) -> Time {
        let config = &self.config;
        let at_most_once_slack = if config.at_most_once() { 2 } else { 0 };
        let first_bound = config.max_time + config.message_bound.unwrap_or(0).max(1) + 4 * config.skew + at_most_once_slack;
        match (config.tick_to, config.message_bound) {
            (TickTo::AsWritten, Some(bound)) => {
                let wait_ends = |entry: &OutboxEntry| entry.message.at + bound + 3 * config.skew;
                let sender_log = self.fold(state.log_of(SENDER));
                sender_log.outbox.iter().filter(|entry| entry.outcome.is_none()).map(wait_ends).fold(first_bound, Time::max)
            }
            _ => first_bound,
        }
    }

    /// R14: some step can still read a clock after MAX_TIME: a message pending in b's stored
    /// log, a copy on the wire, a live resend arming, or a part on the wire that can still make
    /// one pending: one recoverTail may stage with its clock under ZoneFollowers and Raft, or, with
    /// the fence at the reply, one that lands while the restore is not settled.
    pub fn a_step_can_still_read_a_clock(&self, state: &KernelState) -> bool {
        let sender_log = self.fold(state.log_of(SENDER));
        let a_part_can_still_matter = !self.config.log_design_applies(LogDesign::PerNodeLogSealed);
        !sender_log.no_message_pending()
            || !sender_log.resend_armings.is_empty()
            || !state.store(SENDER).history_is_settled()
            || state.wire.iter().any(|entry| matches!(entry, WireEntry::Message(_)) || (a_part_can_still_matter && matches!(entry, WireEntry::Append { .. })))
    }
}

// ------------------------------------------------------------ 5. node symmetry (R17)

/// R17: nodes are interchangeable, so a state and any renaming of its nodes have the same
/// futures. This picks one renaming for all of them: nodes sorted by their own state, and
/// among the orders of equal nodes the one whose owners and appends compare least.
pub fn representative(state: &KernelState) -> KernelState {
    let node_count = state.nodes.len();
    let mut sorted_order: Vec<usize> = (0..node_count).collect();
    sorted_order.sort_by_key(|&i| state.nodes[i]);
    let renamed_by = |order: &[usize]| {
        let mut new_name = vec![0 as Node; node_count];
        for (new, &old) in order.iter().enumerate() {
            new_name[old] = new as Node;
        }
        let mut renamed = state.clone();
        for (old, node) in state.nodes.iter().enumerate() {
            renamed.nodes[new_name[old] as usize] = *node;
        }
        for store in renamed.stores.iter_mut() {
            store.owner = store.owner.map(|owner| new_name[owner as usize]);
        }
        for entry in renamed.wire.iter_mut() {
            if let WireEntry::Append { node, .. } = entry {
                *node = new_name[*node as usize];
            }
        }
        renamed.wire.sort();
        renamed.wire.dedup();
        renamed
    };
    let mut best = renamed_by(&sorted_order);
    if (1..node_count).all(|i| state.nodes[sorted_order[i - 1]] != state.nodes[sorted_order[i]]) {
        return best;
    }
    // Every permutation that keeps the sorted node states (nodes tie), smallest kept.
    let mut order = sorted_order.clone();
    order.sort();
    loop {
        if order != sorted_order && (1..node_count).all(|i| state.nodes[order[i - 1]] <= state.nodes[order[i]]) {
            let renamed = renamed_by(&order);
            if (&renamed.stores, &renamed.wire) < (&best.stores, &best.wire) {
                best = renamed;
            }
        }
        // the next permutation in lexicographic order
        let Some(i) = (1..node_count).rev().find(|&i| order[i - 1] < order[i]) else { break };
        let j = (i..node_count).rev().find(|&j| order[j] > order[i - 1]).unwrap();
        order.swap(i - 1, j);
        order[i..].reverse();
    }
    best
}

// ------------------------------------------------------------ 6. ghost bookkeeping

/// Ghost state only witnesses read. It is left out of state identity (unless WITNESS=exact).
#[derive(Clone, Debug, Default)]
pub struct WitnessGhost {
    pub events: u16,          // the flags below
    pub replies_lost: u64,    // of these message ids (id_bit): a reply of its decision was lost
    pub delivered: u64,       // ...: Deliver has sent it
    pub decisions_cut: u64,   // ...: a later Snap left out a stored decision of it
    pub granted_at: [u8; 3],  // grantedAt of each actor's current epoch
    pub real_epochs: [u8; 3], // each actor's epoch before R12's relabelling
}

/// One message id as one bit of a witness's set, for at most 4 keys and 16 positions.
pub fn id_bit(id: MessageId) -> u64 {
    1 << (id.key as u64 * 16 + id.commit_position.min(15) as u64)
}

pub const ANSWERED_FROM_INDEX: u16 = 1; // a copy of a decided message answered from the index
pub const ANSWERED_PAST_SNAPSHOT: u16 = 2; // ... by a holder whose view's snapshot is past the decision
pub const ANSWERED_AFTER_TAKEOVER: u16 = 4; // ... by a holder under a later epoch than the decision's
pub const SENT_AGAIN: u16 = 8; // a message sent a second time
pub const DEPLOYED_BEFORE_DECISION: u16 = 16; // a DeployOther while a Ping was committed and not decided
pub const RECOVER_TAIL_STAGED: u16 = 32; // recoverTail staged a found part
pub const SENT_BY_REPLACED_HOLDER: u16 = 64; // Deliver by a holder whose epoch was replaced
pub const STORED_AFTER_ITS_EPOCH: u16 = 128; // a part landed after its holder was replaced, so no reply will leave
pub const SNAP_CARRIES_A_LATE_RECORD: u16 = 256; // a new owner's Snap holds a record stored after the epoch moved
pub const SNAP_LEFT_OUT_A_STORED_RECORD: u16 = 512; // a stored Snap's list is shorter than the restore before it
pub const RECOVER_TAIL_STAGED_A_LATE_SEND: u16 = 1024; // recoverTail staged a Send after MAX_TIME

/// Ghost flags set by the step that broke a property over the wire, before R11 drops what it
/// added (MessagesModel::finish_step); in state identity, and set only on a violation.
pub const BAD_REPLY: u8 = 1; // a MsgReply that names no first decision of its kind (S-2m)
pub const BAD_MESSAGE: u8 = 2; // a Msg from no commit in b's log (M-4)

pub fn wire_violation_seen(state: &KernelState, violation: u8) -> bool {
    state.wire_violations & violation != 0
}
pub fn note_event(next: &mut KernelState, event: u16) {
    next.witness.events |= event;
}
pub fn event_happened(state: &KernelState, event: u16) -> bool {
    state.witness.events & event != 0
}
pub fn reply_was_lost(state: &KernelState, id: MessageId) -> bool {
    state.witness.replies_lost & id_bit(id) != 0
}
pub fn was_delivered(state: &KernelState, id: MessageId) -> bool {
    state.witness.delivered & id_bit(id) != 0
}

/// StoreReceive lost its reply: for a decision, that is a reply of the message lost.
pub fn note_store_reply_lost(next: &mut KernelState, record: &Record) {
    if let Operation::Apply(message) | Operation::Reject(message) = record.operation {
        next.witness.replies_lost |= id_bit(message.id);
    }
}

/// Drop took an entry off the wire: for a MsgReply, that is a reply of the message lost.
pub fn note_entry_dropped(next: &mut KernelState, entry: &WireEntry) {
    if let WireEntry::Reply(message, _) = entry {
        next.witness.replies_lost |= id_bit(message.id);
    }
}

/// Deliver sent a message, maybe again, maybe from a holder a takeover replaced.
pub fn note_delivery(next: &mut KernelState, before: &KernelState, node: Node, id: MessageId) {
    if was_delivered(before, id) {
        note_event(next, SENT_AGAIN);
    }
    if before.actor_on(node, SENDER).epoch != before.store(SENDER).epoch {
        note_event(next, SENT_BY_REPLACED_HOLDER);
    }
    next.witness.delivered |= id_bit(id);
}

/// Receive answered a repeat from the dedup index (G-MDEDUP).
pub fn note_repeat_answered(next: &mut KernelState, before: &KernelState, node: Node, actor: Actor, decision_position: Position) {
    let local = before.actor_on(node, actor);
    note_event(next, ANSWERED_FROM_INDEX);
    if decision_position < local.snapshot_position {
        note_event(next, ANSWERED_PAST_SNAPSHOT);
    }
    if local.epoch == before.store(actor).epoch && decision_position < before.witness.granted_at[actor as usize] {
        note_event(next, ANSWERED_AFTER_TAKEOVER);
    }
}

/// An epoch moved: the actual count R12 relabels away, and grantedAt (3.8).
pub fn note_epoch_moved(next: &mut KernelState, actor: Actor) {
    next.witness.real_epochs[actor as usize] += 1;
    next.witness.granted_at[actor as usize] = next.store(actor).history().len() as u8;
}

/// recoverTail staged a found part, maybe a Send after MAX_TIME (F-M2).
pub fn note_recover_tail_staged(next: &mut KernelState, after_max_time: bool, record: &Record) {
    note_event(next, RECOVER_TAIL_STAGED);
    if after_max_time && matches!(record.operation, Operation::Client(_)) {
        note_event(next, RECOVER_TAIL_STAGED_A_LATE_SEND);
    }
}

/// Recover stages its Snap: a list longer than the history at the epoch's grant holds a record
/// stored after the epoch moved (4.9; the log model's F-L1 route).
pub fn note_snap_staged(next: &mut KernelState, actor: Actor, list_length: Position) {
    if list_length > next.witness.granted_at[actor as usize] {
        note_event(next, SNAP_CARRIES_A_LATE_RECORD);
    }
}

/// A Snap landed: a list shorter than the restore it replaces leaves out stored records.
pub fn note_snap_stored(next: &mut KernelState, store: &ActorStore, list: &[Record]) {
    if store.history().len() > list.len() {
        note_event(next, SNAP_LEFT_OUT_A_STORED_RECORD);
        for record in &store.history()[list.len()..] {
            if let Operation::Apply(message) | Operation::Reject(message) = record.operation {
                next.witness.decisions_cut |= id_bit(message.id);
            }
        }
    }
}

/// MU-1 (S-WORK-05, "the sender journaling unknown only after the bound plus twice the stated clock
/// skew"): the sender's Outcome(m, unknown) is confirmed, so m has ended unknown in its log.
pub fn note_unknown_journaled(next: &mut KernelState, id: MessageId) {
    next.unknown_journaled |= id_bit(id);
}

/// MU-1: a receiver decides m, by staging its Apply or Reject or by refusing it with no record. A
/// decision of a message its sender has journaled unknown is what the property forbids.
pub fn note_decision_made(next: &mut KernelState, id: MessageId) {
    if next.unknown_journaled & id_bit(id) != 0 {
        next.decided_after_unknown |= id_bit(id);
    }
}

/// 4.10's cut starts an actor held at its first epoch.
pub fn note_start_held(state: &mut KernelState, actor: Actor) {
    state.witness.real_epochs[actor as usize] = 1;
}

/// MSG_SEND = AtMostOnce's promise reads how often the kernel sent each message.
pub fn note_kernel_send(next: &mut KernelState, id: MessageId) {
    next.kernel_sends.push(id);
    next.kernel_sends.sort();
}

impl MessagesModel {
    /// WithinPollPeriod's promise reads putAt (3.8).
    pub fn note_put_time(&self, next: &mut KernelState, actor: Actor, now: Time) {
        if self.config.within_poll_period() {
            next.store_mut(actor).put_times.push(now);
        }
    }

    /// WithinPollPeriod's promise reads when the change was confirmed.
    pub fn note_change_confirmed(&self, next: &mut KernelState, now: Time) {
        if self.config.within_poll_period() {
            next.change_confirmed_at = now;
        }
    }

    /// DeployOther came between a Ping's commit and its decision (W-M6).
    pub fn note_deploy(&self, next: &mut KernelState, before: &KernelState) {
        let decided = |id: MessageId| {
            before.log_of(Actor::O).iter().any(|record| matches!(record.operation, Operation::Apply(m) | Operation::Reject(m) if m.id == id))
        };
        let undecided_message_to_other_app = self
            .fold(before.log_of(SENDER))
            .outbox
            .iter()
            .any(|entry| self.config.receiver_of(entry.message.id) == Actor::O && !decided(entry.message.id));
        if undecided_message_to_other_app {
            note_event(next, DEPLOYED_BEFORE_DECISION);
        }
    }
}
