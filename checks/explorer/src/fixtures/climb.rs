//! Records of each type climb from 0 to their type's top, one rung a move, and nothing else happens. So a
//! rule's search costs what its type's top makes it cost, and B-04's budgets can be tried at exactly the
//! sizes they name. Every rule holds, so a search only ever stops at its end or at a budget.

use super::Reader;
use temper_step::explore::{AppFacts, ExploreStep, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken};

/// One rule per type, and that type's top.
#[derive(Clone, Debug)]
pub struct Climb {
    pub tops: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Move {
    slot: usize,
    top: u32,
}

impl Climb {
    /// The explored states one rule's search takes, each stored state and each move tried counting as one,
    /// on its two records, which count as one state when renamed.
    pub fn needs(top: u32) -> u64 {
        let rungs = u64::from(top) + 1;
        rungs * (rungs + 1)
    }

    /// The lowest top whose search needs at least this many.
    pub fn top_needing(states: u64) -> u32 {
        let mut top = 0;
        while Self::needs(top) < states {
            top += 1;
        }
        top
    }

    pub fn rule_name(rule: usize) -> String {
        format!("type_{rule}_stays_on_its_ladder")
    }
}

impl ExploreStep for Climb {
    type State = Vec<u32>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let rule = |at: usize| RuleFacts {
            name: Self::rule_name(at),
            kind: RuleKind::Safety,
            mentions: vec![at],
            compares: vec![],
            at_least: 0,
        };
        AppFacts {
            record_types: (0..self.tops.len()).map(|at| format!("Type{at}")).collect(),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: vec!["climb".to_string()],
            branches: vec!["climbed".to_string(), "at_the_top".to_string()],
            inputs: Vec::new(),
            rules: (0..self.tops.len()).map(rule).collect(),
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<u32>> {
        vec![vec![0; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<u32>, moves: &mut Vec<Move>) {
        for records in &instance.records {
            let top = self.tops[records.record_type];
            let slots = records.first_slot..records.first_slot + records.count;
            moves.extend(slots.map(|slot| Move { slot, top }));
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, _: &Vec<u32>, _: &mut Vec<PendingRow<Move>>) {}

    fn step(&self, state: &Vec<u32>, one_move: &Move, taken: &mut Taken) -> Option<Vec<u32>> {
        if *state.get(one_move.slot)? >= one_move.top {
            taken.mark(1);
            return None;
        }
        taken.mark(0);
        let mut next = state.clone();
        next[one_move.slot] += 1;
        Some(next)
    }

    fn action_of(&self, _: &Move) -> usize {
        0
    }

    fn rule_at(&self, _: usize, _: &Vec<u32>) -> RuleAt {
        RuleAt::Holds
    }

    fn encode(&self, state: &Vec<u32>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(rung) = state.get(renaming.from(slot)) {
                bytes.extend(rung.to_le_bytes());
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<u32>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            let mut rung = [0; 4];
            for place in &mut rung {
                *place = reader.byte()?;
            }
            state.push(u32::from_le_bytes(rung));
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        Move {
            slot: renaming.to(one_move.slot),
            top: one_move.top,
        }
    }
}
