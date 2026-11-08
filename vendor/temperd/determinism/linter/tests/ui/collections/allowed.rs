//@ compile-flags: --crate-type=lib
//@ check-pass
//
// Ordered collections are deterministic and must never be flagged.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn btree(_m: BTreeMap<u8, u8>) {}
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn btree_set(_s: BTreeSet<u8>) {}
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn deque(_d: VecDeque<u8>) {}
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn vector(_v: Vec<u8>) {}

/// A type that merely shares the name must not be flagged.
mod mine {
    pub struct HashMap<K, V>(pub Vec<(K, V)>);
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn my_own(_m: mine::HashMap<u8, u8>) {}

mod ordinary {
    pub struct Unit;
    pub const NUMBER: u8 = 1;
}

pub fn unrelated_paths() -> u8 {
    let _unit = ordinary::Unit;
    ordinary::NUMBER
}
