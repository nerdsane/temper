//! Section 3.2 of the protocol: records, and what a log prefix means (fold, allowed, valid).

use crate::config::*;
use crate::state::*;

/// A message stored in b's Send commit: its id (MessageId) and the commit's cp and at. Its
/// receiver, operation and declared rejection path follow from the Send (Work::receiver; Bounced
/// for SendC only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Message { pub id: MessageId, pub control_position: Version, pub at: Time }

/// What a view stands for: the first `length` records of the area of `area_epoch`, or under
/// FENCE's first value, where there are no areas, of the log (`area_epoch` 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct View { pub area_epoch: Epoch, pub length: Position }

pub const EMPTY_VIEW: View = View { area_epoch: 0, length: 0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MessageOutcome { Applied, Refused, Unknown, Ended }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Client(ClientKey),
    Decide(MessageId),  // digest(m)
    Outcome(MessageId), // digest(m, outcome)
    Fire(Position),     // fk(b, j)
    Snap,               // digest(a, e, snap): one per area, and never in a list (4.9)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Operation {
    Client(ClientKey), // the workload operation of key k
    Apply(Message),
    Reject(Message),
    Outcome(MessageId, MessageOutcome),
    Fire { arming: Position, applied: bool }, // MSG_SEND = AtMostOnce: the resend arming at a position
    Snap(View), // FENCE's second value: the first record of an area, carrying the list a load read
}

/// A record (3.2) without its epoch and by fields (R4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Record { pub key: Key, pub operation: Operation, pub at: Time, pub control_position: Version }

impl Record {
    /// The message this record, a commit of a Send at this position, stores.
    pub fn stored_message(&self, key: ClientKey, commit_position: Position) -> Message {
        Message { id: MessageId { key, commit_position }, control_position: self.control_position, at: self.at }
    }
    /// Snap(L): its list as a view, which the store reads when the Snap lands (4.9). No step
    /// reads a Snap's at or cp, since the record is not in the list a fold reads.
    pub fn snap_of(restored: View) -> Record {
        Record { key: Key::Snap, operation: Operation::Snap(restored), at: 0, control_position: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RecordState { #[default] Absent, Open }

/// fold's `out`: a message, the position of its commit, its outcome (None: pending).
#[derive(Clone, Copy, Debug)]
pub struct OutboxEntry { pub message: Message, pub commit_position: Position, pub outcome: Option<MessageOutcome> }

/// fold's `seen`: the dedup index. `decision_applied` is what a decision settled, applied or
/// refused, and None for every other record (3.2, R-12).
#[derive(Clone, Copy, Debug)]
pub struct DedupEntry { pub key: Key, pub position: Position, pub at: Time, pub decision_applied: Option<bool> }

/// MSG_SEND = AtMostOnce: a message id the receiver's app has applied.
#[derive(Clone, Copy, Debug)]
pub struct AppliedId { pub id: MessageId, pub at: Time }

/// MSG_SEND = AtMostOnce: fold's `live`, a resend arming.
#[derive(Clone, Copy, Debug)]
pub struct ResendArming { pub position: Position, pub due: Time, pub message_id: MessageId }

/// fold(L) (3.2), the parts this mechanism reads.
#[derive(Clone, Debug, Default)]
pub struct FoldedLog {
    pub record_c: RecordState, // record C at g
    pub record_b: RecordState, // record B at b
    pub bounced: bool,         // B's field
    pub outbox: Vec<OutboxEntry>,
    pub dedup_index: Vec<DedupEntry>,
    pub control_position: Version,
    pub applied_ids: Vec<AppliedId>,
    pub resend_armings: Vec<ResendArming>,
}

impl FoldedLog {
    pub fn outbox_entry(&self, id: MessageId) -> Option<&OutboxEntry> {
        self.outbox.iter().find(|entry| entry.message.id == id)
    }
    pub fn pending(&self, id: MessageId) -> Option<OutboxEntry> {
        self.outbox_entry(id).filter(|entry| entry.outcome.is_none()).copied()
    }
    pub fn no_message_pending(&self) -> bool {
        self.outbox.iter().all(|entry| entry.outcome.is_some())
    }
    pub fn index_entry(&self, key: Key) -> Option<&DedupEntry> {
        self.dedup_index.iter().find(|entry| entry.key == key)
    }
    pub fn resend_arming(&self, position: Position) -> Option<&ResendArming> {
        self.resend_armings.iter().find(|arming| arming.position == position)
    }
}

impl MessagesModel {
    /// "Unexpired" (3.2): at + WINDOW > now, so with WINDOW none nothing expires.
    pub fn unexpired(&self, at: Time, now: Time) -> bool {
        self.config.window.is_none_or(|window| at + window > now)
    }

    /// The index entry of a key, if it has not expired at `now`.
    pub fn unexpired_entry<'a>(&self, folded: &'a FoldedLog, key: Key, now: Time) -> Option<&'a DedupEntry> {
        folded.index_entry(key).filter(|entry| self.unexpired(entry.at, now))
    }

    /// MSG_SEND = AtMostOnce: the receiver's app remembers applying this message at `now`.
    pub fn applied_and_unexpired(&self, folded: &FoldedLog, id: MessageId, now: Time) -> bool {
        folded.applied_ids.iter().any(|applied| applied.id == id && self.unexpired(applied.at, now))
    }

    /// fold(L) (3.2).
    pub fn fold(&self, log: &[Record]) -> FoldedLog {
        let mut folded = FoldedLog::default();
        let at_most_once = self.config.at_most_once();
        for (position, record) in log.iter().enumerate() {
            let position = position as Position;
            let decision_applied = match record.operation {
                Operation::Apply(_) => Some(true),
                Operation::Reject(_) => Some(false),
                _ => None,
            };
            let new_entry = DedupEntry { key: record.key, position, at: record.at, decision_applied };
            match folded.dedup_index.iter().position(|entry| entry.key == record.key) {
                None => folded.dedup_index.push(new_entry),
                Some(i) if !self.unexpired(folded.dedup_index[i].at, record.at) => folded.dedup_index[i] = new_entry,
                _ => {}
            }
            folded.control_position = record.control_position;
            match record.operation {
                Operation::Client(key) => match self.config.workload[key as usize] {
                    Work::Spawn => folded.record_c = RecordState::Open,
                    Work::CreateB => folded.record_b = RecordState::Open,
                    _ => {
                        let message = record.stored_message(key, position);
                        folded.outbox.push(OutboxEntry { message, commit_position: position, outcome: None });
                        if at_most_once {
                            folded.resend_armings.push(ResendArming { position, due: record.at + 1, message_id: message.id });
                        }
                    }
                },
                // the operation itself (an Arm at g or b, a Ping at o) changes nothing read here (R16)
                Operation::Apply(message) if at_most_once => {
                    folded.applied_ids.retain(|applied| applied.id != message.id);
                    folded.applied_ids.push(AppliedId { id: message.id, at: record.at });
                }
                Operation::Apply(_) | Operation::Reject(_) => {}
                Operation::Outcome(id, outcome) => {
                    if let Some(entry) = folded.outbox.iter_mut().find(|entry| entry.message.id == id) {
                        entry.outcome = Some(outcome);
                    }
                    if outcome == MessageOutcome::Refused && self.config.declares_bounced(id) {
                        folded.bounced = true; // the declared rejection path, in the Outcome record
                    }
                }
                Operation::Fire { arming, applied } => {
                    let message_id = folded.resend_arming(arming).map(|armed| armed.message_id);
                    folded.resend_armings.retain(|armed| armed.position != arming);
                    if let (true, Some(message_id)) = (applied, message_id) {
                        // the resend arms again at its own at + 1
                        folded.resend_armings.push(ResendArming { position, due: record.at + 1, message_id });
                    }
                }
                Operation::Snap(_) => {}
            }
        }
        folded
    }

    /// fold(view[n][a]) (3.4).
    pub fn view(&self, state: &KernelState, node: Node, actor: Actor) -> FoldedLog {
        self.fold(state.store(actor).records_of(state.actor_on(node, actor).view))
    }

    /// allowed(S, op, v) (3.2) for a client operation under version v.
    pub fn app_allows(&self, folded: &FoldedLog, key: ClientKey, version: Version) -> bool {
        match self.config.workload[key as usize] {
            Work::Spawn => folded.record_c == RecordState::Absent,
            Work::CreateB => folded.record_b == RecordState::Absent,
            Work::SendB => version < 1, // change 1 removes only b's intent to itself
            Work::SendC | Work::SendO => true,
        }
    }

    /// allowed(S, m.op, v) (3.2) for the operation a message carries.
    pub fn receiver_rule_allows(&self, folded: &FoldedLog, message: &Message) -> bool {
        match self.config.receiver_of(message.id) {
            Actor::G => folded.record_c == RecordState::Open, // Arm(C, 1)
            Actor::B => folded.record_b == RecordState::Open, // Arm(B, 1)
            Actor::O => true,                                 // Ping
        }
    }

    /// Receive's decision for a message at its receiver: None if G-SCHEMA refuses it, else
    /// whether the receiver's rule allows it.
    pub fn decide_message(&self, state: &KernelState, actor: Actor, folded: &FoldedLog, message: &Message) -> Option<bool> {
        if actor == Actor::O && state.other_app_version > 0 {
            return None; // G-SCHEMA: checked at delivery (accepts(w, Ping) only for w = 0)
        }
        Some(self.receiver_rule_allows(folded, message))
    }

    /// valid(S, r) (3.2), for the records this model makes.
    pub fn valid(&self, folded: &FoldedLog, record: &Record) -> bool {
        if self.config.barrier_before_answer() && record.control_position < folded.control_position {
            return false; // G-CP: never back
        }
        let key_is_checked = match record.operation {
            Operation::Fire { .. } => false,
            Operation::Apply(_) | Operation::Reject(_) => self.config.kernel_redelivers(),
            _ => true,
        };
        if key_is_checked && self.unexpired_entry(folded, record.key, record.at).is_some() {
            return false; // G-DEDUP and G-MDEDUP
        }
        match record.operation {
            Operation::Client(key) => self.app_allows(folded, key, record.control_position),
            Operation::Apply(message) => self.receiver_rule_allows(folded, &message),
            Operation::Reject(_) => true,
            Operation::Outcome(id, _) => folded.pending(id).is_some(),
            Operation::Fire { arming, .. } => folded.resend_arming(arming).is_some(), // G-LIVE
            Operation::Snap(_) => true, // staged by Recover, which reads no fold
        }
    }
}
