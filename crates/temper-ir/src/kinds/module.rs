//! Module contract: for a pure or a calling module, its types plus only the constraints a rule uses
//! (S-IR-04, S-MODULE-08).

use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::kinds::record::ShortLived;
use crate::values::{Name, Type};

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
    /// Its answers are short-lived, if they are marked so.
    pub reply_short_lived: Option<ShortLived>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModuleForm {
    /// Computes between the move that asks and the move that takes its answer, touching nothing outside.
    Pure,
    /// A durable function the kernel runs after the commit, through these destinations alone. None of
    /// them is streamed (S-DOOR-13).
    Calling { destinations: Vec<Name> },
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
