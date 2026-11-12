//! What a policy statement's condition says in Cedar's own forms (S-POLICY-02, S-AUTH-11).
//!
//! What each operator means to Cedar is a meaning, so it is here, where the IR's kinds are read (C-01), and this crate
//! links no Cedar. A [`CedarForm`] holds nothing but what Cedar's syntax tree has, so `temper-policy` makes Cedar's node
//! from each of its nodes, decides nothing and reads no expression, and no text passes between them (S-POLICY-02).
//!
//! This tree exists to keep `checks/49-one-owner` and `checks/49-policy-typed` as they are: the first lets only this
//! crate read an expression, and the second lets the door read no text. A condition's part with no form in Cedar stays
//! in the tree as [`CedarForm::NoForm`], which the door makes into an engine error, so it is never dropped.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::limits::DepthLeft;
use temper_ir::values::{Name, Value};

/// The keys of a policy request's context, which a condition reads and the door fills. Record data sits only under
/// `RESOURCE` and input only under `INPUT`, so neither can reach the others.
pub const ACTING_FOR: &str = "acting_for";
pub const CAUSE: &str = "cause";
pub const NOW: &str = "now";
pub const INPUT: &str = "input";
pub const RESOURCE: &str = "resource";
/// The person the principal is, or acts for.
pub const PERSON: &str = "person";
/// What a sum's value holds, as Cedar holds one.
pub const VARIANT: &str = "variant";
pub const PAYLOAD: &str = "payload";

/// One node of Cedar's syntax tree, or a part of a condition that has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CedarForm<'a> {
    /// Cedar has no form for this part, so evaluating it must end the move as an engine error.
    NoForm,
    Literal(&'a Value),
    Text(&'a str),
    Truth(bool),
    /// The value that says this was the move's cause.
    Cause(Cause),
    Principal,
    Resource,
    Context,
    Attribute(Box<Self>, &'a str),
    /// Is this of the entity type of this kind of caller?
    IsCaller(Box<Self>, CallerKind),
    /// Is the principal an agent known to be of this kind (S-AUTH-08)?
    AgentOfKind(&'a Name),
    /// Is the principal an agent no list says the kind of?
    AgentOfNoKnownKind,
    Not(Box<Self>),
    Negate(Box<Self>),
    Two(CedarTwo, Box<Self>, Box<Self>),
    If(Box<Self>, Box<Self>, Box<Self>),
    /// Never empty: what no item means is [`CedarForm::Truth`].
    And(Vec<Self>),
    /// Never empty, the same.
    Or(Vec<Self>),
    Set(Vec<Self>),
    Record(Vec<(String, Self)>),
}

/// Cedar's forms that take two.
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

/// A condition's expression in Cedar's forms. Past these levels it has no form.
pub fn form_of<'a>(expr: &'a Expr, depth: DepthLeft) -> CedarForm<'a> {
    let Ok(below) = depth.deeper() else {
        return CedarForm::NoForm;
    };
    let form = |part: &'a Expr| form_of(part, below.child());
    let boxed = |part: &'a Expr| Box::new(form(part));
    // A statement's own record is under the request's resource, and only there.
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
        // Only a make's id reads it, and no policy condition does.
        Expr::OwnId => CedarForm::NoForm,
        // Only a move a message caused reads its sender, and no policy condition does.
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
        // Only the request's own principal has a person a request holds.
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
        // Cedar has no binder, no table, no way to build a changed value, no text from values, no digest and no
        // calendar.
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

/// Who a forbid naming an agent's kind holds for: an agent of that kind, and an agent of no known kind, which could
/// be of that kind, so a kind that is absent or off its list never widens what a caller may do (S-AUTH-08).
pub fn forbidden_as_of_kind(kind: &Name) -> CedarForm<'_> {
    CedarForm::Or(vec![CedarForm::AgentOfKind(kind), CedarForm::AgentOfNoKnownKind])
}

fn unary(op: UnaryOp, one: CedarForm<'_>) -> CedarForm<'_> {
    match op {
        UnaryOp::Not => CedarForm::Not(Box::new(one)),
        UnaryOp::Negate => CedarForm::Negate(Box::new(one)),
        UnaryOp::PersonOf | UnaryOp::Size | UnaryOp::Length | UnaryOp::Head | UnaryOp::Tail | UnaryOp::Keys => {
            CedarForm::NoForm
        }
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
        // The count between two times, whichever comes first, as the step reads it. A subtraction alone would read one
        // the other way round as below zero, so a forbid saying how long ago something was would never hold.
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
        // Cedar's sets have no order and hold nothing twice, so a list is a record by position, and two lists are equal
        // just when they are item by item.
        ManyOp::MakeList => CedarForm::Record(
            items
                .into_iter()
                .enumerate()
                .map(|(at, item)| (at.to_string(), item))
                .collect(),
        ),
    }
}
