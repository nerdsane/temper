//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A pure module touches nothing outside, so a call whose node dies with its outcome not yet journaled runs again, in a fresh
//! instance, on whichever node holds its actor by then, with nothing else asking. It ends in one outcome, never none and never
//! two, and its record moves once (S-WORK-01, S-WORK-09).
use temper_kernel::module_call::ModuleEnded;

use super::world::{COMES_TO_ITS_OUTCOME_WITHIN_MS, DOUBLES, Going, Run, ask, holds, int, order, scripted};
use crate::Ending;

/// Past any lease the holder had, and any wake-up behind pending work.
const NEXT_HOLDER_WITHIN_MS: u64 = 10 * 60_000;

fn script(run: &mut Run) -> Going<()> {
    let record = order("cut-off");
    run.ask_with(&ask(DOUBLES), &record, vec![("amount".to_owned(), int(21))])?;
    // Each transition can move a node's work along, so the holder goes in the same breath its call has run.
    let of_it = record.clone();
    run.pass_until(
        COMES_TO_ITS_OUTCOME_WITHIN_MS,
        || "no node ran the call a move asked for".to_owned(),
        move |run| run.runs().iter().any(|one| one.actor == of_it),
    )?;
    run.lose_holder(&record)?;
    let calls = run.until_outcomes(&record, 1, NEXT_HOLDER_WITHIN_MS)?;
    let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
    holds(calls.len() == 1, || format!("one move asked {} calls", calls.len()))?;
    holds(entry.ended == ModuleEnded::Answered(Some(int(42))), || {
        format!("the call came to {:?}", entry.ended)
    })?;
    holds(run.field_of(&record, "answer") == Some(int(42)), || {
        format!("the record holds {:?}", run.field_of(&record, "answer"))
    })
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
