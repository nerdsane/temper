//! Rule: single-record, cross-record, liveness or step, each with its sentence and with any helper
//! facts, proof steps or leads-to outline an agent adds (S-IR-04).
//!
//! Default until Sesh answers: a step rule is a pure value over one actor's records before and after one
//! move, which the corpus translation shows is missing. It is checked on every move, and a step rule
//! that reads another actor is refused.

use alloc::vec::Vec;

use crate::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use crate::kinds::policy::{Decision, What, Who};
use crate::kinds::{ProofMethod, Sentence};
use crate::values::{Name, Value};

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
    /// What the policy itself must decide for this caller on these moves or reads, whatever else its
    /// statements say (S-VERIFY-10). It reads no record, so no move can change whether it holds.
    Policy { who: Who, what: What, decides: Decision },
}

/// The closed set of ways a rule may count records. A rule that counts any other way is refused, with
/// the suggestion to keep a count by message or read it from an index (S-VERIFY-03).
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

    /// The form this one expression has, if it has one. Only the whole shape counts: a sum of anything
    /// but one field, or a fold that does more than add, is none of them.
    pub fn of(expr: &Expr) -> Option<Self> {
        if let Expr::Unary(UnaryOp::Size, counted) = expr {
            if keys_of_a_table(counted).is_some() {
                return Some(Self::CountOfRecords);
            }
            if let Expr::Bind {
                op: BindOp::Filter,
                over,
                ..
            } = counted.as_ref()
                && keys_of_a_table(over).is_some()
            {
                return Some(Self::CountWhere);
            }
        }
        if let Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } = expr
            && let Some(table) = keys_of_a_table(over)
            && matches!(start.as_ref(), Expr::Literal(Value::Int(_)))
            && is_sum_of_one_field(body, table, total, bound)
        {
            return Some(Self::SumOfField);
        }
        None
    }
}

/// The table this expression's keys are of, if that is all it is.
fn keys_of_a_table(expr: &Expr) -> Option<&Expr> {
    if let Expr::Unary(UnaryOp::Keys, table) = expr
        && matches!(table.as_ref(), Expr::Table(_) | Expr::NextTable(_))
    {
        return Some(table);
    }
    None
}

/// `total + table.get(bound).field`, either way round.
fn is_sum_of_one_field(body: &Expr, table: &Expr, total: &Name, bound: &Name) -> bool {
    let is_total = |side: &Expr| matches!(side, Expr::Bound(name) if name == total);
    let is_field = |side: &Expr| {
        if let Expr::Field { of, .. } = side
            && let Expr::Binary(BinaryOp::Get, held, key) = of.as_ref()
        {
            return held.as_ref() == table && matches!(key.as_ref(), Expr::Bound(name) if name == bound);
        }
        false
    };
    if let Expr::Binary(BinaryOp::Add, one, two) = body {
        return (is_total(one) && is_field(two)) || (is_field(one) && is_total(two));
    }
    false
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
