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
    /// No message caused this move, so no record sent it (decision 191 (j)). The loader lets only a move a message caused
    /// read its sender.
    NoSender,
    /// A format's template and its values don't fit each other.
    FormatArguments,
    /// A parent's id and a part make no child's id: the part is empty or holds a `.`, or the whole is no id.
    NotAChildId,
    /// A make names its record by text that is no id's (S-IR-05): empty, past the id bound, or holding a control
    /// character.
    NotAnId,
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

/*@
/// One thing the step asks of what it runs over, with what it asks it of. What `answers` gives for one of these
/// is what that operation means, and that is all the proof of an expression's meaning rests on.
pub enum Asked<T> {
    Input(Name),
    Now,
    Principal,
    ActingFor,
    /// The record whose message this move takes, which the kernel hands it (decision 191 (j)).
    Sender,
    CausedBy(Cause),
    CallerIs(CallerKind),
    AgentKindIs(Name),
    /// What `choose` gives on this condition, given what each of its branches gives, if it can run.
    Choice(T, Option<T>, Option<T>),
    Literal(Value),
    Not(T),
    Equal(T, T),
    Negate(T),
    Add(T, T),
    Subtract(T, T),
    Multiply(T, T),
    Divide(T, T),
    Remainder(T, T),
    Less(T, T),
    LessOrEqual(T, T),
    TimePlus(T, T),
    TimeBetween(T, T),
    MakeSet(Seq<T>),
    Size(T),
    Contains(T, T),
    Union(T, T),
    Intersection(T, T),
    Difference(T, T),
    IsSubset(T, T),
    MakeList(Seq<T>),
    Length(T),
    Head(T),
    Tail(T),
    Append(T, T),
    Concat(T, T),
    At(T, T),
    MakeMap(Seq<(T, T)>),
    Keys(T),
    HasKey(T, T),
    Get(T, T),
    Put(T, T, T),
    MakeRecord(Map<Name, T>),
    Field(T, Name, Name),
    With(T, Name, T),
    Stamp(T, Stamp),
    Stamped(T, Stamp, T),
    Variant(Name, Option<T>),
    IsVariant(T, Name),
    Payload(T, Name),
    NoMatchingArm,
    ChildId(T, T),
    IdOf(Name, T),
    /// A record of this type's id, from the text a make gives (decision 146).
    MadeId(Name, T),
    PersonOf(T),
    Format(Seq<u8>, Seq<T>),
    CronNext(Seq<u8>, Seq<u8>, T),
    Digest(T),
    Calendar(CalendarPart, T),
}

/// A copy of a term is that term.
pub open spec fn copies_are_the_term<T: Clone>() -> bool {
    forall|one: T, copy: T| #[trigger] vstd::pervasive::cloned(one, copy) ==> one == copy
}

/// Two terms compare as equal exactly when they are one term.
pub open spec fn comparing_is_being_one<T: PartialEq>() -> bool {
    forall|one: T, other: T, same: bool| #[trigger] call_ensures(T::eq, (&one, &other), same) ==> same == (one == other)
}

/// All a proof takes of what the step runs over, and `docs/TRUSTED-BASE.md` says why.
pub open spec fn terms_behave<T: Clone + PartialEq>() -> bool {
    copies_are_the_term::<T>() && comparing_is_being_one::<T>()
}

/// That, of what this side runs over.
pub open spec fn side_terms_behave<S: ValueSide>() -> bool {
    terms_behave::<S::Term>()
}

/// An operation did what it says: what it gave, if anything, is what the move's answers say, and they stay the
/// same answers.
pub open spec fn gave<T>(
    answers: spec_fn(Asked<T>) -> Option<T>,
    answers_after: spec_fn(Asked<T>) -> Option<T>,
    asked: Asked<T>,
    made: Step<T>,
) -> bool {
    &&& answers_after == answers
    &&& made matches Ok(value) ==> answers(asked) == Some(value)
}
@*/

/// A copy of one term, which is that term if copies are.
pub fn copy_of<T: Clone>(one: &T) -> T /*@ named copy @*/
/*@ ensures copies_are_the_term::<T>() ==> copy == *one, @*/
{
    let copy = one.clone();
    /*@ proof { assert(vstd::pervasive::cloned(*one, copy)); } @*/
    copy
}

/// Whether these terms compare as equal, which is whether they are one term if comparing says so.
pub fn are_equal<T: PartialEq>(one: &T, two: &T) -> bool /*@ named same @*/
/*@ ensures comparing_is_being_one::<T>() ==> same == (*one == *two), @*/
{
    *one == *two
}

/// What the one step runs over.
pub trait ValueSide: Sized {
    /// A value, or a solver term.
    type Term: Clone + PartialEq;

    /*@
    /// What each operation gives on this move, and nothing else decides it: it is a function of what it is asked
    /// and of the move. A proof of what an expression means is over these, so it holds of what the step runs over,
    /// whatever each operation computes. `docs/TRUSTED-BASE.md` says what is not proved of them yet.
    closed spec fn answers(&self) -> spec_fn(Asked<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    /// Whether a path may go on past this condition.
    closed spec fn goes_on(condition: Self::Term) -> bool {
        vstd::pervasive::arbitrary()
    }

    /// Whether a follow-on that happens only on this condition is in what a move leaves.
    closed spec fn follows_on(condition: Self::Term) -> bool {
        vstd::pervasive::arbitrary()
    }

    /// What a bind gives over this collection, given what its body gives each item.
    closed spec fn for_all_gives(over: Self::Term, body: spec_fn(Self::Term) -> Option<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn exists_gives(over: Self::Term, body: spec_fn(Self::Term) -> Option<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn filter_gives(over: Self::Term, body: spec_fn(Self::Term) -> Option<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn transform_gives(over: Self::Term, body: spec_fn(Self::Term) -> Option<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    /// What a fold gives over this collection from this start, given what its body gives each total and item.
    closed spec fn fold_gives(
        over: Self::Term,
        start: Self::Term,
        body: spec_fn(Self::Term, Self::Term) -> Option<Self::Term>,
    ) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }
    @*/

    // ---- what the kernel hands a move ----

    fn input(&mut self, key: &Name) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Input(*key), made), @*/;
    fn now(&mut self) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Now, made), @*/;
    fn principal(&mut self) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Principal, made), @*/;
    fn acting_for(&mut self) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::ActingFor, made), @*/;
    /// The record whose message this move takes, as an id of its type, which the kernel hands a move a message caused.
    fn sender(&mut self) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Sender, made), @*/;
    fn caused_by(&mut self, cause: Cause) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::CausedBy(cause), made), @*/;
    fn caller_is(&mut self, kind: CallerKind) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::CallerIs(kind), made), @*/;
    fn agent_kind_is(&mut self, kind: &Name) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::AgentKindIs(*kind), made), @*/;

    // ---- how a run goes on ----

    fn may_go_on(&mut self, condition: &Self::Term) -> Step<bool> /*@ named goes @*/
    /*@
        ensures
            final(self).answers() == old(self).answers(),
            goes matches Ok(goes) ==> goes == Self::goes_on(*condition),
    @*/;
    /// Whether a follow-on that happens only on this condition is one the move leaves. Over values it is whether the
    /// condition holds. Over solver terms, where a move is one path whatever the follow-ons, it is kept, and the side
    /// keeps the condition beside it, so its follow-ons read on a move's values are what the step over values leaves.
    fn follows(&mut self, condition: &Self::Term) -> Step<bool> /*@ named kept @*/
    /*@
        ensures
            final(self).answers() == old(self).answers(),
            kept matches Ok(kept) ==> kept == Self::follows_on(*condition),
    @*/;
    fn choose<Then: FnOnce(&mut Self) -> Step<Self::Term>, Otherwise: FnOnce(&mut Self) -> Step<Self::Term>>(
        &mut self,
        condition: &Self::Term,
        then: Then,
        otherwise: Otherwise,
    ) -> Step<Self::Term> /*@ named chosen @*/
        /*@
            requires
                forall|side: &mut Self| (*side).answers() == old(self).answers() ==> #[trigger] then.requires((side,)),
                forall|side: &mut Self| (*side).answers() == old(self).answers() ==> #[trigger] otherwise.requires((side,)),
            ensures
                final(self).answers() == old(self).answers(),
                chosen matches Ok(made) ==> forall|if_then: Option<Self::Term>, if_not: Option<Self::Term>|
                    (forall|side: &mut Self, value: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] then.ensures((side,), Ok::<Self::Term, StepError>(value)) ==> if_then == Some(value))
                    && (forall|side: &mut Self, value: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] otherwise.ensures((side,), Ok::<Self::Term, StepError>(value)) ==> if_not == Some(value))
                    ==> old(self).answers()(Asked::Choice(*condition, if_then, if_not)) == Some(made),
        @*/;
    fn for_all<Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>>(
        &mut self,
        over: &Self::Term,
        body: Body,
    ) -> Step<Self::Term> /*@ named made @*/
        /*@
            requires
                forall|side: &mut Self, item: &Self::Term| (*side).answers() == old(self).answers()
                    ==> #[trigger] body.requires((side, item)),
            ensures
                final(self).answers() == old(self).answers(),
                made matches Ok(value) ==> forall|each: spec_fn(Self::Term) -> Option<Self::Term>|
                    (forall|side: &mut Self, item: &Self::Term, given: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] body.ensures((side, item), Ok::<Self::Term, StepError>(given)) ==> each(*item) == Some(given))
                    ==> Self::for_all_gives(*over, each) == Some(value),
        @*/;
    fn exists<Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>>(
        &mut self,
        over: &Self::Term,
        body: Body,
    ) -> Step<Self::Term> /*@ named made @*/
        /*@
            requires
                forall|side: &mut Self, item: &Self::Term| (*side).answers() == old(self).answers()
                    ==> #[trigger] body.requires((side, item)),
            ensures
                final(self).answers() == old(self).answers(),
                made matches Ok(value) ==> forall|each: spec_fn(Self::Term) -> Option<Self::Term>|
                    (forall|side: &mut Self, item: &Self::Term, given: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] body.ensures((side, item), Ok::<Self::Term, StepError>(given)) ==> each(*item) == Some(given))
                    ==> Self::exists_gives(*over, each) == Some(value),
        @*/;
    fn filter<Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>>(
        &mut self,
        over: &Self::Term,
        body: Body,
    ) -> Step<Self::Term> /*@ named made @*/
        /*@
            requires
                forall|side: &mut Self, item: &Self::Term| (*side).answers() == old(self).answers()
                    ==> #[trigger] body.requires((side, item)),
            ensures
                final(self).answers() == old(self).answers(),
                made matches Ok(value) ==> forall|each: spec_fn(Self::Term) -> Option<Self::Term>|
                    (forall|side: &mut Self, item: &Self::Term, given: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] body.ensures((side, item), Ok::<Self::Term, StepError>(given)) ==> each(*item) == Some(given))
                    ==> Self::filter_gives(*over, each) == Some(value),
        @*/;
    fn transform<Body: FnMut(&mut Self, &Self::Term) -> Step<Self::Term>>(
        &mut self,
        over: &Self::Term,
        body: Body,
    ) -> Step<Self::Term> /*@ named made @*/
        /*@
            requires
                forall|side: &mut Self, item: &Self::Term| (*side).answers() == old(self).answers()
                    ==> #[trigger] body.requires((side, item)),
            ensures
                final(self).answers() == old(self).answers(),
                made matches Ok(value) ==> forall|each: spec_fn(Self::Term) -> Option<Self::Term>|
                    (forall|side: &mut Self, item: &Self::Term, given: Self::Term| (*side).answers() == old(self).answers()
                        && #[trigger] body.ensures((side, item), Ok::<Self::Term, StepError>(given)) ==> each(*item) == Some(given))
                    ==> Self::transform_gives(*over, each) == Some(value),
        @*/;
    fn fold<Body: FnMut(&mut Self, &Self::Term, &Self::Term) -> Step<Self::Term>>(
        &mut self,
        over: &Self::Term,
        start: Self::Term,
        body: Body,
    ) -> Step<Self::Term> /*@ named made @*/
        /*@
            requires
                forall|side: &mut Self, total: &Self::Term, item: &Self::Term| (*side).answers() == old(self).answers()
                    ==> #[trigger] body.requires((side, total, item)),
            ensures
                final(self).answers() == old(self).answers(),
                made matches Ok(value) ==> forall|each: spec_fn(Self::Term, Self::Term) -> Option<Self::Term>|
                    (forall|side: &mut Self, total: &Self::Term, item: &Self::Term, given: Self::Term|
                        (*side).answers() == old(self).answers()
                        && #[trigger] body.ensures((side, total, item), Ok::<Self::Term, StepError>(given))
                        ==> each(*total, *item) == Some(given))
                    ==> Self::fold_gives(*over, start, each) == Some(value),
        @*/;

    // ---- values ----

    fn literal(&mut self, value: &Value) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Literal(*value), made), @*/;
    fn not(&mut self, one: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Not(*one), made), @*/;
    fn equal(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Equal(*one, *two), made), @*/;

    // Integers, and counts of milliseconds.
    fn negate(&mut self, one: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Negate(*one), made), @*/;
    fn add(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Add(*one, *two), made), @*/;
    fn subtract(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Subtract(*one, *two), made), @*/;
    fn multiply(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Multiply(*one, *two), made), @*/;
    fn divide(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Divide(*one, *two), made), @*/;
    fn remainder(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Remainder(*one, *two), made), @*/;
    fn less(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Less(*one, *two), made), @*/;
    fn less_or_equal(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::LessOrEqual(*one, *two), made), @*/;

    // Times.
    fn time_plus(&mut self, time: &Self::Term, count: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::TimePlus(*time, *count), made), @*/;
    fn time_between(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::TimeBetween(*one, *two), made), @*/;

    // Sets.
    fn make_set(&mut self, items: Vec<Self::Term>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::MakeSet(items@), made), @*/;
    fn size(&mut self, set: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Size(*set), made), @*/;
    fn contains(&mut self, set: &Self::Term, item: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Contains(*set, *item), made), @*/;
    fn union(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Union(*one, *two), made), @*/;
    fn intersection(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Intersection(*one, *two), made), @*/;
    fn difference(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Difference(*one, *two), made), @*/;
    fn is_subset(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::IsSubset(*one, *two), made), @*/;

    // Lists.
    fn make_list(&mut self, items: Vec<Self::Term>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::MakeList(items@), made), @*/;
    fn length(&mut self, list: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Length(*list), made), @*/;
    fn head(&mut self, list: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Head(*list), made), @*/;
    fn tail(&mut self, list: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Tail(*list), made), @*/;
    fn append(&mut self, list: &Self::Term, item: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Append(*list, *item), made), @*/;
    fn concat(&mut self, one: &Self::Term, two: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Concat(*one, *two), made), @*/;
    fn at(&mut self, list: &Self::Term, position: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::At(*list, *position), made), @*/;

    // Maps, tables among them.
    fn make_map(&mut self, entries: Vec<(Self::Term, Self::Term)>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::MakeMap(entries@), made), @*/;
    fn keys(&mut self, map: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Keys(*map), made), @*/;
    fn has_key(&mut self, map: &Self::Term, key: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::HasKey(*map, *key), made), @*/;
    fn get(&mut self, map: &Self::Term, key: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Get(*map, *key), made), @*/;
    fn put(&mut self, map: Self::Term, key: &Self::Term, value: Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Put(map, *key, value), made), @*/;

    // Records.
    fn make_record(&mut self, fields: BTreeMap<Name, Self::Term>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::MakeRecord(fields@), made), @*/;
    fn field(&mut self, of: &Self::Term, record: &Name, field: &Name) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Field(*of, *record, *field), made), @*/;
    fn with(&mut self, of: &Self::Term, field: &Name, value: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::With(*of, *field, *value), made), @*/;
    fn stamp(&mut self, of: &Self::Term, which: Stamp) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Stamp(*of, which), made), @*/;
    fn stamped(&mut self, of: &Self::Term, which: Stamp, time: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Stamped(*of, which, *time), made), @*/;

    // Sums.
    fn variant(&mut self, name: &Name, payload: Option<&Self::Term>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Variant(*name, match payload { Some(payload) => Some(*payload), None => None }), made), @*/;
    fn is_variant(&mut self, on: &Self::Term, name: &Name) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::IsVariant(*on, *name), made), @*/;
    fn payload(&mut self, on: &Self::Term, name: &Name) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Payload(*on, *name), made), @*/;
    /// What a match gives when no arm took its value: a stop over values, and over solver terms a term
    /// the condition of the last arm rules out.
    fn no_matching_arm(&mut self) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::NoMatchingArm, made), @*/;

    // Ids and principals.
    fn child_id(&mut self, parent: &Self::Term, part: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::ChildId(*parent, *part), made), @*/;
    /// The same id, as an id of this record type: where a table is keyed by it.
    fn id_of(&mut self, record: &Name, id: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::IdOf(*record, *id), made), @*/;
    /// The id of a record of this type a make names by this text, or an error if the text is no id's (S-IR-05).
    fn made_id(&mut self, record: &Name, text: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::MadeId(*record, *text), made), @*/;
    fn person_of(&mut self, principal: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::PersonOf(*principal), made), @*/;

    // The library's opaque functions, which the checker reads as opaque.
    fn format(&mut self, template: &Text, values: Vec<Self::Term>) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Format(template@, values@), made), @*/;
    fn cron_next(&mut self, schedule: &Text, zone: &Text, after: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::CronNext(schedule@, zone@, *after), made), @*/;
    fn digest(&mut self, text: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Digest(*text), made), @*/;
    fn calendar(&mut self, part: CalendarPart, time: &Self::Term) -> Step<Self::Term> /*@ named made @*/
    /*@ ensures gave(old(self).answers(), final(self).answers(), Asked::Calendar(part, *time), made), @*/;
}

/*@ } @*/
