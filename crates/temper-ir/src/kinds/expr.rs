//! The one closed expression form that guards, effects and rules lower to (S-IR-04).
//!
//! The operators here are the starting set the IR's value types need, and they grow only by what the
//! corpus translation shows is missing. No host-language function can sit in one. Helper definitions
//! are inlined under the work budget before they reach this (S-TENANT-06). No operator builds text but
//! the library's format function, which the checker treats as opaque, and its digest, opaque the same way.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use crate::kinds::principal::{CallerKind, Cause};
use crate::kinds::record::Stamp;
use crate::sorted::SortedMap;
use crate::values::{Name, Text, Value};
//@ use vstd::prelude::*;
/*~ use vstd::std_specs::iter::IteratorSpec; ~*/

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
    /// The id of the move's own record, as an id of its own type: the record a first move makes or a later move is on. Only
    /// a make's id reads it (S-IR-02, S-WORK-05, decision 164 (s)).
    OwnId,
    /// The record whose message this move takes, as an id of its type, which the kernel hands the move from the message it
    /// delivered, as it hands it the time, so no sender writes it and none can forge it. Only a move a message caused has
    /// one, and only such a move reads it (S-IR-02, S-WORK-05, decision 191 (j)). It sits beside `This` and not in
    /// [`Context`], since the loader must say where it is read and reads no operator (C-01).
    Sender,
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
    MakeRecord(SortedMap<Name, Expr>),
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
        template: Text,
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

//@ verus! {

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

//@ #[verifier::external_type_specification]
//@ pub struct ExExpr(Expr);

/// What the kernel hands every move. Only the kernel builds these, and rules read none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    /// The commit's time.
    Now,
    Principal,
    /// The person the principal acts for.
    ActingFor,
}

//@ #[verifier::external_type_specification]
//@ pub struct ExMatchArm(MatchArm);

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
    /// The id of the parent a child's id names. The loader writes it only over the move's own id, as the key of a lookup
    /// of its parent's table or as an intent's target, in a move of a child type, or in a rule over an id it binds, as
    /// the key of a lookup, so the kernel and not the author reads that id (S-IR-04, decision 204 (c)).
    ParentOf,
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

//@ } // verus!

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArm {
    pub variant: Name,
    pub bound: Option<Name>,
    pub body: Expr,
}

/*~ } ~*/

/*~ verus! { ~*/

/*~
impl Expr {
    /// Is that expression directly inside this one?
    pub open spec fn holds_part(self, part: Expr) -> bool {
        match self {
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(_)
            | Expr::NextTable(_)
            | Expr::Input(_)
            | Expr::Context(_)
            | Expr::CausedBy(_)
            | Expr::CallerIs(_)
            | Expr::AgentKindIs(_) => false,
            Expr::Field { of, .. }
            | Expr::Stamp { of, .. }
            | Expr::CronNext { after: of, .. }
            | Expr::Calendar { of, .. }
            | Expr::Digest(of)
            | Expr::Unary(_, of) => part == *of,
            Expr::Binary(_, one, two) | Expr::With { of: one, value: two, .. } => part == *one || part == *two,
            Expr::Many(_, items) | Expr::Format { values: items, .. } => items@.contains(part),
            Expr::If { condition: one, then: two, otherwise: three }
            | Expr::Put { map: one, key: two, value: three } => part == *one || part == *two || part == *three,
            Expr::MakeRecord(fields) => exists|at: int| {
                &&& 0 <= at < fields@.len()
                &&& part == (#[trigger] fields@[at]).1
            },
            Expr::MakeMap(entries) => exists|at: int| {
                &&& 0 <= at < entries@.len()
                &&& part == (#[trigger] entries@[at]).0 || part == entries@[at].1
            },
            Expr::Variant { payload, .. } => payload matches Some(one) && part == *one,
            Expr::Match { on, arms } => part == *on || exists|at: int| {
                &&& 0 <= at < arms@.len()
                &&& part == (#[trigger] arms@[at]).body
            },
            Expr::Bind { over: one, body: two, .. } => part == *one || part == *two,
            Expr::Fold { over: one, start: two, body: three, .. } => part == *one || part == *two || part == *three,
        }
    }
}
~*/

/// Each of these in order.
fn each_of(items: &[Expr]) -> Vec<&Expr> /*~ named each ~*/
/*~ ensures forall|part: Expr| items@.contains(part) <==> each@.contains(&part), ~*/
{
    let mut each = Vec::new();
    for item in /*~ it: ~*/ items.iter()
    /*~
        invariant
            each@.len() == it.index@,
            forall|at: int| 0 <= at < it.index@ ==> each@[at] == items@[at],
    ~*/
    {
        each.push(item);
    }
    /*~
    proof {
        assert forall|part: Expr| items@.contains(part) implies each@.contains(&part) by {
            let at = choose|at: int| 0 <= at < items@.len() && items@[at] == part;
            assert(each@[at] == part);
        }
    }
    ~*/
    each
}

fn one_part(one: &Expr) -> Vec<&Expr> /*~ named parts ~*/
/*~ ensures forall|part: Expr| part == *one <==> parts@.contains(&part), ~*/
{
    let parts = vec![one];
    /*~ proof { assert(parts@[0] == *one); } ~*/
    parts
}

fn two_parts<'a>(one: &'a Expr, two: &'a Expr) -> Vec<&'a Expr> /*~ named parts ~*/
/*~ ensures forall|part: Expr| (part == *one || part == *two) <==> parts@.contains(&part), ~*/
{
    let parts = vec![one, two];
    /*~ proof { assert(parts@[0] == *one && parts@[1] == *two); } ~*/
    parts
}

fn three_parts<'a>(one: &'a Expr, two: &'a Expr, three: &'a Expr) -> Vec<&'a Expr> /*~ named parts ~*/
/*~ ensures forall|part: Expr| (part == *one || part == *two || part == *three) <==> parts@.contains(&part), ~*/
{
    let parts = vec![one, two, three];
    /*~ proof { assert(parts@[0] == *one && parts@[1] == *two && parts@[2] == *three); } ~*/
    parts
}

impl Expr {
    /// The expressions directly inside this one.
    pub fn parts(&self) -> Vec<&Expr> /*~ named parts ~*/
    /*~
        ensures
            forall|part: Expr| self.holds_part(part) <==> parts@.contains(&part),
    ~*/ {
        match self {
            Expr::Literal(_)
            | Expr::Bound(_)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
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
            | Expr::Digest(of)
            | Expr::Unary(_, of) => one_part(of),
            Expr::Binary(_, one, two)
            | Expr::With {
                of: one, value: two, ..
            } => two_parts(one, two),
            Expr::Many(_, items) | Expr::Format { values: items, .. } => each_of(items.as_slice()),
            Expr::If {
                condition: one,
                then: two,
                otherwise: three,
            }
            | Expr::Put {
                map: one,
                key: two,
                value: three,
            }
            | Expr::Fold {
                over: one,
                start: two,
                body: three,
                ..
            } => three_parts(one, two, three),
            Expr::MakeRecord(fields) => {
                let mut parts = Vec::new();
                let entries = fields.entries();
                for entry in /*~ it: ~*/ entries.iter()
                /*~
                    invariant
                        entries@ == fields@,
                        parts@.len() == it.index@,
                        forall|at: int| 0 <= at < it.index@ ==> parts@[at] == fields@[at].1,
                ~*/
                {
                    parts.push(&entry.1);
                }
                /*~
                proof {
                    assert forall|part: Expr| parts@.contains(&part) implies self.holds_part(part) by {
                        let at = choose|at: int| 0 <= at < parts@.len() && parts@[at] == part;
                        assert(part == fields@[at].1);
                    }
                    assert forall|part: Expr| self.holds_part(part) implies parts@.contains(&part) by {
                        let at = choose|at: int| 0 <= at < fields@.len() && part == fields@[at].1;
                        assert(parts@[at] == part);
                    }
                }
                ~*/
                parts
            }
            Expr::MakeMap(entries) => {
                let mut parts = Vec::new();
                for entry in /*~ it: ~*/ entries.iter()
                /*~
                    invariant
                        parts@.len() == 2 * it.index@,
                        forall|at: int| 0 <= at < it.index@ ==> {
                            &&& parts@[2 * at] == entries@[at].0
                            &&& parts@[2 * at + 1] == entries@[at].1
                        },
                ~*/
                {
                    parts.push(&entry.0);
                    parts.push(&entry.1);
                }
                /*~
                proof {
                    assert forall|part: Expr| parts@.contains(&part) implies self.holds_part(part) by {
                        let place = choose|place: int| 0 <= place < parts@.len() && parts@[place] == part;
                        let at = place / 2;
                        assert(0 <= at < entries@.len());
                        assert(place == 2 * at || place == 2 * at + 1);
                        assert(part == entries@[at].0 || part == entries@[at].1);
                    }
                    assert forall|part: Expr| self.holds_part(part) implies parts@.contains(&part) by {
                        let at = choose|at: int| 0 <= at < entries@.len()
                            && (part == entries@[at].0 || part == entries@[at].1);
                        if part == entries@[at].0 {
                            assert(parts@[2 * at] == part);
                        } else {
                            assert(parts@[2 * at + 1] == part);
                        }
                    }
                }
                ~*/
                parts
            }
            Expr::Variant { payload, .. } => match payload {
                Some(one) => one_part(one),
                None => Vec::new(),
            },
            Expr::Match { on, arms } => {
                let mut parts = vec![&**on];
                for arm in /*~ it: ~*/ arms.iter()
                /*~
                    invariant
                        parts@.len() == 1 + it.index@,
                        parts@[0] == **on,
                        forall|at: int| 0 <= at < it.index@ ==> parts@[at + 1] == arms@[at].body,
                ~*/
                {
                    parts.push(&arm.body);
                }
                /*~
                proof {
                    assert forall|part: Expr| parts@.contains(&part) implies self.holds_part(part) by {
                        let place = choose|place: int| 0 <= place < parts@.len() && parts@[place] == part;
                        if place > 0 {
                            assert(part == arms@[place - 1].body);
                        }
                    }
                    assert forall|part: Expr| self.holds_part(part) implies parts@.contains(&part) by {
                        if part == **on {
                            assert(parts@[0] == part);
                        } else {
                            let at = choose|at: int| 0 <= at < arms@.len() && part == arms@[at].body;
                            assert(parts@[at + 1] == part);
                        }
                    }
                }
                ~*/
                parts
            }
            Expr::Bind {
                over: one, body: two, ..
            } => two_parts(one, two),
        }
    }
}

/*~ } ~*/
