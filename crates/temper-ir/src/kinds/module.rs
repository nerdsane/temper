//! Module contract: for a pure or a calling module, its types plus only the constraints a rule uses
//! (S-IR-04, S-MODULE-08).

use alloc::boxed::Box;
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
    /// Verifies one delivery to the route that names it, with that route's keys, and touches nothing else (S-DOOR-05):
    /// its input is [`verifying_input`] and its answer [`verified`].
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

/// The plain parameters a door hands its middleware, by name.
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

/// What a verifying module is handed: the delivery as it came, its route's parameters, the values of its route's keys by
/// handle, and the time it came.
pub fn verifying_input() -> Type {
    record([
        ("request", http_request()),
        ("params", params()),
        ("secrets", Type::Map(Box::new(Type::Text), Box::new(Type::Bytes))),
        ("now", Type::Time),
    ])
}

/// What a verifying module answers: whether the delivery is accepted, and the bytes that name its event, if it names one,
/// which the kernel takes only if the delivery holds them as they are.
pub fn verified() -> Type {
    let mut event = SortedMap::default();
    event.insert(Name::of_the_library("None"), None);
    event.insert(Name::of_the_library("Some"), Some(Type::Bytes));
    let event = Type::Sum(event);
    record([("accepted", Type::Bool), ("event_id", event)])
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
            ModuleForm::Verifying => Some((verifying_input(), verified())),
            ModuleForm::Pure | ModuleForm::Calling { .. } => None,
        }
    }
}
