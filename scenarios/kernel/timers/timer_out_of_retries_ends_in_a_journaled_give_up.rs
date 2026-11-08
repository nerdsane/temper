//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A due arming ends in a journaled outcome even if it can never fire. Every delivery of one timer fails, under the
//! seed's faults, until the runtime has spent its retries and gives up. The actor's log must then hold one
//! `GiveUp` commit that names the arming, however many deliveries failed, with no request asking for it. It
//! consumes the arming: once deliveries would reach the machine again and a long time has passed, the timer
//! has not fired after all.
use super::tickets::{
    FIRES_FAIL, FIRES_PASS, IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, ask, is_fire, live_armings, log_when_asked,
    moved, scripted, stopped, up_nodes,
};
use crate::Ending;
use temper_kernel::commit::{CommitCause, KernelCause};
use temper_sim::{Failure, NodeView, Options, Sim};

const DOOMED: &str = "doomed";
const STEPS: usize = 3_000;
const MINUTE_MS: u64 = 60_000;
/// How long the runtime may go on with its retries before the arming counts as never ended, at a worst backoff
/// of two minutes.
const MOST_MINUTES: u64 = 180;
/// How long after the runtime stops holding a timer its give-up must be in the log.
const JOURNALED_WITHIN_MINUTES: u64 = 15;

/// A node has this actor's database and no timer in it, and no node has one with the timer still set.
fn host_let_go(sim: &Sim<Tickets>) -> bool {
    let world = sim.world();
    let nodes = world.nodes();
    let timers = |view: &NodeView<'_>| view.timers(DOOMED).ok().flatten();
    let looked: Vec<Vec<String>> = nodes.iter().filter_map(timers).collect();
    !looked.is_empty() && looked.iter().all(Vec::is_empty)
}

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    ask(sim, checks, seed, (1, DOOMED), FIRES_FAIL)?;
    let armed_at = moved(sim, checks, seed, (1, DOOMED), "Hold")?;
    sim.run(checks)?;
    sim.quiet(checks)?;
    let mut let_go_for = 0;
    for _ in 0..MOST_MINUTES {
        if checks.first_give_up_ms.contains_key(DOOMED) {
            break;
        }
        let up = up_nodes(sim);
        sim.pass(MINUTE_MS, &up, checks)?;
        let_go_for = if host_let_go(sim) { let_go_for + 1 } else { 0 };
        if let_go_for > JOURNALED_WITHIN_MINUTES {
            break;
        }
    }
    let deliveries = checks.deliveries.get(DOOMED).copied().unwrap_or(0);
    if deliveries == 0 {
        return Err(stopped(
            sim,
            seed,
            format!("{DOOMED} was armed and no delivery of its timer ever began: nothing tested"),
        ));
    }
    if !checks.first_give_up_ms.contains_key(DOOMED) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{deliveries} deliveries of {DOOMED}'s timer failed, the host has not held it for {let_go_for} minutes, and in {} ms no view of its log held a give-up",
                sim.world().elapsed_ms()
            ),
        ));
    }
    ask(sim, checks, seed, (up_nodes(sim)[0], DOOMED), FIRES_PASS)?;
    sim.pass(WATCHED_MS, &NODES, checks)?;
    let log = log_when_asked(sim, checks, seed, DOOMED)?;
    let gave_up = |arming: u64| {
        log.iter()
            .filter(|commit| commit.cause == CommitCause::Kernel(KernelCause::GiveUp { arming }))
            .count()
    };
    let live = live_armings(&log);
    let fires = log.iter().filter(|commit| is_fire(commit)).count();
    if gave_up(armed_at) != 1 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{deliveries} deliveries of the timer armed at {armed_at} failed, and {DOOMED}'s log holds {} give-ups of it",
                gave_up(armed_at)
            ),
        ));
    }
    if fires != 0 {
        return Err(stopped(
            sim,
            seed,
            format!("{DOOMED}'s arming was given up, and its log holds {fires} fires"),
        ));
    }
    if !live.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!("{DOOMED}'s arming was given up, and its log leaves {live:?} live"),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        steps: STEPS,
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
