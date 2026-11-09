//! A condition's one printed form, generated from the IR (S-POLICY-06), for whoever reads a guard that refused them.
//! It says what the spec wrote and holds no value of any record. No rule reads it, and nothing compares it.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::expr::Expr;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Time, Value};

/// What a part past the depth limit prints as. A loaded condition is within that limit, so none does.
const CUT_SHORT: &str = "...";

/// This condition's printed form.
pub fn printed(condition: &Expr) -> String {
    printed_within(condition, DepthLeft::of(RECURSION))
}

fn literal(value: &Value) -> String {
    match value {
        Value::Bool(truth) => truth.to_string(),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => number.to_decimal(),
        Value::Text(text) => format!("{text:?}"),
        Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => format!("{value:?}"),
    }
}

fn printed_within(expr: &Expr, depth: DepthLeft) -> String {
    let Ok(below) = depth.deeper() else {
        return String::from(CUT_SHORT);
    };
    let part = |one: &Expr| printed_within(one, below.child());
    let parts = |items: &[Expr]| items.iter().map(part).collect::<Vec<_>>().join(", ");
    match expr {
        Expr::Literal(value) => literal(value),
        Expr::Bound(name) | Expr::Table(name) => String::from(name.as_str()),
        Expr::This => String::from("this"),
        Expr::NextTable(name) => format!("next({})", name.as_str()),
        Expr::Input(key) => format!("input({})", key.as_str()),
        Expr::Context(which) => format!("{which:?}"),
        Expr::CausedBy(cause) => format!("caused_by({cause:?})"),
        Expr::CallerIs(kind) => format!("caller_is({kind:?})"),
        Expr::AgentKindIs(kind) => format!("agent_kind_is({})", kind.as_str()),
        Expr::Field { of, field, .. } => format!("field({}, {})", part(of), field.as_str()),
        Expr::Stamp { of, which } => format!("stamp({}, {which:?})", part(of)),
        Expr::Unary(op, one) => format!("{op:?}({})", part(one)),
        Expr::Binary(op, one, other) => format!("{op:?}({}, {})", part(one), part(other)),
        Expr::Many(op, items) => format!("{op:?}({})", parts(items)),
        Expr::If {
            condition,
            then,
            otherwise,
        } => format!("if {} then {} else {}", part(condition), part(then), part(otherwise)),
        Expr::MakeRecord(fields) => {
            let each: Vec<String> = fields
                .iter()
                .map(|(name, value)| format!("{}: {}", name.as_str(), part(value)))
                .collect();
            format!("{{{}}}", each.join(", "))
        }
        Expr::With { of, field, value } => format!("{} with {}: {}", part(of), field.as_str(), part(value)),
        Expr::MakeMap(entries) => {
            let each: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}: {}", part(key), part(value)))
                .collect();
            format!("map({})", each.join(", "))
        }
        Expr::Put { map, key, value } => format!("put({}, {}, {})", part(map), part(key), part(value)),
        Expr::Variant { name, payload } => match payload {
            Some(payload) => format!("{}({})", name.as_str(), part(payload)),
            None => String::from(name.as_str()),
        },
        Expr::Match { on, arms } => {
            let each: Vec<String> = arms
                .iter()
                .map(|arm| match &arm.bound {
                    Some(bound) => format!("{}({}) => {}", arm.variant.as_str(), bound.as_str(), part(&arm.body)),
                    None => format!("{} => {}", arm.variant.as_str(), part(&arm.body)),
                })
                .collect();
            format!("match {} {{ {} }}", part(on), each.join(", "))
        }
        Expr::Bind { op, over, bound, body } => {
            format!("{op:?}({} in {}, {})", bound.as_str(), part(over), part(body))
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => format!(
            "fold({} in {}, {} from {}, {})",
            bound.as_str(),
            part(over),
            total.as_str(),
            part(start),
            part(body)
        ),
        Expr::Format { template, values } => format!("format({template:?}, {})", parts(values)),
        Expr::CronNext { timer, after } => format!("cron_next({}, {})", timer.as_str(), part(after)),
        Expr::Digest(one) => format!("digest({})", part(one)),
        Expr::Calendar { part: which, of } => format!("{which:?}({})", part(of)),
    }
}
