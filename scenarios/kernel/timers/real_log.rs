//! How a scenario of due timers reads a ticket's real log and knows no one's asking helped it.
use super::tickets::{Tickets, Watching, log_when_asked, stopped};
use temper_ir::values::{Int, Time};
use temper_kernel::commit::CommitRecord;
use temper_sim::{Failure, Sim, WIDEST_SKEW_MS};

/// The real log of a ticket, and all of it from before anyone asked. A view is no way to see it: a view can hold a
/// tail lost with its node that no one was answered for, and a node can be lost holding a commit no view read. So a
/// request asks, and a request wakes a ticket that sleeps, which fires what is still due, and a fire that came only
/// then would read as one that came with nothing asking. So nothing in the log may be that new: a commit made once
/// the request came reads no earlier than the asking, less the widest a clock can stand behind.
pub fn log_from_before_asking(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    ticket: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    let asked_ms = sim.world().elapsed_ms();
    let log = log_when_asked(sim, checks, seed, ticket)?;
    let could_follow_the_asking = Time(Int::from_i128(i128::from(asked_ms.saturating_sub(WIDEST_SKEW_MS))));
    match log.iter().find(|commit| commit.commit_time >= could_follow_the_asking) {
        None => Ok(log),
        Some(commit) => Err(stopped(
            sim,
            seed,
            format!(
                "{ticket}'s {} at position {}, committed at {:?}, came only once a request asked at {asked_ms} ms: with nothing asking it had not happened",
                commit.action.as_str(),
                commit.position,
                commit.commit_time
            ),
        )),
    }
}
