//! covers = ["S-MODULE-11", "S-WORK-07"]
//! route = "dst"
//!
//! Under the seed's faults, crashes, partitions, clock skew and a far side that breaks its connections, nodes run every
//! calling module a committed move asks for. The destination does not honour keys, so a call sent twice would be a second
//! effect: each request it hears carries a key no other did, on every transition, however many times a crash made a node
//! run a module again from its first line, since a replay is handed back what its journal holds and never sends a
//! journaled call again (S-MODULE-11). No call past a run's most calls reaches it. Once the faults end, each run a move
//! asked has come to one final outcome, taken by the path its spec declares, and nothing is left pending.
use super::world::{ASKED_ONCE, ASKS_ONCE, COMES_TO_ITS_OUTCOME_WITHIN_MS, Going, Run, holds, int, order};
use crate::Ending;

const MOVES: u32 = 24;
const STEPS: usize = 4_000;

fn script(run: &mut Run) -> Going<()> {
    run.through_the_seeds_faults()?;
    // One more, with the faults over, so at least one run is known to go through.
    let last = order("last");
    run.ask(ASKS_ONCE, &last)?;
    run.until_outcomes(&last, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    holds(run.field_of(&last, "answer") == Some(int(ASKED_ONCE)), || {
        format!("the last run left {:?}", run.field_of(&last, "answer"))
    })?;
    let touched: Vec<String> = run.ledger.touched.iter().cloned().collect();
    let mut ended = 0_usize;
    for actor in &touched {
        run.read_through(actor)?;
        let asked = run.ledger.calls(actor)?.len();
        for call in run.until_outcomes(actor, asked, COMES_TO_ITS_OUTCOME_WITHIN_MS)? {
            holds(call.entry.is_some() && call.outcome.is_some(), || {
                format!("{actor}'s run of {} has no final outcome", call.module.as_str())
            })?;
            ended += 1;
        }
    }
    holds(ended > 0, || "no run came to its final outcome".to_owned())
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Run::under_faults(seed, MOVES, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = script(&mut run);
    run.finish(went)
}
