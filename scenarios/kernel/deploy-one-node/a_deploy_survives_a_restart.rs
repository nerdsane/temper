//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! A deploy is not lost at a restart (L2-069), and a holder serves only under what the pointer names once it holds
//! an actor. A deploy answered, then the node dies: the pointer names the new hash, and an old record and a new one
//! each run under it. A deploy committed and the node dying before its answer: the restart reads the pointer before
//! it serves, and the deploy is answered only once each actor the old life still names has been claimed and its
//! first snapshot stored, an actor nobody asks for included. An actor unloaded before a deploy runs under the new
//! hash when it next wakes.
use super::deploying::{APP, FIRST, NODE, NoMore, PAST_ANY_LEASE_MS, Run, SECOND, ended, on_one_node, order, scripted};
use crate::Ending;
use crate::workload::folded;
use temper_kernel::control::{ControlReply, ControlRequest};
use temper_sim::{Failure, Step};

/// How long an actor stays loaded in the run that wants one unloaded.
const IDLE_MS: u64 = 5_000;
const MOST_SECONDS: u64 = 240;
const A_SECOND_MS: u64 = 1_000;

fn crash_and_boot(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.settle()
}

fn answered_then_dies(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("old"))?;
    run.deployed(APP, SECOND, FIRST)?;
    crash_and_boot(run)?;
    run.pointer_names(APP, SECOND)?;
    run.runs_under(&order("old"), SECOND)?;
    let made = run.commits("Open", &order("new"))?;
    if made.bundle != SECOND {
        return run.fail(format!("a record made after a restart ran under {}", made.bundle));
    }
    Ok(())
}

/// Whether this actor's current epoch has its first snapshot in the bucket.
fn snapshot_stored(run: &Run<NoMore>, actor: &str, after_epoch: u64) -> Result<bool, Failure> {
    let world = run.sim.world();
    let Some(epoch) = world.owner_epoch(actor) else {
        return run.fail(format!("{actor} has no owner record"));
    };
    let files = world.stored_files(actor);
    Ok(epoch > after_epoch && files.iter().any(|file| file.epoch == epoch && file.snapshot))
}

fn committed_then_dies(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("asked"))?;
    run.commits("Open", &order("idle"))?;
    let idle_epoch = run.sim.world().owner_epoch(&order("idle")).unwrap_or_default();
    let asked_epoch = run.sim.world().owner_epoch(&order("asked")).unwrap_or_default();
    let proposal = run.admitted(APP, SECOND, FIRST)?;
    let position = run.deploy(APP, proposal)?;
    crash_and_boot(run)?;

    // The restart serves under the pointer at once, before the deploy is answered.
    run.runs_under(&order("asked"), SECOND)?;
    for _ in 0..MOST_SECONDS {
        match run.control(APP, &ControlRequest::AnswerOf { deploy: position })? {
            ControlReply::Answered { .. } => {
                for (actor, epoch) in [("idle", idle_epoch), ("asked", asked_epoch)] {
                    if !snapshot_stored(run, &order(actor), epoch)? {
                        return run.fail(format!(
                            "a deploy was answered after a restart, and {actor}, which the old life held, has no \
                             snapshot of a later epoch"
                        ));
                    }
                }
                run.pointer_names(APP, SECOND)?;
                return run.runs_under(&order("idle"), SECOND).map(|_| ());
            }
            ControlReply::Waiting { .. } => run.pass(A_SECOND_MS)?,
            other => return run.fail(format!("a committed deploy's answer was asked for: {other:?}")),
        }
    }
    run.fail("a deploy committed before a restart was never answered: no one claimed what the old life held")
}

fn unloaded_then_wakes(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("sleeper"))?;
    run.pass(3 * IDLE_MS)?;
    if !run.checks.tally.unloads.contains(&order("sleeper")) {
        return run.fail("an idle actor never unloaded, so this says nothing of waking");
    }
    run.deployed(APP, SECOND, FIRST)?;
    run.runs_under(&order("sleeper"), SECOND).map(|_| ())
}

pub fn run(seed: u64) -> Ending {
    let mut traces = Vec::new();
    let answered = scripted(seed, NoMore, answered_then_dies);
    traces.push(answered.trace.clone());
    if answered.failed.is_some() {
        return answered;
    }
    let committed = scripted(seed, NoMore, committed_then_dies);
    traces.push(committed.trace.clone());
    if committed.failed.is_some() {
        return committed;
    }
    let options = temper_sim::Options {
        idle_ms: IDLE_MS,
        ..on_one_node(0)
    };
    let mut woken = match Run::start(seed, options, NoMore) {
        Ok(woken) => woken,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = unloaded_then_wakes(&mut woken);
    let last = ended(&woken, went.err());
    traces.push(last.trace.clone());
    match last.failed {
        Some(_) => last,
        None => Ending::passed(folded(&traces)),
    }
}
