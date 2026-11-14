//! Callers send to seats by id (S-VERIFY-04, S-WORK-12). Messages connect the two types, so a rule that
//! names one gets a record of the other. The id a call stores is a seat of the instance or an absent id,
//! and a seat's first move may also name a fresh one. A send its seat refuses still commits: the row goes
//! and the refusal stays. A send claims its seat never refuses it unless it is journal-only.
//!
//! It holds, on a step of its own, the known answers SPEC names for ids: a first move onto an id held by a
//! record past its first status (a sowing, whose delivery is a first move), a message to an id from a field
//! that can name another record than the one assumed (a ring to the seat that isn't open), a first move
//! refused by its own guard on a fresh id (a wish, never applied), and an actual refusal beside an unresolved
//! target (a sowing refused, beside a ring to the absent id).

use super::{Known, Reader, Twin, sequence};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, InputFacts, InputKind, Instance, PendingRow, Renaming, RuleAt, RuleFacts,
    RuleKind, Taken,
};

const CALLER: usize = 0;
const SEAT: usize = 1;
const SEAT_ID: usize = 0;
const NEW_SEAT_ID: usize = 1;
const FIRST_STATUS: u8 = 1;
const PAST_FIRST_STATUS: u8 = 2;
const ANSWERED: u8 = 1;
pub const REFUSED: u8 = 2;
/// Past the instance's records: one absent id and one fresh id.
const IDS_PAST_THE_RECORDS: usize = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Record {
    /// 0 for a blank record, which is no record at all yet.
    pub status: u8,
    /// One more than the id this caller sent to, and 0 if it has not.
    pub calling: u8,
    /// Whether what it sent was a sowing and not a ring.
    pub sowing: bool,
    pub outcome: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Open(usize),
    Shut(usize),
    Wish(usize),
    Call { caller: usize, seat: usize },
    Sow { caller: usize, seat: usize },
    Ring(usize),
    Sprout(usize),
}

/// With `journal_only`, a send makes no claim about its seat.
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
            at_least: 0,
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
            action_inputs: vec![
                (0, NEW_SEAT_ID),
                (1, SEAT_ID),
                (2, NEW_SEAT_ID),
                (3, SEAT_ID),
                (4, SEAT_ID),
            ],
            actions: names(&["open", "shut", "wish", "call", "sow", "ring", "sprout"]),
            branches: names(&[
                "open",
                "open_refused",
                "shut",
                "shut_refused",
                "wish_refused",
                "call",
                "call_refused",
                "ring_answered",
                "ring_refused",
                "sprout",
                "sprout_refused",
            ]),
            inputs: vec![id("seat", false), id("new_seat", true)],
            rules: vec![
                rule("no_ring_is_refused", CALLER),
                rule("no_sprout_is_refused", CALLER),
                rule("answered_means_called", SEAT),
                rule("absent_id_is_never_called", CALLER),
                rule("fresh_id_stays_blank", SEAT),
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
        moves.extend(ids(NEW_SEAT_ID).map(Move::Wish));
        for caller in instance.slots_of(CALLER) {
            moves.extend(ids(SEAT_ID).map(|seat| Move::Call { caller, seat }));
            moves.extend(ids(SEAT_ID).map(|seat| Move::Sow { caller, seat }));
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &Vec<Record>, rows: &mut Vec<PendingRow<Move>>) {
        for (caller, record) in state.iter().enumerate() {
            if record.calling != 0 && record.outcome == 0 {
                rows.push(PendingRow {
                    follow_on: FollowOn::Queued {
                        from: caller as u64,
                        to: u64::from(record.calling) - 1,
                    },
                    position: 0,
                    held: false,
                    journal_only: self.journal_only.then(|| "a seat may be past taking this".to_string()),
                    delivers: if record.sowing {
                        Move::Sprout(caller)
                    } else {
                        Move::Ring(caller)
                    },
                });
            }
        }
    }

    fn step(&self, state: &Vec<Record>, one_move: &Move, taken: &mut Taken) -> Option<Vec<Record>> {
        let mut next = state.clone();
        match *one_move {
            Move::Open(id) => {
                if next.get(id)?.status != 0 {
                    taken.mark(1);
                    return None;
                }
                taken.mark(0);
                next.get_mut(id)?.status = FIRST_STATUS;
            }
            Move::Shut(id) => {
                if next.get(id)?.status != FIRST_STATUS {
                    taken.mark(3);
                    return None;
                }
                taken.mark(2);
                next.get_mut(id)?.status = PAST_FIRST_STATUS;
            }
            Move::Wish(_) => {
                taken.mark(4);
                return None;
            }
            Move::Call { caller, seat } | Move::Sow { caller, seat } => {
                if next.get(caller)?.calling != 0 {
                    taken.mark(6);
                    return None;
                }
                taken.mark(5);
                let record = next.get_mut(caller)?;
                record.calling = seat as u8 + 1;
                record.sowing = matches!(one_move, Move::Sow { .. });
            }
            Move::Ring(caller) => {
                let seat = usize::from(next.get(caller)?.calling.checked_sub(1)?);
                if next.get(seat)?.status == FIRST_STATUS {
                    taken.mark(7);
                    next.get_mut(caller)?.outcome = ANSWERED;
                } else {
                    taken.mark(8);
                    taken.refuse_send();
                    next.get_mut(caller)?.outcome = REFUSED;
                }
            }
            Move::Sprout(caller) => {
                let seat = usize::from(next.get(caller)?.calling.checked_sub(1)?);
                if next.get(seat)?.status == PAST_FIRST_STATUS {
                    taken.mark(10);
                    taken.refuse_send();
                    next.get_mut(caller)?.outcome = REFUSED;
                } else {
                    taken.mark(9);
                    next.get_mut(seat)?.status = FIRST_STATUS;
                    next.get_mut(caller)?.outcome = ANSWERED;
                }
            }
        }
        Some(next)
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Open(_) => 0,
            Move::Shut(_) => 1,
            Move::Wish(_) => 2,
            Move::Call { .. } => 3,
            Move::Sow { .. } => 4,
            Move::Ring(_) => 5,
            Move::Sprout(_) => 6,
        }
    }

    fn rule_at(&self, rule: usize, state: &Vec<Record>) -> RuleAt {
        let holds = match rule {
            0 => state.iter().all(|record| record.outcome != REFUSED || record.sowing),
            1 => state.iter().all(|record| record.outcome != REFUSED || !record.sowing),
            2 => state.iter().all(|record| record.outcome == 0 || record.calling != 0),
            // In a state of n slots the absent id is n - 2, so a send to it holds n - 1.
            3 => state
                .iter()
                .all(|record| usize::from(record.calling) != state.len() - 1),
            _ => !state.last().is_some_and(|fresh| fresh.status != 0),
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
                bytes.extend([record.status, calling, u8::from(record.sowing), record.outcome]);
            }
        }
    }

    fn decode(&self, bytes: &[u8]) -> Option<Vec<Record>> {
        let mut reader = Reader(bytes);
        let mut state = Vec::new();
        while !reader.is_done() {
            state.push(Record {
                status: reader.byte()?,
                calling: reader.byte()?,
                sowing: reader.flag()?,
                outcome: reader.byte()?,
            });
        }
        Some(state)
    }

    fn rename_move(&self, one_move: &Move, renaming: &Renaming) -> Move {
        match *one_move {
            Move::Open(id) => Move::Open(renaming.to(id)),
            Move::Shut(id) => Move::Shut(renaming.to(id)),
            Move::Wish(id) => Move::Wish(renaming.to(id)),
            Move::Call { caller, seat } => Move::Call {
                caller: renaming.to(caller),
                seat: renaming.to(seat),
            },
            Move::Sow { caller, seat } => Move::Sow {
                caller: renaming.to(caller),
                seat: renaming.to(seat),
            },
            Move::Ring(caller) => Move::Ring(renaming.to(caller)),
            Move::Sprout(caller) => Move::Sprout(renaming.to(caller)),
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
        let column = |name: &str, read: fn(&Record) -> String| format!("{name}={}", sequence(state.iter().map(read)));
        vec![
            column("status", |record| record.status.to_string()),
            column("calling", |record| record.calling.to_string()),
            column("sowing", |record| super::boolean(record.sowing)),
            column("outcome", |record| record.outcome.to_string()),
        ]
    }

    fn known(&self) -> Vec<(&'static str, Known)> {
        vec![
            ("no_ring_is_refused", Known::FalseAt(2)),
            ("no_sprout_is_refused", Known::FalseAt(4)),
            ("answered_means_called", Known::Holds),
            ("absent_id_is_never_called", Known::FalseAt(1)),
            ("fresh_id_stays_blank", Known::FalseAt(1)),
        ]
    }
}
