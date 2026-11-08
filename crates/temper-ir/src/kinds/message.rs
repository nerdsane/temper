//! Message to another app: each import's alias, app id and pinned contract, and each send's alias,
//! action, foreign id or none and input (S-IR-04, S-TENANT-02, S-WORK-06).

use alloc::vec::Vec;

use crate::ids::ActionName;
use crate::kinds::action::OutcomePaths;
use crate::kinds::expr::Expr;
use crate::sorted::SortedMap;
use crate::values::{Name, OpaqueId, Type};
//@ use vstd::prelude::*;

//@ verus! {

/// A declared import. An address and a contract, not code, and inside the bundle hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub alias: Name,
    pub app_id: OpaqueId,
    pub contract: PinnedContract,
}

/// The message inputs the imported app marks published, written by value and compared by structure. An
/// import with none gives only an alias policy can name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinnedContract {
    pub inputs: Vec<PublishedInput>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedInput {
    pub action: ActionName,
    pub keys: Vec<PublishedKey>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedKey {
    pub name: Name,
    pub ty: Type,
    pub personal: bool,
}

/// One send: an intent in the sender's commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppMessage {
    pub alias: Name,
    pub action: ActionName,
    /// An opaque alias-qualified value the sender can only store and send.
    pub foreign_id: Option<Expr>,
    pub input: SortedMap<Name, Expr>,
    pub paths: OutcomePaths,
}

//@ } // verus!
