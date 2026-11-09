//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! Restarts drop no timer (L2-041) and a boot needs no one to re-arm any (L2-047). Tickets are armed, one of them
//! under a log long enough that the runtime has stored a snapshot past its first, so a restore goes through it,
//! and every node dies at once. Some seeds bring them back before the timers are due and others after. Then the
//! nodes run under the seed's faults with no request at all, and every timer must fire.
use super::tickets::{
    IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, faults_here, fired_once, log_when_asked, moved, scripted, settle,
    stopped, watch,
};
use crate::Ending;
use temper_sim::{Failure, Options, Schedule, Sim, Step};

const TICKETS: [(u64, &str); 3] = [(1, "r1"), (2, "r2"), (3, "r3")];
const LONG: &str = "long";
/// More files than a holder stores between snapshots.
const MOVES_ON_THE_LONG_LOG: u64 = 20;
/// How long every node stays down: from before anything is due to after everything is.
const DOWN_MS: [u64; 3] = [1_000, 10_000, 90_000];

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for (node, ticket) in TICKETS {
        moved(sim, checks, seed, (node, ticket), "Hold")?;
    }
    moved(sim, checks, seed, (1, LONG), "Hold")?;
    for _ in 0..MOVES_ON_THE_LONG_LOG {
        moved(sim, checks, seed, (1, LONG), "Note")?;
    }
    let files = sim.world().stored_files(LONG);
    if files.iter().filter(|file| file.snapshot).count() < 2 {
        return Err(stopped(
            sim,
            seed,
            format!("{LONG} stored no snapshot past its first: nothing tested, in {files:?}"),
        ));
    }
    for node in NODES {
        sim.apply(Step::Crash(node), checks)?;
    }
    let down = DOWN_MS[Schedule::stream(seed, "down").choose(DOWN_MS.len())];
    sim.apply(Step::Advance(down), checks)?;
    for node in NODES {
        sim.apply(Step::Boot(node), checks)?;
    }
    sim.run(checks)?;
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    let tickets = TICKETS.iter().map(|(_, ticket)| *ticket).chain([LONG]);
    for ticket in tickets {
        if !checks.first_fire_ms.contains_key(ticket) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket} was armed, every node restarted, and in {} ms with no request it had not fired",
                    sim.world().elapsed_ms()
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
        idle_ms: IDLE_MS,
        faults: faults_here(),
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
