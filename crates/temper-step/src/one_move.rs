use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::{CalendarPart, Expr};
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::schema::{CheckedInput, InputSchema, ServerValues};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::interpret::{Decided, Frame, Planned, Refusal, Tables, Transition, evaluate, transition};
use crate::on_values::{MoveFacts, OnValues};
use crate::rule_checks::{GeneratedCheck, generate_checks};
use crate::value_side::{Step, StepError, ValueSide, copy_of};
/*@ use crate::interpret::{decides_as, kept_by, names_are_ordered, no_condition_in, plans, plans_in_order, status_timers_left}; @*/
/*@ use crate::value_side::{Asked, copies_are_the_term, side_terms_behave}; @*/
/*@ use crate::rule_checks::{all_passed, passed}; @*/

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransitionTable {
    app: App,
    checks: Vec<GeneratedCheck>,
}

/*@ } @*/

impl TransitionTable {
    pub fn new(app: App) -> Self {
        let checks = generate_checks(&app);
        Self { app, checks }
    }

    pub fn checks(&self) -> &[GeneratedCheck] {
        &self.checks
    }
}

/*@ verus! { @*/

impl TransitionTable {
    /*@
    pub closed spec fn the_app(&self) -> App {
        self.app
    }

    pub closed spec fn the_checks(&self) -> Seq<GeneratedCheck> {
        self.checks@
    }
    @*/

    pub fn app(&self) -> &App /*@ named it @*/
    /*@ ensures *it == self.the_app(), @*/ {
        &self.app
    }
}

/*@ } @*/

/*@ data { @*/

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorRecords {
    tables: Tables<Value>,
}

/*@ } @*/

/*@ verus! { @*/

fn id_value(record: &Name, id: &OpaqueId) -> Value /*@ named made @*/
/*@ ensures copies_are_the_term::<OpaqueId>() ==> made == (Value::Id { record: *record, id: *id }), @*/
{
    Value::Id {
        record: record.clone(),
        id: copy_of(id),
    }
}

impl ActorRecords {
    pub fn tables_for_group(&self, app: &App, record: &Name) -> Tables<Value>
/*@ requires names_are_ordered(), @*/ {
        let mut tables = self.tables.clone();
        for declared in app.records.iter() {
            if app.same_group(&declared.name, record) && !tables.contains_key(&declared.name) {
                tables.insert(declared.name.clone(), Value::Map(SortedMap::new()));
            }
        }
        tables
    }
}

/*@ } @*/

impl ActorRecords {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_stored(mut self, record: &Name, id: &OpaqueId, fields: BTreeMap<Name, Value>) -> Self {
        let table = self
            .tables
            .entry(record.clone())
            .or_insert_with(|| Value::Map(SortedMap::new()));
        if let Value::Map(rows) = table {
            rows.insert(id_value(record, id), Value::Record(fields.into_iter().collect()));
        }
        self
    }

    pub fn converted(
        &self,
        app: &App,
        converter: &Converter,
        id: &OpaqueId,
        (now, principal): (&Time, &Principal),
    ) -> Result<Value, StepError> {
        let record = &converter.record;
        let Some(fields) = self.record(record, id) else {
            return Err(StepError::NoRecordHere);
        };
        let server = ServerValues {
            principal: principal.clone(),
            commit_time: now.clone(),
            stored_bytes: None,
        };
        let no_keys = InputSchema { keys: Vec::new() };
        let input = no_keys
            .check_request(&[], &server)
            .map_err(|_| StepError::NoRecordHere)?;
        let mut side = OnValues::new(MoveFacts {
            input: &input,
            now,
            principal,
            cause: Cause::Request,
            sender: None,
        });
        let this = Value::Record(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        );
        let tables = self.tables_for_group(app, record);
        let own = id_value(record, id);
        let frame = Frame::over(app, &tables).reading_this(&this, &own);
        let mut next = fields.clone();
        for (field, value) in converter.fields.iter() {
            next.insert(
                field.clone(),
                evaluate(&mut side, value, &frame, DepthLeft::of(RECURSION))?,
            );
        }
        let time = side.now()?;
        side.stamped(&Value::Record(next.into_iter().collect()), Stamp::Updated, &time)
    }

    pub fn conversion_of(
        &self,
        app: &App,
        conversions: &[(&Converter, &OpaqueId)],
        at: (&Time, &Principal),
    ) -> Result<Moved, StepError> {
        let mut next = self.clone();
        let mut written = Vec::new();
        for (converter, id) in conversions {
            let Value::Record(fields) = self.converted(app, converter, id, at)? else {
                return Err(StepError::NoRecordHere);
            };
            let fields = fields.iter().map(|(name, value)| (name.clone(), value.clone()));
            next = next.with_stored(&converter.record, id, fields.collect());
            written.push((converter.record.clone(), id_value(&converter.record, id)));
        }
        Ok(Moved {
            next,
            written,
            follow_ons: Vec::new(),
            declared: 0,
        })
    }

    pub fn without(&self, record: &Name, id: &OpaqueId) -> Self {
        let mut tables = self.tables.clone();
        if let Some(Value::Map(rows)) = tables.get_mut(record) {
            rows.remove(&id_value(record, id));
        }
        Self { tables }
    }

    pub fn record(&self, record: &Name, id: &OpaqueId) -> Option<BTreeMap<Name, Value>> {
        let Value::Map(rows) = self.tables.get(record)? else {
            return None;
        };
        let Value::Record(fields) = rows.get(&id_value(record, id))? else {
            return None;
        };
        Some(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        )
    }

    pub fn ids_of(&self, record: &Name) -> impl Iterator<Item = &OpaqueId> {
        let table = self.tables.get(record).into_iter();
        let rows = table.flat_map(|table| if let Value::Map(rows) = table { Some(rows) } else { None });
        rows.flat_map(SortedMap::keys)
            .filter_map(|key| if let Value::Id { id, .. } = key { Some(id) } else { None })
    }

    /// Each id of [`Self::ids_of`] that `keep` takes, with what [`Self::record`] gives for it, read in one walk of the
    /// rows, since looking each id up again compares it with every row before it. Only a kept record's fields are copied.
    pub fn records_of<'a>(
        &'a self,
        record: &'a Name,
        mut keep: impl FnMut(&OpaqueId) -> bool + 'a,
    ) -> impl Iterator<Item = (&'a OpaqueId, BTreeMap<Name, Value>)> + 'a {
        let rows = if let Some(Value::Map(rows)) = self.tables.get(record) {
            Some(rows)
        } else {
            None
        };
        rows.into_iter()
            .flat_map(SortedMap::iter)
            .filter_map(move |(key, row)| {
                let Value::Id { record: held, id } = key else {
                    return None;
                };
                if !keep(id) {
                    return None;
                }
                // A row keyed by another type's id is what `record` would look up by this one.
                let row = if held == record {
                    row
                } else {
                    rows?.get(&id_value(record, id))?
                };
                let Value::Record(fields) = row else {
                    return None;
                };
                Some((
                    id,
                    fields
                        .iter()
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect(),
                ))
            })
    }
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub set: Name,
    pub action: Name,
    pub record: OpaqueId,
    pub input: CheckedInput,
    pub now: Time,
    pub principal: Principal,
    pub cause: Cause,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    next: ActorRecords,
    written: Vec<(Name, Value)>,
    follow_ons: Vec<Planned<Value>>,
    declared: usize,
}

/*@ } @*/

/*@ verus! { @*/

impl Moved {
    /*@
    /// What this move left for after its commit, which only [`step`] can say.
    pub closed spec fn planned(&self) -> Seq<Planned<Value>> {
        self.follow_ons@
    }

    /// What it left of what its action declares.
    pub closed spec fn declared_plans(&self) -> Seq<Planned<Value>> {
        self.follow_ons@.take(self.declared as int)
    }

    /// What the step left of each timer on a status of its type, after what its action declares.
    pub closed spec fn status_plans(&self) -> Seq<Planned<Value>> {
        self.follow_ons@.skip(self.declared as int)
    }

    /// The actor's records as this move leaves them.
    pub closed spec fn next_tables(&self) -> Tables<Value> {
        self.next.tables
    }

    /// Each record this move wrote.
    pub closed spec fn wrote(&self) -> Seq<(Name, Value)> {
        self.written@
    }
    @*/

    pub fn next_records(&self) -> &ActorRecords {
        &self.next
    }

    pub fn written(&self) -> &[(Name, Value)] {
        self.written.as_slice()
    }

    pub fn follow_ons(&self) -> &[Planned<Value>] /*@ named them @*/
    /*@ ensures them@ == self.planned(), @*/ {
        self.follow_ons.as_slice()
    }

    pub fn into_follow_ons(self) -> Vec<Planned<Value>> /*@ named them @*/
    /*@ ensures them@ == self.planned(), @*/ {
        self.follow_ons
    }
}

/*@ } @*/

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedMove {
    pub action: Name,
    pub cause: Cause,
    pub refusal: Refusal,
}

/*@ } @*/

impl RefusedMove {
    pub fn is_kernel_move(&self) -> bool {
        self.cause != Cause::Request
    }
}

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Applied(Moved),
    Refused(RefusedMove),
}

/*@ } @*/

/*@ verus! { @*/

fn refused(one: &Move, refusal: Refusal) -> StepOutcome /*@ named outcome @*/
/*@ ensures outcome is Refused, @*/
{
    StepOutcome::Refused(RefusedMove {
        action: one.action.clone(),
        cause: one.cause,
        refusal,
    })
}

/*@
/// What a move that happened left, as its action declares: every follow-on, in order and no other, the one right after
/// a condition exactly where `kept` says that condition held on the move (a `WhenLeft`'s status left, a `WhenHolds`'s
/// variant held), and nothing of a condition itself, so no timer of a move is lost on its way to the commit
/// (S-COMMIT-01, S-WORK-01, S-WORK-08). With no condition among them, that is one of each. What the step leaves of a
/// timer on a status follows these, as `status_timers_left` says.
pub open spec fn leaves_what_it_declares(action: Action, kept: Seq<bool>, planned: Seq<Planned<Value>>) -> bool {
    &&& plans_in_order(action.follow_ons@, kept, planned)
    &&& no_condition_in(action.follow_ons@) ==> {
        &&& planned.len() == action.follow_ons@.len()
        &&& forall|at: int| 0 <= at < planned.len() ==> plans(action.follow_ons@[at], #[trigger] planned[at])
    }
}
@*/

fn now_is_off_the_calendar<S: ValueSide>(side: &mut S) -> bool {
    match side.now() {
        Ok(now) => matches!(
            side.calendar(CalendarPart::Year, &now),
            Err(StepError::TimeOffTheCalendar)
        ),
        Err(_) => false,
    }
}

/*@
/// A move that happened is a declared action's, it left what that action declares and then what the step works out of
/// each timer on a status of its type, and every rule check held on the records it left (S-VERIFY-06, S-WORK-01).
pub open spec fn applied_as_declared(table: TransitionTable, one: Move, moved: Moved, levels: nat) -> bool {
    exists|action: Action, before: Tables<Value>, id: Value, answers: spec_fn(Asked<Value>) -> Option<Value>| {
        &&& table.the_app().declares(one.set, one.action, action)
        &&& copies_are_the_term::<OpaqueId>() ==> id == (Value::Id { record: action.record, id: one.record })
        &&& leaves_what_it_declares(action, #[trigger] kept_by::<OnValues>(answers, table.the_app(), action, before, id, levels, moved.next_tables(), action.follow_ons@.len()), moved.declared_plans())
        &&& status_timers_left::<OnValues>(answers, table.the_app(), action, before, id, levels, moved.next_tables(), moved.status_plans())
        &&& moved.planned() == moved.declared_plans() + moved.status_plans()
        &&& #[trigger] all_passed::<OnValues>(answers, table.the_checks(), table.the_app(), action, before, moved.next_tables(), moved.wrote(), levels)
    }
}
@*/

fn checked_transition<S: ValueSide>(
    side: &mut S,
    table: &TransitionTable,
    action: &Action,
    before: &Tables<S::Term>,
    id: &S::Term,
    depth: &Below,
) -> Step<Result<Transition<S::Term>, Refusal>> /*@ named done @*/
/*@
    requires
        names_are_ordered(),
        side_terms_behave::<S>(),
    ensures
        done matches Ok(Ok(moved)) ==> {
            &&& no_condition_in(action.follow_ons@) ==> {
                &&& moved.follow_ons@.len() == action.follow_ons@.len()
                &&& forall|at: int| 0 <= at < action.follow_ons@.len()
                    ==> plans(action.follow_ons@[at], #[trigger] moved.follow_ons@[at])
            }
            // Under the move's answers, it planned what its action declares, each place kept as `kept_by` reads the
            // move, and every generated check passed.
            &&& exists|answers: spec_fn(Asked<S::Term>) -> Option<S::Term>| {
                &&& plans_in_order(action.follow_ons@, kept_by::<S>(answers, table.app, *action, *before, *id, depth.levels(), moved.next, action.follow_ons@.len()), moved.follow_ons@)
                &&& status_timers_left::<S>(answers, table.app, *action, *before, *id, depth.levels(), moved.next, moved.status_timers@)
                &&& #[trigger] all_passed::<S>(answers, table.checks@, table.app, *action, *before, moved.next, moved.written@, depth.levels())
            }
            &&& exists|answers: spec_fn(Asked<S::Term>) -> Option<S::Term>| decides_as::<S>(
                answers, table.app, *action, *before, *id, depth.levels(), Decided::Applied(moved),
            )
        },
@*/
{
    /*@ let ghost answers = side.answers(); @*/
    let moved = match transition(side, table.app(), action, before, id, depth)? {
        Decided::Applied(moved) => moved,
        Decided::Refused(refusal) => return Ok(Err(refusal)),
    };
    for check in /*@ it: @*/ table.checks.iter()
    /*@
        invariant
            names_are_ordered(),
            side_terms_behave::<S>(),
            (*side).answers() == answers,
            forall|at: int| 0 <= at < it.index@ ==> passed::<S>(
                answers, #[trigger] table.checks@[at], table.app, *action, *before, moved.next, moved.written@, depth.levels(),
            ),
    @*/
    {
        if let Some(refusal) = check.run_within(side, table.app(), action, before, &moved, depth) {
            return Ok(Err(refusal));
        }
        /*@ proof { assert(table.checks@[it.index@ as int] == *check); } @*/
    }
    /*@
    proof {
        assert(all_passed::<S>(answers, table.checks@, table.app, *action, *before, moved.next, moved.written@, depth.levels()));
        assert(plans_in_order(action.follow_ons@, kept_by::<S>(answers, table.app, *action, *before, *id, depth.levels(), moved.next, action.follow_ons@.len()), moved.follow_ons@));
        assert(status_timers_left::<S>(answers, table.app, *action, *before, *id, depth.levels(), moved.next, moved.status_timers@));
        assert(decides_as::<S>(answers, table.app, *action, *before, *id, depth.levels(), Decided::Applied(moved)));
    }
    @*/
    Ok(Ok(moved))
}

fn step_within(
    table: &TransitionTable,
    actor: &ActorRecords,
    one: &Move,
    sender: Option<&Value>,
    depth: &Below,
) -> StepOutcome /*@ named outcome @*/
/*@
    requires
        names_are_ordered(),
        side_terms_behave::<OnValues<'_>>(),
    ensures
        outcome matches StepOutcome::Applied(moved) ==> applied_as_declared(*table, *one, moved, depth.levels()),
@*/
{
    let app = table.app();
    let Some(action) = app.action(&one.set, &one.action) else {
        return refused(one, Refusal::UndeclaredAction);
    };
    let before = actor.tables_for_group(app, &action.record);
    let mut side = OnValues::new(MoveFacts {
        input: &one.input,
        now: &one.now,
        principal: &one.principal,
        cause: one.cause,
        sender,
    });
    let id = id_value(&action.record, &one.record);
    let moved = match checked_transition(&mut side, table, action, &before, &id, depth) {
        Ok(Ok(moved)) => moved,
        Ok(Err(refusal)) => return refused(one, refusal),
        Err(StepError::EffectCannotApply { .. }) if now_is_off_the_calendar(&mut side) => {
            return refused(one, Refusal::CouldNotRun(StepError::TimeOffTheCalendar));
        }
        Err(StepError::EffectCannotApply { effect }) => return refused(one, Refusal::EffectCannotApply { effect }),
        Err(why) => return refused(one, Refusal::CouldNotRun(why)),
    };
    let mut follow_ons = moved.follow_ons;
    let declared = follow_ons.len();
    let mut status_timers = moved.status_timers;
    /*@ let ghost (declared_plans, status_plans) = (follow_ons@, status_timers@); @*/
    follow_ons.append(&mut status_timers);
    let left = Moved {
        next: ActorRecords { tables: moved.next },
        written: moved.written,
        follow_ons,
        declared,
    };
    /*@
    proof {
        assert(left.declared_plans() =~= declared_plans);
        assert(left.status_plans() =~= status_plans);
        assert(left.planned() =~= left.declared_plans() + left.status_plans());
        let answers = choose|answers: spec_fn(Asked<Value>) -> Option<Value>| {
            &&& plans_in_order(action.follow_ons@, kept_by::<OnValues>(answers, table.app, *action, before, id, depth.levels(), left.next_tables(), action.follow_ons@.len()), declared_plans)
            &&& status_timers_left::<OnValues>(answers, table.app, *action, before, id, depth.levels(), left.next_tables(), status_plans)
            &&& #[trigger] all_passed::<OnValues>(answers, table.checks@, table.app, *action, before, left.next_tables(), left.wrote(), depth.levels())
        };
        assert(all_passed::<OnValues>(answers, table.the_checks(), table.the_app(), *action, before, left.next_tables(), left.wrote(), depth.levels()));
        assert(status_timers_left::<OnValues>(answers, table.the_app(), *action, before, id, depth.levels(), left.next_tables(), left.status_plans()));
        assert(leaves_what_it_declares(*action, kept_by::<OnValues>(answers, table.the_app(), *action, before, id, depth.levels(), left.next_tables(), action.follow_ons@.len()), left.declared_plans()));
        assert(table.the_app().declares(one.set, one.action, *action));
        assert(applied_as_declared(*table, *one, left, depth.levels()));
    }
    @*/
    StepOutcome::Applied(left)
}

/*@ } @*/

pub fn step(table: &TransitionTable, actor: &ActorRecords, one: &Move) -> StepOutcome {
    step_named(table, actor, one, None)
}

pub fn step_on_message(table: &TransitionTable, actor: &ActorRecords, one: &Move, sender: &Value) -> StepOutcome {
    step_named(table, actor, one, Some(sender))
}

/// A record of a child type is named by its parent's id and its own part (S-COMMIT-04), as the kernel reads its group's
/// actor from it (S-IR-04), so a make on an id that names fewer parents than its type declares is refused and no such
/// record is made: a child's parent is always in its actor, and any other move on such an id is not found, as on any
/// absent id.
fn step_named(table: &TransitionTable, actor: &ActorRecords, one: &Move, sender: Option<&Value>) -> StepOutcome {
    let app = table.app();
    let makes = app
        .action(&one.set, &one.action)
        .is_some_and(|action| !matches!(action.sources, Sources::Statuses(_)));
    let declared = app.record(&one.set).and_then(|declared| declared.parent.as_ref());
    let (mut parent, mut id) = (declared.filter(|_| makes), one.record.clone());
    while let Some(above) = parent {
        let Some(up) = id.parent_of_child() else {
            return refused(one, Refusal::CouldNotRun(StepError::NotAChildId));
        };
        (parent, id) = (app.record(above).and_then(|declared| declared.parent.as_ref()), up);
    }
    step_within(table, actor, one, sender, &DepthLeft::whole(RECURSION))
}

pub fn rule_reads_true(
    table: &TransitionTable,
    expr: &Expr,
    tables: &Tables<Value>,
    this: Option<(&Value, &Value)>,
    now: &Time,
    principal: &Principal,
) -> bool {
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    let no_keys = InputSchema { keys: Vec::new() };
    let Ok(input) = no_keys.check_request(&[], &server) else {
        return false;
    };
    let mut side = OnValues::new(MoveFacts {
        input: &input,
        now,
        principal,
        cause: Cause::Request,
        sender: None,
    });
    let frame = Frame::over(table.app(), tables);
    let frame = match this {
        Some((this, id)) => frame.reading_this(this, id),
        None => frame,
    };
    let Ok(value) = evaluate(&mut side, expr, &frame, DepthLeft::of(RECURSION)) else {
        return false;
    };
    side.may_go_on(&value).unwrap_or(false)
}

pub fn step_rule_reads_true(
    table: &TransitionTable,
    expr: &Expr,
    (before, after): (&Tables<Value>, &Tables<Value>),
    now: &Time,
    principal: &Principal,
) -> bool {
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None,
    };
    let no_keys = InputSchema { keys: Vec::new() };
    let Ok(input) = no_keys.check_request(&[], &server) else {
        return false;
    };
    let mut side = OnValues::new(MoveFacts {
        input: &input,
        now,
        principal,
        cause: Cause::Request,
        sender: None,
    });
    let frame = Frame::over(table.app(), before).reading_next(after);
    let Ok(value) = evaluate(&mut side, expr, &frame, DepthLeft::of(RECURSION)) else {
        return false;
    };
    side.may_go_on(&value).unwrap_or(false)
}
