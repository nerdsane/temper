//! Opening a door queues bringing something in, and the door may close before that lands. The rule
//! holds only if a follow-on lands before any other move, so it must be found false (S-WORK-12). This is
//! the shape of the control app's stale Bring, on a step function of its own.

use super::{Known, Reader, Twin, boolean, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Door {
    pub open: bool,
    pub brought: bool,
    pub queued: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Open(usize),
    Close(usize),
    Bring(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Doors;

impl ExploreStep for Doors {
    type State = Vec<Door>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        AppFacts {
            record_types: names(&["Door"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["open", "close", "bring"]),
            branches: names(&["open", "open_refused", "close", "close_refused", "bring"]),
            inputs: Vec::new(),
            rules: vec![RuleFacts {
                name: "brought_only_while_open".to_string(),
                kind: RuleKind::Safety,
                mentions: vec![0],
                compares: vec![],
                at_least: 0,
            }],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Door>> {
        let door = Door {
            open: false,
            brought: false,
            queued: false,
        };
        vec![vec![door; instance.slot_count()]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Door>, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Open(slot), Move::Close(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Door>, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, _) in state.iter().enumerate().filter(|(_, door)| door.queued) {
            rows.push(PendingRow {
                follow_on: FollowOn::Queued {
                    from: slot as u64,
                    to: slot as u64,
                },
                position: 0,
                held: false,
                journal_only: None,
                delivers: Move::Bring(slot),
            });
        }
    }

    fn step(&self, state: &Vec<Door>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Door>> {
        let mut next = state.clone();
        match *one_move {
            Move::Open(slot) => {
                let door = next.get_mut(slot)?;
                if door.open || door.queued {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                door.open = true;
                door.queued = true;
            }
            Move::Close(slot) => {
                let door = next.get_mut(slot)?;
                if !door.open {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                door.open = false;
                door.brought = false;
            }
            Move::Bring(slot) => {
                let door = next.get_mut(slot)?;
                taken.mark(4);
                door.brought = true;
                door.queued = false;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Open(_) => 0,
            Move::Close(_) => 1,
            Move::Bring(_) => 2,
        }
    }

    fn rule_at(&self, _: usize, state: &Vec<Door>) -> RuleAt {
        if state.iter().all(|door| !door.brought || door.open) {
            RuleAt::Holds
        } else {
            RuleAt::Broken
        }
    }

    fn encode(&self, state: &Vec<Door>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(door) = state.get(renaming.from(slot)) {
                bytes.extend([u8::from(door.open), u8::from(door.brought), u8::from(door.queued)]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Door>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Door {
                open: reader.flag()?,
                brought: reader.flag()?,
                queued: reader.flag()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Open(slot) => Move::Open(renaming.to(slot)),
            Move::Close(slot) => Move::Close(renaming.to(slot)),
            Move::Bring(slot) => Move::Bring(renaming.to(slot)),
        }
    }
}

impl Twin for Doors {
    const MODULE: &'static str = "door";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &Vec<Door>) -> Vec<String> {
        let column = |name: &str, read: fn(&Door) -> bool| {
            format!("{name}={}", sequence(state.iter().map(|door| boolean(read(door)))))
        };
        vec![
            column("open", |door| door.open),
            column("brought", |door| door.brought),
            column("queued", |door| door.queued),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![("brought_only_while_open", Known::FalseAt(3))]
    }
}
