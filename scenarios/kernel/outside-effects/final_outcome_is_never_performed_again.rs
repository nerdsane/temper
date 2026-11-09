//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! The final outcome is journaled with the declared move it feeds, so replay folds it and never performs the
//! call again. A caller's retry under the same key doesn't re-run the effect (L2-060, L2-065), nor does a
//! holder lost, or every node stopping, or the time an actor stays unloaded.
use temper_kernel::effects::EffectOutcome;

use super::world::{Going, KEYED, REACHES_WITHIN_MS, Run, holds, pay};
use crate::Ending;

const CALLERS_KEY: &str = "the-one-payment";
const IDLE_MS: u64 = 600_000;

fn script(run: &mut Run) -> Going<()> {
    run.ask_under(&pay(KEYED), "p1", CALLERS_KEY)?;
    let fold = run.until_outcome("p1", REACHES_WITHIN_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("the effect came to {:?}", fold.outcome)
    })?;
    let heard = run.heard_at(KEYED).len();
    holds(heard == 1, || format!("one attempt went out as {heard} requests"))?;
    let log = run.ledger.log("p1").len();
    run.send_only(&pay(KEYED), "p1", CALLERS_KEY)?;
    run.pass(REACHES_WITHIN_MS)?;
    run.lose_holder("p1")?;
    run.pass(REACHES_WITHIN_MS)?;
    run.restart_every_node()?;
    run.pass(IDLE_MS)?;
    run.jump(IDLE_MS, IDLE_MS)?;
    let again = run.heard_at(KEYED).len();
    holds(again == heard, || {
        format!("a call with a journaled outcome went out {} more times", again - heard)
    })?;
    run.log_read_through("p1")?;
    let after = run.ledger.log("p1").len();
    holds(after == log, || {
        format!("a retry and a replay took a log of {log} commits to {after}")
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
