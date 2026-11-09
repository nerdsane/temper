//! One printed form of an expression, generated from the IR, which no rule reads (S-POLICY-08, S-IR-04).
//!
//! The sheet shows a guard or a rule by the sentence its spec writes. A statement's condition and a module's
//! constraint have no sentence, so this is how the sheet says exactly what they hold. Saying what an operator is
//! called reads its kind, so it is here, where the IR's kinds are read (C-01). Nothing computes from this text.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::values::Value;

/// How the printed form shows what is nested past the deepest level it prints.
const PAST_THE_DEPTH: &str = "...";

/// A literal. What holds a value of its own, or only the kernel could write, shows as the IR holds it.
fn printed_value(value: &Value) -> String {
    match value {
        Value::Bool(truth) => truth.to_string(),
        Value::Int(number) | Value::Milliseconds(number) => number.to_decimal(),
        Value::Text(text) => format!("{text:?}"),
        Value::Sum { variant, payload: None } => variant.as_str().to_string(),
        Value::Time(_)
        | Value::Blob(_)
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

const fn unary_word(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Not => "not",
        UnaryOp::Negate => "minus",
        UnaryOp::Size => "the size of",
        UnaryOp::Length => "the length of",
        UnaryOp::Head => "the head of",
        UnaryOp::Tail => "the tail of",
        UnaryOp::Keys => "the keys of",
        UnaryOp::PersonOf => "the person of",
    }
}

const fn binary_word(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Implies => "implies",
        BinaryOp::Iff => "if and only if",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
        BinaryOp::Less => "<",
        BinaryOp::LessOrEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterOrEqual => ">=",
        BinaryOp::TimePlus => "plus the time",
        BinaryOp::TimeBetween => "minus the time",
        BinaryOp::Contains => "contains",
        BinaryOp::Union => "union",
        BinaryOp::Intersection => "intersection",
        BinaryOp::Difference => "without",
        BinaryOp::IsSubset => "is a subset of",
        BinaryOp::Append => "then the item",
        BinaryOp::Concat => "then the list",
        BinaryOp::At => "at position",
        BinaryOp::Get => "at key",
        BinaryOp::ChildId => "with the child part",
    }
}

const fn bind_word(op: BindOp) -> &'static str {
    match op {
        BindOp::ForAll => "for every",
        BindOp::Exists => "for some",
        BindOp::Filter => "keep each",
        BindOp::Transform => "turn each",
    }
}

const fn context_word(which: Context) -> &'static str {
    match which {
        Context::Now => "now",
        Context::Principal => "the caller",
        Context::ActingFor => "the person it acts for",
    }
}

/// Each of these, printed, between these words.
fn joined<'a>(items: impl Iterator<Item = &'a Expr>, between: &str, below: &Below) -> String {
    let printed: Vec<String> = items.map(|item| at_depth(item, below.child())).collect();
    printed.join(between)
}

fn at_depth(expr: &Expr, depth: DepthLeft) -> String {
    let Ok(below) = depth.deeper() else {
        return PAST_THE_DEPTH.to_string();
    };
    let shown = |part: &Expr| at_depth(part, below.child());
    match expr {
        Expr::Literal(value) => printed_value(value),
        Expr::Bound(name) => name.as_str().to_string(),
        Expr::This => "this".to_string(),
        Expr::Table(record) => format!("every {}", record.as_str()),
        Expr::NextTable(record) => format!("every {} after the move", record.as_str()),
        Expr::Input(key) => format!("input {}", key.as_str()),
        Expr::Context(which) => context_word(*which).to_string(),
        Expr::CausedBy(cause) => format!("caused by {cause:?}"),
        Expr::CallerIs(kind) => format!("the caller is {kind:?}"),
        Expr::AgentKindIs(kind) => format!("the caller is an agent of kind {}", kind.as_str()),
        Expr::Field { of, field, .. } => format!("{} of {}", field.as_str(), shown(of)),
        Expr::Stamp { of, which } => {
            let word = match which {
                Stamp::Created => "created",
                Stamp::Updated => "updated",
            };
            format!("{word} of {}", shown(of))
        }
        Expr::Unary(op, one) => format!("{} {}", unary_word(*op), shown(one)),
        Expr::Binary(op, one, two) => format!("({} {} {})", shown(one), binary_word(*op), shown(two)),
        Expr::Many(ManyOp::And, items) => format!("({})", joined(items.iter(), " and ", &below)),
        Expr::Many(ManyOp::Or, items) => format!("({})", joined(items.iter(), " or ", &below)),
        Expr::Many(ManyOp::MakeSet, items) => format!("set [{}]", joined(items.iter(), ", ", &below)),
        Expr::Many(ManyOp::MakeList, items) => format!("[{}]", joined(items.iter(), ", ", &below)),
        Expr::If {
            condition,
            then,
            otherwise,
        } => format!("if {} then {} else {}", shown(condition), shown(then), shown(otherwise)),
        Expr::MakeRecord(fields) => {
            let each: Vec<String> = fields
                .iter()
                .map(|(field, value)| format!("{}: {}", field.as_str(), shown(value)))
                .collect();
            format!("{{ {} }}", each.join(", "))
        }
        Expr::With { of, field, value } => format!("{} with {} = {}", shown(of), field.as_str(), shown(value)),
        Expr::MakeMap(entries) => {
            let each: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{} -> {}", shown(key), shown(value)))
                .collect();
            format!("map [{}]", each.join(", "))
        }
        Expr::Put { map, key, value } => format!("{} with {} -> {}", shown(map), shown(key), shown(value)),
        Expr::Variant { name, payload: None } => name.as_str().to_string(),
        Expr::Variant {
            name,
            payload: Some(payload),
        } => format!("{}({})", name.as_str(), shown(payload)),
        Expr::Match { on, arms } => {
            let each: Vec<String> = arms
                .iter()
                .map(|arm| format!("{} => {}", arm.variant.as_str(), shown(&arm.body)))
                .collect();
            format!("match {} [{}]", shown(on), each.join("; "))
        }
        Expr::Bind { op, over, bound, body } => {
            format!(
                "{} {} in {}: {}",
                bind_word(*op),
                bound.as_str(),
                shown(over),
                shown(body)
            )
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => format!(
            "over each {} in {}, from {} as {}: {}",
            bound.as_str(),
            shown(over),
            shown(start),
            total.as_str(),
            shown(body)
        ),
        Expr::Format { template, values } => {
            format!("format {template:?} [{}]", joined(values.iter(), ", ", &below))
        }
        Expr::CronNext { timer, after } => format!("{} next after {}", timer.as_str(), shown(after)),
        Expr::Digest(of) => format!("the digest of {}", shown(of)),
        Expr::Calendar { part, of } => format!("the {part:?} of {}", shown(of)),
    }
}

/// What this expression says, in one line a person can read.
pub fn printed(expr: &Expr) -> String {
    at_depth(expr, DepthLeft::of(RECURSION))
}
