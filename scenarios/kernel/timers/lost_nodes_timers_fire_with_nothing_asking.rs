//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! Node 1 holds tickets with timers armed, and is lost with its disk for good. Nothing asks for them again. Another
//! node must take them over and fire each one, under the seed's faults. Some seeds lose it with the tickets
//! still loaded and others once they have unloaded. The fire is read from the log, since the node that took it over
//! can be lost before any view of it is read: from before anyone asked, and committed too late to be the lost node's
//! even on a clock as far ahead as one can stand.
use super::real_log::log_from_before_asking;
use super::tickets::{
    IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, faults_here, fired_once, is_fire, moved, scripted, settle, stopped,
    watch,
};
use crate::Ending;
use temper_ir::values::{Int, Time};
use temper_sim::{Failure, Options, Schedule, Sim, Step, WIDEST_SKEW_MS};

const TICKETS: [&str; 3] = ["l1", "l2", "l3"];
const LOST: u64 = 1;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for ticket in TICKETS {
        moved(sim, checks, seed, (LOST, ticket), "Hold")?;
    }
    if Schedule::stream(seed, "unload first").choose(2) == 0 {
        sim.pass(4 * IDLE_MS, &NODES, checks)?;
    }
    let past_the_lost_node = sim.world().elapsed_ms().saturating_add(WIDEST_SKEW_MS);
    let past_the_lost_node = Time(Int::from_i128(i128::from(past_the_lost_node)));
    sim.apply(Step::LoseNode(LOST), checks)?;
    sim.run(checks)?;
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    for ticket in TICKETS {
        let log = log_from_before_asking(sim, checks, seed, ticket)?;
        let fired_elsewhere = log
            .iter()
            .any(|commit| is_fire(commit) && commit.commit_time >= past_the_lost_node);
        if !fired_elsewhere {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "node {LOST} was lost holding {ticket}, and in {} ms with no request no other node fired it",
                    sim.world().elapsed_ms()
                ),
            ));
        }
        fired_once(sim, seed, ticket, &log)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        faults: faults_here(),
        stay_dead: vec![LOST],
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
