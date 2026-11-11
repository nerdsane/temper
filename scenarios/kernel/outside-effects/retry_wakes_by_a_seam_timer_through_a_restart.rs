//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! A retry's backoff wakes by a seam timer, in the same transaction as the attempt's end (S-WORK-01), so it
//! survives every node stopping, and nothing polls and nothing else asks. It keeps its key across the restart.
use temper_egress::effects::KEY_HEADER;
use temper_kernel::effects::EffectOutcome;
use temper_sim::outside::{Answer, Turn};

use super::world::{Going, KEYED, REACHES_WITHIN_MS, Run, THIRTY_ONE_DAYS_MS, charge_target, done_answer, holds, pay};
use crate::Ending;

fn script(run: &mut Run) -> Going<()> {
    run.script(
        KEYED,
        &charge_target(),
        vec![Turn::Answer(Answer::plain(503, "")), Turn::Answer(done_answer())],
    );
    run.ask(&pay(KEYED), "p1")?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || "the first attempt's end was never journaled".to_owned(),
        |run| run.effect("p1").is_some_and(|fold| !fold.ended.is_empty()),
    )?;
    let still_waiting = run
        .effect("p1")
        .is_some_and(|fold| fold.started.len() == fold.ended.len());
    if still_waiting {
        let holder = run.ledger.holder("p1");
        let world = run.sim.world();
        let nodes = world.nodes();
        let timers = nodes
            .iter()
            .find(|node| Some(node.id()) == holder)
            .map(|node| node.timers("p1"));
        let set = matches!(&timers, Some(Ok(Some(names))) if !names.is_empty());
        holds(set, || {
            format!("a retry waits behind a seam timer, and its holder has {timers:?}")
        })?;
        run.restart_every_node()?;
    }
    let fold = run.until_outcome("p1", THIRTY_ONE_DAYS_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("after every node restarted, the effect came to {:?}", fold.outcome)
    })?;
    let heard = run.heard(KEYED, &charge_target());
    let key = [fold.asked.key.as_str()];
    holds(heard.iter().all(|one| one.header(KEY_HEADER) == key), || {
        format!("a retry across a restart did not keep {}", fold.asked.key)
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
