//! Unique keys (S-COMMIT-04): the kernel-run registry actor that keeps each value of a declared unique key to one
//! record, and the node-local task that runs a move that needs claims.
//!
//! A handler never waits for a claim's answer. A task asks the actor, which refuses or names the claims the move
//! needs with its epoch and position, writing nothing ([`RefusedFor::NeedsClaims`]). It asks each holder actor
//! ([`ClaimRequest`], [`ClaimAnswer`]), and it asks the actor to commit with the grants ([`GrantedMove`]). That
//! reply answers the caller, and if the position moved, the step runs again as a new attempt. [`ClaimedMove`] is
//! that task as a pure step: a shell moves its bytes, and nothing here touches a node.
//!
//! Not yet built: every body here that says so. The machine commits a move that gives a value as any other, so
//! these signatures are what `scenarios/kernel/unique-key-claims/` runs against until the builder fills them in.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::{Name, OpaqueId};

use crate::commit::{ClaimId, CommitRecord, MoveReply, MoveRequest, RefusedFor, Slot};
use crate::log::{Reader, put_bytes, put_count, put_text};
use crate::{MachineError, Txn};

/// The bare name of the registry actor its app, record type and key name. The app is what the name sits under, and
/// no value is in it, since a value may be personal.
pub fn registry_actor(record: &Name, key: &Name) -> String {
    alloc::format!("registry-{}-{}", record.as_str(), key.as_str())
}

/// What a claim's id is a digest of.
#[derive(Clone, Copy, Debug)]
pub struct ClaimParts<'a> {
    pub claiming: &'a str,
    pub key: &'a str,
    pub holder: &'a str,
    pub slot: &'a Slot,
    pub epoch: u64,
    pub position: u64,
}

/// A claim's id. Not yet built.
pub fn claim_id(_parts: ClaimParts<'_>) -> ClaimId {
    ClaimId(String::new())
}

/// The id of a record a first move makes: the id the request gives, or else a digest of its principal and
/// idempotency key, so a repeat reaches the same actor. A child's includes its parent's, `<parent>.<own>`. Not yet
/// built.
pub fn created_id(
    _parent: Option<&OpaqueId>,
    _given: Option<&OpaqueId>,
    _principal: &Principal,
    _key: &str,
) -> OpaqueId {
    OpaqueId::new(String::new())
}

/// The actor a record's id names: the root's id, taken from the right by as many parts as the type's declared
/// parents say, so a root's id may hold dots and an own part may not. Not yet built.
pub fn actor_of_record(_app: &App, _record: &Name, id: &OpaqueId) -> OpaqueId {
    id.clone()
}

/// What a claiming task asks a holder actor. Its attempt's number comes back on a taken answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRequest {
    pub claim: ClaimId,
    /// The bare name of the claiming actor.
    pub claiming: String,
    pub slot: Slot,
    pub attempt: u64,
}

impl ClaimRequest {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = alloc::vec![b'h'];
        put_text(&self.claim.0, &mut out);
        put_text(&self.claiming, &mut out);
        put_bytes(&self.slot.0, &mut out);
        self.attempt.encode(&mut out);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'h' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a claim's kind",
            }
            .into());
        };
        let asked = Self {
            claim: ClaimId(reader.text()?),
            claiming: reader.text()?,
            slot: Slot(reader.bytes()?),
            attempt: reader.number()?,
        };
        reader.finished()?;
        Ok(asked)
    }
}

/// What a holder actor answers a claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimAnswer {
    /// The slot's claim is this one.
    Granted,
    /// Another holds the slot, as of when this was sent, which only the attempt that asked may take.
    Taken { by: String, attempt: u64 },
    /// This claim held the slot, and it has been released.
    Released,
    /// The asking actor's own earlier claim holds the slot, and that claim has to settle first.
    Wait,
}

impl ClaimAnswer {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Granted => out.push(b'g'),
            Self::Released => out.push(b'r'),
            Self::Wait => out.push(b'w'),
            Self::Taken { by, attempt } => {
                out.push(b't');
                put_text(by, &mut out);
                attempt.encode(&mut out);
            }
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let answer = match reader.byte()? {
            b'g' => Self::Granted,
            b'r' => Self::Released,
            b'w' => Self::Wait,
            b't' => Self::Taken {
                by: reader.text()?,
                attempt: reader.number()?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a claim's answer",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(answer)
    }
}

/// What a task asks the actor once it holds its grants: this move, which commits only while holding them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantedMove {
    pub request: MoveRequest,
    pub grants: Vec<ClaimId>,
}

impl GrantedMove {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'g'];
        put_bytes(&self.request.to_bytes()?, &mut out);
        put_count(self.grants.len(), &mut out);
        for grant in &self.grants {
            put_text(&grant.0, &mut out);
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'g' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a granted move's kind",
            }
            .into());
        };
        let request = MoveRequest::from_bytes(&reader.bytes()?)?;
        let mut grants = Vec::new();
        for _ in 0..reader.number()? {
            grants.push(ClaimId(reader.text()?));
        }
        reader.finished()?;
        Ok(Self { request, grants })
    }
}

/// A holder actor decides a claim on a slot. Not yet built: it holds nothing, and says so.
pub fn decide_claim(_asked: &ClaimRequest, _txn: &mut impl Txn) -> Result<ClaimAnswer, MachineError> {
    Ok(ClaimAnswer::Released)
}

/// The actor commits a move while holding its grants. Not yet built: it refuses every one.
pub fn commit_with_grants(_asked: &GrantedMove, _txn: &mut impl Txn) -> Result<MoveReply, MachineError> {
    Ok(MoveReply::Refused {
        reason: RefusedFor::CouldNotRun {
            why: String::from("no move takes a grant yet"),
        },
    })
}

/// What one commit says of claims. All of it rides in the one commit record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimFact {
    /// In a holder actor's log: this claim now holds this slot, for this actor's bare name.
    Claimed {
        claim: ClaimId,
        claiming: String,
        slot: Slot,
    },
    /// In a holder actor's log: a record carries this claim, so the slot stays held by it.
    Bound { claim: ClaimId },
    /// In a holder actor's log: this claim's move can no longer commit, so the slot is free.
    Released { claim: ClaimId },
    /// In a holder actor's log: the record of this actor gave this slot up, by the message its move carried.
    GivenUp { slot: Slot, by: String },
    /// In a claiming actor's log: a record this commit wrote carries this claim.
    Carried { claim: ClaimId },
    /// In a claiming actor's log: no record may carry this claim from here on.
    Abandoned { claim: ClaimId },
}

/// What this commit says of claims. Not yet built: no commit holds any.
pub fn claims_in(_commit: &CommitRecord) -> Vec<ClaimFact> {
    Vec::new()
}

/// What a claiming task does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskStep {
    /// Ask this actor this, once this long has passed, and tell the task what came back.
    Ask {
        actor: String,
        body: Vec<u8>,
        after_ms: u64,
    },
    /// The move ended, and this answers the caller.
    Answer(MoveReply),
    /// The task can't tell how the move ended, so its caller hears unknown, and a retry is a new task.
    NoAnswer,
}

/// The node-local task of one move that may need claims, as a pure step. A shell moves its bytes, so it dies with
/// its node, and the claim it held is settled by its claiming actor.
#[derive(Clone, Debug)]
pub struct ClaimedMove {
    actor: String,
    request: MoveRequest,
    attempt: u64,
}

impl ClaimedMove {
    /// A task of this move on this actor, whose first attempt has this number, as its node counts them, and what
    /// it does first.
    pub fn start(actor: &str, request: MoveRequest, attempt: u64) -> Result<(Self, TaskStep), MachineError> {
        let first = TaskStep::Ask {
            actor: String::from(actor),
            body: request.to_bytes()?,
            after_ms: 0,
        };
        let task = Self {
            actor: String::from(actor),
            request,
            attempt,
        };
        Ok((task, first))
    }

    /// The reply to what it last asked, or to what an earlier attempt asked, which a shell can't tell from it. Not
    /// yet built: a reply ends the task, as it would for a move that needs no claim.
    pub fn heard(&mut self, reply: &[u8]) -> Result<TaskStep, MachineError> {
        let _ = (&self.actor, &self.request, self.attempt);
        Ok(TaskStep::Answer(MoveReply::from_bytes(reply)?))
    }

    /// What it last asked was not answered, and may have run. Not yet built.
    pub const fn not_heard(&mut self) -> TaskStep {
        TaskStep::NoAnswer
    }
}
