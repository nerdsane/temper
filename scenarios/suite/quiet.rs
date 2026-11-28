//! The suite's one phase with no faults, last, after a storm (decision 189), as temperd's own DST ends one
//! (vendor/temperd/crates/dst/src/scenarios/quiet.rs). The faults stop and every paused node runs again (`Sim::quiet`).
//! First, before anything here asks, time passes with nothing asking (`nothing_asking`): the longest timer an app the
//! storm loaded declares and then as long as an unloaded actor's due timer may take to fire with nothing else happening,
//! by the scanner's own timing (`unasked_fire_ms`). Each arming due by that pass's end, less that time, has ended by its
//! end, its actor loaded or not (S-WORK-03), which `due_armings_end_with_nothing_asking` (inv_due_armings.rs) holds at
//! the run's end. Every wait after it asks, and an ask loads its actor, which fires what is due on it; so this pass,
//! with no ask, is the one that sees a node fire only loaded actors' timers.
//! Then, each within a bound from the run's lease, the stated skew and a node's promise to its caller:
//! - every request of the install path the storm left with no answer goes through when its caller sends it again under
//!   its key, as an operator does: the platform's making a tenant and binding its issuer, a person's making an app
//!   and proposing its bundle; and the platform's read of a deployed app's status says it is adopted through its deploy;
//! - every keyed ask the storm left with no answer is answered when its caller asks again under its key, and asked once
//!   more: a commit's repeat under its key gets its first receipt (S-COMMIT-03), a key conflict's or a missing key's
//!   is refused again for that reason or the policy's, and any other refusal's is decided again, on the log it finds,
//!   since a refused attempt keeps no key (S-COMMIT-03's default). That the key applied at most once in its actor's
//!   log is `a_repeat_gets_its_first_receipt`'s (inv_commit.rs), in `invariant::every`: no key is in two commits of a
//!   log it reads, through the storm and this phase and at the end look;
//! - every actor the storm asked of decides a write: its log commits it, or its app's own rules refuse it. A runtime
//!   failure, or an answer the kernel cannot read, is no decision;
//! - every node's start of each actor it holds has ended, ready or failed for a reason it states (S-CLUSTER-03);
//! - every module call that the log of an actor a node holds asked has its outcome journaled there, answered, failed or
//!   refused (S-MODULE-11, S-WORK-09), read as an observer reads the logs (`inv_modules::every_call_has_an_outcome`);
//! - last, every arming live in its holder's log that is due by then and the longest timer an app the storm loaded
//!   declares (its widest skew past it) fires or is cancelled (S-WORK-02: since 7 November the runtime delivers a due
//!   timer at least once, section 0), and the run's clock passes each such arming's due time, live or not, by a lease
//!   and the widest skew, so an arming cancelled or replaced comes due before the run's end too, and a fire of it is
//!   seen (fires_only_live_armings), within that timer and the bound. A timer whose length the loader did not leave as
//!   a count of milliseconds, a cron's, has no such bound, and fails here. An arming in a log no node holds is not
//!   seen, nor one compaction took.
//!
//! A storm then asks each tenant's counter a make of a record of its own (`Run::ask_each_counter_a_write`), so every
//! counter installed, by the install path under the installs storm's faults (storm.rs `INSTALLS`) or before any other
//! storm's, is held to deciding a write after healing as every actor the storm asked is. A run that asked nothing has
//! nothing to hold here, and fails.
//! A node that is up and wedged fails here, by what it did not do.
//!
//! Why a phase may have no faults (its rows in checks/dst-guards/fault-free.txt name S-COMMIT-03 and S-CLUSTER-03):
//! S-COMMIT-02 says a repeat under its key settles a remaining unknown (S-COMMIT-03: with its first receipt), and
//! S-CLUSTER-03 that a held actor's start ends, ready or failed for a reason it states, and S-WORK-09 that a module
//! call's outcome, or a calling module's run's (S-MODULE-11), comes to a commit of its log in the end. That these come is
//! seen only once the faults stop, within the bound this phase takes from temperd's DST, as temperd's DST heals its cluster
//! first; and this runs only after a storm whose invariants ran, after every step, under its faults.
//!
//! An actor that is up and wedged, its start never ending or no write of its ever decided, fails here by name once the
//! faults stop (S-CLUSTER-03: a held actor's start ends, ready or failed for a reason it states). Its plant is the plant
//! writer's (v2-dst-claims, task t-v2-dst-liveness), on the storm of every invariant's first clean seeds.
//! check = "a_storm_holds_every_invariant"
//! covers = ["S-CLUSTER-03"] owner = "v2-dst-suite"
//! route = "dst"
use std::collections::BTreeMap;

use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::asks::Asks;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{WriteOutcome, write_outcome};
use temper_kernel::start::{Holding, StartStatus};
use temper_sim::{ASK_HEAR_ITS_END_MS, ASK_WITHIN_MS, Event, Failure, NodeView, WIDEST_SKEW_MS};
use temper_step::Planned;
use temper_step::interpret::declared_wait;

use super::invariant::{NothingAsked, Observed, ServedLog};
use super::storm::Run;
use crate::client::To;

/// Leases each wait here may take, as temperd's own quiet phase allows ("each within 12 leases plus twice the widest
/// skew", vendor/temperd/crates/dst/src/scenarios/quiet.rs).
const LEASES_TO_SETTLE: u64 = 12;

/// How long on the run's clock each wait here may take, the end of the faults (`Sim::quiet`) as one of them: twelve of the
/// run's leases and twice the widest skew a node's clock is set off by (`WIDEST_SKEW_MS`), as temperd's quiet phase
/// allows, and one ask's whole wait, as a node promises its caller (`ASK_WITHIN_MS` and `ASK_HEAR_ITS_END_MS`, the
/// simulator's statement of `Node::ask`'s limits).
pub fn bound_ms(run: &Run) -> u64 {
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
    nothing_asking(run)?;
    // Each request of the install path the storm left goes through within its own bound, one at a time in its order, as
    // its caller sends it again under its key. One that goes through may bring the next (an app's deploy after its make),
    // which has its own bound in turn. A request that goes through again, under the key it already went through under
    // or as a kind, tenant and app that already went through (`Run::install`), fails by name as it does, so one that
    // comes back even once is caught; and the phase waits on no more requests than the install path can hold
    // (`Run::install_tree_holds`), so it ends even if requests kept coming back. One that had not gone through within
    // its bound is named, with how many were pending.
    let holds = run.install_tree_holds();
    let mut waited_on: usize = 0;
    while run.installs_pending() > 0 {
        let missing = format!(
            "a request of the install path the storm left with no answer had not gone through ({})",
            run.the_first_pending()
        );
        within(run, bound, &missing, Run::install_the_first)?;
        waited_on = waited_on.saturating_add(1);
        if waited_on > holds {
            return Err(broke(
                run,
                format!(
                    "the quiet phase waited on {waited_on} requests of the install path, more than the {holds} it can \
                     hold, so requests kept coming back under keys of their own"
                ),
            ));
        }
    }
    // A storm's counters, each asked a write of its own (`Run::ask_each_counter_a_write`); of a written schedule,
    // nothing.
    run.ask_each_counter_a_write()?;
    if run.actors().is_empty() {
        return Err(broke(
            run,
            "the storm asked no actor, so its quiet phase has nothing to hold".to_owned(),
        ));
    }
    for (to, request, is, unasked) in run.open() {
        let said = format!(
            "the keyed ask of {} the storm left with no answer was not answered",
            request.actor
        );
        let mut first = None;
        let mut at_the_door = None;
        within(run, bound, &said, |run| {
            let asked = run.ask(to, &request)?;
            first = decided(is, asked.ended.as_ref());
            // A front's refusal ends only a move whose shell never asked its record (`Run::open`'s last field): one
            // whose shell did may have committed, and a refusal answers only the attempt it ran for (S-COMMIT-03).
            at_the_door = if unasked { refused_at_the_door(&asked) } else { None };
            Ok(first.is_some() || at_the_door.is_some())
        })?;
        // A move its node's front refused before its shell asked its record was told its move committed nothing
        // (S-COMMIT-02: a refusal), and no end of it comes from the kernel: its repeat is refused so again.
        if let Some(status) = at_the_door {
            let again = run.ask(to, &request)?;
            if refused_at_the_door(&again) != Some(status) {
                let says = format!(
                    "a repeat of {}'s keyed ask was told {:?} with {:?}, where its front first refused it {status} before \
                     its shell asked its record",
                    request.actor, again.told, again.ended
                );
                return Err(broke(run, says));
            }
            continue;
        }
        let again = decided(is, run.ask(to, &request)?.ended.as_ref());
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
                request.actor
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
                (&judge.heard, &judge.asking, (&judge.runs, &judge.control_commits)),
                &judge.actors,
                (&judge.apps, &judge.served),
            );
            super::inv_modules::every_call_has_an_outcome(&seen).map_err(|what| broke(run, what))
        },
    )?;
    // Last, so that no wait before it starts later for it: each wait here is measured from its own start.
    let longest = longest_timer_ms(run).map_err(|why| broke(run, why))?;
    let due_by = run
        .sim
        .world()
        .wall_ms()
        .saturating_add(longest)
        .saturating_add(WIDEST_SKEW_MS);
    // Each due time passed by a lease and the widest skew, on a clock with no skew: by then a holder whose clock is
    // that far behind has had a lease to deliver what came due.
    let past = WIDEST_SKEW_MS.saturating_add(run.sim.lease_ms());
    let unended = format!(
        "an arming in its holder's log, due by the longest timer an app declares ({longest} ms) from here, was still \
         live, or its due time not passed by {past} ms"
    );
    within(run, longest.saturating_add(bound), &unended, |run| {
        Ok(run.observed(|seen| every_due_passed(seen, due_by, past)))
    })?;
    Ok(())
}

/// Time passes on every node with nothing asking, before any wait of the quiet phase asks (S-WORK-03): the longest timer
/// an app the storm loaded declares, so every arming the storm left comes due in it, and then `unasked_fire_ms`, so each
/// due one has had the time an unloaded actor's timer may take to fire. What it records, its end and the latest due time
/// held to it, `due_armings_end_with_nothing_asking` judges at the run's end (inv_due_armings.rs).
fn nothing_asking(run: &mut Run) -> Result<(), Failure> {
    let longest = longest_timer_ms(run).map_err(|why| broke(run, why))?;
    let fire_within = unasked_fire_ms(run);
    let up: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    run.sim.pass(longest.saturating_add(fire_within), &up, &mut run.judge)?;
    let ended_ms = run.sim.world().wall_ms();
    run.judge.nothing_asked = Some(NothingAsked {
        ended_ms,
        due_by_ms: ended_ms.saturating_sub(fire_within),
    });
    Ok(())
}

/// How long after its due time an unloaded actor's timer may take to fire with nothing asking, as the simulator's nodes
/// run their timers (`temper_sim::scanner_timing`, read from where the engine reads it): the elected scanner's record may
/// just have expired, so a node renews and takes it over (its expiry and one renew); the scan that lists the timer may
/// just have passed it (two scans: the one it missed and the one that lists it); the wake then loads its actor on its
/// holder within a lease, and is one ask, within a node's promise to its caller (`ASK_WITHIN_MS` and
/// `ASK_HEAR_ITS_END_MS`); and a holder's clock may be set off by the widest skew.
fn unasked_fire_ms(run: &Run) -> u64 {
    let scanner = temper_sim::scanner_timing();
    2 * scanner.scan_ms
        + scanner.expiry_ms
        + scanner.renew_ms
        + run.sim.lease_ms()
        + WIDEST_SKEW_MS
        + ASK_WITHIN_MS
        + ASK_HEAR_ITS_END_MS
}

/// What a write's actor decided, if it did: its log committed it, or its app's rules refused it. The kernel's own
/// answers that refused nothing (refusal.rs: an engine error, claims it needs, a dispatch to try again) and a move that
/// could not run are no decision of the app's.
/// The refusal a node's front told an ask's caller before its shell asked its record, if that is how it ended: a status
/// below 500 and no end the kernel gave.
fn refused_at_the_door(asked: &crate::client::Asked) -> Option<u16> {
    asked
        .told
        .filter(|status| (400..500).contains(status) && asked.ended.is_none())
}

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

/// The longest timer an app the storm loaded declares, in milliseconds: a wait's or a status's (S-WORK-01), whose
/// length the loader leaves as a count of milliseconds. A cron's next time, or a length that is not such a count, is no
/// bound, and says so.
fn longest_timer_ms(run: &Run) -> Result<u64, String> {
    let mut longest = 0;
    for (bundle, app) in &run.judge.apps {
        for timer in &app.timers {
            let ms = match declared_wait(timer) {
                Some(Value::Milliseconds(ms)) => ms.small().and_then(|ms| u64::try_from(ms).ok()),
                _ => None,
            };
            let Some(ms) = ms else {
                return Err(format!(
                    "the app of bundle {bundle} declares {}, whose length is no count of milliseconds, so the quiet \
                     phase has no bound to wait for its armings by",
                    timer.name.as_str()
                ));
            };
            longest = longest.max(ms);
        }
    }
    Ok(longest)
}

/// Of each arming due by `due_by` in a log a node holds, on a clock with no skew, none is live and the clock has passed
/// its due time by `past`, ended or not: an arming cancelled or replaced comes due too, so a fire of it that should not
/// be, which fires_only_live_armings breaks on, comes before the run's end. Each node's log of each actor it holds is
/// read as it serves it. A holder whose log does not read now, its read failed or no log of it shown (a handler has its
/// database open), shows nothing ended, so it is read again; an arming due at a time that does not read as
/// milliseconds is due at once (`armings_due`).
fn every_due_passed(seen: &Observed<'_>, due_by: u64, past: u64) -> bool {
    let now = seen.wall_ms();
    seen.nodes().into_iter().all(|node| {
        seen.holding(node)
            .iter()
            .all(|actor| match seen.served_log(node, actor) {
                Ok(Some(log)) => {
                    let (live, every) = armings_due(&log);
                    live.into_iter().all(|due| due > due_by)
                        && every
                            .into_iter()
                            .all(|due| due > due_by || now >= due.saturating_add(past))
                }
                Ok(None) | Err(_) => false,
            })
    })
}

/// The armings a log holds live, by record (none for a record-less arming of log schema 5) and timer: the position of
/// the commit that armed each, and when it is due.
type LiveArmings<'a> = BTreeMap<(Option<&'a (Name, OpaqueId)>, &'a Name), (u64, u64)>;

/// When each arming this log holds live is due, and when each arming it holds is, live or not: an applied commit that
/// arms a timer replaces its arming before, one that cancels it ends it, and a fire or a give-up that names an arming
/// (`fired` and `caused_by`) ends that arming, refused or not. A due time that does not read as milliseconds is due at
/// once.
// Approved: Rita via hub 26 Nov 11:20 PM ET overnight mandate. Keyed by record and timer (`moved`), as the kernel keeps
// siblings' armings apart (S-WORK-01); an arming or cancel also ends a record-less arming of log schema 5. Nothing is
// loosened: by name alone a sibling's arming hid another's still live.
fn armings_due(log: &ServedLog) -> (Vec<u64>, Vec<u64>) {
    let mut every = vec![];
    let mut live: LiveArmings<'_> = BTreeMap::new();
    for (_, commit) in log {
        if let (Some(timer), Some(armed)) = (&commit.fired, commit.caused_by) {
            live.retain(|(_, named), (at, _)| !(*named == timer && *at == armed));
        }
        if commit.refused.is_some() {
            continue;
        }
        for one in &commit.follow_ons {
            match one {
                Planned::ArmTimer { timer, at, .. } => {
                    let due = match at {
                        Value::Time(Time(ms)) => ms.small().and_then(|ms| u64::try_from(ms).ok()),
                        _ => None,
                    };
                    let due = due.unwrap_or_default();
                    every.push(due);
                    live.insert((commit.moved.as_ref(), timer), (commit.position, due));
                    if commit.moved.is_some() {
                        live.remove(&(None, timer));
                    }
                }
                Planned::CancelTimer { timer } => {
                    live.remove(&(commit.moved.as_ref(), timer));
                    live.remove(&(None, timer));
                }
                _ => {}
            }
        }
    }
    (live.into_values().map(|(_, due)| due).collect(), every)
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
