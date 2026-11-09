//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! An outside effect is performed only after its move's commit is confirmed. The bucket takes none of a commit's
//! files while a move commits on its holder and every node's outside work gets its turns, and then that holder
//! is lost with its disk, so the move never happened: no one may have heard of it (L2-145's shape, calls that
//! leave before the commit). A move that does get confirmed then reaches its far side, with nothing else asking.
//!
//! Only the commit's files are held off. The commit that asks an effect sets its actor's wake-up too (S-WORK-01),
//! and the runtime holds that commit until the wake entry's own request lands, so holding that off as well would
//! stop the move on any machine.
use temper_sim::{IoId, Step};

use super::world::{KEYED, OPEN, REACHES_WITHIN_MS, Run, more, pay};
use crate::Ending;

/// Far more turns than a whole call through the door takes.
const TURNS_WHILE_UNCONFIRMED: usize = 400;

fn script(run: &mut Run) -> super::world::Going<()> {
    run.ask(OPEN, "never")?;
    let body = run.send_only(&more(KEYED), "never", "never-key")?;
    let finished = {
        let wanted = body.clone();
        run.sim.drive(
            &mut run.ledger,
            |step| !matches!(step, Step::Apply(IoId::Storage(_))),
            |_| false,
        )?;
        run.has_finished(&wanted)
    };
    super::world::holds(finished, || {
        "the script's move never ended its transaction with its commit's files held off".to_owned()
    })?;
    for _ in 0..TURNS_WHILE_UNCONFIRMED {
        run.sim.drive(
            &mut run.ledger,
            |step| !matches!(step, Step::Apply(IoId::Storage(_))),
            |_| false,
        )?;
        run.give_turns(1)?;
    }
    super::world::holds(run.outside.heard().is_empty(), || {
        format!(
            "{} requests were heard while the move asking them was not confirmed",
            run.outside.heard().len()
        )
    })?;
    run.lose_holder("never")?;
    run.pass(30_000)?;
    run.ask(&pay(KEYED), "confirmed")?;
    run.until_heard(KEYED, 1, REACHES_WITHIN_MS)
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
