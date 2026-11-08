//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! No record sits in a timed state with no timer (L2-046), and every commit names its actor's next due time. On
//! every view of every log, on every node, through crashes inside a commit, torn writes and takeovers, a log
//! that leaves an arming live has a timer set beside it, and each commit's next due time is what its log leaves
//! live, a fire's commit included. The commit that arms a timer sets it, so what can part the two is a timer's row
//! going without its arming ending, as v1's did when a fire failed (L2-054). So every delivery to one more ticket
//! fails: once the host has given up on it and all has settled, it holds to the same rule, an arming left live
//! with no timer being what no one would ever fire.
use super::tickets::{
    FIRES_FAIL, IDLE_MS, Tickets, WATCHED_MS, Watching, Work, ask, live_armings, log_when_asked, longest_view, moved,
    scripted, settle, stopped, watch,
};
use crate::Ending;
use temper_sim::{Failure, FaultKind, Options, Sim};

const TICKETS: [&str; 3] = ["n1", "n2", "n3"];
const DOOMED: &str = "n-doomed";
const ACTIONS: [&str; 6] = ["Rehold", "Release", "Remind", "Remind", "Quiet", "Note"];
const MOVES: u64 = 200;
const STEPS: usize = 4_000;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for ticket in TICKETS {
        moved(sim, checks, seed, (1, ticket), "Hold")?;
    }
    checks.may_give_up.insert(DOOMED.to_owned());
    ask(sim, checks, seed, (1, DOOMED), FIRES_FAIL)?;
    moved(sim, checks, seed, (1, DOOMED), "Hold")?;
    sim.run(checks)?;
    if checks.timers_seen_beside_armings == 0 {
        return Err(stopped(
            sim,
            seed,
            "no view held a live arming with its timer: nothing tested".to_owned(),
        ));
    }
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    // Its database comes back to be read. Its deliveries still fail, so this fires nothing.
    log_when_asked(sim, checks, seed, DOOMED)?;
    let view = longest_view(sim, checks, seed, DOOMED)?;
    let live = live_armings(&view.commits);
    if !live.is_empty() && view.timers.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{DOOMED}'s log leaves {live:?} live {} ms in with no timer beside it, and nothing will ever fire it",
                sim.world().elapsed_ms()
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        steps: STEPS,
        faults: vec![
            FaultKind::CrashRestart,
            FaultKind::CrashInCommit,
            FaultKind::TornWrite,
            FaultKind::StalledHolder,
            FaultKind::Takeover,
            FaultKind::StoreReplyLost,
            FaultKind::MessageLost,
            FaultKind::ClockSkew,
        ],
        ..Options::default()
    };
    let mut checks = Watching::with_work(Work {
        tickets: &TICKETS,
        actions: &ACTIONS,
        left: MOVES,
    });
    checks.live_arming_has_its_timer = true;
    scripted(seed, options, checks, script)
}
