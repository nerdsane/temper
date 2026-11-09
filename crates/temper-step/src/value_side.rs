//! The value trait: what the one step asks of whatever it runs over (S-VERIFY-05, C-01).
//!
//! Each method is one operation on terms, and no method names an IR kind, so an implementor reads no
//! kind and the step's one `match` on the IR stays the only one. Values give the runtime, the simulator
//! and the explorer their answers. Solver terms give the prover the same step as a formula.
//!
//! The three methods that decide how a run goes on are what lets one step serve both:
//!
//! - `may_go_on` says whether the path may go on past a condition. Values answer with its truth. Solver
//!   terms note it as a condition of the move and go on, so the formula they build is the move's
//!   condition and what it leaves if that holds.
//! - `choose` gives one of two terms. Values run only the branch the condition picks, so a branch that
//!   would stop (a division by zero the condition rules out) never runs. Solver terms run both and
//!   build their choice of the two.
//! - `for_all`, `exists`, `filter`, `transform` and `fold` run a body for each item. Values loop.
//!   Solver terms run it however they encode a collection.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::Stamp;
use temper_ir::values::{Name, Text, Value};

/*@ data { @*/

/// Why evaluating part of a move could not go on. The move is refused for it, and a rule that could not
/// be read counts as broken, never as passed. Nothing here holds text from a value (C-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    /// It went past a limit, the depth of an expression or the work of a move.
    Limit(LimitReached),
    /// An operation met a value it has no meaning for.
    WrongType {
        operation: &'static str,
    },
    DivideByZero,
    /// A count of milliseconds would go below zero.
    NegativeMilliseconds,
    /// The head or tail of an empty list.
    EmptyList,
    /// A list has no item at this position.
    NoSuchPosition,
    /// A map has no value at this key.
    NoSuchKey,
    /// No binder holds this name.
    Unbound(Name),
    /// A record value has no such field.
    NoSuchField(Name),
    /// A move's input has no such key.
    NoSuchInput(Name),
    /// `This` is read where there is no one record to read.
    NoRecordHere,
    /// The actor was given no table of this record type.
    NoSuchTable(Name),
    /// The IR names a record type or a timer it does not declare, which the loader refuses.
    NotDeclared(Name),
    /// No arm of a match takes this variant.
    NoMatchingArm,
    /// A variant holds no payload, or not this variant's.
    NoPayload(Name),
    /// The move's principal acts for no person.
    NoPerson,
    /// A format's template and its values don't fit each other.
    FormatArguments,
    /// A parent's id and a part make no child's id: the part is empty or holds a `.`, or the whole is no id.
    NotAChildId,
    /// A cron's next time is S-WORK-10's, and that function has not landed. A cron timer's move is
    /// refused until it does.
    NoCronFunction,
    /// Something above stopped this declared effect, named by what it writes or where it goes. The move is
    /// refused by that name (S-COMMIT-02), and what stopped it stays out of the answer.
    EffectCannotApply {
        effect: Name,
    },
    /// A time too far from the epoch to have a calendar date.
    TimeOffTheCalendar,
}

/*@ } @*/

/*@ verus! { @*/

pub type Step<T> = Result<T, StepError>;

/// What the one step runs over.
pub trait ValueSide {
    /// A value, or a solver term.
    type Term: Clone + PartialEq;

    // ---- what the kernel hands a move ----

    fn input(&mut self, key: &Name) -> Step<Self::Term>;
    fn now(&mut self) -> Step<Self::Term>;
    fn principal(&mut self) -> Step<Self::Term>;
    fn acting_for(&mut self) -> Step<Self::Term>;
    fn caused_by(&mut self, cause: Cause) -> Step<Self::Term>;
    fn caller_is(&mut self, kind: CallerKind) -> Step<Self::Term>;

    // ---- how a run goes on ----

    fn may_go_on(&mut self, condition: &Self::Term) -> Step<bool>;
    fn choose<Then, Otherwise>(&mut self, condition: &Self::Term, then: Then, otherwise: Otherwise) -> Step<Self::Term>
    where
        Then: FnOnce(&mut Self) -> Step<Self::Term>,
        Otherwise: FnOnce(&mut Self) -> Step<Self::Term>;
    fn for_all<Body>(&mut self, over: &Self::Term, body: Body) -> Step<Self::Term>
    where
        Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>;
    fn exists<Body>(&mut self, over: &Self::Term, body: Body) -> Step<Self::Term>
    where
        Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>;
    fn filter<Body>(&mut self, over: &Self::Term, body: Body) -> Step<Self::Term>
    where
        Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>;
    fn transform<Body>(&mut self, over: &Self::Term, body: Body) -> Step<Self::Term>
    where
        Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>;
    fn fold<Body>(&mut self, over: &Self::Term, start: Self::Term, body: Body) -> Step<Self::Term>
    where
        Body: FnMut(&mut Self, &Self::Term, &Self::Term) -> Step<Self::Term>;

    // ---- values ----

    fn literal(&mut self, value: &Value) -> Step<Self::Term>;
    fn not(&mut self, one: &Self::Term) -> Step<Self::Term>;
    fn equal(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;

    // Integers, and counts of milliseconds.
    fn negate(&mut self, one: &Self::Term) -> Step<Self::Term>;
    fn add(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn subtract(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn multiply(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn divide(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn remainder(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn less(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn less_or_equal(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;

    // Times.
    fn time_plus(&mut self, time: &Self::Term, count: &Self::Term) -> Step<Self::Term>;
    fn time_between(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;

    // Sets.
    fn make_set(&mut self, items: Vec<Self::Term>) -> Step<Self::Term>;
    fn size(&mut self, set: &Self::Term) -> Step<Self::Term>;
    fn contains(&mut self, set: &Self::Term, item: &Self::Term) -> Step<Self::Term>;
    fn union(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn intersection(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn difference(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn is_subset(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;

    // Lists.
    fn make_list(&mut self, items: Vec<Self::Term>) -> Step<Self::Term>;
    fn length(&mut self, list: &Self::Term) -> Step<Self::Term>;
    fn head(&mut self, list: &Self::Term) -> Step<Self::Term>;
    fn tail(&mut self, list: &Self::Term) -> Step<Self::Term>;
    fn append(&mut self, list: &Self::Term, item: &Self::Term) -> Step<Self::Term>;
    fn concat(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term>;
    fn at(&mut self, list: &Self::Term, position: &Self::Term) -> Step<Self::Term>;

    // Maps, tables among them.
    fn make_map(&mut self, entries: Vec<(Self::Term, Self::Term)>) -> Step<Self::Term>;
    fn keys(&mut self, map: &Self::Term) -> Step<Self::Term>;
    fn has_key(&mut self, map: &Self::Term, key: &Self::Term) -> Step<Self::Term>;
    fn get(&mut self, map: &Self::Term, key: &Self::Term) -> Step<Self::Term>;
    fn put(&mut self, map: Self::Term, key: &Self::Term, value: Self::Term) -> Step<Self::Term>;

    // Records.
    fn make_record(&mut self, fields: BTreeMap<Name, Self::Term>) -> Step<Self::Term>;
    fn field(&mut self, of: &Self::Term, record: &Name, field: &Name) -> Step<Self::Term>;
    fn with(&mut self, of: &Self::Term, field: &Name, value: &Self::Term) -> Step<Self::Term>;
    fn stamp(&mut self, of: &Self::Term, which: Stamp) -> Step<Self::Term>;
    fn stamped(&mut self, of: &Self::Term, which: Stamp, time: &Self::Term) -> Step<Self::Term>;

    // Sums.
    fn variant(&mut self, name: &Name, payload: Option<&Self::Term>) -> Step<Self::Term>;
    fn is_variant(&mut self, on: &Self::Term, name: &Name) -> Step<Self::Term>;
    fn payload(&mut self, on: &Self::Term, name: &Name) -> Step<Self::Term>;
    /// What a match gives when no arm took its value: a stop over values, and over solver terms a term
    /// the condition of the last arm rules out.
    fn no_matching_arm(&mut self) -> Step<Self::Term>;

    // Ids and principals.
    fn child_id(&mut self, parent: &Self::Term, part: &Self::Term) -> Step<Self::Term>;
    /// The same id, as an id of this record type: where a table is keyed by it.
    fn id_of(&mut self, record: &Name, id: &Self::Term) -> Step<Self::Term>;
    fn person_of(&mut self, principal: &Self::Term) -> Step<Self::Term>;

    // The library's opaque functions, which the checker reads as opaque.
    fn format(&mut self, template: &Text, values: Vec<Self::Term>) -> Step<Self::Term>;
    fn cron_next(&mut self, schedule: &Text, zone: &Text, after: &Self::Term) -> Step<Self::Term>;
    fn digest(&mut self, text: &Self::Term) -> Step<Self::Term>;
    fn calendar(&mut self, part: CalendarPart, time: &Self::Term) -> Step<Self::Term>;
}

/*@ } @*/
