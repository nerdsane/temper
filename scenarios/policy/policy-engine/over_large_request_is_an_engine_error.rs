//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! Evaluation runs on size-bounded input. A request past the most values a policy request may hold ends the move
//! with a typed engine error, under a permit that matches and under a forbid that matches, and a small one beside it
//! is still decided.
use super::judge::{Ends, run_moves, shuffled};
use super::ledger::{ITEMS_SMALL, LOAD, LOAD_BANNED, LedgerApp, SMALL, UNDER_THE_LINE, open, with_items};
use crate::Ending;
use temper_ir::limits::POLICY_REQUEST_VALUES;
use temper_sim::{Options, Schedule};

/// How much likelier a small request is than an over-large one, under faults. A run carries each one's whole form.
const SMALL_TO_ONE: usize = 8;

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "over_large_request_is_an_engine_error");
    let over = usize::try_from(POLICY_REQUEST_VALUES.value().0)
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    let walk = vec![
        with_items(LOAD, SMALL, ITEMS_SMALL, Ends::Applied),
        with_items(LOAD_BANNED, SMALL, ITEMS_SMALL, Ends::PolicyRefused),
        with_items(LOAD, SMALL, over, Ends::EngineError),
        with_items(LOAD_BANNED, SMALL, over, Ends::EngineError),
    ];
    let mut moves = walk.clone();
    for _ in 0..SMALL_TO_ONE {
        moves.extend_from_slice(&walk[..2]);
    }
    let opens = [open(SMALL, UNDER_THE_LINE)];
    let walk = shuffled(walk, &mut rng);
    run_moves::<LedgerApp>(seed, Options::default(), &opens, moves, &walk)
}
