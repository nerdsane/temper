use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::DepthLeft;
use temper_ir::values::{Name, Value};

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
    NoForm,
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
        return CedarForm::NoForm;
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
        Expr::OwnId => CedarForm::NoForm,
        Expr::Sender => CedarForm::NoForm,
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
        Expr::Bound(_)
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => CedarForm::NoForm,
    }
}

pub fn forbidden_as_of_kind(kind: &Name) -> CedarForm<'_> {
    CedarForm::Or(vec![CedarForm::AgentOfKind(kind), CedarForm::AgentOfNoKnownKind])
}

fn unary(op: UnaryOp, one: CedarForm<'_>) -> CedarForm<'_> {
    match op {
        UnaryOp::Not => CedarForm::Not(Box::new(one)),
        UnaryOp::Negate => CedarForm::Negate(Box::new(one)),
        UnaryOp::PersonOf | UnaryOp::ParentOf | UnaryOp::Size | UnaryOp::Length => CedarForm::NoForm,
        UnaryOp::Head | UnaryOp::Tail | UnaryOp::Keys => CedarForm::NoForm,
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
        BinaryOp::Divide
        | BinaryOp::Remainder
        | BinaryOp::Union
        | BinaryOp::Intersection
        | BinaryOp::Difference
        | BinaryOp::Append
        | BinaryOp::Concat
        | BinaryOp::At
        | BinaryOp::Get
        | BinaryOp::ChildId => return CedarForm::NoForm,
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
