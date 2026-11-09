//! covers = ["S-LOG-01"]
//! route = "dst"
//!
//! An actor's log is one ordered log: each move extends it at the position after its last, so a row, once
//! written, stays as it is, and is never merged with another or written over. On every view of every log, while
//! one holder holds the actor on a node, every row it has shown is still there and still the same. Each commit
//! of the script answers the next position and leaves the rows before it alone, and the next holder inherits
//! them all, in place, and goes on from there.
//!
//! A holder's rows start again from its restore, which may leave out a tail no one was answered for (S-COMMIT-03).
use super::orders::{
    LogRule, LogView, Orders, PAST_ANY_LEASE_MS, Watching, Workload, applied, ask, body_of, log_on, move_of,
    request_of, script_then_faults, stopped, under_faults,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::commit::CommitRecord;
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};

const ORDER: &str = "kept";
const ORDERS: [&str; 3] = ["r0", "r1", "r2"];
const ACTIONS: [&str; 5] = ["Open", "Touch", "Hold", "Release", "AddLines"];
/// The moves of the script. Each commits, and more of them than any short read of the log holds.
const MOVES: [&str; 7] = ["Open", "Touch", "Hold", "Touch", "Release", "AddLines", "Touch"];

#[derive(Debug, Default)]
struct RowsStay {
    work: Workload,
    /// The rows each holder has shown, by node and actor, since its restore.
    shown: BTreeMap<(u64, String), Vec<CommitRecord>>,
}

impl LogRule for RowsStay {
    fn heard(&mut self, event: &Event) {
        if let Event::RestoreBegan { node, actor, .. } | Event::Restored { node, actor, .. } = event {
            self.shown.remove(&(*node, actor.clone()));
        }
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let shown = self.shown.entry((view.node, view.actor.clone())).or_default();
        for (before, now) in shown.iter().zip(&view.commits) {
            if before != now {
                return Err(format!(
                    "{} on node {}: position {} held {} under the key {:?}, and now holds {} under the key {:?}",
                    view.actor,
                    view.node,
                    before.position,
                    before.action.as_str(),
                    before.key,
                    now.action.as_str(),
                    now.key
                ));
            }
        }
        if view.commits.len() < shown.len() {
            return Err(format!(
                "{} on node {}: its holder showed {} rows, and its log now holds {}",
                view.actor,
                view.node,
                shown.len(),
                view.commits.len()
            ));
        }
        shown.clone_from(&view.commits);
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<RowsStay>, seed: u64) -> Result<(), Failure> {
    let mut held: Vec<CommitRecord> = Vec::new();
    for (at, action) in MOVES.iter().enumerate() {
        let key = format!("kept-{at}");
        let reply = ask(sim, checks, seed, (1, ORDER), &body_of(&move_of(action, ORDER, &key)))?;
        let position = applied(sim, seed, action, &reply)?;
        if usize::try_from(position).ok() != Some(at) {
            return Err(stopped(
                sim,
                seed,
                format!("{action} is move {at} of this log, and it answered position {position}"),
            ));
        }
        let log = log_on(sim, seed, 1, ORDER)?;
        let (rows_before, last) = log.split_at(at);
        if rows_before != held.as_slice() || last.len() != 1 {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{action} at {position} left {} rows, or changed one before it",
                    log.len()
                ),
            ));
        }
        held = log;
    }

    // The next holder inherits every row in its place, and goes on from there.
    sim.apply(Step::Crash(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    let reply = ask(
        sim,
        checks,
        seed,
        (2, ORDER),
        &body_of(&move_of("Touch", ORDER, "kept-over")),
    )?;
    let position = applied(sim, seed, "a move on the next holder", &reply)?;
    let log = log_on(sim, seed, 2, ORDER)?;
    if usize::try_from(position).ok() != Some(held.len()) || log.get(..held.len()) != Some(held.as_slice()) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "the next holder answered position {position} after {} rows, and its log holds {}",
                held.len(),
                log.len()
            ),
        ));
    }
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), RowsStay::default(), script)
}
