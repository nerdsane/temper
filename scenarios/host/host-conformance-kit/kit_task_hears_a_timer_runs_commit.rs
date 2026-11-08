//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a node-local task's hearing of each confirmed commit, a due timer's run included"
//!
//! A task on the holder asks to hear an actor's commits. A timer of the actor runs with nothing else going
//! on, and what it wrote is durable: the task must have heard that commit too, since a client's wait and
//! the app's stream are served from what it hears.
use super::kit::{RoundResult, Stale, a_held_actor, in_rounds, settle, up_nodes};
use super::timer_runs::{RUN_ROWS, TimerRuns, arm};
use crate::Ending;
use temper_sim::Sim;

const TASK: u64 = 1;
const DUE_MS: u64 = 500;
/// Long enough for the run, its upload and its check, with nothing in their way.
const MS_TO_CONFIRM: u64 = 10_000;

fn round(sim: &mut Sim<TimerRuns>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 0)? else {
        return Ok(Ok(false));
    };
    let up = up_nodes(&sim.world());
    let (id, target) = (checks.id(), "target-of-a-heard-timer");
    sim.send(held.node, &held.actor, &arm(id, DUE_MS, 0, target), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&id))?;
    if !checks.answered.contains(&id) {
        return Ok(Ok(false));
    }
    sim.hear_commits(held.node, &held.actor, TASK, checks)?;
    sim.pass(MS_TO_CONFIRM, &up, checks)?;
    let world = sim.world();
    let view = world.nodes().into_iter().find(|node| node.id() == held.node);
    let ran = view.map(|view| view.rows(&held.actor, RUN_ROWS)).transpose();
    let ran = match ran {
        Ok(rows) => rows.flatten().is_some_and(|rows| !rows.is_empty()),
        Err(why) => return Ok(Err(why)),
    };
    if !ran {
        return Ok(Ok(false));
    }
    if checks.commits_heard.get(&TASK).is_none_or(Vec::is_empty) {
        return Ok(Err(format!(
            "a timer of {} ran and its commit is durable, and the task heard nothing",
            held.actor
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no timer ran on a holder a task was listening to", round)
}
