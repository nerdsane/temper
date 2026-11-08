//! One move, one commit row (S-COMMIT-01), the first slice of it.
//!
//! [`MoveMachine`] takes a [`MoveRequest`], folds the actor's records from its log, runs the one step
//! (`temper_step::step`) on them and appends what the step decided as one [`CommitRecord`], at the
//! position after the log's last, under [`LOG_PREFIX`](crate::log::LOG_PREFIX). A refused move writes
//! nothing and answers [`MoveReply::Refused`]. A machine is made with the app's transition table, so
//! a host that makes machines by `Default` wraps this in a type that knows its table.
//!
//! All of that runs. S-COMMIT-01 asks for more, and this unit has not built it yet:
//! - A move's follow-ons are dropped: a timer it arms is never set and no message or intent leaves.
//! - Only the record the move names lands, so a spawned child or a changed child of its group is lost.
//! - A commit's time is what the holder's clock reads now, so it can go back across a clock step or
//!   a takeover.
//! - A commit holds nothing else the entry lists yet: no dedup record, bundle hash, control or platform
//!   log position, claim, stored outcome, next due time or trace context.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

use crate::log::{LOG_PREFIX, Reader, log_key, put_count, put_text, read_value, write_value};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// What a caller asks of an actor: one move on one of its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRequest {
    pub action: Name,
    /// The record it moves, or for an initial action, the one it makes.
    pub record: OpaqueId,
    /// The caller's keys as sent, which the action's schema has not read yet.
    pub input: Vec<(String, Value)>,
    /// Who it runs as, from the credential the door verified.
    pub principal: Principal,
}

impl MoveRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        put_text(self.action.as_str(), &mut out);
        put_text(self.record.as_str(), &mut out);
        put_count(self.input.len(), &mut out);
        for (key, value) in &self.input {
            put_text(key, &mut out);
            write_value(value, &mut out)?;
        }
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let action = reader.name()?;
        let record = reader.id()?;
        let mut input = Vec::new();
        for _ in 0..reader.number()? {
            let key = reader.text()?;
            input.push((key, read_value(&mut reader)?));
        }
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(InputError::Malformed {
                reading: "a request's principal",
            }
            .into());
        };
        reader.finished()?;
        Ok(Self {
            action,
            record,
            input,
            principal,
        })
    }
}

/// What a move answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveReply {
    /// It committed, at this position of the actor's log.
    Applied { position: u64 },
    /// It did not happen, and nothing was written.
    Refused,
}

impl MoveReply {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Refused => out.push(b'r'),
            Self::Applied { position } => {
                out.push(b'a');
                position.encode(&mut out);
            }
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'r' => Self::Refused,
            b'a' => Self::Applied {
                position: reader.number()?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a move's reply",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// One record as a commit left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenRecord {
    pub record: Name,
    pub id: OpaqueId,
    /// All its fields, its stamps among them.
    pub fields: BTreeMap<Name, Value>,
}

/// The whole of one move, as one row of its actor's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    pub position: u64,
    pub action: Name,
    pub cause: Cause,
    pub principal: Principal,
    /// The move's now, and the created or updated time of what it wrote.
    pub commit_time: Time,
    pub written: Vec<WrittenRecord>,
}

fn cause_tag(cause: Cause) -> u8 {
    match cause {
        Cause::Request => b'r',
        Cause::TimerFire => b't',
        Cause::IntentDelivery => b'i',
        Cause::Message => b'm',
        Cause::ModuleAnswer => b'a',
        Cause::EffectAnswer => b'e',
    }
}

fn cause_from_tag(tag: u8) -> Result<Cause, InputError> {
    match tag {
        b'r' => Ok(Cause::Request),
        b't' => Ok(Cause::TimerFire),
        b'i' => Ok(Cause::IntentDelivery),
        b'm' => Ok(Cause::Message),
        b'a' => Ok(Cause::ModuleAnswer),
        b'e' => Ok(Cause::EffectAnswer),
        _ => Err(InputError::Malformed {
            reading: "a commit's cause",
        }),
    }
}

impl CommitRecord {
    /// The value of this commit's row.
    pub fn to_row(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        self.position.encode(&mut out);
        put_text(self.action.as_str(), &mut out);
        out.push(cause_tag(self.cause));
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        write_value(&Value::Time(self.commit_time.clone()), &mut out)?;
        put_count(self.written.len(), &mut out);
        for written in &self.written {
            put_text(written.record.as_str(), &mut out);
            put_text(written.id.as_str(), &mut out);
            write_value(&Value::Record(written.fields.clone()), &mut out)?;
        }
        Ok(out)
    }

    /// Reads a commit from its row's value.
    pub fn from_row(row: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(row);
        let position = reader.number()?;
        let action = reader.name()?;
        let cause = cause_from_tag(reader.byte()?)?;
        let misread = |reading| MachineError::from(InputError::Malformed { reading });
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(misread("a commit's principal"));
        };
        let Value::Time(commit_time) = read_value(&mut reader)? else {
            return Err(misread("a commit's time"));
        };
        let mut written = Vec::new();
        for _ in 0..reader.number()? {
            let record = reader.name()?;
            let id = reader.id()?;
            let Value::Record(fields) = read_value(&mut reader)? else {
                return Err(misread("a written record's fields"));
            };
            written.push(WrittenRecord { record, id, fields });
        }
        reader.finished()?;
        Ok(Self {
            position,
            action,
            cause,
            principal,
            commit_time,
            written,
        })
    }
}

/// The actor's records as its log holds them, and the position the next commit takes.
fn fold_log(txn: &mut impl Txn) -> Result<(ActorRecords, u64), MachineError> {
    let mut records = ActorRecords::new();
    let mut next_position = 0;
    for (_, row) in txn.list(LOG_PREFIX, b"", usize::MAX)? {
        let commit = CommitRecord::from_row(&row)?;
        next_position = commit
            .position
            .checked_add(1)
            .ok_or_else(|| MachineError(format!("the log is full at {}", commit.position)))?;
        for written in commit.written {
            records = records.with_stored(&written.record, &written.id, written.fields);
        }
    }
    Ok((records, next_position))
}

/// Decide and fold for an actor of an app's records: each request one move, each move one commit row.
#[derive(Debug)]
pub struct MoveMachine {
    table: TransitionTable,
}

impl MoveMachine {
    pub const fn new(table: TransitionTable) -> Self {
        Self { table }
    }
}

impl ActorMachine for MoveMachine {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let MoveRequest {
            action,
            record,
            input,
            principal,
        } = MoveRequest::from_bytes(request)?;
        let Some(declared) = self.table.app().action(&action) else {
            return Ok(MoveReply::Refused.to_bytes());
        };
        let now = Time(Int::from_i128(i128::from(txn.now())));
        let server = ServerValues {
            principal: principal.clone(),
            commit_time: now.clone(),
            stored_bytes: None,
        };
        let Ok(input) = declared.input.check_request(&input, &server) else {
            return Ok(MoveReply::Refused.to_bytes());
        };
        let (records, position) = fold_log(txn)?;
        let one = Move {
            action: action.clone(),
            record: record.clone(),
            input,
            now: now.clone(),
            principal: principal.clone(),
            cause: Cause::Request,
        };
        let moved = match step(&self.table, &records, &one) {
            StepOutcome::Refused(_) => return Ok(MoveReply::Refused.to_bytes()),
            StepOutcome::Applied(moved) => moved,
        };
        let Some(fields) = moved.next_records().record(&declared.record, &record) else {
            return Err(MachineError(format!(
                "{} applied and left no {}",
                action.as_str(),
                declared.record.as_str()
            )));
        };
        let written = WrittenRecord {
            record: declared.record.clone(),
            id: record,
            fields: fields.clone(),
        };
        let commit = CommitRecord {
            position,
            action,
            cause: Cause::Request,
            principal,
            commit_time: now,
            written: alloc::vec![written],
        };
        txn.put(&log_key(position), &commit.to_row()?)?;
        Ok(MoveReply::Applied { position }.to_bytes())
    }

    fn on_timer(&mut self, timer: &DueTimer, _txn: &mut impl Txn) -> Result<(), MachineError> {
        Err(MachineError(format!(
            "this machine arms no timers yet, and {} came due",
            timer.name
        )))
    }
}
