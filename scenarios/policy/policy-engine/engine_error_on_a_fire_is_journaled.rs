//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! An engine error ends a follow-on as it ends a request's move: the fire's commit row holds the typed engine error
//! and no record, where one the policy refuses holds the refusal and one it permits holds its record.
use super::judge::{Ends, Fires, run_fires};
use super::ledger::{
    LedgerApp, PAST_THE_LINE, PEEK, SPEND, UNDER_THE_LINE, look, open, past_the_evaluator, plain, with_number,
};
use crate::Ending;
use temper_sim::Schedule;

const CLEAN: &str = "fire-clean";
const FORBIDDEN: &str = "fire-forbidden";
const POISONED: &str = "fire-poisoned";

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "engine_error_on_a_fire_is_journaled");
    let plan = Fires {
        opens: [CLEAN, FORBIDDEN, POISONED]
            .map(|account| open(account, UNDER_THE_LINE))
            .to_vec(),
        fires: vec![
            with_number(SPEND, CLEAN, UNDER_THE_LINE, Ends::Applied),
            with_number(SPEND, FORBIDDEN, PAST_THE_LINE, Ends::PolicyRefused),
            with_number(SPEND, POISONED, past_the_evaluator(&mut rng), Ends::EngineError),
        ],
        asked: vec![plain(PEEK, CLEAN, Ends::Applied)],
        looks: [CLEAN, FORBIDDEN, POISONED].map(look).to_vec(),
    };
    run_fires::<LedgerApp>(seed, &plan)
}
