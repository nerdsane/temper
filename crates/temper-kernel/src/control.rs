//! An app's control actor (S-VERIFY-02, S-EVOLVE-03): the one actor that commits a proposal, its admission's
//! end and a deploy, and whose log says what the app's one pointer names at each of its positions.
//!
//! A proposal is a move of this actor, and is answered as soon as it is journaled. Admission runs as outside
//! work, and [`ControlRequest::EndAdmission`] is how its answer, the text of the verdict record it wrote, comes
//! back to be journaled. A deploy is one more move that moves the pointer, committed only from the parent its
//! bundle was admitted against, and on one node it is answered after a pointer swap and a drain of the moves
//! already sent, so its commit and its answer are two things: [`ControlReply::Committed`] says the move is in the
//! log, and [`ControlRequest::AnswerOf`] asks whether the barrier has answered it.
//!
//! Not built yet: [`run`] refuses every request and [`pointer_moves`] finds nothing, and no move reads a pointer.
//! The scenarios under `scenarios/kernel/deploy-one-node/` say what they must do.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;

use crate::commit::CommitRecord;
use crate::log::{Reader, put_text, read_value, write_value};
use crate::{MachineError, Txn};

/// What an app's control actor is called, under the app's prefix.
pub const CONTROL_ACTOR: &str = "control";

/// The first byte of every [`ControlRequest`], which tells it from every other request a machine takes.
pub const CONTROL_REQUEST: u8 = b'c';

/// What a caller, or the outside work of an admission, asks of an app's control actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlRequest {
    /// Journal a proposal of this bundle, built on this parent, and begin its admission.
    Propose {
        bundle: String,
        parent: String,
        principal: Principal,
        key: String,
    },
    /// Journal the end of the admission of the proposal at this position, from the verdict record's text.
    EndAdmission { proposal: u64, verdict: String },
    /// Where the admission of the proposal at this position stands.
    AdmissionOf { proposal: u64 },
    /// Move the pointer to the bundle of the proposal at this position.
    Deploy {
        proposal: u64,
        principal: Principal,
        key: String,
    },
    /// Whether the barrier has answered the deploy at this position.
    AnswerOf { deploy: u64 },
    /// What the pointer names now.
    Pointer,
}

impl ControlRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![CONTROL_REQUEST];
        match self {
            Self::Propose {
                bundle,
                parent,
                principal,
                key,
            } => {
                out.push(b'p');
                put_text(bundle, &mut out);
                put_text(parent, &mut out);
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out);
            }
            Self::EndAdmission { proposal, verdict } => {
                out.push(b'e');
                proposal.encode(&mut out);
                put_text(verdict, &mut out);
            }
            Self::AdmissionOf { proposal } => {
                out.push(b'a');
                proposal.encode(&mut out);
            }
            Self::Deploy {
                proposal,
                principal,
                key,
            } => {
                out.push(b'd');
                proposal.encode(&mut out);
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out);
            }
            Self::AnswerOf { deploy } => {
                out.push(b'w');
                deploy.encode(&mut out);
            }
            Self::Pointer => out.push(b'n'),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        if reader.byte()? != CONTROL_REQUEST {
            return Err(malformed("a control request's kind"));
        }
        let principal = |reader: &mut Reader<'_>| match read_value(reader) {
            Ok(Value::Principal(principal)) => Ok(principal),
            Ok(_) => Err(malformed("a control request's principal")),
            Err(why) => Err(why.into()),
        };
        let request = match reader.byte()? {
            b'p' => Self::Propose {
                bundle: reader.text()?,
                parent: reader.text()?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'e' => Self::EndAdmission {
                proposal: reader.number()?,
                verdict: reader.text()?,
            },
            b'a' => Self::AdmissionOf {
                proposal: reader.number()?,
            },
            b'd' => Self::Deploy {
                proposal: reader.number()?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'w' => Self::AnswerOf {
                deploy: reader.number()?,
            },
            b'n' => Self::Pointer,
            _ => return Err(malformed("a control request's form")),
        };
        reader.finished()?;
        Ok(request)
    }
}

/// Where an admission stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdmissionOutcome {
    /// It began and has not ended. The app serves as it did.
    Running,
    /// Its verdict admits the bundle.
    Admitted,
    /// Its verdict refused the bundle, or could not be read as a verdict on it, and this says why.
    Refused { why: String },
    /// It began, and its end will never come: a start with no end, which refuses the proposal.
    Unknown,
}

/// Why a control actor refused a request. It changed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlRefusal {
    /// This caller may not ask this.
    Caller,
    /// The log holds no proposal at that position.
    NoSuchProposal,
    /// That proposal's admission has not ended by admitting its bundle.
    NotAdmitted,
    /// That bundle's modules are not compiled on this host.
    NotCompiled,
    /// The machine could not do this.
    CouldNotRun { why: String },
}

/// What a control actor answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlReply {
    /// The proposal is journaled at this position, and its admission has begun.
    Proposed { position: u64 },
    /// Where that proposal's admission stands.
    Admission { outcome: AdmissionOutcome },
    /// The deploy is in the log at this position. It is not answered yet.
    Committed { position: u64 },
    /// The pointer does not name the parent this bundle was admitted against, so it needs admission against the
    /// head. Nothing was committed.
    Conflict { head: String, parent: String },
    /// The barrier has answered the deploy at this position.
    Answered { position: u64, bundle: String },
    /// The deploy at this position is in the log, and the barrier has not answered it yet.
    Waiting { position: u64 },
    /// What the pointer names, and the position of this log that named it.
    Pointer { bundle: String, position: u64 },
    /// It did not happen.
    Refused { reason: ControlRefusal },
}

impl ControlRefusal {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Caller => out.push(b'c'),
            Self::NoSuchProposal => out.push(b'n'),
            Self::NotAdmitted => out.push(b'a'),
            Self::NotCompiled => out.push(b'm'),
            Self::CouldNotRun { why } => {
                out.push(b'x');
                put_text(why, out);
            }
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'c' => Self::Caller,
            b'n' => Self::NoSuchProposal,
            b'a' => Self::NotAdmitted,
            b'm' => Self::NotCompiled,
            b'x' => Self::CouldNotRun { why: reader.text()? },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a control refusal",
                });
            }
        })
    }
}

impl AdmissionOutcome {
    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Self::Running => out.push(b'r'),
            Self::Admitted => out.push(b'a'),
            Self::Refused { why } => {
                out.push(b'x');
                put_text(why, out);
            }
            Self::Unknown => out.push(b'u'),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'r' => Self::Running,
            b'a' => Self::Admitted,
            b'x' => Self::Refused { why: reader.text()? },
            b'u' => Self::Unknown,
            _ => {
                return Err(InputError::Malformed {
                    reading: "an admission's outcome",
                });
            }
        })
    }
}

impl ControlReply {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Proposed { position } => {
                out.push(b'p');
                position.encode(&mut out);
            }
            Self::Admission { outcome } => {
                out.push(b'a');
                outcome.write(&mut out);
            }
            Self::Committed { position } => {
                out.push(b'c');
                position.encode(&mut out);
            }
            Self::Conflict { head, parent } => {
                out.push(b'x');
                put_text(head, &mut out);
                put_text(parent, &mut out);
            }
            Self::Answered { position, bundle } => {
                out.push(b'd');
                position.encode(&mut out);
                put_text(bundle, &mut out);
            }
            Self::Waiting { position } => {
                out.push(b'w');
                position.encode(&mut out);
            }
            Self::Pointer { bundle, position } => {
                out.push(b'n');
                put_text(bundle, &mut out);
                position.encode(&mut out);
            }
            Self::Refused { reason } => {
                out.push(b'r');
                reason.write(&mut out);
            }
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'p' => Self::Proposed {
                position: reader.number()?,
            },
            b'a' => Self::Admission {
                outcome: AdmissionOutcome::read(&mut reader)?,
            },
            b'c' => Self::Committed {
                position: reader.number()?,
            },
            b'x' => Self::Conflict {
                head: reader.text()?,
                parent: reader.text()?,
            },
            b'd' => Self::Answered {
                position: reader.number()?,
                bundle: reader.text()?,
            },
            b'w' => Self::Waiting {
                position: reader.number()?,
            },
            b'n' => Self::Pointer {
                bundle: reader.text()?,
                position: reader.number()?,
            },
            b'r' => Self::Refused {
                reason: ControlRefusal::read(&mut reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a control reply's form",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// One move of the pointer, as a control actor's log holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerMove {
    /// The position of the control actor's log that moved it.
    pub position: u64,
    pub bundle: String,
    /// What it named before, which this bundle was admitted against.
    pub parent: String,
}

/// Each move of the pointer in this control actor's log, in the log's order.
pub fn pointer_moves(_log: &[CommitRecord]) -> Vec<PointerMove> {
    Vec::new()
}

/// One request of an app's control actor.
pub fn run(_request: &ControlRequest, _txn: &mut impl Txn) -> Result<ControlReply, MachineError> {
    Ok(ControlReply::Refused {
        reason: ControlRefusal::CouldNotRun {
            why: String::from("an app's control actor is not built yet"),
        },
    })
}
