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
use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::CalendarPart;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::schema::CheckedInput;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::calendar::part_of;
use crate::interpret::{Decided, Planned, Refusal, Tables, transition};
use crate::on_values::{MoveFacts, OnValues};
use crate::rule_checks::{GeneratedCheck, generate_checks};
use crate::value_side::{Step, StepError, ValueSide};

/// One app's transition table with the rule checks generated from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransitionTable {
    app: App,
    checks: Vec<GeneratedCheck>,
}

impl TransitionTable {
    pub fn new(app: App) -> Self {
        let checks = generate_checks(&app);
        Self { app, checks }
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn checks(&self) -> &[GeneratedCheck] {
        &self.checks
    }
}

/// One actor's records as the store gave them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorRecords {
    tables: Tables<Value>,
}

fn id_value(record: &Name, id: &OpaqueId) -> Value {
    Value::Id {
        record: record.clone(),
        id: id.clone(),
    }
}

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

    /// These tables with an empty one for each type of this entity group that has no record yet.
    pub fn tables_for_group(&self, app: &App, record: &Name) -> Tables<Value> {
        let mut tables = self.tables.clone();
        for declared in app
            .records
            .iter()
            .filter(|declared| app.same_group(&declared.name, record))
        {
            tables
                .entry(declared.name.clone())
                .or_insert_with(|| Value::Map(BTreeMap::new()));
        }
        tables
    }
}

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

impl Moved {
    pub fn next_records(&self) -> &ActorRecords {
        &self.next
    }

    /// Each record the move wrote, by type and id.
    pub fn written(&self) -> &[(Name, Value)] {
        &self.written
    }

    pub fn follow_ons(&self) -> &[Planned<Value>] {
        &self.follow_ons
    }
}

/// A move that did not happen, with its cause and its typed reason. A refused request answers its caller.
/// A refused kernel move has no caller to answer, so this is what S-WORK-09 journals with its cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedMove {
    pub action: Name,
    pub cause: Cause,
    pub refusal: Refusal,
}

impl RefusedMove {
    /// Did the kernel start this move, so that only the journal can say what became of it?
    pub fn is_kernel_move(&self) -> bool {
        self.cause != Cause::Request
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Applied(Moved),
    Refused(RefusedMove),
}

/// The one step of one action, then every generated rule check on the records it computed, over whatever the
/// step runs over: [`step`] passes values, and the obligation builder solver terms (S-VERIFY-05).
pub fn transition_under_rules<S: ValueSide>(
    side: &mut S,
    table: &TransitionTable,
    action: &Action,
    before: &Tables<S::Term>,
    id: &S::Term,
) -> Step<Decided<S::Term>> {
    let app = table.app();
    let moved = match transition(side, app, action, before, id)? {
        Decided::Applied(moved) => moved,
        Decided::Refused(refusal) => return Ok(Decided::Refused(refusal)),
    };
    for check in table.checks() {
        if let Some(refusal) = check.run(side, app, action, before, &moved) {
            return Ok(Decided::Refused(refusal));
        }
    }
    Ok(Decided::Applied(moved))
}

/// One move: the one step, then every generated rule check on the records it computed. A refused move
/// changes nothing, and what could not be read refuses too, so this has no error to return.
pub fn step(table: &TransitionTable, actor: &ActorRecords, one: &Move) -> StepOutcome {
    let refused = |refusal| {
        StepOutcome::Refused(RefusedMove {
            action: one.action.clone(),
            cause: one.cause,
            refusal,
        })
    };
    let app = table.app();
    let Some(action) = app.action(&one.action) else {
        return refused(Refusal::UndeclaredAction);
    };
    let before = actor.tables_for_group(app, &action.record);
    let mut side = OnValues::new(MoveFacts {
        input: &one.input,
        now: &one.now,
        principal: &one.principal,
        cause: one.cause,
    });
    let id = id_value(&action.record, &one.record);
    let moved = match transition_under_rules(&mut side, table, action, &before, &id) {
        Ok(Decided::Applied(moved)) => moved,
        Ok(Decided::Refused(refusal)) => return refused(refusal),
        // A time the calendar can't say is the move's and no effect's.
        Err(StepError::EffectCannotApply { .. }) if part_of(CalendarPart::Year, &one.now.0).is_err() => {
            return refused(Refusal::CouldNotRun(StepError::TimeOffTheCalendar));
        }
        Err(StepError::EffectCannotApply { effect }) => return refused(Refusal::EffectCannotApply { effect }),
        Err(why) => return refused(Refusal::CouldNotRun(why)),
    };
    StepOutcome::Applied(Moved {
        next: ActorRecords { tables: moved.next },
        written: moved.written,
        follow_ons: moved.follow_ons,
    })
}
