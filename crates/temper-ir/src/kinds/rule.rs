//! Rule: single-record, cross-record, liveness or step, each with its sentence and with any helper
//! facts, proof steps or leads-to outline an agent adds (S-IR-04).
//!
//! Default until Sesh answers: a step rule is a pure value over one actor's records before and after one
//! move, which the corpus translation shows is missing. It is checked on every move, and a step rule
//! that reads another actor is refused.

use alloc::vec::Vec;

use crate::kinds::Sentence;
use crate::kinds::expr::Expr;
use crate::values::Name;
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// One rule. Its verdict is S-VERIFY-03's, and nothing here decides it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: Name,
    pub sentence: Sentence,
    pub form: RuleForm,
    /// Facts an agent adds, for the checker to prove and then use.
    pub helper_facts: Vec<HelperFact>,
    pub proof_steps: Vec<ProofStep>,
    /// For a liveness rule, the states it passes through on the way to what it requires.
    pub leads_to_outline: Vec<Expr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleForm {
    /// Holds of each record of one type, read as `Expr::This`.
    SingleRecord { record: Name, holds: Expr },
    /// A pure value over the tables of any types.
    CrossRecord { holds: Expr },
    /// The library's leads-to form: from any state where `when` holds, `leads_to` eventually does.
    Liveness { when: Expr, leads_to: Expr },
    /// A pure value over one actor's records before and after one move, `record` naming a type of its
    /// entity group.
    Step { record: Name, holds: Expr },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperFact {
    pub name: Name,
    pub holds: Expr,
}

/// A claim on the way to the proof, citing the helper facts and rules it rests on. The small checker is
/// the only judge of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofStep {
    pub claim: Expr,
    pub cites: Vec<Name>,
}

/*~ } ~*/
//@ } // verus!
