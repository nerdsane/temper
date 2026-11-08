//! What a caller hears (S-COMMIT-02): one closed typed outcome for a write and one for a read, which never
//! claim more than the kernel knows, each naming the actor and the log position it reflects.
//!
//! A call to an actor ends in one of the ways [`CallEnded`] names, which holds no text from whatever ended
//! it, and [`write_outcome`] and [`read_outcome`] are the one reading of those. A failure's answer holds its
//! [`FailureCode`] and that code's fixed sentence, so no call site can leak a backend's words.
//!
//! Not built yet: both functions answer every call as failed, and the machine reads no [`ReadRequest`].

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::{Name, OpaqueId, Value};

use crate::MachineError;
use crate::commit::RefusedFor;
use crate::log::{Reader, put_text, read_value, write_value};

/// What failed, and all an answer says of it. What else is known of it goes only to telemetry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureCode {
    Store,
    Runtime,
    PolicyEngine,
    Module,
}

impl FailureCode {
    /// The one sentence an answer gives for this code.
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::Store => "the store could not answer",
            Self::Runtime => "the runtime could not answer",
            Self::PolicyEngine => "the policy engine could not answer",
            Self::Module => "a module could not answer",
        }
    }
}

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

/// What the caller of a write to this actor hears. Not built yet: every call reads as failed.
pub fn write_outcome(actor: &str, _ended: CallEnded<'_>) -> WriteOutcome {
    WriteOutcome::Failed {
        code: FailureCode::Runtime,
        reflects: Reflects {
            actor: actor.to_string(),
            position: None,
        },
    }
}

/// What the caller of a read of this actor hears. Not built yet: every call reads as failed.
pub fn read_outcome(actor: &str, _ended: CallEnded<'_>) -> ReadOutcome {
    ReadOutcome::Failed {
        code: FailureCode::Runtime,
        reflects: Reflects {
            actor: actor.to_string(),
            position: None,
        },
    }
}

/// What a caller asks of an actor to read one of its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub record: Name,
    pub id: OpaqueId,
    /// Who it reads as, from the credential the door verified.
    pub principal: Principal,
}

/// What a [`ReadRequest`]'s form starts with.
const READ_REQUEST: &[u8] = b"r";

impl ReadRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = READ_REQUEST.to_vec();
        put_text(self.record.as_str(), &mut out);
        put_text(self.id.as_str(), &mut out);
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let Some(form) = bytes.strip_prefix(READ_REQUEST) else {
            return Err(malformed("a read request's kind"));
        };
        let mut reader = Reader::over(form);
        let record = reader.name()?;
        let id = reader.id()?;
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(malformed("a read request's principal"));
        };
        reader.finished()?;
        Ok(Self { record, id, principal })
    }
}
