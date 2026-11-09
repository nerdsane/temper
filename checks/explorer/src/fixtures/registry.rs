//! Records ask one registry actor for the one thing it holds, by messages that go in the sender's log
//! order. A record that lets go and asks again has two messages on one lane, and if they swapped the
//! registry would answer the second as if the first had not come (S-WORK-12).

use super::{Known, Reader, Twin, sequence, text};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

pub const IDLE: u8 = 0;
pub const ASKING: u8 = 1;
pub const HOLDING: u8 = 2;

pub const ASK: u8 = 1;
pub const RELEASE: u8 = 2;

pub const NO_REPLY: u8 = 0;
pub const GRANT: u8 = 1;
pub const DENY: u8 = 2;

/// What the registry's holder is when nobody holds it, in the encoding.
const NOBODY: u8 = u8::MAX;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Asker {
    pub status: u8,
    pub to_registry: Vec<u8>,
    pub reply: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub askers: Vec<Asker>,
    pub holder: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Ask(usize),
    Drop(usize),
    Deliver { slot: usize, position: usize },
    Reply(usize),
}

/// The registry's own actor, on the lanes from each record.
const REGISTRY_ACTOR: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, Default)]
pub struct Registry;

impl ExploreStep for Registry {
    type State = State;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        let rule = |name: &str, compares: Vec<usize>| RuleFacts {
            name: name.to_string(),
            kind: RuleKind::Safety,
            mentions: vec![0],
            compares,
            at_least: 0,
        };
        AppFacts {
            record_types: names(&["Asker"]),
            messages: Vec::new(),
            action_inputs: Vec::new(),
            actions: names(&["ask", "drop", "deliver", "reply"]),
            branches: names(&[
                "ask",
                "ask_refused",
                "drop",
                "drop_refused",
                "granted",
                "denied",
                "released",
                "released_by_another",
                "reply_grant",
                "reply_deny",
            ]),
            inputs: Vec::new(),
            rules: vec![
                rule("one_holder_at_most", vec![0]),
                rule("a_holder_is_registered", vec![]),
                rule("nobody_is_denied", vec![]),
            ],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<State> {
        let asker = Asker {
            status: IDLE,
            to_registry: Vec::new(),
            reply: NO_REPLY,
        };
        vec![State {
            askers: vec![asker; instance.slot_count()],
            holder: None,
        }]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &State, moves: &mut Vec<Move>) {
        for slot in instance.slots_of(0) {
            moves.extend([Move::Ask(slot), Move::Drop(slot)]);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &State, rows: &mut Vec<PendingRow<Move>>) {
        for (slot, asker) in state.askers.iter().enumerate() {
            for position in 0..asker.to_registry.len() {
                rows.push(PendingRow {
                    follow_on: FollowOn::Queued {
                        from: slot as u64,
                        to: REGISTRY_ACTOR,
                    },
                    position: position as u64,
                    held: false,
                    journal_only: None,
                    delivers: Move::Deliver { slot, position },
                });
            }
            if asker.reply != NO_REPLY {
                rows.push(PendingRow {
                    follow_on: FollowOn::Queued {
                        from: REGISTRY_ACTOR,
                        to: slot as u64,
                    },
                    position: 0,
                    held: false,
                    journal_only: None,
                    delivers: Move::Reply(slot),
                });
            }
        }
    }

    fn step(&self, state: &State, one_move: &Move, taken: &mut Taken) -> Option<State> {
        let mut next = state.clone();
        match *one_move {
            Move::Ask(slot) => {
                let asker = next.askers.get_mut(slot)?;
                if asker.status != IDLE {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                asker.status = ASKING;
                asker.to_registry.push(ASK);
            }
            Move::Drop(slot) => {
                let asker = next.askers.get_mut(slot)?;
                if asker.status != HOLDING {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                asker.status = IDLE;
                asker.to_registry.push(RELEASE);
            }
            Move::Deliver { slot, position } => {
                let asker = next.askers.get_mut(slot)?;
                if position >= asker.to_registry.len() {
                    return None;
                }
                let message = asker.to_registry.remove(position);
                if message == ASK {
                    if next.holder.is_none() {
                        taken.mark(4);
                        next.holder = Some(slot);
                        next.askers.get_mut(slot)?.reply = GRANT;
                    } else {
                        taken.mark(5);
                        next.askers.get_mut(slot)?.reply = DENY;
                    }
                } else if next.holder == Some(slot) {
                    taken.mark(6);
                    next.holder = None;
                } else {
                    taken.mark(7);
                }
            }
            Move::Reply(slot) => {
                let asker = next.askers.get_mut(slot)?;
                if asker.reply == GRANT {
                    taken.mark(8);
                    asker.status = HOLDING;
                } else {
                    taken.mark(9);
                    asker.status = IDLE;
                }
                asker.reply = NO_REPLY;
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Ask(_) => 0,
            Move::Drop(_) => 1,
            Move::Deliver { .. } => 2,
            Move::Reply(_) => 3,
        }
    }

    fn rule_at(&self, rule: usize, state: &State) -> RuleAt {
        let is_holding = |asker: &&Asker| asker.status == HOLDING;
        let holds = match rule {
            0 => state.askers.iter().filter(is_holding).count() <= 1,
            1 => state
                .askers
                .iter()
                .enumerate()
                .all(|(slot, asker)| asker.status != HOLDING || state.holder == Some(slot)),
            _ => state.askers.iter().all(|asker| asker.reply != DENY),
        };
        if holds { RuleAt::Holds } else { RuleAt::Broken }
    }

    fn encode(&self, state: &State, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.askers.len() {
            if let Some(asker) = state.askers.get(renaming.from(slot)) {
                bytes.extend([asker.status, asker.reply, asker.to_registry.len() as u8]);
                bytes.extend(&asker.to_registry);
            }
        }
        bytes.push(state.holder.map_or(NOBODY, |slot| renaming.to(slot) as u8));
    }

    fn decode(&self, bytes: &[u8]) -> Option<State> {
        let (holder, askers) = bytes.split_last()?;
        let mut reader = Reader(askers);
        let mut state = State {
            askers: Vec::new(),
            holder: (*holder != NOBODY).then_some(usize::from(*holder)),
        };
        while !reader.is_done() {
            let status = reader.byte()?;
            let reply = reader.byte()?;
            let waiting = reader.byte()?;
            let mut to_registry = Vec::new();
            for _ in 0..waiting {
                to_registry.push(reader.byte()?);
            }
            state.askers.push(Asker {
                status,
                to_registry,
                reply,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Ask(slot) => Move::Ask(renaming.to(slot)),
            Move::Drop(slot) => Move::Drop(renaming.to(slot)),
            Move::Deliver { slot, position } => Move::Deliver {
                slot: renaming.to(slot),
                position,
            },
            Move::Reply(slot) => Move::Reply(renaming.to(slot)),
        }
    }
}

impl Twin for Registry {
    const MODULE: &'static str = "registry";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![format!("RecordCount = {}", instance.slot_count())]
    }

    fn tla_state(&self, state: &State) -> Vec<String> {
        let status = |asker: &Asker| match asker.status {
            IDLE => "idle",
            ASKING => "asking",
            _ => "holding",
        };
        let reply = |asker: &Asker| match asker.reply {
            NO_REPLY => "none",
            GRANT => "grant",
            _ => "deny",
        };
        let message = |message: &u8| text(if *message == ASK { "ask" } else { "release" });
        let lane = |asker: &Asker| sequence(asker.to_registry.iter().map(message));
        vec![
            format!(
                "status={}",
                sequence(state.askers.iter().map(|asker| text(status(asker))))
            ),
            format!("to_registry={}", sequence(state.askers.iter().map(lane))),
            format!(
                "reply={}",
                sequence(state.askers.iter().map(|asker| text(reply(asker))))
            ),
            format!("holder={}", state.holder.map_or(0, |slot| slot + 1)),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("one_holder_at_most", Known::Holds),
            ("a_holder_is_registered", Known::Holds),
            ("nobody_is_denied", Known::FalseAt(4)),
        ]
    }
}
