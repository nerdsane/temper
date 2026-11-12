use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::kinds::action::Action;
use temper_ir::values::{Name, Value};
use temper_step::interpret::{Decided, Planned, Tables, planned_on_a_condition};
use temper_step::terms::TermId;
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

use crate::evaluator::{Evaluator, NotRead};
use crate::explorer::report::Defect;
use crate::obligation::on_terms::{OverTerms, move_over_terms};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disagreement {
    NoAnswer,
    Decision { applied_over_values: bool },
    NextRecords { record: Name },
    FollowOns,
}

type Read = Option<(Tables<Value>, Vec<Planned<Value>>)>;

fn read_all(reader: &mut Evaluator<'_>, input: &BTreeMap<Name, TermId>) -> Result<BTreeMap<Name, Value>, NotRead> {
    let mut read = BTreeMap::new();
    for (key, term) in input {
        read.insert(key.clone(), reader.read(*term)?);
    }
    Ok(read)
}

fn read_optional(reader: &mut Evaluator<'_>, term: Option<&TermId>) -> Result<Option<Value>, NotRead> {
    term.map(|term| reader.read(*term)).transpose()
}

fn read_follow_on(reader: &mut Evaluator<'_>, planned: &Planned<TermId>) -> Result<Planned<Value>, NotRead> {
    Ok(match planned {
        Planned::Intent { action, on, input } => {
            let on = match on {
                Some((record, id)) => Some((record.clone(), reader.read(*id)?)),
                None => None,
            };
            Planned::Intent {
                action: action.clone(),
                on,
                input: read_all(reader, input)?,
            }
        }
        Planned::Message {
            action,
            to,
            input,
            paths,
        } => Planned::Message {
            action: action.clone(),
            to: reader.read(*to)?,
            input: read_all(reader, input)?,
            paths: paths.clone(),
        },
        Planned::ToOtherApp {
            alias,
            action,
            foreign_id,
            input,
            paths,
        } => Planned::ToOtherApp {
            alias: alias.clone(),
            action: action.clone(),
            foreign_id: read_optional(reader, foreign_id.as_ref())?,
            input: read_all(reader, input)?,
            paths: paths.clone(),
        },
        Planned::ArmTimer { timer, at, input } => Planned::ArmTimer {
            timer: timer.clone(),
            at: reader.read(*at)?,
            input: read_all(reader, input)?,
        },
        Planned::CancelTimer { timer } => Planned::CancelTimer { timer: timer.clone() },
        Planned::OutsideCall {
            destination,
            request,
            paths,
        } => Planned::OutsideCall {
            destination: destination.clone(),
            request: reader.read(*request)?,
            paths: paths.clone(),
        },
        Planned::ModuleCall { module, input, paths } => Planned::ModuleCall {
            module: module.clone(),
            input: reader.read(*input)?,
            paths: paths.clone(),
        },
        Planned::GiveUp { to, slot } => Planned::GiveUp {
            to: reader.read(*to)?,
            slot: slot.clone(),
        },
        Planned::Make {
            action,
            to,
            input,
            paths,
            if_missing,
        } => Planned::Make {
            action: action.clone(),
            to: reader.read(*to)?,
            input: read_all(reader, input)?,
            paths: paths.clone(),
            if_missing: *if_missing,
        },
        Planned::MakeMinted {
            record,
            action,
            input,
            paths,
            if_missing,
        } => Planned::MakeMinted {
            record: record.clone(),
            action: action.clone(),
            input: read_all(reader, input)?,
            paths: paths.clone(),
            if_missing: *if_missing,
        },
        Planned::Grant {
            gives,
            holder,
            what,
            scope,
            expiry,
            budget,
            paths,
        } => Planned::Grant {
            gives: *gives,
            holder: reader.read(*holder)?,
            what: what.clone(),
            scope: read_optional(reader, scope.as_ref())?,
            expiry: read_optional(reader, expiry.as_ref())?,
            budget: read_optional(reader, budget.as_ref())?,
            paths: paths.clone(),
        },
    })
}

pub fn values_of_the_move(
    over_terms: &OverTerms,
    tables: &Tables<Value>,
    one: &Move,
    id: Value,
) -> BTreeMap<TermId, Value> {
    values_handed(over_terms, tables, one, id, None)
}

pub fn values_of_the_message_move(
    over_terms: &OverTerms,
    tables: &Tables<Value>,
    (one, sender): (&Move, &Value),
    id: Value,
) -> BTreeMap<TermId, Value> {
    values_handed(over_terms, tables, one, id, Some(sender))
}

fn values_handed(
    over_terms: &OverTerms,
    tables: &Tables<Value>,
    one: &Move,
    id: Value,
    sender: Option<&Value>,
) -> BTreeMap<TermId, Value> {
    let mut assigned = BTreeMap::new();
    for (record, var) in &over_terms.tables {
        if let Some(table) = tables.get(record) {
            assigned.insert(*var, table.clone());
        }
    }
    assigned.insert(over_terms.id, id);
    for (var, fact) in over_terms.side.facts() {
        if let Some(value) = fact.on(one, sender) {
            assigned.insert(*var, value);
        }
    }
    assigned
}

fn read_on_values(
    over_terms: &OverTerms,
    action: &Action,
    tables: &Tables<Value>,
    (one, sender): (&Move, Option<&Value>),
    id: Value,
) -> Result<Read, NotRead> {
    let side = &over_terms.side;
    if side.went_past_a_limit() {
        return Err(NotRead::NoAnswer);
    }
    let assigned = values_handed(over_terms, tables, one, id, sender);
    let mut reader = Evaluator::new(side.terms(), side.definitions(), assigned);
    for condition in side.conditions() {
        if !reader.holds(*condition)? {
            return Ok(None);
        }
    }
    let Ok(Decided::Applied(moved)) = &over_terms.decided else {
        return Err(NotRead::Stopped);
    };
    let mut next = BTreeMap::new();
    for (record, table) in &moved.next {
        next.insert(record.clone(), reader.read(*table)?);
    }
    let mut follow_ons = Vec::new();
    let on_a_condition = planned_on_a_condition(action);
    if on_a_condition.len() != moved.follow_ons.len() {
        return Err(NotRead::NoAnswer);
    }
    let mut conditions = side.follow_on_conditions().iter();
    for (planned, conditioned) in moved.follow_ons.iter().zip(on_a_condition) {
        let kept = if conditioned {
            let condition = conditions.next().ok_or(NotRead::NoAnswer)?;
            reader.holds(*condition)?
        } else {
            true
        };
        if kept {
            follow_ons.push(read_follow_on(&mut reader, planned)?);
        }
    }
    for planned in &moved.status_timers {
        let condition = conditions.next().ok_or(NotRead::NoAnswer)?;
        if reader.holds(*condition)? {
            follow_ons.push(read_follow_on(&mut reader, planned)?);
        }
    }
    if conditions.next().is_some() {
        return Err(NotRead::NoAnswer);
    }
    Ok(Some((next, follow_ons)))
}

pub fn compare_move(
    table: &TransitionTable,
    before: &ActorRecords,
    one: &Move,
    over_values: &StepOutcome,
) -> Result<(), Disagreement> {
    compare_handed(table, before, (one, None), over_values)
}

pub fn compare_message_move(
    table: &TransitionTable,
    before: &ActorRecords,
    (one, sender): (&Move, &Value),
    over_values: &StepOutcome,
) -> Result<(), Disagreement> {
    compare_handed(table, before, (one, Some(sender)), over_values)
}

fn compare_handed(
    table: &TransitionTable,
    before: &ActorRecords,
    (one, sender): (&Move, Option<&Value>),
    over_values: &StepOutcome,
) -> Result<(), Disagreement> {
    let app = table.app();
    let read = match app.action(&one.set, &one.action) {
        None => None,
        Some(action) => {
            let tables = before.tables_for_group(app, &action.record);
            let over_terms = move_over_terms(table, action, tables.keys()).map_err(|_| Disagreement::NoAnswer)?;
            let id = Value::Id {
                record: action.record.clone(),
                id: one.record.clone(),
            };
            match read_on_values(&over_terms, action, &tables, (one, sender), id) {
                Ok(read) => read,
                Err(NotRead::Stopped) => None,
                Err(NotRead::NoAnswer) => return Err(Disagreement::NoAnswer),
            }
        }
    };
    match (read, over_values) {
        (None, StepOutcome::Refused(_)) => Ok(()),
        (None, StepOutcome::Applied(_)) => Err(Disagreement::Decision {
            applied_over_values: true,
        }),
        (Some(_), StepOutcome::Refused(_)) => Err(Disagreement::Decision {
            applied_over_values: false,
        }),
        (Some((next, follow_ons)), StepOutcome::Applied(moved)) => {
            let action = app.action(&one.set, &one.action).ok_or(Disagreement::NoAnswer)?;
            let over_values = moved.next_records().tables_for_group(app, &action.record);
            for (record, table) in &next {
                if over_values.get(record) != Some(table) {
                    return Err(Disagreement::NextRecords { record: record.clone() });
                }
            }
            for record in over_values.keys() {
                if !next.contains_key(record) {
                    return Err(Disagreement::NextRecords { record: record.clone() });
                }
            }
            if follow_ons != moved.follow_ons() {
                return Err(Disagreement::FollowOns);
            }
            Ok(())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replayed {
    Applied { next: BTreeMap<Name, Value> },
    Refused,
}

pub fn replay_moves(table: &TransitionTable, moves: &[Move]) -> Result<Vec<Replayed>, Defect> {
    let mut state = ActorRecords::new();
    let mut replayed = Vec::new();
    for one in moves {
        match step(table, &state, one) {
            StepOutcome::Applied(moved) => {
                let fields = table
                    .app()
                    .action(&one.set, &one.action)
                    .and_then(|action| moved.next_records().record(&action.record, &one.record));
                let fields = fields.ok_or(Defect::DoesNotReplay {
                    move_number: u64::try_from(replayed.len()).unwrap_or(u64::MAX),
                })?;
                replayed.push(Replayed::Applied { next: fields.clone() });
                state = moved.next_records().clone();
            }
            StepOutcome::Refused(_) => replayed.push(Replayed::Refused),
        }
    }
    Ok(replayed)
}
