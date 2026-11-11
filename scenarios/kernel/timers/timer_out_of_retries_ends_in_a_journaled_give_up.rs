//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A due arming ends in a journaled outcome even if it can never fire. Every delivery of one timer fails, under the
//! seed's faults, until the runtime has spent its retries and gives up. The actor's log must then hold one
//! `GiveUp` commit that names the arming, however many deliveries failed, with no request asking for it. A view may
//! see it first, and where no view did, since the node that wrote it was lost first, it is read from the log, from
//! before anyone asked. It consumes the arming: once the ticket is mended, so a delivery would commit, and a long
//! time has passed, the timer has not fired after all.
use super::real_log::log_from_before_asking;
use super::tickets::{
    IDLE_MS, Tickets, WATCHED_MS, Watching, ask_again, is_fire, is_give_up, live_armings, log_when_asked, move_of,
    moved, scripted, settle, stopped, watch,
};
use crate::Ending;
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_kernel::commit::{CommitCause, KernelCause};
use temper_sim::{Failure, NodeView, Options, Sim};

const DOOMED: &str = "doomed";
const STEPS: usize = 3_000;
/// How many of the elected scanner's periods the runtime may go on with its retries for before the arming counts as
/// never ended, at a worst backoff of two minutes. The wait looks once a period (`WAKE_SCAN_EVERY`, which a run's nodes
/// scan by).
const MOST_MINUTES: u64 = 180;
/// How many of those periods after the runtime stops holding a timer its give-up must be in the log.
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
    let armed_at = moved(sim, checks, seed, (1, DOOMED), "Doom")?;
    sim.run(checks)?;
    settle(sim, checks, seed)?;
    let mut let_go_for = 0;
    for _ in 0..MOST_MINUTES {
        if checks.first_give_up_ms.contains_key(DOOMED) {
            break;
        }
        watch(sim, checks, WAKE_SCAN_EVERY.value().0)?;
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
    if !checks.first_give_up_ms.contains_key(DOOMED)
        && !log_from_before_asking(sim, checks, seed, DOOMED)?
            .iter()
            .any(is_give_up)
    {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{deliveries} deliveries of {DOOMED}'s timer failed, the host has not held it for {let_go_for} minutes, and in {} ms its log held no give-up",
                sim.world().elapsed_ms()
            ),
        ));
    }
    let key = checks.next_key();
    ask_again(sim, checks, seed, DOOMED, &move_of("Mend", DOOMED, &key))?;
    watch(sim, checks, WATCHED_MS)?;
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
