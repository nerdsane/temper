//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A module with a static counter, a global and a sentinel answers as a fresh instance on every call, on one record and on
//! others, whichever node holds them, with the holder lost in between (S-MODULE-05). The same call runs the same instructions on
//! every node, since that is the unit its app is charged in (S-MODULE-09).
use temper_ir::limits::Count;
use temper_kernel::module_call::ModuleEnded;

use super::world::{COMES_TO_ITS_OUTCOME_WITHIN_MS, COUNTS, Going, Run, again, ask, holds, int, order, scripted};
use crate::Ending;

const CALLS: usize = 4;
/// What a fresh instance answers: 42 * 1000 + 1 * 10 + 1.
const FRESH: i64 = 42_011;

fn script(run: &mut Run) -> Going<()> {
    let record = order("counted");
    let mut charged: Option<Count> = None;
    for call in 0..CALLS {
        let action = if call == 0 { ask(COUNTS) } else { again(COUNTS) };
        run.ask_of(&action, &record, 1)?;
        let calls = run.until_outcomes(&record, call + 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
        let entry = calls[call].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
        holds(entry.ended == ModuleEnded::Answered(Some(int(FRESH))), || {
            format!("call {call} of a fresh instance came to {:?}", entry.ended)
        })?;
        holds(charged.is_none_or(|first| first == entry.instructions), || {
            format!("one call ran {charged:?} and then {:?}", entry.instructions)
        })?;
        charged = Some(entry.instructions);
        run.lose_holder(&record)?;
        run.read_through(&record)?;
    }
    let beside = order("beside");
    run.ask_of(&ask(COUNTS), &beside, 1)?;
    let calls = run.until_outcomes(&beside, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
    holds(charged == Some(entry.instructions), || {
        format!(
            "one call ran {charged:?}, and on another record {:?}",
            entry.instructions
        )
    })
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
