//! covers = ["S-COMMIT-05"]
//! route = "dst"
//!
//! Replay folds what a commit stored of a module's answer or its failure, and never runs the module (S-COMMIT-05). Once a call
//! has its outcome, a holder lost, every node stopping and the time an actor stays unloaded run nothing again, add nothing to
//! the log, and leave the record as its answer left it.
use super::world::{COMES_TO_ITS_OUTCOME_WITHIN_MS, DOUBLES, Going, Run, TRAPS, ask, holds, int, order, scripted};
use crate::Ending;

const IDLE_MS: u64 = 600_000;

fn script(run: &mut Run) -> Going<()> {
    let (answered, failed) = (order("answered"), order("failed"));
    run.ask_of(&ask(DOUBLES), &answered, 21)?;
    run.ask_of(&ask(TRAPS), &failed, 21)?;
    run.until_outcomes(&answered, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    run.until_outcomes(&failed, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let ran_of = |run: &Run| {
        let ran = run.runs();
        ran.iter()
            .filter(|one| one.actor == answered || one.actor == failed)
            .count()
    };
    let ran = ran_of(run);
    holds(ran >= 2, || format!("two calls came to an outcome, and {ran} ran"))?;
    let logs = (run.ledger.log(&answered).len(), run.ledger.log(&failed).len());

    run.lose_holder(&answered)?;
    run.pass(COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    run.restart_every_node()?;
    run.pass(IDLE_MS)?;
    run.read_through(&answered)?;
    run.read_through(&failed)?;

    let again = ran_of(run);
    holds(again == ran, || {
        format!("a call with a stored outcome ran {} more times", again - ran)
    })?;
    let after = (run.ledger.log(&answered).len(), run.ledger.log(&failed).len());
    holds(after == logs, || {
        format!("a replay took logs of {logs:?} commits to {after:?}")
    })?;
    holds(run.status_of(&answered).as_deref() == Some("Answered"), || {
        format!("after the restarts its record stands {:?}", run.status_of(&answered))
    })?;
    holds(run.field_of(&answered, "answer") == Some(int(42)), || {
        format!("after the restarts it holds {:?}", run.field_of(&answered, "answer"))
    })?;
    holds(run.status_of(&failed).as_deref() == Some("Failed"), || {
        format!("after the restarts its record stands {:?}", run.status_of(&failed))
    })
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
