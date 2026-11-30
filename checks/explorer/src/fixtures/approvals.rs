//! What must eventually happen, and what a run owes for it to count (S-VERIFY-04). An asker's request
//! queues an answer, and a person may poke the record for ever while it waits, but a queued follow-on is
//! delivered: so "asked is answered" holds. A person need never approve: so "asked is approved" is false,
//! on a run that stops. A retrying record's timer keeps firing and keeps arming the next: so "started
//! gets done" is false, on a run that goes round for ever and owes nothing.

use super::{KnownLiveness, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Asker {
    pub asked: bool,
    pub answer_row: bool,
    pub answered: bool,
    pub approved: bool,
    pub poked: bool,
    /// 0 for no timer, and otherwise which of the two armings is live.
    pub retry: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Ask(usize),
    Approve(usize),
    Poke(usize),
    Start(usize),
    Answer(usize),
    Fire { slot: usize, arming: u8 },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Approvals;

impl ExploreStep for Approvals {
    type State = Vec<Asker>;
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
            record_types: names(&["Asker"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["ask", "approve", "poke", "start", "answer", "fire"]),
            branches: names(&[
                "ask",
                "ask_refused",
                "approve",
                "approve_refused",
                "poke",
                "start",
                "start_refused",
                "answer",
                "fire",
            ]),
            inputs: Vec::new(),
            rules: vec![
                rule("asked_is_answered"),
                rule("asked_is_approved"),
                rule("started_gets_done"),
            ],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Asker>> {
        let asker = Asker {
            asked: false,
            answer_row: false,
            answered: false,
            approved: false,
            poked: false,
            retry: 0,
        };
        vec![vec![asker; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Asker>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([
                Move::Ask(slot),
                Move::Approve(slot),
                Move::Poke(slot),
                Move::Start(slot),
            ]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Asker>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, asker) in state.iter().enumerate() {
            if asker.answer_row {
                rows.push(PendingRow {
                    follow_on: FollowOn::Queued {
                        from: slot as u64,
                        to: slot as u64,
                    },
                    position: 0,
                    held: false,
                    journal_only: None,
                    delivers: Move::Answer(slot),
                });
            }
            if asker.retry != 0 {
                rows.push(PendingRow {
                    follow_on: FollowOn::Timer,
                    position: 0,
                    held: false,
                    journal_only: None,
                    delivers: Move::Fire {
                        slot,
                        arming: asker.retry,
                    },
                });
            }
        }
    }

    fn step(&self, state: &Vec<Asker>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Asker>> {
        let mut next = state.clone();
        match *one_move {
            Move::Ask(slot) => {
                let asker = next.get_mut(slot)?;
                if asker.asked {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                asker.asked = true;
                asker.answer_row = true;
            }
            Move::Approve(slot) => {
                let asker = next.get_mut(slot)?;
                if !asker.asked || asker.approved {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                asker.approved = true;
            }
            Move::Poke(slot) => {
                let asker = next.get_mut(slot)?;
                taken.mark(4);
                asker.poked = !asker.poked;
            }
            Move::Start(slot) => {
                let asker = next.get_mut(slot)?;
                if asker.retry != 0 {
                    taken.mark(6);
                    return None;
                }
                taken.mark(5);
                asker.retry = 1;
            }
            Move::Answer(slot) => {
                let asker = next.get_mut(slot)?;
                taken.mark(7);
                asker.answer_row = false;
                asker.answered = true;
            }
            Move::Fire { slot, arming } => {
                let asker = next.get_mut(slot)?;
                if asker.retry != arming {
                    return None;
                }
                taken.mark(8);
                asker.retry = if arming == 1 { 2 } else { 1 };
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Ask(_) => 0,
            Move::Approve(_) => 1,
            Move::Poke(_) => 2,
            Move::Start(_) => 3,
            Move::Answer(_) => 4,
            Move::Fire { .. } => 5,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Asker>) -> RuleAt {
        let asks_and_gets = |asks: fn(&Asker) -> bool, gets: fn(&Asker) -> bool| {
            if state.iter().any(|asker| asks(asker) && !gets(asker)) {
                RuleAt::Waiting
            } else if state.iter().any(asks) {
                RuleAt::Answered
            } else {
                RuleAt::Holds
            }
        };
        match rule {
            0 => asks_and_gets(|asker| asker.asked, |asker| asker.answered),
            1 => asks_and_gets(|asker| asker.asked, |asker| asker.approved),
            _ => asks_and_gets(|asker| asker.retry != 0, |_| false),
        }
    }

    fn encode(&self, state: &Vec<Asker>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(asker) = state.get(renaming.from(slot)) {
                bytes.extend([
                    u8::from(asker.asked),
                    u8::from(asker.answer_row),
                    u8::from(asker.answered),
                    u8::from(asker.approved),
                    u8::from(asker.poked),
                    asker.retry,
                ]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Asker>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Asker {
                asked: reader.flag()?,
                answer_row: reader.flag()?,
                answered: reader.flag()?,
                approved: reader.flag()?,
                poked: reader.flag()?,
                retry: reader.byte()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Ask(slot) => Move::Ask(renaming.to(slot)),
            Move::Approve(slot) => Move::Approve(renaming.to(slot)),
            Move::Poke(slot) => Move::Poke(renaming.to(slot)),
            Move::Start(slot) => Move::Start(renaming.to(slot)),
            Move::Answer(slot) => Move::Answer(renaming.to(slot)),
            Move::Fire { slot, arming } => Move::Fire {
                slot: renaming.to(slot),
                arming,
            },
        }
    }
}

impl Twin for Approvals {
    const MODULE: &'static str = "approvals";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Asker>) -> Vec<String> {
        let column = |name: &str, read: fn(&Asker) -> bool| {
            format!("{name}={}", sequence(state.iter().map(|asker| boolean(read(asker)))))
        };
        vec![
            column("asked", |asker| asker.asked),
            column("answer_row", |asker| asker.answer_row),
            column("answered", |asker| asker.answered),
            column("approved", |asker| asker.approved),
            column("poked", |asker| asker.poked),
            format!("retry={}", sequence(state.iter().map(|asker| asker.retry.to_string()))),
        ]
    }

    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        vec![
            ("asked_is_answered", KnownLiveness::Holds),
            ("asked_is_approved", KnownLiveness::FalseStopping),
            ("started_gets_done", KnownLiveness::FalseCycling),
        ]
    }
}
