//! Module contract: for a pure or a calling module, its types plus only the constraints a rule uses
//! (S-IR-04, S-MODULE-08).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::sorted::SortedMap;
use crate::values::{Name, Type};
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleContract {
    pub name: Name,
    /// The hash of the Rust source this contract names.
    pub source_hash: Vec<u8>,
    pub form: ModuleForm,
    pub input: Type,
    pub answer: Type,
    pub constraints: Vec<Constraint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleForm {
    /// Computes between the move that asks and the move that takes its answer, touching nothing outside.
    Pure,
    /// A durable function the kernel runs after the commit, through these destinations alone. None of
    /// them is streamed (S-DOOR-13).
    Calling { destinations: Vec<Name> },
    /// Signs one call to the destination that names it, at send time, with that destination's keys, and touches nothing
    /// else (S-DOOR-10): its input is [`signing_input`] and its answer the request to send.
    Signing,
    /// Verifies one delivery to the inbound route that names it, with that route's keys, and touches nothing else
    /// (S-DOOR-05, decision 224): its input is [`verifying_input`] and its answer [`verifying_answer`].
    Verifying,
}

/// One constraint a rule uses, over the module's answer, which `answer` holds. By default a guard at the
/// boundary checks it, on the move that takes the answer, and Verus proves it only when that guard's
/// fallback must never fire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constraint {
    pub answer: Name,
    pub holds: Expr,
    pub must_never_fail: bool,
}

/*~ } ~*/
//@ } // verus!

/// A declared name as a label of a module's interface, the one table the kernel's crossing and admission's generated
/// interface both read: `max_items` and `maxItems` are both `max-items`. A word of a label starts with a letter (the
/// component model's kebab case), so a word that would start with a digit joins the word before it (`rwy_34l` is
/// `rwy34l`, `p95_ms` stays `p95-ms`), underscores that would leave an empty word make none, and a label that would not
/// start with a letter starts with `n` (`_1x` is `n1x`). A name whose label was already kebab case keeps it.
pub fn label_of(name: &str) -> String {
    let mut label = String::new();
    let mut after_lower = false;
    let mut word_ends = false;
    for letter in name.chars() {
        if letter == '_' {
            word_ends = true;
        } else {
            if after_lower && letter.is_ascii_uppercase() {
                word_ends = true;
            }
            if label.is_empty() && !letter.is_ascii_alphabetic() {
                label.push('n');
            } else if word_ends && !label.is_empty() && !letter.is_ascii_digit() {
                label.push('-');
            }
            word_ends = false;
            label.push(letter.to_ascii_lowercase());
        }
        after_lower = letter.is_ascii_lowercase() || letter.is_ascii_digit();
    }
    if label.is_empty() {
        label.push('n');
    }
    label
}

/// An HTTP request as a middleware module reads and makes it: its method's word, its path and query, its headers in
/// order, and its body as bytes.
pub fn http_request() -> Type {
    let header = record([("name", Type::Text), ("value", Type::Text)]);
    record([
        ("method", Type::Text),
        ("path", Type::Text),
        ("headers", Type::List(Box::new(header))),
        ("body", Type::Bytes),
    ])
}

/// The plain parameters an integration hands its middleware, by name.
fn params() -> Type {
    Type::Map(Box::new(Type::Text), Box::new(Type::Text))
}

/// What a signing module is handed: the request its calling module made, its destination's parameters, the values of
/// its destination's keys by handle, the time of the send in milliseconds since the Unix epoch, and fresh random bytes,
/// both taken at the send and never journaled.
pub fn signing_input() -> Type {
    record([
        ("request", http_request()),
        ("params", params()),
        ("secrets", Type::Map(Box::new(Type::Text), Box::new(Type::Bytes))),
        ("now", Type::Time),
        ("random", Type::Bytes),
    ])
}

/// What a verifying module is handed: the inbound HTTP delivery, its route's plain parameters, the values of its
/// route's present keys by handle, and the node's current time in milliseconds since the Unix epoch.
pub fn verifying_input() -> Type {
    record([
        ("request", http_request()),
        ("params", params()),
        ("secrets", Type::Map(Box::new(Type::Text), Box::new(Type::Bytes))),
        ("now", Type::Time),
    ])
}

/// What a verifying module answers: `Refused`, `Verified` (no timestamp freshness check), or `VerifiedAt(Time)` (the
/// signed timestamp in milliseconds since the Unix epoch, which the kernel checks against `HOOK_FRESHNESS`).
pub fn verifying_answer() -> Type {
    let mut variants = SortedMap::default();
    variants.insert(Name::of_the_library("Refused"), None);
    variants.insert(Name::of_the_library("Verified"), None);
    variants.insert(Name::of_the_library("VerifiedAt"), Some(Type::Time));
    Type::Sum(variants)
}

/// A record type of these fields.
fn record<const N: usize>(fields: [(&'static str, Type); N]) -> Type {
    let mut made = SortedMap::default();
    for (name, ty) in fields {
        made.insert(Name::of_the_library(name), ty);
    }
    Type::Record(made)
}

impl ModuleForm {
    /// The input and answer every module of this form has, if its form fixes them: a middleware module's, which the
    /// kernel hands and reads.
    pub fn fixed_types(&self) -> Option<(Type, Type)> {
        match self {
            ModuleForm::Signing => Some((signing_input(), http_request())),
            ModuleForm::Verifying => Some((verifying_input(), verifying_answer())),
            ModuleForm::Pure | ModuleForm::Calling { .. } => None,
        }
    }
}
