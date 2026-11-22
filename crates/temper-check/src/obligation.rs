pub mod module_spec;
pub mod on_terms;
mod questions;
mod sorted_terms;
mod text_means;
mod truth_text;

pub use questions::{Asking, NoQuestion, RuleObligation, kind_of, obligations_of, reach_of};

use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use temper_ir::kinds::rule::AggregateForm;
use temper_ir::values::{Name, Value};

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

pub fn counts_records(expr: &Expr) -> bool {
    if let Expr::Unary(UnaryOp::Size | UnaryOp::Length, over) = expr {
        return !is_one_stored_value(over) && reads_a_table(over);
    }
    if let Expr::Fold { over, start, body, .. } = expr {
        return (!is_one_stored_value(over) && reads_a_table(over)) || reads_a_table(start) || reads_a_table(body);
    }
    false
}

fn keys_of_a_table(expr: &Expr) -> Option<&Expr> {
    if let Expr::Unary(UnaryOp::Keys, table) = expr
        && matches!(table.as_ref(), Expr::Table(_) | Expr::NextTable(_))
    {
        return Some(table);
    }
    None
}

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

fn is_one_stored_value(expr: &Expr) -> bool {
    if let Expr::Unary(UnaryOp::Keys, held) = expr {
        return matches!(held.as_ref(), Expr::Field { .. });
    }
    matches!(expr, Expr::Field { .. })
}

/// Every expression under this one, itself included: depth first, the last part pushed visited first.
pub(crate) fn subexpressions(expr: &Expr) -> impl Iterator<Item = &Expr> {
    let mut pending = alloc::vec![expr];
    core::iter::from_fn(move || {
        let current = pending.pop()?;
        pending.extend(current.parts());
        Some(current)
    })
}

fn reads_a_table(expr: &Expr) -> bool {
    subexpressions(expr).any(|current| matches!(current, Expr::Table(_) | Expr::NextTable(_)))
}
