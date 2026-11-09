//! What a run owes when a record is quarantined (S-VERIFY-04, S-EVOLVE-15). An asker's request queues two
//! rows on one lane. Quarantine holds the first of them, and the second, for another record of the same
//! actor, is not held itself and waits behind the first. A release is a person's move, which no rule may
//! assume, so a run may stop right there: what either row should bring is not owed. A row that can go is
//! still owed, so the rule that only speaks of a record while it is not quarantined holds.

use super::{KnownLiveness, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    pub asked: bool,
    pub first_row: bool,
    pub second_row: bool,
    pub first_done: bool,
    pub second_done: bool,
    pub quarantined: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Ask(usize),
    Quarantine(usize),
    Release(usize),
    First(usize),
    Second(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Quarantine;

impl ExploreStep for Quarantine {
    type State = Vec<Record>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        let rule = |name: &str| RuleFacts {
            name: name.to_string(),
            kind: RuleKind::Liveness,
            mentions: vec![0],
            compares: vec![],
            at_least: 0,
        };
        AppFacts {
            record_types: names(&["Record"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["ask", "quarantine", "release", "first", "second"]),
            branches: names(&[
                "ask",
                "ask_refused",
                "quarantine",
                "quarantine_refused",
                "release",
                "release_refused",
                "first",
                "second",
            ]),
            inputs: Vec::new(),
            rules: vec![rule("first_lands"), rule("second_lands"), rule("a_free_row_lands")],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Record>> {
        vec![vec![Record::default(); instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Record>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Ask(slot), Move::Quarantine(slot), Move::Release(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Record>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, record) in state.iter().enumerate() {
            let lane = FollowOn::Queued {
                from: slot as u64,
                to: slot as u64,
            };
            if record.first_row {
                rows.push(PendingRow {
                    follow_on: lane,
                    position: 0,
                    held: record.quarantined,
                    journal_only: None,
                    delivers: Move::First(slot),
                });
            }
            if record.second_row {
                rows.push(PendingRow {
                    follow_on: lane,
                    position: 1,
                    held: false,
                    journal_only: None,
                    delivers: Move::Second(slot),
                });
            }
        }
    }

    fn step(&self, state: &Vec<Record>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Record>> {
        let mut next = state.clone();
        match *one_move {
            Move::Ask(slot) => {
                let record = next.get_mut(slot)?;
                if record.asked {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                record.asked = true;
                record.first_row = true;
                record.second_row = true;
            }
            Move::Quarantine(slot) => {
                let record = next.get_mut(slot)?;
                if record.quarantined {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                record.quarantined = true;
            }
            Move::Release(slot) => {
                let record = next.get_mut(slot)?;
                if !record.quarantined {
                    taken.mark(5);
                    return None;
                }
                taken.mark(4);
                record.quarantined = false;
            }
            Move::First(slot) => {
                let record = next.get_mut(slot)?;
                taken.mark(6);
                record.first_row = false;
                record.first_done = true;
            }
            Move::Second(slot) => {
                let record = next.get_mut(slot)?;
                taken.mark(7);
                record.second_row = false;
                record.second_done = true;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Ask(_) => 0,
            Move::Quarantine(_) => 1,
            Move::Release(_) => 2,
            Move::First(_) => 3,
            Move::Second(_) => 4,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Record>) -> RuleAt {
        let asks_and_gets = |gets: fn(&Record) -> bool| {
            if state.iter().any(|record| record.asked && !gets(record)) {
                RuleAt::Waiting
            } else if state.iter().any(|record| record.asked) {
                RuleAt::Answered
            } else {
                RuleAt::Holds
            }
        };
        match (rule, state.first()) {
            (0, _) => asks_and_gets(|record| record.first_done),
            (1, _) => asks_and_gets(|record| record.second_done),
            (_, Some(record)) if record.first_done || record.quarantined => RuleAt::Answered,
            (_, Some(record)) if record.asked => RuleAt::Waiting,
            _ => RuleAt::Holds,
        }
    }

    fn encode(&self, state: &Vec<Record>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(record) = state.get(renaming.from(slot)) {
                bytes.extend(
                    [
                        record.asked,
                        record.first_row,
                        record.second_row,
                        record.first_done,
                        record.second_done,
                        record.quarantined,
                    ]
                    .map(u8::from),
                );
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Record>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Record {
                asked: reader.flag()?,
                first_row: reader.flag()?,
                second_row: reader.flag()?,
                first_done: reader.flag()?,
                second_done: reader.flag()?,
                quarantined: reader.flag()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Ask(slot) => Move::Ask(renaming.to(slot)),
            Move::Quarantine(slot) => Move::Quarantine(renaming.to(slot)),
            Move::Release(slot) => Move::Release(renaming.to(slot)),
            Move::First(slot) => Move::First(renaming.to(slot)),
            Move::Second(slot) => Move::Second(renaming.to(slot)),
        }
    }
}

impl Twin for Quarantine {
    const MODULE: &'static str = "quarantine";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Record>) -> Vec<String> {
        let column = |name: &str, read: fn(&Record) -> bool| {
            format!("{name}={}", sequence(state.iter().map(|record| boolean(read(record)))))
        };
        vec![
            column("asked", |record| record.asked),
            column("first_row", |record| record.first_row),
            column("second_row", |record| record.second_row),
            column("first_done", |record| record.first_done),
            column("second_done", |record| record.second_done),
            column("quarantined", |record| record.quarantined),
        ]
    }

    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        vec![
            ("first_lands", KnownLiveness::FalseStopping),
            ("second_lands", KnownLiveness::FalseStopping),
            ("a_free_row_lands", KnownLiveness::Holds),
        ]
    }
}
