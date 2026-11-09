//! The one step: what an expression means, and what one action does (S-VERIFY-05, C-01).
//!
//! This file holds the one `match` that gives the IR's kinds their meaning, and [`cedar_form`] says what those of a
//! policy statement's condition mean in Cedar's forms. It runs over any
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
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::Grantable;
use temper_ir::kinds::record::{Record, Stamp};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Name, Value};

use crate::value_side::{Step, StepError, ValueSide};

pub mod cedar_form;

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
    @*/ {
        Self {
            this: Some(this),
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
    @*/ {
        Self {
            next_tables: Some(next_tables),
            ..self
        }
    }
}

/// What an action's expressions are read with: `evaluate`, below, for whatever a step runs over.
pub trait Evaluates: ValueSide {
    fn evaluated(&mut self, expr: &Expr, frame: &Frame<'_, Self::Term>) -> Step<Self::Term>;
}

/*@ } @*/

impl<S: ValueSide> Evaluates for S {
    fn evaluated(&mut self, expr: &Expr, frame: &Frame<'_, Self::Term>) -> Step<Self::Term> {
        evaluate(self, expr, frame)
    }
}

/// The value of one expression.
pub fn evaluate<S: ValueSide>(side: &mut S, expr: &Expr, frame: &Frame<'_, S::Term>) -> Step<S::Term> {
    eval(side, expr, frame, DepthLeft::of(RECURSION))
}

/*@ verus! { @*/

impl<'a, T> Frame<'a, T> {
    fn holding<'b>(&'b self, binding: &'b Binding<'b, T>) -> Frame<'b, T>
    where
        'a: 'b,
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
fn record_of_table(table: &Expr) -> Option<&Name> {
    match table {
        Expr::Table(record) | Expr::NextTable(record) => Some(record),
        Expr::This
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
fn record_of_keys(keys: &Expr) -> Option<&Name> {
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

/// An id a table is asked about, as an id of the table's own type: `child_id` starts from its parent's.
fn keyed_as<S: ValueSide>(side: &mut S, table: Option<&Name>, id: S::Term) -> Step<S::Term> {
    match table {
        Some(record) => side.id_of(record, &id),
        None => Ok(id),
    }
}

fn eval<S: ValueSide>(side: &mut S, expr: &Expr, frame: &Frame<'_, S::Term>, depth: DepthLeft) -> Step<S::Term>
/*@
    requires
        names_are_ordered(),
    decreases
        depth.levels(),
@*/
{
    /*@ let ghost levels = depth.levels(); @*/
    let below = match depth.deeper() {
        Ok(below) => below,
        Err(reached) => return Err(StepError::Limit(reached)),
    };
    match expr {
        Expr::Literal(value) => side.literal(value),
        Expr::Bound(name) => bound_value(frame, name),
        Expr::This => match frame.this {
            Some(this) => Ok(this.clone()),
            None => Err(StepError::NoRecordHere),
        },
        Expr::Table(record) => match table_of(frame.tables, record) {
            Ok(table) => Ok(table.clone()),
            Err(why) => Err(why),
        },
        Expr::NextTable(record) => {
            let Some(tables) = frame.next_tables else {
                return Err(StepError::NoSuchTable(record.clone()));
            };
            match table_of(tables, record) {
                Ok(table) => Ok(table.clone()),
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
            let of = eval(side, of, frame, below.child())?;
            side.field(&of, record, field)
        }
        Expr::Stamp { of, which } => {
            let of = eval(side, of, frame, below.child())?;
            side.stamp(&of, *which)
        }
        Expr::Unary(op, one) => {
            let one = eval(side, one, frame, below.child())?;
            unary(side, *op, &one)
        }
        Expr::Binary(BinaryOp::ChildId, one, two) => {
            // A child's parent, said as the move's own record, is that record's id.
            let first = match &**one {
                Expr::This => match frame.this_id {
                    Some(id) => id.clone(),
                    None => return Err(StepError::NoRecordHere),
                },
                Expr::Literal(_)
                | Expr::Bound(_)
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
                | Expr::Calendar { .. } => eval(side, one, frame, below.child())?,
            };
            let second = eval(side, two, frame, below.child())?;
            binary(side, BinaryOp::ChildId, &first, &second)
        }
        Expr::Binary(BinaryOp::Implies, one, two) => {
            let first = eval(side, one, frame, below.child())?;
            // What `implies` has settled by its first side, its second never runs for.
            let second = side.choose(
                &first,
                |side: &mut S| eval(side, two, frame, below.child()),
                |side: &mut S| side.literal(&Value::Bool(true)),
            )?;
            binary(side, BinaryOp::Implies, &first, &second)
        }
        Expr::Binary(BinaryOp::Get, one, two) => {
            let first = eval(side, one, frame, below.child())?;
            let second = eval(side, two, frame, below.child())?;
            let second = keyed_as(side, record_of_table(one), second)?;
            binary(side, BinaryOp::Get, &first, &second)
        }
        Expr::Binary(BinaryOp::Contains, one, two) => {
            let first = eval(side, one, frame, below.child())?;
            let second = eval(side, two, frame, below.child())?;
            let second = keyed_as(side, record_of_keys(one), second)?;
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
            let first = eval(side, one, frame, below.child())?;
            let second = eval(side, two, frame, below.child())?;
            binary(side, *op, &first, &second)
        }
        // `and` and `or` stop at the first item that settles them, so a later item that would stop the
        // run does not run for a value an earlier one ruled out.
        Expr::Many(ManyOp::And, items) => {
            let mut all = side.literal(&Value::Bool(true))?;
            for item in items.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                all = side.choose(
                    &all,
                    |side: &mut S| eval(side, item, frame, below.child()),
                    |side: &mut S| side.literal(&Value::Bool(false)),
                )?;
            }
            Ok(all)
        }
        Expr::Many(ManyOp::Or, items) => {
            let mut any = side.literal(&Value::Bool(false))?;
            for item in items.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                any = side.choose(
                    &any,
                    |side: &mut S| side.literal(&Value::Bool(true)),
                    |side: &mut S| eval(side, item, frame, below.child()),
                )?;
            }
            Ok(any)
        }
        Expr::Many(ManyOp::MakeSet, items) => {
            let mut made = Vec::new();
            for item in items.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.push(eval(side, item, frame, below.child())?);
            }
            side.make_set(made)
        }
        Expr::Many(ManyOp::MakeList, items) => {
            let mut made = Vec::new();
            for item in items.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.push(eval(side, item, frame, below.child())?);
            }
            side.make_list(made)
        }
        Expr::If {
            condition,
            then,
            otherwise,
        } => {
            let condition = eval(side, condition, frame, below.child())?;
            side.choose(
                &condition,
                |side: &mut S| eval(side, then, frame, below.child()),
                |side: &mut S| eval(side, otherwise, frame, below.child()),
            )
        }
        Expr::MakeRecord(fields) => {
            let mut made = BTreeMap::new();
            for (name, value) in fields.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.insert(name.clone(), eval(side, value, frame, below.child())?);
            }
            side.make_record(made)
        }
        Expr::With { of, field, value } => {
            let of = eval(side, of, frame, below.child())?;
            let value = eval(side, value, frame, below.child())?;
            side.with(&of, field, &value)
        }
        Expr::MakeMap(entries) => {
            let mut made = Vec::new();
            for entry in entries.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                let key = eval(side, &entry.0, frame, below.child())?;
                made.push((key, eval(side, &entry.1, frame, below.child())?));
            }
            side.make_map(made)
        }
        Expr::Put { map, key, value } => {
            let map = eval(side, map, frame, below.child())?;
            let key = eval(side, key, frame, below.child())?;
            let value = eval(side, value, frame, below.child())?;
            side.put(map, &key, value)
        }
        Expr::Variant { name, payload } => match payload {
            Some(payload) => {
                let payload = eval(side, payload, frame, below.child())?;
                side.variant(name, Some(&payload))
            }
            None => side.variant(name, None),
        },
        Expr::Match { on, arms } => {
            let on = eval(side, on, frame, below.child())?;
            // From the last arm back: an arm's own variant runs its body, and any other leaves what the
            // arms after it gave. So only the arm a value takes runs over values.
            let mut later: Step<S::Term> = side.no_matching_arm();
            for arm in arms.iter().rev()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                let takes_it = side.is_variant(&on, &arm.variant)?;
                later = side.choose(
                    &takes_it,
                    |side: &mut S| match &arm.bound {
                        Some(name) => {
                            let binding = Binding {
                                name,
                                value: side.payload(&on, &arm.variant)?,
                                outer: frame.bound,
                            };
                            eval(side, &arm.body, &frame.holding(&binding), below.child())
                        }
                        None => eval(side, &arm.body, frame, below.child()),
                    },
                    |_side: &mut S| later,
                );
            }
            later
        }
        Expr::Bind { op, over, bound, body } => {
            let over = eval(side, over, frame, below.child())?;
            let run = |side: &mut S, item: &S::Term| {
                let binding = Binding {
                    name: bound,
                    value: item.clone(),
                    outer: frame.bound,
                };
                eval(side, body, &frame.holding(&binding), below.child())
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
            let over = eval(side, over, frame, below.child())?;
            let start = eval(side, start, frame, below.child())?;
            side.fold(&over, start, |side: &mut S, so_far: &S::Term, item: &S::Term| {
                let holding_total = Binding {
                    name: total,
                    value: so_far.clone(),
                    outer: frame.bound,
                };
                let holding_item = Binding {
                    name: bound,
                    value: item.clone(),
                    outer: Some(&holding_total),
                };
                eval(side, body, &frame.holding(&holding_item), below.child())
            })
        }
        Expr::Format { template, values } => {
            let mut made = Vec::new();
            for value in values.iter()
            /*@ invariant names_are_ordered(), below.levels() + 1 == levels, levels == depth.levels(), @*/
            {
                made.push(eval(side, value, frame, below.child())?);
            }
            side.format(template, made)
        }
        Expr::CronNext { timer, after } => {
            let after = eval(side, after, frame, below.child())?;
            let Some(declared) = frame.app.timer(timer) else {
                return Err(StepError::NotDeclared(timer.clone()));
            };
            cron_next(side, declared, &after)
        }
        Expr::Digest(text) => {
            let text = eval(side, text, frame, below.child())?;
            side.digest(&text)
        }
        Expr::Calendar { part, of } => {
            let time = eval(side, of, frame, below.child())?;
            side.calendar(*part, &time)
        }
    }
}

fn bound_value<T: Clone>(frame: &Frame<'_, T>, name: &Name) -> Step<T> {
    let mut current = frame.bound;
    while let Some(binding) = current
    /*@ decreases current, @*/
    {
        if binding.name.same(name) {
            return Ok(binding.value.clone());
        }
        current = binding.outer;
    }
    Err(StepError::Unbound(name.clone()))
}

pub(crate) fn table_of<'t, T>(tables: &'t Tables<T>, record: &Name) -> Step<&'t T> {
    match tables.get(record) {
        Some(table) => Ok(table),
        None => Err(StepError::NoSuchTable(record.clone())),
    }
}

fn unary<S: ValueSide>(side: &mut S, op: UnaryOp, one: &S::Term) -> Step<S::Term> {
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
fn binary<S: ValueSide>(side: &mut S, op: BinaryOp, first: &S::Term, second: &S::Term) -> Step<S::Term> {
    match op {
        BinaryOp::Implies => Ok(second.clone()),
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

fn cron_next<S: ValueSide>(side: &mut S, timer: &Timer, after: &S::Term) -> Step<S::Term> {
    match &timer.when {
        TimerWhen::Cron { schedule, zone } => side.cron_next(schedule.as_str(), zone.as_str(), after),
        TimerWhen::Wait { .. } => Err(StepError::NotDeclared(timer.name.clone())),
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
}

/// What one action did: the actor's next tables, which records it wrote, and what it left for later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition<T> {
    pub next: Tables<T>,
    pub written: Vec<(Name, T)>,
    pub follow_ons: Vec<Planned<T>>,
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
        _ => false,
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
@*/

fn stop_short<T>(refusal: Refusal) -> Step<Decided<T>> /*@ named stopped @*/
/*@ ensures stopped matches Ok(Decided::Refused(_)), @*/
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
) -> Step<S::Term> {
    let mut fields = given;
    for field in &record.fields {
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

/// A move's writes as they build up: the next tables, and which records they touched.
struct Writes<'a, S: ValueSide> {
    next: Tables<S::Term>,
    written: Vec<(Name, S::Term)>,
    now: &'a S::Term,
}

fn is_written<T: PartialEq>(written: &[(Name, T)], record: &Name, id: &T) -> bool /*@ named found @*/
/*@ ensures found ==> has_written(written@, *record), @*/
{
    for entry in /*@ it: @*/ written.iter() {
        if entry.0.same(record) && entry.1.eq(id) {
            /*@ proof { assert((written@[it.index@ as int]).0@ == record@); } @*/
            return true;
        }
    }
    false
}

impl<S: ValueSide> Writes<'_, S> {
    fn put_row(&mut self, side: &mut S, record: &Name, id: &S::Term, row: S::Term) -> Step<()> /*@ named put @*/
    /*@
        ensures
            put is Ok ==> keeps_what_it_wrote(old(self).written@, final(self).written@),
            put is Ok ==> has_written(final(self).written@, *record),
    @*/ {
        let Some(table) = self.next.remove(record) else {
            return Err(StepError::NoSuchTable(record.clone()));
        };
        self.next.insert(record.clone(), side.put(table, id, row)?);
        /*@ let ghost before = self.written@; @*/
        if !is_written(self.written.as_slice(), record, id) {
            let name = record.clone();
            self.written.push((name, id.clone()));
            /*@
            proof {
                assert(self.written@[before.len() as int].0@ == record@);
                assert forall|other: Name| has_written(before, other) implies has_written(self.written@, other) by {
                    let at = choose|at: int| 0 <= at < before.len() && (#[trigger] before[at]).0@ == other@;
                    assert(self.written@[at] == before[at]);
                }
            }
            @*/
        }
        Ok(())
    }

    fn set_field(&mut self, side: &mut S, record: &Name, id: &S::Term, field: &Name, value: &S::Term) -> Step<()> /*@ named set @*/
    /*@
        ensures
            set is Ok ==> keeps_what_it_wrote(old(self).written@, final(self).written@),
            set is Ok ==> has_written(final(self).written@, *record),
    @*/ {
        let row = side.get(table_of(&self.next, record)?, id)?;
        let row = side.with(&row, field, value)?;
        let row = side.stamped(&row, Stamp::Updated, self.now)?;
        self.put_row(side, record, id, row)
    }
}

/// Is this record's status one of these?
fn starts_from<S: ValueSide>(side: &mut S, record: &Record, this: &S::Term, from: &[Name]) -> Step<S::Term> {
    let status = side.field(this, &record.name, &record.status)?;
    let mut may_start = side.literal(&Value::Bool(false))?;
    for source in from {
        let is_this_one = side.is_variant(&status, source)?;
        may_start = side.choose(
            &may_start,
            |side: &mut S| side.literal(&Value::Bool(true)),
            |_side: &mut S| Ok(is_this_one),
        )?;
    }
    Ok(may_start)
}

/// The one step of one action on one record. It checks where the action may start and its guard, and
/// computes the next records and the follow-ons. The rules are `rule_checks`', on what this returns.
pub fn transition<S: Evaluates>(
    side: &mut S,
    app: &App,
    action: &Action,
    before: &Tables<S::Term>,
    id: &S::Term,
) -> Step<Decided<S::Term>> /*@ named decided @*/
/*@
    requires
        names_are_ordered(),
    ensures
        decided matches Ok(Decided::Applied(moved)) ==> {
            // Whatever the move leaves for after its commit is what its action declares: each one, in
            // order, and no other (S-COMMIT-01, S-WORK-08). So no timer of a move is lost here.
            &&& moved.follow_ons@.len() == action.follow_ons@.len()
            &&& forall|at: int| 0 <= at < action.follow_ons@.len()
                ==> plans(action.follow_ons@[at], #[trigger] moved.follow_ons@[at])
            // And every record it wrote is known: its own, and what each effect names.
            &&& has_written(moved.written@, action.record)
            &&& forall|at: int| 0 <= at < action.effects@.len()
                ==> has_written(moved.written@, writes_to(#[trigger] action.effects@[at], action.record))
        },
@*/
{
    let Some(record) = app.record(&action.record) else {
        return Err(StepError::NotDeclared(action.record.clone()));
    };
    let table = table_of(before, &action.record)?;
    let id = side.id_of(&action.record, id)?;
    let exists = side.has_key(table, &id)?;
    let this = match &action.sources {
        Sources::Absent => {
            let absent = side.not(&exists)?;
            if !side.may_go_on(&absent)? {
                return stop_short(Refusal::RecordExists);
            }
            None
        }
        Sources::Statuses(from) => {
            if !side.may_go_on(&exists)? {
                return stop_short(Refusal::NoSuchRecord);
            }
            let this = side.get(table, &id)?;
            let may_start = starts_from(side, record, &this, from)?;
            if !side.may_go_on(&may_start)? {
                return stop_short(Refusal::WrongStatus);
            }
            Some(this)
        }
        Sources::Opening(from) => {
            let now = side.now()?;
            let this = side.choose(
                &exists,
                |side: &mut S| side.get(table, &id),
                |side: &mut S| blank_record(side, record, BTreeMap::new(), &now),
            )?;
            let may_start = side.choose(
                &exists,
                |side: &mut S| starts_from(side, record, &this, from),
                |side: &mut S| side.literal(&Value::Bool(true)),
            )?;
            if !side.may_go_on(&may_start)? {
                return stop_short(Refusal::WrongStatus);
            }
            Some(this)
        }
    };
    let frame = match &this {
        Some(this) => Frame::over(app, before).reading_this(this, &id),
        None => Frame::over(app, before),
    };
    for require in &action.guard {
        let holds = side.evaluated(&require.condition, &frame)?;
        if !side.may_go_on(&holds)? {
            return stop_short(Refusal::Guard {
                sentence: require.sentence.clone(),
            });
        }
    }

    let now = side.now()?;
    let mut writes = Writes::<S> {
        next: before.clone(),
        written: Vec::new(),
        now: &now,
    };
    let own = match &this {
        Some(this) => side.stamped(this, Stamp::Updated, &now)?,
        None => blank_record(side, record, BTreeMap::new(), &now)?,
    };
    writes.put_row(side, &action.record, &id, own)?;
    for effect in /*@ it: @*/ action.effects.iter()
    /*@
        invariant
            names_are_ordered(),
            has_written(writes.written@, action.record),
            forall|at: int| 0 <= at < it.index@
                ==> has_written(writes.written@, writes_to(#[trigger] action.effects@[at], action.record)),
    @*/
    {
        /*@ let ghost before = writes.written@; @*/
        let applied = apply_effect(side, app, action, effect, &id, &frame, &mut writes);
        let Ok(applied) = applied else {
            return Err(cannot_apply(match effect {
                Effect::Set { field, .. } => field,
                Effect::Spawn { record, .. } => record,
            }));
        };
        if let Some(refusal) = applied {
            return stop_short(refusal);
        }
        /*@
        proof {
            let at = it.index@ as int;
            assert(action.effects@[at] == *effect);
        }
        @*/
    }
    let mut follow_ons = Vec::new();
    for follow_on in /*@ it: @*/ action.follow_ons.iter()
    /*@
        invariant
            names_are_ordered(),
            follow_ons@.len() == it.index@,
            forall|at: int| 0 <= at < it.index@
                ==> plans(action.follow_ons@[at], #[trigger] follow_ons@[at]),
    @*/
    {
        let Ok(planned) = plan(side, app, action, follow_on, &id, &frame, &writes.next) else {
            return Err(cannot_apply(match follow_on {
                FollowOn::Intent { action, .. } | FollowOn::Message { action, .. } => action,
                FollowOn::ToOtherApp(message) => &message.action,
                FollowOn::ArmTimer { timer, .. } | FollowOn::CancelTimer { timer } => timer,
                FollowOn::OutsideCall { destination, .. } => destination,
                FollowOn::ModuleCall { module, .. } => module,
                // A change of a grant goes nowhere of its own, so the action that declares it says which.
                FollowOn::Grant(_) => &action.name,
            }));
        };
        follow_ons.push(planned);
    }
    Ok(Decided::Applied(Transition {
        next: writes.next,
        written: writes.written,
        follow_ons,
    }))
}

fn apply_effect<S: Evaluates>(
    side: &mut S,
    app: &App,
    action: &Action,
    effect: &Effect,
    id: &S::Term,
    frame: &Frame<'_, S::Term>,
    writes: &mut Writes<'_, S>,
) -> Step<Option<Refusal>> /*@ named applied @*/
/*@
    requires
        names_are_ordered(),
    ensures
        applied is Ok ==> keeps_what_it_wrote(old(writes).written@, final(writes).written@),
        applied matches Ok(None) ==> has_written(final(writes).written@, writes_to(*effect, action.record)),
@*/
{
    match effect {
        Effect::Set {
            on: Target::This,
            field,
            value,
        } => {
            let value = side.evaluated(value, frame)?;
            writes.set_field(side, &action.record, id, field, &value)?;
        }
        Effect::Set {
            on: Target::Child { record, id: child },
            field,
            value,
        } => {
            let child = side.evaluated(child, frame)?;
            let child = side.id_of(record, &child)?;
            let exists = side.has_key(table_of(&writes.next, record)?, &child)?;
            if !side.may_go_on(&exists)? {
                return Ok(Some(Refusal::NoSuchChild { record: record.clone() }));
            }
            let value = side.evaluated(value, frame)?;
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
            let child = side.evaluated(child, frame)?;
            let child = side.id_of(record, &child)?;
            let exists = side.has_key(table_of(&writes.next, record)?, &child)?;
            let absent = side.not(&exists)?;
            if !side.may_go_on(&absent)? {
                return Ok(Some(Refusal::ChildExists { record: record.clone() }));
            }
            let given = inputs(side, fields, frame)?;
            let row = blank_record(side, declared, given, writes.now)?;
            writes.put_row(side, record, &child, row)?;
        }
    }
    Ok(None)
}

fn inputs<S: Evaluates>(
    side: &mut S,
    input: &BTreeMap<Name, Expr>,
    frame: &Frame<'_, S::Term>,
) -> Step<BTreeMap<Name, S::Term>>
/*@ requires names_are_ordered(), @*/
{
    let mut made = BTreeMap::new();
    for (key, value) in input.iter() {
        made.insert(key.clone(), side.evaluated(value, frame)?);
    }
    Ok(made)
}

fn optional<S: Evaluates>(side: &mut S, expr: Option<&Expr>, frame: &Frame<'_, S::Term>) -> Step<Option<S::Term>> {
    match expr {
        Some(expr) => Ok(Some(side.evaluated(expr, frame)?)),
        None => Ok(None),
    }
}

/// A follow-on as data, with its expressions read on the records before the move.
fn plan<S: Evaluates>(
    side: &mut S,
    app: &App,
    action: &Action,
    follow_on: &FollowOn,
    id: &S::Term,
    frame: &Frame<'_, S::Term>,
    next: &Tables<S::Term>,
) -> Step<Planned<S::Term>> /*@ named planned @*/
/*@
    requires
        names_are_ordered(),
    ensures
        planned matches Ok(planned) ==> plans(*follow_on, planned),
@*/
{
    Ok(match follow_on {
        FollowOn::Intent {
            action: target,
            on,
            input,
        } => {
            let on = match on {
                Target::This => None,
                Target::Child { record, id: child } => {
                    let child = side.evaluated(child, frame)?;
                    Some((record.clone(), side.id_of(record, &child)?))
                }
            };
            Planned::Intent {
                action: target.clone(),
                on,
                input: inputs(side, input, frame)?,
            }
        }
        FollowOn::Message {
            action: target,
            to,
            input,
            paths,
        } => Planned::Message {
            action: target.clone(),
            to: side.evaluated(to, frame)?,
            input: inputs(side, input, frame)?,
            paths: paths.clone(),
        },
        FollowOn::ToOtherApp(message) => Planned::ToOtherApp {
            alias: message.alias.clone(),
            action: message.action.clone(),
            foreign_id: optional(side, message.foreign_id.as_ref(), frame)?,
            input: inputs(side, &message.input, frame)?,
            paths: message.paths.clone(),
        },
        FollowOn::ArmTimer { timer, input } => {
            let Some(declared) = app.timer(timer) else {
                return Err(StepError::NotDeclared(timer.clone()));
            };
            Planned::ArmTimer {
                timer: timer.clone(),
                at: timer_due(side, app, action, declared, id, next)?,
                input: inputs(side, input, frame)?,
            }
        }
        FollowOn::CancelTimer { timer } => Planned::CancelTimer { timer: timer.clone() },
        FollowOn::OutsideCall {
            destination,
            request,
            paths,
        } => Planned::OutsideCall {
            destination: destination.clone(),
            request: side.evaluated(request, frame)?,
            paths: paths.clone(),
        },
        FollowOn::ModuleCall { module, input, paths } => Planned::ModuleCall {
            module: module.clone(),
            input: side.evaluated(input, frame)?,
            paths: paths.clone(),
        },
        FollowOn::Grant(change) => Planned::Grant {
            gives: change.gives,
            holder: side.evaluated(&change.holder, frame)?,
            what: change.what.clone(),
            scope: optional(side, change.scope.as_ref(), frame)?,
            expiry: optional(side, change.expiry.as_ref(), frame)?,
            budget: optional(side, change.budget.as_ref(), frame)?,
            paths: change.paths.clone(),
        },
    })
}

/// When a timer armed by this move comes due, from the commit's time.
fn timer_due<S: Evaluates>(
    side: &mut S,
    app: &App,
    action: &Action,
    timer: &Timer,
    id: &S::Term,
    next: &Tables<S::Term>,
) -> Step<S::Term> {
    let now = side.now()?;
    match &timer.when {
        TimerWhen::Wait { after } => {
            let own = if timer.record.eq(&action.record) {
                Some(side.get(table_of(next, &action.record)?, id)?)
            } else {
                None
            };
            let frame = match &own {
                Some(own) => Frame::over(app, next).reading_this(own, id),
                None => Frame::over(app, next),
            };
            let after = side.evaluated(after, &frame)?;
            side.time_plus(&now, &after)
        }
        TimerWhen::Cron { schedule, zone } => side.cron_next(schedule.as_str(), zone.as_str(), &now),
    }
}

/*@ } @*/

// ---- what the explorer reads of an app ----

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

/// The action of each intent and each message this action sends.
pub fn actions_it_sends_to(action: &Action) -> Vec<&Name> {
    let sends = action.follow_ons.iter().filter_map(|follow_on| match follow_on {
        FollowOn::Intent { action, .. } | FollowOn::Message { action, .. } => Some(action),
        FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Grant(_) => None,
    });
    sends.collect()
}

/// The action of each message this action sends to the id in this input key.
pub fn actions_it_sends_to_input<'a>(action: &'a Action, key: &Name) -> Vec<&'a Name> {
    let sends = action.follow_ons.iter().filter_map(|follow_on| match follow_on {
        FollowOn::Message {
            action,
            to: Expr::Input(input),
            ..
        } if input == key => Some(action),
        FollowOn::Message { .. }
        | FollowOn::Intent { .. }
        | FollowOn::ToOtherApp(_)
        | FollowOn::ArmTimer { .. }
        | FollowOn::CancelTimer { .. }
        | FollowOn::OutsideCall { .. }
        | FollowOn::ModuleCall { .. }
        | FollowOn::Grant(_) => None,
    });
    sends.collect()
}
