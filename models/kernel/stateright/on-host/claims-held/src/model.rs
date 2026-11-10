//! Claims: unique keys and grant uses (kernel protocol 4.4), one small Stateright model.
//!
//! In full: the registry actor reg, which holds the value u of the unique key; the grant-use
//! claims the control actor c holds; Request's claiming branch; ClaimResend, GrantClaim,
//! GotClaim (with its fallback), AskCheck, AnswerCheck (G-ABANDON), SettleClaim (G-RELEASE);
//! Close and its GiveUp message to reg (Deliver, Receive, ReceiveReply of 4.3); G-CLAIM in
//! valid; G-FRESH and G-LEASE where these steps use them. The rest of the kernel is reduced to
//! what these steps read and what can change it; README.md lists each reduction with its
//! citation. Step and check names are the protocol's; each named check is one marked line.
//!
//! The main case is FENCE's second value (2.2, 4.9): the store takes any epoch's write into that
//! epoch's area, a new owner stores a Snap before it serves, and a holder answers, replies or sends
//! only once a read of the epoch record finds its own epoch (G-RECHECK). Under the first value the
//! store refuses an old epoch's write (G-EPOCH), as 4.1 writes it.
//!
//! This file says what the protocol says, one function per step: a step is a list of `when`
//! conditions, then its effects. A `note_` or `reached` line in a step records something for the
//! search and changes no step; those, and the check bounds, are defined in bookkeeping.rs.

use crate::bookkeeping::*;
use crate::state::*;

pub struct ClaimsModel { pub config: Config }

/// One step of the model, as the search and a printed run name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Request(Node, WorkItem),
    StoreReceive(Message, bool), // bool: the reply is delivered
    Sync(Node, Actor),
    Acquire(Node, Actor),
    AcquireAll(Node),
    Recover(Node, Actor, Option<Message>), // Some: recoverTail stages that part again
    ClaimResend(Node, Actor),
    GrantClaim(Node, Message),
    GotClaim(Node, Message),
    AskCheck(Node, Slot),
    AnswerCheck(Node, Message),
    SettleClaim(Node, Slot, Message),
    Deliver(Node, Actor),
    Receive(Node, Message),
    ReceiveReply(Node, Message),
    Crash(Node),
    Restart(Node, ClockTime),
    Drop(Message),
    Lapse(Node),
    Renew(Node),
    Adopt(Node, Actor, bool), // bool: the part in flight was already sent (F4)
    Reload(Node, Actor),
    Tick,
    Skew(Node, ClockTime),
    Retry(WorkItem), // ROUNDS 2: the item's client, answered with no receipt, sends again: a second round
    Recheck(Node, Actor), // FENCE's second value: the node reads the epoch record once its part is stored
}

/// What a step's body returns: None when a condition fails, so the step is not enabled.
type Enabled = Option<()>;
/// The protocol's `when`: the step goes on only if the condition holds.
fn when(condition: bool) -> Enabled { condition.then_some(()) }

impl ClaimsModel {
    // ------------------------------------------------------------------ the constants, read plainly

    pub fn repeats_are_keyed(&self) -> bool { self.config.client_retry == ClientRetry::KeyedRepeatGetsFirstReceipt }
    pub fn unique_key_is_enforced(&self) -> bool { self.config.unique_key == UniqueKey::KernelRegistryActor }
    pub fn checks_liveness(&self) -> bool { self.config.check != CheckKind::Safety }
    /// FENCE's second value: the store takes any epoch's write, and a holder rechecks before replying.
    pub fn fences_at_the_reply(&self) -> bool { self.config.fence == Fence::RecheckOwnerBeforeReply }
    /// A takeover seals the old owner's stream (G-SEAL): PerNodeLogSealed, on a store that fences.
    fn seals_the_old_owner(&self) -> bool { self.config.log_design == LogDesign::PerNodeLogSealed && !self.fences_at_the_reply() }
    /// recoverTail (4.9) may stage a part it finds: ZoneFollowers and Raft, on a store that fences. On a
    /// store that does not, the part lands in its own area, and a restore finds it or skips it.
    pub fn has_a_recover_tail(&self) -> bool { self.config.log_design != LogDesign::PerNodeLogSealed && !self.fences_at_the_reply() }
    fn grants_only_for_a_bound_slot(&self) -> bool { self.config.grant == GrantRule::WaitWhileClaimed }
    pub fn clock(&self, state: &KernelState, node: Node) -> ClockTime {
        if self.config.window.is_some() { state.now as i8 + state.node(node).clock_offset } else { 0 }
    }
    fn is_unexpired(&self, at: ClockTime, now: ClockTime) -> bool {
        self.config.window.is_none_or(|window| at as i16 + window as i16 > now as i16)
    }
    pub fn slots(&self) -> Vec<Slot> {
        let mut slots = vec![];
        if self.config.actors.contains(&Actor::Registry) { slots.extend((0..self.config.values).map(Slot::Value)) }
        if self.config.actors.contains(&Actor::Control) { slots.extend((0..self.config.grant_uses).map(Slot::Use)) }
        slots
    }

    // ------------------------------------------------------------------ 3.2 fold, allowed, valid

    /// fold(L) (3.2).
    pub fn fold(&self, actor: Actor, log: &[Record]) -> FoldedLog {
        let mut folded = FoldedLog {
            record: RecordState::Absent,
            seen: vec![],
            give_up: None,
            carried: vec![],
            abandoned: vec![],
            hold: [Hold::Free; 2],
        };
        for (position, record) in log.iter().enumerate() {
            let entry = SeenEntry { key: record.key, position: position as Position, fingerprint: record.fingerprint(), at: record.at };
            match folded.seen.iter_mut().find(|seen| seen.key == record.key) {
                None => folded.seen.push(entry),
                Some(seen) if !self.is_unexpired(seen.at, record.at) => *seen = entry,
                Some(_) => {}
            }
            if let Some((claim, _)) = record.carried_claim() { folded.carried.push(claim) }
            match record.op {
                RecordOp::Client(ClientOp::Create(value), claim) => folded.record = RecordState::Open(value, claim),
                RecordOp::Client(ClientOp::Close, _) => {
                    let gave_value = matches!(folded.record, RecordState::Open(Some(_), _)) && self.unique_key_is_enforced(); // NotEnforced: no GiveUp
                    folded.record = RecordState::Closed;
                    if let (true, RecordKey::Client(key)) = (gave_value, record.key) {
                        folded.give_up = Some(OwnGiveUp { id: GiveUpId { from: actor, key }, pending: true })
                    }
                }
                RecordOp::Client(ClientOp::Spend(_), _) => {}
                RecordOp::Claim(claim, slot) => folded.hold[slot.index()] = Hold::Claimed(claim),
                RecordOp::Bind(claim) => {
                    folded.hold.iter_mut().filter(|hold| **hold == Hold::Claimed(claim)).for_each(|hold| *hold = Hold::Bound(claim))
                }
                RecordOp::Release(claim) => {
                    folded.hold.iter_mut().filter(|hold| **hold == Hold::Claimed(claim)).for_each(|hold| *hold = Hold::Free)
                }
                RecordOp::Abandon(claim) => folded.abandoned.push(claim),
                RecordOp::Apply(give_up) => {
                    // GiveUp frees a matching hold
                    if folded.hold[0].claim().is_some_and(|claim| claim.actor == give_up.from) { folded.hold[0] = Hold::Free }
                }
                RecordOp::Outcome(give_up) => {
                    if let Some(own) = &mut folded.give_up && own.id == give_up { own.pending = false }
                }
                RecordOp::Snap(..) => {} // a Snap is in no list: 4.9's restore(a) is what it carries
            }
        }
        folded
    }

    /// fold(view[n][a]): what this node knows of the actor's log. Under FENCE's second value a view may
    /// be of a list that is no longer the restore.
    pub fn view(&self, state: &KernelState, node: Node, actor: Actor) -> FoldedLog {
        let (node_actor, in_store) = (state.node_actor(node, actor), state.store_of(actor));
        if node_actor.view_area == in_store.restored_area() {
            self.fold(actor, &in_store.log[..node_actor.view_len as usize])
        } else {
            self.fold(actor, &in_store.list_of(node_actor.view_area, node_actor.view_len))
        }
    }

    /// The key's entry in seen, if it is unexpired at this time.
    pub fn seen_unexpired(&self, folded: &FoldedLog, key: RecordKey, now: ClockTime) -> Option<SeenEntry> {
        folded.seen.iter().find(|entry| entry.key == key && self.is_unexpired(entry.at, now)).copied()
    }

    /// allowed(S, op, v) (3.2) for the client operations; the claim part is G-CLAIM.
    pub fn allowed(&self, folded: &FoldedLog, op: ClientOp, claim: Option<ClaimId>, ignore_claim: bool) -> bool {
        let names_its_slot = |claim: ClaimId| self.config.claim_id == ClaimIdForm::NoSlot || Some(claim.slot) == self.slot_to_claim(op);
        let claim_part_holds = ignore_claim || claim.is_some_and(|claim| !folded.abandoned.contains(&claim) && names_its_slot(claim)); // G-CLAIM: names its slot
        let record_is_open = matches!(folded.record, RecordState::Open(..));
        match op {
            ClientOp::Create(value) => {
                folded.record == RecordState::Absent && (value.is_none() || !self.unique_key_is_enforced() || claim_part_holds)
            }
            ClientOp::Close => record_is_open,
            ClientOp::Spend(_) => record_is_open && claim_part_holds,
        }
    }

    /// valid(S, r) (3.2).
    pub fn valid(&self, folded: &FoldedLog, record: &Record) -> bool {
        let is_client_move = matches!(record.op, RecordOp::Client(..));
        let key_is_deduplicated = !is_client_move || self.repeats_are_keyed();
        if key_is_deduplicated && self.seen_unexpired(folded, record.key, record.at).is_some() { return false } // G-DEDUP
        match record.op {
            RecordOp::Client(op, claim) => self.allowed(folded, op, claim, false),
            RecordOp::Apply(_) => true,
            RecordOp::Outcome(give_up) => folded.give_up == Some(OwnGiveUp { id: give_up, pending: true }),
            RecordOp::Abandon(claim) => !folded.abandoned.contains(&claim) && !folded.carried.contains(&claim), // G-ABANDON
            RecordOp::Claim(claim, slot) => {
                !folded.seen.iter().any(|entry| entry.key == RecordKey::Claim(claim)) && folded.hold[slot.index()] == Hold::Free
            }
            RecordOp::Bind(claim) | RecordOp::Release(claim) => folded.hold.contains(&Hold::Claimed(claim)), // G-RELEASE
            RecordOp::Snap(..) => true,
        }
    }

    /// The slot this operation must claim before it can commit, if any.
    fn slot_to_claim(&self, op: ClientOp) -> Option<Slot> {
        match op {
            ClientOp::Create(Some(value)) if self.unique_key_is_enforced() => Some(Slot::Value(value)),
            ClientOp::Spend(use_index) => Some(Slot::Use(use_index)),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ conditions the steps share

    /// Holder(n, a) (4): an up node whose role for the actor is Holder.
    pub fn is_holder(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        state.node(node).up && state.node_actor(node, actor).role == Role::Holder
    }
    /// Serving(n, a) (4.1): a holder with nothing in flight, no claim pending and a lease.
    fn is_serving(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        let node_actor = state.node_actor(node, actor);
        self.is_holder(state, node, actor) && node_actor.inflight.is_none() && node_actor.pending_claim.is_none()
            && state.node(node).leased // G-LEASE
    }
    /// The node's view is the log's end under the node's own epoch.
    fn view_is_fresh(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        let (node_actor, in_store) = (state.node_actor(node, actor), state.store_of(actor));
        in_store.epoch == node_actor.epoch && in_store.restored_area() == node_actor.view_area && in_store.log.len() == node_actor.view_len as usize // G-FRESH
    }
    /// G-RECHECK (4.9): under FENCE's second value a node answers, replies or sends only while a read of
    /// the epoch record finds its own epoch. The read and the send are one step here; what leaves stays
    /// in the wire, so a copy that passed the check can still arrive after a takeover.
    fn may_send(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        !self.fences_at_the_reply() || self.config.recheck == RecheckRule::Off
            || state.store_of(actor).epoch == state.node_actor(node, actor).epoch
    }
    /// A takeover of this actor is a steal: its owner is up, and Recovering or Holder at the current epoch.
    pub fn acquiring_is_a_steal(&self, state: &KernelState, actor: Actor) -> bool {
        state.store_of(actor).owner.is_some_and(|owner| {
            let node_actor = state.node_actor(owner, actor);
            state.node(owner).up && node_actor.role != Role::Follower && node_actor.epoch == state.store_of(actor).epoch
        })
    }
    /// The node is already Recovering or Holder of the actor at the actor's current epoch.
    fn is_active_at_current_epoch(&self, state: &KernelState, node: Node, actor: Actor) -> bool {
        let node_actor = state.node_actor(node, actor);
        node_actor.role != Role::Follower && node_actor.epoch == state.store_of(actor).epoch
    }

    // ------------------------------------------------------------------ effects the steps share

    /// Gives a client its answer. No property reads a held-by conflict, so the answer set omits it.
    fn answer(&self, next: &mut KernelState, answer: Answer) {
        self.note_answered_item(next, answer);
        if !matches!(answer, Answer::Conflict(_, _, _, ConflictReason::HeldBy(_))) { next.answers.insert(answer) }
    }

    /// Puts a reply on the wire. SC-5(b) is read here, when the reply is sent.
    fn send_reply(&self, next: &mut KernelState, reply: Message) {
        self.note_whether_reply_names_an_accepted_record(next, reply);
        next.wire.insert(reply);
    }

    /// stage(n, a, r) (4): when inflight none, valid at the view, and G-LEASE. Under the cut of
    /// 4.10 (MAX_BATCH = 1) the part goes on the wire as its own Append.
    fn stage(&self, next: &mut KernelState, node: Node, actor: Actor, key: RecordKey, op: RecordOp) -> Enabled {
        let node_actor = next.node_actor(node, actor);
        let leased = next.node(node).leased;
        when(node_actor.inflight.is_none() && leased)?; // G-LEASE
        when(self.log_bound_left(node_actor.view_len) || matches!(op, RecordOp::Snap(..)))?; // a Snap adds nothing to the list
        let record = Record { epoch: node_actor.epoch, key, op, at: self.clock(next, node), under_lease: leased };
        when(self.valid(&self.view(next, node, actor), &record))?;
        next.node_actor_mut(node, actor).inflight = Some(Inflight { position: node_actor.view_len, record });
        next.wire.insert(Message::Append(node, actor, node_actor.epoch, node_actor.view_len, record));
        Some(())
    }

    /// confirmed(n, a, p, r) (4.1).
    fn confirmed(&self, next: &mut KernelState, actor: Actor, position: Position, record: Record) {
        match record.op {
            RecordOp::Client(op, _) => {
                if let RecordKey::Client(key) = record.key {
                    self.answer(next, Answer::Receipt(actor, key, op, position)); // G-ACK
                    if op == ClientOp::Close && self.config.msg_send == MsgSend::AtMostOnce // the kernel sends it once, now
                        && let Some(OwnGiveUp { id, pending: true }) = self.fold(actor, &next.log_of(actor)[..=position as usize]).give_up
                    {
                        next.wire.insert(Message::GiveUp(id))
                    }
                }
            }
            RecordOp::Apply(give_up) => self.send_reply(next, Message::GiveUpReply(give_up)),
            RecordOp::Claim(claim, _) => self.send_reply(next, Message::ClaimAnswer(claim, ClaimResult::Granted)),
            RecordOp::Abandon(claim) => self.send_reply(next, Message::CheckAnswer(claim, ABANDONED)),
            _ => {}
        }
    }

    /// The store moves the actor to its next epoch, and to this owner if any; the owner starts Recovering.
    fn grant_next_epoch(&self, next: &mut KernelState, actor: Actor, new_owner: Option<Node>) {
        let in_store = &mut next.store[actor.index()];
        in_store.epoch += 1; // G-BUMP
        in_store.owner = new_owner;
        if let Some(node) = new_owner {
            let epoch = in_store.epoch;
            *next.node_actor_mut(node, actor) = NodeActor { role: Role::Recovering, epoch, ..NodeActor::default() };
        }
    }

    /// The node's view catches up with the store's log.
    fn load_view_from_store(&self, next: &mut KernelState, node: Node, actor: Actor) {
        let (length, area) = (next.log_of(actor).len() as Position, next.store_of(actor).restored_area());
        let node_actor = next.node_actor_mut(node, actor);
        node_actor.view_len = length; // G-LOAD: from the store, never the disk alone
        node_actor.view_area = area;
    }

    // ------------------------------------------------------------------ one step

    /// The state after a step's own effects, or None if its conditions do not hold. search.rs then
    /// removes what no later step can use.
    pub fn take_step(&self, state: &KernelState, step: Step) -> Option<KernelState> {
        let mut next = state.clone();
        match step {
            Step::Request(node, item) => self.request(state, &mut next, node, item),
            Step::StoreReceive(part, reply_delivered) => self.store_receive(state, &mut next, part, reply_delivered),
            Step::Sync(node, actor) => self.sync(state, &mut next, node, actor),
            Step::Acquire(node, actor) => self.acquire(state, &mut next, node, actor),
            Step::AcquireAll(node) => self.acquire_all(state, &mut next, node),
            Step::Recover(node, actor, tail_part) => self.recover(state, &mut next, node, actor, tail_part),
            Step::ClaimResend(node, actor) => self.claim_resend(state, &mut next, node, actor),
            Step::GrantClaim(node, request) => self.grant_claim(state, &mut next, node, request),
            Step::GotClaim(node, claim_answer) => self.got_claim(state, &mut next, node, claim_answer),
            Step::AskCheck(node, slot) => self.ask_check(state, &mut next, node, slot),
            Step::AnswerCheck(node, check) => self.answer_check(state, &mut next, node, check),
            Step::SettleClaim(node, slot, check_answer) => self.settle_claim(state, &mut next, node, slot, check_answer),
            Step::Deliver(node, actor) => self.deliver(state, &mut next, node, actor),
            Step::Receive(node, give_up) => self.receive(state, &mut next, node, give_up),
            Step::ReceiveReply(node, reply) => self.receive_reply(state, &mut next, node, reply),
            Step::Crash(node) => self.crash(state, &mut next, node),
            Step::Restart(node, offset) => self.restart(state, &mut next, node, offset),
            Step::Drop(message) => self.drop_message(state, &mut next, message),
            Step::Lapse(node) => self.lapse(state, &mut next, node),
            Step::Renew(node) => self.renew(state, &mut next, node),
            Step::Adopt(node, actor, part_was_sent) => self.adopt(state, &mut next, node, actor, part_was_sent),
            Step::Reload(node, actor) => self.reload(state, &mut next, node, actor),
            Step::Tick => self.tick(state, &mut next),
            Step::Skew(node, offset) => self.skew(state, &mut next, node, offset),
            Step::Retry(item) => self.retry(state, &mut next, item),
            Step::Recheck(node, actor) => self.recheck(state, &mut next, node, actor),
        }?;
        Some(next)
    }

    // ------------------------------------------------------------------ 4.1, with 4.4's claiming branch

    /// Request (4.1, with 4.4's claiming branch): a client's request reaches a node.
    fn request(&self, state: &KernelState, next: &mut KernelState, node: Node, item: WorkItem) -> Enabled {
        let (actor, workload_key, op) = self.config.workload[item as usize];
        let view_is_fresh = self.view_is_fresh(state, node, actor); // G-FRESH
        when(self.client_still_sends(state, item) && self.is_serving(state, node, actor))?;
        let key = if self.repeats_are_keyed() { workload_key } else { self.fresh_send_id(state, next, item)? };
        let (node_actor, view, now) = (state.node_actor(node, actor), self.view(state, node, actor), self.clock(state, node));
        let repeat = if self.repeats_are_keyed() { self.seen_unexpired(&view, RecordKey::Client(key), now) } else { None };
        let record_exists = matches!(op, ClientOp::Create(_)) && view.record != RecordState::Absent;
        if let Some(first) = repeat {
            when(self.may_send(state, node, actor))?; // G-RECHECK
            let repeats_the_same_move = first.fingerprint == Some(op); // G-FP
            if !repeats_the_same_move {
                self.answer(next, Answer::Conflict(actor, key, op, ConflictReason::Different))
            } else {
                self.answer(next, Answer::Receipt(actor, key, op, first.position)); // the first receipt
                note_repeat_answered(state, actor, first.position, node_actor.epoch);
            }
        } else if record_exists {
            when(view_is_fresh)?;
            self.note_exists_answer(state, next, actor, key, now); // claims-held's S-2(h)
            self.answer(next, Answer::Conflict(actor, key, op, ConflictReason::Exists));
        } else if !self.allowed(&view, op, None, true) {
            when(view_is_fresh)?;
            self.answer(next, Answer::Refused(actor, key, op, node_actor.view_len, now));
        } else if let Some(slot) = self.slot_to_claim(op) {
            when(self.may_send(state, node, actor))?; // G-RECHECK
            let claim_slot = if self.config.claim_id == ClaimIdForm::Slot { slot } else { Slot::Value(0) };
            let claim = ClaimId { actor, key, epoch: node_actor.epoch, position: node_actor.view_len, slot: claim_slot }; // F10: names its slot
            note_same_key_with_another_slot(state, claim, slot);
            self.mark_earlier_attempts_older(next, claim, slot);
            next.node_actor_mut(node, actor).pending_claim = Some(PendingClaim { claim, item });
            next.wire.insert(Message::ClaimRequest(claim, slot, LATEST_ATTEMPT));
        } else {
            self.stage(next, node, actor, RecordKey::Client(key), RecordOp::Client(op, None))?;
        }
        Some(())
    }

    /// StoreReceive (4.1): the store appends one part; its reply may be lost.
    fn store_receive(&self, state: &KernelState, next: &mut KernelState, part: Message, reply_delivered: bool) -> Enabled {
        let Message::Append(node, actor, epoch, position, record) = part else { return None };
        if self.fences_at_the_reply() { return self.store_receive_at_any_epoch(state, next, part) }
        let on_the_wire = state.wire.contains(&part);
        let part_epoch_is_current = epoch == state.store_of(actor).epoch; // G-EPOCH
        let part_fills_next_position = position as usize == state.log_of(actor).len(); // G-POS
        when(on_the_wire && part_epoch_is_current && part_fills_next_position)?;
        if !reply_delivered {
            when(self.bound_left(state, DROPS))?;
            count_bounded_step(next, DROPS);
            note_part_reply_lost(next, record);
        }
        note_part_landing(state, next, record);
        next.store[actor.index()].log.push(record);
        let node_actor = next.node_actor(node, actor);
        let node_awaits_this_part = next.node(node).up && node_actor.role != Role::Follower
            && node_actor.epoch == epoch && node_actor.inflight == Some(Inflight { position, record });
        if reply_delivered && node_awaits_this_part {
            let node_actor = next.node_actor_mut(node, actor);
            node_actor.view_len += 1;
            node_actor.inflight = None;
            self.confirmed(next, actor, position, record);
        }
        Some(())
    }

    /// Sync (4.1): a node reads the store for an actor it is Recovering or Holder of.
    fn sync(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        let is_active = state.node(node).up && node_actor.role != Role::Follower;
        when(is_active)?;
        if self.fences_at_the_reply() { return self.sync_with_no_confirm(state, next, node, actor) }
        self.load_view_from_store(next, node, actor);
        let epoch_is_current = state.store_of(actor).epoch == node_actor.epoch;
        if let Some(Inflight { position, record }) = node_actor.inflight {
            let log = state.log_of(actor);
            let position_is_filled = log.len() > position as usize;
            if position_is_filled {
                if log[position as usize] == record { self.confirmed(next, actor, position, record) } // G-ACK: it landed
                next.node_actor_mut(node, actor).inflight = None;
            } else if epoch_is_current {
                next.wire.insert(Message::Append(node, actor, node_actor.epoch, position, record)); // G-SETTLE: send the same part again
            }
        }
        if !epoch_is_current { *next.node_actor_mut(node, actor) = NodeActor::default() }
        Some(())
    }

    /// Acquire (4.1): a node takes one actor over, and under PerNodeLogSealed seals its old owner (4.9).
    fn acquire(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let design_acquires_one_actor = self.config.log_design != LogDesign::Raft;
        let already_at_current_epoch = self.is_active_at_current_epoch(state, node, actor);
        let is_steal = self.acquiring_is_a_steal(state, actor);
        when(design_acquires_one_actor && state.node(node).up && !already_at_current_epoch)?;
        when(!is_steal || self.bound_left(state, STEALS))?;
        if is_steal { count_bounded_step(next, STEALS) }
        if actor == Actor::Registry { self.note_registry_takeover(state) }
        let old_owner = state.store_of(actor).owner;
        self.grant_next_epoch(next, actor, Some(node));
        if let (true, Some(sealed_node)) = (self.seals_the_old_owner(), old_owner) { // G-SEAL
            for &other in &self.config.actors {
                if other != actor && next.store_of(other).owner == Some(sealed_node) { self.grant_next_epoch(next, other, None) }
            }
        }
        Some(())
    }

    /// AcquireAll (4.9, Raft): a node becomes leader, so it takes every actor over.
    fn acquire_all(&self, state: &KernelState, next: &mut KernelState, node: Node) -> Enabled {
        let actors = &self.config.actors;
        let design_acquires_all_actors = self.config.log_design == LogDesign::Raft;
        let already_at_current_epoch = actors.iter().all(|&actor| self.is_active_at_current_epoch(state, node, actor));
        let is_steal = actors.iter().any(|&actor| self.acquiring_is_a_steal(state, actor));
        when(design_acquires_all_actors && state.node(node).up && !already_at_current_epoch)?;
        when(!is_steal || self.bound_left(state, STEALS))?;
        if is_steal { count_bounded_step(next, STEALS) }
        if actors.contains(&Actor::Registry) { self.note_registry_takeover(state) }
        for &actor in actors { self.grant_next_epoch(next, actor, Some(node)) }
        Some(())
    }

    /// Recover (4.1): a Recovering node becomes Holder; with a part, recoverTail (4.9) stages it again.
    fn recover(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor, tail_part: Option<Message>) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        let is_recovering = state.node(node).up && node_actor.role == Role::Recovering;
        when(is_recovering && node_actor.inflight.is_none())?;
        self.load_view_from_store(next, node, actor);
        let epoch_has_passed = state.store_of(actor).epoch != node_actor.epoch;
        if epoch_has_passed {
            when(tail_part.is_none())?;
            *next.node_actor_mut(node, actor) = NodeActor::default();
            return Some(());
        }
        if self.fences_at_the_reply() { // the Snap first; Recheck makes the node Holder
            if !state.store_of(actor).area(node_actor.epoch).is_empty() { // only an Adopt as written brings a node here
                next.node_actor_mut(node, actor).role = Role::Holder;
                return Some(());
            }
            note_restored_records_no_one_rechecked(state, actor);
            let (restored_area, length) = (state.store_of(actor).restored_area(), state.log_of(actor).len() as Position);
            return self.stage(next, node, actor, RecordKey::Snap(node_actor.epoch), RecordOp::Snap(restored_area, length));
        }
        let Some(part) = tail_part else {
            next.node_actor_mut(node, actor).role = Role::Holder;
            return Some(());
        };
        // recoverTail (4.9): ZoneFollowers and Raft
        let Message::Append(_, part_actor, part_epoch, position, record) = part else { return None };
        let design_has_a_tail = self.has_a_recover_tail();
        let on_the_wire = part_actor == actor && state.wire.contains(&part);
        let fills_next_position = position as usize == state.log_of(actor).len();
        let is_from_an_earlier_epoch = part_epoch < node_actor.epoch;
        when(design_has_a_tail && on_the_wire && fills_next_position && is_from_an_earlier_epoch)?;
        when(step_that_makes_it_could_run(state, record))?;
        self.stage(next, node, actor, record.key, record.op)
    }

    // ------------------------------------------------------------------ 4.9, FENCE's second value

    /// The part fills the next place of its epoch's area: the Snap first, then the next position of the
    /// list (G-POS). No G-EPOCH: the store takes any epoch's write.
    pub fn part_fills_next_place_of_its_area(&self, state: &KernelState, actor: Actor, epoch: Epoch, position: Position, record: Record) -> bool {
        let in_store = state.store_of(actor);
        let is_snap = matches!(record.op, RecordOp::Snap(..));
        match in_store.area(epoch).len() {
            0 => is_snap,
            stored => !is_snap && position as usize == in_store.snap_length(epoch) as usize + stored - 1,
        }
    }

    /// The part is at its place in its epoch's area.
    fn part_is_stored(&self, state: &KernelState, actor: Actor, epoch: Epoch, position: Position, record: Record) -> bool {
        let in_store = state.store_of(actor);
        let place = if matches!(record.op, RecordOp::Snap(..)) { Some(0) } else { (position as usize + 1).checked_sub(in_store.snap_length(epoch) as usize) };
        place.and_then(|place| in_store.area(epoch).get(place)) == Some(&record)
    }

    /// StoreReceive (4.9): the store appends the part to its epoch's area. It confirms nothing: a lost
    /// reply and a delivered one lead to the same Recheck, so the model has no lost reply here.
    fn store_receive_at_any_epoch(&self, state: &KernelState, next: &mut KernelState, part: Message) -> Enabled {
        let Message::Append(_, actor, epoch, position, record) = part else { return None };
        when(state.wire.contains(&part) && self.part_fills_next_place_of_its_area(state, actor, epoch, position, record))?;
        note_part_landing(state, next, record);
        note_part_landing_in_its_area(state, actor, epoch, record);
        let in_store = &mut next.store[actor.index()];
        match in_store.areas.iter_mut().find(|area| area.epoch == epoch) {
            Some(area) => area.records.push(record),
            None => {
                in_store.areas.push(StoreArea { epoch, records: vec![record] });
                in_store.areas.sort_by_key(|area| area.epoch);
            }
        }
        in_store.log = in_store.restore();
        Some(())
    }

    /// Recheck (4.9, G-RECHECK): once its part is stored the node reads the epoch record, and only if it
    /// finds its own epoch does it confirm the part: answers, replies and sends leave only now. The slot
    /// stays taken until then, so a node takes one write at a time (README, reduction 16). A rechecked
    /// Snap makes the node Holder: it serves only once the Snap is stored and rechecked.
    fn recheck(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        let Inflight { position, record } = node_actor.inflight?;
        let is_active = state.node(node).up && node_actor.role != Role::Follower;
        let epoch_is_current = state.store_of(actor).epoch == node_actor.epoch; // G-RECHECK
        let gate_is_passed = epoch_is_current || self.config.recheck == RecheckRule::Off;
        when(is_active && gate_is_passed && self.part_is_stored(state, actor, node_actor.epoch, position, record))?;
        let is_snap = matches!(record.op, RecordOp::Snap(..));
        let on_node = next.node_actor_mut(node, actor);
        on_node.inflight = None;
        on_node.view_area = node_actor.epoch;
        on_node.view_len = if is_snap { position } else { position + 1 };
        if is_snap {
            on_node.role = Role::Holder;
        } else {
            next.rechecked.insert((actor, record.key));
            self.confirmed(next, actor, position, record);
        }
        Some(())
    }

    /// Sync (4.1) under FENCE's second value: a passed epoch makes the node a Follower; a part not yet
    /// stored is sent again (G-SETTLE); a stored part waits for Recheck, since Sync confirms nothing here.
    /// A part that lost its place is forgotten, which only an Adopt as written can bring about.
    fn sync_with_no_confirm(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        if state.store_of(actor).epoch != node_actor.epoch {
            *next.node_actor_mut(node, actor) = NodeActor::default();
        } else if let Some(Inflight { position, record }) = node_actor.inflight {
            if self.part_fills_next_place_of_its_area(state, actor, node_actor.epoch, position, record) {
                next.wire.insert(Message::Append(node, actor, node_actor.epoch, position, record)); // G-SETTLE
            } else if !self.part_is_stored(state, actor, node_actor.epoch, position, record) {
                next.node_actor_mut(node, actor).inflight = None;
            }
        } else if node_actor.role == Role::Holder {
            self.load_view_from_store(next, node, actor);
        }
        Some(())
    }

    // ------------------------------------------------------------------ 4.4 claims

    /// ClaimResend (4.4): a lost claim request is sent again.
    fn claim_resend(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let PendingClaim { claim, item } = state.node_actor(node, actor).pending_claim?;
        let (_, _, op) = self.config.workload[item as usize];
        let request = Message::ClaimRequest(claim, self.slot_to_claim(op)?, LATEST_ATTEMPT);
        when(self.is_holder(state, node, actor) && !state.wire.contains(&request))?;
        when(self.may_send(state, node, actor))?; // G-RECHECK
        next.wire.insert(request);
        Some(())
    }

    /// GrantClaim (4.4): the holder actor decides a claim on a slot.
    fn grant_claim(&self, state: &KernelState, next: &mut KernelState, node: Node, request: Message) -> Enabled {
        let Message::ClaimRequest(claim, slot, attempt_is_latest) = request else { return None };
        let holder_actor = slot.holder_actor();
        when(state.wire.contains(&request) && self.is_serving(state, node, holder_actor))?;
        let view = self.view(state, node, holder_actor);
        let hold = view.hold[slot.index()];
        let already_decided = view.seen.iter().any(|entry| entry.key == RecordKey::Claim(claim));
        let is_own_earlier_claim = matches!(hold, Hold::Claimed(earlier) if earlier.actor == claim.actor);
        let is_claimed = matches!(hold, Hold::Claimed(_));
        if already_decided {
            when(self.may_send(state, node, holder_actor))?; // G-RECHECK
            let result = if hold.claim() == Some(claim) { ClaimResult::Granted } else { ClaimResult::Released };
            self.send_reply(next, Message::ClaimAnswer(claim, result));
        } else if hold == Hold::Free {
            self.stage(next, node, holder_actor, RecordKey::Claim(claim), RecordOp::Claim(claim, slot))?; // answered on confirm
        } else if is_own_earlier_claim {
            return None; // a's own earlier claim: its Check settles it first
        } else if is_claimed && self.grants_only_for_a_bound_slot() {
            return None; // candidate fix of finding 3 only
        } else {
            let view_is_fresh = self.view_is_fresh(state, node, holder_actor); // G-FRESH
            when(view_is_fresh)?;
            let named_actor = hold.claim()?.actor;
            self.note_taken_answer(state, next, claim, slot, named_actor);
            let is_true_of_the_waiting_attempt = attempt_is_latest || self.config.attempt_taken == AttemptTaken::Off; // Off: S-2(g)'s ghost: it is true now
            next.wire.insert(Message::ClaimAnswer(claim, ClaimResult::Taken(named_actor, is_true_of_the_waiting_attempt))); // taken(a2, t): the request's own t
        }
        Some(())
    }

    /// GotClaim (4.4): the claiming holder goes on, with the answer to its pending claim.
    fn got_claim(&self, state: &KernelState, next: &mut KernelState, node: Node, claim_answer: Message) -> Enabled {
        let Message::ClaimAnswer(claim, result) = claim_answer else { return None };
        let (actor, key) = (claim.actor, claim.key);
        let node_actor = state.node_actor(node, actor);
        let lease_is_held = state.node(node).leased; // G-LEASE
        when(state.wire.contains(&claim_answer) && self.is_holder(state, node, actor) && node_actor.inflight.is_none())?;
        let PendingClaim { claim: pending, item } = node_actor.pending_claim?;
        when(pending == claim && lease_is_held)?;
        let (_, _, op) = self.config.workload[item as usize];
        let (view, now) = (self.view(state, node, actor), self.clock(state, node));
        let view_is_fresh = self.view_is_fresh(state, node, actor); // G-FRESH
        let repeat = if self.repeats_are_keyed() { self.seen_unexpired(&view, RecordKey::Client(key), now) } else { None }; // Request's repeat test
        next.node_actor_mut(node, actor).pending_claim = None;
        match result {
            ClaimResult::Granted => {
                let key_in_seen = match self.config.gotclaim_seen { // "k not in its seen"
                    SeenReading::Unexpired => repeat.is_some(),
                    SeenReading::ExpiredOrNot => self.repeats_are_keyed() && view.seen.iter().any(|entry| entry.key == RecordKey::Client(key)),
                };
                if self.allowed(&view, op, Some(claim), false) && !key_in_seen {
                    self.stage(next, node, actor, RecordKey::Client(key), RecordOp::Client(op, Some(claim)))?; // G-CLAIM: carries ck
                    return Some(());
                }
                // answer as Request would, after G-FRESH; the claim waits for Check
                when(view_is_fresh)?;
                reached(StepWitness::GotClaimFallback);
                if let Some(first) = repeat {
                    if first.fingerprint != Some(op) {
                        self.answer(next, Answer::Conflict(actor, key, op, ConflictReason::Different))
                    } else {
                        reached(StepWitness::GotClaimFallbackReceipt);
                        note_repeat_answered(state, actor, first.position, node_actor.epoch); // claims-held: W-SC3 here too (CL-4)
                        self.answer(next, Answer::Receipt(actor, key, op, first.position))
                    }
                } else if matches!(op, ClientOp::Create(_)) && view.record != RecordState::Absent {
                    self.note_exists_answer(state, next, actor, key, now); // claims-held's S-2(h)
                    self.answer(next, Answer::Conflict(actor, key, op, ConflictReason::Exists));
                } else if !self.allowed(&view, op, None, true) {
                    self.answer(next, Answer::Refused(actor, key, op, node_actor.view_len, now));
                } else {
                    reached(StepWitness::GotClaimFallbackNoAnswer); // Request would claim again: no answer
                }
            }
            ClaimResult::Taken(named_actor, attempt_is_latest) => {
                when(self.config.attempt_taken != AttemptTaken::On || attempt_is_latest)?; // when t2 = t: only this attempt's own answer (R-21)
                self.note_taken_branch_reached(state, actor, key, now);
                when(self.config.fix == GotClaimFix::Off || view_is_fresh)?; // G-FRESH
                when(self.may_send(state, node, actor))?; // G-RECHECK
                if let (GotClaimFix::FreshRepeat, Some(first)) = (self.config.fix, repeat) { // a repeat, as Request would (G-FP)
                    let answer = if first.fingerprint == Some(op) {
                        note_repeat_answered(state, actor, first.position, node_actor.epoch); // claims-held: W-SC3 here too (CL-4)
                        Answer::Receipt(actor, key, op, first.position)
                    } else {
                        Answer::Conflict(actor, key, op, ConflictReason::Different)
                    };
                    self.answer(next, answer);
                    return Some(());
                }
                self.note_held_by_answer(state, next, claim, named_actor, attempt_is_latest, now);
                self.answer(next, Answer::Conflict(actor, key, op, ConflictReason::HeldBy(named_actor)));
            }
            ClaimResult::Released => {} // the client's retry starts a new attempt
        }
        Some(())
    }

    /// AskCheck (4.4): a claim has waited, so its holder actor asks the claiming actor about it.
    fn ask_check(&self, state: &KernelState, next: &mut KernelState, node: Node, slot: Slot) -> Enabled {
        let holder_actor = slot.holder_actor();
        when(self.is_holder(state, node, holder_actor))?;
        let Hold::Claimed(claim) = self.view(state, node, holder_actor).hold[slot.index()] else { return None };
        when(!state.wire.contains(&Message::Check(claim)))?;
        when(self.may_send(state, node, holder_actor))?; // G-RECHECK
        next.wire.insert(Message::Check(claim));
        Some(())
    }

    /// AnswerCheck (4.4): the claiming actor rules on its own claim.
    fn answer_check(&self, state: &KernelState, next: &mut KernelState, node: Node, check: Message) -> Enabled {
        let Message::Check(claim) = check else { return None };
        let node_actor = state.node_actor(node, claim.actor);
        let attempt_is_live = node_actor.pending_claim.is_some_and(|pending| pending.claim == claim); // a live attempt first
        let lease_is_held = state.node(node).leased; // G-LEASE
        when(state.wire.contains(&check) && self.is_holder(state, node, claim.actor) && node_actor.inflight.is_none())?;
        when(!attempt_is_live && lease_is_held)?;
        let view = self.view(state, node, claim.actor);
        if view.abandoned.contains(&claim) {
            when(self.may_send(state, node, claim.actor))?; // G-RECHECK
            self.send_reply(next, Message::CheckAnswer(claim, ABANDONED))
        } else if view.carried.contains(&claim) {
            when(self.may_send(state, node, claim.actor))?; // G-RECHECK
            next.wire.insert(Message::CheckAnswer(claim, BOUND))
        } else {
            self.stage(next, node, claim.actor, RecordKey::Abandon(claim), RecordOp::Abandon(claim))?; // G-ABANDON
        }
        Some(())
    }

    /// SettleClaim (4.4): the holder actor binds or releases the claim.
    fn settle_claim(&self, state: &KernelState, next: &mut KernelState, node: Node, slot: Slot, check_answer: Message) -> Enabled {
        let Message::CheckAnswer(claim, is_bound) = check_answer else { return None };
        let holder_actor = slot.holder_actor();
        when(state.wire.contains(&check_answer) && self.is_serving(state, node, holder_actor))?;
        let slot_holds_this_claim = self.view(state, node, holder_actor).hold[slot.index()] == Hold::Claimed(claim);
        when(slot_holds_this_claim)?;
        let (key, op) = if is_bound {
            (RecordKey::Bind(claim), RecordOp::Bind(claim))
        } else {
            (RecordKey::Release(claim), RecordOp::Release(claim)) // G-RELEASE
        };
        self.stage(next, node, holder_actor, key, op)
    }

    // ------------------------------------------------------------------ 4.3, for the GiveUp message

    /// Deliver (4.3): the sender's holder sends the GiveUp of its Close. AtMostOnce: sent at confirm.
    fn deliver(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let kernel_redelivers = self.config.msg_send != MsgSend::AtMostOnce;
        when(kernel_redelivers && self.is_holder(state, node, actor))?;
        let Some(OwnGiveUp { id, pending: true }) = self.view(state, node, actor).give_up else { return None }; // G-CONFIRMED
        when(!state.wire.contains(&Message::GiveUp(id)))?;
        when(self.may_send(state, node, actor))?; // G-RECHECK
        next.wire.insert(Message::GiveUp(id));
        Some(())
    }

    /// Receive (4.3): reg decides a GiveUp once.
    fn receive(&self, state: &KernelState, next: &mut KernelState, node: Node, message: Message) -> Enabled {
        let Message::GiveUp(give_up) = message else { return None };
        when(state.wire.contains(&message) && self.is_serving(state, node, Actor::Registry))?;
        let view = self.view(state, node, Actor::Registry);
        let already_decided = self.seen_unexpired(&view, RecordKey::Decide(give_up), self.clock(state, node)).is_some(); // G-MDEDUP
        if already_decided {
            when(self.may_send(state, node, Actor::Registry))?; // G-RECHECK
            self.send_reply(next, Message::GiveUpReply(give_up)); // the first decision again (always applied)
            reached(StepWitness::SecondCopyAfterDecision);
        } else {
            self.stage(next, node, Actor::Registry, RecordKey::Decide(give_up), RecordOp::Apply(give_up))?;
        }
        Some(())
    }

    /// ReceiveReply (4.3): the sender journals the GiveUp's outcome.
    fn receive_reply(&self, state: &KernelState, next: &mut KernelState, node: Node, reply: Message) -> Enabled {
        let Message::GiveUpReply(give_up) = reply else { return None };
        when(state.wire.contains(&reply) && self.is_serving(state, node, give_up.from))?;
        self.stage(next, node, give_up.from, RecordKey::Outcome(give_up), RecordOp::Outcome(give_up))
    }

    // ------------------------------------------------------------------ 4.8 faults, and the reduced rest

    /// Crash (4.8): the node loses all its memory.
    fn crash(&self, state: &KernelState, next: &mut KernelState, node: Node) -> Enabled {
        when(state.node(node).up && self.bound_left(state, CRASHES))?;
        count_bounded_step(next, CRASHES);
        *next.node_mut(node) = NodeState { up: false, leased: false, clock_offset: 0, actors: [NodeActor::default(); 4] };
        Some(())
    }

    /// Restart (4.8): a down node comes back, with any clock offset SKEW allows.
    fn restart(&self, state: &KernelState, next: &mut KernelState, node: Node, offset: ClockTime) -> Enabled {
        when(!state.node(node).up)?;
        next.node_mut(node).up = true;
        next.node_mut(node).clock_offset = offset;
        Some(())
    }

    /// Drop (4.8): a message is lost.
    fn drop_message(&self, state: &KernelState, next: &mut KernelState, message: Message) -> Enabled {
        when(state.wire.contains(&message) && self.bound_left(state, DROPS))?;
        count_bounded_step(next, DROPS);
        note_message_dropped(next, message);
        next.wire.remove(&message);
        Some(())
    }

    /// Lapse (reduced from 4.5): the lease runs out, or is revoked, so G-LEASE now fails.
    fn lapse(&self, state: &KernelState, next: &mut KernelState, node: Node) -> Enabled {
        when(state.node(node).up && state.node(node).leased && self.bound_left(state, LAPSES))?;
        self.note_lease_lapsing(state, node);
        count_bounded_step(next, LAPSES);
        next.node_mut(node).leased = false;
        Some(())
    }

    /// Renew (reduced from 4.5): a renewal lands and its reply is delivered.
    fn renew(&self, state: &KernelState, next: &mut KernelState, node: Node) -> Enabled {
        when(state.node(node).up && !state.node(node).leased)?;
        next.node_mut(node).leased = true;
        Some(())
    }

    /// Adopt (reduced from 4.5): clears inflight[n][a]. If the part was already sent, it may still land (F4).
    fn adopt(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor, part_was_sent: bool) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        let Inflight { position, record } = node_actor.inflight?;
        when(state.node(node).up && self.bound_left(state, ADOPTS))?;
        if part_was_sent { // F4: an older part is dropped; the slot held a newer part, already sent, which may still land
            when(self.config.adopt != AdoptRule::F4Default)?;
            reached(StepWitness::AdoptClearedSentPart);
        } else { // the part in the slot was not sent yet: it is dropped and never lands
            let part = Message::Append(node, actor, node_actor.epoch, position, record);
            when(state.wire.contains(&part))?;
            next.wire.remove(&part);
        }
        count_bounded_step(next, ADOPTS);
        next.node_actor_mut(node, actor).inflight = None;
        Some(())
    }

    /// Reload (4.2): Unload then Load, which reads the store with no epoch check. Unload's Serving,
    /// less G-LEASE: the lease may have run out between Unload and Load.
    fn reload(&self, state: &KernelState, next: &mut KernelState, node: Node, actor: Actor) -> Enabled {
        let node_actor = state.node_actor(node, actor);
        let nothing_outstanding = node_actor.inflight.is_none() && node_actor.pending_claim.is_none();
        when(self.is_holder(state, node, actor) && nothing_outstanding && self.bound_left(state, RELOADS))?;
        let view = self.view(state, node, actor);
        let give_up_is_pending = view.give_up.is_some_and(|own| own.pending);
        let a_slot_is_claimed = view.hold.iter().any(|hold| matches!(hold, Hold::Claimed(_)));
        let is_idle = !give_up_is_pending && !a_slot_is_claimed;
        let log = state.log_of(actor);
        let load_changes_something = node_actor.view_len as usize != log.len() || node_actor.view_area != state.store_of(actor).restored_area(); // otherwise it is a stutter
        when(is_idle && load_changes_something)?;
        note_reload(state, actor, node_actor.epoch);
        count_bounded_step(next, RELOADS);
        self.load_view_from_store(next, node, actor);
        Some(())
    }

    /// Tick (3.7): time moves on, only where WINDOW is set.
    fn tick(&self, state: &KernelState, next: &mut KernelState) -> Enabled {
        when(self.config.window.is_some() && state.now < self.config.max_time)?;
        next.now += 1;
        Some(())
    }

    /// Skew (4.8): a node's clock moves to another offset, only where WINDOW is set.
    fn skew(&self, state: &KernelState, next: &mut KernelState, node: Node, offset: ClockTime) -> Enabled {
        let offset_changes = state.node(node).clock_offset != offset;
        when(self.config.window.is_some() && offset_changes && self.bound_left(state, SKEWS))?;
        count_bounded_step(next, SKEWS);
        next.node_mut(node).clock_offset = offset;
        Some(())
    }

    /// Retry (ROUNDS 2): repeats are unbounded (2.1), so after an answer with no receipt the client
    /// may send again.
    fn retry(&self, state: &KernelState, next: &mut KernelState, item: WorkItem) -> Enabled {
        let (actor, key, op) = self.config.workload[item as usize];
        let got_a_receipt = state.answers.iter().any(|answer| {
            matches!(*answer, Answer::Receipt(receipt_actor, receipt_key, receipt_op, _) if (receipt_actor, receipt_key, receipt_op) == (actor, key, op))
        });
        when(self.second_round_may_begin(state, item) && !got_a_receipt)?;
        begin_second_round(next, item);
        Some(())
    }
}

/// The step that makes this record could have run: recoverTail's guard, beyond valid (4.9).
fn step_that_makes_it_could_run(state: &KernelState, record: Record) -> bool {
    let on_the_wire = |message: Message| state.wire.contains(&message);
    match record.op {
        RecordOp::Client(..) | RecordOp::Apply(_) => true,
        RecordOp::Claim(claim, slot) => {
            on_the_wire(Message::ClaimRequest(claim, slot, LATEST_ATTEMPT)) || on_the_wire(Message::ClaimRequest(claim, slot, OLDER_ATTEMPT))
        }
        RecordOp::Bind(claim) => on_the_wire(Message::CheckAnswer(claim, BOUND)),
        RecordOp::Release(claim) => on_the_wire(Message::CheckAnswer(claim, ABANDONED)),
        RecordOp::Abandon(claim) => on_the_wire(Message::Check(claim)),
        RecordOp::Outcome(give_up) => on_the_wire(Message::GiveUpReply(give_up)),
        RecordOp::Snap(..) => false, // recoverTail does not run under the value that has Snaps
    }
}
