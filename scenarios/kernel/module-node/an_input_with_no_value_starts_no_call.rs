//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A contract declares two inputs, and a move gives its module one. The kernel starts no call, and records a typed refusal that
//! names the input, down its declared path (S-MODULE-04). No instance runs and nothing is charged. With both given, the same
//! module runs and answers from exactly them.
use temper_ir::limits::Count;
use temper_kernel::module_call::{InputRefused, InputRefusedFor, ModuleEnded};

use super::world::{
    ADD_BOTH, ADD_ONE, ADDS, CALL_REFUSED, COMES_TO_ITS_OUTCOME_WITHIN_MS, Going, Run, SECOND, TOOK_ANSWER, holds, int,
    name, order, scripted,
};
use crate::Ending;

fn script(run: &mut Run) -> Going<()> {
    let short = order("short");
    run.ask_with(ADD_ONE, &short, vec![])?;
    let calls = run.until_outcomes(&short, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
    let wanted = ModuleEnded::Refused(InputRefused {
        module: name(ADDS),
        input: name(SECOND),
        why: InputRefusedFor::NoValue,
    });
    holds(entry.ended == wanted, || {
        format!("a call short of an input came to {:?}", entry.ended)
    })?;
    holds(entry.instructions == Count(0), || {
        format!("a call that never started is charged {:?}", entry.instructions)
    })?;
    holds(calls[0].outcome == Some((CALL_REFUSED.to_owned(), false)), || {
        format!(
            "a refused call took {:?}, and its path is {CALL_REFUSED}",
            calls[0].outcome
        )
    })?;
    let ran = run.runs();
    holds(!ran.iter().any(|one| one.ran && one.actor == short), || {
        format!("a call short of an input ran: {ran:?}")
    })?;

    let whole = order("whole");
    run.ask_with(ADD_BOTH, &whole, vec![])?;
    let calls = run.until_outcomes(&whole, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
    holds(entry.ended == ModuleEnded::Answered(Some(int(42))), || {
        format!("a call with both inputs came to {:?}", entry.ended)
    })?;
    holds(calls[0].outcome == Some((TOOK_ANSWER.to_owned(), false)), || {
        format!("its answer took {:?}", calls[0].outcome)
    })
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
