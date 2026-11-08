//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! One actor the machine can't run delays only its own timers (L2-053). Every delivery of its timer fails in the
//! real commit. Beside it, tickets on every node, one on the same node, are armed for the same time. On some
//! seeds every node restarts first, as v1's boot walk did before it retried a whole type over one bad record.
//! Each healthy ticket must still fire close to its time.
//!
//! The actor's rows still read: a real machine writes no row it can't read, and nothing else may write one here.
use super::tickets::{
    EXPIRY_MS, IDLE_MS, NODES, Tickets, Watching, fired_once, log_when_asked, moved, scripted, stopped,
};
use crate::Ending;
use temper_sim::{Failure, Options, Schedule, Sim, Step};

const BROKEN: &str = "broken";
const HEALTHY: [(u64, &str); 3] = [(1, "h1"), (2, "h2"), (3, "h3")];
/// From due to fired for a ticket with no bad neighbour, in the worst case with no fault: a dead
/// scanner's lease, the scans it missed and a load.
const MOST_LATE_MS: u64 = 5 * 60_000;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (1, BROKEN), "Doom")?;
    for (node, ticket) in HEALTHY {
        moved(sim, checks, seed, (node, ticket), "Hold")?;
    }
    let armed_ms = sim.world().elapsed_ms();
    if Schedule::stream(seed, "restart").choose(2) == 0 {
        for node in NODES {
            sim.apply(Step::Crash(node), checks)?;
        }
        for node in NODES {
            sim.apply(Step::Boot(node), checks)?;
        }
    }
    let due_ms = armed_ms + u64::try_from(EXPIRY_MS).unwrap_or(0);
    let until_ms = due_ms + MOST_LATE_MS;
    sim.pass(until_ms - armed_ms, &NODES, checks)?;
    for (_, ticket) in HEALTHY {
        if !checks.first_fire_ms.contains_key(ticket) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket} was due at {due_ms} ms beside an actor the machine can't run, and at {until_ms} ms had not fired"
                ),
            ));
        }
        let log = log_when_asked(sim, checks, seed, ticket)?;
        fired_once(sim, seed, ticket, &log)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
