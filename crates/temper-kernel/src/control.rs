//! An app's control actor (S-VERIFY-02, S-EVOLVE-03, S-POLICY-03, S-POLICY-09): the one actor that commits a proposal,
//! its admission's end, a deploy and every change of the app's grants, and whose log says what the app's one pointer
//! names and who holds what at each of its positions.
//!
//! A proposal is a move of this actor, and is answered as soon as it is journaled. Admission runs as outside
//! work, and [`ControlRequest::EndAdmission`] is how its answer, the deciding part of the verdict record it wrote
//! (`VerdictRecord::deciding`), comes back to be journaled. A deploy is one more move that moves the pointer,
//! committed only from the parent its bundle was admitted against, and on one node it is answered after a pointer
//! swap and a drain of the moves already sent, so its commit and its answer are two things:
//! [`ControlReply::Committed`] says the move is in the log, and [`ControlRequest::AnswerOf`] asks whether the
//! barrier has answered it.
//!
//! A caller's own ask files a pending decision here (S-POLICY-06), so that at most one waits per caller, action and
//! record, by the one actor's log. A refusal files none, and no move answers one yet (`docs/NOT-WIRED.md`).
//!
//! [`ServedMachine`](crate::served::ServedMachine) runs this for the actor named [`CONTROL_ACTOR`], and runs every other
//! actor of the app under what its node has adopted of the pointer. On one node that swap is one row on the node's
//! board, written once a read of the pointer has passed its reply check, and the barrier is that swap with a drain of
//! the moves already sent, which `temper_host::pointers` drives from outside any handler. A control actor tells its
//! node what it finds, and reads back what the barrier has passed, each in a row of its own app, since a machine names
//! a row by its kind and the host writes the key from the handle it minted for the move ([`NodeRow`]). Beyond one node
//! the barrier waits on Sesh's answer (S-CLUSTER-01), so an answer here says only what this node knows.
//!
//! A grant is one row of this log (S-POLICY-03). Who may change the app (propose, deploy, give or take a grant, read its
//! proposals) is the policy of the version the pointer names, with the library's built-in statements under it, asked
//! of that version's door under this log's grants (S-POLICY-09). No rule here names an owner. While the app serves no
//! bundle it has no policy, and its maker, whom the platform records from the create-app commit, alone brings its first
//! (B1). An erased person's id is the pseudonym the door never gives out again (S-AUTH-01), so its row stays and no one
//! acts as it.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::{FromTag, Tag, write_u64};
use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, AppPart, Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::limits::proposal_keys_of_one_request;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};

use crate::admitted::{Load, decide_load};
use crate::chain::{HeadNamed, head_named_after, naming_head_at};
use crate::commit::{
    CommitKey, CommitRecord, MoveMachine, MoveRequest, Serving, WrittenRecord, append_fact_move, commit_time_after,
    every_commit, kernel_request, kernel_set, platform_principal,
};
use crate::dedup::{fingerprint, move_digest};
use crate::facts::{BundleHash, CallerKey, Ended, Fact, GrantGives, GrantRow, Parent, PinnedSource, RefusedWhy};
use crate::log::{
    Reader, put_list, put_text, read_grantable, read_optional, read_value, write_grantable, write_optional, write_value,
};
use crate::platform::field_in;
use crate::policy::{
    Authority, ChangeRequest, HeldGrant, MakesDoors, PartRequest, PolicyAnswer, PolicyDoor, holds_the_grants_of,
};
use crate::refusal::{Asked, may_ask};
use crate::scope::{AppScope, RunningScope, ScopeHandle};
use crate::served::{FindsTables, LoadedBundle};
use crate::start::BundleUnreadable;
use crate::{MachineError, NodeRow, OnNode, Txn};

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
        /// The ref an app source pinned the bundle from, as `kind locator path id` (decision 190).
        source: Option<String>,
    },
    /// Journal the end of the admission of the proposal at this position, from the text of the verdict record's
    /// deciding part (`VerdictRecord::deciding`): the whole record stays in the admission store.
    EndAdmission {
        proposal: u64,
        verdict: String,
    },
    /// Where the admission of the proposal at this position stands.
    AdmissionOf {
        proposal: u64,
    },
    /// Answer each hold on the proposal at this position its caller answers (S-EVOLVE-06): the version the evolution
    /// step held back, named by its bundle's hash, so the answer approves exactly that content (S-POLICY-10).
    AnswerHold {
        proposal: u64,
        bundle: String,
        principal: Principal,
        key: String,
    },
    /// Move the pointer to the bundle of the proposal at this position.
    Deploy {
        proposal: u64,
        principal: Principal,
        key: String,
    },
    /// Whether the barrier has answered the deploy at this position.
    AnswerOf {
        deploy: u64,
    },
    /// What the pointer names now.
    Pointer,
    /// What the node holding this control actor has adopted of the app's pointer, as its board holds it: the pointer it
    /// adopted, or none deployed (position zero) if it has adopted none. Like every request of a control actor, it tells
    /// that node of a position it has not adopted, so it adopts it on a later turn.
    Adopted,
    /// Each grant this log holds, for a node to decide under (S-POLICY-04) and for who reads an app's whole sheet
    /// (S-POLICY-08). It writes nothing.
    Grants,
    /// The platform records the person who made this app (S-POLICY-09, S-TENANT-09), the one a create-app commit names:
    /// its maker, who alone brings its first bundle.
    RecordMaker {
        maker: OpaqueId,
        principal: Principal,
        key: String,
    },
    /// Give this grant: a move the policy of the version the pointer names permits this caller (S-POLICY-03,
    /// S-POLICY-09).
    Give {
        grant: GrantAsked,
        principal: Principal,
        key: String,
    },
    /// Take this grant away, on the same terms.
    Take {
        grant: GrantAsked,
        principal: Principal,
        key: String,
    },
    /// File a pending decision on this (S-POLICY-06), for this caller, unless one already waits.
    AskDecision {
        asked: Asked,
        record: OpaqueId,
        principal: Principal,
    },
    /// Whether the policy of the version the pointer names lets this caller read this part of the app (S-POLICY-02,
    /// S-POLICY-08). It writes nothing.
    MayRead {
        part: AppPart,
        principal: Principal,
    },
    MayPropose {
        principal: Principal,
        key: String,
    },
    /// Where the admission of the proposal at this position stands, for this caller, if the policy of the version the
    /// pointer names lets it read the app's proposals (S-POLICY-09). It writes nothing.
    ProposalOf {
        proposal: u64,
        principal: Principal,
    },
    /// Each proposal whose admission is held for the app's approver and not answered yet (S-EVOLVE-06), for the holder
    /// of the app's approver grant, who alone answers one (`AnswerHold`): anyone else is refused as one that is not its
    /// answerer. It writes nothing.
    Holds {
        principal: Principal,
    },
    /// The latest proposal this principal journaled under any of these keys of its own, a request's keys for its first
    /// proposal and each it made again after an admission ended unknown (S-COMMIT-03): a request that finds the pointer at its own bundle hears which proposal its earlier try
    /// made, and one that finds a bundle another request deployed hears that it made none (decision 190, DST-FINDINGS
    /// 277). Only a commit under one of the caller's own keys, by the same principal, answers, so no caller learns of
    /// another's proposal through it. It writes nothing.
    ProposedUnder {
        principal: Principal,
        keys: Vec<String>,
    },
    /// Decide this change of the app, which the tenant's platform log makes (C1): its rename, its delete or a vault key's
    /// write. A permitted one is journaled here, and the platform carries it to that log naming this position. Holding an
    /// app (S-EVOLVE-15) is not built, so it is no change this takes yet.
    Change {
        change: AppChange,
        principal: Principal,
        key: String,
        /// For a vault key's write, the user of a per-user key, if it is one.
        user: Option<OpaqueId>,
    },
}

/// A part of the app as a control request holds it: the IR's one byte for it.
fn put_part(part: AppPart, out: &mut Vec<u8>) {
    out.push(part.tag());
}

fn read_part(reader: &mut Reader<'_>) -> Result<AppPart, MachineError> {
    AppPart::of_tag(reader.byte()?).ok_or_else(|| {
        InputError::Malformed {
            reading: "a part of the app",
        }
        .into()
    })
}

impl ControlRequest {
    /// Whether this only reads the control actor's log and commits nothing: its pointer, its grants, a proposal's
    /// admission or a deploy's answer. The control actor's own dispatch splits by it (`Control::run`), and what a
    /// request asks of its actor is said by it too ([`crate::asks::Asks::of`]).
    #[must_use]
    pub const fn only_reads(&self) -> bool {
        matches!(
            self,
            Self::Pointer
                | Self::Adopted
                | Self::Grants
                | Self::AdmissionOf { .. }
                | Self::AnswerOf { .. }
                | Self::MayRead { .. }
                | Self::MayPropose { .. }
                | Self::ProposalOf { .. }
                | Self::Holds { .. }
                | Self::ProposedUnder { .. }
        )
    }

    /// Whether what this asks may be decided by the policy of the version the pointer names, which only a control
    /// actor's holder has the door of: on an actor with no files it goes to the actor, which has one.
    #[must_use]
    pub const fn may_ask_the_door(&self) -> bool {
        matches!(
            self,
            Self::MayRead { .. }
                | Self::MayPropose { .. }
                | Self::ProposalOf { .. }
                | Self::Propose { .. }
                | Self::Deploy { .. }
                | Self::Give { .. }
                | Self::Take { .. }
                | Self::Change { .. }
        )
    }

    /// The key a caller's write of this goes under, as the caller sent it, which the control actor refuses `NoKey`
    /// unless it is one it takes (S-COMMIT-03): none for a read, and none for what no caller's key settles, an
    /// admission's end or an ask for a decision. The control actor's dispatch hands each write this key.
    #[must_use]
    pub fn callers_key(&self) -> Option<&str> {
        match self {
            Self::Propose { key, .. }
            | Self::AnswerHold { key, .. }
            | Self::Deploy { key, .. }
            | Self::RecordMaker { key, .. }
            | Self::Change { key, .. }
            | Self::Give { key, .. }
            | Self::Take { key, .. } => Some(key),
            Self::EndAdmission { .. }
            | Self::AskDecision { .. }
            | Self::Pointer
            | Self::Adopted
            | Self::Grants
            | Self::AdmissionOf { .. }
            | Self::AnswerOf { .. }
            | Self::MayRead { .. }
            | Self::MayPropose { .. }
            | Self::ProposalOf { .. }
            | Self::Holds { .. }
            | Self::ProposedUnder { .. } => None,
        }
    }

    /// What the commit at this position of a tenant's log, which made an app for this person, asks of its control
    /// actor: that person is its maker (S-POLICY-09, B1). However often it comes it is one move, under the key the
    /// commit's position gives.
    pub fn maker(position: u64, maker: OpaqueId) -> Result<Self, MachineError> {
        Ok(Self::RecordMaker {
            maker,
            principal: platform_principal()?,
            key: news_key(position),
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'c'];
        match self {
            Self::Propose {
                bundle,
                parent,
                principal,
                key,
                source,
            } => {
                out.push(b'p');
                put_text(bundle, &mut out)?;
                put_text(parent, &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
                put_source(source.as_deref(), &mut out)?;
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
            Self::AnswerHold {
                proposal,
                bundle,
                principal,
                key,
            } => {
                out.push(b'r');
                write_u64(*proposal, &mut out);
                put_text(bundle, &mut out)?;
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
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
            Self::Adopted => out.push(b'b'),
            Self::Grants => out.push(b'h'),
            Self::RecordMaker { maker, principal, key } => {
                out.push(b'o');
                write_value(&Value::User(maker.clone()), &mut out)?;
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
            Self::MayRead { part, principal } => {
                out.push(b'm');
                put_part(*part, &mut out);
                write_value(&Value::Principal(principal.clone()), &mut out)?;
            }
            Self::MayPropose { principal, key } => {
                out.push(b'v');
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
            }
            Self::ProposalOf { proposal, principal } => {
                out.push(b'q');
                write_u64(*proposal, &mut out);
                write_value(&Value::Principal(principal.clone()), &mut out)?;
            }
            Self::Holds { principal } => {
                out.push(b'f');
                write_value(&Value::Principal(principal.clone()), &mut out)?;
            }
            Self::ProposedUnder { principal, keys } => {
                out.push(b'y');
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                let count = u64::try_from(keys.len()).map_err(|_| InputError::Malformed {
                    reading: "a request's keys",
                })?;
                write_u64(count, &mut out);
                for key in keys {
                    put_text(key, &mut out)?;
                }
            }
            Self::Change {
                change,
                principal,
                key,
                user,
            } => {
                out.push(b'z');
                out.push(change.tag());
                write_value(&Value::Principal(principal.clone()), &mut out)?;
                put_text(key, &mut out)?;
                write_optional(user.clone().map(Value::User).as_ref(), &mut out)?;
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
                source: read_source(&mut reader)?,
            },
            b'e' => Self::EndAdmission {
                proposal: reader.number()?,
                verdict: reader.text()?,
            },
            b'a' => Self::AdmissionOf {
                proposal: reader.number()?,
            },
            b'r' => Self::AnswerHold {
                proposal: reader.number()?,
                bundle: reader.text()?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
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
            b'b' => Self::Adopted,
            b'h' => Self::Grants,
            b'o' => Self::RecordMaker {
                maker: user(&mut reader)?,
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
            b'k' => Self::AskDecision {
                asked: Asked::read(&mut reader)?,
                record: reader.id()?,
                principal: principal(&mut reader)?,
            },
            b'm' => Self::MayRead {
                part: read_part(&mut reader)?,
                principal: principal(&mut reader)?,
            },
            b'v' => Self::MayPropose {
                principal: principal(&mut reader)?,
                key: reader.text()?,
            },
            b'q' => Self::ProposalOf {
                proposal: reader.number()?,
                principal: principal(&mut reader)?,
            },
            b'f' => Self::Holds {
                principal: principal(&mut reader)?,
            },
            b'y' => {
                let principal = principal(&mut reader)?;
                // More keys than one request has are no request's.
                let count = reader.number()?;
                if count > proposal_keys_of_one_request() {
                    return Err(malformed("a request's keys"));
                }
                let mut keys = Vec::new();
                for _ in 0..count {
                    keys.push(reader.text()?);
                }
                Self::ProposedUnder { principal, keys }
            }
            b'z' => Self::Change {
                change: AppChange::of_tag(reader.byte()?).ok_or_else(|| malformed("a change of the app"))?,
                principal: principal(&mut reader)?,
                key: reader.text()?,
                user: match read_optional(&mut reader)? {
                    None => None,
                    Some(Value::User(user)) => Some(user),
                    Some(_) => return Err(malformed("a vault key's user")),
                },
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
    /// Its verdict holds the bundle back for the app's approver, not answered yet (S-EVOLVE-06): admitted once it is.
    Held,
    /// It began, and its end will never come: a start with no end, which refuses the proposal.
    Unknown,
}

/// Why a control actor refused a request. It changed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlRefusal {
    /// This caller may not ask this.
    Caller,
    /// The policy of the version the pointer names does not let this caller do this (S-POLICY-09).
    PolicyRefused,
    /// That policy could not decide, which is never a permit (S-AUTH-11).
    Undecided,
    /// The log holds no proposal at that position.
    NoSuchProposal,
    /// That proposal's admission has not ended by admitting its bundle.
    NotAdmitted,
    /// That bundle's modules are not compiled on this host.
    NotCompiled,
    /// No rule gives this now (decision 191 (l)): it stays only for the frozen scenarios that name it, and goes with them
    /// (run/unit-notes/new-dst-design.md's deletion row).
    NotAnOwner,
    /// No rule gives this now, as [`Self::NotAnOwner`].
    LastOwner,
    /// The platform records an app's maker once (S-POLICY-09).
    HasMaker,
    /// That person was erased, and no one acts as that id again (S-POLICY-09).
    Erased,
    /// The log holds no such grant.
    NoSuchGrant,
    /// What this grant gives or how far it reaches can't be: a role or group the bundle does not declare, an ownership,
    /// which no app gives any more (decision 191 (l)), or an expiry or budget of the wrong type (S-POLICY-03).
    BadGrant,
    /// The content named is not what that proposal would put live (S-POLICY-05).
    NotThatContent,
    /// This key is empty or too long to dedup a move by (S-COMMIT-03).
    NoKey,
    /// That key already names another move on this actor: of another kind, by another caller or of something else.
    KeyConflict,
    /// What it names as a bundle or a parent is no bundle's hash.
    NotABundle,
    /// Its holder holds this grant already, as given, so giving it changes nothing (S-POLICY-03, decision 157).
    NoChange,
    /// What it names as the ref its app source pinned it from names no whole commit id, or is not `kind locator path id`
    /// (decision 190).
    NotASource,
    /// That proposal's version is not held back for this answer: it was never held, it was admitted or refused, or
    /// this hold was answered (S-EVOLVE-06).
    NotHeld,
    /// No one answers a request they made, or one an agent acting for them made, nor does an agent acting for the same
    /// person (S-POLICY-05).
    OwnRequest,
    /// This caller is not who answers this hold: for the approver's, the holder of the app's approver grant
    /// (S-POLICY-10).
    NotItsAnswerer,
    /// The machine could not do this.
    CouldNotRun { why: String },
}

/// What a control actor answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlReply {
    /// The proposal is journaled at this position, and its admission has begun.
    Proposed { position: u64 },
    /// Where that proposal's admission stands, and the ref its app source pinned it from, if one did.
    Admission {
        outcome: AdmissionOutcome,
        source: Option<String>,
    },
    /// The move is in the log at this position. A deploy is not answered yet.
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
    /// Each grant the log holds, from the first position it does not hold yet back.
    Grants { position: u64, grants: Vec<Grant> },
    /// Each proposal held for the approver and not answered yet, in the order they were journaled.
    Holds { holds: Vec<HeldProposal> },
    /// The policy of the version the pointer names lets this caller do what it asked.
    Permitted,
    /// It did not happen.
    Refused { reason: ControlRefusal },
}

impl ControlRefusal {
    fn write(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Caller => out.push(b'c'),
            Self::PolicyRefused => out.push(b'p'),
            Self::Undecided => out.push(b'u'),
            Self::NoSuchProposal => out.push(b'n'),
            Self::NotAdmitted => out.push(b'a'),
            Self::NotCompiled => out.push(b'm'),
            Self::NotAnOwner => out.push(b'o'),
            Self::LastOwner => out.push(b'l'),
            Self::HasMaker => out.push(b'w'),
            Self::Erased => out.push(b'e'),
            Self::NoSuchGrant => out.push(b'g'),
            Self::BadGrant => out.push(b'b'),
            Self::NotThatContent => out.push(b't'),
            Self::NoKey => out.push(b'y'),
            Self::KeyConflict => out.push(b'k'),
            Self::NotABundle => out.push(b'h'),
            Self::NoChange => out.push(b'd'),
            Self::NotASource => out.push(b's'),
            Self::NotHeld => out.push(b'j'),
            Self::OwnRequest => out.push(b'i'),
            Self::NotItsAnswerer => out.push(b'r'),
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
            b'p' => Self::PolicyRefused,
            b'u' => Self::Undecided,
            b'n' => Self::NoSuchProposal,
            b'a' => Self::NotAdmitted,
            b'm' => Self::NotCompiled,
            b'o' => Self::NotAnOwner,
            b'l' => Self::LastOwner,
            b'w' => Self::HasMaker,
            b'e' => Self::Erased,
            b'g' => Self::NoSuchGrant,
            b'b' => Self::BadGrant,
            b't' => Self::NotThatContent,
            b'y' => Self::NoKey,
            b'k' => Self::KeyConflict,
            b'h' => Self::NotABundle,
            b'd' => Self::NoChange,
            b's' => Self::NotASource,
            b'j' => Self::NotHeld,
            b'i' => Self::OwnRequest,
            b'r' => Self::NotItsAnswerer,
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
            Self::Held => out.push(b'h'),
            Self::Unknown => out.push(b'u'),
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'r' => Self::Running,
            b'a' => Self::Admitted,
            b'x' => Self::Refused { why: reader.text()? },
            b'h' => Self::Held,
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
            Self::Admission { outcome, source } => {
                out.push(b'a');
                outcome.write(&mut out)?;
                put_source(source.as_deref(), &mut out)?;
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
            Self::Grants { position, grants } => {
                out.push(b'h');
                write_u64(*position, &mut out);
                put_list(grants, &mut out, |grant, out| grant.write(out))?;
            }
            Self::Holds { holds } => {
                out.push(b'l');
                put_list(holds, &mut out, |held, out| held.write(out))?;
            }
            Self::Refused { reason } => {
                out.push(b'r');
                reason.write(&mut out)?;
            }
            Self::Permitted => out.push(b'y'),
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        Ok(Self::read_naming_its_head(bytes)?.0)
    }

    /// Where this log stands in this reply, if it says (S-LOG-07).
    pub fn head_named(bytes: &[u8]) -> Result<Option<HeadNamed>, MachineError> {
        Ok(Self::read_naming_its_head(bytes)?.1)
    }

    fn read_naming_its_head(bytes: &[u8]) -> Result<(Self, Option<HeadNamed>), MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'p' => Self::Proposed {
                position: reader.number()?,
            },
            b'a' => Self::Admission {
                outcome: AdmissionOutcome::read(&mut reader)?,
                source: read_source(&mut reader)?,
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
            b'h' => {
                let position = reader.number()?;
                let mut grants = Vec::new();
                for _ in 0..reader.number()? {
                    grants.push(Grant::read(&mut reader)?);
                }
                Self::Grants { position, grants }
            }
            b'l' => {
                let mut holds = Vec::new();
                for _ in 0..reader.number()? {
                    holds.push(HeldProposal::read(&mut reader)?);
                }
                Self::Holds { holds }
            }
            b'r' => Self::Refused {
                reason: ControlRefusal::read(&mut reader)?,
            },
            b'y' => Self::Permitted,
            _ => {
                return Err(InputError::Malformed {
                    reading: "a control reply's form",
                }
                .into());
            }
        };
        let head = head_named_after(&mut reader)?;
        Ok((reply, head))
    }
}

/// A proposal held for the app's approver (S-EVOLVE-06), as [`ControlRequest::Holds`] answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldProposal {
    /// The position of the control actor's log that journaled it, which an answer names.
    pub proposal: u64,
    /// The bundle's hash, in lower-case hex, which an answer names too.
    pub bundle: String,
    /// The hash of the version it was checked against, in lower-case hex, or empty for an app's first.
    pub parent: String,
    /// Who proposed it.
    pub proposer: Principal,
    /// When it was journaled: its first row's commit time.
    pub at: Time,
}

impl HeldProposal {
    fn write(&self, out: &mut Vec<u8>) -> Result<(), MachineError> {
        write_u64(self.proposal, out);
        put_text(&self.bundle, out)?;
        put_text(&self.parent, out)?;
        write_value(&Value::Principal(self.proposer.clone()), out)?;
        write_value(&Value::Time(self.at.clone()), out)?;
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, MachineError> {
        let proposal = reader.number()?;
        let bundle = reader.text()?;
        let parent = reader.text()?;
        let Value::Principal(proposer) = read_value(reader)? else {
            return Err(InputError::Malformed {
                reading: "who proposed a held proposal",
            }
            .into());
        };
        let Value::Time(at) = read_value(reader)? else {
            return Err(InputError::Malformed {
                reading: "when a held proposal was journaled",
            }
            .into());
        };
        Ok(Self {
            proposal,
            bundle,
            parent,
            proposer,
            at,
        })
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
pub(crate) const PROPOSAL: &str = "Proposal";
/// What holds a move of the pointer in the log.
pub(crate) const POINTER: &str = "Pointer";
const PROPOSE: &str = "Propose";
const END_ADMISSION: &str = "EndAdmission";
const DEPLOY: &str = "Deploy";
pub(crate) const BUNDLE: &str = "bundle";
pub(crate) const PARENT: &str = "parent";
/// The ref a proposal's app source pinned its bundle from (decision 190).
pub(crate) const SOURCE: &str = "source";
pub(crate) const HOLDER_EPOCH: &str = "holder_epoch";
pub(crate) const REFUSED_WHY: &str = "refused_why";
pub(crate) const ADMITTED: &str = "admitted";
/// A held proposal's row says this, true, as an admitted one's says `ADMITTED`.
pub(crate) const HELD: &str = "held";
const ANSWER_HOLD: &str = "AnswerHold";
/// What holds a grant given or taken in the log, and an erased person.
pub(crate) const GRANT: &str = "Grant";
pub(crate) const ERASED: &str = "Erased";
const RECORD_MAKER: &str = "RecordMaker";
const CHANGE: &str = "Change";
/// What holds a change of the app this log decided, which the tenant's log makes (C1).
pub(crate) const DECIDED: &str = "Decided";
pub(crate) const WHAT: &str = "change";
/// What holds the person who made the app (S-POLICY-09).
pub(crate) const MAKER: &str = "Maker";
const GIVE: &str = "Give";
const TAKE: &str = "Take";
pub(crate) const HOLDER: &str = "holder";
pub(crate) const SCOPE: &str = "scope";
pub(crate) const EXPIRY: &str = "expiry";
pub(crate) const USES: &str = "budget";
pub(crate) const TAKEN: &str = "taken";
pub(crate) const PERSON: &str = "person";
/// What a grant gives, as a row holds it: the one of these it has.
pub(crate) const GROUP: &str = "group";
pub(crate) const ROLE: &str = "role";
pub(crate) const CLASS: &str = "class";
pub(crate) const KEY_OF_MODULE: &str = "key_of_module";
pub(crate) const KEY_FOR_DESTINATION: &str = "key_for_destination";
pub(crate) const OWNERSHIP: &str = "ownership";
pub(crate) const APPROVER: &str = "approver";
/// What holds a pending decision in the log.
pub(crate) const PENDING_DECISION: &str = "PendingDecision";
const ASK_DECISION: &str = "AskDecision";
pub(crate) const ASKED_MOVE: &str = "asked_move";
pub(crate) const ASKED_READ: &str = "asked_read";
pub(crate) const ASKED_OF: &str = "asked_of";

fn put_source(source: Option<&str>, out: &mut Vec<u8>) -> Result<(), InputError> {
    write_optional(source.map(|source| Value::Text(source.into())).as_ref(), out)
}

fn read_source(reader: &mut Reader<'_>) -> Result<Option<String>, InputError> {
    match read_optional(reader)? {
        None => Ok(None),
        Some(Value::Text(source)) => Ok(Some(source.to_string())),
        Some(_) => Err(InputError::Malformed {
            reading: "a proposal's source",
        }),
    }
}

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

/// One grant as a control actor's log holds it (S-POLICY-03): who holds it, what it gives, how far it reaches, and who
/// gave it where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub holder: OpaqueId,
    pub gives: Grantable,
    pub scope: Option<Value>,
    pub expiry: Option<Value>,
    pub budget: Option<Value>,
    pub given_by: Principal,
    pub given_at: u64,
}

impl Grant {
    fn write(&self, out: &mut Vec<u8>) -> Result<(), MachineError> {
        write_value(&Value::User(self.holder.clone()), out)?;
        write_grantable(&self.gives, out)?;
        write_optional(self.scope.as_ref(), out)?;
        write_optional(self.expiry.as_ref(), out)?;
        write_optional(self.budget.as_ref(), out)?;
        write_value(&Value::Principal(self.given_by.clone()), out)?;
        write_u64(self.given_at, out);
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, MachineError> {
        let asked = GrantAsked::read(reader)?;
        let Value::Principal(given_by) = read_value(reader)? else {
            return Err(InputError::Malformed {
                reading: "who gave a grant",
            }
            .into());
        };
        Ok(Self {
            holder: asked.holder,
            gives: asked.gives,
            scope: asked.scope,
            expiry: asked.expiry,
            budget: asked.budget,
            given_by,
            given_at: reader.number()?,
        })
    }

    /// Does this grant reach the whole app, with nothing to count? Nothing yet reads a scope short of the app or claims a
    /// use of a budget (S-POLICY-04), so a grant with either gives nothing here, and no one holds more than it says.
    const fn reads_whole(&self) -> bool {
        self.scope.is_none() && self.budget.is_none()
    }

    fn ended_at(&self, now: &Time) -> bool {
        matches!(&self.expiry, Some(Value::Time(ends)) if *ends <= *now)
    }

    fn held(&self) -> HeldGrant {
        HeldGrant {
            holder: self.holder.clone(),
            gives: self.gives.clone(),
        }
    }
}

/// What a grant's row gives.
fn gives_in(fields: &BTreeMap<Name, Value>) -> Option<Grantable> {
    let named = |word: &str| text_of(fields, word).and_then(|text| Name::parse(&text).ok());
    if let Some(group) = named(GROUP) {
        return Some(Grantable::Group(GroupRef(group)));
    }
    if let Some(role) = named(ROLE) {
        return Some(Grantable::Role(RoleRef(role)));
    }
    if let Some(class) = named(CLASS) {
        return Some(Grantable::ConsequenceClass(class));
    }
    if let (Some(module), Some(destination)) = (named(KEY_OF_MODULE), named(KEY_FOR_DESTINATION)) {
        return Some(Grantable::KeyUse { module, destination });
    }
    if field_in(fields, OWNERSHIP).is_some() {
        return Some(Grantable::Ownership);
    }
    field_in(fields, APPROVER).map(|_| Grantable::Approver)
}

fn user_of(fields: &BTreeMap<Name, Value>, word: &str) -> Option<OpaqueId> {
    match fields.get(&Name::parse(word).ok()?) {
        Some(Value::User(user)) => Some(user.clone()),
        _ => None,
    }
}

/// The row of this grant at this position, given or taken, if what it holds has a form a row can hold: a scope that
/// names one line of text, an expiry that is a time and a budget that is a number.
fn grant_row(at: u64, grant: &GrantAsked, taken: bool) -> Option<GrantRow> {
    let scope = match &grant.scope {
        None => None,
        Some(Value::Text(text)) => Some(OpaqueId::parse(text).ok()?),
        Some(_) => return None,
    };
    let expiry = match &grant.expiry {
        None => None,
        Some(Value::Time(Time(ends))) => Some(ends.clone()),
        Some(_) => return None,
    };
    let budget = match &grant.budget {
        None => None,
        Some(Value::Int(uses)) => Some(uses.clone()),
        Some(_) => return None,
    };
    let gives = match &grant.gives {
        Grantable::Group(GroupRef(group)) => GrantGives::Group(group.clone()),
        Grantable::Role(RoleRef(role)) => GrantGives::Role(role.clone()),
        Grantable::ConsequenceClass(class) => GrantGives::Class(class.clone()),
        Grantable::KeyUse { module, destination } => GrantGives::KeyUse {
            module: module.clone(),
            destination: destination.clone(),
        },
        Grantable::Ownership => GrantGives::Ownership,
        Grantable::Approver => GrantGives::Approver,
    };
    Some(GrantRow {
        at,
        holder: grant.holder.clone(),
        gives,
        scope,
        expiry,
        budget,
        taken,
    })
}

/// What the rows of a control actor's log say of who holds what, and who made the app.
#[derive(Default)]
struct Held {
    /// Each grant given and not taken, an erased person's included.
    grants: Vec<Grant>,
    erased: BTreeSet<OpaqueId>,
    maker: Option<OpaqueId>,
}

impl Held {
    fn of(log: &[CommitRecord]) -> Self {
        let mut held = Self::default();
        for commit in log {
            if let Some(person) = written_of(commit, ERASED).and_then(|row| user_of(&row.fields, PERSON)) {
                held.erased.insert(person);
            }
            if let Some(person) = written_of(commit, MAKER).and_then(|row| user_of(&row.fields, PERSON)) {
                held.maker.get_or_insert(person);
            }
            if let Some(row) = written_of(commit, GRANT) {
                held.apply(commit, row);
            }
        }
        held
    }

    fn apply(&mut self, commit: &CommitRecord, row: &WrittenRecord) {
        let word = |word: &str| Name::parse(word).ok().and_then(|word| row.fields.get(&word).cloned());
        let (Some(holder), Some(gives)) = (user_of(&row.fields, HOLDER), gives_in(&row.fields)) else {
            return;
        };
        let scope = word(SCOPE);
        if word(TAKEN).is_some() {
            self.grants
                .retain(|one| one.holder != holder || one.gives != gives || one.scope != scope);
            return;
        }
        self.grants.push(Grant {
            holder,
            gives,
            scope,
            expiry: word(EXPIRY),
            budget: word(USES),
            given_by: commit.principal.clone(),
            given_at: commit.position,
        });
    }

    /// Each grant that counts: no one acts as an erased person's id.
    fn live(self) -> Vec<Grant> {
        let erased = self.erased;
        let mut grants = self.grants;
        grants.retain(|one| !erased.contains(&one.holder));
        grants
    }
}

/// Each grant in force at the end of this control actor's log, in the order they were given: not taken, not held by
/// an erased person, and not past its expiry at the log's last commit (S-POLICY-03).
pub fn grants_in(log: &[CommitRecord]) -> Vec<Grant> {
    let mut grants = Held::of(log).live();
    if let Some(last) = log.last() {
        grants.retain(|one| !one.ended_at(&last.commit_time));
    }
    grants
}

/// What these grants, as a control actor's log holds them, give a move decided at this time (S-POLICY-04).
pub(crate) fn authority_at(grants: &[Grant], now: &Time) -> Authority {
    let gives = |one: &&Grant| one.reads_whole() && !one.ended_at(now);
    Authority::of(grants.iter().filter(gives).map(Grant::held).collect())
}

/// The key of what the commit at this position of a tenant's log tells a control actor.
fn news_key(position: u64) -> String {
    format!("platform/{position}")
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
    bundle: BundleHash,
    parent: Parent,
    outcome: AdmissionOutcome,
    source: Option<String>,
    /// Who proposed it: the principal of its first row's commit.
    proposer: Principal,
    /// When it was journaled: its first row's commit time.
    at: Time,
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
        let first = rows.next()?;
        let fields = &written_of(first, PROPOSAL)?.fields;
        // Its end, and each answer to a hold after it, which says what still waits, or that it is admitted.
        let ended = rows.next_back().and_then(|commit| written_of(commit, PROPOSAL));
        let outcome = match ended {
            Some(end) => match text_of(&end.fields, REFUSED_WHY) {
                Some(why) => AdmissionOutcome::Refused { why },
                None if end.fields.get(&name(HELD).ok()?) == Some(&Value::Bool(true)) => AdmissionOutcome::Held,
                None => AdmissionOutcome::Admitted,
            },
            None if fields.get(&name(HOLDER_EPOCH).ok()?) == Some(&epoch_value(epoch)) => AdmissionOutcome::Running,
            None => AdmissionOutcome::Unknown,
        };
        Some(Proposal {
            bundle: BundleHash::parse(&text_of(fields, BUNDLE)?)?,
            parent: Parent::parse(&text_of(fields, PARENT)?)?,
            outcome,
            source: text_of(fields, SOURCE),
            proposer: first.principal.clone(),
            at: first.commit_time.clone(),
        })
    }

    /// The position of what a caller's key already made, if it made this very move: this kind of move, by this caller,
    /// writing these fields of this record. A key that made anything else is a conflict (S-COMMIT-03), and a repeat of it
    /// must not hear of a commit that is not the one it asks for.
    fn repeat_of(
        &self,
        key: &CallerKey,
        (action, principal): (&str, &Principal),
        (record, fields): (&str, &[(&str, &str)]),
    ) -> Result<Option<u64>, ControlRefusal> {
        let key = CommitKey::of_caller(key);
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

/// Whether this caller may propose or deploy at all: a person or an agent acting for one, and never the platform
/// principal, an app or the anonymous caller (S-EVOLVE-01), whatever a statement says. Who among them may is the
/// policy's (S-POLICY-09).
fn may_change_the_app(principal: &Principal) -> bool {
    matches!(principal.kind(), CallerKind::Person | CallerKind::AgentForPerson)
}

/// What a control actor asks of the policy of the version its pointer names (S-POLICY-09). Its holder makes that version's
/// door as it makes any actor's ([`ByDoors`]). On an actor with no files there is none ([`NoDoor`]).
pub(crate) trait AsksTheDoor {
    fn part_readable(
        &self,
        bundle: &str,
        app: &App,
        serving_in: &ScopeHandle<AppScope>,
        request: &PartRequest,
    ) -> PolicyAnswer;
    fn change_permitted(
        &self,
        bundle: &str,
        app: &App,
        serving_in: &ScopeHandle<AppScope>,
        request: &ChangeRequest,
    ) -> PolicyAnswer;
}

/// The doors a holder makes, one for the version it is asked of.
pub(crate) struct ByDoors<'a, D>(pub(crate) &'a D);

impl<D: MakesDoors> AsksTheDoor for ByDoors<'_, D> {
    fn part_readable(
        &self,
        bundle: &str,
        app: &App,
        serving_in: &ScopeHandle<AppScope>,
        request: &PartRequest,
    ) -> PolicyAnswer {
        self.0.door_of_bundle(bundle, app, serving_in).part_readable(request)
    }

    fn change_permitted(
        &self,
        bundle: &str,
        app: &App,
        serving_in: &ScopeHandle<AppScope>,
        request: &ChangeRequest,
    ) -> PolicyAnswer {
        self.0.door_of_bundle(bundle, app, serving_in).change_permitted(request)
    }
}

/// On an actor with no files no door is to hand. What would ask one goes to the actor first
/// ([`ControlRequest::may_ask_the_door`]), and anything that asks this anyway is never permitted.
pub(crate) struct NoDoor;

impl AsksTheDoor for NoDoor {
    fn part_readable(
        &self,
        _bundle: &str,
        _app: &App,
        _serving_in: &ScopeHandle<AppScope>,
        _request: &PartRequest,
    ) -> PolicyAnswer {
        no_door()
    }

    fn change_permitted(
        &self,
        _bundle: &str,
        _app: &App,
        _serving_in: &ScopeHandle<AppScope>,
        _request: &ChangeRequest,
    ) -> PolicyAnswer {
        no_door()
    }
}

fn no_door() -> PolicyAnswer {
    PolicyAnswer::EngineError {
        why: String::from("no door on an actor with no files"),
    }
}

/// What the door said, as a control actor answers it: a refusal by the policy, or no decision at all.
fn refusal_of(answer: &PolicyAnswer) -> Option<ControlRefusal> {
    match answer {
        PolicyAnswer::Permit => None,
        PolicyAnswer::Refuse => Some(ControlRefusal::PolicyRefused),
        PolicyAnswer::EngineError { .. } => Some(ControlRefusal::Undecided),
    }
}

/// How a verdict record's text ends the admission of this bundle, by what a serving node does with a bundle (C-15):
/// refused, in the kernel's own words, since a commit holds the answer and no verdict's text; held back for what the
/// evolution step holds it back for the approver (S-EVOLVE-06); or admitted.
fn end_of_verdict(bundle: BundleHash, text: &str) -> Ended {
    let Some(record) = VerdictRecord::read(text) else {
        return Ended::Refused(RefusedWhy::NoVerdict);
    };
    let bundle = bundle.hex();
    if record.key.bundle != bundle {
        return Ended::Refused(RefusedWhy::OnAnotherBundle);
    }
    let held = record.held;
    match decide_load(&bundle, &THIS_RELEASE, &[record]) {
        Load::Serve { .. } if held => Ended::Held,
        Load::Serve { .. } => Ended::Admitted,
        Load::Refused => Ended::Refused(RefusedWhy::DoesNotAdmit),
    }
}

/// A position as it stands on a node's board.
pub fn position_on_board(row: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(row.try_into().ok()?))
}

/// What one request of a control actor reads and writes under.
struct Control<'a, G, A> {
    log: ControlLog,
    head: Serving,
    holds: &'a NodeHolds,
    /// What its node can find of this app's bundles, and that app's handle, if a host minted one.
    given: &'a G,
    /// This actor's own machine, whose table it reads for the bundle that machine serves before what its node can find.
    own: Option<&'a MoveMachine>,
    app: Option<ScopeHandle<AppScope>>,
    /// More than one bundle can serve this app on this node, so its actors follow the pointer.
    follows: bool,
    /// What decides by the policy of the version the pointer names.
    asks: &'a A,
}

impl<G: FindsTables, A: AsksTheDoor> Control<'_, G, A> {
    /// The loaded bundle of this app: its own machine's when it serves that bundle, else what its node finds.
    fn loaded_of(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Result<LoadedBundle, BundleUnreadable>> {
        match self.own {
            Some(own) if own.serving().bundle == bundle => Some(Ok(own.loaded().clone())),
            Some(_) | None => self.given.loaded_of(app, bundle),
        }
    }

    /// One move of this log, under what the pointer names now.
    fn append(
        &self,
        position: u64,
        request: &MoveRequest,
        cause: Cause,
        fact: Fact,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let last_time = self.log.commits.last().map(|last| &last.commit_time);
        let commit_time = commit_time_after(last_time, txn.now());
        append_fact_move(request, cause, &self.head, position, commit_time, &[fact], txn)
    }

    fn caller_request(action: Name, principal: &Principal, key: &str) -> Result<MoveRequest, MachineError> {
        Ok(MoveRequest {
            set: kernel_set()?,
            action,
            record: OpaqueId::parse(CONTROL_ACTOR)?,
            input: Vec::new(),
            principal: principal.clone(),
            key: String::from(key),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
        })
    }

    /// A proposal of this bundle over this parent, pinned from this source if an app source pinned it (decision 190).
    fn propose(
        &self,
        position: u64,
        (bundle, parent, source): (&str, &str, Option<&str>),
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        if !may_change_the_app(principal) {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::Caller,
            });
        }
        let (Some(hash), Some(built_on)) = (BundleHash::parse(bundle), Parent::parse(parent)) else {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::NotABundle,
            });
        };
        let pinned = match source.map(PinnedSource::parse) {
            None => None,
            Some(Some(pinned)) => Some(pinned),
            Some(None) => {
                return Ok(ControlReply::Refused {
                    reason: ControlRefusal::NotASource,
                });
            }
        };
        let Some(typed_key) = CallerKey::parse(key) else {
            return Ok(ControlReply::Refused {
                reason: ControlRefusal::NoKey,
            });
        };
        let mut this_move = Vec::from([(BUNDLE, bundle), (PARENT, parent)]);
        this_move.extend(source.map(|source| (SOURCE, source)));
        let repeat = self
            .log
            .repeat_of(&typed_key, (PROPOSE, principal), (PROPOSAL, &this_move));
        if let Ok(Some(position)) = repeat {
            return Ok(ControlReply::Proposed { position });
        }
        if let Err(reason) = self.may_change(AppChange::Propose, principal, &self.decided_at(txn)) {
            return Ok(ControlReply::Refused { reason });
        }
        if let Err(reason) = repeat {
            return Ok(ControlReply::Refused { reason });
        }
        let fact = Fact::Proposal {
            at: position,
            bundle: hash,
            parent: built_on,
            holder_epoch: txn.epoch(),
            source: pinned,
        };
        let request = Self::caller_request(name(PROPOSE)?, principal, key)?;
        self.append(position, &request, Cause::Request, fact, txn)?;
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
            return Ok(ControlReply::Admission {
                outcome: asked.outcome,
                source: asked.source,
            });
        }
        let ended = end_of_verdict(asked.bundle, verdict);
        let outcome = match ended {
            Ended::Refused(why) => AdmissionOutcome::Refused { why: why.text() },
            Ended::Admitted => AdmissionOutcome::Admitted,
            Ended::Held => AdmissionOutcome::Held,
        };
        let fact = Fact::AdmissionEnded { proposal, ended };
        let request = MoveRequest {
            action: name(END_ADMISSION)?,
            key: format!("admission/{proposal}"),
            ..kernel_request(Vec::new())?
        };
        self.append(position, &request, Cause::EffectAnswer, fact, txn)?;
        Ok(ControlReply::Admission {
            outcome,
            source: asked.source,
        })
    }

    /// Whether this principal's own id holds the app's approver grant now: who answers a hold, and who alone reads
    /// which wait.
    fn is_its_approver(&self, principal: &Principal, txn: &impl Txn) -> bool {
        let approves =
            |grant: &HeldGrant| grant.holder == *principal.id() && matches!(grant.gives, Grantable::Approver);
        self.authority(&self.decided_at(txn)).grants.iter().any(approves)
    }

    /// An answer to a hold on this proposal's version (S-EVOLVE-06, S-POLICY-05, S-POLICY-10), journaled once under its
    /// caller's key: by the app's approver, never by the proposer or an agent acting for the same person, and only for
    /// the bundle the proposal names, so it approves exactly that content. The proposal is then admitted, and its deploy
    /// goes on as any admitted proposal's does.
    fn answer_hold(
        &self,
        position: u64,
        (proposal, bundle): (u64, &str),
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let refused = |reason| Ok(ControlReply::Refused { reason });
        if !may_change_the_app(principal) {
            return refused(ControlRefusal::Caller);
        }
        let input = alloc::vec![
            (String::from(PROPOSAL), epoch_value(proposal)),
            (String::from(BUNDLE), Value::Text(bundle.into())),
        ];
        let request = Self::asked(name(ANSWER_HOLD)?, input, principal, key)?;
        if let Some(known) = self.known_key(&request)? {
            return Ok(known);
        }
        let Some(asked) = self.log.proposal(proposal, txn.epoch()) else {
            return refused(ControlRefusal::NoSuchProposal);
        };
        if asked.bundle.hex() != bundle {
            return refused(ControlRefusal::NotThatContent);
        }
        let AdmissionOutcome::Held = asked.outcome else {
            return refused(ControlRefusal::NotHeld);
        };
        let own = holds_the_grants_of(principal).is_some_and(|who| holds_the_grants_of(&asked.proposer) == Some(who));
        if own || principal.id() == asked.proposer.id() {
            return refused(ControlRefusal::OwnRequest);
        }
        // The approver's answerer: the holder of a live approver grant, by its own id (S-POLICY-10).
        if !self.is_its_approver(principal, txn) {
            return refused(ControlRefusal::NotItsAnswerer);
        }
        // Its row says the proposal is admitted, as its admission's end does.
        let fact = Fact::AdmissionEnded {
            proposal,
            ended: Ended::Admitted,
        };
        self.append(position, &request, Cause::Request, fact, txn)?;
        Ok(ControlReply::Committed { position })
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
        let Some(typed_key) = CallerKey::parse(key) else {
            return refused(ControlRefusal::NoKey);
        };
        let asked = self.log.proposal(proposal, txn.epoch());
        let bundle_asked = asked.as_ref().map_or_else(String::new, |one| one.bundle.hex());
        let repeat = self.log.repeat_of(
            &typed_key,
            (DEPLOY, principal),
            (POINTER, &[(BUNDLE, bundle_asked.as_str())]),
        );
        if let Ok(Some(position)) = repeat {
            return Ok(ControlReply::Committed { position });
        }
        if let Err(reason) = self.may_change(AppChange::Deploy, principal, &self.decided_at(txn)) {
            return refused(reason);
        }
        if let Err(reason) = repeat {
            return refused(reason);
        }
        let Some(asked) = asked else {
            return refused(ControlRefusal::NoSuchProposal);
        };
        if asked.outcome != AdmissionOutcome::Admitted {
            return refused(ControlRefusal::NotAdmitted);
        }
        if !self.holds.compiled.contains(&bundle_asked) && !self.can_load(&bundle_asked) {
            return refused(ControlRefusal::NotCompiled);
        }
        if self.head.bundle != asked.parent.text() {
            return Ok(ControlReply::Conflict {
                head: self.head.bundle.clone(),
                parent: asked.parent.text(),
            });
        }
        let fact = Fact::Pointer {
            bundle: asked.bundle,
            parent: asked.parent,
        };
        let request = Self::caller_request(name(DEPLOY)?, principal, key)?;
        self.append(position, &request, Cause::Request, fact, txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// Whether this caller may make this change of the app, decided at this time (S-POLICY-09): what the policy of the
    /// version the pointer names, with the library's built-in statements under it, permits it under this log's grants.
    /// While the app serves no bundle it has no policy, and only its maker, or an agent acting for its maker (whose
    /// grants it holds, decision 134), proposes and deploys its first bundle (B1); no one else changes anything.
    fn may_change(&self, change: AppChange, principal: &Principal, now: &Time) -> Result<(), ControlRefusal> {
        self.may_change_as(change, principal, now, false)
    }

    /// The same, saying whether this is a person's write of their own per-user vault key, which the library's built-ins
    /// permit unless the app's policy forbids it (S-POLICY-09).
    fn may_change_as(
        &self,
        change: AppChange,
        principal: &Principal,
        now: &Time,
        own_key: bool,
    ) -> Result<(), ControlRefusal> {
        let Some((table, serving_in)) = self.served()? else {
            let first_bundle = matches!(change, AppChange::Propose | AppChange::Deploy);
            let maker = self.maker().filter(|maker| !self.is_erased(maker));
            let by_maker = maker.is_some_and(|maker| holds_the_grants_of(principal) == Some(&maker));
            return if first_bundle && by_maker {
                Ok(())
            } else {
                Err(ControlRefusal::PolicyRefused)
            };
        };
        let request = ChangeRequest::for_change(principal, Cause::Request, now.clone(), change, &self.authority(now));
        let request = if own_key { request.of_own_key() } else { request };
        refusal_of(
            &self
                .asks
                .change_permitted(&self.head.bundle, table.app(), serving_in, &request),
        )
        .map_or(Ok(()), Err)
    }

    /// The person who made the app, as the platform recorded them from its create-app commit.
    fn maker(&self) -> Option<OpaqueId> {
        Held::of(&self.log.commits).maker
    }

    fn is_erased(&self, person: &OpaqueId) -> bool {
        Held::of(&self.log.commits).erased.contains(person)
    }

    /// A move a caller asks with these params, under the key it came with.
    fn asked(
        move_name: Name,
        input: Vec<(String, Value)>,
        principal: &Principal,
        key: &str,
    ) -> Result<MoveRequest, MachineError> {
        Ok(MoveRequest {
            input,
            ..Self::caller_request(move_name, principal, key)?
        })
    }

    /// What a caller's key already comes to: its first receipt if it asks the same thing, and otherwise a refusal, or
    /// nothing if this key is new and will do (S-COMMIT-03).
    fn made_under(&self, key: &str, principal: &Principal) -> bool {
        CallerKey::parse(key).is_some_and(|typed| {
            let key = CommitKey::of_caller(&typed);
            self.log
                .commits
                .iter()
                .any(|commit| commit.key == key && commit.principal == *principal)
        })
    }

    /// The latest proposal this principal journaled under one of these keys of its own
    /// ([`ControlRequest::ProposedUnder`]), or that it journaled none.
    fn proposed_under(&self, principal: &Principal, keys: &[String]) -> ControlReply {
        let keys: Vec<CommitKey> = keys
            .iter()
            .filter_map(|key| CallerKey::parse(key))
            .map(|key| CommitKey::of_caller(&key))
            .collect();
        let own = self.log.commits.iter().filter(|commit| {
            commit.action.as_str() == PROPOSE && commit.principal == *principal && keys.contains(&commit.key)
        });
        own.map(|commit| commit.position).max().map_or(
            ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            },
            |position| ControlReply::Proposed { position },
        )
    }

    fn known_key(&self, asked: &MoveRequest) -> Result<Option<ControlReply>, MachineError> {
        let refused = |reason| Ok(Some(ControlReply::Refused { reason }));
        let Some(typed_key) = CallerKey::parse(&asked.key) else {
            return refused(ControlRefusal::NoKey);
        };
        let key = CommitKey::of_caller(&typed_key);
        let Some(made) = self.log.commits.iter().find(|commit| commit.key == key) else {
            return Ok(None);
        };
        // The request its commit stores, so its digest is the one that commit holds.
        let digest = move_digest(asked)?;
        let same = fingerprint(&asked.action, &digest, &asked.principal)?
            == fingerprint(&made.action, &made.params_digest, &made.principal)?;
        if same {
            Ok(Some(ControlReply::Committed {
                position: made.position,
            }))
        } else {
            refused(ControlRefusal::KeyConflict)
        }
    }

    /// One move only the platform makes, at this position, writing these fields into a row of this record, under a key no
    /// caller can send, so a caller's own key can't stand in its way (S-POLICY-09).
    fn platform_move(
        &self,
        position: u64,
        move_name: Name,
        fact: Fact,
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let request = Self::caller_request(move_name, principal, key)?;
        self.append(position, &request, Cause::Message, fact, txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// What a key the platform came with already comes to.
    fn known_news(
        &self,
        move_name: &Name,
        row: &str,
        fields: &BTreeMap<Name, Value>,
        key: &str,
    ) -> Option<ControlReply> {
        let key = CommitKey::Kernel(String::from(key).into_bytes());
        let made = self.log.commits.iter().find(|commit| commit.key == key)?;
        let same = made.action == *move_name && written_of(made, row).is_some_and(|one| one.fields == *fields);
        Some(if same {
            ControlReply::Committed {
                position: made.position,
            }
        } else {
            ControlReply::Refused {
                reason: ControlRefusal::KeyConflict,
            }
        })
    }

    /// The platform records who made the app, from its create-app commit, once (S-POLICY-09, S-TENANT-09).
    fn record_maker(
        &self,
        position: u64,
        maker: &OpaqueId,
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let refused = |reason| Ok(ControlReply::Refused { reason });
        if principal.kind() != CallerKind::Platform {
            return refused(ControlRefusal::Caller);
        }
        let fact = Fact::Maker {
            at: position,
            person: maker.clone(),
        };
        let (_, _, fields) = fact.parts()?;
        let move_name = name(RECORD_MAKER)?;
        if let Some(known) = self.known_news(&move_name, MAKER, &fields, key) {
            return Ok(known);
        }
        if self.is_erased(maker) {
            return refused(ControlRefusal::Erased);
        }
        if self.maker().is_some() {
            return refused(ControlRefusal::HasMaker);
        }
        self.platform_move(position, move_name, fact, principal, key, txn)
    }

    /// A change of the app that the tenant's log makes (C1), decided here by the policy of the version the pointer names:
    /// its rename or delete, by whom the policy permits, and a vault key's write, by a person it permits, never an agent,
    /// an app or a module (S-DOOR-03). The platform holds what the built-in statements give it, and a person a per-user key
    /// whose user is themselves, unless the app's policy forbids it. A permitted one is journaled, and its position is
    /// what the platform carries to that log.
    fn change(
        &self,
        position: u64,
        (change, user): (AppChange, Option<&OpaqueId>),
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let refused = |reason| Ok(ControlReply::Refused { reason });
        let may_ask = match change {
            AppChange::Rename | AppChange::Delete => true,
            AppChange::WriteVaultKey => matches!(principal.kind(), CallerKind::Person | CallerKind::Platform),
            AppChange::Hold
            | AppChange::Propose
            | AppChange::Deploy
            | AppChange::GiveGrant
            | AppChange::TakeGrant
            | AppChange::ReadProposals
            | AppChange::SetApprover
            | AppChange::SetEnvelope
            | AppChange::SetStandingPolicy => false,
        };
        if !may_ask {
            return refused(ControlRefusal::Caller);
        }
        let what = alloc::vec![(String::from(WHAT), Value::Text(change.name().as_str().into()))];
        let request = Self::asked(name(CHANGE)?, what, principal, key)?;
        if let Some(known) = self.known_key(&request)? {
            return Ok(known);
        }
        let own_key = change == AppChange::WriteVaultKey
            && principal.kind() == CallerKind::Person
            && user.is_some_and(|user| user == principal.id());
        if let Err(reason) = self.may_change_as(change, principal, &self.decided_at(txn), own_key) {
            return refused(reason);
        }
        let fact = Fact::Decided { at: position, change };
        self.append(position, &request, Cause::Request, fact, txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// What this grant can be: only what the bundle declares, and never an ownership, which no app gives any more
    /// (S-POLICY-03, decision 191 (l)).
    fn can_be_given(&self, grant: &GrantAsked) -> bool {
        let (groups, roles) = self.declared();
        let reaches = match &grant.gives {
            Grantable::Group(GroupRef(group)) => groups.contains(group),
            Grantable::Role(RoleRef(role)) => roles.contains(role),
            Grantable::Ownership => false,
            Grantable::ConsequenceClass(_) | Grantable::KeyUse { .. } | Grantable::Approver => true,
        };
        let expiry = matches!(grant.expiry, None | Some(Value::Time(_)));
        let budget = matches!(grant.budget, None | Some(Value::Int(_)));
        reaches && expiry && budget
    }

    /// The groups and roles of the bundle the pointer names. On a node that follows the pointer that is what its actors
    /// serve, which may be a bundle it was not started with; on one that doesn't, it is the one it was started with.
    fn declared(&self) -> (Vec<Name>, Vec<Name>) {
        if !self.follows || self.head.bundle == self.holds.first.bundle {
            return (self.holds.groups.clone(), self.holds.roles.clone());
        }
        let table = self.app.as_ref().and_then(|app| self.loaded_of(app, &self.head.bundle));
        match table {
            Some(Ok(table)) => (table.app().policy.groups.clone(), table.app().policy.roles.clone()),
            Some(Err(_)) | None => (Vec::new(), Vec::new()),
        }
    }

    /// Why this grant can't be given, if it can't, to a caller who may give it.
    fn refuses_giving(&self, grant: &GrantAsked) -> Option<ControlRefusal> {
        if self.is_erased(&grant.holder) {
            return Some(ControlRefusal::Erased);
        }
        if !self.can_be_given(grant) {
            return Some(ControlRefusal::BadGrant);
        }
        let live = grants_in(&self.log.commits);
        let held = |one: &Grant| {
            one.holder == grant.holder
                && one.gives == grant.gives
                && one.scope == grant.scope
                && one.expiry == grant.expiry
                && one.budget == grant.budget
        };
        live.iter().any(held).then_some(ControlRefusal::NoChange)
    }

    /// Why this grant can't be taken, if it can't, from a caller who may take it.
    fn refuses_taking(&self, grant: &GrantAsked) -> Option<ControlRefusal> {
        let live = grants_in(&self.log.commits);
        let holds = |one: &Grant| one.holder == grant.holder && one.gives == grant.gives && one.scope == grant.scope;
        (!live.iter().any(holds)).then_some(ControlRefusal::NoSuchGrant)
    }

    /// One row of a grant, given or taken, as the move of this log at this position, the one its row was made at, and
    /// never a position read back out of the row a caller's grant made.
    fn grant_move(
        &self,
        position: u64,
        request: &MoveRequest,
        row: GrantRow,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        self.append(position, request, Cause::Request, Fact::Grant(row), txn)?;
        Ok(ControlReply::Committed { position })
    }

    /// What a key compares a grant's move by: what its row would hold.
    fn grant_params(row: &GrantRow) -> Result<Vec<(String, Value)>, MachineError> {
        let fields = row.fields()?;
        Ok(fields
            .into_iter()
            .map(|(word, value)| (String::from(word.as_str()), value))
            .collect())
    }

    /// A caller the policy of the version the pointer names permits gives this grant, or takes it away, as `change`
    /// says (S-POLICY-03, S-POLICY-09).
    fn change_grant(
        &self,
        position: u64,
        (grant, change): (&GrantAsked, AppChange),
        principal: &Principal,
        key: &str,
        txn: &mut impl Txn,
    ) -> Result<ControlReply, MachineError> {
        let takes = change == AppChange::TakeGrant;
        let refused = |reason| Ok(ControlReply::Refused { reason });
        let Some(row) = grant_row(position, grant, takes) else {
            return refused(ControlRefusal::BadGrant);
        };
        let moved = name(if takes { TAKE } else { GIVE })?;
        let request = Self::asked(moved, Self::grant_params(&row)?, principal, key)?;
        if let Some(known) = self.known_key(&request)? {
            return Ok(known);
        }
        if let Err(reason) = self.may_change(change, principal, &self.decided_at(txn)) {
            return refused(reason);
        }
        let refuses = if takes {
            self.refuses_taking(grant)
        } else {
            self.refuses_giving(grant)
        };
        if let Some(reason) = refuses {
            return refused(reason);
        }
        self.grant_move(position, &request, row, txn)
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
        let fact = Fact::PendingDecision {
            at: position,
            asked: asked.clone(),
            record: record.clone(),
        };
        let request = Self::caller_request(name(ASK_DECISION)?, caller, &format!("decision/{position}"))?;
        self.append(position, &request, Cause::Request, fact, txn)?;
        Ok(ControlReply::DecisionWaits { decision: position })
    }

    /// The version the pointer names, as its node finds it, and the app's handle. `None` if the app serves no bundle, so
    /// that it has no policy. A bundle its node can't find or read is no policy to decide by.
    fn served(&self) -> Result<Option<(LoadedBundle, &ScopeHandle<AppScope>)>, ControlRefusal> {
        if self.head.bundle.is_empty() {
            return Ok(None);
        }
        let app = self.app.as_ref().ok_or(ControlRefusal::Undecided)?;
        match self.loaded_of(app, &self.head.bundle) {
            Some(Ok(table)) => Ok(Some((table, app))),
            Some(Err(_)) | None => Err(ControlRefusal::Undecided),
        }
    }

    /// What the grants of this log give a request decided at this time (S-POLICY-04).
    fn authority(&self, now: &Time) -> Authority {
        authority_at(&grants_in(&self.log.commits), now)
    }

    /// The time a request is decided at: the clock, and never before the log's last commit, which is the time a move
    /// commits at.
    fn decided_at(&self, txn: &impl Txn) -> Time {
        commit_time_after(self.log.commits.last().map(|last| &last.commit_time), txn.now())
    }

    /// Each proposal held for the approver and not answered yet, for the holder of the app's approver grant, by the rule
    /// an answer to one is held to ([`Self::answer_hold`]): its own id holds the grant now. Anyone else is refused as not
    /// its answerer.
    fn holds(&self, principal: &Principal, txn: &impl Txn) -> ControlReply {
        if !self.is_its_approver(principal, txn) {
            return ControlReply::Refused {
                reason: ControlRefusal::NotItsAnswerer,
            };
        }
        let mut journaled: Vec<u64> = Vec::new();
        for commit in &self.log.commits {
            if let Some(row) = written_of(commit, PROPOSAL)
                && let Ok(at) = row.id.to_string().parse::<u64>()
                && !journaled.contains(&at)
            {
                journaled.push(at);
            }
        }
        let holds = journaled
            .into_iter()
            .filter_map(|at| {
                let asked = self.log.proposal(at, txn.epoch())?;
                matches!(asked.outcome, AdmissionOutcome::Held).then(|| HeldProposal {
                    proposal: at,
                    bundle: asked.bundle.hex(),
                    parent: asked.parent.text(),
                    proposer: asked.proposer,
                    at: asked.at,
                })
            })
            .collect();
        ControlReply::Holds { holds }
    }

    /// Where the admission of the proposal at this position stands.
    fn admission_of(&self, proposal: u64, txn: &impl Txn) -> ControlReply {
        match self.log.proposal(proposal, txn.epoch()) {
            Some(asked) => ControlReply::Admission {
                outcome: asked.outcome,
                source: asked.source,
            },
            None => ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            },
        }
    }

    /// Whether the policy of the version the pointer names lets this caller read this part of the app. An app that
    /// serves no bundle has no policy, and permits no read.
    fn may_read(&self, part: AppPart, principal: &Principal, now: &Time) -> ControlReply {
        let (table, serving_in) = match self.served() {
            Ok(Some(served)) => served,
            Ok(None) => {
                return ControlReply::Refused {
                    reason: ControlRefusal::PolicyRefused,
                };
            }
            Err(reason) => return ControlReply::Refused { reason },
        };
        let request = PartRequest::for_part(principal, Cause::Request, now.clone(), part, &self.authority(now));
        match refusal_of(
            &self
                .asks
                .part_readable(&self.head.bundle, table.app(), serving_in, &request),
        ) {
            None => ControlReply::Permitted,
            Some(reason) => ControlReply::Refused { reason },
        }
    }

    /// Whether its node can find this bundle of this app, beyond what it was started with.
    fn can_load(&self, bundle: &str) -> bool {
        let table = self.app.as_ref().and_then(|app| self.loaded_of(app, bundle));
        matches!(table, Some(Ok(_)))
    }

    /// Whether the barrier has answered this deploy on this node. If not, this says someone is waiting.
    fn answer_of(&self, deploy: u64, txn: &mut impl OnNode) -> ControlReply {
        let moves = pointer_moves(&self.log.commits);
        let Some(moved) = moves.into_iter().find(|one| one.position == deploy) else {
            return ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            };
        };
        // With one bundle for good, a deploy can only name what every actor here already serves.
        let passed = txn.on_node(NodeRow::Barrier);
        if !self.follows
            || passed
                .and_then(|row| position_on_board(&row))
                .is_some_and(|last| last >= deploy)
        {
            return ControlReply::Answered {
                position: deploy,
                bundle: moved.bundle,
            };
        }
        txn.tell_node(NodeRow::Counts, &[]);
        ControlReply::Waiting { position: deploy }
    }

    /// What the pointer names. If that bundle has converters, a background pass follows it on this node.
    fn pointer(&self, txn: &mut impl OnNode) -> ControlReply {
        let position = self.head.control_position;
        let table = self.app.as_ref().and_then(|app| self.loaded_of(app, &self.head.bundle));
        let converts = matches!(table, Some(Ok(table)) if !table.app().converters.is_empty());
        if converts {
            txn.tell_node(NodeRow::Pass, &position.to_be_bytes());
        }
        ControlReply::Pointer {
            bundle: self.head.bundle.clone(),
            position,
        }
    }

    fn run(
        &self,
        position: u64,
        request: &ControlRequest,
        txn: &mut impl OnNode,
    ) -> Result<ControlReply, MachineError> {
        if request.only_reads() {
            return self.read(request, txn);
        }
        let key = request.callers_key().unwrap_or_default();
        match request {
            ControlRequest::Propose {
                bundle,
                parent,
                principal,
                source,
                ..
            } => self.propose(position, (bundle, parent, source.as_deref()), principal, key, txn),
            ControlRequest::EndAdmission { proposal, verdict } => self.end_admission(position, *proposal, verdict, txn),
            ControlRequest::AnswerHold {
                proposal,
                bundle,
                principal,
                ..
            } => self.answer_hold(position, (*proposal, bundle), principal, key, txn),
            ControlRequest::Deploy {
                proposal, principal, ..
            } => self.deploy(position, *proposal, principal, key, txn),
            ControlRequest::RecordMaker { maker, principal, .. } => {
                self.record_maker(position, maker, principal, key, txn)
            }
            ControlRequest::Give { grant, principal, .. } => {
                self.change_grant(position, (grant, AppChange::GiveGrant), principal, key, txn)
            }
            ControlRequest::Change {
                change,
                principal,
                user,
                ..
            } => self.change(position, (*change, user.as_ref()), principal, key, txn),
            ControlRequest::Take { grant, principal, .. } => {
                self.change_grant(position, (grant, AppChange::TakeGrant), principal, key, txn)
            }
            ControlRequest::AskDecision {
                asked,
                record,
                principal,
            } => self.ask_decision(position, asked, record, principal, txn),
            ControlRequest::Pointer
            | ControlRequest::Adopted
            | ControlRequest::Grants
            | ControlRequest::AdmissionOf { .. }
            | ControlRequest::AnswerOf { .. }
            | ControlRequest::MayRead { .. }
            | ControlRequest::MayPropose { .. }
            | ControlRequest::ProposalOf { .. }
            | ControlRequest::Holds { .. }
            | ControlRequest::ProposedUnder { .. } => Err(MachineError(String::from(
                "a read the control actor's dispatch took for a write",
            ))),
        }
    }

    /// A request that only reads ([`ControlRequest::only_reads`]): what the log holds now, and nothing committed.
    fn read(&self, request: &ControlRequest, txn: &mut impl OnNode) -> Result<ControlReply, MachineError> {
        match request {
            ControlRequest::AdmissionOf { proposal } => Ok(self.admission_of(*proposal, txn)),
            ControlRequest::ProposalOf { proposal, principal } => Ok(
                match self.may_change(AppChange::ReadProposals, principal, &self.decided_at(txn)) {
                    Ok(()) => self.admission_of(*proposal, txn),
                    Err(reason) => ControlReply::Refused { reason },
                },
            ),
            ControlRequest::Holds { principal } => Ok(self.holds(principal, txn)),
            ControlRequest::ProposedUnder { principal, keys } => Ok(self.proposed_under(principal, keys)),
            ControlRequest::AnswerOf { deploy } => Ok(self.answer_of(*deploy, txn)),
            ControlRequest::Pointer => Ok(self.pointer(txn)),
            ControlRequest::Adopted => Ok(adopted_here(txn)),
            ControlRequest::Grants => Ok(ControlReply::Grants {
                position: self.log.next_position,
                grants: Held::of(&self.log.commits).live(),
            }),
            ControlRequest::MayRead { part, principal } => Ok(self.may_read(*part, principal, &self.decided_at(txn))),
            ControlRequest::MayPropose { principal, key } => Ok(if !may_change_the_app(principal) {
                ControlReply::Refused {
                    reason: ControlRefusal::Caller,
                }
            } else if self.made_under(key, principal) {
                ControlReply::Permitted
            } else {
                match self.may_change(AppChange::Propose, principal, &self.decided_at(txn)) {
                    Ok(()) => ControlReply::Permitted,
                    Err(reason) => ControlReply::Refused { reason },
                }
            }),
            ControlRequest::Propose { .. }
            | ControlRequest::EndAdmission { .. }
            | ControlRequest::AnswerHold { .. }
            | ControlRequest::Deploy { .. }
            | ControlRequest::RecordMaker { .. }
            | ControlRequest::Change { .. }
            | ControlRequest::Give { .. }
            | ControlRequest::Take { .. }
            | ControlRequest::AskDecision { .. } => Err(MachineError(String::from(
                "a write the control actor's dispatch took for a read",
            ))),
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
    /// The groups and roles the app's served bundle declares, the only ones a grant may give (S-POLICY-03).
    pub(crate) groups: Vec<Name>,
    pub(crate) roles: Vec<Name>,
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
            groups: Vec::new(),
            roles: Vec::new(),
        }
    }
}

/// Is this the actor of its app the runtime holds under the control actor's name?
pub fn is_control_actor(running: Option<&RunningScope>) -> bool {
    matches!(running, Some(RunningScope::Actor(actor)) if actor.scope().actor().as_str() == CONTROL_ACTOR)
}

/// The position of the control log this node has adopted of its app's pointer, if it has read it.
fn adopted_position(txn: &impl OnNode) -> Option<u64> {
    let row = txn.on_node(NodeRow::Pointer)?;
    let Ok(ControlReply::Pointer { position, .. }) = ControlReply::from_bytes(&row) else {
        return None;
    };
    Some(position)
}

/// What this node has adopted of its app's pointer, as the reply that named it, or none deployed if it has adopted none.
fn adopted_here(txn: &impl OnNode) -> ControlReply {
    let row = txn.on_node(NodeRow::Pointer);
    match row.as_deref().map(serving_of_row) {
        Some(Ok(serving)) => ControlReply::Pointer {
            bundle: serving.bundle,
            position: serving.control_position,
        },
        Some(Err(_)) | None => ControlReply::Pointer {
            bundle: String::new(),
            position: 0,
        },
    }
}

/// What a row of a node's board says the pointer names, as the reply that named it.
pub(crate) fn serving_of_row(row: &[u8]) -> Result<Serving, MachineError> {
    let ControlReply::Pointer { bundle, position } = ControlReply::from_bytes(row)? else {
        return Err(MachineError(String::from(
            "what this node holds of its pointer is no pointer",
        )));
    };
    Ok(Serving {
        bundle,
        control_position: position,
    })
}

/// One request of a control actor. Whatever it found, a node that follows this app's pointer hears of a position it has
/// not adopted.
pub(crate) fn run_control(
    holds: &NodeHolds,
    (given, own, follows): (&impl FindsTables, Option<&MoveMachine>, bool),
    asks: &impl AsksTheDoor,
    request: &[u8],
    txn: &mut impl OnNode,
) -> Result<Vec<u8>, MachineError> {
    let asked = ControlRequest::from_bytes(request)?;
    let log = ControlLog::read(txn)?;
    let position = log.next_position;
    let head = log.head(&holds.first);
    let app = match txn.running() {
        Some(RunningScope::Actor(actor)) => Some(actor.app()),
        Some(RunningScope::PlatformLog(_)) | None => None,
    };
    let control = Control {
        log,
        head,
        holds,
        given,
        own,
        app,
        follows,
        asks,
    };
    let reply = control.run(position, &asked, txn)?;
    let mut latest = control.head.control_position;
    if let ControlReply::Committed { position } = reply {
        latest = position;
    }
    if follows && adopted_position(txn).is_none_or(|adopted| adopted < latest) {
        txn.tell_node(NodeRow::Wants, &latest.to_be_bytes());
    }
    let mut answer = reply.to_bytes()?;
    if let Some(at) = position_it_reflects(&asked, &reply, position) {
        naming_head_at(at, &mut answer, txn)?;
    }
    Ok(answer)
}

/// The position of this log a caller's answer reflects, where it has what to keep (S-LOG-07): the commit it is a receipt of,
/// the deploy the pointer names, which a repeat of that deploy hears, and for a read of how a proposal stands the log as
/// that read it. A refusal commits nothing, and what is only the kernel's to ask, a node's grants, reaches no caller.
fn position_it_reflects(asked: &ControlRequest, reply: &ControlReply, next: u64) -> Option<u64> {
    match (asked, reply) {
        (
            _,
            &(ControlReply::Proposed { position }
            | ControlReply::Committed { position }
            | ControlReply::Answered { position, .. }
            | ControlReply::Waiting { position }),
        ) => Some(position),
        (_, &ControlReply::Pointer { position, .. }) if position > 0 => Some(position),
        (ControlRequest::AdmissionOf { .. } | ControlRequest::ProposalOf { .. }, ControlReply::Admission { .. })
        | (ControlRequest::Holds { .. }, ControlReply::Holds { .. }) => next.checked_sub(1),
        _ => None,
    }
}
