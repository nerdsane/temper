//! Rule: single-record, cross-record, liveness, a record's liveness or step, each with its sentence and with any helper
//! facts, proof steps or leads-to outline an agent adds (S-IR-04).
//!
//! Default until Sesh answers: a step rule is a pure value over one actor's records before and after one
//! move, which the corpus translation shows is missing. It is checked on every move, and a step rule
//! that reads another actor is refused.

use alloc::vec::Vec;

use crate::kinds::expr::Expr;
use crate::kinds::policy::{Decision, What, Who};
use crate::kinds::{ProofMethod, Sentence};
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
    /// The library's leads-to over each record of one type, each read as `Expr::This`: from any state where `when`
    /// holds of a record, `leads_to` eventually holds of that record. It reads that one record alone, so one actor.
    RecordLiveness { record: Name, when: Expr, leads_to: Expr },
    /// A pure value over one actor's records before and after one move, `record` naming a type of its
    /// entity group.
    Step { record: Name, holds: Expr },
    /// What the policy itself must decide for this caller on these moves or reads, whatever else its
    /// statements say (S-VERIFY-10). It reads no record, so no move can change whether it holds.
    Policy { who: Who, what: What, decides: Decision },
}

/// The closed set of ways a rule may count records. A rule that counts any other way is refused, with
/// the suggestion to keep a count by message or read it from an index (S-VERIFY-03). The obligation
/// builder says which form an expression has.
///
/// Each is a function of one type's table that a move changes only through the records it writes. So
/// each is proved as any rule is, by induction on one move, and at run time a rule that reads one actor's
/// tables is checked on the next records every move computes (S-VERIFY-06). A rule that counts across
/// actors has no run-time check, and its verdict says it needs coordination (S-VERIFY-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggregateForm {
    /// How many records of one type: `table.keys().size()`. A move changes it by what it creates.
    CountOfRecords,
    /// How many records of one type meet a condition: `table.keys().filter(...).size()`. A move changes
    /// it by the records it writes that come to meet the condition or stop meeting it.
    CountWhere,
    /// One field added up over the records of one type, from a literal:
    /// `table.keys().fold(0, (sum, id) => sum + table.get(id).field)`. A move changes it by what it
    /// writes to that field.
    SumOfField,
}

//@ } // verus!

/// Every aggregate form.
pub const AGGREGATE_FORMS: [AggregateForm; 3] = [
    AggregateForm::CountOfRecords,
    AggregateForm::CountWhere,
    AggregateForm::SumOfField,
];

impl AggregateForm {
    /// How this form is proven, and at run time covered. All of them go as a rule goes.
    pub const fn proof_method(self) -> ProofMethod {
        match self {
            AggregateForm::CountOfRecords | AggregateForm::CountWhere | AggregateForm::SumOfField => {
                ProofMethod::ExploreThenCheckedProof
            }
        }
    }
}

//@ verus! {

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
