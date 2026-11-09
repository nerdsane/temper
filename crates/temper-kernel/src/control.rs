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
//! A move of any other actor of the app runs under what this node has adopted of the pointer. On one node that swap
//! is one row on the node's board, written once a read of the pointer has passed its reply check, and the barrier is
//! that swap with a drain of the moves already sent, which `temper_host::pointers` drives from outside any handler.
//! A control actor tells the node what it finds, and reads back what the barrier has passed. Beyond one node the
//! barrier waits on Sesh's answer (S-CLUSTER-01), so an answer here says only what this node knows.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_step::TransitionTable;

use crate::admitted::{Load, decide_load};
use crate::commit::{
    CommitKey, CommitRecord, MoveMachine, MoveRequest, Serving, WrittenRecord, append_control_move, commit_time_after,
    every_commit, kernel_request,
};
use crate::log::{Reader, put_text, read_value, write_value};
use crate::scope::RunningScope;
use crate::start::{ReadAnswer, StartFailure};
use crate::{ActorMachine, DueTimer, MachineError, OnNode, Txn};

/// What an app's control actor is called, under the app's prefix.
pub const CONTROL_ACTOR: &str = "control";

/// What a caller, or the outside work of an admission, asks of an app's control actor, which takes nothing else.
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
        let mut out = alloc::vec![b'c'];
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
        let b'c' = reader.byte()? else {
            return Err(malformed("a control request's kind"));
        };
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

/// What holds a proposal in the log, one row for it and one for its end.
const PROPOSAL: &str = "Proposal";
/// What holds a move of the pointer in the log.
const POINTER: &str = "Pointer";
const PROPOSE: &str = "Propose";
const END_ADMISSION: &str = "EndAdmission";
const DEPLOY: &str = "Deploy";
const BUNDLE: &str = "bundle";
const PARENT: &str = "parent";
const HOLDER_EPOCH: &str = "holder_epoch";
const REFUSED_WHY: &str = "refused_why";
const ADMITTED: &str = "admitted";

/// What this node has adopted of an app's pointer, as the reply that named it.
pub fn pointer_key(app: &str) -> Vec<u8> {
    format!("pointer/{app}").into_bytes()
}
/// The last deploy of an app the barrier has passed on this node, as eight bytes.
pub fn barrier_key(app: &str) -> Vec<u8> {
    format!("barrier/{app}").into_bytes()
}
/// A position of an app's control log this node has to adopt, as eight bytes.
pub fn wants_key(app: &str) -> Vec<u8> {
    format!("wants/{app}").into_bytes()
}
/// Someone has asked for an answer the barrier has not given.
pub fn counts_key(app: &str) -> Vec<u8> {
    format!("counts/{app}").into_bytes()
}
/// The deploy of a bundle with converters, as eight bytes, which a background pass follows.
pub fn pass_key(app: &str) -> Vec<u8> {
    format!("pass/{app}").into_bytes()
}
/// This actor's start hook waits for its app's pointer.
pub fn waiting_key(actor: &str) -> Vec<u8> {
    format!("waiting/{actor}").into_bytes()
}

/// What a row of a node's board asks of the node, which it takes off the board once it has read it.
pub enum NodeSignal<'a> {
    /// This position of this app's control log has to be adopted.
    Wants { app: &'a str, position: u64 },
    /// Someone asked this app for an answer the barrier has not given.
    Counts { app: &'a str },
    /// This deploy of this app has converters.
    Pass { app: &'a str, deploy: u64 },
}

/// What this row asks of the node, if it asks anything.
pub fn node_signal<'a>(key: &'a [u8], value: &[u8]) -> Option<NodeSignal<'a>> {
    let app_after = |kind: &[u8]| core::str::from_utf8(key.strip_prefix(kind)?).ok();
    let position = position_on_board(value).unwrap_or_default();
    if let Some(app) = app_after(b"wants/") {
        return Some(NodeSignal::Wants { app, position });
    }
    if let Some(app) = app_after(b"counts/") {
        return Some(NodeSignal::Counts { app });
    }
    app_after(b"pass/").map(|app| NodeSignal::Pass { app, deploy: position })
}

fn name(text: &str) -> Result<Name, MachineError> {
    Ok(Name::parse(text)?)
}

fn text_of(fields: &BTreeMap<Name, Value>, field: &str) -> Option<String> {
    match fields.get(&Name::parse(field).ok()?) {
        Some(Value::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

/// The written record of this type a commit holds, if it holds one.
fn written_of<'a>(commit: &'a CommitRecord, record: &str) -> Option<&'a WrittenRecord> {
    commit.written.iter().find(|one| one.record.as_str() == record)
}

/// Each move of the pointer in this control actor's log, in the log's order.
pub fn pointer_moves(log: &[CommitRecord]) -> Vec<PointerMove> {
    let moved = log.iter().filter_map(|commit| {
        let fields = &written_of(commit, POINTER)?.fields;
        Some(PointerMove {
            position: commit.position,
            bundle: text_of(fields, BUNDLE)?,
            parent: text_of(fields, PARENT)?,
        })
    });
    moved.collect()
}

/// A proposal, as the log holds it.
struct Proposal {
    bundle: String,
    parent: String,
    outcome: AdmissionOutcome,
}

/// A control actor's log as the transaction sees it.
struct ControlLog {
    commits: Vec<CommitRecord>,
}

impl ControlLog {
    fn read(txn: &mut impl Txn) -> Result<Self, MachineError> {
        Ok(Self {
            commits: every_commit(txn)?,
        })
    }

    fn next_position(&self) -> u64 {
        self.commits.last().map_or(0, |last| last.position.saturating_add(1))
    }

    /// What the pointer names at the end of this log, from what the app serves before anything is deployed.
    fn head(&self, first: &Serving) -> Serving {
        pointer_moves(&self.commits).pop().map_or_else(
            || first.clone(),
            |last| Serving {
                bundle: last.bundle,
                control_position: last.position,
            },
        )
    }

    /// The proposal journaled at this position. Its admission ended if a row says so, and it began under a holder
    /// that is gone if no row says so and this is another holder: a start with no end, which ends unknown.
    fn proposal(&self, at: u64, epoch: u64) -> Option<Proposal> {
        let id = at.to_string();
        let of_it = |commit: &&CommitRecord| written_of(commit, PROPOSAL).is_some_and(|one| one.id.as_str() == id);
        let mut rows = self.commits.iter().filter(of_it);
        let fields = &written_of(rows.next()?, PROPOSAL)?.fields;
        let ended = rows.next().and_then(|commit| written_of(commit, PROPOSAL));
        let outcome = match ended {
            Some(end) => match text_of(&end.fields, REFUSED_WHY) {
                Some(why) => AdmissionOutcome::Refused { why },
                None => AdmissionOutcome::Admitted,
            },
            None if fields.get(&name(HOLDER_EPOCH).ok()?) == Some(&epoch_value(epoch)) => AdmissionOutcome::Running,
            None => AdmissionOutcome::Unknown,
        };
        Some(Proposal {
            bundle: text_of(fields, BUNDLE)?,
            parent: text_of(fields, PARENT)?,
            outcome,
        })
    }

    /// The commit a caller's key already made, if one did.
    fn made_by(&self, key: &str) -> Option<&CommitRecord> {
        let key = CommitKey::Caller(String::from(key));
        self.commits.iter().find(|commit| commit.key == key)
    }
}

fn epoch_value(epoch: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(epoch)))
}

/// Whether this caller may propose or deploy: a person or an agent acting for one, and never the platform principal,
/// an app or the anonymous caller (S-EVOLVE-01). Who among them owns the app comes with S-EVOLVE-01's own unit.
fn may_change_the_app(principal: &Principal) -> bool {
    matches!(principal.kind(), CallerKind::Person | CallerKind::AgentForPerson)
}

/// What a verdict record's text comes to for this bundle, by what a serving node does with a bundle (C-15).
fn outcome_of_verdict(bundle: &str, text: &str) -> AdmissionOutcome {
    let Some(record) = VerdictRecord::read(text) else {
        return AdmissionOutcome::Refused {
            why: String::from("its text is no verdict record"),
        };
    };
    if record.key.bundle != bundle {
        return AdmissionOutcome::Refused {
            why: format!("its verdict is on {}", record.key.bundle),
        };
    }
    let refused_at = record.refused_at.clone();
    match decide_load(bundle, &THIS_RELEASE, &[record]) {
        Load::Serve { .. } => AdmissionOutcome::Admitted,
        Load::Refused => AdmissionOutcome::Refused {
            why: refused_at.unwrap_or_else(|| String::from("its verdict does not admit it")),
        },
    }
}

/// A position as it stands on a node's board.
pub fn position_on_board(row: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(row.try_into().ok()?))
}

/// What one request of a control actor reads and writes under.
struct Control<'a> {
    app: &'a str,
    log: ControlLog,
    head: Serving,
    /// The bundle this host made its machines for, which it holds by having them.
    held: &'a str,
    table_of: fn(&str) -> Option<TransitionTable>,
}

impl Control<'_> {
    /// One move of this log, under what the pointer names now.
    fn append(
        &self,
        request: &MoveRequest,
        cause: Cause,
        written: WrittenRecord,
        txn: &mut impl Txn,
    ) -> Result<u64, MachineError> {
        let position = self.log.next_position();
        let last_time = self.log.commits.last().map(|last| &last.commit_time);
        let commit_time = commit_time_after(last_time, txn.now());
        let at = (&self.head, position);
        append_control_move(request, cause, at, commit_time, alloc::vec![written], txn)?;
        Ok(position)
    }

    fn caller_request(action: &str, principal: &Principal, key: &str) -> Result<MoveRequest, MachineError> {
        Ok(MoveRequest {
            action: name(action)?,
            record: OpaqueId::new(String::from(CONTROL_ACTOR)),
            input: Vec::new(),
            principal: principal.clone(),
            key: String::from(key),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
        })
    }

    fn propose(
        &self,
        bundle: &str,
        parent: &str,
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        if !may_change_the_app(principal) {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::Caller,
            });
        }
        if let Some(made) = self.log.made_by(key) {
            return Ok(ControlReply::Proposed {
                position: made.position,
            });
        }
        let fields = [
            (name(BUNDLE)?, Value::Text(String::from(bundle))),
            (name(PARENT)?, Value::Text(String::from(parent))),
            (name(HOLDER_EPOCH)?, epoch_value(txn.epoch())),
        ];
        let written = WrittenRecord {
            record: name(PROPOSAL)?,
            id: OpaqueId::new(self.log.next_position().to_string()),
            fields: fields.into_iter().collect(),
        };
        let request = Self::caller_request(PROPOSE, principal, key)?;
        let position = self.append(&request, Cause::Request, written, txn)?;
        Ok(ControlReply::Proposed { position })
    }

    /// The end of an admission, journaled once, by its first end. A proposal whose holder is gone has already ended.
    fn end_admission(&self, proposal: u64, verdict: &str, txn: &mut impl Txn) -> Result<ControlReply, MachineError> {
        let Some(asked) = self.log.proposal(proposal, txn.epoch()) else {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            });
        };
        if asked.outcome != AdmissionOutcome::Running {
            return Ok(ControlReply::Admission { outcome: asked.outcome });
        }
        let outcome = outcome_of_verdict(&asked.bundle, verdict);
        let mut fields = BTreeMap::new();
        if let AdmissionOutcome::Refused { why } = &outcome {
            fields.insert(name(REFUSED_WHY)?, Value::Text(why.clone()));
        } else {
            fields.insert(name(ADMITTED)?, Value::Bool(true));
        }
        let written = WrittenRecord {
            record: name(PROPOSAL)?,
            id: OpaqueId::new(proposal.to_string()),
            fields,
        };
        let request = MoveRequest {
            action: name(END_ADMISSION)?,
            key: format!("admission/{proposal}"),
            ..kernel_request(Vec::new())?
        };
        self.append(&request, Cause::EffectAnswer, written, txn)?;
        Ok(ControlReply::Admission { outcome })
    }

    /// One move of the pointer: the bundle of this proposal, if it was admitted, its modules are compiled here and
    /// the pointer still names the parent it was admitted against. It writes no record of the app's.
    fn deploy(
        &self,
        proposal: u64,
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let refused = |reason| Ok(ControlReply::Refused { reason });
        if !may_change_the_app(principal) {
            return refused(ControlRefusal::Caller);
        }
        if let Some(made) = self.log.made_by(key) {
            return Ok(ControlReply::Committed {
                position: made.position,
            });
        }
        let Some(asked) = self.log.proposal(proposal, txn.epoch()) else {
            return refused(ControlRefusal::NoSuchProposal);
        };
        if asked.outcome != AdmissionOutcome::Admitted {
            return refused(ControlRefusal::NotAdmitted);
        }
        if asked.bundle != self.held && (self.table_of)(&asked.bundle).is_none() {
            return refused(ControlRefusal::NotCompiled);
        }
        if self.head.bundle != asked.parent {
            return Ok(ControlReply::Conflict {
                head: self.head.bundle.clone(),
                parent: asked.parent,
            });
        }
        let fields = [
            (name(BUNDLE)?, Value::Text(asked.bundle)),
            (name(PARENT)?, Value::Text(asked.parent)),
        ];
        let written = WrittenRecord {
            record: name(POINTER)?,
            id: OpaqueId::new(String::from(POINTER)),
            fields: fields.into_iter().collect(),
        };
        let request = Self::caller_request(DEPLOY, principal, key)?;
        let position = self.append(&request, Cause::Request, written, txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// Whether the barrier has answered this deploy on this node. If not, this says someone is waiting.
    fn answer_of(&self, deploy: u64, txn: &mut impl OnNode) -> ControlReply {
        let moves = pointer_moves(&self.log.commits);
        let Some(moved) = moves.into_iter().find(|one| one.position == deploy) else {
            return ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            };
        };
        let passed = txn.on_node(&barrier_key(self.app));
        if passed
            .and_then(|row| position_on_board(&row))
            .is_some_and(|last| last >= deploy)
        {
            return ControlReply::Answered {
                position: deploy,
                bundle: moved.bundle,
            };
        }
        txn.tell_node(&counts_key(self.app), &[]);
        ControlReply::Waiting { position: deploy }
    }

    /// What the pointer names. If that bundle has converters, a background pass follows it on this node.
    fn pointer(&self, txn: &mut impl OnNode) -> ControlReply {
        let position = self.head.control_position;
        let converts = (self.table_of)(&self.head.bundle).is_some_and(|table| !table.app().converters.is_empty());
        if converts {
            txn.tell_node(&pass_key(self.app), &position.to_be_bytes());
        }
        ControlReply::Pointer {
            bundle: self.head.bundle.clone(),
            position,
        }
    }

    fn run(&self, request: &ControlRequest, txn: &mut impl OnNode) -> Result<ControlReply, MachineError> {
        match request {
            ControlRequest::Propose {
                bundle,
                parent,
                principal,
                key,
            } => self.propose(bundle, parent, principal, key, txn),
            ControlRequest::EndAdmission { proposal, verdict } => self.end_admission(*proposal, verdict, txn),
            ControlRequest::AdmissionOf { proposal } => Ok(match self.log.proposal(*proposal, txn.epoch()) {
                Some(asked) => ControlReply::Admission { outcome: asked.outcome },
                None => ControlReply::Refused {
                    reason: ControlRefusal::NoSuchProposal,
                },
            }),
            ControlRequest::Deploy {
                proposal,
                principal,
                key,
            } => self.deploy(*proposal, principal, key, txn),
            ControlRequest::AnswerOf { deploy } => Ok(self.answer_of(*deploy, txn)),
            ControlRequest::Pointer => Ok(self.pointer(txn)),
        }
    }
}

/// What an actor of an app is to the app's pointer.
enum Serves {
    /// One bundle for good: an app whose table holds no other, or what is no actor of an app.
    OneBundle,
    /// It is the app's control actor.
    Control { app: String },
    /// It runs under what its node has adopted of the pointer.
    ThePointer { app: String, actor: String },
}

/// The one machine of every actor of an app (S-VERIFY-02). It tells the app's control actor from the others by the
/// name the runtime holds it under, through the scope of the transaction it runs in, and a [`MoveMachine`] decides
/// every move.
pub struct AppMachine {
    moves: MoveMachine,
    table_of: fn(&str) -> Option<TransitionTable>,
    /// This host holds the app's first bundle by its hash, so the app's pointer can move.
    has_a_pointer: bool,
}

impl AppMachine {
    pub(crate) fn new(moves: MoveMachine, table_of: fn(&str) -> Option<TransitionTable>) -> Self {
        let has_a_pointer = table_of(&moves.serving().bundle).is_some();
        Self {
            moves,
            table_of,
            has_a_pointer,
        }
    }

    fn serves(&self, txn: &impl OnNode) -> Serves {
        let Some(RunningScope::Actor(actor)) = txn.running() else {
            return Serves::OneBundle;
        };
        let app = actor.app().app_key_prefix();
        if actor.scope().actor().as_str() == CONTROL_ACTOR {
            Serves::Control { app }
        } else if self.has_a_pointer {
            Serves::ThePointer {
                app,
                actor: actor.runtime_name(),
            }
        } else {
            Serves::OneBundle
        }
    }

    /// One request of the control actor. Whatever it found, the node hears of a pointer it has not adopted.
    fn run_control(&self, app: &str, request: &[u8], txn: &mut impl OnNode) -> Result<Vec<u8>, MachineError> {
        let asked = ControlRequest::from_bytes(request)?;
        let log = ControlLog::read(txn)?;
        let held = self.moves.serving();
        let head = log.head(held);
        let control = Control {
            app,
            log,
            head,
            held: &held.bundle,
            table_of: self.table_of,
        };
        let reply = control.run(&asked, txn)?;
        let mut latest = control.head.control_position;
        if let ControlReply::Committed { position } = reply {
            latest = position;
        }
        if adopted_position(app, txn).is_none_or(|adopted| adopted < latest) {
            txn.tell_node(&wants_key(app), &latest.to_be_bytes());
        }
        Ok(reply.to_bytes())
    }

    /// From here on this runs under what this node has adopted, before it decides anything.
    fn follow_the_pointer(&mut self, txn: &mut impl OnNode) -> Result<(), MachineError> {
        let Serves::ThePointer { app, .. } = self.serves(txn) else {
            return Ok(());
        };
        let row = txn
            .on_node(&pointer_key(&app))
            .ok_or_else(|| MachineError(String::from("this node has not read its app's pointer")))?;
        let ControlReply::Pointer { bundle, position } = ControlReply::from_bytes(&row)? else {
            return Err(MachineError(String::from(
                "what this node holds of its pointer is no pointer",
            )));
        };
        let serving = Serving {
            bundle,
            control_position: position,
        };
        self.moves.serve_under(serving, self.table_of)
    }
}

/// The position of the control log this node has adopted for this app, if it has read its pointer.
fn adopted_position(app: &str, txn: &impl OnNode) -> Option<u64> {
    let row = txn.on_node(&pointer_key(app))?;
    let Ok(ControlReply::Pointer { position, .. }) = ControlReply::from_bytes(&row) else {
        return None;
    };
    Some(position)
}

impl ActorMachine for AppMachine {
    /// S-EVOLVE-03's read: once it holds this actor, a holder reads the pointer from the control actor's holder and
    /// serves nothing before it has. The node asks once for every actor of the app that waits.
    fn can_serve(&mut self, txn: &mut impl OnNode) -> bool {
        let Serves::ThePointer { app, actor } = self.serves(txn) else {
            return true;
        };
        if txn.on_node(&pointer_key(&app)).is_some() {
            return true;
        }
        txn.tell_node(&waiting_key(&actor), &[]);
        txn.tell_node(&wants_key(&app), &0_u64.to_be_bytes());
        false
    }

    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), StartFailure> {
        self.moves.recovered(running, txn)
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        self.moves.read_at_start()
    }

    /// A control actor's request goes to that actor, and anything else is for the machine that decides moves.
    fn told_on_nothing(&mut self, request: &[u8], now_ms: u64) -> Result<Option<Vec<u8>>, MachineError> {
        if ControlRequest::from_bytes(request).is_ok() {
            return Ok(None);
        }
        self.moves.told_on_nothing(request, now_ms)
    }

    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.moves.handle(request, txn)
    }

    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.moves.on_timer(timer, txn)
    }

    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        self.moves.on_give_up(timer, txn)
    }

    fn handle_on_node(&mut self, request: &[u8], txn: &mut impl OnNode) -> Result<Vec<u8>, MachineError> {
        if let Serves::Control { app } = self.serves(txn) {
            return self.run_control(&app, request, txn);
        }
        self.follow_the_pointer(txn)?;
        self.handle(request, txn)
    }

    fn on_timer_on_node(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<(), MachineError> {
        self.follow_the_pointer(txn)?;
        self.on_timer(timer, txn)
    }

    fn on_give_up_on_node(&mut self, timer: &DueTimer, txn: &mut impl OnNode) -> Result<bool, MachineError> {
        self.follow_the_pointer(txn)?;
        self.on_give_up(timer, txn)
    }
}
