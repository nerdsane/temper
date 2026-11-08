//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! One move changes several records of its one actor in its one commit: a parent and the children it owns,
//! spawned children included, so no crash or refusal can leave a parent holding the id of a child that was
//! never created (L2-082), and no inline path drops a spawn (L2-071). On every view of every log, a commit
//! that spawns holds each child's creating event, stamped with its commit time, and a parent names only a
//! child the log holds. A spawn refused for one child leaves none of them, and a node that takes the actor
//! over finds the children there.
use super::orders::{
    LogRule, LogView, Orders, PAST_ANY_LEASE_MS, Watching, Workload, applied, ask, body_of, log_on, move_of, name,
    request_of, script_then_faults, stamp, stopped, under_faults, written_names,
};
use crate::Ending;
use std::collections::BTreeSet;
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::commit::{CommitRecord, MoveReply, WrittenRecord};
use temper_sim::{Failure, Request, Schedule, Sim, Step};

const ORDERS: [&str; 3] = ["p0", "p1", "p2"];
const ACTIONS: [&str; 7] = [
    "Open",
    "AddLines",
    "AddOverLine",
    "FinishLine",
    "Touch",
    "Hold",
    "Release",
];

#[derive(Debug, Default)]
struct ChildrenInTheirParentsCommit {
    work: Workload,
}

fn lines_of(commit: &CommitRecord) -> impl Iterator<Item = &WrittenRecord> {
    commit.written.iter().filter(|written| written.record == name("Line"))
}

/// How many lines this action's move must write, beside its order.
fn lines_it_writes(commit: &CommitRecord) -> Option<usize> {
    match commit.action.as_str() {
        "AddLines" | "AddOverLine" => Some(2),
        "FinishLine" => Some(1),
        _ => None,
    }
}

/// The child an order names, if it names one.
fn named_child(order: &WrittenRecord) -> Option<OpaqueId> {
    match order.fields.get(&name("first_line")) {
        Some(Value::Sum { payload: Some(id), .. }) => match id.as_ref() {
            Value::Id { id, .. } => Some(id.clone()),
            _ => None,
        },
        _ => None,
    }
}

impl LogRule for ChildrenInTheirParentsCommit {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut lines = BTreeSet::new();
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
            if let Some(wanted) = lines_it_writes(commit)
                && lines_of(commit).count() != wanted
            {
                return Err(format!(
                    "{}: its move writes {wanted} lines beside its order, and its commit holds {:?}",
                    here(),
                    written_names(commit)
                ));
            }
            for line in lines_of(commit) {
                let (created, updated) = (stamp(&line.fields, "created"), stamp(&line.fields, "updated"));
                if updated != Some(&commit.commit_time) {
                    return Err(format!(
                        "{}: a line it wrote says it was updated at {updated:?}, and its commit time is {:?}",
                        here(),
                        commit.commit_time
                    ));
                }
                if lines.insert(line.id.clone()) && created != Some(&commit.commit_time) {
                    return Err(format!(
                        "{}: a line it spawned says it was created at {created:?}, and its commit time is {:?}",
                        here(),
                        commit.commit_time
                    ));
                }
            }
            for order in commit.written.iter().filter(|written| written.record == name("Order")) {
                if let Some(child) = named_child(order)
                    && !lines.contains(&child)
                {
                    return Err(format!(
                        "{}: the parent holds the id of child {child:?}, which was never created",
                        here()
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

fn script(
    sim: &mut Sim<Orders>,
    checks: &mut Watching<ChildrenInTheirParentsCommit>,
    seed: u64,
) -> Result<(), Failure> {
    const ORDER: &str = "parent";
    let mut move_on = |sim: &mut Sim<Orders>, node: u64, action: &str, key: &str| {
        let body = body_of(&move_of(action, ORDER, key));
        ask(sim, checks, seed, (node, ORDER), &body)
    };
    let reply = move_on(sim, 1, "Open", "parent-1")?;
    applied(sim, seed, "a parent's first move", &reply)?;
    let reply = move_on(sim, 1, "AddLines", "parent-2")?;
    applied(sim, seed, "a move that spawns two children", &reply)?;
    let reply = move_on(sim, 1, "FinishLine", "parent-3")?;
    applied(sim, seed, "a move that changes its parent and a child", &reply)?;

    let before = log_on(sim, seed, 1, ORDER)?.len();
    let reply = move_on(sim, 1, "AddOverLine", "parent-4")?;
    if matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) {
        return Err(stopped(
            sim,
            seed,
            "a spawn onto an existing child committed".to_owned(),
        ));
    }
    let after = log_on(sim, seed, 1, ORDER)?.len();
    if after != before {
        return Err(stopped(
            sim,
            seed,
            format!("a refused spawn left the log at {after} commits, from {before}"),
        ));
    }

    sim.apply(Step::Crash(1), &mut *checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], &mut *checks)?;
    let mut move_on = |sim: &mut Sim<Orders>, node: u64, action: &str, key: &str| {
        let body = body_of(&move_of(action, ORDER, key));
        ask(sim, checks, seed, (node, ORDER), &body)
    };
    let reply = move_on(sim, 2, "FinishLine", "parent-5")?;
    applied(sim, seed, "a move on a child after a takeover", &reply)?;
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), ChildrenInTheirParentsCommit::default(), script)
}
