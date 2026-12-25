//! Work after the commit: a commit's intents and messages, carried out from the log (S-WORK-05, S-WORK-15), each ending
//! in a typed outcome its actor's log journals (S-WORK-09).
//!
//! What is pending is what folding the log gives, as the protocol has it (`out` in 3.2), so no row of its own holds it
//! and a holder that restores a commit has that commit's work: a send a replaced holder's fence dropped included. The
//! actor's one wake-up behind pending work wakes whoever holds it, and it is the outside effects' too (S-WORK-07), so
//! whatever sets it comes no later than either asks. A run of that timer does one thing: it ends one message past its
//! bound, or it runs one intent, as one commit, or with neither to do it sends each receiver its next message and comes
//! back later, so a message goes at least once. `may_go_next` says which go next, so a receiver gets its next message
//! only once the earlier one's outcome is in this log. All of it reads the log in its own transaction and nothing of
//! the request that made the commit, and a send leaves only behind the recheck, so only from a confirmed commit.
//!
//! The receiver decides a copy against its own log at the position it fills, under the key its sender's commit stored:
//! a key it holds is answered from its dedup entry, and a refusal is a commit holding that key and why. What comes back
//! is one more delivery, which returns nothing, and the sender journals it in the one commit that takes the path it
//! declared for that end.
//!
//! Every message goes to the actor the actor names for its receiver's type and id, as a node is asked, whoever sends it.
//! A make is such a message (decision 146): its record type's initial action, asked of the actor that type and the id
//! its sender gave name. Its receiver decides it as any first move, so on a record that is there it is
//! refused and writes nothing, and a make if missing that hears so goes on by the path its sender declared for applied.
//!
//! A grant's follow-on is a message too (S-IR-04): it goes to the app's control actor, which decides it as a change of
//! the app's grants under the key its sender's commit stored ([`GrantCopy`]), and answers it as any receiver does, so its
//! sender takes the path it declared for that end (S-POLICY-03).
//!
//! What other units build on this: a message's receiver is the id it names, since no message yet reaches a child of
//! another actor's group, and a message to another app and a module are not delivered here (S-WORK-06, S-MODULE-11),
//! so their follow-ons wait in their commit. An outside call goes by [`effects`](crate::effects).

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::limits::{EFFECT_WAKE_AFTER, MESSAGE_COPY_WAIT, MESSAGE_RESEND_BOUND, message_ends_unknown_after};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_step::Planned;
use temper_step::explore::{FollowOn, PendingRow, may_go_next};

use super::checkpoint::CheckpointForm;
use super::{
    Carried, CommitCause, CommitKey, CommitRecord, KernelCause, LogSoFar, MessageEnded, MessageOutcome, MoveMachine,
    MoveReply, MoveRequest, RefusedFor, Slot, Stored, kernel_request, seam_ms, set_wake,
};
use crate::caller::CauseStanding;
use crate::claims::{ClaimFact, give_up_message, give_ups_in, name_to_send_to};
use crate::control::{CONTROL_ACTOR, GrantAsked};
use crate::dedup::{Settled, minted_id, outcome_key};
use crate::log::{
    Reader, malformed, put_bytes, put_text, read_follow_on, read_value, write, write_follow_on, write_value,
};
use crate::{MachineError, Txn};

/// A time as the seam's milliseconds. A commit's time comes from the seam's clock, so it can say one.
pub(super) fn ms_of(time: &Time) -> Result<u64, MachineError> {
    seam_ms(time).ok_or_else(|| MachineError(String::from("a commit's time is no time the seam can hold")))
}

/// Does a move that left these follow-ons leave work for this file to carry out?
pub(super) fn leaves_work(follow_ons: &[Planned<Value>]) -> bool {
    follow_ons.iter().any(is_work)
}

const fn is_work(follow_on: &Planned<Value>) -> bool {
    matches!(
        follow_on,
        Planned::Intent { .. }
            | Planned::Message { .. }
            | Planned::GiveUp { .. }
            | Planned::Make { .. }
            | Planned::MakeMinted { .. }
            | Planned::Grant { .. }
    )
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
    /// That record's type, whose actions those paths and an intent on that record are (S-IR-05), and as which a
    /// message names its sender to its receiver (decision 191 (j)).
    of_type: Name,
    /// That commit's time, from which a message's bound is counted.
    at: Time,
    principal: Principal,
    /// Whether that commit's cause may change an app itself (S-AUTH-02), which a grant it asks is decided under.
    standing: CauseStanding,
    trace_context: Vec<u8>,
    control_position: u64,
}

impl Pending {
    /// What a checkpoint holds of one intent or message with no end yet (S-LOG-10): all its commit says of it, so a log
    /// folded from the checkpoint sends it, ends it or gives it up as one folded from that commit does.
    pub(super) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        write_u64(self.position, out);
        write_u64(self.step, out);
        self.key.put(out)?;
        write_follow_on(&self.follow_on, out)?;
        write(&self.record, out)?;
        put_text(self.of_type.as_str(), out)?;
        write(&self.at, out)?;
        write(&self.principal, out)?;
        put_bytes(&self.trace_context, out)?;
        write_u64(self.control_position, out);
        self.standing.put(out)
    }

    /// Reads the form [`Self::put`] writes, or, from a checkpoint of the form before (`Before`), the one it wrote
    /// before the standing, whose cause reads as one that may not change apps.
    pub(super) fn read(reader: &mut Reader<'_>, form: CheckpointForm) -> Result<Self, InputError> {
        Ok(Self {
            position: reader.number()?,
            step: reader.number()?,
            key: CommitKey::read(reader)?,
            follow_on: read_follow_on(reader)?,
            record: reader.id()?,
            of_type: reader.name()?,
            at: reader.read()?,
            principal: reader.read()?,
            trace_context: reader.bytes()?,
            control_position: reader.number()?,
            standing: match form {
                CheckpointForm::Ours => CauseStanding::read(reader)?,
                CheckpointForm::Before => CauseStanding::MayNot,
            },
        })
    }

    /// Where the pending work's map keeps it: its commit's position and its step there.
    pub(super) const fn place(&self) -> (u64, u64) {
        (self.position, self.step)
    }
}

impl Pending {
    /// The record a message goes to, by its type and id.
    const fn receiver(&self) -> Option<(&Name, &OpaqueId)> {
        if let Planned::Message {
            to: Value::Id { record, id },
            ..
        }
        | Planned::GiveUp {
            to: Value::Id { record, id },
            ..
        }
        | Planned::Make {
            to: Value::Id { record, id },
            ..
        } = &self.follow_on
        {
            Some((record, id))
        } else {
            None
        }
    }

    const fn is_message(&self) -> bool {
        matches!(
            self.follow_on,
            Planned::Message { .. } | Planned::GiveUp { .. } | Planned::Make { .. } | Planned::Grant { .. }
        )
    }

    /// The grant a grant's follow-on asks its app's control actor to give or take, if its holder is a user, as the
    /// library's type has it (S-IR-04), and its scope one record: the text of its id, or the id itself.
    fn grant_asked(&self) -> Option<(bool, GrantAsked)> {
        let Planned::Grant {
            gives,
            holder: Value::User(holder),
            what,
            scope,
            expiry,
            budget,
            ..
        } = &self.follow_on
        else {
            return None;
        };
        let scope = match scope {
            None => None,
            Some(Value::Id { id, .. }) => Some(Value::Text(String::from(id.as_str()).into())),
            Some(text @ Value::Text(_)) => Some(text.clone()),
            Some(_) => return None,
        };
        Some((
            *gives,
            GrantAsked {
                holder: holder.clone(),
                gives: what.clone(),
                scope,
                expiry: expiry.clone(),
                budget: budget.clone(),
            },
        ))
    }

    /// A move this work makes, as the identity its commit stored (S-AUTH-07).
    fn move_of(&self, (set, action): (Name, Name), record: OpaqueId, input: &BTreeMap<Name, Value>) -> MoveRequest {
        MoveRequest {
            set,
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
            stored_bytes: None,
            only_roles: None,
            standing: self.standing,
            asked: None,
        }
    }

    /// A copy of this message as this actor sends it, unless it is past its bound or names no actor.
    fn copy_from(&self, from: &str, now_ms: u64) -> Result<Option<Vec<u8>>, MachineError> {
        let asks = if let Planned::Grant { .. } = &self.follow_on {
            let Some((gives, grant)) = self.grant_asked() else {
                return Ok(None);
            };
            Asks::Grant(Box::new(GrantAsks {
                gives,
                grant,
                principal: self.principal.clone(),
                standing: self.standing,
                trace_context: self.trace_context.clone(),
            }))
        } else {
            let Some((set, to)) = self.receiver() else {
                return Ok(None);
            };
            self.asks_of(set, to)?
        };
        if now_ms >= ms_of(&self.at)?.saturating_add(MESSAGE_RESEND_BOUND.value().0) {
            return Ok(None);
        }
        let copy = Copy {
            from: String::from(from),
            sender: Value::Id {
                record: self.of_type.clone(),
                id: self.record.clone(),
            },
            sent_at: self.position,
            step: self.step,
            key: self.key.clone(),
            at: self.at.clone(),
            control_position: self.control_position,
            asks,
        };
        Ok(Some(copy.to_bytes()?))
    }

    /// What a copy of this message asks of the record it goes to.
    fn asks_of(&self, set: &Name, to: &OpaqueId) -> Result<Asks, MachineError> {
        Ok(match &self.follow_on {
            // A make is its type's initial action, asked of the record its id names: on a record that is there it is
            // refused as any first move there is, writing nothing, and its sender reads that by its own commit. Either
            // moves a record of the type its id is of, whose action it names (S-IR-05).
            Planned::Message { action, input, .. } | Planned::Make { action, input, .. } => {
                Asks::Move(Box::new(self.move_of((set.clone(), action.clone()), to.clone(), input)))
            }
            Planned::GiveUp { slot, .. } => Asks::GiveUp(Slot(slot.clone())),
            // Pending work holds a minted make as the make to its minted id (`as_it_goes`), so none goes as this, and a
            // grant goes to the control actor, never to a record.
            Planned::Intent { .. }
            | Planned::ToOtherApp { .. }
            | Planned::ArmTimer { .. }
            | Planned::CancelTimer { .. }
            | Planned::OutsideCall { .. }
            | Planned::ModuleCall { .. }
            | Planned::Grant { .. }
            | Planned::MakeMinted { .. } => {
                return Err(MachineError(String::from("only a message to a record asks a record")));
            }
        })
    }
}

/// One copy of a message on its way to its receiver.
struct Copy {
    /// The bare name of the actor that sent it, which its answer comes back to.
    from: String,
    /// The record whose move sent it, as an id of its type: what its receiver's move reads as its sender, which this
    /// kernel writes from the sending commit, so no app writes it (S-WORK-05, decision 191 (j)).
    sender: Value,
    sent_at: u64,
    step: u64,
    key: CommitKey,
    /// Its commit's time, which a receiver reads to drop a copy past the bound.
    at: Time,
    /// The control position its sender ran under, which its receiver must have reached (S-VERIFY-02).
    control_position: u64,
    asks: Asks,
}

/// What a copy of a message asks of its receiver.
enum Asks {
    /// This move.
    Move(Box<MoveRequest>),
    /// To give up this value of a unique key, for the actor that sent it (S-COMMIT-04). It runs no action of the app's.
    GiveUp(Slot),
    /// Of the app's control actor: to give this grant, or take it, for the move of this principal that asked it (S-IR-04).
    Grant(Box<GrantAsks>),
}

/// What a grant's copy asks of the app's control actor.
struct GrantAsks {
    gives: bool,
    grant: GrantAsked,
    principal: Principal,
    /// Whether that move's cause may change an app itself: the control actor decides the grant as that cause's direct
    /// change would be (S-AUTH-02, S-POLICY-09).
    standing: CauseStanding,
    /// The trace of the move that asked it, which the control actor's commit of it joins.
    trace_context: Vec<u8>,
}

impl Copy {
    fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'd'];
        put_text(&self.from, &mut out)?;
        write_value(&self.sender, &mut out)?;
        write_u64(self.sent_at, &mut out);
        write_u64(self.step, &mut out);
        self.key.put(&mut out)?;
        write_value(&Value::Time(self.at.clone()), &mut out)?;
        write_u64(self.control_position, &mut out);
        match &self.asks {
            Asks::Move(request) => {
                out.push(b'm');
                put_bytes(&request.to_bytes()?, &mut out)?;
            }
            Asks::GiveUp(slot) => {
                out.push(b'u');
                put_bytes(&slot.0, &mut out)?;
            }
            Asks::Grant(asks) => {
                out.push(b'g');
                out.push(u8::from(asks.gives));
                asks.grant.write(&mut out)?;
                write_value(&Value::Principal(asks.principal.clone()), &mut out)?;
                asks.standing.put(&mut out)?;
                put_bytes(&asks.trace_context, &mut out)?;
            }
        }
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'd', "a copy of a message's kind")?;
        let from = reader.text()?;
        let sender = read_value(&mut reader)?;
        if !matches!(sender, Value::Id { .. }) {
            return Err(malformed("a copy of a message's sender").into());
        }
        let sent_at = reader.number()?;
        let step = reader.number()?;
        let key = CommitKey::read(&mut reader)?;
        let Value::Time(at) = read_value(&mut reader)? else {
            return Err(malformed("a copy of a message's time").into());
        };
        let control_position = reader.number()?;
        let asks = match reader.byte()? {
            b'm' => Asks::Move(Box::new(MoveRequest::from_bytes(&reader.bytes()?)?)),
            b'u' => Asks::GiveUp(Slot(reader.bytes()?)),
            b'g' => {
                let gives = match reader.byte()? {
                    0 => false,
                    1 => true,
                    _ => {
                        return Err(InputError::Malformed {
                            reading: "whether a grant's copy gives",
                        }
                        .into());
                    }
                };
                let grant = GrantAsked::read(&mut reader)?;
                let Value::Principal(principal) = read_value(&mut reader)? else {
                    return Err(InputError::Malformed {
                        reading: "whose move a grant's copy is",
                    }
                    .into());
                };
                // A copy a build before the standing sent ends here: its cause reads as one that may not change apps.
                let (standing, trace_context) = if reader.finished().is_ok() {
                    (CauseStanding::MayNot, Vec::new())
                } else {
                    (CauseStanding::read(&mut reader)?, reader.bytes()?)
                };
                Asks::Grant(Box::new(GrantAsks {
                    gives,
                    grant,
                    principal,
                    standing,
                    trace_context,
                }))
            }
            _ => {
                return Err(malformed("what a copy of a message asks").into());
            }
        };
        reader.finished()?;
        Ok(Self {
            from,
            sender,
            sent_at,
            step,
            key,
            at,
            control_position,
            asks,
        })
    }
}

/// How a receiver decided a message, on its way back to the sender.
struct Answer {
    key: CommitKey,
    outcome: MessageOutcome,
}

impl Answer {
    fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'o'];
        self.key.put(&mut out)?;
        self.outcome.put(&mut out)?;
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'o', "a message's answer's kind")?;
        let key = CommitKey::read(&mut reader)?;
        let outcome = MessageOutcome::read(&mut reader)?;
        reader.finished()?;
        Ok(Self { key, outcome })
    }
}

/// A follow-on as it goes: as its commit holds it, but a make that left its id to the kernel, which goes to the id its
/// stored key mints, of the type its commit stored (decisions 174 and 191 (p)). That key and that type are facts the commit
/// stores, so every holder that reads the commit sends the make to one record, whatever bundle it serves, and a replay or a
/// retry of its move to that one (S-COMMIT-05).
fn as_it_goes(follow_on: &Planned<Value>, key: &CommitKey) -> Result<Planned<Value>, MachineError> {
    let Planned::MakeMinted {
        record,
        action,
        input,
        paths,
        if_missing,
    } = follow_on
    else {
        return Ok(follow_on.clone());
    };
    let id = minted_id(key).map_err(|why| MachineError(format!("a make's id did not mint: {why:?}")))?;
    Ok(Planned::Make {
        action: action.clone(),
        to: Value::Id {
            record: record.clone(),
            id,
        },
        input: input.clone(),
        paths: paths.clone(),
        if_missing: *if_missing,
    })
}

impl LogSoFar {
    /// What one commit does to the work pending: an outcome ends a message, a move under an intent's key ends that
    /// intent, and what it leaves is pending from here.
    pub(super) fn follow_work(&mut self, commit: &CommitRecord) -> Result<(), MachineError> {
        if self.own_name.is_none() {
            self.own_name = commit.written.first().map(|own| own.id.clone());
        }
        if let Some(outcome) = &commit.message_outcome {
            self.pending.remove(&(outcome.sent_at, outcome.step));
        }
        if commit.cause == CommitCause::Move(Cause::IntentDelivery) {
            self.pending.retain(|_, one| one.key != commit.key);
        }
        let steps = (0_u64..).zip(&commit.follow_ons).zip(&commit.follow_on_keys);
        let steps = steps.map(|((step, follow_on), key)| (step, follow_on.clone(), key.clone()));
        // The kernel's own messages, which give values up, at their places after the step's follow-ons (S-WORK-05).
        let give_ups = give_ups_in(commit)
            .filter_map(|(step, fact)| give_up_message(fact).map(|(follow_on, key)| (step, follow_on, key)));
        for (step, follow_on, key) in steps.chain(give_ups) {
            if !is_work(&follow_on) {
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
                    follow_on: as_it_goes(&follow_on, &key)?,
                    key,
                    record: own.id.clone(),
                    of_type: own.record.clone(),
                    at: commit.commit_time.clone(),
                    principal: commit.principal.clone(),
                    standing: commit.standing,
                    trace_context: commit.trace_context.clone(),
                    control_position: commit.control_position,
                },
            );
        }
        Ok(())
    }

    /// The pending work as `may_go_next` reads it: in log order, each actor it goes to a lane of its own, by the name
    /// its sends reach it by, and an intent a message from this actor to itself. A message that names no actor is in no
    /// lane, and waits to end unknown.
    fn rows(&self, me: String, name_of: impl Fn(&Pending) -> Option<String>) -> Vec<PendingRow<&Pending>> {
        let mut lanes: BTreeMap<String, u64> = BTreeMap::from([(me, 0)]);
        let mut rows = Vec::new();
        for (place, one) in (0_u64..).zip(self.pending.values()) {
            let lane = if one.is_message() {
                let Some(to) = name_of(one) else {
                    continue;
                };
                let next = u64::try_from(lanes.len()).unwrap_or(u64::MAX).saturating_add(1);
                *lanes.entry(to).or_insert(next)
            } else {
                0
            };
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

    /// Has this log any intent or message that has not ended?
    pub(super) fn has_work_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// When the actor wakes after a commit at this time that left work, or touched an outside effect. Work pending goes
    /// now, and otherwise the effect says when.
    pub(super) fn wake_after_commit(&self, leaves_work: bool, time_ms: u64) -> Option<u64> {
        if leaves_work || self.has_work_pending() {
            Some(time_ms)
        } else {
            self.wake_due
        }
    }

    /// When a run that sent what it could comes back: after the wait between two copies, no later than when the first
    /// of them ends, and no later than an outside effect waiting asks. So a message nobody answers costs one send per
    /// wait.
    fn next_wake_ms(&self, now_ms: u64) -> Result<u64, MachineError> {
        let mut next = now_ms.saturating_add(MESSAGE_COPY_WAIT.value().0);
        for one in self.pending.values() {
            next = next.min(ms_of(&one.at)?.saturating_add(message_ends_unknown_after().0));
        }
        if self.has_outside_work() {
            let again = now_ms.saturating_add(EFFECT_WAKE_AFTER.value().0);
            next = next.min(self.wake_due.filter(|due| *due > now_ms).unwrap_or(again));
        }
        Ok(next)
    }
}

/// The name another actor's send reaches this one by, which is what a message's answer comes back to. A log with work
/// pending has written a record.
fn named(log: &LogSoFar) -> Result<String, MachineError> {
    let name = log.own_name.as_ref().map(|name| String::from(name.as_str()));
    name.ok_or_else(|| MachineError(String::from("a log with no record has no one to send as")))
}

impl MoveMachine {
    /// The name this actor sends as, which a message's answer comes back to: what its start was told, if it was, and
    /// otherwise what its log's first record is called.
    fn sends_as<'a>(&'a self, me: &'a str) -> &'a str {
        self.own_name.as_deref().unwrap_or(me)
    }

    /// The name a send reaches this message's receiver by: what the actor names for its type and id, as on a node. A
    /// grant's goes to the control actor only when it names what a grant needs, as its copy does.
    fn receiver_name(&self, message: &Pending) -> Option<String> {
        if let Planned::Grant { .. } = message.follow_on {
            return message.grant_asked().map(|_| String::from(CONTROL_ACTOR));
        }
        let (record, id) = message.receiver()?;
        Some(name_to_send_to(self.table.app(), record, id))
    }

    /// A copy of this message as this actor sends it, and the name a send reaches its receiver by. `me` is what its log's
    /// first record is called, and its answer comes back to the name this actor's start was told, if it was.
    fn copy_of(&self, message: &Pending, me: &str, now_ms: u64) -> Result<Option<(String, Vec<u8>)>, MachineError> {
        let Some(body) = message.copy_from(self.sends_as(me), now_ms)? else {
            return Ok(None);
        };
        Ok(self.receiver_name(message).map(|to| (to, body)))
    }

    /// One run of the wake-up with work pending, as this file's head says. What comes back for what is left is one wake
    /// at this time, so a run ending one intent or message leaves an outside effect's own time to the next.
    pub(super) fn run_work(&mut self, log: LogSoFar, txn: &mut impl Txn) -> Result<(), MachineError> {
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        let unknown_after = message_ends_unknown_after().0;
        let mut past_its_bound = None;
        for one in log.pending.values() {
            if one.is_message() && now_ms >= ms_of(&one.at)?.saturating_add(unknown_after) {
                past_its_bound = Some(one.clone());
                break;
            }
        }
        if let Some(one) = past_its_bound {
            self.end_message(log, &one, MessageEnded::Unknown, txn)?;
            return self.wake_for_what_is_left(now_ms, txn);
        }
        let me = named(&log)?;
        let intent = {
            let rows = log.rows(String::from(self.sends_as(&me)), |one| self.receiver_name(one));
            let allowed = may_go_next(&rows);
            let intent = allowed.iter().find(|row| !row.delivers.is_message());
            let intent = intent.map(|row| row.delivers.clone());
            if intent.is_none() && !allowed.is_empty() {
                for row in &allowed {
                    if let Some((to, body)) = self.copy_of(row.delivers, &me, now_ms)? {
                        txn.send(&to, row.delivers.position, body)?;
                    }
                }
            }
            intent
        };
        let Some(intent) = intent else {
            return set_wake(Some(log.next_wake_ms(now_ms)?), txn);
        };
        self.run_intent(log, &intent, txn)?;
        self.wake_for_what_is_left(now_ms, txn)
    }

    /// The wake-up after a run that ended one intent or message: at this time while anything is left, read from the log as
    /// the run's own commit left it. That commit may ask more work, an intent, a message, an outside call or a module call,
    /// and set a wake-up for it, which a wake-up worked out before the run would take back (DST findings 225).
    fn wake_for_what_is_left(&self, now_ms: u64, txn: &mut impl Txn) -> Result<(), MachineError> {
        let after = self.log_so_far(txn)?;
        let left = after.has_work_pending() || after.has_outside_work();
        set_wake(left.then_some(now_ms), txn)
    }

    /// The host has spent the wake-up's retries on a run that failed. No intent or message is ended by that, so with any
    /// pending the wake-up goes back, a wait later.
    pub(super) fn wake_gave_up(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = self.log_so_far(txn)?;
        if !log.has_work_pending() {
            return self.on_wake(txn);
        }
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        set_wake(Some(now_ms.saturating_add(MESSAGE_COPY_WAIT.value().0)), txn)
    }

    /// One intent, as a move of this actor under the key its commit stored. A refused one commits its cause and why.
    fn run_intent(&mut self, log: LogSoFar, intent: &Pending, txn: &mut impl Txn) -> Result<(), MachineError> {
        let Planned::Intent { action, on, input } = &intent.follow_on else {
            return Err(MachineError(String::from("only an intent runs as an intent")));
        };
        let (set, record) = if let Some((child, Value::Id { id, .. })) = on {
            (child.clone(), id.clone())
        } else {
            (intent.of_type.clone(), intent.record.clone())
        };
        let request = intent.move_of((set, action.clone()), record, input);
        let carried = Carried {
            key: intent.key.clone(),
            message_outcome: None,
            sender: None,
        };
        let asked = (&request, Cause::IntentDelivery, Some(intent.position), Some(carried));
        let position = log.next_position;
        self.commit_journaling(position, log, asked, None, (Vec::new(), Vec::new()), txn)?;
        Ok(())
    }

    /// How a message ended, in the one commit that journals it with its cause and takes the path its sender declared
    /// for that end. With no such path it is a bookkeeping commit about the move that sent it, and writes nothing.
    fn end_message(
        &mut self,
        log: LogSoFar,
        message: &Pending,
        ended: MessageEnded,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let no_paths = OutcomePaths::default();
        let (paths, if_missing) = match &message.follow_on {
            Planned::Message { paths, .. } => (paths, false),
            Planned::Make { paths, if_missing, .. } | Planned::MakeMinted { paths, if_missing, .. } => {
                (paths, *if_missing)
            }
            Planned::GiveUp { .. } => (&no_paths, false),
            Planned::Grant { paths, .. } => (paths, false),
            Planned::Intent { .. }
            | Planned::ToOtherApp { .. }
            | Planned::ArmTimer { .. }
            | Planned::CancelTimer { .. }
            | Planned::OutsideCall { .. }
            | Planned::ModuleCall { .. } => return Err(MachineError(String::from("only a message ends as a message"))),
        };
        let path = match &ended {
            MessageEnded::Applied => &paths.applied,
            // A make if missing asked only that its record stand, and a refusal for one that is there says it does, so
            // it goes on as applied. Its log still says which it was (decision 146).
            MessageEnded::Refused {
                reason: RefusedFor::RecordExists,
            } if if_missing => &paths.applied,
            MessageEnded::Refused { .. } => &paths.refused,
            MessageEnded::Unknown => &paths.unknown,
        };
        let outcome = MessageOutcome {
            sent_at: message.position,
            step: message.step,
            ended,
        };
        let key = outcome_key(&message.key)?;
        let position = log.next_position;
        if let Some(path) = path {
            let no_input = BTreeMap::new();
            let request = message.move_of(
                (message.of_type.clone(), path.clone()),
                message.record.clone(),
                &no_input,
            );
            // How a message ended came from no record's move, so this move has no sender.
            let carried = Carried {
                key,
                message_outcome: Some(outcome),
                sender: None,
            };
            let asked = (&request, Cause::Message, Some(message.position), Some(carried));
            self.commit_journaling(position, log, asked, None, (Vec::new(), Vec::new()), txn)?;
            return Ok(());
        }
        let mut stored = Stored::at(key, log.commit_time(txn.now()), log.next_due());
        stored.message_outcome = Some(outcome);
        let request = kernel_request(message.trace_context.clone())?;
        let cause = CommitCause::Kernel(KernelCause::Move {
            position: message.position,
        });
        self.append_own(&request, cause, position, stored, txn)?;
        Ok(())
    }

    /// A copy of a message reaches its receiver. A copy past the bound on this log's time, or from a sender ahead of
    /// the control position this holder serves, is dropped unanswered, and its sender's next copy may find it ready.
    /// A key this log holds is answered from its entry. Anything else is decided here, once, as one commit, and a
    /// failure to decide it commits nothing and says nothing, so it is never taken for a refusal.
    pub(super) fn receive(&mut self, bytes: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let copy = Copy::from_bytes(bytes)?;
        let log = self.log_so_far(txn)?;
        let now = log.commit_time(txn.now());
        let too_late = ms_of(&now)? >= ms_of(&copy.at)?.saturating_add(MESSAGE_RESEND_BOUND.value().0);
        if too_late || self.serving.control_position < copy.control_position {
            return Ok(Vec::new());
        }
        let ended = match log.answering(&copy.key, &now, self.caps, txn)? {
            Some(entry) => match &entry.settled {
                Settled::Applied => MessageEnded::Applied,
                Settled::Refused(reason) => MessageEnded::Refused { reason: reason.clone() },
            },
            None => match &copy.asks {
                // The kernel's own message: a value given up (S-COMMIT-04), which runs no action of the app's. It frees
                // the slot only if the hold still names the actor that gave it up, which the fold says (L-9).
                Asks::GiveUp(slot) => {
                    let how = (copy.key.clone(), CommitCause::Move(Cause::Message));
                    let fact = ClaimFact::GivenUp {
                        slot: slot.clone(),
                        by: copy.from.clone(),
                    };
                    self.commit_claim_fact(log.next_position, &log, how, fact, txn)?;
                    MessageEnded::Applied
                }
                // A grant's copy goes to the control actor alone, which decides it there ([`GrantCopy`]).
                Asks::Grant(_) => return Ok(Vec::new()),
                Asks::Move(request) => {
                    // The receiver's move reads the record that sent it, as this kernel wrote it in the copy.
                    let carried = Carried {
                        key: copy.key.clone(),
                        message_outcome: None,
                        sender: Some(copy.sender.clone()),
                    };
                    let asked = (request.as_ref(), Cause::Message, None, Some(carried));
                    let position = log.next_position;
                    match self
                        .commit_journaling(position, log, asked, None, (Vec::new(), Vec::new()), txn)?
                        .0
                    {
                        MoveReply::Refused { reason } => MessageEnded::Refused { reason },
                        MoveReply::Applied { .. } | MoveReply::Replayed { .. } => MessageEnded::Applied,
                        // Only a caller's write is answered so. Anything else that stops fails, and comes again.
                        MoveReply::BeforeItsKey { why } => return Err(MachineError(why)),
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
        txn.send(&copy.from, copy.sent_at, answer.to_bytes()?)?;
        Ok(Vec::new())
    }

    /// A receiver's answer comes back. Only the message it names can end, and only once, so a repeat, or an answer to
    /// a commit a lost tail once held at that position, finds nothing. The next message to that receiver goes now.
    pub(super) fn hear(&mut self, bytes: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let answer = Answer::from_bytes(bytes)?;
        let mut log = self.log_so_far(txn)?;
        let place = (answer.outcome.sent_at, answer.outcome.step);
        let ended = log.pending.get(&place);
        if !ended.is_some_and(|one| one.is_message() && one.key == answer.key) {
            return Ok(Vec::new());
        }
        let Some(message) = log.pending.remove(&place) else {
            return Ok(Vec::new());
        };
        let me = named(&log)?;
        let now_ms = ms_of(&log.commit_time(txn.now()))?;
        let next = {
            let rows = log.rows(String::from(self.sends_as(&me)), |one| self.receiver_name(one));
            let allowed = may_go_next(&rows);
            let to = self.receiver_name(&message);
            let next = allowed
                .iter()
                .find(|row| row.delivers.is_message() && self.receiver_name(row.delivers) == to);
            next.map(|row| self.copy_of(row.delivers, &me, now_ms))
                .transpose()?
                .flatten()
        };
        // While its app is held (S-EVOLVE-15) the next waits in the log, and goes from the wake-up once the app is served.
        if let Some((to, body)) = next.filter(|_| !self.held) {
            txn.send(&to, message.position, body)?;
        }
        self.end_message(log, &message, answer.outcome.ended, txn)?;
        Ok(Vec::new())
    }
}

/// A grant's follow-on as a copy of it reaches the app's control actor (S-IR-04): the grant it asks given or taken, for
/// whose move, under the key its sender's commit stored, which the control actor's commit of it stores in turn, so a
/// copy sent again is answered from that commit (S-COMMIT-03).
pub(crate) struct GrantCopy {
    pub(crate) key: CommitKey,
    pub(crate) gives: bool,
    pub(crate) grant: GrantAsked,
    pub(crate) principal: Principal,
    pub(crate) standing: CauseStanding,
    pub(crate) trace_context: Vec<u8>,
    from: String,
    sent_at: u64,
    step: u64,
    at: Time,
}

impl GrantCopy {
    /// The grant these bytes ask, if they are a copy of a message that asks one.
    pub(crate) fn of(bytes: &[u8]) -> Result<Option<Self>, MachineError> {
        if bytes.first() != Some(&b'd') {
            return Ok(None);
        }
        let copy = Copy::from_bytes(bytes)?;
        let Asks::Grant(asks) = copy.asks else {
            return Ok(None);
        };
        let GrantAsks {
            gives,
            grant,
            principal,
            standing,
            trace_context,
        } = *asks;
        Ok(Some(Self {
            key: copy.key,
            gives,
            grant,
            principal,
            standing,
            trace_context,
            from: copy.from,
            sent_at: copy.sent_at,
            step: copy.step,
            at: copy.at,
        }))
    }

    /// Is it past the bound its sender's copies keep, at this time? Then it is dropped unanswered, as any receiver drops
    /// one, and its sender's message ends unknown.
    pub(crate) fn too_late(&self, now: &Time) -> Result<bool, MachineError> {
        Ok(ms_of(now)? >= ms_of(&self.at)?.saturating_add(MESSAGE_RESEND_BOUND.value().0))
    }

    /// How its control actor decided it, on its way back to the actor that sent it: to whom, under which id, and what.
    pub(crate) fn answer(&self, ended: MessageEnded) -> Result<(String, u64, Vec<u8>), MachineError> {
        let answer = Answer {
            key: self.key.clone(),
            outcome: MessageOutcome {
                sent_at: self.sent_at,
                step: self.step,
                ended,
            },
        };
        Ok((self.from.clone(), self.sent_at, answer.to_bytes()?))
    }
}
