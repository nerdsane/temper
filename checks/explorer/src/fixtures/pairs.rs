//! Two sets of types that send, with nothing connecting one to the other (S-WORK-12, S-VERIFY-04). Each
//! gets a search of its own when no rule's search holds it. A sender's send to a taker is always taken. A
//! poster's send to a box is always refused, so the second search has a false send and the first has none.

use super::Reader;
use temper_step::explore::{AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, Taken};

const SENDER: usize = 0;
const TAKER: usize = 1;
const POSTER: usize = 2;
const BOX: usize = 3;
const SENT: u8 = 1;
const POSTED: u8 = 2;
const GONE: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Send(usize),
    Take(usize),
    Post(usize),
    Drop(usize),
    Wish(usize),
}

/// A state is one byte per slot: nothing yet, a row pending of either kind, or a row that has gone.
#[derive(Clone, Debug)]
pub struct Pairs {
    /// In place of its own rules, these. They hold wherever they are read.
    pub rules: Vec<RuleFacts>,
}

impl ExploreStep for Pairs {
    type State = Vec<u8>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        AppFacts {
            record_types: names(&["Sender", "Taker", "Poster", "Box", "Other"]),
            messages: vec![(SENDER, TAKER), (POSTER, BOX)],
            action_inputs: Vec::new(),
            actions: names(&["send", "take", "post", "drop", "wish"]),
            branches: names(&["send", "take", "post", "drop", "wish_refused", "no_move_goes_here"]),
            inputs: Vec::new(),
            rules: self.rules.clone(),
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<u8>> {
        vec![vec![0; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<u8>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(SENDER) {
            moves.extend([Move::Send(slot), Move::Wish(slot)]);
        }
        moves.extend(instance.slots_of(POSTER).map(Move::Post));
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<u8>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, row) in state.iter().enumerate() {
            let delivers = match *row {
                SENT => Move::Take(slot),
                POSTED => Move::Drop(slot),
                _ => continue,
            };
            rows.push(PendingRow {
                follow_on: FollowOn::Queued {
                    from: slot as u64,
                    to: slot as u64,
                },
                position: 0,
                held: false,
                journal_only: None,
                delivers,
            });
        }
    }

    fn step(&self, state: &Vec<u8>, one_move: &Move, taken: &mut Taken) -> Option<Vec<u8>> {
        let mut next = state.clone();
        match *one_move {
            Move::Send(slot) => {
                if *next.get(slot)? != 0 {
                    return None;
                }
                taken.mark(0);
                *next.get_mut(slot)? = SENT;
            }
            Move::Take(slot) => {
                taken.mark(1);
                *next.get_mut(slot)? = GONE;
            }
            Move::Post(slot) => {
                if *next.get(slot)? != 0 {
                    return None;
                }
                taken.mark(2);
                *next.get_mut(slot)? = POSTED;
            }
            Move::Drop(slot) => {
                taken.mark(3);
                taken.refuse_send();
                *next.get_mut(slot)? = GONE;
            }
            Move::Wish(_) => {
                taken.mark(4);
                return None;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Send(_) => 0,
            Move::Take(_) => 1,
            Move::Post(_) => 2,
            Move::Drop(_) => 3,
            Move::Wish(_) => 4,
        }
    }

    fn rule_at(&self, _: usize, _: &Vec<u8>) -> RuleAt {
        RuleAt::Holds
    }

    fn encode(&self, state: &Vec<u8>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            bytes.extend(state.get(renaming.from(slot)));
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(reader.byte()?);
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Send(slot) => Move::Send(renaming.to(slot)),
            Move::Take(slot) => Move::Take(renaming.to(slot)),
            Move::Post(slot) => Move::Post(renaming.to(slot)),
            Move::Drop(slot) => Move::Drop(renaming.to(slot)),
            Move::Wish(slot) => Move::Wish(renaming.to(slot)),
        }
    }
}
