//! The obligation builder: what a rule's proof must meet, and so the one place in this crate that reads
//! what an operator means (`checks/49-one-owner`). So far that is how a rule counts records (S-IR-04,
//! S-VERIFY-03), which the loader's checks ask it, the one step over solver terms (`on_terms`, S-VERIFY-05), and an
//! app's rules as questions for a proof (`questions`), and a module contract's constraints as Verus states them
//! (`module_spec`).

pub mod module_spec;
pub mod on_terms;
mod questions;
mod sorted_terms;
mod text_means;
mod truth_text;

pub use questions::{Asking, NoQuestion, RuleObligation, obligations_of, reach_of};

use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use temper_ir::kinds::rule::AggregateForm;
use temper_ir::values::{Name, Value};

/// The form this one expression has, if it has one. Only the whole shape counts: a sum of anything but
/// one field, or a fold that does more than add, is none of them.
pub fn aggregate_form(expr: &Expr) -> Option<AggregateForm> {
    if let Expr::Unary(UnaryOp::Size, counted) = expr {
        if keys_of_a_table(counted).is_some() {
            return Some(AggregateForm::CountOfRecords);
        }
        if let Expr::Bind {
            op: BindOp::Filter,
            over,
            ..
        } = counted.as_ref()
            && keys_of_a_table(over).is_some()
        {
            return Some(AggregateForm::CountWhere);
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
        return Some(AggregateForm::SumOfField);
    }
    None
}

/// Does this one expression count records, by a size, a length or a fold? What it counts inside one stored
/// value it reads like any other value, so that is no count of records.
pub fn counts_records(expr: &Expr) -> bool {
    if let Expr::Unary(UnaryOp::Size | UnaryOp::Length, over) = expr {
        return !is_one_stored_value(over) && reads_a_table(over);
    }
    if let Expr::Fold { over, start, body, .. } = expr {
        return (!is_one_stored_value(over) && reads_a_table(over)) || reads_a_table(start) || reads_a_table(body);
    }
    false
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

/// A collection one record's field holds, which is one stored value, whatever record the field is of.
fn is_one_stored_value(expr: &Expr) -> bool {
    if let Expr::Unary(UnaryOp::Keys, held) = expr {
        return matches!(held.as_ref(), Expr::Field { .. });
    }
    matches!(expr, Expr::Field { .. })
}

/// Does this expression read a table of records, anywhere inside it?
fn reads_a_table(expr: &Expr) -> bool {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if matches!(current, Expr::Table(_) | Expr::NextTable(_)) {
            return true;
        }
        pending.extend(current.parts());
    }
    false
}
