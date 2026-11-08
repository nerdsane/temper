//! One move, one commit row (S-COMMIT-01), the first slice of it.
//!
//! [`MoveMachine`] takes a [`MoveRequest`], folds the actor's records from its log, runs the one step
//! (`temper_step::step`) on them and appends what the step decided as one [`CommitRecord`], at the
//! position after the log's last, under [`LOG_PREFIX`](crate::log::LOG_PREFIX). A refused move writes
//! nothing and answers [`MoveReply::Refused`]. A machine is made with the app's transition table, so
//! a host that makes machines by `Default` wraps this in a type that knows its table.
//!
//! All of that runs. S-COMMIT-01 asks for more, and this unit has not built it yet. The types below say
//! what it asks for, and `scenarios/kernel/commit-core/` fails on each until it is there:
//! - A move's follow-ons are dropped: a timer it arms is never set and no message or intent leaves.
//! - Only the record the move names lands, so a spawned child or a changed child of its group is lost.
//! - A commit's time is what the holder's clock reads now, so it can go back across a clock step or
//!   a takeover.
//! - A row holds nothing else the entry lists yet: `to_row` writes none of a commit's key, bundle hash,
//!   control or platform log positions, follow-ons, next due time or trace context, and `from_row` reads
//!   them as empty. A request's form drops its key, trace context and platform log positions the same way.
//! - A [`KernelMove`] is refused, so the kernel can make no commit of its own.
//! - No commit holds a claim, which waits on the machine that makes claims (S-COMMIT-04).

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::{ActorRecords, Move, Planned, StepOutcome, TransitionTable, step};

use crate::log::{LOG_PREFIX, Reader, log_key, put_count, put_text, read_value, write_value};
use crate::{ActorMachine, DueTimer, MachineError, Txn};

/// How far a decision read one platform log (S-LOG-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformPosition {
    pub log: String,
    pub position: u64,
}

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
    /// The caller's idempotency key, which the commit keeps (S-COMMIT-03).
    pub key: String,
    /// The request's trace context as it came in, which the commit keeps.
    pub trace_context: Vec<u8>,
    /// How far the decision to let this request in read each platform log.
    pub platform_positions: Vec<PlatformPosition>,
}

/// The first byte of a [`MoveRequest`]'s form.
const MOVE_REQUEST: u8 = b'm';
/// The first byte of a [`KernelMove`]'s form.
const KERNEL_MOVE: u8 = b'k';

impl MoveRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![MOVE_REQUEST];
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
        if reader.byte()? != MOVE_REQUEST {
            return Err(InputError::Malformed {
                reading: "a move request's kind",
            }
            .into());
        }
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
            key: String::new(),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
        })
    }
}

/// Why the kernel makes a commit on its own (S-AUTH-07). More kinds come with the units that make them:
/// a deploy, the first start and a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KernelCause {
    /// A bookkeeping commit about the move at this position of this actor's log.
    Move { position: u64 },
    /// A bookkeeping commit about this period.
    Period { period: u64 },
}

/// What a node-local task asks of an actor: a commit the kernel makes on its own (S-COMMIT-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelMove {
    pub cause: KernelCause,
}

impl KernelMove {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = alloc::vec![KERNEL_MOVE];
        match self.cause {
            KernelCause::Move { position } => {
                out.push(b'm');
                position.encode(&mut out);
            }
            KernelCause::Period { period } => {
                out.push(b'p');
                period.encode(&mut out);
            }
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let misread = || {
            MachineError::from(InputError::Malformed {
                reading: "a kernel move",
            })
        };
        let mut reader = Reader::over(bytes);
        if reader.byte()? != KERNEL_MOVE {
            return Err(misread());
        }
        let cause = match reader.byte()? {
            b'm' => KernelCause::Move {
                position: reader.number()?,
            },
            b'p' => KernelCause::Period {
                period: reader.number()?,
            },
            _ => return Err(misread()),
        };
        reader.finished()?;
        Ok(Self { cause })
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

/// The key a commit keeps. A caller's key and the kernel's are different values, kept apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommitKey {
    Caller(String),
    /// A digest of what caused the commit, which no caller can send.
    Kernel(Vec<u8>),
}

/// Why a commit happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitCause {
    /// A request, or the follow-on that started this move.
    Move(Cause),
    /// A commit the kernel made on its own.
    Kernel(KernelCause),
}

impl CommitCause {
    /// What kind of move this commit is, unless the kernel made it on its own.
    pub const fn of_move(&self) -> Option<Cause> {
        match self {
            Self::Move(cause) => Some(*cause),
            Self::Kernel(_) => None,
        }
    }
}

/// The whole of one move, as one row of its actor's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    pub position: u64,
    pub action: Name,
    pub cause: CommitCause,
    pub principal: Principal,
    /// The move's now, and the created or updated time of what it wrote: the later of the holder's clock
    /// and the actor's last commit time.
    pub commit_time: Time,
    /// What the move wrote, as the move left it: its stored outcomes.
    pub written: Vec<WrittenRecord>,
    /// The key that dedups this commit (S-COMMIT-03).
    pub key: CommitKey,
    /// The hash of the bundle it ran under.
    pub bundle: String,
    /// The position of the app's control actor's log it ran under (S-VERIFY-02).
    pub control_position: u64,
    /// How far its decision read each platform log (S-LOG-11).
    pub platform_positions: Vec<PlatformPosition>,
    /// Its timers, intents and messages, each as the step left it for after the commit.
    pub follow_ons: Vec<Planned<Value>>,
    /// The actor's next due time after this move.
    pub next_due: Option<Time>,
    /// The trace context of the request behind it, if one is.
    pub trace_context: Vec<u8>,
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
        let CommitCause::Move(cause) = self.cause else {
            return Err(MachineError(format!(
                "no row holds a kernel commit's cause yet: {:?}",
                self.cause
            )));
        };
        out.push(cause_tag(cause));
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
        let cause = CommitCause::Move(cause_from_tag(reader.byte()?)?);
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
            key: CommitKey::Caller(String::new()),
            bundle: String::new(),
            control_position: 0,
            platform_positions: Vec::new(),
            follow_ons: Vec::new(),
            next_due: None,
            trace_context: Vec::new(),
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

/// What a machine runs its moves under: the bundle the app's pointer names, and the position of the
/// app's control actor's log that named it (S-VERIFY-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Serving {
    pub bundle: String,
    pub control_position: u64,
}

/// Decide and fold for an actor of an app's records: each request one move, each move one commit row.
#[derive(Debug)]
pub struct MoveMachine {
    table: TransitionTable,
    serving: Serving,
}

impl MoveMachine {
    pub const fn new(table: TransitionTable, serving: Serving) -> Self {
        Self { table, serving }
    }
}

impl ActorMachine for MoveMachine {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if request.first() == Some(&KERNEL_MOVE) {
            return Ok(MoveReply::Refused.to_bytes());
        }
        let MoveRequest {
            action,
            record,
            input,
            principal,
            ..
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
            cause: CommitCause::Move(Cause::Request),
            principal,
            commit_time: now,
            written: alloc::vec![written],
            key: CommitKey::Caller(String::new()),
            bundle: self.serving.bundle.clone(),
            control_position: self.serving.control_position,
            platform_positions: Vec::new(),
            follow_ons: Vec::new(),
            next_due: None,
            trace_context: Vec::new(),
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
