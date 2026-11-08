//! Policy: statements for moves and for reads, and the app's own groups and roles (S-IR-04, S-POLICY-02).
//!
//! A statement names actions, types, groups and fields only by typed references to what the bundle
//! declares, and there is no statement in text, so authors write no Cedar and none reaches evaluation
//! from text.

use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::kinds::principal::CallerKind;
use crate::values::Name;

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
    /// A condition over the record, the principal and the move's cause.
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
    /// Reads of what the kernel keeps for the app, which the library names and no bundle declares.
    ReadsOfApp(AppPartRef),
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

/// A typed reference to a declared group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupRef(pub Name);

/// A typed reference to a declared role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleRef(pub Name);

/// A typed reference to what the kernel keeps for an app: its grants, event stream, pending work and vault keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPartRef(pub Name);

impl AppPartRef {
    /// Does the library name this? Nothing else can be named as a part of an app.
    pub fn is_named_by_the_library(&self) -> bool {
        matches!(
            self.0.as_str(),
            "grants" | "event_stream" | "pending_work" | "vault_keys"
        )
    }
}

/// What a grant gives (S-POLICY-03).
#[derive(Clone, Debug, PartialEq, Eq)]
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
