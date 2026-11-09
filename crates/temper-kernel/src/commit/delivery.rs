//! Work after the commit: a commit's intents and messages, carried out from the log (S-WORK-05, S-WORK-15), each ending
//! in a typed outcome its actor's log journals (S-WORK-09).
//!
//! What is pending is what folding the log gives, as the protocol has it (`out` in 3.2), so no row of its own holds it
//! and a holder that restores a commit has that commit's work: a send a replaced holder's fence dropped included. The
//! actor's one work timer wakes whoever holds it. A run of that timer does one thing: it ends one message past its
//! bound, or it runs one intent, as one commit, or with neither to do it sends each receiver its next message and comes
//! back later, so a message goes at least once. `may_go_next` says which go next, so a receiver gets its next message
//! only once the earlier one's outcome is in this log. All of it reads the log in its own transaction and nothing of
//! the request that made the commit, and a send leaves only behind the reply gate, so only from a confirmed commit.
//!
//! The receiver decides a copy against its own log at the position it fills, under the key its sender's commit stored:
//! a key it holds is answered from its dedup entry, and a refusal is a commit holding that key and why. What comes back
//! is one more delivery, which returns nothing, and the sender journals it in the one commit that takes the path it
//! declared for that end.
//!
//! What other units build on this: a message's receiver is the id it names, since no message yet reaches a child of
//! another actor's group, and a message to another app, a module and an outside call are not delivered here (S-WORK-06,
//! S-MODULE-11, S-WORK-07), so their follow-ons wait in their commit.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::limits::{MESSAGE_RESEND_BOUND, MESSAGE_RESEND_FIRST, MESSAGE_RESEND_MOST, message_ends_unknown_after};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_step::Planned;
use temper_step::explore::{FollowOn, PendingRow, may_go_next};

use super::{
    CommitCause, CommitKey, CommitRecord, LogSoFar, MessageEnded, MessageOutcome, MoveMachine, MoveReply, MoveRequest,
    Origin, Stored, kernel_request, seam_ms, wake_for_work,
};
use crate::claims::{ClaimFact, given_up};
use crate::dedup::{Settled, outcome_key};
use crate::log::{Reader, put_bytes, put_text, read_value, write_value};
use crate::{MachineError, Txn};

/// The first byte of a copy of a message, as [`Copy::to_bytes`] writes it.
pub(super) const COPY: u8 = b'd';
/// The first byte of a receiver's answer, as [`Answer::to_bytes`] writes it.
pub(super) const ANSWER: u8 = b'o';

/// A time as the seam's milliseconds. A commit's time comes from the seam's clock, so it can say one.
pub(super) fn ms_of(time: &Time) -> Result<u64, MachineError> {
    seam_ms(time).ok_or_else(|| MachineError(String::from("a commit's time is no time the seam can hold")))
}

/// Does a move that left these follow-ons leave work for this file to carry out?
pub(super) fn leaves_work(follow_ons: &[Planned<Value>]) -> bool {
    follow_ons.iter().any(is_work)
}

const fn is_work(follow_on: &Planned<Value>) -> bool {
    matches!(follow_on, Planned::Intent { .. } | Planned::Message { .. })
}

/// One intent or message a commit left, with what its commit says of it, until it ends.
#[derive(Clone, Debug)]
pub(in crate::commit) struct Pending {
    /// The position of the commit that holds it, which is its cause.
    position: u64,
    /// Its place among that commit's follow-ons.
    step: u64,
    /// The key that commit stored for it (S-COMMIT-03).
    key: CommitKey,
    follow_on: Planned<Value>,
    /// The record that commit moved, whose declared paths an outcome takes.
    record: OpaqueId,
    /// That commit's time, from which a message's bound is counted.
    at: Time,
    principal: Principal,
    trace_context: Vec<u8>,
    control_position: u64,
}

impl Pending {
    /// The bare name of the actor a message goes to. Its id names it.
    fn receiver(&self) -> Option<&str> {
        match &self.follow_on {
            Planned::Message {
                to: Value::Id { id, .. },
                ..
            } => Some(id.as_str()),
            _ => None,
        }
    }

    const fn is_message(&self) -> bool {
        matches!(self.follow_on, Planned::Message { .. })
    }

    /// A move this work makes, as the identity its commit stored (S-AUTH-07).
    fn move_of(&self, action: Name, record: OpaqueId, input: &BTreeMap<Name, Value>) -> MoveRequest {
        MoveRequest {
            action,
            record,
            input: input
                .iter()
                .map(|(key, value)| (String::from(key.as_str()), value.clone()))
                .collect(),
            principal: self.principal.clone(),
            key: String::new(),
            trace_context: self.trace_context.clone(),
            platform_positions: Vec::new(),
        }
    }

    /// A copy of this message as this actor sends it, unless it is past its bound or names no actor.
    fn copy_from(&self, from: &str, now_ms: u64) -> Result<Option<(String, Vec<u8>)>, MachineError> {
        let (Some(to), Planned::Message { action, input, .. }) = (self.receiver(), &self.follow_on) else {
            return Ok(None);
        };
        if now_ms >= ms_of(&self.at)?.saturating_add(MESSAGE_RESEND_BOUND.value().0) {
            return Ok(None);
        }
        let copy = Copy {
            from: String::from(from),
            sent_at: self.position,
            step: self.step,
            key: self.key.clone(),
            at: self.at.clone(),
            control_position: self.control_position,
            request: self.move_of(action.clone(), OpaqueId::new(String::from(to)), input),
        };
        Ok(Some((String::from(to), copy.to_bytes()?)))
    }
}

/// One copy of a message on its way to its receiver.
struct Copy {
    /// The bare name of the actor that sent it, which its answer comes back to.
    from: String,
    sent_at: u64,
    step: u64,
    key: CommitKey,
    /// Its commit's time, which a receiver reads to drop a copy past the bound.
    at: Time,
    /// The control position its sender ran under, which its receiver must have reached (S-VERIFY-02).
    control_position: u64,
    /// The move it asks of its receiver.
    request: MoveRequest,
}

impl Copy {
    fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![COPY];
        put_text(&self.from, &mut out);
        self.sent_at.encode(&mut out);
        self.step.encode(&mut out);
        self.key.put(&mut out);
        write_value(&Value::Time(self.at.clone()), &mut out)?;
        self.control_position.encode(&mut out);
        put_bytes(&self.request.to_bytes()?, &mut out);
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        if reader.byte()? != COPY {
            return Err(InputError::Malformed {
                reading: "a copy of a message's kind",
            }
            .into());
        }
        let from = reader.text()?;
        let sent_at = reader.number()?;
        let step = reader.number()?;
        let key = CommitKey::read(&mut reader)?;
        let Value::Time(at) = read_value(&mut reader)? else {
            return Err(InputError::Malformed {
                reading: "a copy of a message's time",
            }
            .into());
        };
        let control_position = reader.number()?;
        let request = MoveRequest::from_bytes(&reader.bytes()?)?;
        reader.finished()?;
        Ok(Self {
            from,
            sent_at,
            step,
            key,
            at,
            control_position,
            request,
        })
    }
}

/// How a receiver decided a message, on its way back to the sender.
struct Answer {
    key: CommitKey,
    outcome: MessageOutcome,
}

impl Answer {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = alloc::vec![ANSWER];
        self.key.put(&mut out);
        self.outcome.put(&mut out);
        out
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        if reader.byte()? != ANSWER {
            return Err(InputError::Malformed {
                reading: "a message's answer's kind",
            }
            .into());
        }
        let key = CommitKey::read(&mut reader)?;
        let outcome = MessageOutcome::read(&mut reader)?;
        reader.finished()?;
        Ok(Self { key, outcome })
    }
}

impl LogSoFar {
    /// What one commit does to the work pending: an outcome ends a message, a move under an intent's key ends that
    /// intent, and what it leaves is pending from here.
    pub(super) fn follow_work(&mut self, commit: &CommitRecord) -> Result<(), MachineError> {
        if let Some(outcome) = &commit.message_outcome {
            self.pending.remove(&(outcome.sent_at, outcome.step));
        }
        if commit.cause == CommitCause::Move(Cause::IntentDelivery) {
            self.pending.retain(|_, one| one.key != commit.key);
        }
        for ((step, follow_on), key) in (0_u64..).zip(&commit.follow_ons).zip(&commit.follow_on_keys) {
            if !is_work(follow_on) {
                continue;
            }
            // A move writes its own record first, whatever else it writes.
            let Some(own) = commit.written.first() else {
                return Err(MachineError(format!(
                    "the commit at {} left work and wrote no record",
                    commit.position
                )));
            };
            self.pending.insert(
                (commit.position, step),
                Pending {
                    position: commit.position,
                    step,
                    key: key.clone(),
                    follow_on: follow_on.clone(),
                    record: own.id.clone(),
                    at: commit.commit_time.clone(),
                    principal: commit.principal.clone(),
                    trace_context: commit.trace_context.clone(),
                    control_position: commit.control_position,
                },
            );
        }
        Ok(())
    }

    /// The pending work as `may_go_next` reads it: in log order, each actor it goes to a lane of its own, and an intent
    /// a message from this actor to itself. A message that names no actor is in no lane, and waits to end unknown.
    fn rows(&self, me: &str) -> Vec<PendingRow<&Pending>> {
        let mut lanes = BTreeMap::from([(me, 0_u64)]);
        let mut rows = Vec::new();
        for (place, one) in (0_u64..).zip(self.pending.values()) {
            let to = if one.is_message() { one.receiver() } else { Some(me) };
            let Some(to) = to else {
                continue;
            };
            let next = u64::try_from(lanes.len()).unwrap_or(u64::MAX);
            let lane = *lanes.entry(to).or_insert(next);
            rows.push(PendingRow {
                follow_on: FollowOn::Queued { from: 0, to: lane },
                position: place,
                held: false,
                journal_only: None,
                delivers: one,
            });
        }
        rows
    }

    /// When a run that sent what it could comes back: after as long as the youngest message has waited, within the
    /// limits, and no later than when the first of them ends. So a message nobody answers costs a send per wait.
    fn next_wake_ms(&self, now_ms: u64) -> Result<u64, MachineError> {
        let mut youngest = 0_u64;
        let mut first_end = u64::MAX;
        for one in self.pending.values() {
            let at = ms_of(&one.at)?;
            youngest = youngest.max(at);
            first_end = first_end.min(at.saturating_add(message_ends_unknown_after().0));
        }
        let wait = now_ms
            .saturating_sub(youngest)
            .clamp(MESSAGE_RESEND_FIRST.value().0, MESSAGE_RESEND_MOST.value().0);
        Ok(now_ms.saturating_add(wait).min(first_end))
    }
}

impl MoveMachine {
    /// This actor's bare name. A machine in no actor's scope carries out no work.
    fn named(&self) -> Result<String, MachineError> {
        self.actor
            .clone()
            .ok_or_else(|| MachineError(String::from("a machine in no actor's scope has no one to send as")))
    }

    /// One run of the work timer, as this file's head says.
    pub(super) fn run_work(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = LogSoFar::read(self.table.app(), txn)?;
        if log.pending.is_empty() {
            return Ok(());
        }
        let me = self.named()?;
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        let unknown_after = message_ends_unknown_after().0;
        let mut past_its_bound = None;
        for one in log.pending.values() {
            if one.is_message() && now_ms >= ms_of(&one.at)?.saturating_add(unknown_after) {
                past_its_bound = Some(one.clone());
                break;
            }
        }
        let left = log.pending.len() > 1;
        if let Some(one) = past_its_bound {
            self.end_message(log, &one, MessageEnded::Unknown, txn)?;
            return if left { wake_for_work(now_ms, txn) } else { Ok(()) };
        }
        let intent = {
            let rows = log.rows(&me);
            let allowed = may_go_next(&rows);
            let intent = allowed.iter().find(|row| !row.delivers.is_message());
            let intent = intent.map(|row| row.delivers.clone());
            if intent.is_none() {
                for row in &allowed {
                    if let Some((to, body)) = row.delivers.copy_from(&me, now_ms)? {
                        txn.send(&to, row.delivers.position, body);
                    }
                }
            }
            intent
        };
        let Some(intent) = intent else {
            return wake_for_work(log.next_wake_ms(now_ms)?, txn);
        };
        self.run_intent(log, &intent, txn)?;
        if left { wake_for_work(now_ms, txn) } else { Ok(()) }
    }

    /// The host has spent this timer's retries on a run that failed. The work is not ended, so the timer goes back.
    pub(super) fn work_gave_up(&self, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = LogSoFar::read(self.table.app(), txn)?;
        if log.pending.is_empty() {
            return Ok(());
        }
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        wake_for_work(now_ms.saturating_add(MESSAGE_RESEND_MOST.value().0), txn)
    }

    /// One intent, as a move of this actor under the key its commit stored. A refused one commits its cause and why.
    fn run_intent(&mut self, log: LogSoFar, intent: &Pending, txn: &mut impl Txn) -> Result<(), MachineError> {
        let Planned::Intent { action, on, input } = &intent.follow_on else {
            return Err(MachineError(String::from("only an intent runs as an intent")));
        };
        let record = match on {
            Some((_, Value::Id { id, .. })) => id.clone(),
            _ => intent.record.clone(),
        };
        let request = intent.move_of(action.clone(), record, input);
        let origin = Origin {
            key: intent.key.clone(),
            caused_by: Some(intent.position),
            fired: None,
            message_outcome: None,
            grants: &[],
        };
        let position = log.next_position;
        self.commit_from(position, log, &request, Cause::IntentDelivery, origin, txn)?;
        Ok(())
    }

    /// How a message ended, in the one commit that journals it with its cause and takes the path its sender declared
    /// for that end. With no such path it is a row that says so and writes nothing.
    fn end_message(
        &mut self,
        log: LogSoFar,
        message: &Pending,
        ended: MessageEnded,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let Planned::Message { paths, .. } = &message.follow_on else {
            return Err(MachineError(String::from("only a message ends as a message")));
        };
        let path = match &ended {
            MessageEnded::Applied => &paths.applied,
            MessageEnded::Refused { .. } => &paths.refused,
            MessageEnded::Unknown => &paths.unknown,
        };
        let outcome = MessageOutcome {
            sent_at: message.position,
            step: message.step,
            ended,
        };
        let key = outcome_key(&message.key);
        let position = log.next_position;
        if let Some(path) = path {
            let no_input = BTreeMap::new();
            let request = message.move_of(path.clone(), message.record.clone(), &no_input);
            let origin = Origin {
                key,
                caused_by: Some(message.position),
                fired: None,
                message_outcome: Some(outcome),
                grants: &[],
            };
            self.commit_from(position, log, &request, Cause::Message, origin, txn)?;
            return Ok(());
        }
        let mut stored = Stored::at(key, log.commit_time(txn.now()), log.next_due());
        stored.caused_by = Some(message.position);
        stored.message_outcome = Some(outcome);
        let request = kernel_request(message.trace_context.clone())?;
        let cause = CommitCause::Move(Cause::Message);
        Self::append_commit(&self.serving, &request, cause, position, stored, txn)?;
        Ok(())
    }

    /// A copy of a message reaches its receiver. A copy past the bound on this log's time, or from a sender ahead of
    /// the control position this holder serves, is dropped unanswered, and its sender's next copy may find it ready.
    /// A key this log holds is answered from its entry. Anything else is decided here, once, as one commit, and a
    /// failure to decide it commits nothing and says nothing, so it is never taken for a refusal.
    pub(super) fn receive(&mut self, bytes: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let copy = Copy::from_bytes(bytes)?;
        let log = LogSoFar::read(self.table.app(), txn)?;
        let now = log.commit_time(txn.now());
        let too_late = ms_of(&now)? >= ms_of(&copy.at)?.saturating_add(MESSAGE_RESEND_BOUND.value().0);
        if too_late || self.serving.control_position < copy.control_position {
            return Ok(Vec::new());
        }
        let ended = match log.answering(&copy.key, &now)? {
            Some(entry) => match &entry.settled {
                Settled::Applied => MessageEnded::Applied,
                Settled::Refused(reason) => MessageEnded::Refused { reason: reason.clone() },
            },
            None => match given_up(&copy.request) {
                // The kernel's own message: a value given up (S-COMMIT-04), which runs no action of the app's. It frees
                // the slot only if the hold still names the actor that gave it up, which the fold says (L-9).
                Some(slot) => {
                    let how = (copy.key.clone(), CommitCause::Move(Cause::Message));
                    let by = copy.from.clone();
                    self.commit_claim_fact(&log, how, ClaimFact::GivenUp { slot, by }, txn)?;
                    MessageEnded::Applied
                }
                None => {
                    let origin = Origin {
                        key: copy.key.clone(),
                        caused_by: None,
                        fired: None,
                        message_outcome: None,
                        grants: &[],
                    };
                    let position = log.next_position;
                    match self
                        .commit_from(position, log, &copy.request, Cause::Message, origin, txn)?
                        .0
                    {
                        MoveReply::Refused { reason } => MessageEnded::Refused { reason },
                        MoveReply::Applied { .. } | MoveReply::Replayed { .. } => MessageEnded::Applied,
                    }
                }
            },
        };
        let outcome = MessageOutcome {
            sent_at: copy.sent_at,
            step: copy.step,
            ended,
        };
        let answer = Answer { key: copy.key, outcome };
        txn.send(&copy.from, copy.sent_at, answer.to_bytes());
        Ok(Vec::new())
    }

    /// A receiver's answer comes back. Only the message it names can end, and only once, so a repeat, or an answer to
    /// a commit a lost tail once held at that position, finds nothing. The next message to that receiver goes now.
    pub(super) fn hear(&mut self, bytes: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let answer = Answer::from_bytes(bytes)?;
        let mut log = LogSoFar::read(self.table.app(), txn)?;
        let place = (answer.outcome.sent_at, answer.outcome.step);
        let ended = log.pending.get(&place);
        if !ended.is_some_and(|one| one.is_message() && one.key == answer.key) {
            return Ok(Vec::new());
        }
        let Some(message) = log.pending.remove(&place) else {
            return Ok(Vec::new());
        };
        let me = self.named()?;
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        let next = {
            let rows = log.rows(&me);
            let allowed = may_go_next(&rows);
            let next = allowed
                .iter()
                .find(|row| row.delivers.is_message() && row.delivers.receiver() == message.receiver());
            next.map(|row| row.delivers.copy_from(&me, now_ms))
                .transpose()?
                .flatten()
        };
        if let Some((to, body)) = next {
            txn.send(&to, message.position, body);
        }
        self.end_message(log, &message, answer.outcome.ended, txn)?;
        Ok(Vec::new())
    }
}
