//! One move, one commit row (S-COMMIT-01), the first slice of it.
//!
//! [`MoveMachine`] takes a [`MoveRequest`], folds the actor's records from its log, runs the one step
//! (`temper_step::step`) on them and appends what the step decided as one [`CommitRecord`], at the
//! position after the log's last, under [`LOG_PREFIX`](crate::log::LOG_PREFIX). A refused request writes
//! nothing and answers [`MoveReply::Refused`], with why in [`RefusedFor`], the rule's name when a rule
//! refused it (S-VERIFY-06). A refused kernel move has no caller to answer, so it commits a row with its
//! cause and why and no record. A machine is made with the app's transition table, so a host that makes
//! machines by `Default` wraps this in a type that knows its table.
//!
//! All of that runs. S-COMMIT-01 asks for more, and this unit has not built it yet:
//! - Of the causes, only a timer's fire reaches [`MoveMachine::run_move`] from the host, and nothing arms
//!   a timer yet. A refused kernel move is journaled and takes no declared path, and no budget is charged
//!   and no count kept for it (S-WORK-09).
//! - A move's follow-ons are dropped: a timer it arms is never set and no message or intent leaves.
//! - Only the record the move names lands, so a spawned child or a changed child of its group is lost.
//! - A commit's time is what the holder's clock reads now, so it can go back across a clock step or
//!   a takeover.
//! - A commit holds nothing else the entry lists yet: no dedup record, bundle hash, control or platform
//!   log position, claim, stored outcome, next due time or trace context.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::schema::ServerValues;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::{ActorRecords, Move, Moved, Refusal, StepOutcome, TransitionTable, step};

use crate::log::{LOG_PREFIX, Reader, log_key, put_count, put_schema_version, put_text, read_value, write_value};
use crate::outside::{Journaled, OutsideChange, journaled_in};
use crate::policy::{Authority, PolicyAnswer, PolicyDoor, PolicyRequest};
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
    /// A caller's request, which asks one move and carries nothing else of its own.
    pub const fn new(action: Name, record: OpaqueId, input: Vec<(String, Value)>, principal: Principal) -> Self {
        Self {
            action,
            record,
            input,
            principal,
        }
    }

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

/// Why a move did not happen, as a reply says it and a commit row holds it: the step's [`Refusal`] in a
/// form that leaves the kernel, an error's text naming where it stopped and no value (C-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusedFor {
    UndeclaredAction,
    /// The action's schema refused the input, before the step.
    BadInput {
        why: String,
    },
    RecordExists,
    NoSuchRecord,
    WrongStatus,
    Guard {
        sentence: Sentence,
    },
    NoSuchChild {
        record: Name,
    },
    ChildExists {
        record: Name,
    },
    /// The next records would break this rule (S-VERIFY-06).
    RuleBroken {
        rule: Name,
        sentence: Sentence,
    },
    /// This rule could not be read on the next records, which never counts as holding.
    RuleUnreadable {
        rule: Name,
        why: String,
    },
    CouldNotRun {
        why: String,
    },
    /// The app's policy decided, and it did not permit (S-POLICY-02).
    PolicyRefused,
    /// The app's policy could not decide: an evaluation error or an exhausted budget. It is distinct from a
    /// refusal, and never a permit (S-AUTH-11).
    EngineError {
        why: String,
    },
}

impl From<Refusal> for RefusedFor {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::UndeclaredAction => Self::UndeclaredAction,
            Refusal::RecordExists => Self::RecordExists,
            Refusal::NoSuchRecord => Self::NoSuchRecord,
            Refusal::WrongStatus => Self::WrongStatus,
            Refusal::Guard { sentence } => Self::Guard { sentence },
            Refusal::NoSuchChild { record } => Self::NoSuchChild { record },
            Refusal::ChildExists { record } => Self::ChildExists { record },
            Refusal::RuleBroken { rule, sentence } => Self::RuleBroken { rule, sentence },
            Refusal::RuleUnreadable { rule, why } => Self::RuleUnreadable {
                rule,
                why: format!("{why:?}"),
            },
            Refusal::CouldNotRun(why) => Self::CouldNotRun {
                why: format!("{why:?}"),
            },
        }
    }
}

impl RefusedFor {
    fn write(&self, out: &mut Vec<u8>) {
        let (tag, name, text) = match self {
            Self::UndeclaredAction => (b'u', None, None),
            Self::BadInput { why } => (b'i', None, Some(why)),
            Self::RecordExists => (b'e', None, None),
            Self::NoSuchRecord => (b'n', None, None),
            Self::WrongStatus => (b's', None, None),
            Self::Guard { sentence } => (b'g', None, Some(&sentence.0)),
            Self::NoSuchChild { record } => (b'c', Some(record), None),
            Self::ChildExists { record } => (b'x', Some(record), None),
            Self::RuleBroken { rule, sentence } => (b'r', Some(rule), Some(&sentence.0)),
            Self::RuleUnreadable { rule, why } => (b'R', Some(rule), Some(why)),
            Self::CouldNotRun { why } => (b'f', None, Some(why)),
            Self::PolicyRefused => (b'p', None, None),
            Self::EngineError { why } => (b'E', None, Some(why)),
        };
        out.push(tag);
        if let Some(name) = name {
            put_text(name.as_str(), out);
        }
        if let Some(text) = text {
            put_text(text, out);
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'u' => Self::UndeclaredAction,
            b'i' => Self::BadInput { why: reader.text()? },
            b'e' => Self::RecordExists,
            b'n' => Self::NoSuchRecord,
            b's' => Self::WrongStatus,
            b'g' => Self::Guard {
                sentence: Sentence(reader.text()?),
            },
            b'c' => Self::NoSuchChild { record: reader.name()? },
            b'x' => Self::ChildExists { record: reader.name()? },
            b'r' => Self::RuleBroken {
                rule: reader.name()?,
                sentence: Sentence(reader.text()?),
            },
            b'R' => Self::RuleUnreadable {
                rule: reader.name()?,
                why: reader.text()?,
            },
            b'f' => Self::CouldNotRun { why: reader.text()? },
            b'p' => Self::PolicyRefused,
            b'E' => Self::EngineError { why: reader.text()? },
            _ => {
                return Err(InputError::Malformed {
                    reading: "why a move was refused",
                });
            }
        })
    }
}

/// What a move answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveReply {
    /// It committed, at this position of the actor's log.
    Applied { position: u64 },
    /// It did not happen, and no record changed.
    Refused { reason: RefusedFor },
}

impl MoveReply {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Refused { reason } => {
                out.push(b'r');
                reason.write(&mut out);
            }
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
            b'r' => Self::Refused {
                reason: RefusedFor::read(&mut reader)?,
            },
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
    /// A refused kernel move's typed outcome, journaled with its cause, and it wrote nothing.
    pub refused: Option<RefusedFor>,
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
        put_schema_version(&mut out);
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
        match &self.refused {
            Some(reason) => {
                out.push(1);
                reason.write(&mut out);
            }
            None => out.push(0),
        }
        Ok(out)
    }

    /// Reads a commit from its row's value.
    pub fn from_row(row: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(row);
        reader.schema_version()?;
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
        let refused = match reader.byte()? {
            0 => None,
            1 => Some(RefusedFor::read(&mut reader)?),
            _ => return Err(misread("a commit's outcome")),
        };
        reader.finished()?;
        Ok(Self {
            position,
            action,
            cause,
            principal,
            commit_time,
            written,
            refused,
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
    policy: Option<UnderPolicy>,
}

/// The door a machine's moves pass through, and the grants it reads.
#[derive(Debug)]
struct UnderPolicy {
    door: Box<dyn PolicyDoor>,
    authority: Authority,
}

impl MoveMachine {
    pub const fn new(table: TransitionTable) -> Self {
        Self { table, policy: None }
    }

    /// Every move of this machine goes through this door, under these grants.
    #[must_use]
    pub fn under_policy(mut self, door: Box<dyn PolicyDoor>, authority: Authority) -> Self {
        self.policy = Some(UnderPolicy { door, authority });
        self
    }

    /// Does the app's policy let this move go on?
    fn ask_policy(&self, one: &Move, action: &Action, records: &ActorRecords, moved: &Moved) -> Result<(), RefusedFor> {
        let Some(policy) = &self.policy else {
            return Ok(());
        };
        let request = PolicyRequest::for_move(one, action, records, moved, &policy.authority);
        match policy.door.decide(&request) {
            PolicyAnswer::Permit => Ok(()),
            PolicyAnswer::Refuse => Err(RefusedFor::PolicyRefused),
            PolicyAnswer::EngineError { why } => Err(RefusedFor::EngineError { why }),
        }
    }

    /// What the one step makes of this request on these records, and the type of the record it names.
    fn decide(
        &self,
        request: &MoveRequest,
        cause: Cause,
        now: &Time,
        records: &ActorRecords,
    ) -> Result<(Moved, Name), RefusedFor> {
        let Some(declared) = self.table.app().action(&request.action) else {
            return Err(RefusedFor::UndeclaredAction);
        };
        let server = ServerValues {
            principal: request.principal.clone(),
            commit_time: now.clone(),
            stored_bytes: None,
        };
        let input = declared
            .input
            .check_request(&request.input, &server)
            .map_err(|why| RefusedFor::BadInput {
                why: format!("{why:?}"),
            })?;
        let one = Move {
            action: request.action.clone(),
            record: request.record.clone(),
            input,
            now: now.clone(),
            principal: request.principal.clone(),
            cause,
        };
        match step(&self.table, records, &one) {
            StepOutcome::Refused(refused) => Err(refused.refusal.into()),
            StepOutcome::Applied(moved) => {
                self.ask_policy(&one, declared, records, &moved)?;
                Ok((moved, declared.record.clone()))
            }
        }
    }

    /// One move under its cause: a caller's request, or a kernel move any follow-on delivers.
    pub fn run_move(
        &mut self,
        request: &MoveRequest,
        cause: Cause,
        txn: &mut impl Txn,
    ) -> Result<MoveReply, MachineError> {
        let now = Time(Int::from_i128(i128::from(txn.now())));
        let (records, position) = fold_log(txn)?;
        let (written, refused) = match self.decide(request, cause, &now, &records) {
            // A refused request answers its caller and writes nothing of its own (S-COMMIT-02).
            Err(reason) if cause == Cause::Request => return Ok(MoveReply::Refused { reason }),
            Err(reason) => (Vec::new(), Some(reason)),
            Ok((moved, record)) => {
                let Some(fields) = moved.next_records().record(&record, &request.record) else {
                    return Err(MachineError(format!(
                        "{} applied and left no {}",
                        request.action.as_str(),
                        record.as_str()
                    )));
                };
                let written = WrittenRecord {
                    record,
                    id: request.record.clone(),
                    fields: fields.clone(),
                };
                (alloc::vec![written], None)
            }
        };
        Self::append_commit(request, cause, now, position, written, refused, txn)
    }

    /// Appends one move's commit, at the position it was decided at, and says what its caller hears.
    fn append_commit(
        request: &MoveRequest,
        cause: Cause,
        now: Time,
        position: u64,
        written: Vec<WrittenRecord>,
        refused: Option<RefusedFor>,
        txn: &mut impl Txn,
    ) -> Result<MoveReply, MachineError> {
        let reply = match refused.clone() {
            Some(reason) => MoveReply::Refused { reason },
            None => MoveReply::Applied { position },
        };
        let commit = CommitRecord {
            position,
            action: request.action.clone(),
            cause,
            principal: request.principal.clone(),
            commit_time: now,
            written,
            refused,
        };
        txn.put(&log_key(position), &commit.to_row()?)?;
        Ok(reply)
    }

    /// One journaled move that changes stores outside every actor (S-LOG-04): a commit under this request's
    /// action and principal that names each change and holds no value or bytes of it, and what those stores'
    /// writers ask for. It runs no step, since it changes no record of the app's.
    pub fn journal_outside(
        &self,
        request: &MoveRequest,
        cause: Cause,
        changes: &[OutsideChange],
        txn: &mut impl Txn,
    ) -> Result<Vec<Journaled>, MachineError> {
        let now = Time(Int::from_i128(i128::from(txn.now())));
        let (_, position) = fold_log(txn)?;
        let written: Result<Vec<_>, InputError> = changes.iter().map(OutsideChange::to_written).collect();
        let written = written?;
        let journaled = journaled_in(position, &written)?;
        Self::append_commit(request, cause, now, position, written, None, txn)?;
        Ok(journaled)
    }
}

impl ActorMachine for MoveMachine {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let request = MoveRequest::from_bytes(request)?;
        Ok(self.run_move(&request, Cause::Request, txn)?.to_bytes())
    }

    /// A timer's payload is the move it fires.
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        let request = MoveRequest::from_bytes(&timer.payload)?;
        self.run_move(&request, Cause::TimerFire, txn)?;
        Ok(())
    }
}
