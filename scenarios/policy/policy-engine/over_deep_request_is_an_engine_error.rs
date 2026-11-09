//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! An over-deep request that a permit would allow must end as an engine error, and so must one a forbid would stop:
//! deep past what a policy request may nest, and deep past that up to what a request's form can hold. A shallow one
//! beside it is decided, so the depth is what stopped it.
use super::judge::{Ends, run_moves, shuffled};
use super::ledger::{
    BANNED_OVER, BANNED_SHALLOW, INGEST_DEEPEST, INGEST_OVER, INGEST_SHALLOW, LedgerApp, SMALL, UNDER_THE_LINE, open,
    with_nesting,
};
use crate::Ending;
use temper_sim::{Options, Schedule};

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "over_deep_request_is_an_engine_error");
    let moves = vec![
        with_nesting(INGEST_SHALLOW, SMALL, Ends::Applied),
        with_nesting(BANNED_SHALLOW, SMALL, Ends::PolicyRefused),
        with_nesting(INGEST_OVER, SMALL, Ends::EngineError),
        with_nesting(BANNED_OVER, SMALL, Ends::EngineError),
        with_nesting(INGEST_DEEPEST, SMALL, Ends::EngineError),
    ];
    let opens = [open(SMALL, UNDER_THE_LINE)];
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<LedgerApp>(seed, Options::default(), &opens, moves, &walk)
}
