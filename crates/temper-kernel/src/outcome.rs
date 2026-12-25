//! What a caller hears (S-COMMIT-02): one closed typed outcome for a write and one for a read, which never
//! claim more than the kernel knows, each naming the actor and the log position it reflects.
//!
//! A call to an actor ends in one of the ways [`CallEnded`] names, which holds no text from whatever ended
//! it, and [`write_outcome`] and [`read_outcome`] are the one reading of those. A failure's answer holds its
//! [`FailureCode`] and that code's fixed sentence, so no call site can leak a backend's words.
//!
//! A reply reaches [`CallEnded::Replied`] only past the runtime's recheck, so everything its handler read and
//! wrote is on the bucket and the holder still owned the actor after that (S-LOG-02). What the runtime blocks
//! reaches here as [`CallEnded::MayHaveRun`], and a write told that hears unknown, never failed, since a later
//! restore may still hold it.

use crate::asks::Asks;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::{Name, OpaqueId, Value};

use crate::MachineError;
use crate::commit::{MoveReply, RefusedFor};
use crate::log::{Reader, put_position, read_position, read_value, write, write_value};
use crate::read::{AuthorizedRead, Minted};
use crate::refusal::{TypedRefusal, put_told, read_told};
/*@ use crate::commit::says_how_far; @*/

/*@ data { @*/

/// What failed, and all an answer says of it. What else is known of it goes only to telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCode {
    Store,
    Runtime,
    PolicyEngine,
    Module,
    /// The policy decided, and this caller may read nothing of this record (S-READ-01).
    ReadRefused,
}

/*@ } @*/

impl FailureCode {
    /// What an answer calls this code.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Store => "store",
            Self::Runtime => "runtime",
            Self::PolicyEngine => "policy_engine",
            Self::Module => "module",
            Self::ReadRefused => "read_refused",
        }
    }

    /// The one sentence an answer gives for this code.
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::Store => "the store could not answer",
            Self::Runtime => "the runtime could not answer",
            Self::PolicyEngine => "the policy engine could not answer",
            Self::Module => "a module could not answer",
            Self::ReadRefused => "this caller may not read this record",
        }
    }
}

/*@ data { @*/

/// A committed move's receipt: the actor and the position of its log the move filled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub actor: String,
    pub position: u64,
}

/// What an answer reflects: an actor, and the last position of its log the answer saw, if it saw one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reflects {
    pub actor: String,
    pub position: Option<u64>,
}

/// What a caller hears of a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The log confirmed it.
    Committed { receipt: Receipt },
    /// Nothing of the move committed, and this is why.
    Refused { reason: RefusedFor, reflects: Reflects },
    /// Nothing of the move committed.
    Failed { code: FailureCode, reflects: Reflects },
    /// The kernel cannot tell yet, and a later restore may still hold it.
    Unknown { reflects: Reflects },
}

/// What a caller hears of a read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    Found {
        fields: BTreeMap<Name, Value>,
        reflects: Reflects,
    },
    /// The log says there is no such record, which no error ever does.
    Absent {
        reflects: Reflects,
    },
    Failed {
        code: FailureCode,
        reflects: Reflects,
    },
}

/// How a call to an actor ended, in the terms the kernel reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallEnded<'a> {
    /// The handler's reply passed the ownership check and came back.
    Replied(&'a [u8]),
    /// The handler failed, and the actor is as it was.
    HandlerFailed,
    /// No handler ran.
    NeverRan,
    /// The runtime blocked the reply or lost sight of it, so a handler may have run.
    MayHaveRun,
}

impl<'a> CallEnded<'a> {
    /// What its handler replied, if it did.
    #[must_use]
    pub const fn reply(self) -> Option<&'a [u8]> {
        match self {
            Self::Replied(reply) => Some(reply),
            Self::HandlerFailed | Self::NeverRan | Self::MayHaveRun => None,
        }
    }
}

impl<'a> From<Option<&'a [u8]>> for CallEnded<'a> {
    /// A reply, or for one who heard none and knows no more of it, what may have run.
    fn from(reply: Option<&'a [u8]>) -> Self {
        // Verus takes no constructor as a function value, so the two cases are said apart.
        match reply {
            Some(bytes) => Self::Replied(bytes),
            None => Self::MayHaveRun,
        }
    }
}

/*@
impl<'a> vstd::std_specs::convert::FromSpecImpl<Option<&'a [u8]>> for CallEnded<'a> {
    open spec fn obeys_from_spec() -> bool { true }
    open spec fn from_spec(reply: Option<&'a [u8]>) -> CallEnded<'a> {
        match reply {
            Some(bytes) => CallEnded::Replied(bytes),
            None => CallEnded::MayHaveRun,
        }
    }
}
@*/

/*@ } @*/

/// What the caller of a write to this actor hears, the write asking what `asks` says. Committed comes only from a reply
/// that says so, refused and failed only when nothing of the move committed, and whatever else a handler may have done is
/// unknown. A write under its caller's key whose call never ran is unknown: this call committed nothing, but an earlier
/// try under its key may have, and only a repeat under that key settles which (S-COMMIT-02, S-COMMIT-03; DST findings
/// 185). One under no key that never ran is failed, as nothing else is its move.
pub fn write_outcome(actor: &str, asks: Asks, ended: CallEnded<'_>) -> WriteOutcome {
    let heard = match ended {
        CallEnded::Replied(reply) => Some(MoveReply::reflecting(reply)),
        CallEnded::HandlerFailed | CallEnded::NeverRan | CallEnded::MayHaveRun => None,
    };
    outcome_of_write(actor, asks == Asks::UnderItsKey, ended, heard)
}

/*@ verus! { @*/

/*@
/// What a write's caller may hear of how its call ended (S-COMMIT-02): what it read of the reply, if it had one. A caller
/// the policy stopped, or that it could not decide for, hears nothing of how far the log has come (decision 99), though
/// the reply keeps that for what checks a node. A write under its caller's key whose call never ran, or that stopped
/// before its key was looked up, is unknown, since an earlier try under its key may have committed (DST findings 185).
pub open spec fn write_is_told<E>(
    actor: Seq<char>,
    keyed: bool,
    ended: CallEnded<'_>,
    heard: Option<Result<(MoveReply, Option<u64>), E>>,
    told: WriteOutcome,
) -> bool {
    match (ended, heard) {
        (CallEnded::Replied(_), Some(Ok((reply, position)))) => match reply {
            MoveReply::Applied { position: filled } | MoveReply::Replayed { position: filled } =>
                told matches WriteOutcome::Committed { receipt } && receipt.actor@ == actor && receipt.position == filled,
            MoveReply::Refused { reason: RefusedFor::EngineError { .. } } =>
                told matches WriteOutcome::Failed { code, reflects } && code == FailureCode::PolicyEngine
                    && reflects.actor@ == actor && reflects.position is None,
            MoveReply::Refused { reason } =>
                told matches WriteOutcome::Refused { reason: said, reflects } && said == reason
                    && reflects.actor@ == actor && reflects.position == if says_how_far(reason) { position } else { None },
            MoveReply::BeforeItsKey { .. } => if keyed {
                told matches WriteOutcome::Unknown { reflects } && reflects.actor@ == actor && reflects.position is None
            } else {
                told matches WriteOutcome::Failed { code, reflects } && code == FailureCode::Store
                    && reflects.actor@ == actor && reflects.position is None
            },
        },
        // A handler ran, and what it did can't be read from this.
        (CallEnded::Replied(_), _) => told matches WriteOutcome::Unknown { reflects } && reflects.actor@ == actor && reflects.position is None,
        (CallEnded::HandlerFailed, _) => if keyed {
            told matches WriteOutcome::Unknown { reflects } && reflects.actor@ == actor && reflects.position is None
        } else {
            told matches WriteOutcome::Failed { code, reflects } && code == FailureCode::Store
                && reflects.actor@ == actor && reflects.position is None
        },
        (CallEnded::NeverRan, _) => if keyed {
            told matches WriteOutcome::Unknown { reflects } && reflects.actor@ == actor && reflects.position is None
        } else {
            told matches WriteOutcome::Failed { code, reflects } && code == FailureCode::Runtime
                && reflects.actor@ == actor && reflects.position is None
        },
        (CallEnded::MayHaveRun, _) => told matches WriteOutcome::Unknown { reflects } && reflects.actor@ == actor && reflects.position is None,
    }
}
@*/

pub(crate) fn reflecting(actor: &str, position: Option<u64>) -> Reflects /*@ named made @*/
/*@ ensures made.actor@ == actor@, made.position == position, @*/
{
    Reflects {
        actor: actor.to_string(),
        position,
    }
}

/// What the caller of a write hears, from whether it is under its caller's key, how its call ended and what a reply, if
/// there was one, reads as.
fn outcome_of_write<E>(
    actor: &str,
    keyed: bool,
    ended: CallEnded<'_>,
    heard: Option<Result<(MoveReply, Option<u64>), E>>,
) -> WriteOutcome /*@ named told @*/
/*@ ensures write_is_told(actor@, keyed, ended, heard, told), @*/
{
    match ended {
        CallEnded::Replied(_) => match heard {
            Some(Ok((MoveReply::Applied { position } | MoveReply::Replayed { position }, _))) => {
                WriteOutcome::Committed {
                    receipt: Receipt {
                        actor: actor.to_string(),
                        position,
                    },
                }
            }
            // The policy could not decide, which says nothing of the move and is no refusal (S-AUTH-11).
            Some(Ok((
                MoveReply::Refused {
                    reason: RefusedFor::EngineError { .. },
                },
                _,
            ))) => WriteOutcome::Failed {
                code: FailureCode::PolicyEngine,
                reflects: reflecting(actor, None),
            },
            Some(Ok((MoveReply::Refused { reason }, position))) => {
                let position = if reason.says_how_far_its_log_is() {
                    position
                } else {
                    None
                };
                WriteOutcome::Refused {
                    reason,
                    reflects: reflecting(actor, position),
                }
            }
            // It stopped before its key was looked up, so it says nothing of an earlier try under that key, which may
            // have committed. Under no key, nothing else is its move (DST findings 185).
            Some(Ok((MoveReply::BeforeItsKey { .. }, _))) if keyed => WriteOutcome::Unknown {
                reflects: reflecting(actor, None),
            },
            Some(Ok((MoveReply::BeforeItsKey { .. }, _))) => WriteOutcome::Failed {
                code: FailureCode::Store,
                reflects: reflecting(actor, None),
            },
            // A handler ran, and what it did can't be read from this.
            Some(Err(_)) | None => WriteOutcome::Unknown {
                reflects: reflecting(actor, None),
            },
        },
        // This call's handler failed on the store and left the actor as it was, but a try before it under the same key
        // may have committed (DST-FINDINGS 291, as 185 for one that never ran).
        CallEnded::HandlerFailed if keyed => WriteOutcome::Unknown {
            reflects: reflecting(actor, None),
        },
        CallEnded::HandlerFailed => WriteOutcome::Failed {
            code: FailureCode::Store,
            reflects: reflecting(actor, None),
        },
        // This call committed nothing, but a try before it under the same key may have (DST findings 185).
        CallEnded::NeverRan if keyed => WriteOutcome::Unknown {
            reflects: reflecting(actor, None),
        },
        CallEnded::NeverRan => WriteOutcome::Failed {
            code: FailureCode::Runtime,
            reflects: reflecting(actor, None),
        },
        CallEnded::MayHaveRun => WriteOutcome::Unknown {
            reflects: reflecting(actor, None),
        },
    }
}

/*@
/// What a read's caller may hear of how its call ended (S-COMMIT-02): what it read of the reply, if it had one. Found
/// and absent come only from a reply that says so, with the fields and the position it names, and a read changes
/// nothing, so anything else is failed, and a refused read names no position, since how far a record's log has come is
/// something of that record.
pub(crate) open spec fn read_is_told<R, E>(
    actor: Seq<char>,
    ended: CallEnded<'_>,
    heard: Option<Result<HeardRead<R>, E>>,
    told: ReadOutcome,
) -> bool {
    match (ended, heard) {
        (CallEnded::Replied(_), Some(Ok(HeardRead::Found { fields, position, .. }))) =>
            told matches ReadOutcome::Found { fields: said, reflects } && said == fields && reflects.actor@ == actor
                && reflects.position == Some(position),
        (CallEnded::Replied(_), Some(Ok(HeardRead::Absent { position, .. }))) =>
            told matches ReadOutcome::Absent { reflects } && reflects.actor@ == actor && reflects.position == position,
        _ => told matches ReadOutcome::Failed { code, reflects } && reflects.actor@ == actor && reflects.position is None
            && code == match (ended, heard) {
                (CallEnded::Replied(_), Some(Ok(HeardRead::Refused { .. }))) => FailureCode::ReadRefused,
                (CallEnded::Replied(_), Some(Ok(HeardRead::Undecided))) => FailureCode::PolicyEngine,
                (CallEnded::HandlerFailed, _) => FailureCode::Store,
                _ => FailureCode::Runtime,
            },
    }
}
@*/

/// What the caller of a read hears, from how its call ended and what a reply, if there was one, reads as.
fn outcome_of_read<R, E>(actor: &str, ended: CallEnded<'_>, heard: Option<Result<HeardRead<R>, E>>) -> ReadOutcome /*@ named told @*/
/*@ ensures read_is_told(actor@, ended, heard, told), @*/
{
    let code = match ended {
        CallEnded::Replied(_) => match heard {
            Some(Ok(HeardRead::Found { fields, position, .. })) => {
                return ReadOutcome::Found {
                    fields,
                    reflects: reflecting(actor, Some(position)),
                };
            }
            Some(Ok(HeardRead::Absent { position, .. })) => {
                return ReadOutcome::Absent {
                    reflects: reflecting(actor, position),
                };
            }
            Some(Ok(HeardRead::Refused { .. })) => FailureCode::ReadRefused,
            Some(Ok(HeardRead::Undecided)) => FailureCode::PolicyEngine,
            Some(Err(_)) | None => FailureCode::Runtime,
        },
        CallEnded::HandlerFailed => FailureCode::Store,
        CallEnded::NeverRan | CallEnded::MayHaveRun => FailureCode::Runtime,
    };
    ReadOutcome::Failed {
        code,
        reflects: reflecting(actor, None),
    }
}

/*@ } @*/

/// What the caller of a read of this actor hears. A read changes nothing, so anything but a reply that says
/// found or absent is failed, and absent is never said for any of those. A refused read names no position, since how
/// far a record's log has come is something of that record.
pub fn read_outcome(actor: &str, ended: CallEnded<'_>) -> ReadOutcome {
    let heard = match ended {
        CallEnded::Replied(reply) => Some(HeardRead::from_bytes(reply)),
        CallEnded::HandlerFailed | CallEnded::NeverRan | CallEnded::MayHaveRun => None,
    };
    outcome_of_read(actor, ended, heard)
}

/// What a refused caller reads of this call (S-POLICY-06), if a move or a read was refused. A policy that could not
/// decide refused nothing (S-AUTH-11), and neither did a call that did not end in a reply.
pub fn heard_refusal(ended: CallEnded<'_>) -> Option<TypedRefusal> {
    let CallEnded::Replied(reply) = ended else {
        return None;
    };
    match HeardRead::from_bytes(reply) {
        Ok(HeardRead::Refused { told }) => told,
        _ => MoveReply::told_in(reply).ok().flatten(),
    }
}

/// The chain head a receipt or a read names, at the position it reflects, if it names one (S-LOG-07). A refusal and a
/// refused read name none, and neither does a log that holds nothing yet.
pub fn chain_head_named(ended: CallEnded<'_>) -> Option<Vec<u8>> {
    let CallEnded::Replied(reply) = ended else {
        return None;
    };
    if let Ok(head) = MoveReply::head_named(reply) {
        return head;
    }
    match HeardRead::from_bytes(reply) {
        Ok(HeardRead::Found { chain_head, .. } | HeardRead::Absent { chain_head, .. }) => chain_head,
        Ok(HeardRead::Refused { .. } | HeardRead::Undecided) | Err(_) => None,
    }
}

/// The hash of the bundle a found read ran under, if its reply names one: the bundle whose declared starts gave each
/// field its record never held (S-EVOLVE-02). Nothing else names one.
pub fn bundle_named(ended: CallEnded<'_>) -> Option<String> {
    let CallEnded::Replied(reply) = ended else {
        return None;
    };
    match HeardRead::from_bytes(reply) {
        Ok(HeardRead::Found { bundle, .. }) => bundle,
        Ok(HeardRead::Absent { .. } | HeardRead::Refused { .. } | HeardRead::Undecided) | Err(_) => None,
    }
}

/// What a machine replies to a read, on the log as it stood in that handler. Record data is in it only as what the
/// read authorizer minted.
#[derive(Debug)]
pub(crate) enum ReadReply {
    Found(AuthorizedRead),
    /// The log holds no such record, and this is its last position, if it holds any.
    Absent {
        position: Option<u64>,
    },
    Refused,
    /// Why goes only to telemetry.
    Undecided,
}

impl ReadReply {
    pub(crate) fn of(minted: Minted) -> Self {
        match minted {
            Minted::Read(read) => Self::Found(read),
            Minted::Refused => Self::Refused,
            Minted::Undecided { .. } => Self::Undecided,
        }
    }

    /// Its form, with what a refused caller reads, if it was refused.
    pub(crate) fn to_bytes(&self, told: Option<&TypedRefusal>) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Found(read) => {
                out.push(b'f');
                write_u64(read.position(), &mut out);
                write_value(&Value::Record(read.fields().clone().into()), &mut out)?;
            }
            Self::Absent { position } => {
                out.push(b'n');
                put_position(*position, &mut out);
            }
            Self::Refused => {
                out.push(b'x');
                put_told(told, &mut out)?;
            }
            Self::Undecided => out.push(b'u'),
        }
        Ok(out)
    }

    /// Does this reply say how far its log has come? A refused read names no position, so it names no chain head either.
    pub(crate) const fn says_where_it_reads(&self) -> bool {
        matches!(self, Self::Found(_) | Self::Absent { .. })
    }
}

/*@ data { @*/

/// A read's reply as its caller's side hears it, with what a refused caller reads, which is an
/// `Option<TypedRefusal>`.
pub(crate) enum HeardRead<R> {
    Found {
        fields: BTreeMap<Name, Value>,
        position: u64,
        chain_head: Option<Vec<u8>>,
        /// The hash of the bundle the read ran under, after the chain head: what gave each field its record never held
        /// its start (S-EVOLVE-02). A reply from before it was named has none.
        bundle: Option<String>,
    },
    Absent {
        position: Option<u64>,
        chain_head: Option<Vec<u8>>,
    },
    Refused {
        told: R,
    },
    Undecided,
}

/*@ } @*/

/// The chain head that ends a reply saying how far a log has come, if the reply has one and the log holds anything.
fn head_at_end(reader: &mut Reader<'_>) -> Result<Option<Vec<u8>>, MachineError> {
    if reader.finished().is_ok() {
        return Ok(None);
    }
    let head = reader.bytes()?;
    Ok((!head.is_empty()).then_some(head))
}

impl HeardRead<Option<TypedRefusal>> {
    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'f' => {
                let position = reader.number()?;
                let Value::Record(fields) = read_value(&mut reader)? else {
                    return Err(malformed("a found record's fields"));
                };
                let chain_head = head_at_end(&mut reader)?;
                let bundle = match reader.finished() {
                    Ok(()) => None,
                    Err(_) => Some(reader.text()?),
                };
                Self::Found {
                    fields: fields.into_entries().into_iter().collect(),
                    position,
                    chain_head,
                    bundle,
                }
            }
            b'n' => Self::Absent {
                position: read_position(&mut reader)?,
                chain_head: head_at_end(&mut reader)?,
            },
            b'x' => Self::Refused {
                told: read_told(&mut reader)?,
            },
            b'u' => Self::Undecided,
            _ => return Err(malformed("a read's reply")),
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// What a caller asks of an actor to read one of its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub record: Name,
    pub id: OpaqueId,
    /// Who it reads as, from the credential the authenticator verified.
    pub principal: Principal,
    /// The position of its app's control log its front read the pointer at, as a write's (`AskedMove::under`): a
    /// node that serves an earlier deploy is told to read the pointer and answers none, so no read is answered under a
    /// version before the one its reply names (S-READ-02, S-EVOLVE-02). Zero for none.
    pub under: u64,
}

impl ReadRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'r'];
        write(&self.record, &mut out)?;
        write(&self.id, &mut out)?;
        write(&self.principal, &mut out)?;
        write_u64(self.under, &mut out);
        Ok(out)
    }

    /// Its form gained `under` on 3 December 2026, with no reader for the form before it: it is asked, never journaled,
    /// stored or put in a delivery, as `AskedMove`'s is.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let b'r' = reader.byte()? else {
            return Err(malformed("a read request's kind"));
        };
        let record = reader.name()?;
        let id = reader.id()?;
        let principal = reader.read()?;
        let under = reader.number()?;
        reader.finished()?;
        Ok(Self {
            record,
            id,
            principal,
            under,
        })
    }
}
