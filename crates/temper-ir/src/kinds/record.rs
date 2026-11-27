//! Record: typed fields with their marks, one status field, alternate ids, created and updated times,
//! references, and for a child type, the parent type that owns it (S-IR-04).

use alloc::vec::Vec;

use crate::kinds::Sentence;
use crate::limits::Milliseconds;
use crate::sorted::SortedMap;
use crate::values::{Name, Type, Value};
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// One record type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: Name,
    pub fields: Vec<Field>,
    /// The mark that says which field is the status: a payload-free sum. A status no action leaves is
    /// final.
    pub status: Name,
    /// The one sentence a status may carry, kept in the IR and read by no rule.
    pub status_sentences: SortedMap<Name, Sentence>,
    /// Named sets of statuses, kept for the sheet.
    pub superstates: Vec<Superstate>,
    /// Its unique keys, enforced with a typed conflict, each value held by the kernel-run registry
    /// actor of its key (S-COMMIT-04).
    pub alternate_ids: Vec<AlternateId>,
    /// For a child type of an entity group, the parent type that owns it, which puts its records in
    /// the parent's actor. It is fixed once the type has stored records (S-EVOLVE-02).
    pub parent: Option<Name>,
}

/// One typed field. A reference is a field of an id type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: Name,
    pub ty: Type,
    pub index: bool,
    /// Only a server-derived or authority-bearing value may reach this field (S-IR-06).
    pub server_derived: bool,
    /// For a personal field, the user field of this record that owns it.
    pub personal_to: Option<Name>,
    /// What a record that has no value for this field starts with: a new version's new field
    /// (S-EVOLVE-02), or a first move that sets no value.
    pub initial: Option<Value>,
    /// For a list, the list of users of this record whose matching element owns each element, each
    /// removed one at a time (S-LOG-08).
    pub elements_owned_by: Option<Name>,
    pub third_party: Option<ThirdParty>,
    pub short_lived: Option<ShortLived>,
    /// The one sentence a field may carry, kept in the IR and read by no rule.
    pub sentence: Option<Sentence>,
}

/// A third party's value, sealed under a key of its own record, which the record's owner or a named
/// move can destroy (S-LOG-08). The loader refuses one that names neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThirdParty {
    /// The user field of this record that holds its owner.
    pub owner: Option<Name>,
    /// The action of this record type that destroys the key.
    pub destroyed_by: Option<Name>,
}

/// A value sealed under a key a later move or a stated expiry destroys, with no columnar copy, whose
/// history shows only that it changed. A field or a reply may be marked so. The loader refuses one that
/// names neither.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortLived {
    /// The action that destroys the key: for a field, one of its record type's.
    pub destroyed_by: Option<Name>,
    pub expires_after: Option<Milliseconds>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Superstate {
    pub name: Name,
    pub statuses: Vec<Name>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlternateId {
    pub name: Name,
    pub fields: Vec<Name>,
}

/// The two times the kernel keeps on every record, from the commit's time. No request sets either, and
/// no field takes either's name (`STAMP_NAMES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    Created,
    Updated,
}

/*~ } ~*/
//@ } // verus!

/// The names of the times a record exposes.
pub const STAMP_NAMES: [&str; 2] = ["created", "updated"];

impl Stamp {
    /// Both, in the order `STAMP_NAMES` names them.
    pub const BOTH: [Self; 2] = [Self::Created, Self::Updated];

    /// The name a record's time of this kind goes by, as the library writes it, so no text is read to make it.
    pub fn name(self) -> Name {
        let [created, updated] = STAMP_NAMES;
        Name::of_the_library(match self {
            Self::Created => created,
            Self::Updated => updated,
        })
    }
}

/// The record type of a commit's changes to the stores outside every actor (S-LOG-04). The kernel writes
/// it, and no app may declare it, so nothing an app writes can read as such a change.
pub const OUTSIDE_CHANGE_RECORD: &str = "kernel_outside_change";

/// The field of such a record that says which change it is.
pub const OUTSIDE_CHANGE_FIELD: &str = "change";

/// The field of such a record that holds a blob's hash and size.
pub const OUTSIDE_BLOB_FIELD: &str = "blob";

/// What a kernel commit's `action` says, since no action of an app made it. The kernel writes it, and no app
/// may declare it, so nothing an app runs can read as a commit of the kernel's own.
pub const KERNEL_COMMIT_ACTION: &str = "kernel_commit";

impl Record {
    pub fn field(&self, name: &Name) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == *name)
    }

    /// The statuses this record type declares, if its status mark names a sum.
    pub fn statuses(&self) -> Option<&SortedMap<Name, Option<Type>>> {
        match &self.field(&self.status)?.ty {
            Type::Sum(variants) => Some(variants),
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
            | Type::Record(_)
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => None,
        }
    }
}
