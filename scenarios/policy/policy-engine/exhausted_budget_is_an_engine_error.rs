//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! ARN-467: an exhausted budget ends the move with a typed engine error, under a permit that matches and under a
//! forbid that matches, and it is neither a permit nor a policy refusal. On a tight budget a small request is decided
//! and a long one is not, and the same long request on the app's whole budget is decided. So the budget is what
//! stopped it, and a door that errors on everything fails too.
use super::judge::{Ends, run_moves, shuffled};
use super::ledger::{
    ITEMS_PAST_TIGHT, ITEMS_SMALL, LOAD, LOAD_BANNED, LedgerApp, SMALL, TightApp, UNDER_THE_LINE, open, with_items,
};
use crate::Ending;
use crate::workload::folded;
use temper_sim::{Options, Schedule};

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "exhausted_budget_is_an_engine_error");
    let opens = [open(SMALL, UNDER_THE_LINE)];
    let on_tight = vec![
        with_items(LOAD, SMALL, ITEMS_SMALL, Ends::Applied),
        with_items(LOAD_BANNED, SMALL, ITEMS_SMALL, Ends::PolicyRefused),
        with_items(LOAD, SMALL, ITEMS_PAST_TIGHT, Ends::EngineError),
        with_items(LOAD_BANNED, SMALL, ITEMS_PAST_TIGHT, Ends::EngineError),
    ];
    let walk = shuffled(on_tight.clone(), &mut rng);
    let tight = run_moves::<TightApp>(seed, Options::default(), &opens, on_tight, &walk);
    if tight.failed.is_some() {
        return tight;
    }
    let on_the_whole = vec![
        with_items(LOAD, SMALL, ITEMS_PAST_TIGHT, Ends::Applied),
        with_items(LOAD_BANNED, SMALL, ITEMS_PAST_TIGHT, Ends::PolicyRefused),
    ];
    let walk = shuffled(on_the_whole.clone(), &mut rng);
    let whole = run_moves::<LedgerApp>(seed, Options::default(), &opens, on_the_whole, &walk);
    Ending {
        trace: folded(&[tight.trace, whole.trace.clone()]),
        failed: whole.failed,
    }
}
