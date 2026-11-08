//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A timer's owner dies a moment before the wake for it goes out, with its lease still live, so the
//! scan's lookup names a node that is gone. On some seeds the scanner already has a connection to it, so
//! the wake leaves as a frame to a dead process and the sender hears of it only when the connection
//! breaks. On the others it asks for a connection that fails. Neither loses the entry: a later scan,
//! after the lease has run out, has another node take the actor over and run the timer.
use super::wake_scripted::{WATCHED_MS, Watch, knows_the_way, scan_at_the_minute, timer_set_on, up_to_the_minute};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use temper_sim::{Failure, Sim, Step};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let (mut sim, minute) = timer_set_on(OWNER, seed, checks)?;
    if seed.is_multiple_of(2) {
        knows_the_way(&mut sim, SCANNER, checks)?;
    }
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
    checks.connections_asked.clear();
    sim.apply(Step::Crash(OWNER), checks)?;
    scan_at_the_minute(&mut sim, SCANNER, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(WATCHED_MS, &[1, 3], checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if !checks.unloaded_from.contains(&OWNER) {
        Err("the actor never unloaded from its owner: nothing tested".to_owned())
    } else if !checks.reached_for(SCANNER, OWNER) {
        Err(format!(
            "no wake left node {SCANNER} for its owner, node {OWNER}, which had just died: nothing tested"
        ))
    } else if checks.fired_on.is_empty() {
        Err(format!(
            "the wake met a dead node and in {} ms nothing ran the timer: the entry was lost or never tried again",
            sim.world().elapsed_ms()
        ))
    } else if checks.fired_on.contains(&OWNER) {
        Err("the timer ran on the node that died".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
