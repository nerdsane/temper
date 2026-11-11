//! Section 4 of the protocol: the steps. Each step is one function named after the protocol's
//! step, a list of guards and then its effect. `when!` is the protocol's "when": a step whose
//! guard is false is not taken. Each named check of 4.10 (G-CONFIRMED, G-ORDER, G-MDEDUP,
//! G-STALE, G-SCHEMA, G-CP and the rest) is marked on one line.
//!
//! The rest of the kernel is reduced to what those steps read and what can change it: the
//! senders' and receivers' logs, holders and takeovers with Recover and recoverTail, the
//! control actor's version, snapshots and compaction, and the faults. README.md lists every
//! reduction (R1 to R19). What only serves the search is in search.rs: from here, its `note_`
//! calls keep ghost state that no step reads, and its R-marked functions prune.
//!
//! The main case is the host's: the fence at the reply (FENCE's second value, 4.9). There the
//! store takes any epoch's part into that epoch's area, `confirmed` runs only from Recheck, and
//! every other reply and send passes the same test of the epoch record (G-RECHECK).

use crate::config::*;
use crate::records::*;
use crate::search::*;
use crate::state::*;

macro_rules! when {
    ($guard:expr) => {
        if !($guard) {
            return None;
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    // 4.1 the log of each actor
    Request(Node, ClientKey),
    StoreReceive { part: WireEntry, reply_delivered: bool },
    Sync(Node, Actor),
    Acquire(Node, Actor),
    AcquireAll(Node),
    Recover(Node, Actor, Option<WireEntry>), // the part recoverTail stages, or none
    Reload(Node, Actor),                     // Unload then Load (4.2), as one step (R8)
    Recheck(Node, Actor),                    // 4.9, FENCE's second value
    Tick,
    // 4.3 messages between actors
    Deliver(Node, MessageId),
    Receive(Node, Actor, Message),
    ReceiveReply(Node, Message, MessageOutcome),
    EndUnknown(Node, MessageId),
    StartFire(Node, Position),
    // 4.5 the control actor, as its version (R5)
    RequestChange,
    CommitChange,
    Adopt(Node),
    Poll(Node),
    // 4.7 snapshots and compaction (R9)
    Snapshot(Node, Actor, Position),
    Compact(Actor),
    // 4.8 faults
    Crash(Node),
    Restart(Node, Time),
    Drop(WireEntry),
    Skew(Node, Time),
    DeployOther,
}

impl MessagesModel {
    /// One step from `state`, or None if its guard is false.
    pub fn take_step(&self, state: &KernelState, step: Step) -> Option<KernelState> {
        let next = match step {
            Step::Request(node, key) => self.request(state, node, key),
            Step::StoreReceive { part, reply_delivered } => self.store_receive(state, part, reply_delivered),
            Step::Sync(node, actor) => self.sync(state, node, actor),
            Step::Acquire(node, actor) => self.acquire(state, node, actor),
            Step::AcquireAll(node) => self.acquire_all(state, node),
            Step::Recover(node, actor, found) => self.recover(state, node, actor, found),
            Step::Reload(node, actor) => self.reload(state, node, actor),
            Step::Recheck(node, actor) => self.recheck(state, node, actor),
            Step::Tick => self.tick(state),
            Step::Deliver(node, id) => self.deliver(state, node, id),
            Step::Receive(node, actor, message) => self.receive(state, node, actor, message),
            Step::ReceiveReply(node, message, outcome) => self.receive_reply(state, node, message, outcome),
            Step::EndUnknown(node, id) => self.end_unknown(state, node, id),
            Step::StartFire(node, arming) => self.start_fire(state, node, arming),
            Step::RequestChange => self.request_change(state),
            Step::CommitChange => self.commit_change(state),
            Step::Adopt(node) => self.adopt(state, node),
            Step::Poll(node) => self.poll(state, node),
            Step::Snapshot(node, actor, position) => self.snapshot(state, node, actor, position),
            Step::Compact(actor) => self.compact(state, actor),
            Step::Crash(node) => self.crash(state, node),
            Step::Restart(node, offset) => self.restart(state, node, offset),
            Step::Drop(entry) => self.drop_from_wire(state, entry),
            Step::Skew(node, offset) => self.skew(state, node, offset),
            Step::DeployOther => self.deploy_other(state),
        }?;
        Some(self.finish_step(next))
    }

    // ------------------------------------------ guards and helpers several steps share (4)

    /// now <= MAX_TIME: while requests come (2.1) and faults happen (4.8).
    fn within_max_time(&self, state: &KernelState) -> bool {
        state.now <= self.config.max_time
    }

    /// A lost reply or a Drop: counts toward MAX_DROPS, only while now <= MAX_TIME.
    fn can_lose_one_more(&self, state: &KernelState) -> bool {
        state.drops < self.config.max_drops && self.within_max_time(state)
    }

    /// A steal: counts toward MAX_STEALS, only while now <= MAX_TIME.
    fn can_steal_one_more(&self, state: &KernelState) -> bool {
        state.steals < self.config.max_steals && self.within_max_time(state)
    }

    /// Unload (so Reload), Snapshot and Compact stop once faults stop in liveness checks (5.3).
    fn background_steps_stopped(&self, state: &KernelState) -> bool {
        self.config.check != CheckKind::Safety && state.now > self.config.max_time
    }

    /// Holder(n, a) (4).
    pub fn is_holder(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        state.is_up(node) && state.actor_on(node, actor).role == Role::Holder
    }

    /// Whether G-CP and G-ADOPT act: an actor of another app does not wait for the control
    /// position, and CHANGE_TAKES_EFFECT = WithinPollPeriod turns them off.
    fn control_position_is_checked(&self, actor: Actor) -> bool {
        actor != Actor::O && self.config.barrier_before_answer()
    }

    /// Serving(n, a) (4). G-LEASE is always true here (R1), and a Holder is loaded (Reload, R8).
    pub fn is_serving(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        self.is_holder(state, node, actor)
            && state.actor_on(node, actor).in_flight.is_none()
            && (!self.control_position_is_checked(actor)
                || state.node(node).adopted_version >= self.view(state, node, actor).control_position) // G-CP
    }

    /// G-CP, for a message: its receiver is at or after the sender's control position.
    fn adopted_senders_position(&self, state: &KernelState, node: Node, actor: Actor, message: &Message) -> bool {
        !self.control_position_is_checked(actor) || state.node(node).adopted_version >= message.control_position
    }

    /// G-STALE, and Deliver's resend bound: MSG_BOUND is none or clock(n) < m.at + MSG_BOUND.
    fn clock_is_within_message_bound(&self, clock: Time, message: &Message) -> bool {
        self.config.message_bound.is_none_or(|bound| clock < message.at + bound)
    }

    /// EndUnknown's guard: clock(n) >= m.at + MSG_BOUND + 2 * SKEW.
    fn redelivery_has_ended(&self, clock: Time, message: &Message) -> bool {
        self.config.message_bound.is_some_and(|bound| clock >= message.at + bound + 2 * self.config.skew)
    }

    /// Takes actor a's next epoch (G-BUMP) and starts Recovering under it, as Acquire does.
    fn take_next_epoch(&self, next: &mut KernelState, node: Node, actor: Actor) {
        move_epoch(next, actor, Some(node));
        let epoch = next.store(actor).epoch;
        *next.actor_on_mut(node, actor) = ActorOnNode { role: Role::Recovering, epoch, ..ActorOnNode::FOLLOWER };
    }

    /// G-RECHECK, for a reply or a send `confirmed` does not make (FENCE's second value): the node
    /// reads the epoch record and finds its own epoch. A copy that passed may still leave later:
    /// on the wire it waits, as a stalled handler's would.
    fn reply_check_passes(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        !self.config.every_reply_and_send_rechecks() || state.actor_on(node, actor).epoch == state.store(actor).epoch
    }

    /// G-RECHECK (4.9; S-CLUSTER-05, "a move or timer fire is answered only under the current
    /// holder's epoch"): Recheck reads the epoch record and finds the node's own epoch. The rule's one
    /// definition, which Recheck reads. The search's merges that rest on it (R11, R13, R15, R18) ask
    /// Recheck itself (search.rs, section 3b), so a plant of it here or at its call, or `--set
    /// G_RECHECK=out`, takes those merges out with it and acts (plant round 2's MF-2).
    pub fn recheck_finds_its_own_epoch(&self, store: &ActorStore, local: &ActorOnNode) -> bool {
        !self.config.g_recheck || store.epoch == local.epoch
    }

    /// G-POS (4.9): a part lands in its own epoch's area at that area's next position, and a Snap
    /// at an area's first. The rule's one definition, which StoreReceive reads. R11's drop of a part
    /// whose position is filled rests on it and asks StoreReceive itself (search.rs, section 3b), so a
    /// plant of it here or at its call, or `--set G_POS=out`, keeps such a part, and it acts (MF-2).
    /// Out, a part lands at its area's end whatever position it names, as plant round 2's
    /// `area-position-unchecked` has it.
    pub fn part_lands_at_its_position(&self, area: Option<&Area>, position: Position, record: &Record) -> bool {
        match record.operation {
            Operation::Snap(_) => area.is_none(),
            _ if !self.config.g_pos => area.is_some(),
            _ => area.is_some_and(|area| area.records.len() == position as usize),
        }
    }

    /// Whether taking a's epoch now would be a steal: its owner is up, and Recovering or
    /// Holder under the current epoch (counts toward MAX_STEALS, 4.1).
    pub fn acquire_would_steal(&self, state: &KernelState, actor: Actor) -> bool {
        state.store(actor).owner.is_some_and(|owner| state.is_up(owner) && state.has_current_epoch(owner, actor))
    }

    /// stage(n, a, r) (4): build one part and send it as its own append (R10).
    fn stage(&self, next: &mut KernelState, node: Node, actor: Actor, key: Key, operation: Operation) -> bool {
        let local = *next.actor_on(node, actor);
        if local.in_flight.is_some() || self.part_would_only_block_its_node(next, node, actor, &local) {
            return false;
        }
        let view = self.view(next, node, actor);
        let adopted = next.node(node).adopted_version;
        if self.control_position_is_checked(actor) && adopted < view.control_position {
            return false; // G-CP
        }
        let control_position = if actor == Actor::O { next.other_app_version } else { adopted };
        let at = self.stored_time(next.clock_of(node), &operation);
        let record = Record { key, operation, at, control_position };
        if !self.valid(&view, &record) {
            return false;
        }
        let position = local.view.length;
        next.send(WireEntry::Append { node, actor, epoch: local.epoch, position, record });
        next.actor_on_mut(node, actor).in_flight = Some(InFlightPart { position, record });
        if let Operation::Apply(message) | Operation::Reject(message) = operation {
            note_decision_made(next, message.id); // MU-1's ghost: a receiver decides m, on any road
        }
        true
    }

    /// confirmed(n, a, p, r) (4.1), for the records this model makes.
    fn confirmed(&self, next: &mut KernelState, actor: Actor, position: Position, record: &Record) {
        let at_most_once = self.config.at_most_once();
        if let Operation::Outcome(id, MessageOutcome::Unknown) = record.operation {
            note_unknown_journaled(next, id); // MU-1's ghost: the sender has journaled unknown
        }
        match record.operation {
            Operation::Apply(message) => next.send(WireEntry::Reply(message, MessageOutcome::Applied)),
            Operation::Reject(message) => next.send(WireEntry::Reply(message, MessageOutcome::Refused)),
            Operation::Client(key) if at_most_once && self.config.workload[key as usize].receiver().is_some() => {
                let message = record.stored_message(key, position);
                next.send(WireEntry::Message(message)); // the kernel sends it once
                note_kernel_send(next, message.id);
            }
            Operation::Fire { arming, applied: true } if at_most_once => {
                let folded = self.fold(&next.log_of(actor)[..position as usize]);
                if let Some(armed) = folded.resend_arming(arming)
                    && let Some(entry) = folded.outbox_entry(armed.message_id)
                {
                    next.send(WireEntry::Message(entry.message)); // the app's resend
                    note_event(next, SENT_AGAIN);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------ 4.1 the log of each actor

    /// 4.1 Request(n, k): a client request for its actor reaches node n.
    fn request(&self, state: &KernelState, node: Node, key: ClientKey) -> Option<KernelState> {
        let actor = self.config.workload[key as usize].actor();
        when!(self.within_max_time(state)); // only while now <= MAX_TIME (2.1)
        when!(self.is_serving(state, node, actor));
        let view = self.view(state, node, actor);
        let is_repeat = self.unexpired_entry(&view, Key::Client(key), state.clock_of(node)).is_some();
        when!(!is_repeat); // a repeat: answered, nothing staged
        when!(self.app_allows(&view, key, state.node(node).adopted_version)); // a conflict or a refusal: answered
        let mut next = state.clone();
        when!(self.stage(&mut next, node, actor, Key::Client(key), Operation::Client(key)));
        Some(next)
    }

    /// 4.1 StoreReceive(Append(n, part)): the store takes the part, and its reply is delivered
    /// or lost.
    pub(crate) fn store_receive(&self, state: &KernelState, part: WireEntry, reply_delivered: bool) -> Option<KernelState> {
        let WireEntry::Append { node, actor, epoch, position, record } = part else { return None };
        let store = state.store(actor);
        when!(state.on_wire(&part));
        if self.config.holder_rechecks_before_reply() {
            when!(reply_delivered); // Recheck reads the store either way, so no reply is read
            return self.store_receive_in_its_area(state, actor, epoch, position, record);
        }
        when!(epoch == store.epoch); // G-EPOCH
        when!(position as usize == store.log.len()); // G-POS
        let local = state.actor_on(node, actor);
        let sender_awaits_this_part = state.is_up(node)
            && local.is_recovering_or_holder()
            && local.epoch == epoch
            && local.in_flight == Some(InFlightPart { position, record });
        // R15: a lost reply nobody reads is not taken
        when!(reply_delivered || (self.can_lose_one_more(state) && sender_awaits_this_part));

        let mut next = state.clone();
        next.store_mut(actor).log.push(record);
        self.note_put_time(&mut next, actor, state.now);
        if !reply_delivered {
            next.drops += 1;
            note_store_reply_lost(&mut next, &record);
        } else if sender_awaits_this_part {
            let sender = next.actor_on_mut(node, actor);
            (sender.view.length, sender.in_flight) = (position + 1, None);
            self.confirmed(&mut next, actor, position, &record);
        }
        Some(next)
    }

    /// 4.9 StoreReceive under FENCE's second value: no epoch check, and the part goes to its own
    /// epoch's area at that area's next position (G-POS). A Snap starts its area.
    fn store_receive_in_its_area(&self, state: &KernelState, actor: Actor, epoch: Epoch, position: Position, record: Record) -> Option<KernelState> {
        let store = state.store(actor);
        let mut next = state.clone();
        when!(self.part_lands_at_its_position(store.area(epoch), position, &record)); // G-POS
        if let Operation::Snap(restored) = record.operation {
            let records = store.records_of(restored).to_vec();
            note_snap_stored(&mut next, store, &records);
            let store = next.store_mut(actor);
            store.areas.push(Area { epoch, records }); // R11 has removed any Snap of an earlier epoch
            store.snapshot_position = 0; // a cached snapshot belongs to the area a load reads (4.7)
        } else {
            let area = next.store_mut(actor).areas.iter_mut().find(|area| area.epoch == epoch)?;
            when!(self.config.max_area.is_none_or(|most| area.records.len() < most as usize)); // the search's MAX_AREA, none at every size
            area.records.push(record);
            if epoch != store.epoch {
                note_event(&mut next, STORED_AFTER_ITS_EPOCH);
            }
        }
        Some(next)
    }

    /// 4.9 Recheck(n, a, p): after its record is stored, the node reads the epoch record and finds
    /// its own epoch (G-RECHECK). Only now the record is confirmed: answers, replies and sends.
    pub(crate) fn recheck(&self, state: &KernelState, node: Node, actor: Actor) -> Option<KernelState> {
        let local = *state.actor_on(node, actor);
        when!(state.is_up(node) && local.is_recovering_or_holder());
        let InFlightPart { position, record } = local.in_flight?;
        let store = state.store(actor);
        when!(self.recheck_finds_its_own_epoch(store, &local)); // G-RECHECK
        let area = store.area(local.epoch)?; // the Snap has landed, if nothing else has
        let is_stored = matches!(record.operation, Operation::Snap(_)) || area.records.get(position as usize) == Some(&record);
        when!(is_stored); // G-ACK
        let mut next = state.clone();
        let holder = next.actor_on_mut(node, actor);
        holder.in_flight = None;
        if !matches!(record.operation, Operation::Snap(_)) {
            holder.view = View { area_epoch: local.epoch, length: position + 1 };
            self.confirmed(&mut next, actor, position, &record);
        }
        Some(next)
    }

    /// 4.1 Sync(n, a): the holder re-reads the store (a timeout, or after a refusal).
    fn sync(&self, state: &KernelState, node: Node, actor: Actor) -> Option<KernelState> {
        let local = *state.actor_on(node, actor);
        when!(state.is_up(node) && local.is_recovering_or_holder());
        let store = state.store(actor);
        let mut next = state.clone();
        if self.config.holder_rechecks_before_reply() {
            return self.sync_with_the_fence_at_the_reply(next, node, actor, local);
        }
        next.load_view_from_store(node, actor); // G-LOAD
        if let Some(InFlightPart { position, record }) = local.in_flight {
            if store.log.len() > position as usize {
                // G-ACK: it landed. Below store.base this re-read is of store.copy, which holds it
                // (3.3, W-BB); the model keeps every record and takes Ship as free (R9), so both are `log`.
                if store.log[position as usize] == record {
                    self.confirmed(&mut next, actor, position, &record);
                }
                next.actor_on_mut(node, actor).in_flight = None;
            } else if store.epoch == local.epoch {
                // G-SETTLE: send the same part again
                next.send(WireEntry::Append { node, actor, epoch: local.epoch, position, record });
            }
        }
        if store.epoch != local.epoch {
            next.actor_on_mut(node, actor).role = Role::Follower;
        }
        Some(next)
    }

    /// 4.1 Sync under FENCE's second value (4.9): a node that finds another's epoch steps down, and a
    /// reply still waiting for its Recheck is refused for good. While the epoch is its own, a part
    /// of unknown fate is sent again (G-SETTLE), and one that landed waits for Recheck.
    fn sync_with_the_fence_at_the_reply(&self, mut next: KernelState, node: Node, actor: Actor, local: ActorOnNode) -> Option<KernelState> {
        let store = next.store(actor);
        if store.epoch != local.epoch {
            *next.actor_on_mut(node, actor) = ActorOnNode::FOLLOWER;
            return Some(next);
        }
        let InFlightPart { position, record } = local.in_flight?;
        let is_stored = match record.operation {
            Operation::Snap(_) => store.area(local.epoch).is_some(),
            _ => store.area(local.epoch).is_some_and(|area| area.records.len() > position as usize),
        };
        when!(!is_stored);
        next.send(WireEntry::Append { node, actor, epoch: local.epoch, position, record }); // G-SETTLE
        Some(next)
    }

    /// 4.1 Acquire(n, a): a takeover, one conditional write on a's epoch record.
    fn acquire(&self, state: &KernelState, node: Node, actor: Actor) -> Option<KernelState> {
        let config = &self.config;
        when!(!config.log_design_applies(LogDesign::Raft)); // Raft: AcquireAll (4.9)
        when!(state.is_up(node));
        when!(!state.has_current_epoch(node, actor));
        let is_steal = self.acquire_would_steal(state, actor);
        when!(!is_steal || self.can_steal_one_more(state));

        let mut next = state.clone();
        next.steals += is_steal as u8;
        self.take_next_epoch(&mut next, node, actor);
        if let (true, Some(old_owner)) = (config.log_design_applies(LogDesign::PerNodeLogSealed), state.store(actor).owner) {
            let others_of_old_owner =
                self.actors.iter().filter(|&&other| other != actor && state.store(other).owner == Some(old_owner));
            for &other in others_of_old_owner {
                move_epoch(&mut next, other, None); // G-SEAL: the old owner's stream is sealed (R7)
            }
        }
        Some(next)
    }

    /// 4.9 AcquireAll(n): under Raft a leader takes every actor at once.
    fn acquire_all(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let config = &self.config;
        when!(config.log_design_applies(LogDesign::Raft));
        when!(state.is_up(node));
        when!(!self.actors.iter().all(|&actor| state.has_current_epoch(node, actor)));
        let is_steal = self.actors.iter().any(|&actor| self.acquire_would_steal(state, actor));
        when!(!is_steal || self.can_steal_one_more(state));

        let mut next = state.clone();
        next.steals += is_steal as u8;
        for &actor in &self.actors {
            self.take_next_epoch(&mut next, node, actor);
        }
        Some(next)
    }

    /// 4.1 Recover(n, a): load the actor before serving it; may run several times.
    fn recover(&self, state: &KernelState, node: Node, actor: Actor, found: Option<WireEntry>) -> Option<KernelState> {
        let local = *state.actor_on(node, actor);
        when!(state.is_up(node));
        when!(local.role == Role::Recovering && local.in_flight.is_none());
        let store = state.store(actor);
        let mut next = state.clone();
        next.load_view_from_store(node, actor); // G-LOAD: from the store
        if store.epoch != local.epoch {
            when!(found.is_none());
            next.actor_on_mut(node, actor).role = Role::Follower;
            return Some(next);
        }
        let adopted_latest_change = state.node(node).adopted_version >= state.control_version;
        when!(!self.control_position_is_checked(actor) || adopted_latest_change); // G-ADOPT: Adopt first
        if self.config.holder_rechecks_before_reply() {
            when!(found.is_none());
            self.stage_snap_or_serve(&mut next, state, node, actor);
            return Some(next);
        }
        match found {
            None => next.actor_on_mut(node, actor).role = Role::Holder,
            Some(part) => {
                // recoverTail (4.9): a part stored on some copies, never confirmed
                let WireEntry::Append { actor: part_actor, epoch: part_epoch, position, record, .. } = part else {
                    return None;
                };
                when!(!self.config.log_design_applies(LogDesign::PerNodeLogSealed));
                when!(part_actor == actor && state.on_wire(&part));
                when!(position as usize == store.log.len() && part_epoch < local.epoch);
                let view = self.view(&next, node, actor);
                when!(self.would_stage_same_record(&next, node, actor, &view, &record));
                when!(self.stage(&mut next, node, actor, record.key, record.operation));
                note_recover_tail_staged(&mut next, state.now > self.config.max_time, &record); // stays Recovering: the next run finds it settled
            }
        }
        Some(next)
    }

    /// 4.9, NEW_OWNER_SNAPSHOT = BeforeFirstReply: the new owner stages Snap(restore(a)) as the first
    /// record of its own area and stays Recovering; the next run finds it stored and rechecked,
    /// and serves. No step reads a Recovering node's view, so it is left empty until then.
    fn stage_snap_or_serve(&self, next: &mut KernelState, state: &KernelState, node: Node, actor: Actor) {
        let local = state.actor_on(node, actor);
        let store = state.store(actor);
        if store.area(local.epoch).is_some() {
            next.actor_on_mut(node, actor).role = Role::Holder; // the view just loaded is its own area
            return;
        }
        let restored = store.load();
        let (position, record) = (restored.length, Record::snap_of(restored));
        next.send(WireEntry::Append { node, actor, epoch: local.epoch, position, record });
        let recovering = next.actor_on_mut(node, actor);
        (recovering.in_flight, recovering.view, recovering.snapshot_position) = (Some(InFlightPart { position, record }), EMPTY_VIEW, 0);
        note_snap_staged(next, actor, position);
    }

    /// recoverTail's test (4.9, R-6): would the step that makes this kind of record stage the
    /// same record on n now? The caller stages it with n's own epoch, clock and cp.
    fn would_stage_same_record(&self, state: &KernelState, node: Node, actor: Actor, view: &FoldedLog, record: &Record) -> bool {
        let clock = state.clock_of(node);
        match record.operation {
            Operation::Client(key) => {
                self.unexpired_entry(view, Key::Client(key), clock).is_none()
                    && self.app_allows(view, key, state.node(node).adopted_version)
            }
            Operation::Apply(message) | Operation::Reject(message) => {
                let already_decided = if self.config.kernel_redelivers() {
                    self.unexpired_entry(view, Key::Decide(message.id), clock).is_some()
                } else {
                    self.applied_and_unexpired(view, message.id, clock)
                };
                let applies = matches!(record.operation, Operation::Apply(_));
                let same_decision = match self.decide_message(state, actor, view, &message) {
                    Some(rule_allows) => rule_allows == applies && (applies || self.config.choices.msg_refusal.is_v2()),
                    None => !applies, // G-SCHEMA
                };
                self.adopted_senders_position(state, node, actor, &message) // G-CP
                    && self.clock_is_within_message_bound(clock, &message) // G-STALE
                    && !already_decided
                    && same_decision
            }
            // ReceiveReply's guard needs the reply on the wire; EndUnknown's, the clock
            Operation::Outcome(id, outcome) => view.pending(id).is_some_and(|pending| match outcome {
                MessageOutcome::Unknown => self.redelivery_has_ended(clock, &pending.message),
                MessageOutcome::Ended => state.on_wire(&WireEntry::Reply(pending.message, MessageOutcome::Refused)),
                _ => state.on_wire(&WireEntry::Reply(pending.message, outcome)),
            }),
            Operation::Fire { arming, applied } => view
                .resend_arming(arming)
                .is_some_and(|armed| clock >= armed.due && applied == view.pending(armed.message_id).is_some()),
            Operation::Snap(_) => false, // another epoch's Snap: no step makes it on n now
        }
    }

    /// 4.2 Unload then Load, as one step (R8): Unload's guard (Serving, no pending message) and
    /// Load's effect. The holder stays Holder under its own epoch, also one a takeover
    /// replaced, since Load has no epoch test.
    fn reload(&self, state: &KernelState, node: Node, actor: Actor) -> Option<KernelState> {
        when!(!self.background_steps_stopped(state));
        when!(self.is_serving(state, node, actor));
        when!(self.view(state, node, actor).no_message_pending());
        let mut next = state.clone();
        next.load_view_from_store(node, actor); // G-LOAD
        Some(next)
    }

    /// 2.1 and 4.1 Tick: now := now + 1, up to the bound of 2.1.
    fn tick(&self, state: &KernelState) -> Option<KernelState> {
        let config = &self.config;
        if !config.reads_clocks() {
            // R14: no step reads time but the fault bound: one Tick past MAX_TIME, in liveness checks
            when!(config.check != CheckKind::Safety && state.now <= config.max_time);
            let mut next = state.clone();
            next.now = config.max_time + 1;
            return Some(next);
        }
        when!(state.now < self.last_tick_time(state));
        // R14: past MAX_TIME, only while some step can still read a clock
        when!(self.within_max_time(state) || !config.barrier_before_answer() || self.a_step_can_still_read_a_clock(state));
        when!(config.barrier_before_answer() || self.every_up_node_polled_in_time(state));
        let mut next = state.clone();
        next.now += 1;
        Some(next)
    }

    /// WithinPollPeriod: every up node polls at least once every POLL on its own clock.
    fn every_up_node_polled_in_time(&self, state: &KernelState) -> bool {
        (0..self.config.nodes).all(|node| !state.is_up(node) || state.clock_of(node) < state.node(node).last_poll + self.config.poll_period)
    }

    // ------------------------------------------ 4.3 messages between actors

    /// 4.3 Deliver(n, a, m): the sender's holder sends a pending message.
    fn deliver(&self, state: &KernelState, node: Node, id: MessageId) -> Option<KernelState> {
        let config = &self.config;
        when!(config.kernel_redelivers());
        when!(self.is_holder(state, node, SENDER));
        when!(self.reply_check_passes(state, node, SENDER)); // G-RECHECK
        let view = self.view(state, node, SENDER);
        let pending = view.pending(id)?; // G-CONFIRMED: only from the confirmed view
        let message = pending.message;
        when!(!state.on_wire(&WireEntry::Message(message))); // a resend only after a loss
        let earlier_message_to_same_receiver_is_pending = view.outbox.iter().any(|entry| {
            entry.outcome.is_none()
                && config.receiver_of(entry.message.id) == config.receiver_of(id)
                && entry.commit_position < pending.commit_position
        });
        when!(!config.choices.msg_order.is_v2() || !earlier_message_to_same_receiver_is_pending); // G-ORDER
        when!(self.clock_is_within_message_bound(state.clock_of(node), &message)); // the resend bound
        let mut next = state.clone();
        next.send(WireEntry::Message(message));
        note_delivery(&mut next, state, node, id);
        Some(next)
    }

    /// 4.3 Receive(n, a, Msg(m)): a is m's receiver; its holder decides m, once.
    fn receive(&self, state: &KernelState, node: Node, actor: Actor, message: Message) -> Option<KernelState> {
        let config = &self.config;
        let clock = state.clock_of(node);
        when!(config.receiver_of(message.id) == actor);
        when!(state.on_wire(&WireEntry::Message(message)));
        when!(self.is_serving(state, node, actor));
        when!(self.adopted_senders_position(state, node, actor, &message)); // G-CP: at or after the sender's position
        when!(self.clock_is_within_message_bound(clock, &message)); // G-STALE: a copy past the bound is dropped
        let view = self.view(state, node, actor);
        let mut next = state.clone();
        if config.kernel_redelivers() {
            if let Some(entry) = self.unexpired_entry(&view, Key::Decide(message.id), clock) {
                // G-MDEDUP: the first decision again
                when!(self.reply_check_passes(state, node, actor)); // G-RECHECK
                let applied = self.first_decision_applied(state, node, actor, entry)?;
                let outcome = if applied { MessageOutcome::Applied } else { MessageOutcome::Refused };
                next.send(WireEntry::Reply(message, outcome));
                note_repeat_answered(&mut next, state, node, actor, entry.position);
                return Some(next);
            }
        } else if self.applied_and_unexpired(&view, message.id, clock) {
            // AtMostOnce: the receiver's app answers from its applied ids
            when!(self.reply_check_passes(state, node, actor)); // G-RECHECK
            next.send(WireEntry::Reply(message, MessageOutcome::Applied));
            note_event(&mut next, ANSWERED_FROM_INDEX);
            return Some(next);
        }
        let rule_allows = self.decide_message(state, actor, &view, &message); // G-SCHEMA in decide_message
        if rule_allows == Some(false) && !config.choices.msg_refusal.is_v2() {
            // MSG_REFUSAL = AppliedIdsOnly: the last branch commits nothing
            when!(self.reply_check_passes(state, node, actor)); // G-RECHECK
            next.send(WireEntry::Reply(message, MessageOutcome::Refused));
            note_decision_made(&mut next, message.id); // MU-1's ghost: a refusal is a decision too
            return Some(next);
        }
        let operation = if rule_allows == Some(true) { Operation::Apply(message) } else { Operation::Reject(message) };
        when!(self.stage(&mut next, node, actor, Key::Decide(message.id), operation));
        Some(next)
    }

    /// G-MDEDUP's answer: the index entry says what the first decision settled (3.2, R-12), or
    /// (FromRecord) its record does, which a view whose snapshot is past it cannot read (F-M3).
    fn first_decision_applied(&self, state: &KernelState, node: Node, actor: Actor, entry: &DedupEntry) -> Option<bool> {
        match self.config.choices.repeat_answer {
            RepeatAnswer::FromIndexEntry => entry.decision_applied,
            RepeatAnswer::FromRecord if entry.position < state.actor_on(node, actor).snapshot_position => None,
            RepeatAnswer::FromRecord => {
                let view = state.store(actor).records_of(state.actor_on(node, actor).view);
                Some(matches!(view[entry.position as usize].operation, Operation::Apply(_)))
            }
        }
    }

    /// 4.3 ReceiveReply(n, a, MsgReply(m, res)): the sender journals the outcome.
    fn receive_reply(&self, state: &KernelState, node: Node, message: Message, outcome: MessageOutcome) -> Option<KernelState> {
        let config = &self.config;
        when!(state.on_wire(&WireEntry::Reply(message, outcome)));
        when!(self.is_serving(state, node, SENDER));
        self.view(state, node, SENDER).pending(message.id)?;
        // REJECTION = DroppedIfUndeclared: no declared path
        let refusal_with_no_declared_path = config.choices.rejection == Rejection::DroppedIfUndeclared
            && outcome == MessageOutcome::Refused
            && !config.declares_bounced(message.id);
        let outcome = if refusal_with_no_declared_path { MessageOutcome::Ended } else { outcome };
        let mut next = state.clone();
        when!(self.stage(&mut next, node, SENDER, Key::Outcome(message.id), Operation::Outcome(message.id, outcome)));
        Some(next)
    }

    /// 4.3 EndUnknown(n, a, m): redelivery has ended inside the receiver's window.
    fn end_unknown(&self, state: &KernelState, node: Node, id: MessageId) -> Option<KernelState> {
        when!(self.config.message_bound.is_some());
        when!(self.is_serving(state, node, SENDER));
        let pending = self.view(state, node, SENDER).pending(id)?;
        when!(self.redelivery_has_ended(state.clock_of(node), &pending.message));
        let mut next = state.clone();
        when!(self.stage(&mut next, node, SENDER, Key::Outcome(id), Operation::Outcome(id, MessageOutcome::Unknown)));
        Some(next)
    }

    /// 4.2 StartFire(n, a, j), for MSG_SEND = AtMostOnce: the resend arming's fire.
    fn start_fire(&self, state: &KernelState, node: Node, arming: Position) -> Option<KernelState> {
        when!(self.config.at_most_once());
        when!(self.is_serving(state, node, SENDER));
        let view = self.view(state, node, SENDER);
        let armed = *view.resend_arming(arming)?; // G-LIVE
        when!(state.clock_of(node) >= armed.due); // G-DUE
        let applied = view.pending(armed.message_id).is_some();
        let mut next = state.clone();
        when!(self.stage(&mut next, node, SENDER, Key::Fire(arming), Operation::Fire { arming, applied }));
        Some(next)
    }

    // ------------------------------------------ 4.5 the control actor, as its version (R5)

    /// A Change requested by MAX_TIME (2.1) whose commit lands after it. Only timed sizes need
    /// it, since elsewhere no step reads now but the fault bound (R5).
    fn request_change(&self, state: &KernelState) -> Option<KernelState> {
        let config = &self.config;
        when!(config.has_change && config.reads_clocks());
        when!(state.control_version == 0 && !state.change_requested);
        when!(self.within_max_time(state));
        let mut next = state.clone();
        next.change_requested = true;
        Some(next)
    }

    /// c's commit and confirm of the Change: requested now, or earlier (RequestChange).
    fn commit_change(&self, state: &KernelState) -> Option<KernelState> {
        let config = &self.config;
        when!(config.has_change && state.control_version == 0);
        when!(if state.change_requested { state.now > config.max_time } else { self.within_max_time(state) });
        let mut next = state.clone();
        (next.control_version, next.change_requested) = (1, false);
        self.note_change_confirmed(&mut next, state.now);
        Some(next)
    }

    /// 4.5 Adopt(n, v): n takes up the change.
    fn adopt(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        when!(self.config.barrier_before_answer());
        when!(state.is_up(node));
        when!(state.node(node).adopted_version < state.control_version);
        let mut next = state.clone();
        next.node_mut(node).adopted_version = state.control_version;
        Some(next)
    }

    /// CHANGE_TAKES_EFFECT = WithinPollPeriod (3.10): n reads the control log on its own clock.
    fn poll(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        when!(self.config.within_poll_period());
        when!(state.is_up(node));
        let mut next = state.clone();
        (next.node_mut(node).adopted_version, next.node_mut(node).last_poll) = (state.control_version, state.clock_of(node));
        Some(next)
    }

    // ------------------------------------------ 4.7 snapshots and compaction (R9)

    /// 4.7 Snapshot(n, a, j): a cache of a confirmed prefix; any holder may take one.
    fn snapshot(&self, state: &KernelState, node: Node, actor: Actor, position: Position) -> Option<KernelState> {
        let local = state.actor_on(node, actor);
        when!(self.config.snapshots && !self.background_steps_stopped(state));
        when!(self.is_holder(state, node, actor));
        when!(local.view.area_epoch == state.store(actor).load().area_epoch); // the snapshot of the area a load reads (4.7)
        when!(state.store(actor).snapshot_position < position && position <= local.view.length);
        when!(position >= local.snapshot_position);
        let mut next = state.clone();
        next.store_mut(actor).snapshot_position = position;
        Some(next)
    }

    /// 4.7 Compact(a, j): off the answer path, and only what a snapshot covers.
    fn compact(&self, state: &KernelState, actor: Actor) -> Option<KernelState> {
        when!(self.config.snapshots && !self.background_steps_stopped(state));
        when!(!self.config.holder_rechecks_before_reply()); // no step reads store.base there (R9)
        when!(state.store(actor).base < state.store(actor).snapshot_position); // G-SNAPCOVER
        let mut next = state.clone();
        next.store_mut(actor).base = state.store(actor).snapshot_position;
        Some(next)
    }

    // ------------------------------------------ 4.8 faults, only while now <= MAX_TIME

    /// 4.8 Crash(n).
    fn crash(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        when!(state.is_up(node));
        when!(state.crashes < self.config.max_crashes && self.within_max_time(state));
        let mut next = state.clone();
        next.crashes += 1;
        let crashed = next.node_mut(node);
        (crashed.up, crashed.adopted_version) = (false, 0);
        crashed.actors.iter_mut().for_each(|local| local.role = Role::Follower);
        Some(next)
    }

    /// 4.8 Restart(n), with any offset in [-SKEW, SKEW].
    fn restart(&self, state: &KernelState, node: Node, offset: Time) -> Option<KernelState> {
        when!(!state.is_up(node));
        when!(self.within_max_time(state));
        let mut next = state.clone();
        let restarted = next.node_mut(node);
        (restarted.up, restarted.clock_offset) = (true, offset);
        if self.config.within_poll_period() {
            // Restart polls once
            (restarted.adopted_version, restarted.last_poll) = (state.control_version, state.now + offset);
        }
        Some(next)
    }

    /// 4.8 Drop(m): the entry leaves the wire.
    fn drop_from_wire(&self, state: &KernelState, entry: WireEntry) -> Option<KernelState> {
        when!(state.on_wire(&entry));
        when!(self.can_lose_one_more(state));
        let mut next = state.clone();
        next.wire.retain(|other| *other != entry);
        next.drops += 1;
        note_entry_dropped(&mut next, &entry);
        Some(next)
    }

    /// 4.8 Skew(n): counts toward MAX_SKEWS.
    fn skew(&self, state: &KernelState, node: Node, offset: Time) -> Option<KernelState> {
        when!(state.is_up(node));
        when!(state.node(node).clock_offset != offset);
        when!(state.skews < self.config.max_skews && self.within_max_time(state));
        let mut next = state.clone();
        next.node_mut(node).clock_offset = offset;
        next.skews += 1;
        Some(next)
    }

    /// 4.8 DeployOther: the other app deploys, raising store.ver2.
    fn deploy_other(&self, state: &KernelState) -> Option<KernelState> {
        when!(self.actors.contains(&Actor::O));
        when!(state.deploys < self.config.max_deploys && self.within_max_time(state));
        let mut next = state.clone();
        (next.other_app_version, next.deploys) = (state.other_app_version + 1, state.deploys + 1);
        self.note_deploy(&mut next, state);
        Some(next)
    }

    // ------------------------------------------ 3.9 the initial state

    /// 3.9 Initial state, one for each choice of the nodes' clock offsets in [-SKEW, SKEW].
    pub fn initial_states(&self) -> Vec<KernelState> {
        let config = &self.config;
        let mut all_offsets: Vec<Vec<Time>> = vec![vec![]];
        for _ in 0..config.nodes {
            all_offsets = all_offsets
                .into_iter()
                .flat_map(|offsets| (-config.skew..=config.skew).map(move |offset| [offsets.clone(), vec![offset]].concat()))
                .collect();
        }
        all_offsets.into_iter().map(|offsets| self.initial_state(&offsets)).collect()
    }

    fn initial_state(&self, offsets: &[Time]) -> KernelState {
        let node_starts_up = |&clock_offset: &Time| NodeState {
            up: true,
            clock_offset,
            adopted_version: 0,
            last_poll: clock_offset,
            actors: [ActorOnNode::FOLLOWER; 3],
        };
        let mut state = KernelState {
            now: 0,
            control_version: 0,
            change_requested: false,
            other_app_version: 0,
            stores: Default::default(),
            nodes: offsets.iter().map(node_starts_up).collect(),
            wire: vec![],
            crashes: 0,
            steals: 0,
            drops: 0,
            skews: 0,
            deploys: 0,
            kernel_sends: vec![],
            change_confirmed_at: 0,
            wire_violations: 0,
            unknown_journaled: 0,
            decided_after_unknown: 0,
            witness: WitnessGhost::default(),
            witness_ghost_in_identity: self.config.witness_ghost_in_identity,
            real_epochs_in_identity: self.config.real_epochs_in_identity,
        };
        if self.config.start_held {
            for &actor in &self.actors {
                // 4.10's cut (R10): n1 already Holder of every actor, with its Snap stored if it needs one
                (state.store_mut(actor).epoch, state.store_mut(actor).owner) = (1, Some(0));
                if self.config.holder_rechecks_before_reply() {
                    state.store_mut(actor).areas.push(Area { epoch: 1, records: vec![] });
                }
                note_start_held(&mut state, actor);
                let view = state.store(actor).load();
                *state.actor_on_mut(0, actor) = ActorOnNode { role: Role::Holder, epoch: 1, view, ..ActorOnNode::FOLLOWER };
            }
        }
        state
    }
}

/// An epoch move: store.epoch + 1 (G-BUMP and G-SEAL's moves).
fn move_epoch(next: &mut KernelState, actor: Actor, owner: Option<Node>) {
    let store = next.store_mut(actor);
    store.epoch += 1;
    store.owner = owner;
    note_epoch_moved(next, actor);
}
