//! A timer that goes round three armings, each arming the next (S-WORK-12: loops across moves are normal,
//! S-VERIFY-04). The kernel owes each fire, so a run can go round for ever, and "started gets done" is false
//! on a cycle of three states and only a person's finish could end it. The first record's second arming is
//! owed too, so what asks for it to pass holds, although the other record can go round while it waits.

use super::{KnownLiveness, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

/// How many armings go round.
const ROUND: u8 = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    /// 0 for no timer, and otherwise which arming is live.
    pub phase: u8,
    pub done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Start(usize),
    Finish(usize),
    Fire { slot: usize, phase: u8 },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rounds;

impl ExploreStep for Rounds {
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
            actions: names(&["start", "finish", "fire"]),
            branches: names(&["start", "start_refused", "finish", "finish_refused", "fire"]),
            inputs: Vec::new(),
            rules: vec![rule("started_gets_done"), rule("second_arming_passes")],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Record>> {
        vec![vec![Record::default(); instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Record>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Start(slot), Move::Finish(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Record>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, record) in state.iter().enumerate().filter(|(_, record)| record.phase != 0) {
            rows.push(PendingRow {
                follow_on: FollowOn::Timer,
                position: 0,
                held: false,
                journal_only: None,
                delivers: Move::Fire {
                    slot,
                    phase: record.phase,
                },
            });
        }
    }

    fn step(&self, state: &Vec<Record>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Record>> {
        let mut next = state.clone();
        match *one_move {
            Move::Start(slot) => {
                let record = next.get_mut(slot)?;
                if record.phase != 0 || record.done {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                record.phase = 1;
            }
            Move::Finish(slot) => {
                let record = next.get_mut(slot)?;
                if record.phase == 0 {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                record.phase = 0;
                record.done = true;
            }
            Move::Fire { slot, phase } => {
                let record = next.get_mut(slot)?;
                if record.phase != phase {
                    return None;
                }
                taken.mark(4);
                record.phase = phase % ROUND + 1;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Start(_) => 0,
            Move::Finish(_) => 1,
            Move::Fire { .. } => 2,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Record>) -> RuleAt {
        match (rule, state.first()) {
            (0, _) => {
                if state.iter().any(|record| record.phase != 0 && !record.done) {
                    RuleAt::Waiting
                } else if state.iter().any(|record| record.done) {
                    RuleAt::Answered
                } else {
                    RuleAt::Holds
                }
            }
            (_, Some(record)) if record.phase == 2 => RuleAt::Waiting,
            _ => RuleAt::Answered,
        }
    }

    fn encode(&self, state: &Vec<Record>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(record) = state.get(renaming.from(slot)) {
                bytes.extend([record.phase, u8::from(record.done)]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Record>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Record {
                phase: reader.byte()?,
                done: reader.flag()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Start(slot) => Move::Start(renaming.to(slot)),
            Move::Finish(slot) => Move::Finish(renaming.to(slot)),
            Move::Fire { slot, phase } => Move::Fire {
                slot: renaming.to(slot),
                phase,
            },
        }
    }
}

impl Twin for Rounds {
    const MODULE: &'static str = "rounds";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Record>) -> Vec<String> {
        vec![
            format!(
                "phase={}",
                sequence(state.iter().map(|record| record.phase.to_string()))
            ),
            format!("done={}", sequence(state.iter().map(|record| boolean(record.done)))),
        ]
    }

    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        vec![
            ("started_gets_done", KnownLiveness::FalseCycling),
            ("second_arming_passes", KnownLiveness::Holds),
        ]
    }
}
