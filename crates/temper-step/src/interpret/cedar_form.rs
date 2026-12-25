use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, Time, Value};

pub const ACTING_FOR: &str = "acting_for";
pub const CAUSE: &str = "cause";
pub const NOW: &str = "now";
pub const INPUT: &str = "input";
pub const RESOURCE: &str = "resource";
pub const PERSON: &str = "person";
pub const VARIANT: &str = "variant";
pub const PAYLOAD: &str = "payload";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CedarForm<'a> {
    /// A part Cedar has no form for, named as admission names it when it refuses a statement holding one.
    NoForm(&'static str),
    Literal(&'a Value),
    Text(&'a str),
    Truth(bool),
    Cause(Cause),
    Principal,
    Resource,
    Context,
    Attribute(Box<Self>, &'a str),
    IsCaller(Box<Self>, CallerKind),
    AgentOfKind(&'a Name),
    AgentOfNoKnownKind,
    Not(Box<Self>),
    Negate(Box<Self>),
    Two(CedarTwo, Box<Self>, Box<Self>),
    If(Box<Self>, Box<Self>, Box<Self>),
    And(Vec<Self>),
    Or(Vec<Self>),
    Set(Vec<Self>),
    Record(Vec<(String, Self)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CedarTwo {
    Equal,
    NotEqual,
    Add,
    Subtract,
    Multiply,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Contains,
    ContainsAll,
}

fn in_context(key: &str) -> CedarForm<'_> {
    CedarForm::Attribute(Box::new(CedarForm::Context), key)
}

pub fn form_of<'a>(expr: &'a Expr, depth: DepthLeft) -> CedarForm<'a> {
    let Ok(below) = depth.deeper() else {
        return CedarForm::NoForm(TOO_DEEP);
    };
    let form = |part: &'a Expr| form_of(part, below.child());
    let boxed = |part: &'a Expr| Box::new(form(part));
    let holder = |of: &'a Expr| {
        let of = form(of);
        if matches!(of, CedarForm::Resource) {
            in_context(RESOURCE)
        } else {
            of
        }
    };
    match expr {
        Expr::Literal(value) => CedarForm::Literal(value),
        Expr::This => CedarForm::Resource,
        Expr::OwnId => CedarForm::NoForm("its own id"),
        Expr::Sender => CedarForm::NoForm("the sender"),
        Expr::Input(key) => CedarForm::Attribute(Box::new(in_context(INPUT)), key.as_str()),
        Expr::Context(Context::Now) => in_context(NOW),
        Expr::Context(Context::Principal) => CedarForm::Principal,
        Expr::Context(Context::ActingFor) => in_context(ACTING_FOR),
        Expr::CausedBy(cause) => CedarForm::Two(
            CedarTwo::Equal,
            Box::new(in_context(CAUSE)),
            Box::new(CedarForm::Cause(*cause)),
        ),
        Expr::CallerIs(kind) => CedarForm::IsCaller(Box::new(CedarForm::Principal), *kind),
        Expr::AgentKindIs(kind) => CedarForm::AgentOfKind(kind),
        Expr::Field { of, field, .. } => CedarForm::Attribute(Box::new(holder(of)), field.as_str()),
        Expr::Stamp { of, which } => {
            let [created, updated] = STAMP_NAMES;
            let name = match which {
                Stamp::Created => created,
                Stamp::Updated => updated,
            };
            CedarForm::Attribute(Box::new(holder(of)), name)
        }
        Expr::Unary(UnaryOp::PersonOf, one) if matches!(**one, Expr::Context(Context::Principal)) => in_context(PERSON),
        Expr::Unary(op, one) => unary(*op, form(one)),
        Expr::Binary(op, one, two) => binary(*op, form(one), form(two)),
        Expr::Many(op, items) => many(*op, items.iter().map(form).collect()),
        Expr::If {
            condition,
            then,
            otherwise,
        } => CedarForm::If(boxed(condition), boxed(then), boxed(otherwise)),
        Expr::MakeRecord(fields) => CedarForm::Record(
            fields
                .iter()
                .map(|(key, field)| (key.as_str().to_string(), form(field)))
                .collect(),
        ),
        Expr::Variant { name, payload } => {
            let mut pairs = vec![(VARIANT.to_string(), CedarForm::Text(name.as_str()))];
            if let Some(payload) = payload {
                pairs.push((PAYLOAD.to_string(), form(payload)));
            }
            CedarForm::Record(pairs)
        }
        Expr::Bound(_) => CedarForm::NoForm("a binder"),
        Expr::Table(_) => CedarForm::NoForm("a table"),
        Expr::NextTable(_) => CedarForm::NoForm("a next table"),
        Expr::With { .. } => CedarForm::NoForm("a record with a field changed"),
        Expr::MakeMap(_) => CedarForm::NoForm("a map"),
        Expr::Put { .. } => CedarForm::NoForm("a map with a key put"),
        Expr::Match { .. } => CedarForm::NoForm("a match"),
        Expr::Bind { op: BindOp::Filter, .. } => CedarForm::NoForm("a filter"),
        Expr::Bind {
            op: BindOp::Transform, ..
        } => CedarForm::NoForm("a transform"),
        Expr::Bind {
            op: BindOp::ForAll | BindOp::Exists,
            ..
        } => CedarForm::NoForm("a quantifier"),
        Expr::Fold { .. } => CedarForm::NoForm("a fold"),
        Expr::Format { .. } => CedarForm::NoForm("a format"),
        Expr::CronNext { .. } => CedarForm::NoForm("a timer's next time"),
        Expr::Digest(_) => CedarForm::NoForm("a digest"),
        Expr::Calendar { .. } => CedarForm::NoForm("a calendar part"),
    }
}

pub fn forbidden_as_of_kind(kind: &Name) -> CedarForm<'_> {
    CedarForm::Or(vec![CedarForm::AgentOfKind(kind), CedarForm::AgentOfNoKnownKind])
}

fn unary(op: UnaryOp, one: CedarForm<'_>) -> CedarForm<'_> {
    match op {
        UnaryOp::Not => CedarForm::Not(Box::new(one)),
        UnaryOp::Negate => CedarForm::Negate(Box::new(one)),
        UnaryOp::PersonOf => CedarForm::NoForm("the person of anyone but the caller"),
        UnaryOp::ParentOf => CedarForm::NoForm("a parent's id"),
        UnaryOp::Size => CedarForm::NoForm("a size"),
        UnaryOp::Length => CedarForm::NoForm("a length"),
        UnaryOp::Head => CedarForm::NoForm("a head"),
        UnaryOp::Tail => CedarForm::NoForm("a tail"),
        UnaryOp::Keys => CedarForm::NoForm("a map's keys"),
    }
}

fn binary<'a>(op: BinaryOp, one: CedarForm<'a>, two: CedarForm<'a>) -> CedarForm<'a> {
    let which = match op {
        BinaryOp::Implies => return CedarForm::Or(vec![CedarForm::Not(Box::new(one)), two]),
        BinaryOp::IsSubset => return CedarForm::Two(CedarTwo::ContainsAll, Box::new(two), Box::new(one)),
        BinaryOp::Iff | BinaryOp::Equal => CedarTwo::Equal,
        BinaryOp::NotEqual => CedarTwo::NotEqual,
        BinaryOp::Add | BinaryOp::TimePlus => CedarTwo::Add,
        BinaryOp::Subtract => CedarTwo::Subtract,
        BinaryOp::TimeBetween => {
            let earlier_first = CedarForm::Two(CedarTwo::Less, Box::new(one.clone()), Box::new(two.clone()));
            let the_other_way = CedarForm::Two(CedarTwo::Subtract, Box::new(two.clone()), Box::new(one.clone()));
            let this_way = CedarForm::Two(CedarTwo::Subtract, Box::new(one), Box::new(two));
            return CedarForm::If(Box::new(earlier_first), Box::new(the_other_way), Box::new(this_way));
        }
        BinaryOp::Multiply => CedarTwo::Multiply,
        BinaryOp::Less => CedarTwo::Less,
        BinaryOp::LessOrEqual => CedarTwo::LessOrEqual,
        BinaryOp::Greater => CedarTwo::Greater,
        BinaryOp::GreaterOrEqual => CedarTwo::GreaterOrEqual,
        BinaryOp::Contains => CedarTwo::Contains,
        BinaryOp::Divide => return CedarForm::NoForm("division"),
        BinaryOp::Remainder => return CedarForm::NoForm("remainder"),
        BinaryOp::Union => return CedarForm::NoForm("a union"),
        BinaryOp::Intersection => return CedarForm::NoForm("an intersection"),
        BinaryOp::Difference => return CedarForm::NoForm("a difference"),
        BinaryOp::Append => return CedarForm::NoForm("an append"),
        BinaryOp::Concat => return CedarForm::NoForm("a concat"),
        BinaryOp::At => return CedarForm::NoForm("a position"),
        BinaryOp::Get => return CedarForm::NoForm("a map's value"),
        BinaryOp::ChildId => return CedarForm::NoForm("a child's id"),
    };
    CedarForm::Two(which, Box::new(one), Box::new(two))
}

fn many(op: ManyOp, items: Vec<CedarForm<'_>>) -> CedarForm<'_> {
    match op {
        ManyOp::And if items.is_empty() => CedarForm::Truth(true),
        ManyOp::And => CedarForm::And(items),
        ManyOp::Or if items.is_empty() => CedarForm::Truth(false),
        ManyOp::Or => CedarForm::Or(items),
        ManyOp::MakeSet => CedarForm::Set(items),
        ManyOp::MakeList => CedarForm::Record(
            items
                .into_iter()
                .enumerate()
                .map(|(at, item)| (at.to_string(), item))
                .collect(),
        ),
    }
}

/// The part named for a condition nested deeper than the policy's translation goes.
pub const TOO_DEEP: &str = "a condition nested too deep";

/// The first part of a statement's condition, outermost first, that Cedar is given no form for: one [`form_of`] gives
/// none, a literal Cedar can't hold, or one nested past [`RECURSION`] levels as the policy's translation counts them.
/// The authorizer answers every request that reaches such a statement with an engine error, so admission refuses it, naming
/// the part (S-POLICY-02); the authorizer's translation counts as this does, so what this passes has its form there.
pub fn without_form(condition: &Expr) -> Option<&'static str> {
    form_without_form(&form_of(condition, DepthLeft::of(RECURSION)), DepthLeft::of(RECURSION))
}

fn form_without_form(form: &CedarForm<'_>, depth: DepthLeft) -> Option<&'static str> {
    let Ok(below) = depth.deeper() else {
        return Some(TOO_DEEP);
    };
    match form {
        CedarForm::NoForm(part) => Some(*part),
        CedarForm::Literal(value) => value_without_form(value, below.child()),
        CedarForm::Text(_)
        | CedarForm::Truth(_)
        | CedarForm::Cause(_)
        | CedarForm::Principal
        | CedarForm::Resource
        | CedarForm::Context
        | CedarForm::AgentOfKind(_)
        | CedarForm::AgentOfNoKnownKind => None,
        CedarForm::Attribute(one, _) | CedarForm::IsCaller(one, _) | CedarForm::Not(one) | CedarForm::Negate(one) => {
            form_without_form(one, below.child())
        }
        CedarForm::Two(_, one, other) => first_form([&**one, &**other], &below),
        CedarForm::If(condition, then, otherwise) => first_form([&**condition, &**then, &**otherwise], &below),
        // A join spends a level of its own before its parts, and joins nothing when it has none.
        CedarForm::And(items) | CedarForm::Or(items) => match below.child().deeper() {
            Err(_) => Some(TOO_DEEP),
            Ok(_) if items.is_empty() => Some("a join of nothing"),
            Ok(joined) => first_form(items, &joined),
        },
        CedarForm::Set(items) => first_form(items, &below),
        CedarForm::Record(pairs) => first_form(pairs.iter().map(|(_, part)| part), &below),
    }
}

fn first_form<'f, 'a: 'f>(parts: impl IntoIterator<Item = &'f CedarForm<'a>>, below: &Below) -> Option<&'static str> {
    parts
        .into_iter()
        .find_map(|part| form_without_form(part, below.child()))
}

fn first_value<'v>(parts: impl IntoIterator<Item = &'v Value>, below: &Below) -> Option<&'static str> {
    parts
        .into_iter()
        .find_map(|part| value_without_form(part, below.child()))
}

/// Whether Cedar holds a value written in a condition, as the authorizer's translation writes it.
fn value_without_form(value: &Value, depth: DepthLeft) -> Option<&'static str> {
    let Ok(below) = depth.deeper() else {
        return Some(TOO_DEEP);
    };
    match value {
        Value::Int(int) | Value::Milliseconds(int) | Value::Time(Time(int)) => {
            long_of(int).is_none().then_some("a number Cedar can't hold")
        }
        Value::Blob(Blob { size, .. }) => i64::try_from(size.0).is_err().then_some("a blob size Cedar can't hold"),
        Value::Record(fields) => first_value(fields.into_iter().map(|(_, field)| field), &below),
        Value::List(items) => first_value(items, &below),
        Value::Set(items) => first_value(items, &below),
        Value::Map(entries) => first_value(entries.into_iter().flat_map(|(key, entry)| [key, entry]), &below),
        Value::Sum { payload, .. } => first_value(payload.iter().map(|payload| &**payload), &below),
        Value::Bool(_)
        | Value::Text(_)
        | Value::Bytes(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => None,
    }
}

/// A number as Cedar holds it, a 64-bit integer, if it is one.
pub fn long_of(int: &Int) -> Option<i64> {
    let magnitude = int.magnitude().iter().try_fold(0_i128, |total, byte| {
        total.checked_mul(256)?.checked_add(i128::from(*byte))
    })?;
    let signed = if int.is_negative() {
        magnitude.checked_neg()?
    } else {
        magnitude
    };
    i64::try_from(signed).ok()
}
