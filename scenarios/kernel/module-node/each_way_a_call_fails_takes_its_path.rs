//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! Each way a call fails, S-MODULE-09's defects among them: a trap, a loop only the instruction limit stops, memory grown
//! without end, initial memory over its limit, and an answer not of its contract's type. Each ends as a journaled failed call
//! whose answer is never used, charged for what it ran, and takes its declared path, leaving what is committed standing, and
//! the same record works again under a sound module. A module with no answer moves nothing, and is journaled all the same.
use temper_ir::limits::Count;
use temper_kernel::module_call::{FailedCall, ModuleEnded};

use super::world::{
    ALLOCATES, ANSWERS_NOTHING, ANSWERS_WRONGLY, CALL_FAILED, COMES_TO_ITS_OUTCOME_WITHIN_MS, DOUBLES, Going, LOOPS,
    Run, SOME_INSTRUCTIONS, STARTS_TOO_BIG, TOOK_ANSWER, TRAPS, again, ask, holds, int, order, scripted,
};
use crate::Ending;

fn script(run: &mut Run) -> Going<()> {
    let failing = [
        (TRAPS, FailedCall::Trapped),
        (LOOPS, FailedCall::OutOfInstructions),
        (ALLOCATES, FailedCall::OverMemory),
        (STARTS_TOO_BIG, FailedCall::OverMemory),
        (ANSWERS_WRONGLY, FailedCall::AnswerDidNotDecode),
    ];
    for (at, (module, how)) in failing.into_iter().enumerate() {
        let record = order(&format!("failing-{at}"));
        run.ask_of(&ask(module), &record, 7)?;
        let calls = run.until_outcomes(&record, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
        let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
        holds(entry.ended == ModuleEnded::Failed(how), || {
            format!("{module}'s call came to {:?}, and it fails as {how:?}", entry.ended)
        })?;
        holds(calls[0].outcome == Some((CALL_FAILED.to_owned(), false)), || {
            format!(
                "{module}'s failure took {:?}, and its path is {CALL_FAILED}",
                calls[0].outcome
            )
        })?;
        holds(run.status_of(&record).as_deref() == Some("Failed"), || {
            format!("{module} failed, and its record stands {:?}", run.status_of(&record))
        })?;
        // What it ran is charged, and its limit is what stopped it.
        if module == LOOPS {
            holds(entry.instructions >= Count(SOME_INSTRUCTIONS), || {
                format!(
                    "a loop stopped by its limit of {SOME_INSTRUCTIONS} is charged {:?}",
                    entry.instructions
                )
            })?;
        }

        // What it left stands, and a sound call on the same record works.
        run.ask_of(&again(DOUBLES), &record, 8)?;
        let calls = run.until_outcomes(&record, 2, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
        let sound = calls[1].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
        holds(sound.ended == ModuleEnded::Answered(Some(int(16))), || {
            format!("after {module} failed, a sound call came to {:?}", sound.ended)
        })?;
        holds(calls[1].outcome == Some((TOOK_ANSWER.to_owned(), false)), || {
            format!("a sound answer took {:?}", calls[1].outcome)
        })?;
        holds(run.field_of(&record, "answer") == Some(int(16)), || {
            format!("the record holds {:?}", run.field_of(&record, "answer"))
        })?;
    }

    let silent = order("silent");
    run.ask_of(&ask(ANSWERS_NOTHING), &silent, 7)?;
    let calls = run.until_outcomes(&silent, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let entry = calls[0].entry.clone().ok_or_else(|| "no outcome".to_owned())?;
    holds(entry.ended == ModuleEnded::Answered(None), || {
        format!("a module with no answer came to {:?}", entry.ended)
    })?;
    holds(run.status_of(&silent).as_deref() == Some("Asked"), || {
        format!(
            "a module with no answer moved its record to {:?}",
            run.status_of(&silent)
        )
    })
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
