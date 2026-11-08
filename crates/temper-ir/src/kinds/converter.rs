//! Converter: how a breaking change takes a record of an older version to a valid state of this one
//! (S-IR-04, S-EVOLVE-02).

use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::sorted::SortedMap;
use crate::values::Name;
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converter {
    /// The record type, in this version.
    pub record: Name,
    /// The bundle hash of the version it converts from.
    pub from_version: Vec<u8>,
    /// This version's fields from the old record, read as `Expr::This`. Its reads name the old
    /// version's fields, which this bundle does not declare, and the obligation over both versions
    /// is what checks them.
    pub fields: SortedMap<Name, Expr>,
}

/*~ } ~*/
//@ } // verus!
