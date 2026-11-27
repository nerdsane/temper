//! What a commit says of an outside effect (S-WORK-07, S-DOOR-12): the effects its move asks for, each with
//! the key that commit stores, and what it journals of an attempt, a status query or a final outcome. Nothing
//! reads an effect any other way, so a reader needs no node's memory and no key is ever worked out again.
//!
//! A node-local task, off any handler, carries an effect out by asking its actor through the seam: [`EffectAsk`] is
//! all it can ask, and the machine decides each answer here, from the log it folds in that transaction. The rechecked
//! reply to [`EffectAsk::Begin`] is the go-ahead, so only the node that journaled a start sends that attempt,
//! once. One effect of a record is in flight at a time, and its next waits as what its own commit stored, in log
//! order. Each record of an actor has a slot of its own, so a child's call goes while its parent's hangs (S-WORK-07).

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::json::{Json, json_from_text, key_from_json};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, OutcomePaths};
use temper_ir::kinds::door::{Destination, Door};
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::{
    Count, DESTINATION_DEADLINE_CEILING, DepthLeft, EFFECT_FIRST_RESEND_WAIT, EFFECT_LONGEST_WAIT, EFFECT_RETRY_WINDOW,
    EFFECT_WAKE_AFTER, Milliseconds, RECURSION,
};
use temper_ir::schema::InputSource;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::Planned;

use crate::MachineError;
use crate::commit::CommitRecord;
use crate::keys::hex_of;
use crate::log::{
    Reader, put_bytes, put_count, put_list, put_option, put_position, put_text, read_follow_on, read_position,
    read_value, write, write_follow_on, write_value,
};
use crate::module_call::{DoorHeard, DoorRequest, ModuleEnded, read_place};

/// The name of an actor's one wake-up behind pending work on the seam (S-WORK-01). It is no name a timer an app
/// declares could have, since a declared name holds no `-`.
pub const WAKE_TIMER: &str = "kernel-wake";

/*@ data { @*/

/// One outside effect a commit asks for, in the order its follow-ons name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedEffect {
    pub destination: Name,
    /// A digest of the sending actor, the move's key, this commit's position in that actor's log and the step.
    /// Every attempt and every status query reads it from here (S-COMMIT-03).
    pub key: String,
    /// The "may repeat" label: its destination does not honour the key, so a resend may run it twice
    /// (S-DOOR-12).
    pub may_repeat: bool,
    /// The record its move moved, which the move its outcome feeds moves too.
    pub record: OpaqueId,
}

/// How one attempt ended (S-WORK-07).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptEnd {
    /// A 2xx that decoded into its contract's typed values.
    Answered,
    /// A 429 or a 503, which means nothing was performed.
    Transient,
    /// A timeout, a broken connection or another 5xx, so what it did there is not known.
    Unknown,
    /// Any other answer that is not a 2xx, or a response that does not decode.
    Failed,
    /// The door refused it, so nothing left on the hop it names.
    Refused,
}

/// An effect's final outcome, which goes with the declared move it feeds. The move on the `failed` and `unknown`
/// paths takes no input. The `refused` path's takes what `Refused::next_move` gives, and the `applied` path's takes
/// the keys of its input schema, decoded from the answer's JSON object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectOutcome {
    Answered,
    Failed,
    Refused,
    Unknown,
}

/// What a commit journals of one effect, named by the key its asking commit stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectEntry {
    /// An attempt starts, under this holder's epoch. The rechecked reply to this commit is its node's go-ahead, and
    /// only that node sends it, once. Attempts count from 1.
    Started { key: String, attempt: u32, epoch: u64 },
    /// That attempt ended, as its own node said, or as `Unknown` from a new holder that found no end. `retry_at` is
    /// when the next attempt may begin, stored here with the jitter it was worked out with, if one may.
    Ended {
        key: String,
        attempt: u32,
        end: AttemptEnd,
        retry_at: Option<u64>,
    },
    /// A status query about this attempt ended, and whether it said the effect was done. `retry_at` is as above.
    Queried {
        key: String,
        attempt: u32,
        done: bool,
        retry_at: Option<u64>,
    },
    /// The effect's final outcome, in the commit of the declared move it feeds (`Cause::EffectAnswer`).
    Outcome { key: String, outcome: EffectOutcome },
}

/*@ } @*/

impl CommitRecord {
    /// The outside effects this commit's move asks for, each as the commit stores it.
    pub fn effects_asked(&self) -> Vec<AskedEffect> {
        self.asked_effects.clone()
    }
}

impl AttemptEnd {
    const fn tag(self) -> u8 {
        match self {
            Self::Answered => b'a',
            Self::Transient => b't',
            Self::Unknown => b'u',
            Self::Failed => b'f',
            Self::Refused => b'r',
        }
    }

    fn from_tag(tag: u8) -> Result<Self, InputError> {
        match tag {
            b'a' => Ok(Self::Answered),
            b't' => Ok(Self::Transient),
            b'u' => Ok(Self::Unknown),
            b'f' => Ok(Self::Failed),
            b'r' => Ok(Self::Refused),
            _ => Err(InputError::Malformed {
                reading: "how an attempt ended",
            }),
        }
    }
}

impl EffectOutcome {
    const fn tag(self) -> u8 {
        match self {
            Self::Answered => b'a',
            Self::Failed => b'f',
            Self::Refused => b'r',
            Self::Unknown => b'u',
        }
    }

    fn from_tag(tag: u8) -> Result<Self, InputError> {
        match tag {
            b'a' => Ok(Self::Answered),
            b'f' => Ok(Self::Failed),
            b'r' => Ok(Self::Refused),
            b'u' => Ok(Self::Unknown),
            _ => Err(InputError::Malformed {
                reading: "an effect's outcome",
            }),
        }
    }
}

fn put_number(number: u64, out: &mut Vec<u8>) {
    temper_ir::encoding::write_u64(number, out);
}

fn read_attempt(reader: &mut Reader<'_>) -> Result<u32, InputError> {
    u32::try_from(reader.number()?).map_err(|_| InputError::Malformed {
        reading: "an attempt's number",
    })
}

/// Writes what a commit row holds of its effects.
pub(crate) fn put_effects(asked: &[AskedEffect], journal: &[EffectEntry], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_list(asked, out, |one, out| {
        put_text(one.destination.as_str(), out)?;
        put_text(&one.key, out)?;
        out.push(u8::from(one.may_repeat));
        put_text(one.record.as_str(), out)
    })?;
    put_count(journal.len(), out);
    for entry in journal {
        match entry {
            EffectEntry::Started { key, attempt, epoch } => {
                out.push(b's');
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
                put_number(*epoch, out);
            }
            EffectEntry::Ended {
                key,
                attempt,
                end,
                retry_at,
            } => {
                out.push(b'e');
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
                out.push(end.tag());
                put_position(*retry_at, out);
            }
            EffectEntry::Queried {
                key,
                attempt,
                done,
                retry_at,
            } => {
                out.push(b'q');
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
                out.push(u8::from(*done));
                put_position(*retry_at, out);
            }
            EffectEntry::Outcome { key, outcome } => {
                out.push(b'o');
                put_text(key, out)?;
                out.push(outcome.tag());
            }
        }
    }
    Ok(())
}

/// Reads the form [`put_effects`] writes.
pub(crate) fn read_effects(reader: &mut Reader<'_>) -> Result<(Vec<AskedEffect>, Vec<EffectEntry>), InputError> {
    let asked = reader.many(|reader| {
        Ok(AskedEffect {
            destination: reader.name()?,
            key: reader.text()?,
            may_repeat: reader.present()?,
            record: reader.id()?,
        })
    })?;
    let journal = reader.many(|reader| {
        Ok(match reader.byte()? {
            b's' => EffectEntry::Started {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
                epoch: reader.number()?,
            },
            b'e' => EffectEntry::Ended {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
                end: AttemptEnd::from_tag(reader.byte()?)?,
                retry_at: read_position(reader)?,
            },
            b'q' => EffectEntry::Queried {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
                done: reader.present()?,
                retry_at: read_position(reader)?,
            },
            b'o' => EffectEntry::Outcome {
                key: reader.text()?,
                outcome: EffectOutcome::from_tag(reader.byte()?)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "what a commit journals of an effect",
                });
            }
        })
    })?;
    Ok((asked, journal))
}

/// How an attempt ended, as the node that sent it heard it. An answer's body is undecoded here, so the machine is
/// what first reads it, by the input schema of the move it feeds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttemptHeard {
    /// A 2xx, and its body.
    Answered(Vec<u8>),
    Transient,
    Unknown,
    Failed,
    /// The door refused it, with what its `refused` path's move takes.
    Refused(Vec<(String, Value)>),
}

impl AttemptHeard {
    /// How the far side's answer reads: a 2xx is its body undecoded, a 429 or a 503 means nothing was performed, another
    /// 5xx is not known, and any other is a typed failure.
    pub fn of_status(status: u16, body: Vec<u8>) -> Self {
        match status {
            429 | 503 => Self::Transient,
            _ => match status / 100 {
                2 => Self::Answered(body),
                5 => Self::Unknown,
                _ => Self::Failed,
            },
        }
    }
}

/// All a node-local task can ask of an actor about its effects. Each may arrive more than once, and each answers
/// from the log it folds, so a repeat finds its step already taken and changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectAsk {
    /// What the first effect with no outcome of each record of the actor needs next. This writes nothing.
    Next,
    /// Journal the start of this attempt. Only the holder of this epoch may. It answers with a [`GoAhead`].
    Begin { key: String, attempt: u32, epoch: u64 },
    /// This attempt ended.
    End {
        key: String,
        attempt: u32,
        heard: AttemptHeard,
        jitter: u64,
    },
    /// This attempt started and no task here is running it, so no end will come. Only the holder of this epoch may
    /// say so.
    Close {
        key: String,
        attempt: u32,
        epoch: u64,
        jitter: u64,
    },
    /// This attempt's status query ended. `done` holds a 2xx's body.
    Queried {
        key: String,
        attempt: u32,
        done: Option<Vec<u8>>,
        jitter: u64,
    },
    /// This actor's first module call came out so, and ran this much. A repeat finds no such call waiting, and changes
    /// nothing, so what a second run of a pure module came to is never journaled.
    ModuleEnded {
        key: String,
        module: Name,
        ended: ModuleEnded,
        instructions: Count,
    },
    /// The run of a calling module keyed so asks for its door call at this place, under this holder's epoch, having run
    /// this many instructions. It answers with a [`crate::module_call::DoorGoAhead`]: the reply its journal holds there,
    /// the go-ahead for a start it journals now, or a stop (S-MODULE-11).
    DoorCall {
        key: String,
        place: u32,
        request: DoorRequest,
        epoch: u64,
        instructions: Count,
    },
    /// That door call ended. It answers with what the journal holds of it then, which the module is handed.
    DoorEnded { key: String, place: u32, heard: DoorHeard },
}

pub(crate) fn put_input(input: &[(String, Value)], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_list(input, out, |(key, value), out| {
        put_text(key, out)?;
        write_value(value, out)
    })?;
    Ok(())
}

pub(crate) fn read_input(reader: &mut Reader<'_>) -> Result<Vec<(String, Value)>, InputError> {
    reader.many(|reader| {
        let key = reader.text()?;
        Ok((key, read_value(reader)?))
    })
}

impl AttemptHeard {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Answered(body) => {
                out.push(b'a');
                put_bytes(body, out)?;
            }
            Self::Transient => out.push(b't'),
            Self::Unknown => out.push(b'u'),
            Self::Failed => out.push(b'f'),
            Self::Refused(input) => {
                out.push(b'r');
                put_input(input, out)?;
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'a' => Self::Answered(reader.bytes()?),
            b't' => Self::Transient,
            b'u' => Self::Unknown,
            b'f' => Self::Failed,
            b'r' => Self::Refused(read_input(reader)?),
            _ => {
                return Err(InputError::Malformed {
                    reading: "how an attempt was heard to end",
                });
            }
        })
    }
}

impl EffectAsk {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'e'];
        match self {
            Self::Next => out.push(b'n'),
            Self::Begin { key, attempt, epoch } => {
                out.push(b'b');
                put_text(key, &mut out)?;
                put_number(u64::from(*attempt), &mut out);
                put_number(*epoch, &mut out);
            }
            Self::End {
                key,
                attempt,
                heard,
                jitter,
            } => {
                out.push(b'e');
                put_text(key, &mut out)?;
                put_number(u64::from(*attempt), &mut out);
                heard.put(&mut out)?;
                put_number(*jitter, &mut out);
            }
            Self::Close {
                key,
                attempt,
                epoch,
                jitter,
            } => {
                out.push(b'c');
                put_text(key, &mut out)?;
                put_number(u64::from(*attempt), &mut out);
                put_number(*epoch, &mut out);
                put_number(*jitter, &mut out);
            }
            Self::Queried {
                key,
                attempt,
                done,
                jitter,
            } => {
                out.push(b'q');
                put_text(key, &mut out)?;
                put_number(u64::from(*attempt), &mut out);
                put_option(done.as_ref(), &mut out, |body, out| put_bytes(body, out))?;
                put_number(*jitter, &mut out);
            }
            Self::ModuleEnded {
                key,
                module,
                ended,
                instructions,
            } => {
                out.push(b'm');
                put_text(key, &mut out)?;
                put_text(module.as_str(), &mut out)?;
                ended.put(&mut out)?;
                put_number(instructions.0, &mut out);
            }
            Self::DoorCall {
                key,
                place,
                request,
                epoch,
                instructions,
            } => {
                out.push(b'd');
                put_text(key, &mut out)?;
                put_number(u64::from(*place), &mut out);
                request.put(&mut out)?;
                put_number(*epoch, &mut out);
                put_number(instructions.0, &mut out);
            }
            Self::DoorEnded { key, place, heard } => {
                out.push(b'f');
                put_text(key, &mut out)?;
                put_number(u64::from(*place), &mut out);
                heard.put(&mut out)?;
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'e' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "what a node asks of an effect",
            }
            .into());
        };
        let asked = match reader.byte()? {
            b'n' => Self::Next,
            b'b' => Self::Begin {
                key: reader.text()?,
                attempt: read_attempt(&mut reader)?,
                epoch: reader.number()?,
            },
            b'e' => Self::End {
                key: reader.text()?,
                attempt: read_attempt(&mut reader)?,
                heard: AttemptHeard::read(&mut reader)?,
                jitter: reader.number()?,
            },
            b'c' => Self::Close {
                key: reader.text()?,
                attempt: read_attempt(&mut reader)?,
                epoch: reader.number()?,
                jitter: reader.number()?,
            },
            b'q' => Self::Queried {
                key: reader.text()?,
                attempt: read_attempt(&mut reader)?,
                done: reader.optional(Reader::bytes)?,
                jitter: reader.number()?,
            },
            b'm' => Self::ModuleEnded {
                key: reader.text()?,
                module: reader.name()?,
                ended: ModuleEnded::read(&mut reader)?,
                instructions: Count(reader.number()?),
            },
            b'd' => Self::DoorCall {
                key: reader.text()?,
                place: read_place(&mut reader)?,
                request: DoorRequest::read(&mut reader)?,
                epoch: reader.number()?,
                instructions: Count(reader.number()?),
            },
            b'f' => Self::DoorEnded {
                key: reader.text()?,
                place: read_place(&mut reader)?,
                heard: DoorHeard::read(&mut reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "what a node asks of an effect",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(asked)
    }
}

/// What a record's first effect with no outcome needs next, as [`EffectAsk::Next`] answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectWork {
    /// The next step waits for its time, and the actor's wake-up keeps it.
    Later,
    /// The next attempt may begin.
    Begin { key: String, attempt: u32 },
    /// This attempt has a start and no end, so whoever asked, if it is running nothing of this record's, closes it.
    Close { key: String, attempt: u32 },
    /// This attempt's unknown goes to its destination's status query, a GET of this path.
    Query {
        key: String,
        attempt: u32,
        destination: Name,
        path: String,
        deadline: Milliseconds,
        /// The trace context of the request behind the effect's move, which the query is sent in (S-OBSERVE-04).
        trace: Vec<u8>,
    },
    /// This module call has no outcome yet, so the node runs it, on what its asking commit stored. A pure module touches
    /// nothing outside, so running it twice costs what it ran, and the first end to reach the log is the one that counts.
    /// It runs in the trace of the request behind its asking move (S-OBSERVE-04).
    RunModule {
        key: String,
        module: Name,
        input: Value,
        trace: Vec<u8>,
    },
}

/// The answer to [`EffectAsk::Next`]: the holder that answered, and for each record with an effect waiting, in the
/// order of its first such effect, what comes next, or while a module call waits, that call alone. None at all means
/// nothing waits, so the node has nothing to do here until it hears of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Working {
    pub epoch: u64,
    pub slots: Vec<(OpaqueId, EffectWork)>,
}

/// A work's or a go-ahead's tag, upper-case when it carries a trace, so one with none is the bytes it was before
/// traces were carried (a DST run's, which sends none, stays bit-identical).
fn tagged(tag: u8, trace: &[u8]) -> u8 {
    if trace.is_empty() {
        tag
    } else {
        tag.to_ascii_uppercase()
    }
}

/// The trace after a tag, if its tag says one follows.
fn trace_after(tag: u8, reader: &mut Reader<'_>) -> Result<Vec<u8>, InputError> {
    if tag.is_ascii_uppercase() {
        reader.bytes()
    } else {
        Ok(Vec::new())
    }
}

impl EffectWork {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), MachineError> {
        match self {
            EffectWork::Later => out.push(b'l'),
            EffectWork::Begin { key, attempt } => {
                out.push(b'b');
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
            }
            EffectWork::Close { key, attempt } => {
                out.push(b'c');
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
            }
            EffectWork::Query {
                key,
                attempt,
                destination,
                path,
                deadline,
                trace,
            } => {
                out.push(tagged(b'q', trace));
                put_text(key, out)?;
                put_number(u64::from(*attempt), out);
                put_text(destination.as_str(), out)?;
                put_text(path, out)?;
                put_number(deadline.0, out);
                if !trace.is_empty() {
                    put_bytes(trace, out)?;
                }
            }
            EffectWork::RunModule {
                key,
                module,
                input,
                trace,
            } => {
                out.push(tagged(b'r', trace));
                put_text(key, out)?;
                put_text(module.as_str(), out)?;
                write_value(input, out)?;
                if !trace.is_empty() {
                    put_bytes(trace, out)?;
                }
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, MachineError> {
        let tag = reader.byte()?;
        Ok(match tag {
            b'l' => EffectWork::Later,
            b'b' => EffectWork::Begin {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
            },
            b'c' => EffectWork::Close {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
            },
            b'q' | b'Q' => EffectWork::Query {
                key: reader.text()?,
                attempt: read_attempt(reader)?,
                destination: reader.name()?,
                path: reader.text()?,
                deadline: Milliseconds(reader.number()?),
                trace: trace_after(tag, reader)?,
            },
            b'r' | b'R' => EffectWork::RunModule {
                key: reader.text()?,
                module: reader.name()?,
                input: read_value(reader)?,
                trace: trace_after(tag, reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "what an effect needs next",
                }
                .into());
            }
        })
    }
}

impl Working {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        put_number(self.epoch, &mut out);
        put_list(&self.slots, &mut out, |(record, work), out| {
            put_text(record.as_str(), out)?;
            work.put(out)
        })?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let epoch = reader.number()?;
        let mut slots = Vec::new();
        for _ in 0..reader.number()? {
            let record = reader.id()?;
            slots.push((record, EffectWork::read(&mut reader)?));
        }
        reader.finished()?;
        Ok(Self { epoch, slots })
    }
}

/// The answer to [`EffectAsk::Begin`], which only the recheck let go: this node may send this attempt, once, or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoAhead {
    Send {
        destination: Name,
        /// What its move left: a record of `method`, `path` and `body`, each text.
        request: Value,
        /// The move a refusal goes on to, if the effect declares one.
        refused_path: Option<Name>,
        deadline: Milliseconds,
        /// For a resend, how long the window of what its target keeps keys for and the effects' retry window has left at
        /// its start's commit time. The recheck may let the go-ahead go long after the start, and a resend is sent
        /// only "inside the time the destination declares its target keeps keys (S-DOOR-12), after which the effect
        /// ends unknown" (S-WORK-07), so its node sends nothing once that much has passed on its clocks since it asked
        /// to begin. A first attempt has none, as the window bounds resends only.
        window_left: Option<Milliseconds>,
        /// The trace context of the request behind the effect's move, which the attempt is sent in (S-OBSERVE-04).
        trace: Vec<u8>,
    },
    No,
}

impl GoAhead {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Send {
                destination,
                request,
                refused_path,
                deadline,
                window_left,
                trace,
            } => {
                out.push(tagged(b's', trace));
                put_text(destination.as_str(), &mut out)?;
                write_value(request, &mut out)?;
                put_option(refused_path.as_ref().map(|path| path.as_str()), &mut out, put_text)?;
                put_number(deadline.0, &mut out);
                match window_left {
                    Some(left) => {
                        out.push(1);
                        put_number(left.0, &mut out);
                    }
                    None => out.push(0),
                }
                if !trace.is_empty() {
                    put_bytes(trace, &mut out)?;
                }
            }
            Self::No => out.push(b'n'),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let tag = reader.byte()?;
        let go = match tag {
            b's' | b'S' => Self::Send {
                destination: reader.name()?,
                request: read_value(&mut reader)?,
                refused_path: reader.optional(Reader::name)?,
                deadline: Milliseconds(reader.number()?),
                window_left: reader.optional(|reader| Ok(Milliseconds(reader.number()?)))?,
                trace: trace_after(tag, &mut reader)?,
            },
            b'n' => Self::No,
            _ => {
                return Err(InputError::Malformed {
                    reading: "an attempt's go-ahead",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(go)
    }
}

/// What an actor's log says of one effect with no outcome yet.
#[derive(Clone, Debug)]
pub(crate) struct WaitingEffect {
    pub(crate) asked: AskedEffect,
    /// The record type of the record the asking move moved, whose action each path is (S-IR-05).
    pub(crate) set: Name,
    pub(crate) request: Value,
    pub(crate) paths: OutcomePaths,
    pub(crate) principal: Principal,
    pub(crate) trace_context: Vec<u8>,
    /// The position of the commit that asks it.
    pub(crate) position: u64,
    /// That commit's time.
    pub(crate) asked_at: u64,
    /// The time of the last commit that journaled anything of it, or asked it.
    pub(crate) moved_at: u64,
    /// How many attempts have started.
    pub(crate) started: u32,
    /// The epoch of the holder whose attempt has a start and no end.
    pub(crate) open: Option<u64>,
    pub(crate) last_end: Option<AttemptEnd>,
    /// The attempt whose status query has ended.
    pub(crate) queried: Option<u32>,
    pub(crate) retry_at: Option<u64>,
}

/// The effects of a log with no outcome yet, in the order their commits ask them. Of each record, only the first is
/// in flight, and the rest wait behind it, so a record's stuck call delays only its own effects.
#[derive(Clone, Debug, Default)]
pub(crate) struct EffectsSoFar {
    waiting: Vec<WaitingEffect>,
}

/// The longest a key may be kept for by what a destination declares, or the window all effects share.
fn resend_window(destination: Option<&Destination>) -> u64 {
    let window = EFFECT_RETRY_WINDOW.value().0;
    let kept = destination.and_then(|one| one.keeps_keys_for);
    kept.map_or(window, |kept| kept.0.min(window))
}

/// A destination's own deadline, or for one no bundle declares any more, the most any may.
pub(crate) fn deadline_of(destination: Option<&Destination>) -> Milliseconds {
    destination.map_or(DESTINATION_DEADLINE_CEILING.value(), |one| one.deadline)
}

/// The wait before the attempt after this one, jittered, doubling up to its cap.
fn backoff_after(attempt: u32, jitter: u64) -> u64 {
    let first = EFFECT_FIRST_RESEND_WAIT.value().0;
    let doubled = 1_u64
        .checked_shl(attempt.saturating_sub(1))
        .and_then(|times| first.checked_mul(times));
    let wait = doubled.map_or(EFFECT_LONGEST_WAIT.value().0, |wait| {
        wait.min(EFFECT_LONGEST_WAIT.value().0)
    });
    // Up to half as long again, by the randomness the shell handed in (C-02).
    let spread = (wait >> 1).saturating_add(1);
    wait.saturating_add(jitter.checked_rem(spread).unwrap_or(0))
}

impl WaitingEffect {
    /// When the attempt after the last one may begin, if one may: inside the span attempts have, and what the
    /// destination keeps keys for.
    pub(crate) fn retry_time(&self, now: u64, destination: Option<&Destination>, jitter: u64) -> Option<u64> {
        let at = now.saturating_add(backoff_after(self.started, jitter));
        self.may_begin_at(at, destination).then_some(at)
    }

    /// An attempt begun at this time is inside what the destination's target keeps keys for and the dedup window.
    pub(crate) fn may_begin_at(&self, at: u64, destination: Option<&Destination>) -> bool {
        at.saturating_sub(self.asked_at) <= resend_window(destination)
    }

    /// How long after this time an attempt may still begin inside that window: none once it has ended.
    pub(crate) fn window_left(&self, at: u64, destination: Option<&Destination>) -> u64 {
        self.asked_at
            .saturating_add(resend_window(destination))
            .saturating_sub(at)
    }

    /// This attempt ended unknown and its destination's query has yet to end.
    fn query_due(&self, destination: Option<&Destination>) -> bool {
        let queries = destination.is_some_and(|one| one.status_query.is_some() && !one.at_most_once);
        queries && self.last_end == Some(AttemptEnd::Unknown) && self.queried != Some(self.started)
    }

    fn work(&self, now: u64, destination: Option<&Destination>) -> EffectWork {
        let key = self.asked.key.clone();
        let attempt = self.started;
        if self.open.is_some() {
            return EffectWork::Close { key, attempt };
        }
        if self.query_due(destination) {
            let (deadline, query) = (
                deadline_of(destination),
                destination.and_then(|one| one.status_query.as_ref()),
            );
            if let Some(query) = query {
                return EffectWork::Query {
                    key,
                    attempt,
                    destination: self.asked.destination.clone(),
                    path: String::from(query.path.as_str()),
                    deadline,
                    trace: self.trace_context.clone(),
                };
            }
        }
        if self.retry_at.is_some_and(|at| now < at) {
            return EffectWork::Later;
        }
        EffectWork::Begin {
            key,
            attempt: attempt.saturating_add(1),
        }
    }

    /// When this effect's actor wakes if nothing else moves it on.
    fn wake_at(&self, destination: Option<&Destination>) -> u64 {
        let after = EFFECT_WAKE_AFTER.value().0;
        if self.open.is_some() || self.query_due(destination) {
            return self
                .moved_at
                .saturating_add(deadline_of(destination).0)
                .saturating_add(after);
        }
        self.retry_at.unwrap_or_else(|| self.moved_at.saturating_add(after))
    }
}

impl EffectsSoFar {
    /// What a checkpoint holds of these (S-LOG-10): every effect with no outcome yet, whole, in log order, so a log
    /// folded from the checkpoint goes on with each as a log folded from its first commit does.
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        put_list(&self.waiting, out, |one, out| {
            put_text(one.asked.destination.as_str(), out)?;
            put_text(&one.asked.key, out)?;
            out.push(u8::from(one.asked.may_repeat));
            write(&one.asked.record, out)?;
            put_text(one.set.as_str(), out)?;
            let call = Planned::OutsideCall {
                destination: one.asked.destination.clone(),
                request: one.request.clone(),
                paths: one.paths.clone(),
            };
            write_follow_on(&call, out)?;
            write(&one.principal, out)?;
            put_bytes(&one.trace_context, out)?;
            for number in [one.position, one.asked_at, one.moved_at, u64::from(one.started)] {
                put_number(number, out);
            }
            put_position(one.open, out);
            put_option(one.last_end, out, |end, out| {
                out.push(end.tag());
                Ok::<(), InputError>(())
            })?;
            put_position(one.queried.map(u64::from), out);
            put_position(one.retry_at, out);
            Ok(())
        })
    }

    /// Reads the form [`Self::put`] writes.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let waiting = reader.many(|reader| {
            let asked = AskedEffect {
                destination: reader.name()?,
                key: reader.text()?,
                may_repeat: reader.present()?,
                record: reader.id()?,
            };
            let set = reader.name()?;
            let Planned::OutsideCall { request, paths, .. } = read_follow_on(reader)? else {
                return Err(InputError::Malformed {
                    reading: "a checkpoint's waiting effect",
                });
            };
            let principal = reader.read()?;
            let trace_context = reader.bytes()?;
            let position = reader.number()?;
            let asked_at = reader.number()?;
            let moved_at = reader.number()?;
            let started = read_attempt(reader)?;
            let open = read_position(reader)?;
            let last_end = reader.optional(|reader| AttemptEnd::from_tag(reader.byte()?))?;
            let queried = read_position(reader)?
                .map(|attempt| {
                    u32::try_from(attempt).map_err(|_| InputError::Malformed {
                        reading: "an attempt's number",
                    })
                })
                .transpose()?;
            let retry_at = read_position(reader)?;
            Ok(WaitingEffect {
                asked,
                set,
                request,
                paths,
                principal,
                trace_context,
                position,
                asked_at,
                moved_at,
                started,
                open,
                last_end,
                queried,
                retry_at,
            })
        })?;
        Ok(Self { waiting })
    }
}

impl EffectsSoFar {
    /// Some effect waits.
    pub(crate) fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Each record's effect in flight, or next to go: the first of that record's, in log order.
    fn firsts(&self) -> impl Iterator<Item = &WaitingEffect> {
        self.waiting.iter().enumerate().filter_map(|(place, effect)| {
            let before = self.waiting.get(..place).unwrap_or_default();
            let ahead = before.iter().any(|one| one.asked.record == effect.asked.record);
            (!ahead).then_some(effect)
        })
    }

    /// The effect this key names, while it is its record's one in flight.
    pub(crate) fn in_flight(&self, key: &str) -> Option<&WaitingEffect> {
        self.firsts().find(|effect| effect.asked.key == key)
    }

    /// What each record's first effect needs next, by its record.
    pub(crate) fn next_work(&self, now: u64, app: &App) -> Vec<(OpaqueId, EffectWork)> {
        self.firsts()
            .map(|effect| {
                let work = effect.work(now, destination_named(app, &effect.asked.destination));
                (effect.asked.record.clone(), work)
            })
            .collect()
    }

    /// When the actor wakes behind these, if any waits: the soonest any record's first effect needs it.
    pub(crate) fn wake_at(&self, app: &App) -> Option<u64> {
        self.firsts()
            .map(|effect| effect.wake_at(destination_named(app, &effect.asked.destination)))
            .min()
    }

    /// Folds in what one commit, at this time, asks and journals.
    pub(crate) fn fold(&mut self, commit: &CommitRecord, time: u64) {
        // A move writes its own record first, so what asks an effect wrote one.
        if let Some(own) = commit.written.first() {
            let asker = (&commit.principal, commit.trace_context.as_slice(), &own.record);
            self.asked_now(
                &commit.asked_effects,
                &commit.follow_ons,
                asker,
                (commit.position, time),
            );
        }
        self.journal(&commit.effect_journal, time);
    }

    /// Folds in these entries of a commit at this time.
    pub(crate) fn journal(&mut self, entries: &[EffectEntry], time: u64) {
        for entry in entries {
            let key = match entry {
                EffectEntry::Started { key, .. }
                | EffectEntry::Ended { key, .. }
                | EffectEntry::Queried { key, .. }
                | EffectEntry::Outcome { key, .. } => key,
            };
            let Some(place) = self.waiting.iter().position(|one| one.asked.key == *key) else {
                continue;
            };
            if let EffectEntry::Outcome { .. } = entry {
                let ended = self.waiting.remove(place);
                // What comes next of its record starts its wait now.
                let next = self
                    .waiting
                    .iter_mut()
                    .find(|one| one.asked.record == ended.asked.record);
                if let Some(next) = next {
                    next.moved_at = time;
                }
                continue;
            }
            let Some(effect) = self.waiting.get_mut(place) else {
                continue;
            };
            effect.moved_at = time;
            match entry {
                EffectEntry::Started { attempt, epoch, .. } => {
                    effect.started = *attempt;
                    effect.open = Some(*epoch);
                    effect.retry_at = None;
                }
                EffectEntry::Ended { end, retry_at, .. } => {
                    effect.open = None;
                    effect.last_end = Some(*end);
                    effect.retry_at = *retry_at;
                }
                EffectEntry::Queried { attempt, retry_at, .. } => {
                    effect.queried = Some(*attempt);
                    effect.retry_at = *retry_at;
                }
                EffectEntry::Outcome { .. } => {}
            }
        }
    }

    /// Folds in the effects a move at this position and time asks. Each is the outside call at its turn among the
    /// follow-ons, which keep the order the commit stores them in.
    pub(crate) fn asked_now(
        &mut self,
        asked: &[AskedEffect],
        follow_ons: &[Planned<Value>],
        (principal, trace_context, set): (&Principal, &[u8], &Name),
        (position, time): (u64, u64),
    ) {
        let calls = follow_ons.iter().filter_map(|one| match one {
            Planned::OutsideCall { request, paths, .. } => Some((request, paths)),
            Planned::Intent { .. }
            | Planned::Message { .. }
            | Planned::ToOtherApp { .. }
            | Planned::ArmTimer { .. }
            | Planned::CancelTimer { .. }
            | Planned::ModuleCall { .. }
            | Planned::Grant { .. }
            | Planned::GiveUp { .. }
            | Planned::Make { .. }
            | Planned::MakeMinted { .. } => None,
        });
        for (asked, (request, paths)) in asked.iter().zip(calls) {
            self.waiting.push(WaitingEffect {
                asked: asked.clone(),
                set: set.clone(),
                request: request.clone(),
                paths: paths.clone(),
                principal: principal.clone(),
                trace_context: trace_context.to_vec(),
                position,
                asked_at: time,
                moved_at: time,
                started: 0,
                open: None,
                last_end: None,
                queried: None,
                retry_at: None,
            });
        }
    }
}

/// The destination this name is, among those the bundle declares.
pub(crate) fn destination_named<'a>(app: &'a App, name: &Name) -> Option<&'a Destination> {
    app.doors
        .iter()
        .filter_map(Door::destination)
        .find(|destination| destination.name == *name)
}

/// The text of a follow-on's stored key, as a commit keeps it for an effect and every attempt sends it.
pub(crate) fn effect_key_text(key: &[u8]) -> String {
    hex_of(key)
}

/// The key of one journaling step of an effect: its key and which step, so each is a commit of its own and a repeat
/// of a step is known by what it finds in the log, and no two share a dedup entry.
pub(crate) fn effect_step_key(key: &str, step: u8, attempt: u32) -> Result<Vec<u8>, InputError> {
    let mut fed = alloc::vec![b'e', step];
    put_text(key, &mut fed)?;
    put_number(u64::from(attempt), &mut fed);
    Ok(sha256(&fed).0.to_vec())
}

/// What this body says of this move's input, or nothing if it does not decode into it: each key its schema takes from
/// a caller, of its type, from the answer's JSON object, with a key its type lets go left out. What else the object
/// holds nothing reads. A move that takes no key reads nothing of the body.
pub(crate) fn decode_answer(action: Option<&Action>, body: &[u8]) -> Option<Vec<(String, Value)>> {
    let Some(action) = action else {
        return Some(Vec::new());
    };
    let wanted: Vec<_> = action
        .input
        .keys
        .iter()
        .filter(|key| matches!(key.source, InputSource::Caller))
        .collect();
    if wanted.is_empty() {
        return Some(Vec::new());
    }
    let depth = DepthLeft::of(RECURSION);
    let Ok(Json::Object(held)) = json_from_text(body, depth) else {
        return None;
    };
    let mut input = Vec::new();
    for key in wanted {
        let mut found = held.iter().filter(|(name, _)| name == key.name.as_str());
        match (found.next(), found.next()) {
            (Some((_, json)), None) => {
                let value = key_from_json(json, &key.ty, DepthLeft::of(RECURSION)).ok()?;
                input.push((String::from(key.name.as_str()), value));
            }
            (None, _) if key.ty.left_out_value().is_some() => {}
            (None | Some(_), _) => return None,
        }
    }
    Some(input)
}
