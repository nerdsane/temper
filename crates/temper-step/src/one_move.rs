//! One move over values, which is what the runtime, the simulator and the explorer run: the one step,
//! then the app's generated rule checks on the records it computed (S-VERIFY-06).
//!
//! The types here are the semantics crate's own. [`Moved`], the only form next records leave in, has no
//! public way in, and only [`step`] makes one, so a copy of the step elsewhere has no next records to
//! hand to anything that takes these (C-01). There is no way past the checks either: [`TransitionTable`]
//! generates them as it is made, [`step`] takes no verdict, no cause that skips them and no switch, and
//! the step over values is private to this crate, so no other code runs a move that skips [`step`].

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::{CalendarPart, Expr};
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::kinds::record::Stamp;
use temper_ir::schema::{CheckedInput, InputSchema, ServerValues};
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::interpret::{Decided, Frame, Planned, Refusal, Tables, evaluate, transition};
use crate::on_values::{MoveFacts, OnValues};
use crate::rule_checks::{GeneratedCheck, generate_checks};
use crate::value_side::{StepError, ValueSide};
/*@ use crate::interpret::{names_are_ordered, plans}; @*/
/*@ use crate::rule_checks::{all_passed, passed}; @*/
/*@ use temper_ir::kinds::action::Action; @*/

/*@ data { @*/

/// One app's transition table with the rule checks generated from it.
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

/// One actor's records as the store gave them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorRecords {
    tables: Tables<Value>,
}

/*@ } @*/

/*@ verus! { @*/

fn id_value(record: &Name, id: &OpaqueId) -> Value {
    Value::Id {
        record: record.clone(),
        id: id.clone(),
    }
}

impl ActorRecords {
    /// These tables with an empty one for each type of this entity group that has no record yet.
    pub fn tables_for_group(&self, app: &App, record: &Name) -> Tables<Value>
/*@ requires names_are_ordered(), @*/ {
        let mut tables = self.tables.clone();
        for declared in app.records.iter() {
            if app.same_group(&declared.name, record) && !tables.contains_key(&declared.name) {
                tables.insert(declared.name.clone(), Value::Map(BTreeMap::new()));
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

    /// Adds one stored record, its stamps among its fields.
    pub fn with_stored(mut self, record: &Name, id: &OpaqueId, fields: BTreeMap<Name, Value>) -> Self {
        let table = self
            .tables
            .entry(record.clone())
            .or_insert_with(|| Value::Map(BTreeMap::new()));
        if let Value::Map(rows) = table {
            rows.insert(id_value(record, id), Value::Record(fields));
        }
        self
    }

    /// One record's fields, its stamps among them, if it is there.
    pub fn record(&self, record: &Name, id: &OpaqueId) -> Option<&BTreeMap<Name, Value>> {
        let Value::Map(rows) = self.tables.get(record)? else {
            return None;
        };
        let Value::Record(fields) = rows.get(&id_value(record, id))? else {
            return None;
        };
        Some(fields)
    }

    /// This stored record as this converter maps it (S-EVOLVE-03): each field the converter names from what the
    /// record holds, the rest as they are, and updated at this time. It changes nothing here.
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
        });
        let this = Value::Record(fields.clone());
        let tables = self.tables_for_group(app, record);
        let own = id_value(record, id);
        let frame = Frame::over(app, &tables).reading_this(&this, &own);
        let mut next = fields.clone();
        for (field, value) in &converter.fields {
            next.insert(field.clone(), evaluate(&mut side, value, &frame)?);
        }
        let time = side.now()?;
        side.stamped(&Value::Record(next), Stamp::Updated, &time)
    }

    /// The ids of every stored record of this type.
    pub fn ids_of(&self, record: &Name) -> impl Iterator<Item = &OpaqueId> {
        let table = self.tables.get(record).into_iter();
        let rows = table.flat_map(|table| if let Value::Map(rows) = table { Some(rows) } else { None });
        rows.flat_map(BTreeMap::keys)
            .filter_map(|key| if let Value::Id { id, .. } = key { Some(id) } else { None })
    }
}

/*@ data { @*/

/// One move, whatever caused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub action: Name,
    /// The record it moves, or for an initial action, the one it makes.
    pub record: OpaqueId,
    pub input: CheckedInput,
    /// The commit's time, which the machine keeps from going back (S-COMMIT-01).
    pub now: Time,
    pub principal: Principal,
    pub cause: Cause,
}

/// A move that happened: the actor's next records, which of them it wrote, and what it left for later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    next: ActorRecords,
    written: Vec<(Name, Value)>,
    follow_ons: Vec<Planned<Value>>,
}

/*@ } @*/

/*@ verus! { @*/

impl Moved {
    /*@
    /// What this move left for after its commit, which only [`step`] can say.
    pub closed spec fn planned(&self) -> Seq<Planned<Value>> {
        self.follow_ons@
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

    /// Each record the move wrote, by type and id.
    pub fn written(&self) -> &[(Name, Value)] {
        self.written.as_slice()
    }

    pub fn follow_ons(&self) -> &[Planned<Value>] /*@ named them @*/
    /*@ ensures them@ == self.planned(), @*/ {
        self.follow_ons.as_slice()
    }

    /// The same, for what keeps them: a commit stores what the move left, not a copy of it.
    pub fn into_follow_ons(self) -> Vec<Planned<Value>> /*@ named them @*/
    /*@ ensures them@ == self.planned(), @*/ {
        self.follow_ons
    }
}

/*@ } @*/

/*@ data { @*/

/// A move that did not happen, with its cause and its typed reason. A refused request answers its caller.
/// A refused kernel move has no caller to answer, so this is what S-WORK-09 journals with its cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedMove {
    pub action: Name,
    pub cause: Cause,
    pub refusal: Refusal,
}

/*@ } @*/

impl RefusedMove {
    /// Did the kernel start this move, so that only the journal can say what became of it?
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
/// What a move that happened left, as its action declares: every follow-on, in order and no other, so no
/// timer of a move is lost on its way to the commit (S-COMMIT-01, S-WORK-08).
pub open spec fn leaves_what_it_declares(action: Action, planned: Seq<Planned<Value>>) -> bool {
    &&& planned.len() == action.follow_ons@.len()
    &&& forall|at: int| 0 <= at < planned.len() ==> plans(action.follow_ons@[at], #[trigger] planned[at])
}
@*/

/// Does this move's time have no calendar date?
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
/// A move that happened is a declared action's, it left what that action declares, and every rule check
/// held on the records it left (S-VERIFY-06).
pub open spec fn applied_as_declared(table: TransitionTable, one: Move, moved: Moved) -> bool {
    exists|action: Action, before: Tables<Value>| {
        &&& table.the_app().declares(one.action, action)
        &&& leaves_what_it_declares(action, moved.planned())
        &&& #[trigger] all_passed::<OnValues>(table.the_checks(), table.the_app(), action, before, moved.next_tables(), moved.wrote())
    }
}
@*/

/// One move: the one step, then every generated rule check on the records it computed. A refused move
/// changes nothing, and what could not be read refuses too, so this has no error to return.
pub fn step(table: &TransitionTable, actor: &ActorRecords, one: &Move) -> StepOutcome /*@ named outcome @*/
/*@
    requires
        names_are_ordered(),
    ensures
        outcome matches StepOutcome::Applied(moved) ==> applied_as_declared(*table, *one, moved),
@*/
{
    let app = table.app();
    let Some(action) = app.action(&one.action) else {
        return refused(one, Refusal::UndeclaredAction);
    };
    let before = actor.tables_for_group(app, &action.record);
    let mut side = OnValues::new(MoveFacts {
        input: &one.input,
        now: &one.now,
        principal: &one.principal,
        cause: one.cause,
    });
    let id = id_value(&action.record, &one.record);
    let moved = match transition(&mut side, app, action, &before, &id) {
        Ok(Decided::Applied(moved)) => {
            /*@ proof { assert(leaves_what_it_declares(*action, moved.follow_ons@)); } @*/
            moved
        }
        Ok(Decided::Refused(refusal)) => return refused(one, refusal),
        // A time the calendar can't say is the move's and no effect's.
        Err(StepError::EffectCannotApply { .. }) if now_is_off_the_calendar(&mut side) => {
            return refused(one, Refusal::CouldNotRun(StepError::TimeOffTheCalendar));
        }
        Err(StepError::EffectCannotApply { effect }) => return refused(one, Refusal::EffectCannotApply { effect }),
        Err(why) => return refused(one, Refusal::CouldNotRun(why)),
    };
    for check in /*@ it: @*/ table.checks.iter()
    /*@
        invariant
            names_are_ordered(),
            *app == table.app,
            app.declares(one.action, *action),
            leaves_what_it_declares(*action, moved.follow_ons@),
            forall|at: int| 0 <= at < it.index@ ==> passed::<OnValues>(
                #[trigger] table.checks@[at], table.app, *action, before, moved.next, moved.written@,
            ),
    @*/
    {
        if let Some(refusal) = check.run(&mut side, app, action, &before, &moved) {
            return refused(one, refusal);
        }
        /*@ proof { assert(table.checks@[it.index@ as int] == *check); } @*/
    }
    let left = Moved {
        next: ActorRecords { tables: moved.next },
        written: moved.written,
        follow_ons: moved.follow_ons,
    };
    /*@
    proof {
        assert(all_passed::<OnValues>(table.the_checks(), table.the_app(), *action, before, left.next_tables(), left.wrote()));
        assert(leaves_what_it_declares(*action, left.planned()));
        assert(table.the_app().declares(one.action, *action));
        assert(applied_as_declared(*table, *one, left));
    }
    @*/
    StepOutcome::Applied(left)
}

/*@ } @*/

/// Is this expression of a rule true on these tables, for a search over values? `this` is the record and the id
/// a rule about one record reads. It reads as the rule's own check does, and what can't be read is not true.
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
    });
    let frame = Frame::over(table.app(), tables);
    let frame = match this {
        Some((this, id)) => frame.reading_this(this, id),
        None => frame,
    };
    let Ok(value) = evaluate(&mut side, expr, &frame) else {
        return false;
    };
    side.may_go_on(&value).unwrap_or(false)
}
