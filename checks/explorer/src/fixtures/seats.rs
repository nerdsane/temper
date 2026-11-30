//! A reservation claims a seat, with a guard that reads only its own record. So the bug takes two
//! records, and the input's bound comes from the constants the guard compares it with (S-VERIFY-04).

use super::{Known, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, InputFacts, InputKind, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reservation {
    pub held: bool,
    pub seat: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Claim { slot: usize, seat: i64 },
    Release(usize),
}

/// The guard's two constants: seats run from `FIRST_SEAT` up to, not including, `SEAT_END`.
const FIRST_SEAT: i64 = 0;
const SEAT_END: i64 = 2;

#[derive(Clone, Copy, Debug, Default)]
pub struct Seats;

impl ExploreStep for Seats {
    type State = Vec<Reservation>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        AppFacts {
            record_types: names(&["Reservation"]),
            messages: Vec::new(),
            action_inputs: vec![(0, 0)],
            actions: names(&["claim", "release"]),
            branches: names(&[
                "claim",
                "claim_held",
                "claim_no_such_seat",
                "release",
                "release_refused",
            ]),
            inputs: vec![InputFacts {
                name: "seat".to_string(),
                kind: InputKind::Unbounded {
                    constants: vec![FIRST_SEAT, SEAT_END],
                },
            }],
            rules: vec![
                RuleFacts {
                    name: "one_holder_per_seat".to_string(),
                    kind: RuleKind::Safety,
                    mentions: vec![0],
                    compares: vec![0],
                    at_least: 0,
                },
                RuleFacts {
                    name: "seat_in_range".to_string(),
                    kind: RuleKind::Safety,
                    mentions: vec![0],
                    compares: vec![],
                    at_least: 0,
                },
            ],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Reservation>> {
        let free = Reservation { held: false, seat: 0 };
        vec![vec![free; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Reservation>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            for seat in instance.values_of(0) {
                moves.push(Move::Claim { slot, seat: *seat });
            }
            moves.push(Move::Release(slot));
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, _: &Vec<Reservation>, _: &mut Vec<PendingRow<Move>>) {}

    fn step(&self, state: &Vec<Reservation>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Reservation>> {
        let mut next = state.clone();
        match *one_move {
            Move::Claim { slot, seat } => {
                let record = next.get_mut(slot)?;
                if record.held {
                    taken.mark(1);
                    return None;
                }
                if !(FIRST_SEAT..SEAT_END).contains(&seat) {
                    taken.mark(2);
                    return None;
                }
                taken.mark(0);
                record.held = true;
                record.seat = seat;
            }
            Move::Release(slot) => {
                let record = next.get_mut(slot)?;
                if !record.held {
                    taken.mark(4);
                    return None;
                }
                taken.mark(3);
                record.held = false;
                record.seat = 0;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Claim { .. } => 0,
            Move::Release(_) => 1,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Reservation>) -> RuleAt {
        let held = || state.iter().filter(|record| record.held);
        let holds = match rule {
            0 => held().all(|one| held().filter(|other| other.seat == one.seat).count() == 1),
            _ => state.iter().all(|record| (FIRST_SEAT..SEAT_END).contains(&record.seat)),
        };
        if holds { RuleAt::Holds } else { RuleAt::Broken }
    }

    fn encode(&self, state: &Vec<Reservation>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(record) = state.get(renaming.from(slot)) {
                bytes.push(u8::from(record.held));
                bytes.extend(record.seat.to_le_bytes());
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Reservation>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            let held = reader.flag()?;
            let mut seat = [0; 8];
            for place in &mut seat {
                *place = reader.byte()?;
            }
            state.push(Reservation {
                held,
                seat: i64::from_le_bytes(seat),
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Claim { slot, seat } => Move::Claim {
                slot: renaming.to(slot),
                seat,
            },
            Move::Release(slot) => Move::Release(renaming.to(slot)),
        }
    }
}

impl Twin for Seats {
    const MODULE: &'static str = "seats";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        // A TLC model file has no negative numbers, so each value goes across one higher.
        let seats: Vec<String> = instance
            .values_of(0)
            .iter()
            .map(|seat| (seat + 1).to_string())
            .collect();
        vec![
            format!("RecordCount = {}", instance.slot_count()),
            format!("SeatInputsPlusOne = {{{}}}", seats.join(", ")),
        ]
    }

    fn tla_state(&self, state: &Vec<Reservation>) -> Vec<String> {
        vec![
            format!("held={}", sequence(state.iter().map(|record| boolean(record.held)))),
            format!("seat={}", sequence(state.iter().map(|record| record.seat.to_string()))),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("one_holder_per_seat", Known::FalseAt(2)),
            ("seat_in_range", Known::Holds),
        ]
    }
}
