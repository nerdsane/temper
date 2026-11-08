//! Record: typed fields with their marks, one status field, alternate ids, created and updated times,
//! references, and for a child type, the parent type that owns it (S-IR-04).

use alloc::vec::Vec;

use crate::sorted::SortedMap;
use crate::values::{Name, Type, Value};
//@ use vstd::prelude::*;

//@ verus! {

/// One record type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: Name,
    pub fields: Vec<Field>,
    /// The mark that says which field is the status: a payload-free sum. A status no action leaves is
    /// final.
    pub status: Name,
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

//@ } // verus!

/// The names of the times a record exposes.
pub const STAMP_NAMES: [&str; 2] = ["created", "updated"];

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
