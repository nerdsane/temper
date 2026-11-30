//! Asking that ends with no answer (S-VERIFY-04). A request queues a row, and that row's delivery takes the
//! asking away and answers nothing, so a run can stop at a state that no longer asks and was never answered.
//! What a rule asks for is still owed there, so "asking is answered" is false, on a run that stops past the
//! state that asked. A late request's delivery queues the reply instead: nothing asks while that row is
//! pending either, and the rule holds, since the kernel owes the row.

use super::{KnownLiveness, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    pub row: bool,
    pub answered: bool,
    pub late_row: bool,
    pub reply_row: bool,
    pub late_answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Ask(usize),
    Answer(usize),
    AskLate(usize),
    Withdraw(usize),
    Pass(usize),
    Reply(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Withdrawn;

/// Each kind of row goes to an actor of its own, so no row waits behind another.
fn queued_row(slot: usize, to: u64, delivers: Move) -> PendingRow<Move> {
    PendingRow {
        follow_on: FollowOn::Queued { from: slot as u64, to },
        position: 0,
        held: false,
        journal_only: None,
        delivers,
    }
}

impl ExploreStep for Withdrawn {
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
            actions: names(&["ask", "answer", "ask_late", "withdraw", "pass", "reply"]),
            branches: names(&[
                "ask",
                "ask_refused",
                "answer",
                "answer_refused",
                "ask_late",
                "ask_late_refused",
                "withdraw",
                "pass",
                "reply",
            ]),
            inputs: Vec::new(),
            rules: vec![rule("asking_is_answered"), rule("late_asking_is_answered")],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Record>> {
        vec![vec![Record::default(); instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Record>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Ask(slot), Move::Answer(slot), Move::AskLate(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Record>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, record) in state.iter().enumerate() {
            if record.row {
                rows.push(queued_row(slot, 0, Move::Withdraw(slot)));
            }
            if record.late_row {
                rows.push(queued_row(slot, 1, Move::Pass(slot)));
            }
            if record.reply_row {
                rows.push(queued_row(slot, 2, Move::Reply(slot)));
            }
        }
    }

    fn step(&self, state: &Vec<Record>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Record>> {
        let mut next = state.clone();
        match *one_move {
            Move::Ask(slot) => {
                let record = next.get_mut(slot)?;
                if record.row || record.answered {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                record.row = true;
            }
            Move::Answer(slot) => {
                let record = next.get_mut(slot)?;
                if record.answered {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                record.answered = true;
            }
            Move::AskLate(slot) => {
                let record = next.get_mut(slot)?;
                if record.late_row || record.reply_row || record.late_answered {
                    taken.mark(5);
                    return None;
                }
                taken.mark(4);
                record.late_row = true;
            }
            Move::Withdraw(slot) => {
                taken.mark(6);
                next.get_mut(slot)?.row = false;
            }
            Move::Pass(slot) => {
                let record = next.get_mut(slot)?;
                taken.mark(7);
                record.late_row = false;
                record.reply_row = true;
            }
            Move::Reply(slot) => {
                let record = next.get_mut(slot)?;
                taken.mark(8);
                record.reply_row = false;
                record.late_answered = true;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Ask(_) => 0,
            Move::Answer(_) => 1,
            Move::AskLate(_) => 2,
            Move::Withdraw(_) => 3,
            Move::Pass(_) => 4,
            Move::Reply(_) => 5,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Record>) -> RuleAt {
        let reading = |asks: fn(&Record) -> bool, gets: fn(&Record) -> bool| {
            if state.iter().any(|record| asks(record) && !gets(record)) {
                RuleAt::Waiting
            } else if state.iter().any(gets) {
                RuleAt::Answered
            } else {
                RuleAt::Holds
            }
        };
        match rule {
            0 => reading(|record| record.row, |record| record.answered),
            _ => reading(|record| record.late_row, |record| record.late_answered),
        }
    }

    fn encode(&self, state: &Vec<Record>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(record) = state.get(renaming.from(slot)) {
                bytes.extend(
                    [
                        record.row,
                        record.answered,
                        record.late_row,
                        record.reply_row,
                        record.late_answered,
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
                row: reader.flag()?,
                answered: reader.flag()?,
                late_row: reader.flag()?,
                reply_row: reader.flag()?,
                late_answered: reader.flag()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Ask(slot) => Move::Ask(renaming.to(slot)),
            Move::Answer(slot) => Move::Answer(renaming.to(slot)),
            Move::AskLate(slot) => Move::AskLate(renaming.to(slot)),
            Move::Withdraw(slot) => Move::Withdraw(renaming.to(slot)),
            Move::Pass(slot) => Move::Pass(renaming.to(slot)),
            Move::Reply(slot) => Move::Reply(renaming.to(slot)),
        }
    }
}

impl Twin for Withdrawn {
    const MODULE: &'static str = "withdrawn";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Record>) -> Vec<String> {
        let column = |name: &str, read: fn(&Record) -> bool| {
            format!("{name}={}", sequence(state.iter().map(|record| boolean(read(record)))))
        };
        vec![
            column("row", |record| record.row),
            column("answered", |record| record.answered),
            column("late_row", |record| record.late_row),
            column("reply_row", |record| record.reply_row),
            column("late_answered", |record| record.late_answered),
        ]
    }

    fn known_liveness(&self) -> Vec<(&'static str, KnownLiveness)> {
        vec![
            ("asking_is_answered", KnownLiveness::FalseStopping),
            ("late_asking_is_answered", KnownLiveness::Holds),
        ]
    }
}
