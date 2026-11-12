//! What a module call starts from (S-MODULE-04), the limits it runs under (S-MODULE-09), which decide before any module
//! runs, and how it ended, as a commit journals it (S-COMMIT-05, S-WORK-09). The engine that runs one is `temper-wasm`, and it
//! takes only [`DeclaredInputs`], which only [`DeclaredInputs::gather`] makes, so a call can't start from anything this has
//! not looked at.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::errors::{InputError, LimitReached};
use temper_ir::json::{from_json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::BundleLimit;
use temper_ir::kinds::action::{Action, OutcomePaths};
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, EFFECT_WAKE_AFTER, MODULE_CALL_INPUT_CEILING, MODULE_CALL_INSTRUCTIONS_CEILING,
    MODULE_CALL_MEMORY_CEILING, MODULE_RUN_CALLS_CEILING, RECURSION,
};
use temper_ir::schema::InputSource;
use temper_ir::values::{Name, OpaqueId, Type, Value};

use temper_step::Planned;

use crate::commit::CommitRecord;
use crate::log::{Reader, put_count, put_text, read_value, write_value};
use crate::outcome::ReadOutcome;

/// What one call of a module runs under: what its bundle declares, and never more than the operator's ceiling. A
/// bundle that declares nothing gets the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLimits {
    pub memory: Bytes,
    pub instructions: Count,
    /// The most door calls one run may make, which only a calling module has.
    pub calls: Count,
}

impl CallLimits {
    /// What this app's bundle gives this module, under the ceilings.
    pub fn for_module(app: &App, module: &Name) -> Self {
        let mut limits = Self {
            memory: MODULE_CALL_MEMORY_CEILING.value(),
            instructions: MODULE_CALL_INSTRUCTIONS_CEILING.value(),
            calls: MODULE_RUN_CALLS_CEILING.value(),
        };
        for limit in &app.limits {
            match limit {
                BundleLimit::ModuleFuel { module: named, fuel } if named == module => {
                    limits.instructions = limits.instructions.min(*fuel);
                }
                BundleLimit::ModuleMemory { module: named, memory } if named == module => {
                    limits.memory = limits.memory.min(*memory);
                }
                BundleLimit::ModuleCalls { module: named, calls } if named == module => {
                    limits.calls = limits.calls.min(*calls);
                }
                BundleLimit::ModuleFuel { .. }
                | BundleLimit::ModuleMemory { .. }
                | BundleLimit::ModuleCalls { .. }
                | BundleLimit::ChainBound { .. }
                | BundleLimit::BlobSize { .. } => {}
            }
        }
        limits
    }
}

/*@ data { @*/

/// How a call ended without an answer it may use. Each is contained: nothing of the call is left, and the next call of the
/// same module starts as this one did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailedCall {
    /// A trap: `unreachable`, a bad memory access, a stack overflow.
    Trapped,
    /// It reached its instruction limit.
    OutOfInstructions,
    /// It reached its memory or table limit, whether growing or at instantiation.
    OverMemory,
    /// It reached the real-time deadline, the one stop known to work on a loop of `memory.fill`.
    PastDeadline,
    /// It answered, and the answer is not of its interface's type or the contract's, or holds more than may cross into
    /// the host, so it is never used.
    AnswerDidNotDecode,
    /// The component has no such call, or its call does not take these inputs: what admission refuses, kept out of a
    /// node's way all the same, or an input the interface can't carry.
    CouldNotCall,
}

/// What a commit journals of how one module call came out. Replay reads this and runs nothing (S-COMMIT-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleEnded {
    /// It answered, and the answer is of the contract's type, or it had none to give, so nothing moves.
    Answered(Option<Value>),
    /// It ran and has no answer to use.
    Failed(FailedCall),
    /// It never started: the kernel has no sound value for this input (S-MODULE-04).
    Refused(InputRefused),
}

/// One module call a commit's move asks for, in the order its follow-ons name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedModule {
    /// The follow-on's stored key, which names this call wherever it is journaled.
    pub key: String,
    /// The record the move moved, which the move its outcome feeds moves too.
    pub record: OpaqueId,
}

/// What a commit journals of one call: how it ended and what it ran, in the engine's deterministic units, which its app's
/// budget is charged (S-WORK-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleEntry {
    pub key: String,
    pub module: Name,
    pub ended: ModuleEnded,
    pub instructions: Count,
}

/// A call that did not start, what the kernel records in its place: the module and the input, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRefused {
    pub module: Name,
    pub input: Name,
    pub why: InputRefusedFor,
}

/// Why a call did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputRefusedFor {
    /// The kernel has no value for it, or the record it reads is not there.
    NoValue,
    /// The read door refused it, or let the read through without this field.
    ReadRefused,
    /// An effect's response is not a value of the input's type.
    ResponseDidNotDecode,
    /// A value the kernel has is not of the type the contract declares.
    NotItsType,
    /// The inputs so far, this one included, are past the call's input-size limit.
    OverInputLimit(LimitReached),
}

/*@ } @*/

const fn failed_tag(failed: FailedCall) -> u8 {
    match failed {
        FailedCall::Trapped => b't',
        FailedCall::OutOfInstructions => b'i',
        FailedCall::OverMemory => b'm',
        FailedCall::PastDeadline => b'd',
        FailedCall::AnswerDidNotDecode => b'a',
        FailedCall::CouldNotCall => b'c',
    }
}

fn failed_from_tag(tag: u8) -> Result<FailedCall, InputError> {
    match tag {
        b't' => Ok(FailedCall::Trapped),
        b'i' => Ok(FailedCall::OutOfInstructions),
        b'm' => Ok(FailedCall::OverMemory),
        b'd' => Ok(FailedCall::PastDeadline),
        b'a' => Ok(FailedCall::AnswerDidNotDecode),
        b'c' => Ok(FailedCall::CouldNotCall),
        _ => Err(InputError::Malformed {
            reading: "how a module call failed",
        }),
    }
}

impl ModuleEnded {
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Answered(None) => out.push(b'n'),
            Self::Answered(Some(answer)) => {
                out.push(b'a');
                write_value(answer, out)?;
            }
            Self::Failed(failed) => {
                out.push(b'f');
                out.push(failed_tag(*failed));
            }
            Self::Refused(refused) => {
                out.push(b'r');
                put_text(refused.module.as_str(), out)?;
                put_text(refused.input.as_str(), out)?;
                match refused.why {
                    InputRefusedFor::NoValue => out.push(b'n'),
                    InputRefusedFor::ReadRefused => out.push(b'r'),
                    InputRefusedFor::ResponseDidNotDecode => out.push(b'd'),
                    InputRefusedFor::NotItsType => out.push(b't'),
                    InputRefusedFor::OverInputLimit(reached) => {
                        out.push(b'o');
                        temper_ir::encoding::write_u64(reached.amount, out);
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'n' => Self::Answered(None),
            b'a' => Self::Answered(Some(read_value(reader)?)),
            b'f' => Self::Failed(failed_from_tag(reader.byte()?)?),
            b'r' => {
                let (module, input) = (reader.name()?, reader.name()?);
                let why = match reader.byte()? {
                    b'n' => InputRefusedFor::NoValue,
                    b'r' => InputRefusedFor::ReadRefused,
                    b'd' => InputRefusedFor::ResponseDidNotDecode,
                    b't' => InputRefusedFor::NotItsType,
                    // What it reached comes from the ceiling itself, and what was stored says by how much.
                    b'o' => match MODULE_CALL_INPUT_CEILING.within(Bytes(reader.number()?)) {
                        Err(reached) => InputRefusedFor::OverInputLimit(reached),
                        Ok(_) => {
                            return Err(InputError::Malformed {
                                reading: "an input past its limit that is not",
                            });
                        }
                    },
                    _ => {
                        return Err(InputError::Malformed {
                            reading: "why a module's input was refused",
                        });
                    }
                };
                Self::Refused(InputRefused { module, input, why })
            }
            _ => {
                return Err(InputError::Malformed {
                    reading: "how a module call ended",
                });
            }
        })
    }
}

/// Writes what a commit row holds of its module calls.
pub(crate) fn put_modules(asked: &[AskedModule], journal: &[ModuleEntry], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_count(asked.len(), out);
    for one in asked {
        put_text(&one.key, out)?;
        put_text(one.record.as_str(), out)?;
    }
    put_count(journal.len(), out);
    for entry in journal {
        put_text(&entry.key, out)?;
        put_text(entry.module.as_str(), out)?;
        entry.ended.put(out)?;
        temper_ir::encoding::write_u64(entry.instructions.0, out);
    }
    Ok(())
}

/// Reads the form [`put_modules`] writes.
pub(crate) fn read_modules(reader: &mut Reader<'_>) -> Result<(Vec<AskedModule>, Vec<ModuleEntry>), InputError> {
    let mut asked = Vec::new();
    for _ in 0..reader.number()? {
        asked.push(AskedModule {
            key: reader.text()?,
            record: reader.id()?,
        });
    }
    let mut journal = Vec::new();
    for _ in 0..reader.number()? {
        journal.push(ModuleEntry {
            key: reader.text()?,
            module: reader.name()?,
            ended: ModuleEnded::read(reader)?,
            instructions: Count(reader.number()?),
        });
    }
    Ok((asked, journal))
}

/// What an actor's log says of one call with no outcome yet.
#[derive(Clone, Debug)]
pub(crate) struct WaitingCall {
    pub(crate) asked: AskedModule,
    /// The record type of the record the asking move moved, whose action each path is (S-IR-05).
    pub(crate) set: Name,
    pub(crate) module: Name,
    pub(crate) input: Value,
    pub(crate) paths: OutcomePaths,
    pub(crate) principal: Principal,
    pub(crate) trace_context: Vec<u8>,
    /// The position of the commit that asks it.
    pub(crate) position: u64,
    /// The time of that commit, or of the outcome before it, from when its wake-up counts.
    moved_at: u64,
}

/// The calls of a log with no outcome yet, in the order their commits ask them. Only the first is in flight.
#[derive(Clone, Debug, Default)]
pub(crate) struct CallsSoFar {
    waiting: Vec<WaitingCall>,
}

impl CallsSoFar {
    /// The call in flight, or next to go.
    pub(crate) fn first(&self) -> Option<&WaitingCall> {
        self.waiting.first()
    }

    /// The call this key names, while it is the one in flight.
    pub(crate) fn in_flight(&self, key: &str) -> Option<&WaitingCall> {
        self.first().filter(|call| call.asked.key == key)
    }

    /// When the actor wakes behind these, if any waits, so a holder that stops leaves something for a takeover to see.
    pub(crate) fn wake_at(&self) -> Option<u64> {
        self.first()
            .map(|call| call.moved_at.saturating_add(EFFECT_WAKE_AFTER.value().0))
    }

    /// Folds in what one commit, at this time, asks and journals.
    pub(crate) fn fold(&mut self, commit: &CommitRecord, time: u64) {
        // A move writes its own record first, so what asks a call wrote one.
        if let Some(own) = commit.written.first() {
            let asker = (&commit.principal, commit.trace_context.as_slice(), &own.record);
            self.asked_now(
                &commit.asked_modules,
                &commit.follow_ons,
                asker,
                (commit.position, time),
            );
        }
        self.journal(&commit.module_journal, time);
    }

    /// Folds in these entries of a commit at this time. Each ends its call, and what comes next starts its wait now.
    pub(crate) fn journal(&mut self, entries: &[ModuleEntry], time: u64) {
        for entry in entries {
            self.waiting.retain(|one| one.asked.key != entry.key);
            if let Some(next) = self.waiting.first_mut() {
                next.moved_at = time;
            }
        }
    }

    /// Folds in the calls a move at this position and time asks, each the module call at its turn among the follow-ons.
    pub(crate) fn asked_now(
        &mut self,
        asked: &[AskedModule],
        follow_ons: &[Planned<Value>],
        (principal, trace_context, set): (&Principal, &[u8], &Name),
        (position, time): (u64, u64),
    ) {
        let calls = follow_ons.iter().filter_map(|one| match one {
            Planned::ModuleCall { module, input, paths } => Some((module, input, paths)),
            Planned::Intent { .. }
            | Planned::Message { .. }
            | Planned::ToOtherApp { .. }
            | Planned::ArmTimer { .. }
            | Planned::CancelTimer { .. }
            | Planned::OutsideCall { .. }
            | Planned::Grant { .. }
            | Planned::GiveUp { .. }
            | Planned::Make { .. }
            | Planned::MakeMinted { .. } => None,
        });
        for (asked, (module, input, paths)) in asked.iter().zip(calls) {
            self.waiting.push(WaitingCall {
                asked: asked.clone(),
                set: set.clone(),
                module: module.clone(),
                input: input.clone(),
                paths: paths.clone(),
                principal: principal.clone(),
                trace_context: trace_context.to_vec(),
                position,
                moved_at: time,
            });
        }
    }
}

/// What this answer says of this move's input: a record gives each key its schema takes from a caller by name, and any
/// other answer is the one key it takes. What it does not say the move refuses, by name, as a request's would be.
pub(crate) fn answer_as_input(action: Option<&Action>, answer: &Value) -> Vec<(String, Value)> {
    let Some(action) = action else {
        return Vec::new();
    };
    let wanted = action
        .input
        .keys
        .iter()
        .filter(|key| matches!(key.source, InputSource::Caller));
    let mut input = Vec::new();
    for key in wanted {
        let said = if let Value::Record(fields) = answer {
            fields.get(&key.name).cloned()
        } else {
            Some(answer.clone())
        };
        if let Some(said) = said {
            input.push((String::from(key.name.as_str()), said));
        }
    }
    input
}

/// What the kernel has for one declared input.
#[derive(Debug)]
pub enum Given<'a> {
    /// A typed value the kernel built: what a move's commit stored, or who it verified is calling.
    Built(Value),
    /// A field of a record, as the one read door answered the read of it (S-READ-01). Only this field is taken, however
    /// much else the read holds.
    Read { outcome: &'a ReadOutcome, field: Name },
    /// An effect's response as it came, which the kernel decodes into the input's type, so no module parses it.
    Response(&'a [u8]),
}

/// Exactly the inputs a contract declares, as typed values. Its one maker is [`DeclaredInputs::gather`].
#[derive(Debug, PartialEq, Eq)]
pub struct DeclaredInputs {
    value: Value,
}

impl DeclaredInputs {
    /// The inputs of one call of this module, or the refusal that stands in for it. Each field of a contract's record
    /// type is one declared input. A contract whose input is any other type has one input, which goes by the module's
    /// name. Nothing is taken from `given` but what the contract declares.
    pub fn gather(contract: &ModuleContract, given: &BTreeMap<Name, Given<'_>>) -> Result<Self, InputRefused> {
        let refused = |input: &Name, why| InputRefused {
            module: contract.name.clone(),
            input: input.clone(),
            why,
        };
        let mut encoded = Vec::new();
        let mut one = |input: &Name, expected: &Type| {
            let value = one_input(given.get(input), expected).map_err(|why| refused(input, why))?;
            write_value(&value, &mut encoded).map_err(|_| refused(input, InputRefusedFor::NotItsType))?;
            let size = u64::try_from(encoded.len()).unwrap_or(u64::MAX);
            MODULE_CALL_INPUT_CEILING
                .within(Bytes(size))
                .map_err(|reached| refused(input, InputRefusedFor::OverInputLimit(reached)))?;
            Ok(value)
        };
        let value = match &contract.input {
            Type::Record(fields) => {
                let mut values = BTreeMap::new();
                for (input, expected) in fields {
                    values.insert(input.clone(), one(input, expected)?);
                }
                Value::Record(values.into())
            }
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::List(..)
            | Type::Set(..)
            | Type::Map(..)
            | Type::Sum(..)
            | Type::Id(..)
            | Type::ForeignId(..)
            | Type::User
            | Type::Principal => one(&contract.name, &contract.input)?,
        };
        Ok(Self { value })
    }

    /// The inputs of a call whose every value its asking commit stored (S-COMMIT-05). A contract whose input is a record
    /// has each field given as it stands, so one the commit does not hold has no value and is refused by name.
    pub fn of_stored(contract: &ModuleContract, stored: &Value) -> Result<Self, InputRefused> {
        let mut given = BTreeMap::new();
        match &contract.input {
            // Each field is one declared input. What is not its record stands for nothing of it, so then the first declared
            // field has no value.
            Type::Record(_) => {
                if let Value::Record(fields) = stored {
                    for (input, value) in fields {
                        given.insert(input.clone(), Given::Built(value.clone()));
                    }
                }
            }
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::List(..)
            | Type::Set(..)
            | Type::Map(..)
            | Type::Sum(..)
            | Type::Id(..)
            | Type::ForeignId(..)
            | Type::User
            | Type::Principal => {
                given.insert(contract.name.clone(), Given::Built(stored.clone()));
            }
        }
        Self::gather(contract, &given)
    }

    /// The value the call's one input parameter carries.
    pub const fn value(&self) -> &Value {
        &self.value
    }
}

/// One declared input's value, of its declared type, or why it has none.
fn one_input(given: Option<&Given<'_>>, expected: &Type) -> Result<Value, InputRefusedFor> {
    let value = match given.ok_or(InputRefusedFor::NoValue)? {
        Given::Built(value) => value.clone(),
        Given::Read { outcome, field } => match outcome {
            ReadOutcome::Found { fields, .. } => fields.get(field).cloned().ok_or(InputRefusedFor::ReadRefused)?,
            ReadOutcome::Absent { .. } => return Err(InputRefusedFor::NoValue),
            ReadOutcome::Failed { .. } => return Err(InputRefusedFor::ReadRefused),
        },
        Given::Response(bytes) => {
            let json =
                json_from_text(bytes, DepthLeft::of(RECURSION)).map_err(|_| InputRefusedFor::ResponseDidNotDecode)?;
            from_json(&json, expected, DepthLeft::of(RECURSION)).map_err(|_| InputRefusedFor::ResponseDidNotDecode)?
        }
    };
    if value.conforms_to(expected, DepthLeft::of(RECURSION)) == Ok(true) {
        Ok(value)
    } else {
        Err(InputRefusedFor::NotItsType)
    }
}
