//! `checks/48-explorer-small` (S-VERIFY-04): the production search on one small system, in the workspace's own
//! profile, where every other run of the explorer is a release build. The script builds this file alone, as a
//! program.
//!
//! The system asks once, and what the kernel owes it either answers or goes round for ever. One step delivers a
//! journal-only send its receiver refuses. One branch is never taken. Each is what the report has to say, worked
//! out by hand here.

use std::process::ExitCode;

use temper_check::explorer::liveness::search_liveness;
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::search::{SearchLimits, Shortcut, search};
use temper_check::explorer::store::{Inserted, StateStore};
use temper_ir::limits::{BYTES_PER_EXPLORED_STATE, Count, Levels};
use temper_step::explore::{
    AppFacts, ExploreStep, FollowOn, Instance, PendingRow, Renaming, RuleAt, RuleFacts, RuleKind, Taken,
};

const QUIET: u32 = 0;
const ASKED: u32 = 1;
const ANSWERED: u32 = 2;
const AGAIN: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Ask,
    Answer,
    Retry,
    Back,
    Deliver,
}

/// `retries` says whether what the kernel owes an asked state is another try, for ever, and not an answer.
struct Asking {
    retries: bool,
}

impl ExploreStep for Asking {
    type State = u32;
    type Move = Move;
    type Value = i64;

    fn facts(&self) -> AppFacts<i64> {
        AppFacts {
            record_types: Vec::new(),
            messages: Vec::new(),
            actions: vec!["ask".to_string(), "answer".to_string(), "retry".to_string(), "deliver".to_string()],
            action_inputs: Vec::new(),
            branches: vec!["asked".to_string(), "answered".to_string(), "never".to_string()],
            inputs: Vec::new(),
            rules: vec![RuleFacts {
                name: "asked_is_answered".to_string(),
                kind: RuleKind::Liveness,
                mentions: Vec::new(),
                compares: Vec::new(),
                at_least: 0,
            }],
        }
    }

    fn start(&self, _: &Instance<i64>) -> Vec<u32> {
        vec![QUIET]
    }

    fn app_moves(&self, _: &Instance<i64>, state: &u32, moves: &mut Vec<Move>) {
        if *state == QUIET {
            moves.push(Move::Ask);
        }
    }

    fn pending(&self, _: &Instance<Self::Value>, state: &u32, rows: &mut Vec<PendingRow<Move>>) {
        let row = |delivers: Move, journal_only: Option<String>| PendingRow {
            follow_on: FollowOn::Timer,
            position: 0,
            held: false,
            journal_only,
            delivers,
        };
        match *state {
            ASKED if self.retries => rows.push(row(Move::Retry, None)),
            ASKED => rows.push(row(Move::Answer, None)),
            AGAIN => rows.push(row(Move::Back, None)),
            ANSWERED => rows.push(row(Move::Deliver, Some("the receiver may be past taking this".to_string()))),
            _ => {}
        }
    }

    fn step(&self, state: &u32, one_move: &Move, taken: &mut Taken) -> Option<u32> {
        match (*state, one_move) {
            (QUIET, Move::Ask) => {
                taken.mark(0);
                Some(ASKED)
            }
            (ASKED, Move::Answer) => {
                taken.mark(1);
                Some(ANSWERED)
            }
            (ASKED, Move::Retry) => Some(AGAIN),
            (AGAIN, Move::Back) => Some(ASKED),
            (ANSWERED, Move::Deliver) => {
                taken.refuse_send();
                Some(ANSWERED)
            }
            _ => None,
        }
    }

    fn action_of(&self, one_move: &Move) -> usize {
        match one_move {
            Move::Ask => 0,
            Move::Answer => 1,
            Move::Retry | Move::Back => 2,
            Move::Deliver => 3,
        }
    }

    fn rule_at(&self, _: usize, state: &u32) -> RuleAt {
        match *state {
            ASKED | AGAIN => RuleAt::Waiting,
            ANSWERED => RuleAt::Answered,
            _ => RuleAt::Holds,
        }
    }

    fn encode(&self, state: &u32, _: &Renaming, bytes: &mut Vec<u8>) {
        bytes.extend(state.to_le_bytes());
    }

    fn decode(&self, bytes: &[u8]) -> Option<u32> {
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn rename_move(&self, one_move: &Move, _: &Renaming) -> Move {
        *one_move
    }
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    the_store(&mut broken);
    searches(&mut broken);
    if broken.is_empty() {
        println!("explorer-small: ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("explorer-small: {line}");
    }
    ExitCode::FAILURE
}

/// The store holds what went in and counts its bytes, and a state seen again spends nothing.
fn the_store(broken: &mut Vec<String>) {
    let mut store = StateStore::default();
    if !store.is_empty() || store.len() != 0 {
        broken.push("a store with nothing in it says it holds something".to_string());
    }
    let bytes = 7_u64.to_le_bytes();
    if store.insert(&bytes, None, 0) != Inserted::New(0) {
        broken.push("the first state is not new".to_string());
    }
    let holding_one = store.stored_bytes();
    if store.is_empty() || holding_one < 8 {
        broken.push(format!("a store with one state of 8 bytes holds {holding_one} bytes"));
    }
    if store.insert(&bytes, None, 0) != Inserted::Seen(0) || store.stored_bytes() != holding_one {
        broken.push("a state seen again was stored again".to_string());
    }
}

fn searches(broken: &mut Vec<String>) {
    let limits = SearchLimits {
        max_depth: Levels(u64::MAX),
        max_states: Count(u64::MAX),
        states_budget: BudgetKind::StatesPerRule,
        bytes_per_state: BYTES_PER_EXPLORED_STATE.value(),
    };
    let instance = Instance {
        records: Vec::new(),
        inputs: Vec::new(),
    };

    let answered = search_liveness(&Asking { retries: false }, &instance, 0, &limits).report;
    if answered.ending != Ending::Exhausted || answered.states != 3 {
        broken.push(format!(
            "where an asked state is owed its answer the rule holds over 3 states, and it says {:?} over {}",
            answered.ending, answered.states
        ));
    }
    if answered.stored_bytes == 0 {
        broken.push("a search that stored states counted none".to_string());
    }
    if answered.never_taken != ["never"] {
        broken.push(format!("the branch never taken is `never`, and it says {:?}", answered.never_taken));
    }
    if answered.never_enabled != ["retry"] {
        broken.push(format!("the action never enabled is `retry`, and it says {:?}", answered.never_enabled));
    }
    if answered.refused_sends.len() != 1
        || answered.refused_sends.iter().any(|refused| {
            refused.journal_only.is_none() || refused.run.moves != [Move::Ask, Move::Answer, Move::Deliver]
        })
    {
        broken.push(format!("one send is refused, after ask and answer, and it says {:?}", answered.refused_sends));
    }

    let going_round = search_liveness(&Asking { retries: true }, &instance, 0, &limits).report;
    match &going_round.ending {
        Ending::NeverAnswered(run) if run.to_cycle == [Move::Ask] && run.cycle == [Move::Retry, Move::Back] => {}
        other => broken.push(format!("a fair run round and round is never answered, and it says {other:?}")),
    }

    let stopped = SearchLimits {
        max_depth: Levels(1),
        ..limits
    };
    let at_the_bound = search(&Asking { retries: true }, &instance, None, Shortcut::None, &stopped).report;
    if at_the_bound.ending != Ending::HitDepthBound {
        broken.push(format!("a search one level deep stops at its bound, and it says {:?}", at_the_bound.ending));
    }
}
