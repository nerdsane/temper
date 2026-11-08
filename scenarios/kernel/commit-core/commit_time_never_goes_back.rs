//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A commit's time is the later of its holder's clock and its actor's last commit time, kept by the
//! machine, since the seam's `now` can go back across a clock step or a takeover. On every view of every
//! log, no later commit has an earlier time, and each record a commit writes is stamped with that time,
//! which is what its effects and guards read as now. The script steps the holder's clock back inside the
//! skew, hands the actor to a node whose clock is behind, and then lets the clock pass the last commit, where
//! the time must follow it again.
use super::orders::{
    LogRule, LogView, Orders, STEPS_UNDER_FAULTS, Watching, Workload, applied, ask, body_of, log_on, millis, move_of,
    name, request_of, script_then_faults, stamp, stopped,
};
use crate::Ending;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Time, Value};
use temper_kernel::commit::CommitRecord;
use temper_sim::{Failure, FaultKind, Options, Request, Schedule, Sim, Step};

const ORDERS: [&str; 3] = ["c0", "c1", "c2"];
const ACTIONS: [&str; 5] = ["Open", "Touch", "Checked", "Hold", "Release"];
/// So far a clock steps back, which stays inside the widest skew a seed can draw.
const STEP_BACK_MS: i64 = 2_000;
/// Time to pass before the script begins, so that a clock stepped back stays above zero.
const RUN_IN_MS: u64 = 5_000;
/// Long enough for a clock stepped back to pass the last commit.
const CATCH_UP_MS: u64 = 5_000;

#[derive(Debug, Default)]
struct NeverBack {
    work: Workload,
}

impl LogRule for NeverBack {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut last: Option<&CommitRecord> = None;
        for commit in &view.commits {
            let here = || {
                format!(
                    "{} on node {}, {} at position {}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            };
            if let Some(before) = last
                && commit.commit_time < before.commit_time
            {
                return Err(format!(
                    "{}: its commit time {} is before the actor's last, {}",
                    here(),
                    millis(&commit.commit_time),
                    millis(&before.commit_time)
                ));
            }
            last = Some(commit);
            for written in &commit.written {
                let updated = stamp(&written.fields, "updated");
                if updated != Some(&commit.commit_time) {
                    return Err(format!(
                        "{}: a record it wrote says it was updated at {:?}, and its commit time is {}",
                        here(),
                        updated.map(millis),
                        millis(&commit.commit_time)
                    ));
                }
            }
            let reads_now = matches!(commit.action.as_str(), "Open" | "Touch" | "Checked");
            if commit.cause.of_move() == Some(Cause::Request) && reads_now {
                let seen = commit
                    .written
                    .iter()
                    .find(|written| written.record == name("Order"))
                    .and_then(|order| order.fields.get(&name("seen")));
                if seen != Some(&Value::Time(commit.commit_time.clone())) {
                    return Err(format!(
                        "{}: its effect read now as {seen:?}, and its commit time is {}",
                        here(),
                        millis(&commit.commit_time)
                    ));
                }
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

/// This move commits, on this node, and its time is what comes back.
fn commits(
    sim: &mut Sim<Orders>,
    checks: &mut Watching<NeverBack>,
    seed: u64,
    node: u64,
    (action, key): (&str, &str),
) -> Result<Time, Failure> {
    const ORDER: &str = "clocked";
    let reply = ask(sim, checks, seed, (node, ORDER), &body_of(&move_of(action, ORDER, key)))?;
    let position = applied(sim, seed, action, &reply)?;
    let log = log_on(sim, seed, node, ORDER)?;
    let found = log.iter().find(|commit| commit.position == position);
    found.map(|commit| commit.commit_time.clone()).ok_or_else(|| {
        stopped(
            sim,
            seed,
            format!("{action} answered position {position} and node {node}'s log has no such row"),
        )
    })
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<NeverBack>, seed: u64) -> Result<(), Failure> {
    sim.pass(RUN_IN_MS, &[1, 2, 3], checks)?;
    let first = commits(sim, checks, seed, 1, ("Open", "clocked-1"))?;

    sim.apply(Step::SkewWall(1, -STEP_BACK_MS), checks)?;
    let held = commits(sim, checks, seed, 1, ("Touch", "clocked-2"))?;
    if held != first {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a holder's clock stepped back and its commit's time went from {} to {}",
                millis(&first),
                millis(&held)
            ),
        ));
    }
    let guarded = commits(sim, checks, seed, 1, ("Checked", "clocked-3"))?;
    if guarded != first {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a holder's clock stepped back and a guarded commit's time went from {} to {}",
                millis(&first),
                millis(&guarded)
            ),
        ));
    }

    sim.pass(CATCH_UP_MS, &[1, 2, 3], checks)?;
    let caught_up = commits(sim, checks, seed, 1, ("Touch", "clocked-4"))?;
    let clock = millis(&first) + i128::from(CATCH_UP_MS) - i128::from(STEP_BACK_MS);
    if millis(&caught_up) != clock {
        return Err(stopped(
            sim,
            seed,
            format!(
                "the holder's clock passed the last commit, {}, and reads {clock}, and its commit's time is {}",
                millis(&first),
                millis(&caught_up)
            ),
        ));
    }

    // Node 1's clock is still a step back, so node 2's goes two, to be behind it and inside the skew.
    sim.apply(Step::SkewWall(2, -2 * STEP_BACK_MS), checks)?;
    sim.apply(Step::Shutdown(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let taken_over = commits(sim, checks, seed, 2, ("Touch", "clocked-5"))?;
    if taken_over != caught_up {
        return Err(stopped(
            sim,
            seed,
            format!(
                "the actor went to a node whose clock is behind and its commit's time went from {} to {}",
                millis(&caught_up),
                millis(&taken_over)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        rates: vec![
            (FaultKind::ClockSkew, 300),
            (FaultKind::Takeover, 60),
            (FaultKind::CrashRestart, 30),
        ],
        ..Options::default()
    };
    script_then_faults(seed, options, NeverBack::default(), script)
}
