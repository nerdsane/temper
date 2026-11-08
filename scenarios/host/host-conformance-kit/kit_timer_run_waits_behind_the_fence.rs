//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a replaced holder's handler keeping no reply or unconfirmed send, and a commit's sends never leaving before it is durable, a due timer's run included"
//!
//! The seam runs a due timer as it runs a request, and nobody waits on a timer's run for an answer, so its
//! message is all there is to hold back. On a quiet holder, the timer comes due with what the holder uploads
//! held back: its message waits, and leaves once the upload goes. Then a holder stalls with a timer set, and
//! the next holder takes the actor. The stalled holder wakes and runs the timer under its old epoch, and
//! stores what the run wrote in its own files. No message of that epoch may arrive.
use super::kit::{
    Held, LEASE_PASSED_MS, RoundResult, Stale, a_held_actor, in_rounds, settle, stall, up_nodes, upload_from,
};
use super::timer_runs::{RUN_ROWS, TimerRuns, arm, run_message};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Sim, Step};

const DUE_MS: u64 = 500;
const TICK_MS: u64 = 100;
const TICKS: usize = 40;
/// Long enough for a message that left to arrive, with nothing in its way.
const MS_TO_ARRIVE: u64 = 2_000;

fn arrived(checks: &Stale, target: &str, id: u64, epoch: u64) -> bool {
    let bodies = checks.arrived.get(target);
    bodies.is_some_and(|bodies| bodies.contains(&run_message(id, epoch)))
}

/// A new target for each round, held by another node so that nothing it needs waits on this holder's files,
/// and a timer set on the held actor. Says whether all of that was answered.
fn armed(
    sim: &mut Sim<TimerRuns>,
    checks: &mut Stale,
    held: &Held,
    due_ms: u64,
) -> Result<Option<(u64, String)>, Failure> {
    let id = checks.id();
    let target = format!("target-timer-{id}");
    let up = up_nodes(&sim.world());
    let first = checks.id();
    sim.send(held.others[0], &target, &request("add", first), checks)?;
    settle(sim, &up, checks, |checks| checks.arrived.contains_key(&target))?;
    sim.send(held.node, &held.actor, &arm(id, due_ms, 0, &target), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&id))?;
    let ready = checks.answered.contains(&id) && checks.arrived.contains_key(&target);
    Ok(ready.then_some((id, target)))
}

/// Time passes for this node alone, with what `allowed` lets it do, until `until` holds.
fn tick(
    sim: &mut Sim<TimerRuns>,
    checks: &mut Stale,
    node: u64,
    allowed: impl Fn(&Step) -> bool + Copy,
    until: impl Fn(&Sim<TimerRuns>) -> bool,
) -> Result<bool, Failure> {
    for _ in 0..TICKS {
        sim.apply(Step::Advance(TICK_MS), checks)?;
        sim.apply(Step::Timer(node), checks)?;
        sim.drive(checks, allowed, |_| false)?;
        if until(sim) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn its_message_waits(sim: &mut Sim<TimerRuns>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Some((id, target)) = armed(sim, checks, &held, DUE_MS)? else {
        return Ok(Ok(false));
    };
    let node = held.node;
    let actor = held.actor.clone();
    let committed = |sim: &Sim<TimerRuns>| {
        let world = sim.world();
        let view = world.nodes().into_iter().find(|view| view.id() == node);
        let rows = view.and_then(|view| view.rows(&actor, RUN_ROWS).ok().flatten());
        rows.is_some_and(|rows| !rows.is_empty())
    };
    let holding = move |step: &Step| !upload_from(node, step);
    if !tick(sim, checks, node, holding, committed)? {
        return Ok(Ok(false));
    }
    if arrived(checks, &target, id, held.epoch) {
        return Ok(Err(format!(
            "write {id}'s timer sent its message with what it wrote still held back from the bucket"
        )));
    }
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| arrived(checks, &target, id, held.epoch))?;
    if !arrived(checks, &target, id, held.epoch) {
        return Ok(Err(format!(
            "with its upload let go, the message of timer {id} of {} never arrived",
            held.actor
        )));
    }
    Ok(Ok(true))
}

fn fenced(sim: &mut Sim<TimerRuns>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Some((id, target)) = armed(sim, checks, &held, LEASE_PASSED_MS + DUE_MS)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor,
        node,
        epoch,
        others,
    } = held.clone();
    stall(sim, checks, &held)?;
    let next = checks.id();
    sim.send(others[0], &actor, &request("add", next), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains(&next))?;
    if !checks.answered.contains(&next) {
        return Ok(Ok(false));
    }
    let its_files = |sim: &Sim<TimerRuns>| {
        sim.stored_files(&actor)
            .iter()
            .filter(|file| file.epoch == epoch)
            .count()
    };
    let before = its_files(sim);
    sim.apply(Step::Resume(node), checks)?;
    let stored = tick(sim, checks, node, |_| true, |sim| its_files(sim) > before)?;
    let up = up_nodes(&sim.world());
    sim.pass(MS_TO_ARRIVE, &up, checks)?;
    if arrived(checks, &target, id, epoch) {
        return Ok(Err(format!(
            "node {node} was replaced on {actor}, and its timer's message of epoch {epoch} arrived"
        )));
    }
    Ok(Ok(stored))
}

fn round(sim: &mut Sim<TimerRuns>, checks: &mut Stale) -> RoundResult {
    let waited = its_message_waits(sim, checks)?;
    if !matches!(waited, Ok(true)) {
        return Ok(waited);
    }
    fenced(sim, checks)
}

pub fn run(seed: u64) -> Ending {
    in_rounds(
        seed,
        3_000,
        "no replaced holder ran a timer and stored what it wrote",
        round,
    )
}
