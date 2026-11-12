//! The one step: what an expression means, and what one action does (S-VERIFY-05, C-01).
//!
//! This file holds the one `match` that gives the IR's kinds their meaning, [`cedar_form`] says what those of a
//! policy statement's condition mean in Cedar's forms, and [`reads_and_writes`] says what an app's moves read and
//! write, by where its kinds put each expression. It runs over any
//! [`ValueSide`]: the runtime, the simulator and the explorer pass values through `one_move::step`, and
//! the prover calls [`transition`] and [`evaluate`] with solver terms. A guard, an effect and a follow-on
//! all read the records as they were before the move, so the next records are one expression.
//!
//! A timer's wait is the one thing read later: it is read as the move leaves its record, since a first
//! move arms a timer on a record that did not exist before it.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
/*@ use temper_ir::kinds::action::Require; @*/
/*@ use temper_ir::kinds::first_record; @*/
/*@ use temper_ir::kinds::record::Field; @*/
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
/*@ use temper_ir::kinds::expr::MatchArm; @*/
/*@ use temper_ir::kinds::first_timer; @*/
use temper_ir::kinds::policy::Grantable;
use temper_ir::kinds::record::{Record, Stamp};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{Below, DepthLeft, RECORDS_A_COUNT_TAKES};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Int, Name, Value};

use crate::value_side::{Step, StepError, ValueSide};
/*@ use crate::value_side::{Asked, copies_are_the_term, side_terms_behave, terms_behave}; @*/
/*@ use vstd::std_specs::iter::IteratorSpec; @*/

pub mod cedar_form;
pub mod printed_form;
pub mod reads_and_writes;

/*@ verus! { @*/

/// One actor's records: per record type, a map from each id to its record.
pub type Tables<T> = BTreeMap<Name, T>;

/// One thing a binder holds, with what the binders around it hold.
struct Binding<'a, T> {
    name: &'a Name,
    value: T,
    outer: Option<&'a Binding<'a, T>>,
}

/// What an expression may read where it sits.
pub struct Frame<'a, T> {
    app: &'a App,
    tables: &'a Tables<T>,
    next_tables: Option<&'a Tables<T>>,
    this: Option<&'a T>,
    this_id: Option<&'a T>,
    bound: Option<&'a Binding<'a, T>>,
}

/*@
/// A frame that reads these tables and nothing else.
pub closed spec fn frame_over<'a, T>(app: &'a App, tables: &'a Tables<T>) -> Frame<'a, T> {
    Frame {
        app,
        tables,
        next_tables: None,
        this: None,
        this_id: None,
        bound: None,
    }
}

/// This frame, reading these as the records after the move.
pub closed spec fn reading_after_move<'a, T>(frame: Frame<'a, T>, next: &'a Tables<T>) -> Frame<'a, T> {
    Frame {
        app: frame.app,
        tables: frame.tables,
        next_tables: Some(next),
        this: frame.this,
        this_id: frame.this_id,
        bound: frame.bound,
    }
}

/// This frame, reading this record and id as its own.
pub closed spec fn reading_own<'a, T>(frame: Frame<'a, T>, this: &'a T, id: &'a T) -> Frame<'a, T> {
    Frame {
        app: frame.app,
        tables: frame.tables,
        next_tables: frame.next_tables,
        this: Some(this),
        this_id: Some(id),
        bound: frame.bound,
    }
}

/// This frame, reading this id as its own and no record: a first move's, whose record isn't there yet.
pub closed spec fn reading_own_id<'a, T>(frame: Frame<'a, T>, id: &'a T) -> Frame<'a, T> {
    Frame {
        app: frame.app,
        tables: frame.tables,
        next_tables: frame.next_tables,
        this: frame.this,
        this_id: Some(id),
        bound: frame.bound,
    }
}
@*/

impl<'a, T> Frame<'a, T> {
    /*@
    /// The app this frame's expressions are of.
    pub closed spec fn reads_app(&self) -> App {
        *self.app
    }

    /// The records `Expr::Table` reads.
    pub closed spec fn reads_tables(&self) -> Tables<T> {
        *self.tables
    }

    /// The records `Expr::NextTable` reads, if it can.
    pub closed spec fn reads_next(&self) -> Option<Tables<T>> {
        match self.next_tables {
            Some(tables) => Some(*tables),
            None => None,
        }
    }

    /// The record `Expr::This` reads and its id, if it can.
    pub closed spec fn reads_own(&self) -> Option<(T, T)> {
        match (self.this, self.this_id) {
            (Some(this), Some(id)) => Some((*this, *id)),
            _ => None,
        }
    }

    /// No binder holds anything yet.
    pub closed spec fn binds_nothing(&self) -> bool {
        self.bound is None
    }
    @*/

    /// `Expr::Table` reads `tables`, and nothing else can be read until a method below adds it.
    pub fn over(app: &'a App, tables: &'a Tables<T>) -> Self /*@ named fresh @*/
    /*@
        ensures
            fresh.reads_app() == *app,
            fresh.reads_tables() == *tables,
            fresh.reads_next() is None,
            fresh.reads_own() is None,
            fresh.binds_nothing(),
            fresh == frame_over(app, tables),
    @*/ {
        Self {
            app,
            tables,
            next_tables: None,
            this: None,
            this_id: None,
            bound: None,
        }
    }

    /// `Expr::This` reads this record, and a child's id is made from this id.
    pub fn reading_this(self, this: &'a T, id: &'a T) -> Self /*@ named it_reads @*/
    /*@
        ensures
            it_reads.reads_app() == self.reads_app(),
            it_reads.reads_tables() == self.reads_tables(),
            it_reads.reads_next() == self.reads_next(),
            it_reads.reads_own() == Some((*this, *id)),
            it_reads.binds_nothing() == self.binds_nothing(),
            it_reads == reading_own(self, this, id),
    @*/ {
        Self {
            this: Some(this),
            this_id: Some(id),
            ..self
        }
    }

    /// A first move's frame: no record yet for `Expr::This` to read, and the id the move makes it under, which is what
    /// its make's id reads as its own id (S-IR-02, decision 164 (s)).
    pub fn reading_own_id(self, id: &'a T) -> Self /*@ named it_reads @*/
    /*@
        ensures
            it_reads.reads_app() == self.reads_app(),
            it_reads.reads_tables() == self.reads_tables(),
            it_reads.reads_next() == self.reads_next(),
            it_reads.binds_nothing() == self.binds_nothing(),
            it_reads == reading_own_id(self, id),
    @*/ {
        Self {
            this_id: Some(id),
            ..self
        }
    }

    /// `Expr::NextTable` reads these tables: a step rule's records after the move.
    pub fn reading_next(self, next_tables: &'a Tables<T>) -> Self /*@ named it_reads @*/
    /*@
        ensures
            it_reads.reads_app() == self.reads_app(),
            it_reads.reads_tables() == self.reads_tables(),
            it_reads.reads_next() == Some(*next_tables),
            it_reads.reads_own() == self.reads_own(),
            it_reads.binds_nothing() == self.binds_nothing(),
            it_reads == reading_after_move(self, next_tables),
    @*/ {
        Self {
            next_tables: Some(next_tables),
            ..self
        }
    }
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// What the binders around an expression hold for this name: the innermost that holds it.
spec fn bound_in<'a, T>(bound: Option<&'a Binding<'a, T>>, name: Name) -> Option<T>
    decreases bound,
{
    match bound {
        Some(binding) => if binding.name@ == name@ { Some(binding.value) } else { bound_in(binding.outer, name) },
        None => None,
    }
}

/// This frame with one more binder around what it reads.
spec fn holding_one<'a, T>(frame: Frame<'a, T>, name: Name, value: T) -> Frame<'a, T> {
    Frame {
        app: frame.app,
        tables: frame.tables,
        next_tables: frame.next_tables,
        this: frame.this,
        this_id: frame.this_id,
        bound: Some(&Binding { name: &name, value, outer: frame.bound }),
    }
}

/// The table of this record type among these, if it has one.
pub open spec fn table_in<T>(tables: Tables<T>, record: Name) -> Option<T> {
    if tables@.contains_key(record) { Some(tables@[record]) } else { None }
}

/// What an operator on one side means.
spec fn unary_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    op: UnaryOp,
    one: S::Term,
) -> Option<S::Term> {
    match op {
        UnaryOp::Not => answers(Asked::Not(one)),
        UnaryOp::Negate => answers(Asked::Negate(one)),
        UnaryOp::Size => answers(Asked::Size(one)),
        UnaryOp::Length => answers(Asked::Length(one)),
        UnaryOp::Head => answers(Asked::Head(one)),
        UnaryOp::Tail => answers(Asked::Tail(one)),
        UnaryOp::Keys => answers(Asked::Keys(one)),
        UnaryOp::PersonOf => answers(Asked::PersonOf(one)),
    }
}

/// What an operator on both its sides means. `second` is, for `implies`, the choice its first side made, and
/// "greater" is "less" with its sides turned round.
spec fn binary_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    op: BinaryOp,
    first: S::Term,
    second: S::Term,
) -> Option<S::Term> {
    match op {
        BinaryOp::Implies => Some(second),
        BinaryOp::Iff | BinaryOp::Equal => answers(Asked::Equal(first, second)),
        BinaryOp::NotEqual => match answers(Asked::Equal(first, second)) {
            Some(equal) => answers(Asked::Not(equal)),
            None => None,
        },
        BinaryOp::Add => answers(Asked::Add(first, second)),
        BinaryOp::Subtract => answers(Asked::Subtract(first, second)),
        BinaryOp::Multiply => answers(Asked::Multiply(first, second)),
        BinaryOp::Divide => answers(Asked::Divide(first, second)),
        BinaryOp::Remainder => answers(Asked::Remainder(first, second)),
        BinaryOp::Less => answers(Asked::Less(first, second)),
        BinaryOp::LessOrEqual => answers(Asked::LessOrEqual(first, second)),
        BinaryOp::Greater => answers(Asked::Less(second, first)),
        BinaryOp::GreaterOrEqual => answers(Asked::LessOrEqual(second, first)),
        BinaryOp::TimePlus => answers(Asked::TimePlus(first, second)),
        BinaryOp::TimeBetween => answers(Asked::TimeBetween(first, second)),
        BinaryOp::Contains => answers(Asked::Contains(first, second)),
        BinaryOp::Union => answers(Asked::Union(first, second)),
        BinaryOp::Intersection => answers(Asked::Intersection(first, second)),
        BinaryOp::Difference => answers(Asked::Difference(first, second)),
        BinaryOp::IsSubset => answers(Asked::IsSubset(first, second)),
        BinaryOp::Append => answers(Asked::Append(first, second)),
        BinaryOp::Concat => answers(Asked::Concat(first, second)),
        BinaryOp::At => answers(Asked::At(first, second)),
        BinaryOp::Get => answers(Asked::Get(first, second)),
        BinaryOp::ChildId => answers(Asked::ChildId(first, second)),
    }
}

/// `and` over the first `count` items: each goes on only from what the ones before it left.
spec fn and_upto<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    items: Seq<Expr>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<S::Term>
    decreases below, count,
{
    if count == 0 || count > items.len() {
        answers(Asked::Literal(Value::Bool(true)))
    } else {
        match and_upto::<S>(answers, items, frame, below, (count - 1) as nat) {
            Some(all) => answers(Asked::Choice(
                all,
                means::<S>(answers, items[count - 1], frame, below),
                answers(Asked::Literal(Value::Bool(false))),
            )),
            None => None,
        }
    }
}

/// `or` over the first `count` items: each goes on only from what the ones before it left.
spec fn or_upto<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    items: Seq<Expr>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<S::Term>
    decreases below, count,
{
    if count == 0 || count > items.len() {
        answers(Asked::Literal(Value::Bool(false)))
    } else {
        match or_upto::<S>(answers, items, frame, below, (count - 1) as nat) {
            Some(any) => answers(Asked::Choice(
                any,
                answers(Asked::Literal(Value::Bool(true))),
                means::<S>(answers, items[count - 1], frame, below),
            )),
            None => None,
        }
    }
}

/// What each of the first `count` items means, if each means something.
spec fn values_upto<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    items: Seq<Expr>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<Seq<S::Term>>
    decreases below, count,
{
    if count == 0 || count > items.len() {
        Some(Seq::empty())
    } else {
        match (values_upto::<S>(answers, items, frame, below, (count - 1) as nat), means::<S>(answers, items[count - 1], frame, below)) {
            (Some(before), Some(value)) => Some(before.push(value)),
            _ => None,
        }
    }
}

/// What each key and value of the first `count` entries means, if each means something.
spec fn entries_upto<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    entries: Seq<(Expr, Expr)>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<Seq<(S::Term, S::Term)>>
    decreases below, count,
{
    if count == 0 || count > entries.len() {
        Some(Seq::empty())
    } else {
        let entry = entries[count - 1];
        match (
            entries_upto::<S>(answers, entries, frame, below, (count - 1) as nat),
            means::<S>(answers, entry.0, frame, below),
            means::<S>(answers, entry.1, frame, below),
        ) {
            (Some(before), Some(key), Some(value)) => Some(before.push((key, value))),
            _ => None,
        }
    }
}

/// What each of the first `count` fields of a record means, if each means something.
spec fn fields_upto<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    fields: Seq<(Name, Expr)>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<Map<Name, S::Term>>
    decreases below, count,
{
    if count == 0 || count > fields.len() {
        Some(Map::empty())
    } else {
        let field = fields[count - 1];
        match (fields_upto::<S>(answers, fields, frame, below, (count - 1) as nat), means::<S>(answers, field.1, frame, below)) {
            (Some(before), Some(value)) => Some(before.insert(field.0, value)),
            _ => None,
        }
    }
}

/// What each field of a record means, if each means something.
pub closed spec fn fields_mean<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    fields: Seq<(Name, Expr)>,
    frame: Frame<'_, S::Term>,
    below: nat,
) -> Option<Map<Name, S::Term>>
    decreases below, fields.len() + 1,
{
    fields_upto::<S>(answers, fields, frame, below, fields.len())
}

/// What this arm's body means for a value it takes, holding that value's payload if the arm binds one.
spec fn arm_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    on: S::Term,
    arm: MatchArm,
    frame: Frame<'_, S::Term>,
    below: nat,
) -> Option<S::Term>
    decreases below, 1nat,
{
    match arm.bound {
        Some(name) => match answers(Asked::Payload(on, arm.variant)) {
            Some(payload) => means::<S>(answers, arm.body, holding_one(frame, name, payload), below),
            None => None,
        },
        None => means::<S>(answers, arm.body, frame, below),
    }
}

/// What the last `count` arms of a match give, from the last arm back: an arm's own variant runs its body, and any
/// other leaves what the arms after it gave.
spec fn arms_after<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    on: S::Term,
    arms: Seq<MatchArm>,
    frame: Frame<'_, S::Term>,
    below: nat,
    count: nat,
) -> Option<S::Term>
    decreases below, count + 1,
{
    if count == 0 || count > arms.len() {
        answers(Asked::NoMatchingArm)
    } else {
        let arm = arms[arms.len() - count];
        match answers(Asked::IsVariant(on, arm.variant)) {
            Some(takes_it) => answers(Asked::Choice(
                takes_it,
                arm_means::<S>(answers, on, arm, frame, below),
                arms_after::<S>(answers, on, arms, frame, below, (count - 1) as nat),
            )),
            None => None,
        }
    }
}

/// The record type of this table, if this is a table.
spec fn table_named(one: Expr) -> Option<Name> {
    if one is Table {
        Some(one->Table_0)
    } else if one is NextTable {
        Some(one->NextTable_0)
    } else {
        None
    }
}

/// The record type of the table this operation looks an id up in, if it looks one up in a table: `child_id` starts from
/// its parent's id, and a table is keyed by its own type's.
spec fn table_looked_up(op: BinaryOp, one: Expr) -> Option<Name> {
    if op is Get {
        table_named(one)
    } else if op is Contains && one is Unary && one->Unary_0 is Keys {
        table_named(*one->Unary_1)
    } else {
        None
    }
}

/// What an expression means on this move, reading what this frame reads, with this many levels left: what the
/// one step gives for it, over whatever it runs over (S-VERIFY-05). Past those levels it means nothing, and
/// the step stops. `and`, `or`, `implies`, `if` and a match are the side's choice of what their branches mean, so
/// that a branch not taken over values can stop and the rest still means something.
pub closed spec fn means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    expr: Expr,
    frame: Frame<'_, S::Term>,
    levels: nat,
) -> Option<S::Term>
    decreases levels, 0nat,
{
    if levels == 0 {
        None
    } else {
        let below = (levels - 1) as nat;
        match expr {
            Expr::Literal(value) => answers(Asked::Literal(value)),
            Expr::Bound(name) => bound_in(frame.bound, name),
            Expr::This => match frame.this {
                Some(this) => Some(*this),
                None => None,
            },
            // The move's own record's id, as the frame holds it: what a make's id may read.
            Expr::OwnId => match frame.this_id {
                Some(id) => Some(*id),
                None => None,
            },
            // The record whose message this move takes, as the kernel hands it (decision 191 (j)).
            Expr::Sender => answers(Asked::Sender),
            Expr::Table(record) => table_in(*frame.tables, record),
            Expr::NextTable(record) => match frame.next_tables {
                Some(tables) => table_in(*tables, record),
                None => None,
            },
            Expr::Input(key) => answers(Asked::Input(key)),
            Expr::Context(Context::Now) => answers(Asked::Now),
            Expr::Context(Context::Principal) => answers(Asked::Principal),
            Expr::Context(Context::ActingFor) => answers(Asked::ActingFor),
            Expr::CausedBy(cause) => answers(Asked::CausedBy(cause)),
            Expr::CallerIs(kind) => answers(Asked::CallerIs(kind)),
            Expr::AgentKindIs(kind) => answers(Asked::AgentKindIs(kind)),
            Expr::Field { of, record, field } => match means::<S>(answers, *of, frame, below) {
                Some(of) => answers(Asked::Field(of, record, field)),
                None => None,
            },
            Expr::Stamp { of, which } => match means::<S>(answers, *of, frame, below) {
                Some(of) => answers(Asked::Stamp(of, which)),
                None => None,
            },
            Expr::Unary(op, one) => match means::<S>(answers, *one, frame, below) {
                Some(one) => unary_means::<S>(answers, op, one),
                None => None,
            },
            Expr::Binary(op, one, two) => {
                // A child's parent, said as the move's own record, is that record's id.
                let first = if op is ChildId && *one is This {
                    match frame.this_id {
                        Some(id) => Some(*id),
                        None => None,
                    }
                } else {
                    means::<S>(answers, *one, frame, below)
                };
                match first {
                    Some(first) => {
                        let second = if op is Implies {
                            answers(Asked::Choice(
                                first,
                                means::<S>(answers, *two, frame, below),
                                answers(Asked::Literal(Value::Bool(true))),
                            ))
                        } else {
                            means::<S>(answers, *two, frame, below)
                        };
                        match second {
                            // A table is keyed by ids of its own type, whatever made this one.
                            Some(second) => match table_looked_up(op, *one) {
                                Some(record) => match answers(Asked::IdOf(record, second)) {
                                    Some(second) => binary_means::<S>(answers, op, first, second),
                                    None => None,
                                },
                                None => binary_means::<S>(answers, op, first, second),
                            },
                            None => None,
                        }
                    },
                    None => None,
                }
            },
            Expr::Many(ManyOp::And, items) => and_upto::<S>(answers, items@, frame, below, items@.len()),
            Expr::Many(ManyOp::Or, items) => or_upto::<S>(answers, items@, frame, below, items@.len()),
            Expr::Many(ManyOp::MakeSet, items) => match values_upto::<S>(answers, items@, frame, below, items@.len()) {
                Some(values) => answers(Asked::MakeSet(values)),
                None => None,
            },
            Expr::Many(ManyOp::MakeList, items) => match values_upto::<S>(answers, items@, frame, below, items@.len()) {
                Some(values) => answers(Asked::MakeList(values)),
                None => None,
            },
            Expr::If { condition, then, otherwise } => match means::<S>(answers, *condition, frame, below) {
                Some(condition) => answers(Asked::Choice(
                    condition,
                    means::<S>(answers, *then, frame, below),
                    means::<S>(answers, *otherwise, frame, below),
                )),
                None => None,
            },
            Expr::MakeRecord(fields) => match fields_mean::<S>(answers, fields@, frame, below) {
                Some(made) => answers(Asked::MakeRecord(made)),
                None => None,
            },
            Expr::With { of, field, value } => {
                match (means::<S>(answers, *of, frame, below), means::<S>(answers, *value, frame, below)) {
                    (Some(of), Some(value)) => answers(Asked::With(of, field, value)),
                    _ => None,
                }
            },
            Expr::MakeMap(entries) => match entries_upto::<S>(answers, entries@, frame, below, entries@.len()) {
                Some(made) => answers(Asked::MakeMap(made)),
                None => None,
            },
            Expr::Put { map, key, value } => {
                match (
                    means::<S>(answers, *map, frame, below),
                    means::<S>(answers, *key, frame, below),
                    means::<S>(answers, *value, frame, below),
                ) {
                    (Some(map), Some(key), Some(value)) => answers(Asked::Put(map, key, value)),
                    _ => None,
                }
            },
            Expr::Variant { name, payload } => match payload {
                Some(payload) => match means::<S>(answers, *payload, frame, below) {
                    Some(payload) => answers(Asked::Variant(name, Some(payload))),
                    None => None,
                },
                None => answers(Asked::Variant(name, None)),
            },
            Expr::Match { on, arms } => match means::<S>(answers, *on, frame, below) {
                Some(on) => arms_after::<S>(answers, on, arms@, frame, below, arms@.len()),
                None => None,
            },
            Expr::Bind { op, over, bound, body } => match means::<S>(answers, *over, frame, below) {
                Some(over) => {
                    let each = |item: S::Term| means::<S>(answers, *body, holding_one(frame, bound, item), below);
                    match op {
                        BindOp::ForAll => S::for_all_gives(over, each),
                        BindOp::Exists => S::exists_gives(over, each),
                        BindOp::Filter => S::filter_gives(over, each),
                        BindOp::Transform => S::transform_gives(over, each),
                    }
                },
                None => None,
            },
            Expr::Fold { over, start, total, bound, body } => {
                match (means::<S>(answers, *over, frame, below), means::<S>(answers, *start, frame, below)) {
                    (Some(over), Some(start)) => S::fold_gives(
                        over,
                        start,
                        |so_far: S::Term, item: S::Term| means::<S>(
                            answers,
                            *body,
                            holding_one(holding_one(frame, total, so_far), bound, item),
                            below,
                        ),
                    ),
                    _ => None,
                }
            },
            Expr::Format { template, values } => match values_upto::<S>(answers, values@, frame, below, values@.len()) {
                Some(values) => answers(Asked::Format(template@, values)),
                None => None,
            },
            Expr::CronNext { timer, after } => match (means::<S>(answers, *after, frame, below), first_timer(frame.app.timers@, timer)) {
                (Some(after), Some(Timer { when: TimerWhen::Cron { schedule, zone }, .. })) => {
                    answers(Asked::CronNext(schedule@, zone@, after))
                },
                _ => None,
            },
            Expr::Digest(text) => match means::<S>(answers, *text, frame, below) {
                Some(text) => answers(Asked::Digest(text)),
                None => None,
            },
            Expr::Calendar { part, of } => match means::<S>(answers, *of, frame, below) {
                Some(time) => answers(Asked::Calendar(part, time)),
                None => None,
            },
        }
    }
}
@*/

/// A copy of a term, which is that term.
fn copy_of<S: ValueSide>(one: &S::Term) -> S::Term /*@ named copy @*/
/*@
    requires
        copies_are_the_term::<S::Term>(),
    ensures
        copy == *one,
@*/
{
    let copy = one.clone();
    /*@ proof { assert(vstd::pervasive::cloned(*one, copy)); } @*/
    copy
}

impl<'a, T> Frame<'a, T> {
    fn holding<'b>(&'b self, binding: &'b Binding<'b, T>) -> Frame<'b, T>
    /*@ named held @*/
    where
        'a: 'b,
        /*@
            ensures
                held == (Frame {
                    app: self.app,
                    tables: self.tables,
                    next_tables: self.next_tables,
                    this: self.this,
                    this_id: self.this_id,
                    bound: Some(binding),
                }),
        @*/
    {
        Frame {
            app: self.app,
            tables: self.tables,
            next_tables: self.next_tables,
            this: self.this,
            this_id: self.this_id,
            bound: Some(binding),
        }
    }
}

/// The record type of this table, if this is a table.
fn record_of_table(table: &Expr) -> Option<&Name> /*@ named found @*/
/*@
    ensures
        found matches Some(record) ==> table_named(*table) == Some(*record),
        found is None ==> table_named(*table) is None,
@*/
{
    match table {
        Expr::Table(record) | Expr::NextTable(record) => Some(record),
        Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. }
        | Expr::MakeRecord(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Variant { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => None,
    }
}

/// The record type of the table these are the keys of, if they are.
fn record_of_keys(keys: &Expr) -> Option<&Name> /*@ named found @*/
/*@
    ensures
        found matches Some(record) ==> table_looked_up(BinaryOp::Contains, *keys) == Some(*record),
        found is None ==> table_looked_up(BinaryOp::Contains, *keys) is None,
@*/
{
    match keys {
        Expr::Unary(UnaryOp::Keys, table) => record_of_table(table),
        Expr::Unary(
            UnaryOp::Not
            | UnaryOp::Negate
            | UnaryOp::Size
            | UnaryOp::Length
            | UnaryOp::Head
            | UnaryOp::Tail
            | UnaryOp::PersonOf,
            _,
        )
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_)
        | Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. }
        | Expr::MakeRecord(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Variant { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. }
        | Expr::Table(_)
        | Expr::NextTable(_) => None,
    }
}

/// The value of one expression, with this many levels for it: past them it stops.
pub fn evaluate<S: ValueSide>(
    side: &mut S,
    expr: &Expr,
    frame: &Frame<'_, S::Term>,
    depth: DepthLeft,
) -> Step<S::Term> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        copies_are_the_term::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(value) ==> means::<S>(old(side).answers(), *expr, *frame, depth.levels()) == Some(value),
    decreases
        depth.levels(),
@*/
{
    /*@ let ghost levels = depth.levels(); @*/
    /*@ let ghost answers = side.answers(); @*/
    let below = match depth.deeper() {
        Ok(below) => below,
        Err(reached) => return Err(StepError::Limit(reached)),
    };
    match expr {
        Expr::Literal(value) => side.literal(value),
        Expr::Bound(name) => bound_value::<S>(frame, name),
        Expr::This => match frame.this {
            Some(this) => Ok(copy_of::<S>(this)),
            None => Err(StepError::NoRecordHere),
        },
        // The move's own record's id, as the frame holds it: what a make's id may read.
        Expr::OwnId => match frame.this_id {
            Some(id) => Ok(copy_of::<S>(id)),
            None => Err(StepError::NoRecordHere),
        },
        // The record whose message this move takes, as the kernel hands it (decision 191 (j)).
        Expr::Sender => side.sender(),
        Expr::Table(record) => match table_of(frame.tables, record) {
            Ok(table) => Ok(copy_of::<S>(table)),
            Err(why) => Err(why),
        },
        Expr::NextTable(record) => {
            let Some(tables) = frame.next_tables else {
                return Err(StepError::NoSuchTable(record.clone()));
            };
            match table_of(tables, record) {
                Ok(table) => Ok(copy_of::<S>(table)),
                Err(why) => Err(why),
            }
        }
        Expr::Input(key) => side.input(key),
        Expr::Context(Context::Now) => side.now(),
        Expr::Context(Context::Principal) => side.principal(),
        Expr::Context(Context::ActingFor) => side.acting_for(),
        Expr::CausedBy(cause) => side.caused_by(*cause),
        Expr::CallerIs(kind) => side.caller_is(*kind),
        Expr::AgentKindIs(kind) => side.agent_kind_is(kind),
        Expr::Field { of, record, field } => {
            let of = evaluate(side, of, frame, below.child())?;
            side.field(&of, record, field)
        }
        Expr::Stamp { of, which } => {
            let of = evaluate(side, of, frame, below.child())?;
            side.stamp(&of, *which)
        }
        Expr::Unary(op, one) => {
            let one = evaluate(side, one, frame, below.child())?;
            unary(side, *op, &one)
        }
        Expr::Binary(BinaryOp::ChildId, one, two) => {
            // A child's parent, said as the move's own record, is that record's id.
            let first = match &**one {
                Expr::This => match frame.this_id {
                    Some(id) => copy_of::<S>(id),
                    None => return Err(StepError::NoRecordHere),
                },
                Expr::Literal(_)
                | Expr::Bound(_)
                | Expr::OwnId
                | Expr::Sender
                | Expr::Table(_)
                | Expr::NextTable(_)
                | Expr::Input(_)
                | Expr::Context(_)
                | Expr::CausedBy(_)
                | Expr::CallerIs(_)
                | Expr::AgentKindIs(_)
                | Expr::Field { .. }
                | Expr::Stamp { .. }
                | Expr::Unary(..)
                | Expr::Binary(..)
                | Expr::Many(..)
                | Expr::If { .. }
                | Expr::MakeRecord(_)
                | Expr::With { .. }
                | Expr::MakeMap(_)
                | Expr::Put { .. }
                | Expr::Variant { .. }
                | Expr::Match { .. }
                | Expr::Bind { .. }
                | Expr::Fold { .. }
                | Expr::Format { .. }
                | Expr::CronNext { .. }
                | Expr::Digest(_)
                | Expr::Calendar { .. } => evaluate(side, one, frame, below.child())?,
            };
            let second = evaluate(side, two, frame, below.child())?;
            binary(side, BinaryOp::ChildId, &first, &second)
        }
        Expr::Binary(BinaryOp::Implies, one, two) => {
            let first = evaluate(side, one, frame, below.child())?;
            // What `implies` has settled by its first side, its second never runs for.
            let second = side.choose(
                &first,
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        names_are_ordered(),
                        copies_are_the_term::<S::Term>(),
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> means::<S>(answers, **two, *frame, below.levels()) == Some(value),
                @*/
                { evaluate(side, two, frame, below.child()) },
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> answers(Asked::Literal(Value::Bool(true))) == Some(value),
                @*/
                { side.literal(&Value::Bool(true)) },
            )?;
            binary(side, BinaryOp::Implies, &first, &second)
        }
        Expr::Binary(BinaryOp::Get, one, two) => {
            let first = evaluate(side, one, frame, below.child())?;
            let second = evaluate(side, two, frame, below.child())?;
            let second = match record_of_table(one) {
                Some(record) => side.id_of(record, &second)?,
                None => second,
            };
            binary(side, BinaryOp::Get, &first, &second)
        }
        Expr::Binary(BinaryOp::Contains, one, two) => {
            let first = evaluate(side, one, frame, below.child())?;
            let second = evaluate(side, two, frame, below.child())?;
            let second = match record_of_keys(one) {
                Some(record) => side.id_of(record, &second)?,
                None => second,
            };
            binary(side, BinaryOp::Contains, &first, &second)
        }
        Expr::Binary(
            op @ (BinaryOp::Iff
            | BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Add
            | BinaryOp::Subtract
            | BinaryOp::Multiply
            | BinaryOp::Divide
            | BinaryOp::Remainder
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual
            | BinaryOp::TimePlus
            | BinaryOp::TimeBetween
            | BinaryOp::Union
            | BinaryOp::Intersection
            | BinaryOp::Difference
            | BinaryOp::IsSubset
            | BinaryOp::Append
            | BinaryOp::Concat
            | BinaryOp::At),
            one,
            two,
        ) => {
            let first = evaluate(side, one, frame, below.child())?;
            let second = evaluate(side, two, frame, below.child())?;
            binary(side, *op, &first, &second)
        }
        // `and` and `or` stop at the first item that settles them, so a later item that would stop the
        // run does not run for a value an earlier one ruled out.
        Expr::Many(ManyOp::And, items) => {
            let mut all = side.literal(&Value::Bool(true))?;
            for item in /*@ it: @*/ items.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    and_upto::<S>(answers, items@, *frame, below.levels(), it.index@ as nat) == Some(all),
            @*/
            {
                /*@ let ghost before = all; @*/
                all = side.choose(
                    &all,
                    |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        requires
                            names_are_ordered(),
                            copies_are_the_term::<S::Term>(),
                            (*side).answers() == answers,
                        ensures
                            final(side).answers() == answers,
                            chosen matches Ok(value) ==> means::<S>(answers, *item, *frame, below.levels()) == Some(value),
                    @*/
                    { evaluate(side, item, frame, below.child()) },
                    |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        requires
                            (*side).answers() == answers,
                        ensures
                            final(side).answers() == answers,
                            chosen matches Ok(value) ==> answers(Asked::Literal(Value::Bool(false))) == Some(value),
                    @*/
                    { side.literal(&Value::Bool(false)) },
                )?;
                /*@ proof { assert(items@[it.index@ as int] == *item); } @*/
            }
            Ok(all)
        }
        Expr::Many(ManyOp::Or, items) => {
            let mut any = side.literal(&Value::Bool(false))?;
            for item in /*@ it: @*/ items.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    or_upto::<S>(answers, items@, *frame, below.levels(), it.index@ as nat) == Some(any),
            @*/
            {
                any = side.choose(
                    &any,
                    |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        requires
                            (*side).answers() == answers,
                        ensures
                            final(side).answers() == answers,
                            chosen matches Ok(value) ==> answers(Asked::Literal(Value::Bool(true))) == Some(value),
                    @*/
                    { side.literal(&Value::Bool(true)) },
                    |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        requires
                            names_are_ordered(),
                            copies_are_the_term::<S::Term>(),
                            (*side).answers() == answers,
                        ensures
                            final(side).answers() == answers,
                            chosen matches Ok(value) ==> means::<S>(answers, *item, *frame, below.levels()) == Some(value),
                    @*/
                    { evaluate(side, item, frame, below.child()) },
                )?;
                /*@ proof { assert(items@[it.index@ as int] == *item); } @*/
            }
            Ok(any)
        }
        Expr::Many(ManyOp::MakeSet, items) => {
            let mut made = Vec::new();
            for item in /*@ it: @*/ items.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    values_upto::<S>(answers, items@, *frame, below.levels(), it.index@ as nat) == Some(made@),
            @*/
            {
                made.push(evaluate(side, item, frame, below.child())?);
                /*@ proof { assert(items@[it.index@ as int] == *item); } @*/
            }
            side.make_set(made)
        }
        Expr::Many(ManyOp::MakeList, items) => {
            let mut made = Vec::new();
            for item in /*@ it: @*/ items.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    values_upto::<S>(answers, items@, *frame, below.levels(), it.index@ as nat) == Some(made@),
            @*/
            {
                made.push(evaluate(side, item, frame, below.child())?);
                /*@ proof { assert(items@[it.index@ as int] == *item); } @*/
            }
            side.make_list(made)
        }
        Expr::If {
            condition,
            then,
            otherwise,
        } => {
            let condition = evaluate(side, condition, frame, below.child())?;
            side.choose(
                &condition,
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        names_are_ordered(),
                        copies_are_the_term::<S::Term>(),
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> means::<S>(answers, **then, *frame, below.levels()) == Some(value),
                @*/
                { evaluate(side, then, frame, below.child()) },
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        names_are_ordered(),
                        copies_are_the_term::<S::Term>(),
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> means::<S>(answers, **otherwise, *frame, below.levels()) == Some(value),
                @*/
                { evaluate(side, otherwise, frame, below.child()) },
            )
        }
        Expr::MakeRecord(fields) => {
            let mut made = BTreeMap::new();
            let entries = fields.entries();
            for entry in /*@ it: @*/ entries.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    entries@ == fields@,
                    fields_upto::<S>(answers, fields@, *frame, below.levels(), it.index@ as nat) == Some(made@),
            @*/
            {
                let meant = evaluate(side, &entry.1, frame, below.child())?;
                made.insert(entry.0.clone(), meant);
                /*@ proof { assert(fields@[it.index@ as int] == *entry); } @*/
            }
            /*@ proof { assert(fields_mean::<S>(answers, fields@, *frame, below.levels()) == Some(made@)); } @*/
            side.make_record(made)
        }
        Expr::With { of, field, value } => {
            let of = evaluate(side, of, frame, below.child())?;
            let value = evaluate(side, value, frame, below.child())?;
            side.with(&of, field, &value)
        }
        Expr::MakeMap(entries) => {
            let mut made = Vec::new();
            for entry in /*@ it: @*/ entries.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    entries_upto::<S>(answers, entries@, *frame, below.levels(), it.index@ as nat) == Some(made@),
            @*/
            {
                let key = evaluate(side, &entry.0, frame, below.child())?;
                made.push((key, evaluate(side, &entry.1, frame, below.child())?));
                /*@ proof { assert(entries@[it.index@ as int] == *entry); } @*/
            }
            side.make_map(made)
        }
        Expr::Put { map, key, value } => {
            let map = evaluate(side, map, frame, below.child())?;
            let key = evaluate(side, key, frame, below.child())?;
            let value = evaluate(side, value, frame, below.child())?;
            side.put(map, &key, value)
        }
        Expr::Variant { name, payload } => match payload {
            Some(payload) => {
                let payload = evaluate(side, payload, frame, below.child())?;
                side.variant(name, Some(&payload))
            }
            None => side.variant(name, None),
        },
        Expr::Match { on, arms } => {
            let on = evaluate(side, on, frame, below.child())?;
            // From the last arm back: an arm's own variant runs its body, and any other leaves what the
            // arms after it gave. So only the arm a value takes runs over values.
            let mut later: Step<S::Term> = side.no_matching_arm();
            for arm in /*@ it: @*/ arms.iter().rev()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    later matches Ok(value) ==> arms_after::<S>(answers, on, arms@, *frame, below.levels(), it.index@ as nat) == Some(value),
            @*/
            {
                let takes_it = side.is_variant(&on, &arm.variant)?;
                /*@ let ghost held = later; @*/
                later = side.choose(
                    &takes_it,
                    |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        requires
                            names_are_ordered(),
                            copies_are_the_term::<S::Term>(),
                            (*side).answers() == answers,
                        ensures
                            final(side).answers() == answers,
                            chosen matches Ok(value) ==> arm_means::<S>(answers, on, *arm, *frame, below.levels()) == Some(value),
                    @*/
                    {
                        match &arm.bound {
                            Some(name) => {
                                let binding = Binding {
                                    name,
                                    value: side.payload(&on, &arm.variant)?,
                                    outer: frame.bound,
                                };
                                evaluate(side, &arm.body, &frame.holding(&binding), below.child())
                            }
                            None => evaluate(side, &arm.body, frame, below.child()),
                        }
                    },
                    |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                    /*@
                        ensures
                            final(_side).answers() == old(_side).answers(),
                            chosen == held,
                    @*/
                    { later },
                );
            }
            later
        }
        Expr::Bind { op, over, bound, body } => {
            let over = evaluate(side, over, frame, below.child())?;
            let run = |side: &mut S, item: &S::Term| -> Step<S::Term> /*@ named ran @*/
            /*@
                requires
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                ensures
                    final(side).answers() == old(side).answers(),
                    ran matches Ok(value) ==> means::<S>(old(side).answers(), **body, holding_one(*frame, *bound, *item), below.levels()) == Some(value),
            @*/
            {
                let binding = Binding {
                    name: bound,
                    value: copy_of::<S>(item),
                    outer: frame.bound,
                };
                evaluate(side, body, &frame.holding(&binding), below.child())
            };
            match op {
                BindOp::ForAll => side.for_all(&over, run),
                BindOp::Exists => side.exists(&over, run),
                BindOp::Filter => side.filter(&over, run),
                BindOp::Transform => side.transform(&over, run),
            }
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => {
            let over = evaluate(side, over, frame, below.child())?;
            let start = evaluate(side, start, frame, below.child())?;
            side.fold(
                &over,
                start,
                |side: &mut S, so_far: &S::Term, item: &S::Term| -> Step<S::Term> /*@ named ran @*/
                /*@
                    requires
                        names_are_ordered(),
                        copies_are_the_term::<S::Term>(),
                    ensures
                        final(side).answers() == old(side).answers(),
                        ran matches Ok(value) ==> means::<S>(
                            old(side).answers(),
                            **body,
                            holding_one(holding_one(*frame, *total, *so_far), *bound, *item),
                            below.levels(),
                        ) == Some(value),
                @*/
                {
                    let holding_total = Binding {
                        name: total,
                        value: copy_of::<S>(so_far),
                        outer: frame.bound,
                    };
                    let holding_item = Binding {
                        name: bound,
                        value: copy_of::<S>(item),
                        outer: Some(&holding_total),
                    };
                    evaluate(side, body, &frame.holding(&holding_item), below.child())
                },
            )
        }
        Expr::Format { template, values } => {
            let mut made = Vec::new();
            for item in /*@ it: @*/ values.iter()
            /*@
                invariant
                    names_are_ordered(),
                    copies_are_the_term::<S::Term>(),
                    below.levels() + 1 == levels,
                    levels == depth.levels(),
                    (*side).answers() == answers,
                    answers == old(side).answers(),
                    values_upto::<S>(answers, values@, *frame, below.levels(), it.index@ as nat) == Some(made@),
            @*/
            {
                made.push(evaluate(side, item, frame, below.child())?);
                /*@ proof { assert(values@[it.index@ as int] == *item); } @*/
            }
            side.format(template, made)
        }
        Expr::CronNext { timer, after } => {
            let after = evaluate(side, after, frame, below.child())?;
            let Some(declared) = frame.app.timer(timer) else {
                return Err(StepError::NotDeclared(timer.clone()));
            };
            cron_next(side, declared, &after)
        }
        Expr::Digest(text) => {
            let text = evaluate(side, text, frame, below.child())?;
            side.digest(&text)
        }
        Expr::Calendar { part, of } => {
            let time = evaluate(side, of, frame, below.child())?;
            side.calendar(*part, &time)
        }
    }
}

/// What each field of a record means, under its name.
pub(crate) fn fields_of<S: ValueSide>(
    side: &mut S,
    fields: &SortedMap<Name, Expr>,
    frame: &Frame<'_, S::Term>,
    below: &Below,
) -> Step<BTreeMap<Name, S::Term>> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        copies_are_the_term::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(values) ==> fields_mean::<S>(old(side).answers(), fields@, *frame, below.levels()) == Some(values@),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let mut made = BTreeMap::new();
    let entries = fields.entries();
    for entry in /*@ it: @*/ entries.iter()
    /*@
        invariant
            names_are_ordered(),
            copies_are_the_term::<S::Term>(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            entries@ == fields@,
            fields_upto::<S>(answers, fields@, *frame, below.levels(), it.index@ as nat) == Some(made@),
    @*/
    {
        let meant = evaluate(side, &entry.1, frame, below.child())?;
        made.insert(entry.0.clone(), meant);
        /*@ proof { assert(fields@[it.index@ as int] == *entry); } @*/
    }
    /*@ proof { assert(fields_mean::<S>(answers, fields@, *frame, below.levels()) == Some(made@)); } @*/
    Ok(made)
}

fn bound_value<S: ValueSide>(frame: &Frame<'_, S::Term>, name: &Name) -> Step<S::Term> /*@ named found @*/
/*@
    requires
        copies_are_the_term::<S::Term>(),
    ensures
        found matches Ok(value) ==> bound_in(frame.bound, *name) == Some(value),
@*/
{
    let mut current = frame.bound;
    while let Some(binding) = current
    /*@
        invariant
            copies_are_the_term::<S::Term>(),
            bound_in(frame.bound, *name) == bound_in(current, *name),
        decreases current,
    @*/
    {
        if binding.name.same(name) {
            return Ok(copy_of::<S>(&binding.value));
        }
        current = binding.outer;
    }
    Err(StepError::Unbound(name.clone()))
}

pub(crate) fn table_of<'t, T>(tables: &'t Tables<T>, record: &Name) -> Step<&'t T> /*@ named found @*/
/*@ ensures names_are_ordered() ==> (found matches Ok(table) ==> table_in(*tables, *record) == Some(*table)), @*/
{
    match tables.get(record) {
        Some(table) => Ok(table),
        None => Err(StepError::NoSuchTable(record.clone())),
    }
}

fn unary<S: ValueSide>(side: &mut S, op: UnaryOp, one: &S::Term) -> Step<S::Term> /*@ named made @*/
/*@
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(value) ==> unary_means::<S>(old(side).answers(), op, *one) == Some(value),
@*/
{
    match op {
        UnaryOp::Not => side.not(one),
        UnaryOp::Negate => side.negate(one),
        UnaryOp::Size => side.size(one),
        UnaryOp::Length => side.length(one),
        UnaryOp::Head => side.head(one),
        UnaryOp::Tail => side.tail(one),
        UnaryOp::Keys => side.keys(one),
        UnaryOp::PersonOf => side.person_of(one),
    }
}

/// An operator on both its sides. `second` is, for `implies`, the choice its first side made.
fn binary<S: ValueSide>(side: &mut S, op: BinaryOp, first: &S::Term, second: &S::Term) -> Step<S::Term> /*@ named made @*/
/*@
    requires
        copies_are_the_term::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(value) ==> binary_means::<S>(old(side).answers(), op, *first, *second) == Some(value),
@*/
{
    match op {
        BinaryOp::Implies => Ok(copy_of::<S>(second)),
        BinaryOp::Iff | BinaryOp::Equal => side.equal(first, second),
        BinaryOp::NotEqual => {
            let equal = side.equal(first, second)?;
            side.not(&equal)
        }
        BinaryOp::Add => side.add(first, second),
        BinaryOp::Subtract => side.subtract(first, second),
        BinaryOp::Multiply => side.multiply(first, second),
        BinaryOp::Divide => side.divide(first, second),
        BinaryOp::Remainder => side.remainder(first, second),
        BinaryOp::Less => side.less(first, second),
        BinaryOp::LessOrEqual => side.less_or_equal(first, second),
        BinaryOp::Greater => side.less(second, first),
        BinaryOp::GreaterOrEqual => side.less_or_equal(second, first),
        BinaryOp::TimePlus => side.time_plus(first, second),
        BinaryOp::TimeBetween => side.time_between(first, second),
        BinaryOp::Contains => side.contains(first, second),
        BinaryOp::Union => side.union(first, second),
        BinaryOp::Intersection => side.intersection(first, second),
        BinaryOp::Difference => side.difference(first, second),
        BinaryOp::IsSubset => side.is_subset(first, second),
        BinaryOp::Append => side.append(first, second),
        BinaryOp::Concat => side.concat(first, second),
        BinaryOp::At => side.at(first, second),
        BinaryOp::Get => side.get(first, second),
        BinaryOp::ChildId => side.child_id(first, second),
    }
}

fn cron_next<S: ValueSide>(side: &mut S, timer: &Timer, after: &S::Term) -> Step<S::Term> /*@ named made @*/
/*@
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(value) ==> match timer.when {
            TimerWhen::Cron { schedule, zone } => old(side).answers()(Asked::CronNext(schedule@, zone@, *after)) == Some(value),
            TimerWhen::Wait { .. } | TimerWhen::WhileIn { .. } => false,
        },
@*/
{
    match &timer.when {
        TimerWhen::Cron { schedule, zone } => side.cron_next(schedule, zone, after),
        TimerWhen::Wait { .. } | TimerWhen::WhileIn { .. } => Err(StepError::NotDeclared(timer.name.clone())),
    }
}

/*@ } @*/

// ---- one action ----

/*@ data { @*/

/// Why a move is refused. A refused move changes nothing, and each of these says why in the app's terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The app has no such action.
    UndeclaredAction,
    /// An initial action on a record that exists.
    RecordExists,
    /// An action on an existing record, and it is not there.
    NoSuchRecord,
    /// The record's status is none this action may start from.
    WrongStatus,
    /// A guard's condition is false.
    Guard { sentence: Sentence },
    /// An effect names a child of the entity group that is not there.
    NoSuchChild { record: Name },
    /// An effect spawns a child that is already there.
    ChildExists { record: Name },
    /// The next records would break this rule (S-VERIFY-06).
    RuleBroken { rule: Name, sentence: Sentence },
    /// This rule could not be read on the next records, and a rule nobody could read is not a rule that
    /// held.
    RuleUnreadable { rule: Name, why: StepError },
    /// One of the action's declared effects could not be applied, and this names it (S-COMMIT-02).
    EffectCannotApply { effect: Name },
    /// What the action asks of the record, or a guard, could not be evaluated.
    CouldNotRun(StepError),
}

/// What a move leaves for after its commit: nothing here has run (S-WORK-08). The commit holds it, and
/// each one ends in a typed outcome on its own path (S-WORK-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Planned<T> {
    /// A later move on the same actor: on its own record, or on this child.
    Intent {
        action: Name,
        on: Option<(Name, T)>,
        input: BTreeMap<Name, T>,
    },
    Message {
        action: Name,
        to: T,
        input: BTreeMap<Name, T>,
        paths: OutcomePaths,
    },
    ToOtherApp {
        alias: Name,
        action: Name,
        foreign_id: Option<T>,
        input: BTreeMap<Name, T>,
        paths: OutcomePaths,
    },
    ArmTimer {
        timer: Name,
        at: T,
        input: BTreeMap<Name, T>,
    },
    CancelTimer {
        timer: Name,
    },
    OutsideCall {
        destination: Name,
        request: T,
        paths: OutcomePaths,
    },
    ModuleCall {
        module: Name,
        input: T,
        paths: OutcomePaths,
    },
    Grant {
        gives: bool,
        holder: T,
        what: Grantable,
        scope: Option<T>,
        expiry: Option<T>,
        budget: Option<T>,
        paths: OutcomePaths,
    },
    /// A value of a unique key this commit gave up, on its way to the actor that holds it (S-COMMIT-04). The kernel
    /// makes this beside what the step left, and no action declares it, so no step plans one and it takes no path.
    GiveUp {
        to: T,
        slot: Vec<u8>,
    },
    /// A record of another type made by a message to the id the sender gave, as an id of that type, whose actor its
    /// type and id name (decision 146). Made if missing, a refusal for a record that is there takes the applied path.
    Make {
        action: Name,
        to: T,
        input: BTreeMap<Name, T>,
        paths: OutcomePaths,
        if_missing: bool,
    },
    /// A make that left its id to the kernel, by the type it makes (decisions 174 and 191 (p)). The sender's commit stores
    /// it so, beside that make's key, and its id is the one that stored key mints, so every holder that reads the commit
    /// sends the make to one record, of the type the commit stored (S-COMMIT-05).
    MakeMinted {
        record: Name,
        action: Name,
        input: BTreeMap<Name, T>,
        paths: OutcomePaths,
        if_missing: bool,
    },
}

/// What one action did: the actor's next tables, which records it wrote, and what it left for later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition<T> {
    pub next: Tables<T>,
    pub written: Vec<(Name, T)>,
    pub follow_ons: Vec<Planned<T>>,
    /// What the step itself leaves of each timer declared on a status of the move's own type, which no follow-on
    /// names: an arming where the move enters that status, a cancel where it leaves it (S-WORK-01).
    pub status_timers: Vec<Planned<T>>,
}

/// A move either happens or is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decided<T> {
    Applied(Transition<T>),
    Refused(Refusal),
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// The planned follow-on this declared one asks for: its own kind, and what the declaration names.
pub open spec fn plans<T>(declared: FollowOn, planned: Planned<T>) -> bool {
    match (declared, planned) {
        (FollowOn::Intent { action, .. }, Planned::Intent { action: named, .. }) => action@ == named@,
        (FollowOn::Message { action, .. }, Planned::Message { action: named, .. }) => action@ == named@,
        (FollowOn::ToOtherApp(message), Planned::ToOtherApp { alias, action, .. }) => {
            message.alias@ == alias@ && message.action@ == action@
        },
        (FollowOn::ArmTimer { timer, .. }, Planned::ArmTimer { timer: named, .. }) => timer@ == named@,
        (FollowOn::CancelTimer { timer }, Planned::CancelTimer { timer: named }) => timer@ == named@,
        (FollowOn::OutsideCall { destination, .. }, Planned::OutsideCall { destination: named, .. }) => {
            destination@ == named@
        },
        (FollowOn::ModuleCall { module, .. }, Planned::ModuleCall { module: named, .. }) => module@ == named@,
        (FollowOn::Grant(change), Planned::Grant { gives, .. }) => change.gives == gives,
        (FollowOn::Make { id, action, if_missing, .. }, Planned::Make { action: named, if_missing: made_if_missing, .. }) => {
            id is Some && action@ == named@ && if_missing == made_if_missing
        },
        (
            FollowOn::Make { record, id, action, if_missing, .. },
            Planned::MakeMinted { record: made, action: named, if_missing: made_if_missing, .. },
        ) => {
            id is None && record@ == made@ && action@ == named@ && if_missing == made_if_missing
        },
        _ => false,
    }
}

/// Whether this declared follow-on is a condition on the one after it, and nothing to carry out itself: a `WhenLeft`
/// on the status the move leaves, or a `WhenHolds` on what an expression holds.
pub open spec fn is_a_condition(declared: FollowOn) -> bool {
    declared is WhenLeft || declared is WhenHolds
}

/// What a move left, of what its action declares, in order and no other: a plan of each declared follow-on that
/// stands under no condition, a plan of each one right after a condition exactly where `kept` holds at its place, and
/// nothing of a condition itself. Which places a move keeps is `kept_by`'s: where the condition before it held on that
/// move (S-COMMIT-01, S-WORK-01, S-WORK-08).
pub open spec fn plans_in_order<T>(declared: Seq<FollowOn>, kept: Seq<bool>, planned: Seq<Planned<T>>) -> bool
    decreases declared.len(),
{
    if declared.len() == 0 {
        planned.len() == 0
    } else {
        let at = declared.len() - 1;
        let rest = declared.drop_last();
        if is_a_condition(declared[at]) || (at > 0 && is_a_condition(declared[at - 1]) && !kept[at]) {
            plans_in_order(rest, kept, planned)
        } else {
            &&& planned.len() > 0
            &&& plans(declared[at], planned.last())
            &&& plans_in_order(rest, kept, planned.drop_last())
        }
    }
}

/// None of these declared follow-ons is a condition.
pub open spec fn no_condition_in(declared: Seq<FollowOn>) -> bool {
    forall|at: int| 0 <= at < declared.len() ==> !is_a_condition(#[trigger] declared[at])
}

/// One plan of each of these declared follow-ons, in order, and no other.
pub open spec fn one_for_one<T>(declared: Seq<FollowOn>, planned: Seq<Planned<T>>) -> bool {
    &&& planned.len() == declared.len()
    &&& forall|at: int| 0 <= at < declared.len() ==> plans(declared[at], #[trigger] planned[at])
}

/// With no condition among them, what a move leaves in order is one plan of each, whatever it keeps.
pub proof fn lemma_no_condition_plans_each<T>(declared: Seq<FollowOn>, kept: Seq<bool>, planned: Seq<Planned<T>>)
    requires
        no_condition_in(declared),
        plans_in_order(declared, kept, planned),
    ensures
        one_for_one(declared, planned),
    decreases declared.len(),
{
    if declared.len() > 0 {
        let at = declared.len() - 1;
        let rest = declared.drop_last();
        assert(!is_a_condition(declared[at]));
        assert forall|i: int| 0 <= i < rest.len() implies !is_a_condition(#[trigger] rest[i]) by {
            assert(rest[i] == declared[i]);
        }
        lemma_no_condition_plans_each(rest, kept, planned.drop_last());
        assert forall|i: int| 0 <= i < declared.len() implies plans(declared[i], #[trigger] planned[i]) by {
            if i < at {
                assert(rest[i] == declared[i]);
                assert(planned.drop_last()[i] == planned[i]);
            }
        }
    }
}

/// The record type an effect writes.
pub open spec fn writes_to(effect: Effect, own: Name) -> Name {
    match effect {
        Effect::Set { on: Target::This, .. } => own,
        Effect::Set { on: Target::Child { record, .. }, .. } => record,
        Effect::Spawn { record, .. } => record,
    }
}

pub open spec fn has_written<T>(written: Seq<(Name, T)>, record: Name) -> bool {
    exists|at: int| 0 <= at < written.len() && (#[trigger] written[at]).0@ == record@
}

/// Nothing a move has written goes missing from its list as it goes on.
pub open spec fn keeps_what_it_wrote<T>(before: Seq<(Name, T)>, after: Seq<(Name, T)>) -> bool {
    forall|other: Name| has_written(before, other) ==> has_written(after, other)
}

/// BTreeMap's walk in order needs its key's order to be a lawful one. A name's is the derived order of
/// its text, which is rustc's and in C-12's trusted base.
pub open spec fn names_are_ordered() -> bool {
    vstd::std_specs::btree::key_obeys_cmp_spec::<Name>()
}

/// This record of this type is among these.
pub open spec fn is_among_written<T>(written: Seq<(Name, T)>, record: Name, id: T) -> bool {
    exists|at: int| 0 <= at < written.len() && (#[trigger] written[at]).0@ == record@ && written[at].1 == id
}

/// What a move's writes have left so far: the next tables, and which records they touched.
pub struct Left<T> {
    pub next: Map<Name, T>,
    pub written: Seq<(Name, T)>,
}

/// One more row in a table: what `Writes::put_row` does.
pub closed spec fn put_row_left<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    left: Left<S::Term>,
    record: Name,
    id: S::Term,
    row: S::Term,
) -> Option<Left<S::Term>> {
    if !left.next.contains_key(record) {
        None
    } else {
        match answers(Asked::Put(left.next[record], id, row)) {
            Some(table) => Some(Left {
                next: left.next.insert(record, table),
                written: if is_among_written(left.written, record, id) {
                    left.written
                } else {
                    left.written.push((record, id))
                },
            }),
            None => None,
        }
    }
}

/// One field of one row: what `Writes::set_field` does, and it stamps what it changes.
pub closed spec fn set_field_left<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    left: Left<S::Term>,
    record: Name,
    id: S::Term,
    field: Name,
    value: S::Term,
    now: S::Term,
) -> Option<Left<S::Term>> {
    if !left.next.contains_key(record) {
        None
    } else {
        match answers(Asked::Get(left.next[record], id)) {
            Some(row) => match answers(Asked::With(row, field, value)) {
                Some(row) => match answers(Asked::Stamped(row, Stamp::Updated, now)) {
                    Some(row) => put_row_left::<S>(answers, left, record, id, row),
                    None => None,
                },
                None => None,
            },
            None => None,
        }
    }
}

/// A first record's fields: what it is given, and each declared initial value of what it is not.
spec fn blank_fields<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    fields: Seq<Field>,
    given: Map<Name, S::Term>,
    count: nat,
) -> Option<Map<Name, S::Term>>
    decreases count,
{
    if count == 0 || count > fields.len() {
        Some(given)
    } else {
        let field = fields[count - 1];
        match blank_fields::<S>(answers, fields, given, (count - 1) as nat) {
            Some(made) => match field.initial {
                Some(initial) => match answers(Asked::Literal(initial)) {
                    Some(value) => Some(if made.contains_key(field.name) { made } else { made.insert(field.name, value) }),
                    None => None,
                },
                None => Some(made),
            },
            None => None,
        }
    }
}

/// A first record of a type: its fields, with the commit's time as both stamps.
pub closed spec fn blank_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    given: Map<Name, S::Term>,
    now: S::Term,
) -> Option<S::Term> {
    match blank_fields::<S>(answers, record.fields@, given, record.fields@.len()) {
        Some(fields) => match answers(Asked::MakeRecord(fields)) {
            Some(made) => match answers(Asked::Stamped(made, Stamp::Created, now)) {
                Some(made) => answers(Asked::Stamped(made, Stamp::Updated, now)),
                None => None,
            },
            None => None,
        },
        None => None,
    }
}

/// Is a status one of the first `count` of these?
spec fn status_among<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    status: S::Term,
    from: Seq<Name>,
    count: nat,
) -> Option<S::Term>
    decreases count,
{
    if count == 0 || count > from.len() {
        answers(Asked::Literal(Value::Bool(false)))
    } else {
        match (
            status_among::<S>(answers, status, from, (count - 1) as nat),
            answers(Asked::IsVariant(status, from[count - 1])),
        ) {
            (Some(may_start), Some(is_this_one)) => answers(Asked::Choice(
                may_start,
                answers(Asked::Literal(Value::Bool(true))),
                Some(is_this_one),
            )),
            _ => None,
        }
    }
}

/// Is this record's status one of these?
pub closed spec fn starts_from_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    this: S::Term,
    from: Seq<Name>,
) -> Option<S::Term> {
    match answers(Asked::Field(this, record.name, record.status)) {
        Some(status) => status_among::<S>(answers, status, from, from.len()),
        None => None,
    }
}

/// How a move begins: refused, or going on, on the record it moves if it reads one.
pub enum Began<T> {
    Refused(Refusal),
    Goes(Option<T>),
}

/// Where the action may start: S-IR-04's three ways, on whether the record is there.
pub closed spec fn began<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    action: Action,
    record: Record,
    table: S::Term,
    id: S::Term,
    exists: S::Term,
) -> Option<Began<S::Term>> {
    match action.sources {
        Sources::Absent => match answers(Asked::Not(exists)) {
            Some(absent) => Some(if S::goes_on(absent) { Began::Goes(None) } else { Began::Refused(Refusal::RecordExists) }),
            None => None,
        },
        Sources::Statuses(from) => if !S::goes_on(exists) {
            Some(Began::Refused(Refusal::NoSuchRecord))
        } else {
            match answers(Asked::Get(table, id)) {
                Some(this) => match starts_from_means::<S>(answers, record, this, from@) {
                    Some(may_start) => Some(if S::goes_on(may_start) {
                        Began::Goes(Some(this))
                    } else {
                        Began::Refused(Refusal::WrongStatus)
                    }),
                    None => None,
                },
                None => None,
            }
        },
        Sources::Opening(from) => match answers(Asked::Now) {
            Some(now) => match answers(Asked::Choice(
                exists,
                answers(Asked::Get(table, id)),
                blank_means::<S>(answers, record, Map::empty(), now),
            )) {
                Some(this) => match answers(Asked::Choice(
                    exists,
                    starts_from_means::<S>(answers, record, this, from@),
                    answers(Asked::Literal(Value::Bool(true))),
                )) {
                    Some(may_start) => Some(if S::goes_on(may_start) {
                        Began::Goes(Some(this))
                    } else {
                        Began::Refused(Refusal::WrongStatus)
                    }),
                    None => None,
                },
                None => None,
            },
            None => None,
        },
    }
}

/// The first of these conditions that a run may not go on past, of the first `count` of them, with its sentence.
spec fn guard_stops<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    guard: Seq<Require>,
    frame: Frame<'_, S::Term>,
    levels: nat,
    count: nat,
) -> Option<Option<Sentence>>
    decreases count,
{
    if count == 0 || count > guard.len() {
        Some(None)
    } else {
        match guard_stops::<S>(answers, guard, frame, levels, (count - 1) as nat) {
            Some(None) => match means::<S>(answers, guard[count - 1].condition, frame, levels) {
                Some(holds) => Some(if S::goes_on(holds) { None } else { Some(guard[count - 1].sentence) }),
                None => None,
            },
            other => other,
        }
    }
}

/// What one effect does to what the move has written so far, reading the records as they were before the move.
pub closed spec fn effect_left<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    effect: Effect,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    now: S::Term,
    levels: nat,
    left: Left<S::Term>,
) -> Option<Result<Left<S::Term>, Refusal>> {
    match effect {
        Effect::Set { on: Target::This, field, value } => match means::<S>(answers, value, frame, levels) {
            Some(value) => match set_field_left::<S>(answers, left, action.record, id, field, value, now) {
                Some(left) => Some(Ok(left)),
                None => None,
            },
            None => None,
        },
        Effect::Set { on: Target::Child { record, id: child }, field, value } => {
            match means::<S>(answers, child, frame, levels) {
                Some(child) => match answers(Asked::IdOf(record, child)) {
                    Some(child) => if !left.next.contains_key(record) {
                        None
                    } else {
                        match answers(Asked::HasKey(left.next[record], child)) {
                            Some(exists) => if !S::goes_on(exists) {
                                Some(Err(Refusal::NoSuchChild { record }))
                            } else {
                                match means::<S>(answers, value, frame, levels) {
                                    Some(value) => match set_field_left::<S>(answers, left, record, child, field, value, now) {
                                        Some(left) => Some(Ok(left)),
                                        None => None,
                                    },
                                    None => None,
                                }
                            },
                            None => None,
                        }
                    },
                    None => None,
                },
                None => None,
            }
        },
        Effect::Spawn { record, id: child, fields } => match (first_record(app.records@, record), means::<S>(answers, child, frame, levels)) {
            (Some(declared), Some(child)) => match answers(Asked::IdOf(record, child)) {
                Some(child) => if !left.next.contains_key(record) {
                    None
                } else {
                    match answers(Asked::HasKey(left.next[record], child)) {
                        Some(exists) => match answers(Asked::Not(exists)) {
                            Some(absent) => if !S::goes_on(absent) {
                                Some(Err(Refusal::ChildExists { record }))
                            } else {
                                match fields_mean::<S>(answers, fields@, frame, levels) {
                                    Some(given) => match blank_means::<S>(answers, declared, given, now) {
                                        Some(row) => match put_row_left::<S>(answers, left, record, child, row) {
                                            Some(left) => Some(Ok(left)),
                                            None => None,
                                        },
                                        None => None,
                                    },
                                    None => None,
                                }
                            },
                            None => None,
                        },
                        None => None,
                    }
                },
                None => None,
            },
            _ => None,
        },
    }
}

/// What the first `count` effects do, in order, or the refusal that stops them.
spec fn effects_left<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    now: S::Term,
    levels: nat,
    start: Left<S::Term>,
    count: nat,
) -> Option<Result<Left<S::Term>, Refusal>>
    decreases count,
{
    if count == 0 || count > action.effects@.len() {
        Some(Ok(start))
    } else {
        match effects_left::<S>(answers, app, action, id, frame, now, levels, start, (count - 1) as nat) {
            Some(Ok(left)) => effect_left::<S>(answers, app, action, action.effects@[count - 1], id, frame, now, levels, left),
            other => other,
        }
    }
}

/// When a timer armed by this move comes due, from the commit's time: its wait, a status's included, is read on what
/// the move leaves.
pub closed spec fn timer_due_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    timer: Timer,
    id: S::Term,
    next: Tables<S::Term>,
    levels: nat,
) -> Option<S::Term> {
    match answers(Asked::Now) {
        Some(now) => match timer.when {
            TimerWhen::Wait { after } => wait_due_means::<S>(answers, app, action, timer, id, next, levels, now, after),
            TimerWhen::WhileIn { after, .. } => wait_due_means::<S>(answers, app, action, timer, id, next, levels, now, after),
            TimerWhen::Cron { schedule, zone } => answers(Asked::CronNext(schedule@, zone@, now)),
        },
        None => None,
    }
}

/// When a wait armed by this move comes due: this long from the commit's time, read on what the move leaves, its own
/// record included when the timer is of the move's own type.
pub closed spec fn wait_due_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    timer: Timer,
    id: S::Term,
    next: Tables<S::Term>,
    levels: nat,
    now: S::Term,
    after: Expr,
) -> Option<S::Term> {
    let own = if timer.record@ == action.record@ {
        match table_in(next, action.record) {
            Some(table) => match answers(Asked::Get(table, id)) {
                Some(own) => Some(Some(own)),
                None => None,
            },
            None => None,
        }
    } else {
        Some(None)
    };
    match own {
        Some(own) => {
            let frame = match own {
                Some(row) => reading_own(frame_over(&app, &next), &row, &id),
                None => frame_over(&app, &next),
            };
            match means::<S>(answers, after, frame, levels) {
                Some(after) => answers(Asked::TimePlus(now, after)),
                None => None,
            }
        },
        None => None,
    }
}

/// An expression that may not be there, as what it means.
spec fn optional_is<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    expr: Option<Expr>,
    frame: Frame<'_, S::Term>,
    levels: nat,
    made: Option<S::Term>,
) -> bool {
    match (expr, made) {
        (Some(expr), Some(made)) => means::<S>(answers, expr, frame, levels) == Some(made),
        (None, None) => true,
        _ => false,
    }
}

/// A follow-on as what it means: each of its expressions read on the records before the move, and a timer's
/// wait on what the move leaves.
pub closed spec fn plan_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    declared: FollowOn,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    next: Tables<S::Term>,
    levels: nat,
    planned: Planned<S::Term>,
) -> bool {
    match (declared, planned) {
        (FollowOn::Intent { action: target, on, input }, Planned::Intent { action: named, on: child, input: given }) => {
            &&& named == target
            &&& fields_mean::<S>(answers, input@, frame, levels) == Some(given@)
            &&& match (on, child) {
                (Target::This, None) => true,
                (Target::Child { record, id: which }, Some(child)) => {
                    &&& child.0 == record
                    &&& means::<S>(answers, which, frame, levels) matches Some(which)
                    &&& answers(Asked::IdOf(record, which)) == Some(child.1)
                },
                _ => false,
            }
        },
        (FollowOn::Message { record, action: target, to, input, paths }, Planned::Message { action: named, to: goes_to, input: given, paths: on_paths }) => {
            &&& named == target
            &&& means::<S>(answers, to, frame, levels) matches Some(which)
            &&& answers(Asked::IdOf(record, which)) == Some(goes_to)
            &&& fields_mean::<S>(answers, input@, frame, levels) == Some(given@)
            &&& on_paths == paths
        },
        (FollowOn::ToOtherApp(message), Planned::ToOtherApp { alias, action: named, foreign_id, input: given, paths: on_paths }) => {
            &&& alias == message.alias
            &&& named == message.action
            &&& optional_is::<S>(answers, message.foreign_id, frame, levels, foreign_id)
            &&& fields_mean::<S>(answers, message.input@, frame, levels) == Some(given@)
            &&& on_paths == message.paths
        },
        (FollowOn::ArmTimer { timer, input }, Planned::ArmTimer { timer: named, at, input: given }) => {
            &&& named == timer
            &&& first_timer(app.timers@, timer) matches Some(declared_timer)
            &&& timer_due_means::<S>(answers, app, action, declared_timer, id, next, levels) == Some(at)
            &&& fields_mean::<S>(answers, input@, frame, levels) == Some(given@)
        },
        (FollowOn::CancelTimer { timer }, Planned::CancelTimer { timer: named }) => named == timer,
        (FollowOn::OutsideCall { destination, request, paths }, Planned::OutsideCall { destination: named, request: sent, paths: on_paths }) => {
            &&& named == destination
            &&& means::<S>(answers, request, frame, levels) == Some(sent)
            &&& on_paths == paths
        },
        (FollowOn::ModuleCall { module, input, paths }, Planned::ModuleCall { module: named, input: given, paths: on_paths }) => {
            &&& named == module
            &&& means::<S>(answers, input, frame, levels) == Some(given)
            &&& on_paths == paths
        },
        (FollowOn::Grant(change), Planned::Grant { gives, holder, what, scope, expiry, budget, paths: on_paths }) => {
            &&& gives == change.gives
            &&& means::<S>(answers, change.holder, frame, levels) == Some(holder)
            &&& what == change.what
            &&& optional_is::<S>(answers, change.scope, frame, levels, scope)
            &&& optional_is::<S>(answers, change.expiry, frame, levels, expiry)
            &&& optional_is::<S>(answers, change.budget, frame, levels, budget)
            &&& on_paths == change.paths
        },
        (
            FollowOn::Make { record, id: Some(given), action: target, input, paths, if_missing },
            Planned::Make { action: named, to, input: given_input, paths: on_paths, if_missing: made_if_missing },
        ) => {
            &&& named == target
            &&& means::<S>(answers, given, frame, levels) matches Some(own)
            &&& answers(Asked::IdOf(record, own)) == Some(to)
            &&& fields_mean::<S>(answers, input@, frame, levels) == Some(given_input@)
            &&& on_paths == paths
            &&& made_if_missing == if_missing
        },
        // An id left to the kernel is planned by the type it makes, for the sender's commit to mint (decision 174).
        (
            FollowOn::Make { record, id: None, action: target, input, paths, if_missing },
            Planned::MakeMinted { record: made, action: named, input: given_input, paths: on_paths, if_missing: made_if_missing },
        ) => {
            &&& made == record
            &&& named == target
            &&& fields_mean::<S>(answers, input@, frame, levels) == Some(given_input@)
            &&& on_paths == paths
            &&& made_if_missing == if_missing
        },
        _ => false,
    }
}

/// Each of these statuses as a value, in order.
pub closed spec fn variants_mean<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    statuses: Seq<Name>,
) -> Option<Seq<S::Term>>
    decreases statuses.len(),
{
    if statuses.len() == 0 {
        Some(Seq::empty())
    } else {
        match variants_mean::<S>(answers, statuses.drop_last()) {
            Some(items) => match answers(Asked::Variant(statuses.last(), None)) {
                Some(one) => Some(items.push(one)),
                None => None,
            },
            None => None,
        }
    }
}

/// Whether the move leaves its own record in one of these statuses: its status on what the move leaves, in the set of
/// them (S-WORK-01).
pub closed spec fn left_in_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    action: Action,
    statuses: Seq<Name>,
    id: S::Term,
    next: Tables<S::Term>,
) -> Option<S::Term> {
    match table_in(next, action.record) {
        Some(table) => match answers(Asked::Get(table, id)) {
            Some(own) => match answers(Asked::Field(own, action.record, record.status)) {
                Some(left) => match variants_mean::<S>(answers, statuses) {
                    Some(items) => match answers(Asked::MakeSet(items)) {
                        Some(set) => answers(Asked::Contains(set, left)),
                        None => None,
                    },
                    None => None,
                },
                None => None,
            },
            None => None,
        },
        None => None,
    }
}

/// Whether this expression, read on the records before the move, holds this variant (S-WORK-01).
pub closed spec fn holds_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    of: Expr,
    variant: Name,
    frame: Frame<'_, S::Term>,
    levels: nat,
) -> Option<S::Term> {
    match means::<S>(answers, of, frame, levels) {
        Some(value) => answers(Asked::IsVariant(value, variant)),
        None => None,
    }
}

/// Whether the move's own record was in this status before the move: there, and its status that one. An absent record,
/// and the blank row an opening action starts from on an absent id, were in none (S-WORK-01).
pub closed spec fn was_in_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    action: Action,
    record: Record,
    this: Option<S::Term>,
    exists: S::Term,
    status: Name,
) -> Option<S::Term> {
    match answers(Asked::Literal(Value::Bool(false))) {
        Some(no) => match this {
            None => Some(no),
            Some(this) => match answers(Asked::Field(this, action.record, record.status)) {
                Some(had) => match answers(Asked::IsVariant(had, status)) {
                    Some(was) => answers(Asked::Choice(exists, Some(was), Some(no))),
                    None => None,
                },
                None => None,
            },
        },
        None => None,
    }
}

/// Whether the move leaves its own record in this status.
pub closed spec fn is_left_in_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    action: Action,
    id: S::Term,
    next: Tables<S::Term>,
    status: Name,
) -> Option<S::Term> {
    match table_in(next, action.record) {
        Some(table) => match answers(Asked::Get(table, id)) {
            Some(own) => match answers(Asked::Field(own, action.record, record.status)) {
                Some(left) => answers(Asked::IsVariant(left, status)),
                None => None,
            },
            None => None,
        },
        None => None,
    }
}

/// Whether the move enters a status, from whether its record was in it and whether the move leaves it there.
pub closed spec fn enters_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    was: S::Term,
    left: S::Term,
) -> Option<S::Term> {
    match answers(Asked::Literal(Value::Bool(false))) {
        Some(no) => answers(Asked::Choice(was, Some(no), Some(left))),
        None => None,
    }
}

/// Whether the move leaves a status its record was in.
pub closed spec fn leaves_means<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    was: S::Term,
    left: S::Term,
) -> Option<S::Term> {
    match (answers(Asked::Not(left)), answers(Asked::Literal(Value::Bool(false)))) {
        (Some(not_left), Some(no)) => answers(Asked::Choice(was, Some(not_left), Some(no))),
        _ => None,
    }
}

/// What the move leaves of the first `count` timers the app declares, in their order: of each one declared on a status of
/// the move's own type, an arming at its wait from the commit's time, with nothing for its fire to take, exactly where the
/// move enters that status, then a cancel exactly where it leaves it, each as `follows_on` reads its condition; of any
/// other timer, nothing. So a move that keeps its record in the status, or out of it, leaves nothing of that timer
/// (S-WORK-01, decision 191 (p) item 4).
pub closed spec fn status_plans_as<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    record: Record,
    action: Action,
    this: Option<S::Term>,
    exists: S::Term,
    id: S::Term,
    next: Tables<S::Term>,
    levels: nat,
    count: nat,
    planned: Seq<Planned<S::Term>>,
) -> bool
    decreases count,
{
    if count == 0 {
        planned.len() == 0
    } else {
        let timer = app.timers@[count - 1];
        let before = (count - 1) as nat;
        if timer.when is WhileIn && timer.record@ == action.record@ {
            let status = timer.when->WhileIn_status;
            match (
                was_in_means::<S>(answers, action, record, this, exists, status),
                is_left_in_means::<S>(answers, record, action, id, next, status),
            ) {
                (Some(was), Some(left)) => match (enters_means::<S>(answers, was, left), leaves_means::<S>(answers, was, left)) {
                    (Some(enters), Some(leaves)) => {
                        let rest = if S::follows_on(leaves) { planned.drop_last() } else { planned };
                        let earlier = if S::follows_on(enters) { rest.drop_last() } else { rest };
                        &&& S::follows_on(leaves) ==> {
                            &&& planned.len() > 0
                            &&& planned.last() matches Planned::CancelTimer { timer: named }
                            &&& named == timer.name
                        }
                        &&& S::follows_on(enters) ==> {
                            &&& rest.len() > 0
                            &&& rest.last() matches Planned::ArmTimer { timer: named, at, input }
                            &&& named == timer.name
                            &&& input@ == Map::<Name, S::Term>::empty()
                            &&& timer_due_means::<S>(answers, app, action, timer, id, next, levels) == Some(at)
                        }
                        &&& status_plans_as::<S>(answers, app, record, action, this, exists, id, next, levels, before, earlier)
                    },
                    _ => false,
                },
                _ => false,
            }
        } else {
            status_plans_as::<S>(answers, app, record, action, this, exists, id, next, levels, before, planned)
        }
    }
}

/// Whether the declared follow-on at this place is one the move leaves, by the condition right before it if there
/// is one: a `WhenLeft` on the status the move leaves, or a `WhenHolds` on what its expression holds on the records
/// before the move. With none before it, it is.
pub closed spec fn kept_at<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    action: Action,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    next: Tables<S::Term>,
    levels: nat,
    at: int,
) -> Option<bool> {
    if 0 < at <= action.follow_ons@.len() && action.follow_ons@[at - 1] is WhenLeft {
        match left_in_means::<S>(answers, record, action, action.follow_ons@[at - 1]->WhenLeft_statuses@, id, next) {
            Some(condition) => Some(S::follows_on(condition)),
            None => None,
        }
    } else if 0 < at <= action.follow_ons@.len() && action.follow_ons@[at - 1] is WhenHolds {
        let declared = action.follow_ons@[at - 1];
        match holds_means::<S>(answers, declared->WhenHolds_of, declared->WhenHolds_variant, frame, levels) {
            Some(condition) => Some(S::follows_on(condition)),
            None => None,
        }
    } else {
        Some(true)
    }
}

/// Whether a move on these records keeps the declared follow-on at this place of its action's, as the move's
/// operations answer: one right after a `WhenLeft` exactly where the status the move leaves its record in is among those
/// it names, one right after a `WhenHolds` exactly where its expression, read on the records before the move, holds its
/// variant (`kept_at`), and every other one.
pub closed spec fn keeps<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    levels: nat,
    next: Tables<S::Term>,
    at: int,
) -> bool {
    match first_record(app.records@, action.record) {
        Some(record) => match table_in(before, action.record) {
            Some(table) => match answers(Asked::IdOf(action.record, given_id)) {
                Some(id) => match answers(Asked::HasKey(table, id)) {
                    Some(exists) => match began::<S>(answers, action, record, table, id, exists) {
                        Some(Began::Goes(this)) => kept_at::<S>(
                            answers, record, action, id, frame_of_move(app, before, this, id), next, levels, at,
                        ) == Some(true),
                        _ => true,
                    },
                    None => true,
                },
                None => true,
            },
            None => true,
        },
        None => true,
    }
}

/// What a move on these records leaves of each timer the app declares on a status of the move's own type, as the step
/// works it out from the status its record was in and the one the move leaves it in (`status_plans_as`), wherever the
/// move goes on past where it may start, and nothing anywhere else (S-WORK-01). So what follows a move's declared
/// follow-ons is exactly these, and no plan of any other kind.
pub closed spec fn status_timers_left<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    levels: nat,
    next: Tables<S::Term>,
    planned: Seq<Planned<S::Term>>,
) -> bool {
    match first_record(app.records@, action.record) {
        Some(record) => match table_in(before, action.record) {
            Some(table) => match answers(Asked::IdOf(action.record, given_id)) {
                Some(id) => match answers(Asked::HasKey(table, id)) {
                    Some(exists) => match began::<S>(answers, action, record, table, id, exists) {
                        Some(Began::Goes(this)) => status_plans_as::<S>(
                            answers, app, record, action, this, exists, id, next, levels, app.timers@.len(), planned,
                        ),
                        _ => planned.len() == 0,
                    },
                    None => planned.len() == 0,
                },
                None => planned.len() == 0,
            },
            None => planned.len() == 0,
        },
        None => planned.len() == 0,
    }
}

/// Which of the first `count` places of its action's follow-ons that move keeps, in order: `keeps` at each.
pub closed spec fn kept_by<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    levels: nat,
    next: Tables<S::Term>,
    count: nat,
) -> Seq<bool>
    decreases count,
{
    if count == 0 {
        Seq::empty()
    } else {
        kept_by::<S>(answers, app, action, before, given_id, levels, next, (count - 1) as nat)
            .push(keeps::<S>(answers, app, action, before, given_id, levels, next, count - 1))
    }
}

proof fn lemma_kept_by_keeps_each<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    levels: nat,
    next: Tables<S::Term>,
    count: nat,
)
    ensures
        kept_by::<S>(answers, app, action, before, given_id, levels, next, count).len() == count,
        forall|at: int| 0 <= at < count
            ==> #[trigger] kept_by::<S>(answers, app, action, before, given_id, levels, next, count)[at] == keeps::<S>(answers, app, action, before, given_id, levels, next, at),
    decreases count,
{
    if count > 0 {
        lemma_kept_by_keeps_each::<S>(answers, app, action, before, given_id, levels, next, (count - 1) as nat);
    }
}

/// What the first `count` declared follow-ons leave, as what each means: each one under no condition, each right after
/// a `WhenLeft` only where the status the move leaves is one it names, and each right after a `WhenHolds` only where
/// its expression holds its variant, in order (S-WORK-01, S-COMMIT-05).
pub closed spec fn follows_as<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    record: Record,
    action: Action,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    next: Tables<S::Term>,
    levels: nat,
    count: nat,
    planned: Seq<Planned<S::Term>>,
) -> bool
    decreases count,
{
    if count == 0 {
        planned.len() == 0
    } else {
        let declared = action.follow_ons@[count - 1];
        let before = (count - 1) as nat;
        if is_a_condition(declared) {
            follows_as::<S>(answers, app, record, action, id, frame, next, levels, before, planned)
        } else {
            match kept_at::<S>(answers, record, action, id, frame, next, levels, count - 1) {
                Some(true) => {
                    &&& planned.len() > 0
                    &&& plan_means::<S>(answers, app, action, declared, id, frame, next, levels, planned.last())
                    &&& follows_as::<S>(answers, app, record, action, id, frame, next, levels, before, planned.drop_last())
                },
                Some(false) => follows_as::<S>(answers, app, record, action, id, frame, next, levels, before, planned),
                None => false,
            }
        }
    }
}

/// What a move's expressions read: the records before it, and its own, if it reads one.
spec fn frame_of_move<'a, T>(app: App, before: Tables<T>, this: Option<T>, id: T) -> Frame<'a, T> {
    match this {
        Some(this) => reading_own(frame_over(&app, &before), &this, &id),
        None => reading_own_id(frame_over(&app, &before), &id),
    }
}

/// How far a move got before its guard: what it reads, and that it may start.
spec fn started_as<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    record: Record,
    table: S::Term,
    id: S::Term,
    exists: S::Term,
    this: Option<S::Term>,
) -> bool {
    &&& first_record(app.records@, action.record) == Some(record)
    &&& table_in(before, action.record) == Some(table)
    &&& answers(Asked::IdOf(action.record, given_id)) == Some(id)
    &&& answers(Asked::HasKey(table, id)) == Some(exists)
    &&& began::<S>(answers, action, record, table, id, exists) == Some(Began::Goes(this))
}

/// What the move leaves of its own record before its effects: the time it changes, or a new record.
spec fn own_row<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    record: Record,
    this: Option<S::Term>,
    now: S::Term,
) -> Option<S::Term> {
    match this {
        Some(this) => answers(Asked::Stamped(this, Stamp::Updated, now)),
        None => blank_means::<S>(answers, record, Map::empty(), now),
    }
}

/// What one action does on these records, with this many levels for each expression: where it may start, then its
/// guard, each on the records before the move, then its own row and its effects and follow-ons (S-VERIFY-05).
/// `decided` is what that gives. So the one step is exactly this, over whatever it runs over.
pub closed spec fn decides_as<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    given_id: S::Term,
    levels: nat,
    decided: Decided<S::Term>,
) -> bool {
    &&& first_record(app.records@, action.record) matches Some(record)
    &&& table_in(before, action.record) matches Some(table)
    &&& answers(Asked::IdOf(action.record, given_id)) matches Some(id)
    &&& answers(Asked::HasKey(table, id)) matches Some(exists)
    &&& began::<S>(answers, action, record, table, id, exists) matches Some(start)
    &&& match start {
        Began::Refused(refusal) => decided == Decided::Refused(refusal),
        Began::Goes(this) => {
            let frame = frame_of_move(app, before, this, id);
            &&& guard_stops::<S>(answers, action.guard@, frame, levels, action.guard@.len()) matches Some(stopped)
            &&& match stopped {
                Some(sentence) => decided matches Decided::Refused(Refusal::Guard { sentence: said }) && said.0@ == sentence.0@,
                None => {
                    &&& answers(Asked::Now) matches Some(now)
                    &&& own_row::<S>(answers, record, this, now) matches Some(own)
                    &&& put_row_left::<S>(answers, Left { next: before@, written: Seq::empty() }, action.record, id, own) matches Some(first)
                    &&& effects_left::<S>(answers, app, action, id, frame, now, levels, first, action.effects@.len()) matches Some(done)
                    &&& match done {
                        Err(refusal) => decided == Decided::Refused(refusal),
                        Ok(left) => decided matches Decided::Applied(moved) && {
                            &&& moved.next@ == left.next
                            &&& moved.written@ == left.written
                            &&& follows_as::<S>(
                                answers, app, record, action, id, frame, moved.next, levels, action.follow_ons@.len(), moved.follow_ons@,
                            )
                            &&& status_plans_as::<S>(
                                answers, app, record, action, this, exists, id, moved.next, levels, app.timers@.len(), moved.status_timers@,
                            )
                        },
                    }
                },
            }
        },
    }
}

proof fn lemma_a_guard_stays_stopped<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    guard: Seq<Require>,
    frame: Frame<'_, S::Term>,
    levels: nat,
    count: nat,
    upto: nat,
    stopped: Sentence,
)
    requires
        guard_stops::<S>(answers, guard, frame, levels, count) == Some(Some(stopped)),
        count <= upto <= guard.len(),
    ensures
        guard_stops::<S>(answers, guard, frame, levels, upto) == Some(Some(stopped)),
    decreases upto - count,
{
    if count < upto {
        lemma_a_guard_stays_stopped::<S>(answers, guard, frame, levels, count, (upto - 1) as nat, stopped);
    }
}

proof fn lemma_a_refusal_stands<S: ValueSide>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    action: Action,
    id: S::Term,
    frame: Frame<'_, S::Term>,
    now: S::Term,
    levels: nat,
    start: Left<S::Term>,
    count: nat,
    upto: nat,
    refusal: Refusal,
)
    requires
        effects_left::<S>(answers, app, action, id, frame, now, levels, start, count) == Some(Err::<Left<S::Term>, Refusal>(refusal)),
        count <= upto <= action.effects@.len(),
    ensures
        effects_left::<S>(answers, app, action, id, frame, now, levels, start, upto) == Some(Err::<Left<S::Term>, Refusal>(refusal)),
    decreases upto - count,
{
    if count < upto {
        lemma_a_refusal_stands::<S>(answers, app, action, id, frame, now, levels, start, count, (upto - 1) as nat, refusal);
    }
}
@*/

fn stop_short<T>(refusal: Refusal) -> Step<Decided<T>> /*@ named stopped @*/
/*@ ensures stopped == Ok::<Decided<T>, StepError>(Decided::Refused(refusal)), @*/
{
    Ok(Decided::Refused(refusal))
}

/// What stops the step when a declared effect can't go on: over values [`one_move`](crate::one_move) refuses
/// the move by this name, and over solver terms it stays what stopped the formula.
fn cannot_apply(effect: &Name) -> StepError {
    StepError::EffectCannotApply { effect: effect.clone() }
}

/// A first record of a type: its declared initial values and the commit's time as both stamps. Effects
/// then fill what has no initial value, and the loader refuses a first move that leaves one out.
fn blank_record<S: ValueSide>(
    side: &mut S,
    record: &Record,
    given: BTreeMap<Name, S::Term>,
    now: &S::Term,
) -> Step<S::Term> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(value) ==> blank_means::<S>(old(side).answers(), *record, given@, *now) == Some(value),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    /*@ let ghost was_given = given@; @*/
    let mut fields = given;
    for field in /*@ it: @*/ record.fields.iter()
    /*@
        invariant
            names_are_ordered(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            blank_fields::<S>(answers, record.fields@, was_given, it.index@ as nat) == Some(fields@),
    @*/
    {
        /*@ proof { assert(record.fields@[it.index@ as int] == *field); } @*/
        if let Some(initial) = &field.initial {
            let initial = side.literal(initial)?;
            if !fields.contains_key(&field.name) {
                fields.insert(field.name.clone(), initial);
            }
        }
    }
    let made = side.make_record(fields)?;
    let made = side.stamped(&made, Stamp::Created, now)?;
    side.stamped(&made, Stamp::Updated, now)
}

/// What an effect and a follow-on read of the move they are of.
struct OnMove<'m, 'f, T> {
    app: &'m App,
    action: &'m Action,
    id: &'m T,
    frame: &'m Frame<'f, T>,
    depth: &'m Below,
}

/// A move's writes as they build up: the next tables, and which records they touched.
struct Writes<'a, S: ValueSide> {
    next: Tables<S::Term>,
    written: Vec<(Name, S::Term)>,
    now: &'a S::Term,
}

/*@
/// What these writes have left so far.
spec fn left_by<S: ValueSide>(writes: Writes<'_, S>) -> Left<S::Term> {
    Left { next: writes.next@, written: writes.written@ }
}
@*/

fn is_written<T: PartialEq + Clone>(written: &[(Name, T)], record: &Name, id: &T) -> bool /*@ named found @*/
/*@
    requires
        terms_behave::<T>(),
    ensures
        found ==> has_written(written@, *record),
        found == is_among_written(written@, *record, *id),
@*/
{
    for entry in /*@ it: @*/ written.iter()
    /*@
        invariant
            terms_behave::<T>(),
            forall|at: int| 0 <= at < it.index@ ==> !((#[trigger] written@[at]).0@ == record@ && written@[at].1 == *id),
    @*/
    {
        if entry.0.same(record) && entry.1.eq(id) {
            /*@ proof { assert((written@[it.index@ as int]).0@ == record@); assert(written@[it.index@ as int].1 == *id); } @*/
            return true;
        }
        /*@ proof { assert(written@[it.index@ as int] == *entry); } @*/
    }
    false
}

impl<S: ValueSide> Writes<'_, S> {
    fn put_row(&mut self, side: &mut S, record: &Name, id: &S::Term, row: S::Term) -> Step<()> /*@ named put @*/
    /*@
        requires
            names_are_ordered(),
            terms_behave::<S::Term>(),
        ensures
            final(side).answers() == old(side).answers(),
            final(self).now == old(self).now,
            put is Ok ==> keeps_what_it_wrote(old(self).written@, final(self).written@),
            put is Ok ==> has_written(final(self).written@, *record),
            put is Ok ==> put_row_left::<S>(old(side).answers(), left_by(*old(self)), *record, *id, row) == Some(left_by(*final(self))),
    @*/ {
        let Some(table) = self.next.remove(record) else {
            return Err(StepError::NoSuchTable(record.clone()));
        };
        /*@ let ghost held = table; @*/
        self.next.insert(record.clone(), side.put(table, id, row)?);
        /*@ let ghost before = self.written@; @*/
        /*@ proof { assert(old(self).next@.contains_key(*record) && old(self).next@[*record] == held); } @*/
        if !is_written(self.written.as_slice(), record, id) {
            let name = record.clone();
            let copy = copy_of::<S>(id);
            self.written.push((name, copy));
            /*@
            proof {
                assert(self.written@[before.len() as int].0@ == record@);
                assert forall|other: Name| has_written(before, other) implies has_written(self.written@, other) by {
                    let at = choose|at: int| 0 <= at < before.len() && (#[trigger] before[at]).0@ == other@;
                    assert(self.written@[at] == before[at]);
                }
            }
            @*/
        } else {
            /*@ proof { assert(self.written@ == before); } @*/
        }
        /*@ proof { assert(self.next@ =~= old(self).next@.insert(*record, self.next@[*record])); } @*/
        Ok(())
    }

    fn set_field(&mut self, side: &mut S, record: &Name, id: &S::Term, field: &Name, value: &S::Term) -> Step<()> /*@ named set @*/
    /*@
        requires
            names_are_ordered(),
            terms_behave::<S::Term>(),
        ensures
            final(side).answers() == old(side).answers(),
            final(self).now == old(self).now,
            set is Ok ==> keeps_what_it_wrote(old(self).written@, final(self).written@),
            set is Ok ==> has_written(final(self).written@, *record),
            set is Ok ==> set_field_left::<S>(old(side).answers(), left_by(*old(self)), *record, *id, *field, *value, *old(self).now) == Some(left_by(*final(self))),
    @*/ {
        let row = side.get(table_of(&self.next, record)?, id)?;
        let row = side.with(&row, field, value)?;
        let row = side.stamped(&row, Stamp::Updated, self.now)?;
        self.put_row(side, record, id, row)
    }
}

/// Is this record's status one of these?
fn starts_from<S: ValueSide>(side: &mut S, record: &Record, this: &S::Term, from: &[Name]) -> Step<S::Term> /*@ named may @*/
/*@
    ensures
        final(side).answers() == old(side).answers(),
        may matches Ok(value) ==> starts_from_means::<S>(old(side).answers(), *record, *this, from@) == Some(value),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let status = side.field(this, &record.name, &record.status)?;
    let mut may_start = side.literal(&Value::Bool(false))?;
    for source in /*@ it: @*/ from.iter()
    /*@
        invariant
            (*side).answers() == answers,
            answers == old(side).answers(),
            status_among::<S>(answers, status, from@, it.index@ as nat) == Some(may_start),
    @*/
    {
        let is_this_one = side.is_variant(&status, source)?;
        /*@ let ghost it_is = is_this_one; @*/
        may_start = side.choose(
            &may_start,
            |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
            /*@
                requires
                    (*side).answers() == answers,
                ensures
                    final(side).answers() == answers,
                    chosen matches Ok(value) ==> answers(Asked::Literal(Value::Bool(true))) == Some(value),
            @*/
            { side.literal(&Value::Bool(true)) },
            |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
            /*@
                ensures
                    final(_side).answers() == old(_side).answers(),
                    chosen == Ok::<S::Term, StepError>(it_is),
            @*/
            { Ok(is_this_one) },
        )?;
        /*@ proof { assert(from@[it.index@ as int] == *source); } @*/
    }
    Ok(may_start)
}

/// The one step of one action on one record, with this many levels for each expression. It checks where the action
/// may start and its guard, and computes the next records and the follow-ons. The rules are `rule_checks`', on what
/// this returns.
pub fn transition<S: ValueSide>(
    side: &mut S,
    app: &App,
    action: &Action,
    before: &Tables<S::Term>,
    given_id: &S::Term,
    depth: &Below,
) -> Step<Decided<S::Term>> /*@ named decided @*/
/*@
    requires
        names_are_ordered(),
        side_terms_behave::<S>(),
    ensures
        final(side).answers() == old(side).answers(),
        decided matches Ok(Decided::Applied(moved)) ==> {
            // Whatever the move leaves for after its commit is what its action declares: each one, in order, and
            // no other, the one right after a `WhenLeft` exactly when the move leaves its record in one of the
            // statuses it names, the one right after a `WhenHolds` exactly when its expression, on the records before
            // the move, holds that variant (a message if any, exactly when its optional id holds one), as `kept_by`
            // reads the move, and nothing of a condition itself (S-COMMIT-01, S-WORK-01, S-WORK-08; decision 146 item
            // 16: "a follow-on may depend on the status its move leaves, which the step computes"). So no timer of a
            // move is lost here.
            &&& plans_in_order(
                action.follow_ons@,
                kept_by::<S>(old(side).answers(), *app, *action, *before, *given_id, depth.levels(), moved.next, action.follow_ons@.len()),
                moved.follow_ons@,
            )
            // With no condition among them, that is one plan of each declared follow-on, in order.
            &&& no_condition_in(action.follow_ons@) ==> {
                &&& moved.follow_ons@.len() == action.follow_ons@.len()
                &&& forall|at: int| 0 <= at < action.follow_ons@.len()
                    ==> plans(action.follow_ons@[at], #[trigger] moved.follow_ons@[at])
            }
            // What it leaves of each timer on a status of its own type is the step's own: an arming where the move
            // enters that status and a cancel where it leaves it, and nothing where it keeps its record in it or out of it.
            &&& status_timers_left::<S>(old(side).answers(), *app, *action, *before, *given_id, depth.levels(), moved.next, moved.status_timers@)
            // And every record it wrote is known: its own, and what each effect names.
            &&& has_written(moved.written@, action.record)
            &&& forall|at: int| 0 <= at < action.effects@.len()
                ==> has_written(moved.written@, writes_to(#[trigger] action.effects@[at], action.record))
        },
        // And what it decided is exactly what the action says on these records.
        decided matches Ok(decided) ==> decides_as::<S>(old(side).answers(), *app, *action, *before, *given_id, depth.levels(), decided),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let Some(record) = app.record(&action.record) else {
        return Err(StepError::NotDeclared(action.record.clone()));
    };
    let table = table_of(before, &action.record)?;
    let id = side.id_of(&action.record, given_id)?;
    let exists = side.has_key(table, &id)?;
    let this = match &action.sources {
        Sources::Absent => {
            let absent = side.not(&exists)?;
            if !side.may_go_on(&absent)? {
                return stop_short(Refusal::RecordExists);
            }
            /*@ proof { assert(began::<S>(answers, *action, *record, *table, id, exists) == Some(Began::<S::Term>::Goes(None))); } @*/
            None
        }
        Sources::Statuses(from) => {
            if !side.may_go_on(&exists)? {
                return stop_short(Refusal::NoSuchRecord);
            }
            let this = side.get(table, &id)?;
            let may_start = starts_from(side, record, &this, from.as_slice())?;
            if !side.may_go_on(&may_start)? {
                return stop_short(Refusal::WrongStatus);
            }
            /*@ proof { assert(began::<S>(answers, *action, *record, *table, id, exists) == Some(Began::Goes(Some(this)))); } @*/
            Some(this)
        }
        Sources::Opening(from) => {
            let now = side.now()?;
            let this = side.choose(
                &exists,
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> answers(Asked::Get(*table, id)) == Some(value),
                @*/
                { side.get(table, &id) },
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        names_are_ordered(),
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> blank_means::<S>(answers, *record, Map::empty(), now) == Some(value),
                @*/
                { blank_record(side, record, BTreeMap::new(), &now) },
            )?;
            let may_start = side.choose(
                &exists,
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> starts_from_means::<S>(answers, *record, this, from@) == Some(value),
                @*/
                { starts_from(side, record, &this, from.as_slice()) },
                |side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    requires
                        (*side).answers() == answers,
                    ensures
                        final(side).answers() == answers,
                        chosen matches Ok(value) ==> answers(Asked::Literal(Value::Bool(true))) == Some(value),
                @*/
                { side.literal(&Value::Bool(true)) },
            )?;
            if !side.may_go_on(&may_start)? {
                return stop_short(Refusal::WrongStatus);
            }
            /*@ proof { assert(began::<S>(answers, *action, *record, *table, id, exists) == Some(Began::Goes(Some(this)))); } @*/
            Some(this)
        }
    };
    /*@ let ghost own = this; @*/
    let frame = match &this {
        Some(this) => Frame::over(app, before).reading_this(this, &id),
        None => Frame::over(app, before).reading_own_id(&id),
    };
    /*@
    proof {
        assert(started_as::<S>(answers, *app, *action, *before, *given_id, *record, *table, id, exists, own));
        assert(frame == frame_of_move(*app, *before, own, id));
    }
    @*/
    for require in /*@ it: @*/ action.guard.iter()
    /*@
        invariant
            names_are_ordered(),
            terms_behave::<S::Term>(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            started_as::<S>(answers, *app, *action, *before, *given_id, *record, *table, id, exists, own),
            frame == frame_of_move(*app, *before, own, id),
            guard_stops::<S>(answers, action.guard@, frame, depth.levels(), it.index@ as nat) == Some(None::<Sentence>),
    @*/
    {
        let holds = evaluate(side, &require.condition, &frame, depth.child())?;
        /*@ proof { assert(action.guard@[it.index@ as int] == *require); } @*/
        if !side.may_go_on(&holds)? {
            /*@
            proof {
                let at = it.index@ as nat;
                assert(guard_stops::<S>(answers, action.guard@, frame, depth.levels(), at + 1) == Some(Some(require.sentence)));
                lemma_a_guard_stays_stopped::<S>(answers, action.guard@, frame, depth.levels(), at + 1, action.guard@.len(), require.sentence);
            }
            @*/
            let sentence = require.sentence.clone();
            /*@
            proof {
                assert(sentence.0@ == require.sentence.0@);
                assert(decides_as::<S>(answers, *app, *action, *before, *given_id, depth.levels(), Decided::Refused(Refusal::Guard { sentence })));
            }
            @*/
            return stop_short(Refusal::Guard { sentence });
        }
    }

    let now = side.now()?;
    let mut writes = Writes::<S> {
        next: before.clone(),
        written: Vec::new(),
        now: &now,
    };
    /*@ let ghost nothing_yet = left_by(writes); @*/
    let on = OnMove {
        app,
        action,
        id: &id,
        frame: &frame,
        depth,
    };
    let own_row_now = match &this {
        Some(this) => side.stamped(this, Stamp::Updated, &now)?,
        None => blank_record(side, record, BTreeMap::new(), &now)?,
    };
    /*@ let ghost own_left = own_row_now; @*/
    writes.put_row(side, &action.record, &id, own_row_now)?;
    /*@ let ghost first = left_by(writes); @*/
    /*@
    proof {
        assert(nothing_yet == (Left { next: before@, written: Seq::<(Name, S::Term)>::empty() }));
        assert(own_row::<S>(answers, *record, own, now) == Some(own_left));
    }
    @*/
    for effect in /*@ it: @*/ action.effects.iter()
    /*@
        invariant
            names_are_ordered(),
            terms_behave::<S::Term>(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            started_as::<S>(answers, *app, *action, *before, *given_id, *record, *table, id, exists, own),
            frame == frame_of_move(*app, *before, own, id),
            guard_stops::<S>(answers, action.guard@, frame, depth.levels(), action.guard@.len()) == Some(None::<Sentence>),
            answers(Asked::Now) == Some(now),
            own_row::<S>(answers, *record, own, now) == Some(own_left),
            put_row_left::<S>(answers, Left { next: before@, written: Seq::<(Name, S::Term)>::empty() }, action.record, id, own_left) == Some(first),
            writes.now == &now,
            on.app == app,
            on.action == action,
            *on.id == id,
            *on.frame == frame,
            on.depth == depth,
            has_written(writes.written@, action.record),
            forall|at: int| 0 <= at < it.index@
                ==> has_written(writes.written@, writes_to(#[trigger] action.effects@[at], action.record)),
            effects_left::<S>(answers, *app, *action, id, frame, now, depth.levels(), first, it.index@ as nat) == Some(Ok::<Left<S::Term>, Refusal>(left_by(writes))),
    @*/
    {
        /*@ let ghost before = writes.written@; @*/
        let applied = apply_effect(side, &on, effect, &mut writes);
        let Ok(applied) = applied else {
            return Err(cannot_apply(match effect {
                Effect::Set { field, .. } => field,
                Effect::Spawn { record, .. } => record,
            }));
        };
        /*@ proof { assert(action.effects@[it.index@ as int] == *effect); } @*/
        if let Some(refusal) = applied {
            /*@
            proof {
                let at = it.index@ as nat;
                assert(effects_left::<S>(answers, *app, *action, id, frame, now, depth.levels(), first, at + 1) == Some(Err::<Left<S::Term>, Refusal>(refusal)));
                lemma_a_refusal_stands::<S>(answers, *app, *action, id, frame, now, depth.levels(), first, at + 1, action.effects@.len(), refusal);
            }
            @*/
            return stop_short(refusal);
        }
    }
    let mut follow_ons = Vec::new();
    // Whether the follow-on at hand is one the move leaves: exactly when no condition stands right before it, or the
    // `WhenLeft` that does names the status the move leaves its record in, or the `WhenHolds` that does reads a value
    // that holds its variant.
    let mut kept = true;
    for follow_on in /*@ it: @*/ action.follow_ons.iter()
    /*@
        invariant
            names_are_ordered(),
            terms_behave::<S::Term>(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            started_as::<S>(answers, *app, *action, *before, *given_id, *record, *table, id, exists, own),
            frame == frame_of_move(*app, *before, own, id),
            guard_stops::<S>(answers, action.guard@, frame, depth.levels(), action.guard@.len()) == Some(None::<Sentence>),
            answers(Asked::Now) == Some(now),
            own_row::<S>(answers, *record, own, now) == Some(own_left),
            put_row_left::<S>(answers, Left { next: before@, written: Seq::<(Name, S::Term)>::empty() }, action.record, id, own_left) == Some(first),
            effects_left::<S>(answers, *app, *action, id, frame, now, depth.levels(), first, action.effects@.len()) == Some(Ok::<Left<S::Term>, Refusal>(left_by(writes))),
            on.app == app,
            on.action == action,
            *on.id == id,
            *on.frame == frame,
            on.depth == depth,
            plans_in_order(
                action.follow_ons@.take(it.index@ as int),
                kept_by::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, action.follow_ons@.len()),
                follow_ons@,
            ),
            kept_at::<S>(answers, *record, *action, id, frame, writes.next, depth.levels(), it.index@ as int) == Some(kept),
            follows_as::<S>(answers, *app, *record, *action, id, frame, writes.next, depth.levels(), it.index@ as nat, follow_ons@),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost so_far = follow_ons@; @*/
        /*@
        proof {
            assert(action.follow_ons@[at] == *follow_on);
            assert(action.follow_ons@.take(at + 1).drop_last() =~= action.follow_ons@.take(at));
            assert(action.follow_ons@.take(at + 1).last() == action.follow_ons@[at]);
            assert(action.follow_ons@.take(at + 1)[at] == action.follow_ons@[at]);
            if at > 0 {
                assert(action.follow_ons@.take(at).last() == action.follow_ons@[at - 1]);
                assert(action.follow_ons@.take(at + 1)[at - 1] == action.follow_ons@[at - 1]);
            }
            // The place this one stands at is kept exactly when the move keeps it.
            assert(first_record(app.records@, action.record) == Some(*record));
            assert(answers(Asked::IdOf(action.record, *given_id)) == Some(id));
            assert(table_in(*before, action.record) == Some(*table));
            assert(answers(Asked::HasKey(*table, id)) == Some(exists));
            assert(began::<S>(answers, *action, *record, *table, id, exists) == Some(Began::Goes(own)));
            lemma_kept_by_keeps_each::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, action.follow_ons@.len());
            assert(keeps::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, at)
                == (kept_at::<S>(answers, *record, *action, id, frame, writes.next, depth.levels(), at) == Some(true)));
            assert(kept_by::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, action.follow_ons@.len())[at] == kept);
            // Left out only right after a condition.
            if !kept {
                assert(0 < at && is_a_condition(action.follow_ons@[at - 1]));
            }
        }
        @*/
        match follow_on {
            FollowOn::WhenLeft { statuses } => {
                let condition = left_in(side, record, action, statuses.as_slice(), &id, &writes.next)?;
                kept = side.follows(&condition)?;
            }
            // Read on the records before the move, as the follow-on after it reads its own expressions.
            FollowOn::WhenHolds { of, variant } => {
                let Ok(value) = evaluate(side, of, &frame, depth.child()) else {
                    return Err(cannot_apply(follow_on_named(follow_on, action)));
                };
                let condition = side.is_variant(&value, variant)?;
                kept = side.follows(&condition)?;
            }
            FollowOn::Intent { .. }
            | FollowOn::Message { .. }
            | FollowOn::ToOtherApp(_)
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::OutsideCall { .. }
            | FollowOn::ModuleCall { .. }
            | FollowOn::Grant(_)
            | FollowOn::Make { .. } => {
                if kept {
                    let Ok(planned) = plan(side, &on, follow_on, &writes.next) else {
                        return Err(cannot_apply(follow_on_named(follow_on, action)));
                    };
                    follow_ons.push(planned);
                    /*@ proof { assert(follow_ons@.drop_last() =~= so_far); } @*/
                }
                kept = true;
            }
        }
    }
    /*@
    proof {
        assert(action.follow_ons@.take(action.follow_ons@.len() as int) =~= action.follow_ons@);
        if no_condition_in(action.follow_ons@) {
            lemma_no_condition_plans_each(
                action.follow_ons@, kept_by::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, action.follow_ons@.len()), follow_ons@,
            );
        }
    }
    @*/
    // What the move leaves of each timer on a status of its own type is the step's own to work out, from the status its
    // record was in and the one the move leaves it in (S-WORK-01).
    let status_timers = status_plans(side, &on, record, &this, &exists, &writes.next)?;
    /*@
    proof {
        assert(first_record(app.records@, action.record) == Some(*record));
        assert(answers(Asked::IdOf(action.record, *given_id)) == Some(id));
        assert(table_in(*before, action.record) == Some(*table));
        assert(answers(Asked::HasKey(*table, id)) == Some(exists));
        assert(began::<S>(answers, *action, *record, *table, id, exists) == Some(Began::Goes(own)));
        assert(status_plans_as::<S>(answers, *app, *record, *action, own, exists, id, writes.next, depth.levels(), app.timers@.len(), status_timers@));
        assert(status_timers_left::<S>(answers, *app, *action, *before, *given_id, depth.levels(), writes.next, status_timers@));
    }
    @*/
    Ok(Decided::Applied(Transition {
        next: writes.next,
        written: writes.written,
        follow_ons,
        status_timers,
    }))
}

/// What names a follow-on that could not be planned: where it goes, or the action that declares it.
fn follow_on_named<'a>(follow_on: &'a FollowOn, action: &'a Action) -> &'a Name {
    match follow_on {
        FollowOn::Intent { action, .. } | FollowOn::Message { action, .. } => action,
        FollowOn::ToOtherApp(message) => &message.action,
        FollowOn::ArmTimer { timer, .. } | FollowOn::CancelTimer { timer } => timer,
        FollowOn::OutsideCall { destination, .. } => destination,
        FollowOn::ModuleCall { module, .. } => module,
        FollowOn::Make { record, .. } => record,
        // A change of a grant goes nowhere of its own, nor does a condition, so the action that declares it says which.
        FollowOn::Grant(_) | FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => &action.name,
    }
}

/// Whether the move leaves its own record in one of these statuses: its status on what the move leaves, in the set of
/// them, as a term.
fn left_in<S: ValueSide>(
    side: &mut S,
    record: &Record,
    action: &Action,
    statuses: &[Name],
    id: &S::Term,
    next: &Tables<S::Term>,
) -> Step<S::Term> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(made) ==> left_in_means::<S>(old(side).answers(), *record, *action, statuses@, *id, *next) == Some(made),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let own = side.get(table_of(next, &action.record)?, id)?;
    let left = side.field(&own, &action.record, &record.status)?;
    let mut items = Vec::new();
    for status in /*@ it: @*/ statuses.iter()
    /*@
        invariant
            (*side).answers() == answers,
            answers == old(side).answers(),
            variants_mean::<S>(answers, statuses@.take(it.index@ as int)) == Some(items@),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        let one = side.variant(status, None)?;
        items.push(one);
        /*@
        proof {
            assert(statuses@[at] == *status);
            assert(statuses@.take(at + 1).drop_last() =~= statuses@.take(at));
            assert(statuses@.take(at + 1).last() == statuses@[at]);
        }
        @*/
    }
    /*@ proof { assert(statuses@.take(statuses@.len() as int) =~= statuses@); } @*/
    let set = side.make_set(items)?;
    side.contains(&set, &left)
}

/// Whether the move's own record was in this status before the move, as a term: there, and in it.
fn was_in<S: ValueSide>(
    side: &mut S,
    action: &Action,
    record: &Record,
    this: &Option<S::Term>,
    exists: &S::Term,
    status: &Name,
) -> Step<S::Term> /*@ named made @*/
/*@
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(made) ==> was_in_means::<S>(old(side).answers(), *action, *record, *this, *exists, *status) == Some(made),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let no = side.literal(&Value::Bool(false))?;
    let Some(this) = this else {
        return Ok(no);
    };
    let had = side.field(this, &action.record, &record.status)?;
    let was = side.is_variant(&had, status)?;
    /*@ let ghost was_then = was; @*/
    /*@ let ghost no_then = no; @*/
    side.choose(
        exists,
        |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
        /*@
            ensures
                final(_side).answers() == old(_side).answers(),
                chosen == Ok::<S::Term, StepError>(was_then),
        @*/
        { Ok(was) },
        |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
        /*@
            ensures
                final(_side).answers() == old(_side).answers(),
                chosen == Ok::<S::Term, StepError>(no_then),
        @*/
        { Ok(no) },
    )
}

/// Whether the move leaves its own record in this status, as a term.
fn is_left_in<S: ValueSide>(
    side: &mut S,
    record: &Record,
    action: &Action,
    id: &S::Term,
    next: &Tables<S::Term>,
    status: &Name,
) -> Step<S::Term> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(made) ==> is_left_in_means::<S>(old(side).answers(), *record, *action, *id, *next, *status) == Some(made),
@*/
{
    let own = side.get(table_of(next, &action.record)?, id)?;
    let left = side.field(&own, &action.record, &record.status)?;
    side.is_variant(&left, status)
}

/// The status a timer is declared on, when it is declared on a status of this action's own type.
fn status_of_its_own<'a>(timer: &'a Timer, action: &Action) -> Option<&'a Name> /*@ named found @*/
/*@
    ensures
        found matches Some(status) ==> timer.when is WhileIn && timer.record@ == action.record@ && *status == timer.when->WhileIn_status,
        found is None ==> !(timer.when is WhileIn && timer.record@ == action.record@),
@*/
{
    match &timer.when {
        TimerWhen::WhileIn { status, .. } => {
            if timer.record.same(&action.record) {
                Some(status)
            } else {
                None
            }
        }
        TimerWhen::Wait { .. } | TimerWhen::Cron { .. } => None,
    }
}

/// What the move leaves of each timer the app declares on a status of the move's own type, in the order the app declares
/// them: an arming where the move enters that status, then a cancel where it leaves it, each as `follows` keeps it, and
/// nothing of any other timer (S-WORK-01, decision 191 (p) item 4). No follow-on names such a timer, so this is the
/// only way one is armed or cancelled.
fn status_plans<S: ValueSide>(
    side: &mut S,
    on: &OnMove<'_, '_, S::Term>,
    record: &Record,
    this: &Option<S::Term>,
    exists: &S::Term,
    next: &Tables<S::Term>,
) -> Step<Vec<Planned<S::Term>>> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(made) ==> status_plans_as::<S>(
            old(side).answers(), *on.app, *record, *on.action, *this, *exists, *on.id, *next, on.depth.levels(), on.app.timers@.len(), made@,
        ),
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let mut plans = Vec::new();
    for timer in /*@ it: @*/ on.app.timers.iter()
    /*@
        invariant
            names_are_ordered(),
            terms_behave::<S::Term>(),
            (*side).answers() == answers,
            answers == old(side).answers(),
            status_plans_as::<S>(answers, *on.app, *record, *on.action, *this, *exists, *on.id, *next, on.depth.levels(), it.index@ as nat, plans@),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost so_far = plans@; @*/
        /*@ proof { assert(on.app.timers@[at] == *timer); } @*/
        if let Some(status) = status_of_its_own(timer, on.action) {
            let Ok(was) = was_in(side, on.action, record, this, exists, status) else {
                return Err(cannot_apply(&timer.name));
            };
            let Ok(left) = is_left_in(side, record, on.action, on.id, next, status) else {
                return Err(cannot_apply(&timer.name));
            };
            let Ok(not_left) = side.not(&left) else {
                return Err(cannot_apply(&timer.name));
            };
            let Ok(no) = side.literal(&Value::Bool(false)) else {
                return Err(cannot_apply(&timer.name));
            };
            let Ok(none) = side.literal(&Value::Bool(false)) else {
                return Err(cannot_apply(&timer.name));
            };
            /*@ let ghost was_then = was; @*/
            /*@ let ghost left_then = left; @*/
            /*@ let ghost not_left_then = not_left; @*/
            /*@ let ghost no_then = no; @*/
            /*@ let ghost none_then = none; @*/
            /*@ proof { assert(no_then == none_then); } @*/
            // In it now and not before.
            let Ok(enters) = side.choose(
                &was,
                |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    ensures
                        final(_side).answers() == old(_side).answers(),
                        chosen == Ok::<S::Term, StepError>(no_then),
                @*/
                { Ok(no) },
                |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    ensures
                        final(_side).answers() == old(_side).answers(),
                        chosen == Ok::<S::Term, StepError>(left_then),
                @*/
                { Ok(left) },
            ) else {
                return Err(cannot_apply(&timer.name));
            };
            // In it before and not now.
            let Ok(leaves) = side.choose(
                &was,
                |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    ensures
                        final(_side).answers() == old(_side).answers(),
                        chosen == Ok::<S::Term, StepError>(not_left_then),
                @*/
                { Ok(not_left) },
                |_side: &mut S| -> Step<S::Term> /*@ named chosen @*/
                /*@
                    ensures
                        final(_side).answers() == old(_side).answers(),
                        chosen == Ok::<S::Term, StepError>(none_then),
                @*/
                { Ok(none) },
            ) else {
                return Err(cannot_apply(&timer.name));
            };
            /*@
            proof {
                assert(was_in_means::<S>(answers, *on.action, *record, *this, *exists, *status) == Some(was_then));
                assert(is_left_in_means::<S>(answers, *record, *on.action, *on.id, *next, *status) == Some(left_then));
                assert(enters_means::<S>(answers, was_then, left_then) == Some(enters));
                assert(leaves_means::<S>(answers, was_then, left_then) == Some(leaves));
            }
            @*/
            let Ok(arms) = side.follows(&enters) else {
                return Err(cannot_apply(&timer.name));
            };
            if arms {
                let Ok(at) = timer_due(side, on.app, on.action, timer, on.id, next, on.depth) else {
                    return Err(cannot_apply(&timer.name));
                };
                plans.push(Planned::ArmTimer {
                    timer: timer.name.clone(),
                    at,
                    input: BTreeMap::new(),
                });
            }
            /*@ let ghost armed = plans@; @*/
            let Ok(cancels) = side.follows(&leaves) else {
                return Err(cannot_apply(&timer.name));
            };
            if cancels {
                plans.push(Planned::CancelTimer {
                    timer: timer.name.clone(),
                });
            }
            /*@
            proof {
                if cancels {
                    assert(plans@.drop_last() =~= armed);
                } else {
                    assert(plans@ =~= armed);
                }
                if arms {
                    assert(armed.drop_last() =~= so_far);
                } else {
                    assert(armed =~= so_far);
                }
            }
            @*/
        }
    }
    Ok(plans)
}

fn apply_effect<S: ValueSide>(
    side: &mut S,
    on: &OnMove<'_, '_, S::Term>,
    effect: &Effect,
    writes: &mut Writes<'_, S>,
) -> Step<Option<Refusal>> /*@ named applied @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        final(writes).now == old(writes).now,
        applied is Ok ==> keeps_what_it_wrote(old(writes).written@, final(writes).written@),
        applied matches Ok(None) ==> has_written(final(writes).written@, writes_to(*effect, on.action.record)),
        applied matches Ok(None) ==> effect_left::<S>(old(side).answers(), *on.app, *on.action, *effect, *on.id, *on.frame, *old(writes).now, on.depth.levels(), left_by(*old(writes)))
            == Some(Ok::<Left<S::Term>, Refusal>(left_by(*final(writes)))),
        applied matches Ok(Some(refusal)) ==> effect_left::<S>(old(side).answers(), *on.app, *on.action, *effect, *on.id, *on.frame, *old(writes).now, on.depth.levels(), left_by(*old(writes)))
            == Some(Err::<Left<S::Term>, Refusal>(refusal)),
@*/
{
    let (app, action, id, frame, depth) = (on.app, on.action, on.id, on.frame, on.depth);
    match effect {
        Effect::Set {
            on: Target::This,
            field,
            value,
        } => {
            let value = evaluate(side, value, frame, depth.child())?;
            writes.set_field(side, &action.record, id, field, &value)?;
        }
        Effect::Set {
            on: Target::Child { record, id: child },
            field,
            value,
        } => {
            let child = evaluate(side, child, frame, depth.child())?;
            let child = side.id_of(record, &child)?;
            let exists = side.has_key(table_of(&writes.next, record)?, &child)?;
            if !side.may_go_on(&exists)? {
                return Ok(Some(Refusal::NoSuchChild { record: record.clone() }));
            }
            let value = evaluate(side, value, frame, depth.child())?;
            writes.set_field(side, record, &child, field, &value)?;
        }
        Effect::Spawn {
            record,
            id: child,
            fields,
        } => {
            let Some(declared) = app.record(record) else {
                return Err(StepError::NotDeclared(record.clone()));
            };
            let child = evaluate(side, child, frame, depth.child())?;
            let child = side.id_of(record, &child)?;
            let exists = side.has_key(table_of(&writes.next, record)?, &child)?;
            let absent = side.not(&exists)?;
            if !side.may_go_on(&absent)? {
                return Ok(Some(Refusal::ChildExists { record: record.clone() }));
            }
            let given = fields_of(side, fields, frame, depth)?;
            let row = blank_record(side, declared, given, writes.now)?;
            writes.put_row(side, record, &child, row)?;
        }
    }
    Ok(None)
}

fn optional<S: ValueSide>(
    side: &mut S,
    expr: Option<&Expr>,
    frame: &Frame<'_, S::Term>,
    depth: &Below,
) -> Step<Option<S::Term>> /*@ named made @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        made matches Ok(made) ==> optional_is::<S>(old(side).answers(), match expr { Some(expr) => Some(*expr), None => None }, *frame, depth.levels(), made),
@*/
{
    match expr {
        Some(expr) => Ok(Some(evaluate(side, expr, frame, depth.child())?)),
        None => Ok(None),
    }
}

/// A follow-on as data, with its expressions read on the records before the move.
fn plan<S: ValueSide>(
    side: &mut S,
    on: &OnMove<'_, '_, S::Term>,
    follow_on: &FollowOn,
    next: &Tables<S::Term>,
) -> Step<Planned<S::Term>> /*@ named planned @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        planned matches Ok(planned) ==> plans(*follow_on, planned),
        planned matches Ok(planned) ==> plan_means::<S>(old(side).answers(), *on.app, *on.action, *follow_on, *on.id, *on.frame, *next, on.depth.levels(), planned),
@*/
{
    let (app, action, id, frame, depth) = (on.app, on.action, on.id, on.frame, on.depth);
    Ok(match follow_on {
        FollowOn::Intent {
            action: target,
            on,
            input,
        } => {
            let on = match on {
                Target::This => None,
                Target::Child { record, id: child } => {
                    let child = evaluate(side, child, frame, depth.child())?;
                    Some((record.clone(), side.id_of(record, &child)?))
                }
            };
            Planned::Intent {
                action: target.clone(),
                on,
                input: fields_of(side, input, frame, depth)?,
            }
        }
        // A message moves the record of its move's record type that its id names, so the id it goes to is of that type
        // (S-IR-05, decision 191 (o)).
        FollowOn::Message {
            record,
            action: target,
            to,
            input,
            paths,
        } => {
            let which = evaluate(side, to, frame, depth.child())?;
            Planned::Message {
                action: target.clone(),
                to: side.id_of(record, &which)?,
                input: fields_of(side, input, frame, depth)?,
                paths: paths.clone(),
            }
        }
        FollowOn::ToOtherApp(message) => Planned::ToOtherApp {
            alias: message.alias.clone(),
            action: message.action.clone(),
            foreign_id: optional(side, message.foreign_id.as_ref(), frame, depth)?,
            input: fields_of(side, &message.input, frame, depth)?,
            paths: message.paths.clone(),
        },
        FollowOn::ArmTimer { timer, input } => {
            let Some(declared) = app.timer(timer) else {
                return Err(StepError::NotDeclared(timer.clone()));
            };
            Planned::ArmTimer {
                timer: timer.clone(),
                at: timer_due(side, app, action, declared, id, next, depth)?,
                input: fields_of(side, input, frame, depth)?,
            }
        }
        FollowOn::CancelTimer { timer } => Planned::CancelTimer { timer: timer.clone() },
        FollowOn::OutsideCall {
            destination,
            request,
            paths,
        } => Planned::OutsideCall {
            destination: destination.clone(),
            request: evaluate(side, request, frame, depth.child())?,
            paths: paths.clone(),
        },
        FollowOn::ModuleCall { module, input, paths } => Planned::ModuleCall {
            module: module.clone(),
            input: evaluate(side, input, frame, depth.child())?,
            paths: paths.clone(),
        },
        FollowOn::Grant(change) => Planned::Grant {
            gives: change.gives,
            holder: evaluate(side, &change.holder, frame, depth.child())?,
            what: change.what.clone(),
            scope: optional(side, change.scope.as_ref(), frame, depth)?,
            expiry: optional(side, change.expiry.as_ref(), frame, depth)?,
            budget: optional(side, change.budget.as_ref(), frame, depth)?,
            paths: change.paths.clone(),
        },
        FollowOn::Make {
            record,
            id: given,
            action: target,
            input,
            paths,
            if_missing,
        } => match given {
            // The maker's own id, typed, as an id of the type it makes: no text is parsed here (decision 191 (p)).
            Some(given) => {
                let own = evaluate(side, given, frame, depth.child())?;
                Planned::Make {
                    action: target.clone(),
                    to: side.id_of(record, &own)?,
                    input: fields_of(side, input, frame, depth)?,
                    paths: paths.clone(),
                    if_missing: *if_missing,
                }
            }
            // The kernel mints it at the sender's commit, from what keys this make (decision 174).
            None => Planned::MakeMinted {
                record: record.clone(),
                action: target.clone(),
                input: fields_of(side, input, frame, depth)?,
                paths: paths.clone(),
                if_missing: *if_missing,
            },
        },
        // A condition on the follow-on after it is the step's own to read, and plans nothing.
        FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => {
            return Err(StepError::WrongType {
                operation: "a condition on a follow-on, which plans nothing",
            });
        }
    })
}

/// When a timer armed by this move comes due, from the commit's time.
fn timer_due<S: ValueSide>(
    side: &mut S,
    app: &App,
    action: &Action,
    timer: &Timer,
    id: &S::Term,
    next: &Tables<S::Term>,
    depth: &Below,
) -> Step<S::Term> /*@ named due @*/
/*@
    requires
        names_are_ordered(),
        terms_behave::<S::Term>(),
    ensures
        final(side).answers() == old(side).answers(),
        due matches Ok(due) ==> timer_due_means::<S>(old(side).answers(), *app, *action, *timer, *id, *next, depth.levels()) == Some(due),
@*/
{
    let now = side.now()?;
    match &timer.when {
        // A status's wait is read as a delay's, on what the move that enters the status leaves.
        TimerWhen::Wait { after } | TimerWhen::WhileIn { after, .. } => {
            let own = if timer.record.same(&action.record) {
                Some(side.get(table_of(next, &action.record)?, id)?)
            } else {
                None
            };
            let frame = match &own {
                Some(own) => Frame::over(app, next).reading_this(own, id),
                None => Frame::over(app, next),
            };
            let after = evaluate(side, after, &frame, depth.child())?;
            side.time_plus(&now, &after)
        }
        TimerWhen::Cron { schedule, zone } => side.cron_next(schedule, zone, &now),
    }
}

/*@ } @*/

// ---- what the loader reads of a condition ----

/// The parts a condition is made of by a connective, each with whether its being true counts against the whole:
/// what `not` holds and what `implies` is given do, and the rest stand as they are. Nothing for any other
/// condition. What the connectives mean is the step's, so the loader's checks ask here (S-AUTH-08).
pub fn connective_parts(expr: &Expr) -> Option<Vec<(&Expr, bool)>> {
    if let Expr::Unary(UnaryOp::Not, inner) = expr {
        return Some(alloc::vec![(inner.as_ref(), true)]);
    }
    if let Expr::Binary(BinaryOp::Implies, given, then) = expr {
        return Some(alloc::vec![(given.as_ref(), true), (then.as_ref(), false)]);
    }
    if let Expr::Many(ManyOp::And | ManyOp::Or, items) = expr {
        return Some(items.iter().map(|item| (item, false)).collect());
    }
    None
}

// ---- what the explorer reads of an app ----

/// Does this read the commit's time anywhere?
#[must_use]
pub fn reads_commit_time(expr: &Expr) -> bool {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if matches!(current, Expr::Context(Context::Now)) {
            return true;
        }
        pending.extend(current.parts());
    }
    false
}

/// Each literal this expression compares something with, for what a search tries as an input (S-VERIFY-04).
pub fn compared_literals(expr: &Expr) -> Vec<&Value> {
    let mut literals = Vec::new();
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Binary(op, one, two) = current
            && matches!(
                op,
                BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessOrEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterOrEqual
            )
        {
            for side in [one, two] {
                if let Expr::Literal(value) = side.as_ref() {
                    literals.push(value);
                }
            }
        }
        pending.extend(current.parts());
    }
    literals
}

/// Each literal member of a set or a list this expression asks whether something is in, written as a literal set or
/// list or made of literals, so the vacuity search gives an input from a named set its members (S-VERIFY-10).
pub fn set_members(expr: &Expr) -> Vec<&Value> {
    let mut members = Vec::new();
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Binary(BinaryOp::Contains, set, _) = current {
            if let Expr::Literal(Value::Set(items)) = set.as_ref() {
                members.extend(items.iter());
            }
            if let Expr::Literal(Value::List(items)) = set.as_ref() {
                members.extend(items.iter());
            }
            if let Expr::Many(ManyOp::MakeSet | ManyOp::MakeList, items) = set.as_ref() {
                for item in items {
                    if let Expr::Literal(value) = item {
                        members.push(value);
                    }
                }
            }
        }
        pending.extend(current.parts());
    }
    members
}

/// The type of each table this expression goes through by its ids, once for each time it does (S-VERIFY-04).
pub fn tables_gone_through(expr: &Expr) -> Vec<&Name> {
    let mut tables = Vec::new();
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Unary(UnaryOp::Keys, table) = current
            && let Expr::Table(record) | Expr::NextTable(record) = table.as_ref()
        {
            tables.push(record);
        }
        pending.extend(current.parts());
    }
    tables
}

/// The tables a count on this side of a comparison goes through: of a set or a list, or a fold, so that it grows with
/// the records a search holds.
pub fn tables_counted(side: &Expr) -> Vec<&Name> {
    let mut tables = Vec::new();
    let mut pending = alloc::vec![side];
    while let Some(current) = pending.pop() {
        match current {
            Expr::Unary(op, counted) => match op {
                UnaryOp::Size | UnaryOp::Length => tables.extend(tables_gone_through(counted)),
                UnaryOp::Not | UnaryOp::Negate | UnaryOp::Head | UnaryOp::Tail | UnaryOp::Keys | UnaryOp::PersonOf => {
                    pending.extend(current.parts())
                }
            },
            Expr::Fold { over, .. } => tables.extend(tables_gone_through(over)),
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
            | Expr::AgentKindIs(_)
            | Expr::Field { .. }
            | Expr::Stamp { .. }
            | Expr::Binary(..)
            | Expr::Many(..)
            | Expr::If { .. }
            | Expr::MakeRecord(_)
            | Expr::With { .. }
            | Expr::MakeMap(_)
            | Expr::Put { .. }
            | Expr::Variant { .. }
            | Expr::Match { .. }
            | Expr::Bind { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(_)
            | Expr::Calendar { .. } => pending.extend(current.parts()),
        }
    }
    tables
}

/// The whole number this expression is, if the spec writes it as one.
fn literal_int(expr: &Expr) -> Option<&Int> {
    match expr {
        Expr::Literal(Value::Int(number)) => Some(number),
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
        | Expr::AgentKindIs(_)
        | Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. }
        | Expr::MakeRecord(_)
        | Expr::With { .. }
        | Expr::MakeMap(_)
        | Expr::Put { .. }
        | Expr::Variant { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => None,
    }
}

/// How many records of each type this expression takes to break, past what it names: a count of them it compares with
/// a number takes one more than that number, on either side and under any comparison, up to what a search could reach,
/// and a table it goes through N times at once takes N, one for each thing it can tell apart (S-VERIFY-04).
pub fn records_it_takes(expr: &Expr) -> Vec<(&Name, usize)> {
    let mut takes = Vec::new();
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Binary(
            BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessOrEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterOrEqual,
            one,
            two,
        ) = current
        {
            for (side, other) in [(one, two), (two, one)] {
                let Some(number) = literal_int(other) else {
                    continue;
                };
                let Ok(number) = number.to_decimal().parse::<usize>() else {
                    continue;
                };
                let records = number.saturating_add(1);
                if u64::try_from(records).is_ok_and(|records| records <= RECORDS_A_COUNT_TAKES.value().0) {
                    for table in tables_counted(side) {
                        takes.push((table, records));
                    }
                }
            }
        }
        pending.extend(current.parts());
    }
    let gone_through = tables_gone_through(expr);
    for table in &gone_through {
        let times = gone_through.iter().filter(|other| *other == table).count();
        takes.push((*table, times));
    }
    takes
}

/// For each follow-on a move of this action may plan, in order, whether it happens only on a condition: whether a
/// `WhenLeft` or a `WhenHolds` stands right before it. A run over solver terms keeps each such one and notes its
/// condition in order, so this says which of what it planned that condition is for.
pub fn planned_on_a_condition(action: &Action) -> Vec<bool> {
    let mut each = Vec::new();
    let mut after_a_condition = false;
    for follow_on in &action.follow_ons {
        match follow_on {
            FollowOn::WhenLeft { .. } | FollowOn::WhenHolds { .. } => after_a_condition = true,
            FollowOn::Intent { .. }
            | FollowOn::Message { .. }
            | FollowOn::ToOtherApp(_)
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::OutsideCall { .. }
            | FollowOn::ModuleCall { .. }
            | FollowOn::Grant(_)
            | FollowOn::Make { .. } => {
                each.push(after_a_condition);
                after_a_condition = false;
            }
        }
    }
    each
}

/// The action of each intent, each message and each make this action sends, by its record type and its name.
pub fn actions_it_sends_to(action: &Action) -> Vec<(&Name, &Name)> {
    let sends = action.follow_ons.iter().filter_map(|follow_on| match follow_on {
        FollowOn::Intent { action: sent, on, .. } => Some((on_record(action, on), sent)),
        FollowOn::Message { record, action, .. } | FollowOn::Make { record, action, .. } => Some((record, action)),
        FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Grant(_)
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => None,
    });
    sends.collect()
}

/// The action of each message this action sends to the id in this input key, by its record type and its name.
pub fn actions_it_sends_to_input<'a>(action: &'a Action, key: &Name) -> Vec<(&'a Name, &'a Name)> {
    let sends = action.follow_ons.iter().filter_map(|follow_on| match follow_on {
        FollowOn::Message {
            record,
            action,
            to: Expr::Input(input),
            ..
        } if input == key => Some((record, action)),
        FollowOn::Message { .. }
        | FollowOn::Intent { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Grant(_)
        | FollowOn::Make { .. }
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => None,
    });
    sends.collect()
}

/// One name of its app a follow-on leaves work for: an action an intent or a message moves, or that an outcome path of
/// a message or a call goes to, or a timer it arms. A version that comes after must still hold each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowOnName<'a> {
    /// An action, by its record type and its name.
    Action(&'a Name, &'a Name),
    Timer(&'a Name),
}

/// The record type an intent moves: the action's own, or a child's.
fn on_record<'a>(action: &'a Action, on: &'a Target) -> &'a Name {
    match on {
        Target::This => &action.record,
        Target::Child { record, .. } => record,
    }
}

/// What this follow-on names of its app, in the order it names them: an intent's action, a message's or a make's action
/// and then its paths, a call's paths, an armed timer. A follow-on to another app, a timer's cancel and a grant name none,
/// nor does a condition on the follow-on after it, which the step reads in the move's commit and no work holds after it.
/// Each path is an action of the record type of `sender`, the action that declares the follow-on, since it moves the
/// record that action moved.
pub fn names_of_a_follow_on<'a>(sender: &'a Action, follow_on: &'a FollowOn) -> Vec<FollowOnName<'a>> {
    let mut named = Vec::new();
    match follow_on {
        FollowOn::Intent { action, on, .. } => named.push(FollowOnName::Action(on_record(sender, on), action)),
        FollowOn::Message {
            record, action, paths, ..
        }
        | FollowOn::Make {
            record, action, paths, ..
        } => {
            named.push(FollowOnName::Action(record, action));
            name_the_paths(&sender.record, paths, &mut named);
        }
        FollowOn::OutsideCall { paths, .. } | FollowOn::ModuleCall { paths, .. } => {
            name_the_paths(&sender.record, paths, &mut named);
        }
        FollowOn::ArmTimer { timer, .. } => named.push(FollowOnName::Timer(timer)),
        FollowOn::ToOtherApp(_)
        | FollowOn::CancelTimer { .. }
        | FollowOn::Grant(_)
        | FollowOn::WhenLeft { .. }
        | FollowOn::WhenHolds { .. } => {}
    }
    named
}

/// The actions an outcome's paths go to: applied, failed, unknown, refused, each of the sender's record type.
fn name_the_paths<'a>(record: &'a Name, paths: &'a OutcomePaths, named: &mut Vec<FollowOnName<'a>>) {
    let each = [&paths.applied, &paths.failed, &paths.unknown, &paths.refused];
    named.extend(
        each.into_iter()
            .flatten()
            .map(|path| FollowOnName::Action(record, path)),
    );
}
