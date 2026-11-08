//! Callers ring seats by id (S-VERIFY-04, S-WORK-12). Messages connect the two types, so a rule that names
//! one gets a record of the other. The id a call names, a stored reference, is a seat of the instance or an
//! absent id, and a seat's first move may also name a fresh one. A ring its seat refuses still commits:
//! the row goes and the refusal stays. A ring claims its seat never refuses it unless it is journal-only.

use super::{Known, Reader, Twin, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, InputKind, Instance, PendingRow, Renaming, RuleAt, RuleFacts,
    RuleKind, Taken,
};

const CALLER: usize = 0;
const SEAT: usize = 1;
const SEAT_ID: usize = 0;
const NEW_SEAT_ID: usize = 1;
pub const ANSWERED: u8 = 1;
pub const REFUSED: u8 = 2;
/// Past the instance's records: one absent id and one fresh id, which only a first move may give a record.
const IDS_PAST_THE_RECORDS: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    pub open: bool,
    /// One more than the id this caller called, and 0 if it has not.
    pub calling: u8,
    pub outcome: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Open(usize),
    Shut(usize),
    Call { caller: usize, seat: usize },
    Ring(usize),
}

/// With `journal_only`, a ring makes no claim about its seat.
#[derive(Clone, Copy, Debug)]
pub struct Calls {
    pub journal_only: bool,
}

impl ExploreStep for Calls {
    type State = Vec<Record>;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        let rule = |name: &str, mentions: usize| RuleFacts {
            name: name.to_string(),
            kind: RuleKind::Safety,
            mentions: vec![mentions],
            compares: vec![],
        };
        let id = |name: &str, first_move: bool| InputFacts {
            name: name.to_string(),
            kind: InputKind::Id {
                record_type: SEAT,
                first_move,
            },
        };
        AppFacts {
            record_types: names(&["Caller", "Seat"]),
            messages: vec![(CALLER, SEAT)],
            action_inputs: vec![(0, NEW_SEAT_ID), (1, SEAT_ID), (2, SEAT_ID)],
            actions: names(&["open", "shut", "call", "ring"]),
            branches: names(&[
                "open",
                "open_refused",
                "shut",
                "shut_refused",
                "call",
                "call_refused",
                "ring_answered",
                "ring_refused",
            ]),
            inputs: vec![id("seat", false), id("new_seat", true)],
            rules: vec![
                rule("no_call_is_refused", CALLER),
                rule("answered_means_called", SEAT),
                rule("absent_id_is_never_called", CALLER),
                rule("fresh_id_stays_shut", SEAT),
            ],
        }
    }

    fn start(&self, instance: &Instance<i64>) -> Vec<Vec<Record>> {
        vec![vec![Record::default(); instance.slot_count() + IDS_PAST_THE_RECORDS]]
    }

    fn app_moves(&self, instance: &Instance<i64>, _: &Vec<Record>, moves: &mut Vec<Move>) {
        let ids = |input: usize| instance.values_of(input).iter().map(|id| *id as usize);
        moves.extend(ids(NEW_SEAT_ID).map(Move::Open));
        moves.extend(ids(SEAT_ID).map(Move::Shut));
        for caller in instance.slots_of(CALLER) {
            moves.extend(ids(SEAT_ID).map(|seat| Move::Call { caller, seat }));
        }
    }

    fn pending(&self, state: &Vec<Record>, rows: &mut Vec<PendingRow<Move>>) {
        for (caller, record) in state.iter().enumerate() {
            if record.calling != 0 && record.outcome == 0 {
                rows.push(PendingRow {
                    follow_on: FollowOn::Queued {
                        from: caller as u64,
                        to: u64::from(record.calling) - 1,
                    },
                    position: 0,
                    held: false,
                    journal_only: self
                        .journal_only
                        .then(|| "a seat may be shut when a caller rings".to_string()),
                    delivers: Move::Ring(caller),
                });
            }
        }
    }

    fn step(&self, state: &Vec<Record>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Record>> {
        let mut next = state.clone();
        match *one_move {
            Move::Open(id) => {
                if next.get(id)?.open {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                next.get_mut(id)?.open = true;
            }
            Move::Shut(id) => {
                if !next.get(id)?.open {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                next.get_mut(id)?.open = false;
            }
            Move::Call { caller, seat } => {
                if next.get(caller)?.calling != 0 {
                    taken.mark(5);
                    return None;
                }
                taken.mark(4);
                next.get_mut(caller)?.calling = seat as u8 + 1;
            }
            Move::Ring(caller) => {
                let seat = usize::from(next.get(caller)?.calling.checked_sub(1)?);
                if next.get(caller)?.outcome != 0 {
                    return None;
                }
                let answered = next.get(seat)?.open;
                next.get_mut(caller)?.outcome = if answered { ANSWERED } else { REFUSED };
                if answered {
                    taken.mark(6);
                } else {
                    taken.mark(7);
                    taken.refuse_send();
                }
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Open(_) => 0,
            Move::Shut(_) => 1,
            Move::Call { .. } => 2,
            Move::Ring(_) => 3,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Record>) -> RuleAt {
        let holds = match rule {
            0 => state.iter().all(|record| record.outcome != REFUSED),
            1 => state.iter().all(|record| record.outcome == 0 || record.calling != 0),
            // In a state of n slots the absent id is n - 2, so a call to it holds n - 1.
            2 => state
                .iter()
                .all(|record| usize::from(record.calling) != state.len() - 1),
            _ => !state.last().is_some_and(|fresh| fresh.open),
        };
        if holds { RuleAt::Holds } else { RuleAt::Broken }
    }

    fn encode(&self, state: &Vec<Record>, renaming: &Renaming, bytes: &mut Vec<u8>) {
        for slot in 0..state.len() {
            if let Some(record) = state.get(renaming.from(slot)) {
                let calling = match record.calling {
                    0 => 0,
                    called => renaming.to(usize::from(called) - 1) as u8 + 1,
                };
                bytes.extend([u8::from(record.open), calling, record.outcome]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Record>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Record {
                open: reader.flag()?,
                calling: reader.byte()?,
                outcome: reader.byte()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Open(id) => Move::Open(renaming.to(id)),
            Move::Shut(id) => Move::Shut(renaming.to(id)),
            Move::Call { caller, seat } => Move::Call {
                caller: renaming.to(caller),
                seat: renaming.to(seat),
            },
            Move::Ring(caller) => Move::Ring(renaming.to(caller)),
        }
    }
}

impl Twin for Calls {
    const MODULE: &'static str = "calls";

    fn constants(&self, instance: &Instance<i64>) -> Vec<String> {
        vec![
            format!("CallerCount = {}", instance.slots_of(CALLER).len()),
            format!("SeatCount = {}", instance.slots_of(SEAT).len()),
        ]
    }

    fn tla_state(&self, state: &Vec<Record>) -> Vec<String> {
        vec![
            format!(
                "open={}",
                sequence(state.iter().map(|record| super::boolean(record.open)))
            ),
            format!(
                "calling={}",
                sequence(state.iter().map(|record| record.calling.to_string()))
            ),
            format!(
                "outcome={}",
                sequence(state.iter().map(|record| record.outcome.to_string()))
            ),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("no_call_is_refused", Known::FalseAt(2)),
            ("answered_means_called", Known::Holds),
            ("absent_id_is_never_called", Known::FalseAt(1)),
            ("fresh_id_stays_shut", Known::FalseAt(1)),
        ]
    }
}
