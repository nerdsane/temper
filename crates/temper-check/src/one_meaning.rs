//! One meaning (S-VERIFY-05): the step over solver terms, its result evaluated on a move's concrete values by
//! this crate's one small evaluator, against the step over values; and the explorer's replay of a list of moves.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::values::{Name, Value};
use temper_step::explore::{AppFacts, ExploreStep, Instance, PendingRow, Renaming, RuleAt, Taken};
use temper_step::interpret::{Decided, Planned, Tables};
use temper_step::terms::TermId;
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

use crate::evaluator::{Evaluator, NotRead};
use crate::explorer::replay::replay;
use crate::explorer::report::Defect;
use crate::obligation::{OverTerms, move_over_terms};

/// Where the two readings of one move part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disagreement {
    /// The step over solver terms came to no answer on this move, which never counts as agreeing.
    NoAnswer,
    /// One reading applied the move and the other refused it.
    Decision { applied_over_values: bool },
    /// Both applied it, and this record type's next records differ.
    NextRecords { record: Name },
    /// Both applied it, and what it leaves for after its commit differs.
    FollowOns,
}

/// What the formula comes to on one move: refused, or these next tables and follow-ons.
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

/// What the formula's variables hold on this move: the records before it, its id and what the kernel handed it.
pub fn values_of_the_move(
    over_terms: &OverTerms,
    tables: &Tables<Value>,
    one: &Move,
    id: Value,
) -> BTreeMap<TermId, Value> {
    let mut assigned = BTreeMap::new();
    for (record, var) in &over_terms.tables {
        if let Some(table) = tables.get(record) {
            assigned.insert(*var, table.clone());
        }
    }
    assigned.insert(over_terms.id, id);
    for (var, fact) in over_terms.side.facts() {
        if let Some(value) = fact.on(one) {
            assigned.insert(*var, value);
        }
    }
    assigned
}

/// Reads the formula on a move's values: its conditions in order, then what it leaves.
fn read_on_values(over_terms: &OverTerms, tables: &Tables<Value>, one: &Move, id: Value) -> Result<Read, NotRead> {
    let side = &over_terms.side;
    let assigned = values_of_the_move(over_terms, tables, one, id);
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
    for planned in &moved.follow_ons {
        follow_ons.push(read_follow_on(&mut reader, planned)?);
    }
    Ok(Some((next, follow_ons)))
}

/// Does the step over solver terms, evaluated on this move's concrete values, come to what the step over
/// values did from these records?
pub fn compare_move(
    table: &TransitionTable,
    before: &ActorRecords,
    one: &Move,
    over_values: &StepOutcome,
) -> Result<(), Disagreement> {
    let app = table.app();
    let read = match app.action(&one.action) {
        // No action, no step to run: both readings refuse it.
        None => None,
        Some(action) => {
            let tables = before.tables_for_group(app, &action.record);
            let over_terms = move_over_terms(table, action, tables.keys()).map_err(|_| Disagreement::NoAnswer)?;
            let id = Value::Id {
                record: action.record.clone(),
                id: one.record.clone(),
            };
            match read_on_values(&over_terms, &tables, one, id) {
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
            let action = app.action(&one.action).ok_or(Disagreement::NoAnswer)?;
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

/// What one move came to through the explorer's replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replayed {
    /// It happened, and left the record it names with these fields, its stamps among them.
    Applied { next: BTreeMap<Name, Value> },
    /// The step refused it, and nothing changed.
    Refused,
}

/// One real app as the explorer's replay drives it, each move through the one step, offering these moves in every state:
/// a replay reads what the step makes of a move it is given, so no search chooses any.
struct ListedMoves<'a> {
    table: &'a TransitionTable,
    listed: &'a [Move],
}

impl ExploreStep for ListedMoves<'_> {
    type State = ActorRecords;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        AppFacts {
            record_types: Vec::new(),
            messages: Vec::new(),
            actions: Vec::new(),
            action_inputs: Vec::new(),
            branches: Vec::new(),
            inputs: Vec::new(),
            rules: Vec::new(),
        }
    }

    fn start(&self, _: &Instance<i64>) -> Vec<ActorRecords> {
        vec![ActorRecords::new()]
    }

    fn app_moves(&self, _: &Instance<i64>, _: &ActorRecords, moves: &mut Vec<Move>) {
        moves.extend(self.listed.iter().cloned());
    }

    fn pending(&self, _: &ActorRecords, _: &mut Vec<PendingRow<Move>>) {}

    fn step(&self, state: &ActorRecords, one: &Move, _: &mut Taken) -> Option<ActorRecords> {
        match step(self.table, state, one) {
            StepOutcome::Applied(moved) => Some(moved.next_records().clone()),
            StepOutcome::Refused(_) => None,
        }
    }

    fn action_of(&self, _: &Move) -> usize {
        0
    }

    fn rule_at(&self, _: usize, _: &ActorRecords) -> RuleAt {
        RuleAt::Holds
    }

    fn encode(&self, _: &ActorRecords, _: &Renaming, _: &mut Vec<u8>) {}

    fn decode(&self, _: &[u8]) -> Option<ActorRecords> {
        None
    }

    fn rename_move(&self, one: &Move, _: &Renaming) -> Move {
        one.clone()
    }
}

/// Runs these moves in order from an actor with no records, through the explorer's replay.
pub fn replay_moves(table: &TransitionTable, moves: &[Move]) -> Result<Vec<Replayed>, Defect> {
    let app = ListedMoves { table, listed: moves };
    let instance = Instance {
        records: Vec::new(),
        inputs: Vec::new(),
    };
    let mut state = ActorRecords::new();
    let mut replayed = Vec::new();
    for one in moves {
        match replay(&app, &instance, &state, core::slice::from_ref(one)) {
            Ok(mut states) => {
                let next = states.pop().ok_or(Defect::StateNotStored)?;
                let fields = table
                    .app()
                    .action(&one.action)
                    .and_then(|action| next.record(&action.record, &one.record));
                let fields = fields.ok_or(Defect::StateNotStored)?;
                replayed.push(Replayed::Applied { next: fields.clone() });
                state = next;
            }
            Err(Defect::DoesNotReplay { .. }) => replayed.push(Replayed::Refused),
            Err(other) => return Err(other),
        }
    }
    Ok(replayed)
}
