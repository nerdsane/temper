//! A record with many fields, of which two move, for what a state costs to store (B-04). Kept as a map
//! of strings, as v1's joint walk kept its states, one of these goes past v1's own 12.7 KB per state.

use super::{Known, Reader, Twin, sequence};
use temper_step::explore::{AppFacts, ExploreStep, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken};

/// The fields of one record, the two that move among them.
pub const FIELDS: usize = 64;
const LAST_VALUE: u64 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Row {
    pub fields: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    BumpFirst(usize),
    BumpSecond(usize),
    ResetFirst(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wide;

impl ExploreStep for Wide {
    type State = Vec<Row>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        AppFacts {
            record_types: names(&["Row"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["bump_first", "bump_second", "reset_first"]),
            branches: names(&["bump_first", "bump_second", "reset_first", "at_the_end"]),
            inputs: Vec::new(),
            rules: vec![
                RuleFacts {
                    name: "no_field_passes_another_by_more_than_the_range".to_string(),
                    kind: RuleKind::Safety,
                    mentions: vec![0],
                    compares: vec![0],
                    at_least: 0,
                },
                RuleFacts {
                    name: "first_field_stays_put".to_string(),
                    kind: RuleKind::Safety,
                    mentions: vec![0],
                    compares: vec![],
                    at_least: 0,
                },
            ],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Row>> {
        let row = Row {
            fields: vec![0; FIELDS],
        };
        vec![vec![row; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Row>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::BumpFirst(slot), Move::BumpSecond(slot), Move::ResetFirst(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, _: &Vec<Row>, _: &mut Vec<PendingRow<Move>>) {}

    fn step(&self, state: &Vec<Row>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Row>> {
        let mut next = state.clone();
        let (slot, field, bump) = match *one_move {
            Move::BumpFirst(slot) => (slot, 0, true),
            Move::BumpSecond(slot) => (slot, 1, true),
            Move::ResetFirst(slot) => (slot, 0, false),
        };
        let value = next.get_mut(slot)?.fields.get_mut(field)?;
        if bump {
            if *value >= LAST_VALUE {
                taken.mark(3);
                return None;
            }
            taken.mark(field);
            *value += 1;
        } else {
            if *value == 0 {
                taken.mark(3);
                return None;
            }
            taken.mark(2);
            *value = 0;
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::BumpFirst(_) => 0,
            Move::BumpSecond(_) => 1,
            Move::ResetFirst(_) => 2,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Row>) -> RuleAt {
        let within = |row: &Row| row.fields.iter().all(|value| *value <= LAST_VALUE);
        let at_rest = |row: &Row| row.fields.first().is_some_and(|value| *value == 0);
        let holds = if rule == 0 {
            state.iter().all(within)
        } else {
            state.iter().all(at_rest)
        };
        if holds { RuleAt::Holds } else { RuleAt::Broken }
    }

    fn encode(&self, state: &Vec<Row>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(row) = state.get(renaming.from(slot)) {
                for field in &row.fields {
                    bytes.extend(field.to_le_bytes());
                }
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Row>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            let mut fields = Vec::with_capacity(FIELDS);
            for _ in 0..FIELDS {
                let mut field = [0; 8];
                for place in &mut field {
                    *place = reader.byte()?;
                }
                fields.push(u64::from_le_bytes(field));
            }
            state.push(Row { fields });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::BumpFirst(slot) => Move::BumpFirst(renaming.to(slot)),
            Move::BumpSecond(slot) => Move::BumpSecond(renaming.to(slot)),
            Move::ResetFirst(slot) => Move::ResetFirst(renaming.to(slot)),
        }
    }
}

impl Twin for Wide {
    const MODULE: &'static str = "wide";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Row>) -> Vec<String> {
        let column = |name: &str, field: usize| {
            let values = state
                .iter()
                .map(|row| row.fields.get(field).copied().unwrap_or(0).to_string());
            format!("{name}={}", sequence(values))
        };
        vec![column("first", 0), column("second", 1)]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("no_field_passes_another_by_more_than_the_range", Known::Holds),
            ("first_field_stays_put", Known::FalseAt(1)),
        ]
    }
}
