//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! No record sits in a timed state with no timer (L2-046), and every commit names its actor's next due time. On
//! every view of every log, on every node, through crashes inside a commit, torn writes and takeovers, a log
//! that leaves an arming live has a timer set beside it, and each commit's next due time is what its log leaves
//! live, a fire's commit included.
use super::tickets::{IDLE_MS, Tickets, Watching, Work, moved, scripted, stopped};
use crate::Ending;
use temper_sim::{Failure, FaultKind, Options, Sim};

const TICKETS: [&str; 3] = ["n1", "n2", "n3"];
const ACTIONS: [&str; 6] = ["Rehold", "Release", "Remind", "Remind", "Quiet", "Note"];
const MOVES: u64 = 200;
const STEPS: usize = 4_000;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for ticket in TICKETS {
        moved(sim, checks, seed, (1, ticket), "Hold")?;
    }
    sim.run(checks)?;
    if checks.timers_seen_beside_armings == 0 {
        return Err(stopped(
            sim,
            seed,
            "no view held a live arming with its timer: nothing tested".to_owned(),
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
