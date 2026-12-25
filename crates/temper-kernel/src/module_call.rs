//! What a module call starts from (S-MODULE-04), the limits it runs under (S-MODULE-09), which decide before any module
//! runs, and how it ended, as a commit journals it (S-COMMIT-05, S-WORK-09). The engine that runs one is `temper-wasm`, and it
//! takes only [`DeclaredInputs`], which only [`DeclaredInputs::gather`] makes, so a call can't start from anything this has
//! not looked at.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::errors::{InputError, LimitReached};
use temper_ir::hash::sha256;
use temper_ir::json::{from_json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::BundleLimit;
use temper_ir::kinds::action::{Action, ModulePaths};
use temper_ir::kinds::module::ModuleContract;
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, EFFECT_WAKE_AFTER, MODULE_CALL_INPUT_CEILING, MODULE_CALL_INSTRUCTIONS_CEILING,
    MODULE_CALL_MEMORY_CEILING, MODULE_REPLY_JOURNALED, MODULE_RUN_CALLS_CEILING, Milliseconds, RECURSION,
};
use temper_ir::schema::InputSource;
use temper_ir::values::{Name, OpaqueId, Type, Value};

use temper_step::Planned;

use crate::MachineError;
use crate::caller::CauseStanding;
use crate::commit::{CheckpointForm, CommitRecord};
use crate::effects::{effect_key_text, effect_step_key};
use crate::log::{
    Reader, feed, malformed, put_bytes, put_count, put_list, put_option, put_text, read_follow_on, read_value, write,
    write_follow_on, write_value,
};
use crate::outcome::ReadOutcome;

/// What one call of a module runs under: what its bundle declares, and never more than the operator's ceiling. A
/// bundle that declares nothing gets the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLimits {
    pub memory: Bytes,
    pub instructions: Count,
    /// The most egress calls one run may make, which only a calling module has.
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
    /// It reached the elapsed-time deadline, the one stop known to work on a loop of `memory.fill`.
    PastDeadline,
    /// It answered, and the answer is not of its interface's type or the contract's, or holds more than may cross into
    /// the host, so it is never used.
    AnswerDidNotDecode,
    /// The component has no such call, or its call does not take these inputs: what admission refuses, kept out of a
    /// node's way all the same, or an input the interface can't carry.
    CouldNotCall,
    /// A calling module's run asked for an egress call past its contract's most calls, so it ended with no result, its earlier
    /// calls' effects standing (S-MODULE-09).
    PastMostCalls,
    /// A calling module's run, run again from its first line, asked at a place a call whose request differs from the one
    /// its journal holds there, so it ended with nothing sent (S-MODULE-11).
    RequestDiffered,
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
    /// The read authorizer refused it, or let the read through without this field.
    ReadRefused,
    /// An effect's response is not a value of the input's type.
    ResponseDidNotDecode,
    /// A value the kernel has is not of the type the contract declares.
    NotItsType,
    /// The inputs so far, this one included, are past the call's input-size limit.
    OverInputLimit(LimitReached),
}

/// How a calling module's egress call asks, the kernel's one form for every calling module (S-MODULE-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EgressMethod {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
}

/// One egress call a calling module's run makes, as the module asked it: a destination its contract declares, and below that
/// destination's fixed prefix, the rest of the path and the query, the headers and the body, as bytes. It holds no
/// secret, since a module can't read one: a destination that names a signing module has it sign the call at send time
/// with the destination's keys (S-DOOR-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EgressRequest {
    pub destination: Name,
    pub method: EgressMethod,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The keys a module admitted under IR 18 or before asked to go with, by their handles. Since IR 19 only a signing
    /// module is handed a key, so a call that names any is refused with nothing sent, and its reply says why
    /// ([`EgressReply::KeyWithoutMiddleware`]); one that names none goes as any other.
    pub old_form_keys: Vec<Name>,
}

/// What the egress adapter's function returns to a calling module, as the run's journal holds it, and a replay hands back by place
/// (S-MODULE-11). A status of 0 says there was no answer to read one from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EgressReply {
    /// What the far side answered, whatever its status: its headers, with nothing of any key in them (S-DOOR-02), and its
    /// body as bytes.
    Answered {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// No answer came to read: nothing was sent, or nothing could be (status 0). A journal of a release before also holds
    /// a non-2xx answer so, under its status.
    Failed { status: u16 },
    /// The egress adapter refused it, so nothing left on the hop it names, or its destination is not one its contract declares.
    Refused,
    /// What it did there is not known: the connection broke, the deadline came first, or the life that sent it is gone.
    Unknown,
    /// An answer whose headers and body are longer than a journal holds of one reply ([`MODULE_REPLY_JOURNALED`]): its
    /// status and how many bytes they were, and none of them. A module built against an egress adapter form with no such case is
    /// handed it as `Failed` under its status, as it was before the case was there.
    TooLarge { status: u16, bytes: u64 },
    /// Refused with nothing sent: the module was admitted under IR 18 or before and asks for a key in its call
    /// ([`EgressRequest::old_form_keys`]), which only a signing module is handed now, so its app must be admitted again with
    /// a middleware destination. The module is handed `Refused`; the journal keeps why.
    KeyWithoutMiddleware,
}

/// How an egress call ended, as the node that sent it heard it. The body is undecoded here, so the machine is what first reads
/// it, and what it journals is what the module gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EgressHeard {
    Answered {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Failed {
        status: u16,
    },
    Refused,
    Unknown,
}

/// What a commit journals of a calling module's run's egress calls, each named by the run's stored key and its place, the
/// ordinal of its egress call in the run (S-MODULE-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EgressEntry {
    /// The call at this place starts under this holder's epoch, its request's digest journaled before it is sent.
    /// The rechecked reply to this commit is its node's go-ahead, and only that node sends it, once.
    Started {
        key: String,
        place: u32,
        digest: Vec<u8>,
        epoch: u64,
    },
    /// That call ended, and the module is handed this.
    Ended {
        key: String,
        place: u32,
        reply: EgressReply,
    },
}

/*@ } @*/

impl EgressMethod {
    /// The method's word, as HTTP says it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// Every method, in the order the egress adapter's function's variant lists them.
    pub const ALL: [Self; 6] = [Self::Get, Self::Head, Self::Post, Self::Put, Self::Patch, Self::Delete];

    const fn tag(self) -> u8 {
        match self {
            Self::Get => b'g',
            Self::Head => b'h',
            Self::Post => b'p',
            Self::Put => b'u',
            Self::Patch => b'a',
            Self::Delete => b'd',
        }
    }

    fn from_tag(tag: u8) -> Result<Self, InputError> {
        Self::ALL
            .into_iter()
            .find(|one| one.tag() == tag)
            .ok_or(InputError::Malformed {
                reading: "an egress call's method",
            })
    }
}

/// A request with two keys or more names them under a tag of its own, after none (0) and one (1).
const MANY_KEYS: u8 = 2;

impl EgressRequest {
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        put_text(self.destination.as_str(), out)?;
        out.push(self.method.tag());
        put_text(&self.path, out)?;
        put_list(&self.headers, out, |(header, value), out| {
            put_text(header, out)?;
            put_text(value, out)
        })?;
        put_bytes(&self.body, out)?;
        match self.old_form_keys.as_slice() {
            [] => {
                out.push(0);
                Ok(())
            }
            [one] => {
                out.push(1);
                put_text(one.as_str(), out)
            }
            many => {
                out.push(MANY_KEYS);
                put_list(many, out, |key, out| put_text(key.as_str(), out))
            }
        }
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let destination = reader.name()?;
        let method = EgressMethod::from_tag(reader.byte()?)?;
        let path = reader.text()?;
        let headers = reader.many(|reader| Ok((reader.text()?, reader.text()?)))?;
        Ok(Self {
            destination,
            method,
            path,
            headers,
            body: reader.bytes()?,
            old_form_keys: match reader.byte()? {
                0 => Vec::new(),
                1 => alloc::vec![reader.name()?],
                MANY_KEYS => reader.many(Reader::name)?,
                _ => {
                    return Err(malformed("an egress call's keys"));
                }
            },
        })
    }

    /// What the journal holds of this request: a digest of all of it, each part framed so two can't read as one. A
    /// request holds no secret, so nothing here needs a handle in a secret's place. Its parts are the four, then two a
    /// header, then the body, an even count, as before bodies were bytes, so a run journaled by a release before replays
    /// to the same digest; an old form's key's handle is fed last, an odd count, and two keys or more are one last part
    /// that starts with a zero byte, which starts no handle.
    pub fn digest(&self) -> Vec<u8> {
        let mut fed = Vec::new();
        feed(self.destination.as_str().as_bytes(), &mut fed);
        feed(self.method.word().as_bytes(), &mut fed);
        feed(self.path.as_bytes(), &mut fed);
        for (header, value) in &self.headers {
            feed(header.as_bytes(), &mut fed);
            feed(value.as_bytes(), &mut fed);
        }
        feed(&self.body, &mut fed);
        match self.old_form_keys.as_slice() {
            [] => {}
            [one] => feed(one.as_str().as_bytes(), &mut fed),
            many => {
                let mut keys = alloc::vec![0];
                many.iter().for_each(|key| feed(key.as_str().as_bytes(), &mut keys));
                feed(&keys, &mut fed);
            }
        }
        sha256(&fed).0.to_vec()
    }
}

impl EgressReply {
    /// How a journal spells it: as its node would have heard it, and a reply too large to hand over as its own tag, with
    /// its status and length, so a replay hands back the same whatever form of the egress adapter the module was built against.
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        let heard = match self {
            Self::Answered { status, headers, body } => EgressHeard::Answered {
                status: *status,
                headers: headers.clone(),
                body: body.clone(),
            },
            Self::Failed { status } => EgressHeard::Failed { status: *status },
            Self::Refused => EgressHeard::Refused,
            Self::Unknown => EgressHeard::Unknown,
            Self::TooLarge { status, bytes } => {
                out.push(b't');
                temper_ir::encoding::write_u64(u64::from(*status), out);
                temper_ir::encoding::write_u64(*bytes, out);
                return Ok(());
            }
            // A tag no end a node hears has.
            Self::KeyWithoutMiddleware => {
                out.push(b'k');
                return Ok(());
            }
        };
        heard.put(out)
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let tag = reader.byte()?;
        if tag == b'k' {
            return Ok(Self::KeyWithoutMiddleware);
        }
        Ok(match EgressHeard::read_or_too_large(tag, reader)? {
            Ok(EgressHeard::Answered { status, headers, body }) => Self::Answered { status, headers, body },
            Ok(EgressHeard::Failed { status }) => Self::Failed { status },
            Ok(EgressHeard::Refused) => Self::Refused,
            Ok(EgressHeard::Unknown) => Self::Unknown,
            Err((status, bytes)) => Self::TooLarge { status, bytes },
        })
    }
}

impl EgressHeard {
    /// An answer is written with its headers under `b`; a release before wrote one with none under `a`, a 2xx alone.
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Answered { status, headers, body } => {
                out.push(b'b');
                temper_ir::encoding::write_u64(u64::from(*status), out);
                put_list(headers, out, |(name, value), out| {
                    put_text(name, out)?;
                    put_text(value, out)
                })?;
                put_bytes(body, out)?;
            }
            Self::Failed { status } => {
                out.push(b'f');
                temper_ir::encoding::write_u64(u64::from(*status), out);
            }
            Self::Refused => out.push(b'r'),
            Self::Unknown => out.push(b'u'),
        }
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let tag = reader.byte()?;
        match Self::read_or_too_large(tag, reader)? {
            Ok(heard) => Ok(heard),
            Err(_) => Err(malformed("how an egress call was heard to end")),
        }
    }

    /// An end as a journal spells it: one a node hears, or, as `Err`, the status and length of a reply too large to hand
    /// over, which only a module's journal holds.
    fn read_or_too_large(tag: u8, reader: &mut Reader<'_>) -> Result<Result<Self, (u16, u64)>, InputError> {
        let status = |reader: &mut Reader<'_>| {
            u16::try_from(reader.number()?).map_err(|_| InputError::Malformed {
                reading: "an egress call's status",
            })
        };
        Ok(Ok(match tag {
            b'a' => Self::Answered {
                status: status(reader)?,
                headers: Vec::new(),
                body: reader.bytes()?,
            },
            b'b' => Self::Answered {
                status: status(reader)?,
                headers: reader.many(|reader| Ok((reader.text()?, reader.text()?)))?,
                body: reader.bytes()?,
            },
            b'f' => Self::Failed {
                status: status(reader)?,
            },
            b'r' => Self::Refused,
            b'u' => Self::Unknown,
            // A reply too large to hand over, which no end a node hears has.
            b't' => return Ok(Err((status(reader)?, reader.number()?))),
            _ => {
                return Err(malformed("how an egress call was heard to end"));
            }
        }))
    }

    /// What the module is handed of this: an answer whole, its headers and body within what a journal holds of one reply
    /// (C-04), and one longer than that too large, by how long it was.
    pub fn as_the_module_reads_it(self) -> EgressReply {
        match self {
            Self::Answered { status, headers, body } => {
                let held = headers.iter().fold(body.len(), |held, (name, value)| {
                    held.saturating_add(name.len()).saturating_add(value.len())
                });
                let bytes = u64::try_from(held).unwrap_or(u64::MAX);
                if MODULE_REPLY_JOURNALED.within(Bytes(bytes)).is_ok() {
                    EgressReply::Answered { status, headers, body }
                } else {
                    EgressReply::TooLarge { status, bytes }
                }
            }
            Self::Failed { status } => EgressReply::Failed { status },
            Self::Refused => EgressReply::Refused,
            Self::Unknown => EgressReply::Unknown,
        }
    }
}

/// The kernel said a run is not to go on: it has ended, or it is not this holder's. The host drops its instance, and what
/// the run came to is what the journal says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunStopped;

/// Writes what a commit row holds of its egress calls.
/// The key a run's egress call at this place goes out under, as its idempotency key, at every node and on every replay: the
/// run's own stored key and the place, never worked out from anything else (S-MODULE-11, S-WORK-07). What a destination
/// is sent and what an observer of it reads name a call by this.
pub fn egress_call_key(run: &str, place: u32) -> Result<String, InputError> {
    Ok(effect_key_text(&effect_step_key(run, b'k', place)?))
}

pub(crate) fn put_egress_journal(journal: &[EgressEntry], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_count(journal.len(), out);
    for entry in journal {
        match entry {
            EgressEntry::Started {
                key,
                place,
                digest,
                epoch,
            } => {
                out.push(b's');
                put_text(key, out)?;
                temper_ir::encoding::write_u64(u64::from(*place), out);
                put_bytes(digest, out)?;
                temper_ir::encoding::write_u64(*epoch, out);
            }
            EgressEntry::Ended { key, place, reply } => {
                out.push(b'e');
                put_text(key, out)?;
                temper_ir::encoding::write_u64(u64::from(*place), out);
                reply.put(out)?;
            }
        }
    }
    Ok(())
}

/// An egress call's place, as a row or an ask holds it.
pub(crate) fn read_place(reader: &mut Reader<'_>) -> Result<u32, InputError> {
    u32::try_from(reader.number()?).map_err(|_| InputError::Malformed {
        reading: "an egress call's place",
    })
}

/// Reads the form [`put_egress_journal`] writes.
pub(crate) fn read_egress_journal(reader: &mut Reader<'_>) -> Result<Vec<EgressEntry>, InputError> {
    let journal = reader.many(|reader| {
        Ok(match reader.byte()? {
            b's' => EgressEntry::Started {
                key: reader.text()?,
                place: read_place(reader)?,
                digest: reader.bytes()?,
                epoch: reader.number()?,
            },
            b'e' => EgressEntry::Ended {
                key: reader.text()?,
                place: read_place(reader)?,
                reply: EgressReply::read(reader)?,
            },
            _ => {
                return Err(malformed("what a commit journals of an egress call"));
            }
        })
    })?;
    Ok(journal)
}

/// The answer to a run's egress call ask, [`crate::effects::EffectAsk::EgressCall`] or
/// [`crate::effects::EffectAsk::EgressEnded`], which only the recheck let go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EgressGoAhead {
    /// Hand the module this, as the run's journal holds it.
    Reply(EgressReply),
    /// The call's start is journaled: this node may send it, once, under this key, held to this deadline.
    Send { key: String, deadline: Milliseconds },
    /// The run is not to go on: it has ended, or it is not this holder's.
    Stop,
}

impl EgressGoAhead {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Reply(reply) => {
                out.push(b'r');
                reply.put(&mut out)?;
            }
            Self::Send { key, deadline } => {
                out.push(b's');
                put_text(key, &mut out)?;
                temper_ir::encoding::write_u64(deadline.0, &mut out);
            }
            Self::Stop => out.push(b'x'),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let go = match reader.byte()? {
            b'r' => Self::Reply(EgressReply::read(&mut reader)?),
            b's' => Self::Send {
                key: reader.text()?,
                deadline: Milliseconds(reader.number()?),
            },
            b'x' => Self::Stop,
            _ => {
                return Err(malformed("an egress call's go-ahead").into());
            }
        };
        reader.finished()?;
        Ok(go)
    }
}

const fn failed_tag(failed: FailedCall) -> u8 {
    match failed {
        FailedCall::Trapped => b't',
        FailedCall::OutOfInstructions => b'i',
        FailedCall::OverMemory => b'm',
        FailedCall::PastDeadline => b'd',
        FailedCall::AnswerDidNotDecode => b'a',
        FailedCall::CouldNotCall => b'c',
        FailedCall::PastMostCalls => b'p',
        FailedCall::RequestDiffered => b'x',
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
        b'p' => Ok(FailedCall::PastMostCalls),
        b'x' => Ok(FailedCall::RequestDiffered),
        _ => Err(malformed("how a module call failed")),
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
                            return Err(malformed("an input past its limit that is not"));
                        }
                    },
                    _ => {
                        return Err(malformed("why a module's input was refused"));
                    }
                };
                Self::Refused(InputRefused { module, input, why })
            }
            _ => {
                return Err(malformed("how a module call ended"));
            }
        })
    }
}

/// Writes what a commit row holds of its module calls.
pub(crate) fn put_modules(asked: &[AskedModule], journal: &[ModuleEntry], out: &mut Vec<u8>) -> Result<(), InputError> {
    put_list(asked, out, |one, out| {
        put_text(&one.key, out)?;
        put_text(one.record.as_str(), out)
    })?;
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
    let asked = reader.many(|reader| {
        Ok(AskedModule {
            key: reader.text()?,
            record: reader.id()?,
        })
    })?;
    let journal = reader.many(|reader| {
        Ok(ModuleEntry {
            key: reader.text()?,
            module: reader.name()?,
            ended: ModuleEnded::read(reader)?,
            instructions: Count(reader.number()?),
        })
    })?;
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
    pub(crate) paths: ModulePaths,
    pub(crate) principal: Principal,
    /// Whether the asking commit's cause may change an app itself, which the move its outcome makes carries.
    pub(crate) standing: CauseStanding,
    pub(crate) trace_context: Vec<u8>,
    /// The position of the commit that asks it.
    pub(crate) position: u64,
    /// The time of that commit, or of the outcome before it, from when its wake-up counts.
    pub(crate) moved_at: u64,
    /// For a calling module's run, each egress call its journal holds, by place.
    pub(crate) egress: Vec<EgressPlace>,
}

impl WaitingCall {
    /// When this call's actor wakes behind it if nothing else moves it on.
    pub(crate) fn wake_at(&self) -> u64 {
        self.moved_at.saturating_add(EFFECT_WAKE_AFTER.value().0)
    }
}

/// What a run's journal holds of one egress call: its request's digest, and its reply once it ended.
#[derive(Clone, Debug)]
pub(crate) struct EgressPlace {
    pub(crate) digest: Vec<u8>,
    pub(crate) reply: Option<EgressReply>,
}

/// The calls of a log with no outcome yet, in the order their commits ask them. Of each record, only the first
/// (when no earlier effect of that record waits ahead of it) is in flight, so a record's held run delays only its own.
#[derive(Clone, Debug, Default)]
pub(crate) struct CallsSoFar {
    waiting: Vec<WaitingCall>,
}

impl CallsSoFar {
    /// What a checkpoint holds of these (S-LOG-10): every call with no outcome yet, whole, with its run's egress calls,
    /// in log order, so a log folded from the checkpoint goes on with each as one folded from its first commit does.
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        put_list(&self.waiting, out, |one, out| {
            put_text(&one.asked.key, out)?;
            put_text(one.asked.record.as_str(), out)?;
            put_text(one.set.as_str(), out)?;
            let call = Planned::ModuleCall {
                module: one.module.clone(),
                input: one.input.clone(),
                paths: one.paths.clone(),
            };
            write_follow_on(&call, out)?;
            write(&one.principal, out)?;
            put_bytes(&one.trace_context, out)?;
            temper_ir::encoding::write_u64(one.position, out);
            temper_ir::encoding::write_u64(one.moved_at, out);
            put_list(&one.egress, out, |place, out| {
                put_bytes(&place.digest, out)?;
                put_option(place.reply.as_ref(), out, |reply, out| reply.put(out))
            })?;
            one.standing.put(out)
        })
    }

    /// Reads the form [`Self::put`] writes, or the one a checkpoint of the form before wrote, which ends each without
    /// its cause's standing: that cause reads as one that may not change apps.
    pub(crate) fn read(reader: &mut Reader<'_>, form: CheckpointForm) -> Result<Self, InputError> {
        let waiting = reader.many(|reader| {
            let asked = AskedModule {
                key: reader.text()?,
                record: reader.id()?,
            };
            let set = reader.name()?;
            let Planned::ModuleCall { module, input, paths } = read_follow_on(reader)? else {
                return Err(InputError::Malformed {
                    reading: "a checkpoint's waiting module call",
                });
            };
            // Each field is read in the order put writes it: a struct's fields are made in the order they are written.
            Ok(WaitingCall {
                asked,
                set,
                module,
                input,
                paths,
                principal: reader.read()?,
                trace_context: reader.bytes()?,
                position: reader.number()?,
                moved_at: reader.number()?,
                egress: reader.many(|reader| {
                    Ok(EgressPlace {
                        digest: reader.bytes()?,
                        reply: reader.optional(EgressReply::read)?,
                    })
                })?,
                standing: match form {
                    CheckpointForm::Ours => CauseStanding::read(reader)?,
                    CheckpointForm::Before => CauseStanding::MayNot,
                },
            })
        })?;
        Ok(Self { waiting })
    }
}

impl CallsSoFar {
    /// Some call waits.
    pub(crate) fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Each record's first waiting call, in log order.
    pub(crate) fn firsts(&self) -> impl Iterator<Item = &WaitingCall> {
        self.waiting.iter().enumerate().filter_map(|(place, call)| {
            let before = self.waiting.get(..place).unwrap_or_default();
            let ahead = before.iter().any(|one| one.asked.record == call.asked.record);
            (!ahead).then_some(call)
        })
    }

    /// The first waiting call of this record, if any.
    pub(crate) fn first_of_mut(&mut self, record: &OpaqueId) -> Option<&mut WaitingCall> {
        self.waiting.iter_mut().find(|one| one.asked.record == *record)
    }

    /// Folds in what one commit, at this time, asks and journals, and returns each record whose call ended.
    pub(crate) fn fold(&mut self, commit: &CommitRecord, time: u64) -> Vec<OpaqueId> {
        // A move writes its own record first, so what asks a call wrote one.
        if let Some(own) = commit.written.first() {
            let asker = (
                &commit.principal,
                commit.standing,
                commit.trace_context.as_slice(),
                &own.record,
            );
            self.asked_now(
                &commit.asked_modules,
                &commit.follow_ons,
                asker,
                (commit.position, time),
            );
        }
        let ended = self.journal(&commit.module_journal);
        self.egress_calls(&commit.egress_journal, time);
        ended
    }

    /// Folds in what a commit at this time journals of a run's egress calls. A start goes at the next place and an end at a
    /// place with a start and no end, so the journal of a run reads one way whatever order its asks came in.
    pub(crate) fn egress_calls(&mut self, entries: &[EgressEntry], time: u64) {
        for entry in entries {
            let key = match entry {
                EgressEntry::Started { key, .. } | EgressEntry::Ended { key, .. } => key,
            };
            let Some(run) = self.waiting.iter_mut().find(|one| one.asked.key == *key) else {
                continue;
            };
            match entry {
                EgressEntry::Started { place, digest, .. } => {
                    if usize::try_from(*place).is_ok_and(|place| place == run.egress.len()) {
                        run.egress.push(EgressPlace {
                            digest: digest.clone(),
                            reply: None,
                        });
                    }
                }
                EgressEntry::Ended { place, reply, .. } => {
                    let at = usize::try_from(*place).ok().and_then(|place| run.egress.get_mut(place));
                    if let Some(at) = at.filter(|at| at.reply.is_none()) {
                        at.reply = Some(reply.clone());
                    }
                }
            }
            run.moved_at = time;
        }
    }

    /// Folds in these entries of a commit. Each ends its call and returns its record so its next work starts its wait.
    pub(crate) fn journal(&mut self, entries: &[ModuleEntry]) -> Vec<OpaqueId> {
        let mut ended = Vec::new();
        for entry in entries {
            if let Some(place) = self.waiting.iter().position(|one| one.asked.key == entry.key) {
                ended.push(self.waiting.remove(place).asked.record);
            }
        }
        ended
    }

    /// Folds in the calls a move at this position and time asks, each the module call at its turn among the follow-ons.
    pub(crate) fn asked_now(
        &mut self,
        asked: &[AskedModule],
        follow_ons: &[Planned<Value>],
        (principal, standing, trace_context, set): (&Principal, CauseStanding, &[u8], &Name),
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
                standing,
                trace_context: trace_context.to_vec(),
                position,
                moved_at: time,
                egress: Vec::new(),
            });
        }
    }
}

/// What this answer says of this move's input: a record gives each key its schema takes from a caller by name, and any
/// other answer is the one key it takes. What it does not say the move refuses, by name, as a request's would be.
pub fn answer_as_input(action: Option<&Action>, answer: &Value) -> Vec<(String, Value)> {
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
    /// A field of a record, as the one read authorizer answered the read of it (S-READ-01). Only this field is taken, however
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
            | Type::Bytes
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
            | Type::Bytes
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
