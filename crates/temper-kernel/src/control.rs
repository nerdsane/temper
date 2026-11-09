//! An app's control actor (S-VERIFY-02, S-EVOLVE-03): the one actor that commits a proposal, its admission's
//! end and a deploy, and whose log says what the app's one pointer names at each of its positions.
//!
//! A proposal is a move of this actor, and is answered as soon as it is journaled. Admission runs as outside
//! work, and [`ControlRequest::EndAdmission`] is how its answer, the text of the verdict record it wrote, comes
//! back to be journaled. A deploy is one more move that moves the pointer, committed only from the parent its
//! bundle was admitted against, so its commit and its answer are two things: [`ControlReply::Committed`] says the
//! move is in the log, and [`ControlRequest::AnswerOf`] asks whether the barrier has answered it.
//!
//! A caller's own ask files a pending decision here (S-POLICY-06), so that at most one waits per caller, action and
//! record, by the one actor's log. A refusal files none, and no move answers one yet (`docs/NOT-WIRED.md`).
//!
//! [`ServedMachine`](crate::served::ServedMachine) runs this for the actor named [`CONTROL_ACTOR`], and runs every other
//! actor of the app under what its node was started with. No node takes up a move of the pointer yet, for the reason
//! `docs/NOT-WIRED.md` gives, so no node has adopted any deploy, and [`ControlRequest::AnswerOf`] says
//! [`ControlReply::Waiting`] of each one, since an answer says every node has adopted it or lost its lease.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::policy::Grantable;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::scope::AppId;
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};

use crate::admitted::{Load, decide_load};
use crate::commit::{
    CommitKey, CommitRecord, MoveRequest, Serving, WrittenRecord, append_control_move, commit_time_after, every_commit,
    kernel_request, read_that_did_not_answer,
};
use crate::log::{
    Reader, put_text, read_grantable, read_optional, read_value, write_grantable, write_optional, write_value,
};
use crate::policy::Authority;
use crate::refusal::{Asked, may_ask};
use crate::scope::RunningScope;
use crate::start::{ReadAnswer, StartFailure};
use crate::{MachineError, Txn};

/// What an app's control actor is called, under the app's prefix.
pub const CONTROL_ACTOR: &str = "control";

/// One grant a move gives or takes (S-POLICY-03): who holds it, what it gives, and how far it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantAsked {
    pub holder: OpaqueId,
    pub gives: Grantable,
    pub scope: Option<Value>,
    pub expiry: Option<Value>,
    pub budget: Option<Value>,
}

impl GrantAsked {
    /// This grant to this holder, of the whole app, with no expiry and no budget.
    pub const fn of(holder: OpaqueId, gives: Grantable) -> Self {
        Self {
            holder,
            gives,
            scope: None,
            expiry: None,
            budget: None,
        }
    }

    fn write(&self, out: &mut Vec<u8>) -> Result<(), MachineError> {
        write_value(&Value::User(self.holder.clone()), out)?;
        write_grantable(&self.gives, out)?;
        write_optional(self.scope.as_ref(), out)?;
        write_optional(self.expiry.as_ref(), out)?;
        write_optional(self.budget.as_ref(), out)?;
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, MachineError> {
        let Value::User(holder) = read_value(reader)? else {
            return Err(InputError::Malformed {
                reading: "a grant's holder",
            }
            .into());
        };
        Ok(Self {
            holder,
            gives: read_grantable(reader)?,
            scope: read_optional(reader)?,
            expiry: read_optional(reader)?,
            budget: read_optional(reader)?,
        })
    }
}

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
    /// The platform records this person as an owner of an app that has none (S-POLICY-09): the person a create-app
    /// commit names, or the one the tenant asks for once the last owner is erased.
    RecordOwner {
        owner: OpaqueId,
        principal: Principal,
        key: String,
    },
    /// The platform says this person's erasure committed in the tenant's log, so their grant stays on this log under a
    /// pseudonym no one can act as and counts as no owner from here on (S-POLICY-09).
    OwnerErased {
        person: OpaqueId,
        principal: Principal,
        key: String,
    },
    /// Give this grant: a move only a current owner makes where the grant is ownership (S-POLICY-09).
    Give {
        grant: GrantAsked,
        principal: Principal,
        key: String,
    },
    /// Take this grant away, on the same terms, and never the last owner's (S-POLICY-09).
    Take {
        grant: GrantAsked,
        principal: Principal,
        key: String,
    },
    /// An owner accepts the permission diff of the proposal at this position, naming the content it allows.
    AcceptDiff {
        proposal: u64,
        content: String,
        principal: Principal,
        key: String,
    },
    /// File a pending decision on this (S-POLICY-06), for this caller, unless one already waits.
    AskDecision {
        asked: Asked,
        record: OpaqueId,
        principal: Principal,
    },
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
                put_text(bundle, &mut out)?;
                put_text(parent, &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::EndAdmission { proposal, verdict } => {
                out.push(b'e');
                write_u64(*proposal, &mut out);
                put_text(verdict, &mut out)?;
            }
            Self::AdmissionOf { proposal } => {
                out.push(b'a');
                write_u64(*proposal, &mut out);
            }
            Self::Deploy {
                proposal,
                principal,
                key,
            } => {
                out.push(b'd');
                write_u64(*proposal, &mut out);
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::AnswerOf { deploy } => {
                out.push(b'w');
                write_u64(*deploy, &mut out);
            }
            Self::Pointer => out.push(b'n'),
            Self::RecordOwner { owner, principal, key } => {
                out.push(b'o');
                write_value(&Value::User(owner.clone()), &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::OwnerErased { person, principal, key } => {
                out.push(b'x');
                write_value(&Value::User(person.clone()), &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::Give { grant, principal, key } => {
                out.push(b'g');
                grant.write(&mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::Take { grant, principal, key } => {
                out.push(b't');
                grant.write(&mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::AcceptDiff {
                proposal,
                content,
                principal,
                key,
            } => {
                out.push(b'f');
                write_u64(*proposal, &mut out);
                put_text(content, &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::AskDecision {
                asked,
                record,
                principal,
            } => {
                out.push(b'k');
                asked.put(&mut out)?;
                put_text(record.as_str(), &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
            }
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
        let user = |reader: &mut Reader<'_>| match read_value(reader) {
            Ok(Value::User(user)) => Ok(user),
            Ok(_) => Err(malformed("a control request's person")),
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
            b'o' => Self::RecordOwner {
                owner: user(&mut reader)?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'x' => Self::OwnerErased {
                person: user(&mut reader)?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'g' => Self::Give {
                grant: GrantAsked::read(&mut reader)?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b't' => Self::Take {
                grant: GrantAsked::read(&mut reader)?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'f' => Self::AcceptDiff {
                proposal: reader.number()?,
                content: reader.text()?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'k' => Self::AskDecision {
                asked: Asked::read(&mut reader)?,
                record: reader.id()?,
                principal: principal(&mut reader)?,
            },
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
    /// Only a current owner may do this, and this caller is none (S-POLICY-09).
    NotAnOwner,
    /// That would leave the app with no owner (S-POLICY-09).
    LastOwner,
    /// The platform records an owner only for an app that has none (S-POLICY-09).
    HasOwners,
    /// That key already names another move on this actor: of another kind, by another caller or of something else.
    KeyConflict,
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
    /// A pending decision by this id waits on what was asked, filed by this ask or an earlier one.
    DecisionWaits { decision: u64 },
    /// It did not happen.
    Refused { reason: ControlRefusal },
}

impl ControlRefusal {
    fn write(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Caller => out.push(b'c'),
            Self::NoSuchProposal => out.push(b'n'),
            Self::NotAdmitted => out.push(b'a'),
            Self::NotCompiled => out.push(b'm'),
            Self::NotAnOwner => out.push(b'o'),
            Self::LastOwner => out.push(b'l'),
            Self::HasOwners => out.push(b'h'),
            Self::KeyConflict => out.push(b'k'),
            Self::CouldNotRun { why } => {
                out.push(b'x');
                put_text(why, out)?;
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'c' => Self::Caller,
            b'n' => Self::NoSuchProposal,
            b'a' => Self::NotAdmitted,
            b'm' => Self::NotCompiled,
            b'o' => Self::NotAnOwner,
            b'l' => Self::LastOwner,
            b'h' => Self::HasOwners,
            b'k' => Self::KeyConflict,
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
    fn write(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Running => out.push(b'r'),
            Self::Admitted => out.push(b'a'),
            Self::Refused { why } => {
                out.push(b'x');
                put_text(why, out)?;
            }
            Self::Unknown => out.push(b'u'),
        }
        Ok(())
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
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Proposed { position } => {
                out.push(b'p');
                write_u64(*position, &mut out);
            }
            Self::Admission { outcome } => {
                out.push(b'a');
                outcome.write(&mut out)?;
            }
            Self::Committed { position } => {
                out.push(b'c');
                write_u64(*position, &mut out);
            }
            Self::Conflict { head, parent } => {
                out.push(b'x');
                put_text(head, &mut out)?;
                put_text(parent, &mut out)?;
            }
            Self::Answered { position, bundle } => {
                out.push(b'd');
                write_u64(*position, &mut out);
                put_text(bundle, &mut out)?;
            }
            Self::Waiting { position } => {
                out.push(b'w');
                write_u64(*position, &mut out);
            }
            Self::Pointer { bundle, position } => {
                out.push(b'n');
                put_text(bundle, &mut out)?;
                write_u64(*position, &mut out);
            }
            Self::DecisionWaits { decision } => {
                out.push(b'k');
                write_u64(*decision, &mut out);
            }
            Self::Refused { reason } => {
                out.push(b'r');
                reason.write(&mut out)?;
            }
        }
        Ok(out)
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
            b'k' => Self::DecisionWaits {
                decision: reader.number()?,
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
/// What holds a pending decision in the log.
const PENDING_DECISION: &str = "PendingDecision";
const ASK_DECISION: &str = "AskDecision";
const ASKED_MOVE: &str = "asked_move";
const ASKED_READ: &str = "asked_read";
const ASKED_OF: &str = "asked_of";

fn name(text: &str) -> Result<Name, MachineError> {
    Ok(Name::parse(text)?)
}

fn text_of(fields: &BTreeMap<Name, Value>, field: &str) -> Option<String> {
    match fields.get(&Name::parse(field).ok()?) {
        Some(Value::Text(text)) => Some(text.to_string()),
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

/// One permission diff an owner accepted, as a control actor's log holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedDiff {
    /// The position of the control actor's log that accepted it.
    pub position: u64,
    /// The proposal whose diff it accepted.
    pub proposal: u64,
    pub by: Principal,
}

/// The current owners at the end of this control actor's log: whoever holds an ownership grant it holds and has not
/// been erased (S-POLICY-09). Not built yet.
pub const fn owners_in(_log: &[CommitRecord]) -> Vec<OpaqueId> {
    Vec::new()
}

/// What the grants at the end of this control actor's log give (S-POLICY-03, S-POLICY-04). Not built yet.
pub fn authority_in(_log: &[CommitRecord]) -> Authority {
    Authority::default()
}

/// Each permission diff accepted in this control actor's log, in the log's order. Not built yet.
pub const fn accepted_diffs(_log: &[CommitRecord]) -> Vec<AcceptedDiff> {
    Vec::new()
}

/// What this commit of a tenant's platform log tells this app's control actor, if anything (S-POLICY-09): a create-app
/// of this app gives its first owner, the person the verified credential named, and an erasure says who is gone. Its
/// key comes from the commit, so a second delivery is one move. Not built yet.
pub const fn owner_news(_commit: &CommitRecord, _app: AppId) -> Option<ControlRequest> {
    None
}

/// One pending decision as a control actor's log holds it (S-POLICY-06): a stored request for approval, which only its
/// caller's own ask files, and which an approval names by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingDecision {
    /// The position of the control actor's log that filed it.
    pub id: u64,
    pub caller: Principal,
    pub asked: Asked,
    pub record: OpaqueId,
}

/// Each pending decision that waits in this control actor's log, in the log's order. No move answers one yet, so each
/// one filed waits (`docs/NOT-WIRED.md`).
pub fn pending_decisions(log: &[CommitRecord]) -> Vec<PendingDecision> {
    let filed = log.iter().filter_map(|commit| {
        let fields = &written_of(commit, PENDING_DECISION)?.fields;
        let named = |field| name(&text_of(fields, field)?).ok();
        let asked = match (named(ASKED_MOVE), named(ASKED_READ)) {
            (Some(action), None) => Asked::Move { action },
            (None, Some(record)) => Asked::Read { record },
            _ => return None,
        };
        Some(PendingDecision {
            id: commit.position,
            caller: commit.principal.clone(),
            asked,
            record: OpaqueId::new(text_of(fields, ASKED_OF)?),
        })
    });
    filed.collect()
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
    next_position: u64,
}

impl ControlLog {
    fn read(txn: &mut impl Txn) -> Result<Self, MachineError> {
        let commits = every_commit(txn)?;
        let next_position = commits.last().map_or(0, |last| last.position.saturating_add(1));
        Ok(Self { commits, next_position })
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
        let of_it = |commit: &&CommitRecord| written_of(commit, PROPOSAL).is_some_and(|one| one.id.to_string() == id);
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

    /// The position of what a caller's key already made, if it made this very move: this kind of move, by this caller,
    /// writing these fields of this record. A key that made anything else is a conflict (S-COMMIT-03), and a repeat of it
    /// must not hear of a commit that is not the one it asks for.
    fn repeat_of(
        &self,
        key: &str,
        (action, principal): (&str, &Principal),
        (record, fields): (&str, &[(&str, &str)]),
    ) -> Result<Option<u64>, ControlRefusal> {
        let key = CommitKey::Caller(String::from(key));
        let Some(first) = self.commits.iter().find(|commit| commit.key == key) else {
            return Ok(None);
        };
        let same_fields = |written: &WrittenRecord| {
            let holds = |(field, value): &(&str, &str)| text_of(&written.fields, field).as_deref() == Some(*value);
            fields.iter().all(holds)
        };
        let same = first.action.as_str() == action
            && first.principal == *principal
            && written_of(first, record).is_some_and(same_fields);
        if same {
            Ok(Some(first.position))
        } else {
            Err(ControlRefusal::KeyConflict)
        }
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

/// What one request of a control actor reads and writes under.
struct Control<'a> {
    log: ControlLog,
    head: Serving,
    holds: &'a NodeHolds,
}

impl Control<'_> {
    /// One move of this log, under what the pointer names now.
    fn append(
        &self,
        position: u64,
        request: &MoveRequest,
        cause: Cause,
        written: WrittenRecord,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let last_time = self.log.commits.last().map(|last| &last.commit_time);
        let commit_time = commit_time_after(last_time, txn.now());
        append_control_move(
            request,
            cause,
            &self.head,
            position,
            commit_time,
            alloc::vec![written],
            txn,
        )
    }

    fn caller_request(action: Name, principal: &Principal, key: &str) -> Result<MoveRequest, MachineError> {
        Ok(MoveRequest {
            action,
            record: OpaqueId::parse(CONTROL_ACTOR)?,
            input: Vec::new(),
            principal: principal.clone(),
            key: String::from(key),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
        })
    }

    fn propose(
        &self,
        position: u64,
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
        let this_move = (PROPOSAL, [(BUNDLE, bundle), (PARENT, parent)]);
        match self
            .log
            .repeat_of(key, (PROPOSE, principal), (this_move.0, &this_move.1))
        {
            Ok(Some(position)) => return Ok(ControlReply::Proposed { position }),
            Ok(None) => {}
            Err(reason) => return Ok(ControlReply::Refused { reason }),
        }
        let fields = [
            (name(BUNDLE)?, Value::Text(String::from(bundle).into())),
            (name(PARENT)?, Value::Text(String::from(parent).into())),
            (name(HOLDER_EPOCH)?, epoch_value(txn.epoch())),
        ];
        let written = WrittenRecord {
            record: name(PROPOSAL)?,
            id: OpaqueId::parse(&position.to_string())?,
            fields: fields.into_iter().collect(),
        };
        let request = Self::caller_request(name(PROPOSE)?, principal, key)?;
        self.append(position, &request, Cause::Request, written, txn)?;
        Ok(ControlReply::Proposed { position })
    }

    /// The end of an admission, journaled once, by its first end. A proposal whose holder is gone has already ended.
    fn end_admission(
        &self,
        position: u64,
        proposal: u64,
        verdict: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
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
            fields.insert(name(REFUSED_WHY)?, Value::Text(why.clone().into()));
        } else {
            fields.insert(name(ADMITTED)?, Value::Bool(true));
        }
        let written = WrittenRecord {
            record: name(PROPOSAL)?,
            id: OpaqueId::parse(&proposal.to_string())?,
            fields,
        };
        let request = MoveRequest {
            action: name(END_ADMISSION)?,
            key: format!("admission/{proposal}"),
            ..kernel_request(Vec::new())?
        };
        self.append(position, &request, Cause::EffectAnswer, written, txn)?;
        Ok(ControlReply::Admission { outcome })
    }

    /// One move of the pointer: the bundle of this proposal, if it was admitted, its modules are compiled here and
    /// the pointer still names the parent it was admitted against. It writes no record of the app's.
    fn deploy(
        &self,
        position: u64,
        proposal: u64,
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let refused = |reason| Ok(ControlReply::Refused { reason });
        if !may_change_the_app(principal) {
            return refused(ControlRefusal::Caller);
        }
        let asked = self.log.proposal(proposal, txn.epoch());
        let bundle_asked = asked.as_ref().map_or("", |one| one.bundle.as_str());
        match self
            .log
            .repeat_of(key, (DEPLOY, principal), (POINTER, &[(BUNDLE, bundle_asked)]))
        {
            Ok(Some(position)) => return Ok(ControlReply::Committed { position }),
            Ok(None) => {}
            Err(reason) => return refused(reason),
        }
        let Some(asked) = asked else {
            return refused(ControlRefusal::NoSuchProposal);
        };
        if asked.outcome != AdmissionOutcome::Admitted {
            return refused(ControlRefusal::NotAdmitted);
        }
        if !self.holds.compiled.contains(&asked.bundle) {
            return refused(ControlRefusal::NotCompiled);
        }
        if self.head.bundle != asked.parent {
            return Ok(ControlReply::Conflict {
                head: self.head.bundle.clone(),
                parent: asked.parent,
            });
        }
        let fields = [
            (name(BUNDLE)?, Value::Text(asked.bundle.into())),
            (name(PARENT)?, Value::Text(asked.parent.into())),
        ];
        let written = WrittenRecord {
            record: name(POINTER)?,
            id: OpaqueId::parse(POINTER)?,
            fields: fields.into_iter().collect(),
        };
        let request = Self::caller_request(name(DEPLOY)?, principal, key)?;
        self.append(position, &request, Cause::Request, written, txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// A caller's own ask (S-POLICY-06): one pending decision on what it asks, unless one already waits, which it hears
    /// of. So a retry needs no key of its own, and at most one waits per caller, action and record.
    fn ask_decision(
        &self,
        position: u64,
        asked: &Asked,
        record: &OpaqueId,
        caller: &Principal,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        if !may_ask(caller) {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::Caller,
            });
        }
        let same_caller = |one: &PendingDecision| one.caller.kind() == caller.kind() && one.caller.id() == caller.id();
        let filed = pending_decisions(&self.log.commits);
        let waiting = filed
            .iter()
            .find(|one| same_caller(one) && one.asked == *asked && one.record == *record);
        if let Some(waiting) = waiting {
            return Ok(ControlReply::DecisionWaits { decision: waiting.id });
        }
        let what = match asked {
            Asked::Move { action } => (name(ASKED_MOVE)?, Value::Text(action.as_str().into())),
            Asked::Read { record } => (name(ASKED_READ)?, Value::Text(record.as_str().into())),
        };
        let fields = [what, (name(ASKED_OF)?, Value::Text(record.as_str().into()))];
        let written = WrittenRecord {
            record: name(PENDING_DECISION)?,
            id: OpaqueId::new(position.to_string()),
            fields: fields.into_iter().collect(),
        };
        let request = Self::caller_request(name(ASK_DECISION)?, caller, &format!("decision/{position}"))?;
        self.append(position, &request, Cause::Request, written, txn)?;
        Ok(ControlReply::DecisionWaits { decision: position })
    }

    /// Whether the barrier has answered this deploy. No node has adopted one yet, so none is answered.
    fn answer_of(&self, deploy: u64) -> ControlReply {
        let moves = pointer_moves(&self.log.commits);
        if moves.iter().any(|one| one.position == deploy) {
            return ControlReply::Waiting { position: deploy };
        }
        ControlReply::Refused {
            reason: ControlRefusal::NoSuchProposal,
        }
    }

    /// What the pointer names.
    fn pointer(&self) -> ControlReply {
        ControlReply::Pointer {
            bundle: self.head.bundle.clone(),
            position: self.head.control_position,
        }
    }

    fn run(&self, position: u64, request: &ControlRequest, txn: &mut impl Txn) -> Result<ControlReply, MachineError> {
        match request {
            ControlRequest::Propose {
                bundle,
                parent,
                principal,
                key,
            } => self.propose(position, bundle, parent, principal, key, txn),
            ControlRequest::EndAdmission { proposal, verdict } => self.end_admission(position, *proposal, verdict, txn),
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
            } => self.deploy(position, *proposal, principal, key, txn),
            ControlRequest::AnswerOf { deploy } => Ok(self.answer_of(*deploy)),
            ControlRequest::Pointer => Ok(self.pointer()),
            // Not built yet (S-POLICY-09).
            ControlRequest::RecordOwner { .. }
            | ControlRequest::OwnerErased { .. }
            | ControlRequest::Give { .. }
            | ControlRequest::Take { .. }
            | ControlRequest::AcceptDiff { .. } => Ok(ControlReply::Refused {
                reason: ControlRefusal::Caller,
            }),
            ControlRequest::AskDecision {
                asked,
                record,
                principal,
            } => self.ask_decision(position, asked, record, principal, txn),
        }
    }
}

/// What a node holds for an app, as its control actor reads it.
#[derive(Clone, Debug)]
pub(crate) struct NodeHolds {
    /// What the app serves before anything is deployed.
    pub(crate) first: Serving,
    /// The hashes of the bundles whose modules are compiled on this node.
    pub(crate) compiled: Vec<String>,
}

impl NodeHolds {
    /// A node started with nothing of this app: the pointer names nothing, and no bundle's modules are compiled here.
    pub(crate) const fn nothing() -> Self {
        Self {
            first: Serving {
                bundle: String::new(),
                control_position: 0,
            },
            compiled: Vec::new(),
        }
    }
}

/// Is this the actor of its app the runtime holds under the control actor's name?
pub(crate) fn is_control_actor(running: Option<&RunningScope>) -> bool {
    matches!(running, Some(RunningScope::Actor(actor)) if actor.scope().actor().as_str() == CONTROL_ACTOR)
}

/// What a control actor's start comes to. Its log holds no record of the app's, so it reads that log, and no read door
/// has anything to decide.
pub(crate) fn read_of_its_log(txn: &mut impl Txn) -> Result<Result<ReadAnswer, StartFailure>, StartFailure> {
    Ok(match ControlLog::read(txn) {
        Ok(log) if log.commits.is_empty() => Ok(ReadAnswer::Absent),
        Ok(_) => Ok(ReadAnswer::Found),
        Err(why) => read_that_did_not_answer(&why, txn)?,
    })
}

/// One request of a control actor.
pub(crate) fn run_control(holds: &NodeHolds, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
    let asked = ControlRequest::from_bytes(request)?;
    let log = ControlLog::read(txn)?;
    let position = log.next_position;
    let head = log.head(&holds.first);
    let control = Control { log, head, holds };
    control.run(position, &asked, txn)?.to_bytes()
}
