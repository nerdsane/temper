//! The suite's one phase with no faults, last, after a storm (decision 189), as temperd's own DST ends one
//! (vendor/temperd/crates/dst/src/scenarios/quiet.rs). The faults stop and every paused node runs again (`Sim::quiet`).
//! Then, each within a bound from the run's lease, the stated skew and a node's promise to its caller:
//! - every request of the install path the storm left with no answer goes through when its caller sends it again under
//!   its key, as a real operator does: the platform's making a tenant and binding its issuer, a person's making an app
//!   and proposing its bundle;
//! - every keyed ask the storm left with no answer is answered when its caller asks again under its key, and asked once
//!   more: a commit's repeat under its key gets its first receipt (S-COMMIT-03), a key conflict's or a missing key's
//!   is refused again for that reason or the policy's, and any other refusal's is decided again, on the log it finds,
//!   since a refused attempt keeps no key (S-COMMIT-03's default). That the key applied at most once in its actor's
//!   log is the suite's at-most-once invariant's (T1's inv_once), which is not yet in `invariant::every`, so it is not
//!   yet checked here or in the storm;
//! - every actor the storm asked of decides a write: its log commits it, or its app's own rules refuse it. A runtime
//!   failure, or an answer the kernel cannot read, is no decision;
//! - every node's start of each actor it holds has ended, ready or failed for a reason it states (S-CLUSTER-03);
//! - every module call that the log of an actor a node holds asked has its outcome journaled there, answered, failed or
//!   refused (S-MODULE-11, S-WORK-09), read as an observer reads the logs (`inv_modules::every_call_has_an_outcome`).
//!
//! A storm that asked nothing has nothing to hold here, and fails. A node that is up and wedged fails here, by what it
//! did not do.
//!
//! Why a phase may have no faults (its rows in checks/dst-guards/fault-free.txt name S-COMMIT-03 and S-CLUSTER-03):
//! S-COMMIT-02 says a repeat under its key settles a remaining unknown (S-COMMIT-03: with its first receipt), and
//! S-CLUSTER-03 that a held actor's start ends, ready or failed for a reason it states, and S-WORK-09 that a module
//! call's outcome, or a calling module's run's (S-MODULE-11), comes to a commit of its log in the end. That these come is
//! seen only once the faults stop, within the bound this phase takes from temperd's DST, as temperd's DST heals its cluster
//! first; and this runs only after a storm whose invariants ran, after every step, under its faults.
use temper_kernel::asks::Asks;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{WriteOutcome, write_outcome};
use temper_kernel::start::{Holding, StartStatus};
use temper_sim::{ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Event, Failure, NodeView, WIDEST_SKEW_MS};

use super::invariant::Observed;
use super::storm::Run;
use crate::client::To;

/// Leases each wait here may take, as temperd's own quiet phase allows ("each within 12 leases plus twice the widest
/// skew", vendor/temperd/crates/dst/src/scenarios/quiet.rs).
const LEASES_TO_SETTLE: u64 = 12;

/// How long on the run's clock each wait here may take, the end of the faults (`Sim::quiet`) as one of them: twelve of the
/// run's leases and twice the widest skew a node's clock is set off by (`WIDEST_SKEW_MS`), as temperd's quiet phase
/// allows, and one ask's whole wait, as a node promises its caller (`ASK_WITHIN_MS` and `ASK_HEAR_ITS_END_MS`, the
/// simulator's statement of `Node::ask`'s limits).
fn bound_ms(run: &Run) -> u64 {
    LEASES_TO_SETTLE * run.sim.lease_ms() + 2 * WIDEST_SKEW_MS + ASK_WITHIN_MS + ASK_HEAR_ITS_END_MS
}

/// The faults stop, and then what was promised comes, each within its bound.
pub fn settle(run: &mut Run) -> Result<(), Failure> {
    let bound = bound_ms(run);
    let stopping = run.sim.world().elapsed_ms();
    run.sim.quiet(&mut run.judge)?;
    // What a written schedule left in flight at the nodes' fronts goes on to its end through them, the faults stopped,
    // before anything here asks or waits: the steps above take none of the fronts' turns. A storm has drained its own
    // (`Run::storm`), so it has none here. Its time counts in the faults' own end.
    run.drain()?;
    if run.sim.world().elapsed_ms() > stopping.saturating_add(bound) {
        return Err(broke(run, format!("the faults' own end took longer than {bound} ms")));
    }
    if run.actors().is_empty() {
        return Err(broke(
            run,
            "the storm asked no actor, so its quiet phase has nothing to hold".to_owned(),
        ));
    }
    // Every wait below passes the run's own time, which turns no front: nothing may be in flight at one.
    if run.front.in_flight() > 0 {
        return Err(broke(
            run,
            format!(
                "{} requests were in flight at the fronts as the quiet phase's waits began",
                run.front.in_flight()
            ),
        ));
    }
    within(
        run,
        bound,
        "a request of the install path the storm left with no answer had not gone through",
        Run::install_the_rest,
    )?;
    for heard in run.open() {
        let request = heard.request();
        let said = format!(
            "the keyed ask of {} the storm left with no answer was not answered",
            heard.actor
        );
        let mut first = None;
        within(run, bound, &said, |run| {
            first = decided(heard.is, run.ask(heard.to, &request)?.ended.as_ref());
            Ok(first.is_some())
        })?;
        let again = decided(heard.is, run.ask(heard.to, &request)?.ended.as_ref());
        // A commit's repeat returns its receipt. A key another write's commit holds, or no key, refuses every repeat
        // for that same reason, or for the policy's, which may be heard first (S-COMMIT-03: a typed conflict; a key
        // commits at most once in its window; decision 99). Any other refusal stored nothing and keeps no key, so its
        // repeat is decided again on the log it finds and may reflect a later position, or commit; it must still be
        // decided.
        let held = match &first {
            Some(WriteOutcome::Committed { .. }) => again == first,
            Some(WriteOutcome::Refused {
                reason: why @ (RefusedFor::KeyConflict | RefusedFor::NoKey),
                ..
            }) => matches!(
                &again,
                Some(WriteOutcome::Refused { reason, .. }) if reason == why || *reason == RefusedFor::PolicyRefused
            ),
            _ => again.is_some(),
        };
        if !held {
            let says = format!(
                "a repeat of {}'s keyed ask was answered {again:?}, and its first {first:?}",
                heard.actor
            );
            return Err(broke(run, says));
        }
    }
    for actor in run.actors().to_vec() {
        let Some(write) = run.a_write(&actor) else {
            return Err(broke(run, format!("the storm has no write for {actor}")));
        };
        within(run, bound, &format!("{actor} decided no write"), |run| {
            Ok(decided(Asks::of(&write.body), run.ask(To::Any, &write)?.ended.as_ref()).is_some())
        })?;
    }
    within(run, bound, "a node's start of an actor it holds had not ended", |run| {
        if every_start_has_ended(&run.sim.world().nodes()) {
            return Ok(true);
        }
        let up: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
        let lease_ms = run.sim.lease_ms();
        run.sim.pass(lease_ms, &up, &mut run.judge)?;
        Ok(false)
    })?;
    within(
        run,
        bound,
        "a module call a held actor's log asked had no journaled outcome",
        |run| {
            let world = run.sim.world();
            let judge = &run.judge;
            let seen = Observed::of(
                &world,
                (&judge.heard, &judge.asking),
                &judge.actors,
                (&judge.apps, &judge.served),
            );
            super::inv_modules::every_call_has_an_outcome(&seen).map_err(|what| broke(run, what))
        },
    )
}

/// What a write's actor decided, if it did: its log committed it, or its app's rules refused it. The kernel's own
/// answers that refused nothing (refusal.rs: an engine error, claims it needs, a dispatch to try again) and a move that
/// could not run are no decision of the app's.
fn decided(asks: Asks, ended: Option<&Event>) -> Option<WriteOutcome> {
    let (actor, ended) = ended?.call_ended()?;
    match write_outcome(actor, asks, ended) {
        WriteOutcome::Refused {
            reason:
                RefusedFor::EngineError { .. }
                | RefusedFor::NeedsClaims { .. }
                | RefusedFor::DispatchTransient
                | RefusedFor::CouldNotRun { .. },
            ..
        } => None,
        outcome @ (WriteOutcome::Committed { .. } | WriteOutcome::Refused { .. }) => Some(outcome),
        _ => None,
    }
}

/// Each node up says of each actor it holds that its start has ended: ready, or failed for a reason it states, not
/// still starting (S-CLUSTER-03, as a status reads it, S-CLUSTER-07).
fn every_start_has_ended(nodes: &[NodeView<'_>]) -> bool {
    nodes.iter().all(|node| {
        node.actor_reports()
            .iter()
            .filter(|report| report.holding != Holding::NotHeld)
            .all(|report| report.start != StartStatus::Starting)
    })
}

/// `done` until it says so, each try taking what time it takes, or a failure naming what did not come within
/// `bound_ms` of the run's clock from now: a try that ends past that, even with what it waited for, is too late.
fn within<Done: FnMut(&mut Run) -> Result<bool, Failure>>(
    run: &mut Run,
    bound_ms: u64,
    missing: &str,
    mut done: Done,
) -> Result<(), Failure> {
    let deadline = run.sim.world().elapsed_ms().saturating_add(bound_ms);
    loop {
        let before = run.sim.world().elapsed_ms();
        let came = done(run)?;
        if run.sim.world().elapsed_ms() > deadline {
            return Err(broke(
                run,
                format!("{missing} within {bound_ms} ms, the faults stopped"),
            ));
        }
        if came {
            return Ok(());
        }
        // A try that took no time is tried again only once a lease has passed, so the clock always moves on.
        if run.sim.world().elapsed_ms() == before {
            let up: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
            let lease_ms = run.sim.lease_ms();
            run.sim.pass(lease_ms, &up, &mut run.judge)?;
        }
    }
}

fn broke(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.sim.seed(),
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
