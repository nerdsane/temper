//! The one closed expression form that guards, effects and rules lower to (S-IR-04).
//!
//! The operators here are the starting set the IR's value types need, and they grow only by what the
//! corpus translation shows is missing. No host-language function can sit in one. Helper definitions
//! are inlined under the work budget before they reach this (S-TENANT-06). No operator builds text but
//! the library's format function, which the checker treats as opaque, and its digest, opaque the same way.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::kinds::principal::{CallerKind, Cause};
use crate::kinds::record::Stamp;
use crate::values::{Name, Value};

/*~ data { ~*/

/// One expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// A value the spec writes.
    Literal(Value),
    /// What a binder or a match arm holds.
    Bound(Name),
    /// The move's own record, as it was before the move, or the record a single-record rule is about.
    This,
    /// The records of one declared type, as they were before the move, by id.
    Table(Name),
    /// The records of one declared type after the move. Only a step rule may read this, so no guard or
    /// effect can read what another effect wrote.
    NextTable(Name),
    /// A key of the action's input.
    Input(Name),
    /// What the kernel hands a move.
    Context(Context),
    /// Is the move's cause this one? Conditions name it this way, so no spec can write a cause.
    CausedBy(Cause),
    /// Is the move's principal of this kind?
    CallerIs(CallerKind),
    /// Is the move's principal an agent known to be of this kind (S-AUTH-08)? For anyone else it is false, so where
    /// its truth would stop a move the loader refuses it (`Problem::AgentKindReadStops`).
    AgentKindIs(Name),
    /// One field of a record value of a declared type.
    Field {
        of: Box<Expr>,
        record: Name,
        field: Name,
    },
    /// A record value's created or updated time.
    Stamp {
        of: Box<Expr>,
        which: Stamp,
    },
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Many(ManyOp, Vec<Expr>),
    If {
        condition: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    MakeRecord(BTreeMap<Name, Expr>),
    /// A record value with one field replaced.
    With {
        of: Box<Expr>,
        field: Name,
        value: Box<Expr>,
    },
    MakeMap(Vec<(Expr, Expr)>),
    /// A map with one key's value replaced or added.
    Put {
        map: Box<Expr>,
        key: Box<Expr>,
        value: Box<Expr>,
    },
    /// A value of a sum.
    Variant {
        name: Name,
        payload: Option<Box<Expr>>,
    },
    Match {
        on: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    /// An operation that holds each item of a collection in `bound` and evaluates `body`.
    Bind {
        op: BindOp,
        over: Box<Expr>,
        bound: Name,
        body: Box<Expr>,
    },
    /// A fold over a collection, `total` holding what is built so far.
    Fold {
        over: Box<Expr>,
        start: Box<Expr>,
        total: Name,
        bound: Name,
        body: Box<Expr>,
    },
    /// The library's format function: the only text built from values, and opaque to the checker, so
    /// a rule that reads such text is refused.
    Format {
        template: String,
        values: Vec<Expr>,
    },
    /// A cron timer's next time after a moment: a pure function, opaque like format.
    CronNext {
        timer: Name,
        after: Box<Expr>,
    },
    /// The library's digest of a text, in the kernel's own code and opaque like format.
    Digest(Box<Expr>),
    /// One UTC calendar part of a time, in the kernel's own code and opaque like format.
    Calendar {
        part: CalendarPart,
        of: Box<Expr>,
    },
}

/// The UTC calendar parts of a time the library can name, each a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarPart {
    Year,
    /// 1 to 12.
    Month,
    /// 1 to 31.
    Day,
    Hour,
    Minute,
    Second,
    /// 1 for Monday to 7 for Sunday.
    Weekday,
}

/// What the kernel hands every move. Only the kernel builds these, and rules read none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// The commit's time.
    Now,
    Principal,
    /// The person the principal acts for.
    ActingFor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm {
    pub variant: Name,
    pub bound: Option<Name>,
    pub body: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Negate,
    /// How many items a set has.
    Size,
    /// How many items a list has.
    Length,
    Head,
    Tail,
    /// A map's keys.
    Keys,
    /// The person a principal is, or acts for.
    PersonOf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Implies,
    Iff,
    Equal,
    NotEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// A time and a count of milliseconds, giving a time.
    TimePlus,
    /// Two times, giving the count of milliseconds between them.
    TimeBetween,
    /// Does a set hold an item?
    Contains,
    Union,
    Intersection,
    Difference,
    IsSubset,
    /// A list and one more item.
    Append,
    /// Two lists, one after the other.
    Concat,
    /// A list's item at a position.
    At,
    /// A map's value at a key.
    Get,
    /// A parent's id and a part, giving a child's id: the id type's one constructor.
    ChildId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManyOp {
    And,
    Or,
    MakeSet,
    MakeList,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindOp {
    ForAll,
    Exists,
    Filter,
    Transform,
}

/*~ } ~*/

impl Expr {
    /// The expressions directly inside this one.
    pub fn parts(&self) -> Vec<&Expr> {
        match self {
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_) => Vec::new(),
            Expr::Field { of, .. }
            | Expr::Stamp { of, .. }
            | Expr::CronNext { after: of, .. }
            | Expr::Calendar { of, .. }
            | Expr::Digest(of) => vec![of.as_ref()],
            Expr::Unary(_, one) => vec![one.as_ref()],
            Expr::Binary(_, one, two) => vec![one.as_ref(), two.as_ref()],
            Expr::Many(_, items) | Expr::Format { values: items, .. } => items.iter().collect(),
            Expr::If {
                condition,
                then,
                otherwise,
            } => vec![condition.as_ref(), then.as_ref(), otherwise.as_ref()],
            Expr::MakeRecord(fields) => fields.values().collect(),
            Expr::With { of, value, .. } => vec![of.as_ref(), value.as_ref()],
            Expr::MakeMap(entries) => entries.iter().flat_map(|(key, value)| [key, value]).collect(),
            Expr::Put { map, key, value } => vec![map.as_ref(), key.as_ref(), value.as_ref()],
            Expr::Variant { payload, .. } => payload.iter().map(Box::as_ref).collect(),
            Expr::Match { on, arms } => {
                let mut parts = vec![on.as_ref()];
                parts.extend(arms.iter().map(|arm| &arm.body));
                parts
            }
            Expr::Bind { over, body, .. } => vec![over.as_ref(), body.as_ref()],
            Expr::Fold { over, start, body, .. } => vec![over.as_ref(), start.as_ref(), body.as_ref()],
        }
    }
}
