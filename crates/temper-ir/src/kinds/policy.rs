//! Policy: statements for moves and for reads, and the app's own groups and roles (S-IR-04, S-POLICY-02).
//!
//! A statement names actions, types, groups and fields only by typed references to what the bundle
//! declares, and there is no statement in text, so authors write no Cedar and none reaches evaluation
//! from text.

use alloc::vec;
use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::kinds::principal::CallerKind;
use crate::values::Name;
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub groups: Vec<Name>,
    pub roles: Vec<Name>,
    pub statements: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub decision: Decision,
    pub who: Who,
    pub what: What,
    /// A condition over the record, the principal and the move's cause. It reads no key of the move's input that the
    /// request gives: admission refuses one that does (S-AUTH-05).
    pub condition: Option<Expr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Permit,
    Forbid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Caller(CallerKind),
    /// An agent of this kind (S-AUTH-08). A permit holds only for an agent known to be of it. A forbid holds as
    /// well for an agent whose kind is unknown, which could be this one, so an absent kind never widens what a
    /// caller may do. Neither holds for a caller who is no agent.
    AgentOfKind(Name),
    Group(GroupRef),
    Role(RoleRef),
    /// The app behind an import's alias, so a receiver can permit one sender.
    ImportedApp(Name),
    /// The app's owners: whoever holds ownership by a grant.
    Owners,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// Moves of these actions, all on one record type.
    Moves { record: RecordRef, actions: Vec<ActionRef> },
    /// Reads of one record type's fields. What a statement leaves out it withholds, so reading every
    /// field is said and never a fallback.
    Reads { record: RecordRef, fields: ReadFields },
    /// Reads of what the kernel keeps for the app. Who may read it is all a statement says: it has no record to
    /// read a condition against.
    ReadsOfApp(AppPart),
    /// Who may make this change to the app. Who may make it is all a statement says: it has no condition, and names
    /// no record.
    ChangesOfApp(AppChange),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadFields {
    All,
    Only(Vec<Name>),
}

/// A typed reference to a declared record type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordRef(pub Name);

/// A typed reference to a declared action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionRef(pub Name);

/*~ } ~*/

/*~ verus! { ~*/

/// A typed reference to a declared group.
#[derive(Debug, PartialEq, Eq)]
pub struct GroupRef(pub Name);

impl Clone for GroupRef {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, ~*/ {
        Self(self.0.clone())
    }
}

/// A typed reference to a declared role.
#[derive(Debug, PartialEq, Eq)]
pub struct RoleRef(pub Name);

impl Clone for RoleRef {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, ~*/ {
        Self(self.0.clone())
    }
}

/// What the kernel keeps for an app, which the library names and no bundle declares (S-POLICY-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppPart {
    Grants,
    EventStream,
    PendingWork,
    VaultKeys,
    /// What its status says (S-CLUSTER-07): the latest deploy every node holding its actors has adopted.
    Status,
    /// A range of an actor's commits, each as stored with its previous hash (S-LOG-07).
    Commits,
}

/// A change to an app, each a journaled move of its control actor, which the library names and no bundle declares
/// (S-POLICY-02, S-POLICY-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppChange {
    Propose,
    Deploy,
    GiveGrant,
    TakeGrant,
    ReadProposals,
    SetApprover,
    SetEnvelope,
    SetStandingPolicy,
    /// Holding the app (S-EVOLVE-15).
    Hold,
    Rename,
    Delete,
    WriteVaultKey,
}

/*~ } ~*/

//@ } // verus!

impl AppPart {
    /// What a refusal and the policy's egress call this part, each one name of its own.
    pub fn name(self) -> Name {
        Name::of_the_library(match self {
            Self::Grants => "grants",
            Self::EventStream => "event_stream",
            Self::PendingWork => "pending_work",
            Self::VaultKeys => "vault_keys",
            Self::Status => "status",
            Self::Commits => "commits",
        })
    }
}

impl AppChange {
    /// What a refusal and the policy's egress call this change, each one name of its own.
    pub fn name(self) -> Name {
        Name::of_the_library(match self {
            Self::Propose => "propose",
            Self::Deploy => "deploy",
            Self::GiveGrant => "give_grant",
            Self::TakeGrant => "take_grant",
            Self::ReadProposals => "read_proposals",
            Self::SetApprover => "set_approver",
            Self::SetEnvelope => "set_envelope",
            Self::SetStandingPolicy => "set_standing_policy",
            Self::Hold => "hold",
            Self::Rename => "rename",
            Self::Delete => "delete",
            Self::WriteVaultKey => "write_vault_key",
        })
    }
}

//@ verus! {

/*~ verus! { ~*/

/// What a grant gives (S-POLICY-03).
#[derive(Debug, PartialEq, Eq)]
pub enum Grantable {
    Group(GroupRef),
    Role(RoleRef),
    ConsequenceClass(Name),
    /// The use of a key from one module for one destination.
    KeyUse {
        module: Name,
        destination: Name,
    },
    Ownership,
    Approver,
}

impl Clone for Grantable {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, ~*/ {
        match self {
            Self::Group(group) => Self::Group(group.clone()),
            Self::Role(role) => Self::Role(role.clone()),
            Self::ConsequenceClass(class) => Self::ConsequenceClass(class.clone()),
            Self::KeyUse { module, destination } => Self::KeyUse {
                module: module.clone(),
                destination: destination.clone(),
            },
            Self::Ownership => Self::Ownership,
            Self::Approver => Self::Approver,
        }
    }
}

/*~ } ~*/
//@ } // verus!

/// The statements every app's authorizer holds besides its own: the platform's changes and reads of what the kernel keeps
/// (S-POLICY-02). The authorizer and the prover of a rule about the policy both read them here, so they are one list.
pub fn built_in_statements() -> Vec<Statement> {
    let the_platform = |what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Platform),
        what,
        condition: None,
    };
    vec![
        the_platform(What::ChangesOfApp(AppChange::GiveGrant)),
        the_platform(What::ChangesOfApp(AppChange::TakeGrant)),
        the_platform(What::ChangesOfApp(AppChange::Delete)),
        the_platform(What::ChangesOfApp(AppChange::Hold)),
        the_platform(What::ReadsOfApp(AppPart::Status)),
        the_platform(What::ChangesOfApp(AppChange::WriteVaultKey)),
    ]
}
