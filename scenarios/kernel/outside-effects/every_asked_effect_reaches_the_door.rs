//! covers = ["S-DOOR-12", "S-WORK-07"]
//! route = "dst"
//!
//! Every outside effect a committed move asks for reaches the door at least once and ends in a journaled outcome,
//! under the seed's faults, crashes, partitions and clock skew, and with the far side's own failures on. The rules
//! on every log and every request heard hold on every transition, and once the faults end, what was heard is
//! judged by the logs that lasted: no call for a move that never happened, and none without its start.
use temper_sim::outside::Turn;

use super::world::{BARE, Going, KEYED, ONCE, QUERIED, Run, charge_target, done_answer, holds, pay, status_target};
use crate::Ending;

const MOVES: u32 = 24;
const STEPS: usize = 4_000;

fn script(run: &mut Run) -> Going<()> {
    run.script(
        QUERIED,
        &charge_target(),
        vec![Turn::Break, Turn::Answer(done_answer())],
    );
    run.script(QUERIED, &status_target(), vec![Turn::Answer(done_answer())]);
    run.sim.run(&mut run.ledger)?;
    run.sim.quiet(&mut run.ledger)?;
    run.outside.end_seeded_faults();
    for destination in [KEYED, QUERIED, BARE, ONCE] {
        run.ask(&pay(destination), &format!("last_{destination}"))?;
    }
    run.pass_until(
        super::world::REACHES_WITHIN_MS,
        || "an effect a confirmed move asked for, with the faults over, did not reach its door".to_owned(),
        |run| {
            [KEYED, QUERIED, BARE, ONCE]
                .into_iter()
                .all(|destination| !run.heard_at(destination).is_empty())
        },
    )?;
    holds(!run.effects(&format!("last_{KEYED}"))?.is_empty(), || {
        "a commit of a move that asks an effect stores no effect".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Run::under_faults(seed, MOVES, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = script(&mut run);
    run.finish(went)
}
