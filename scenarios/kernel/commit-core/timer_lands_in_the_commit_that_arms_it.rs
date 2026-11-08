//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A move into a timed status commits its timer in the one append that holds the move, so no crash can
//! leave a committed move with no timer (L2-030), and a record made straight into a timed status arms one
//! too (L2-042). On every view of every log, each commit holds the timers its move armed, with their due
//! times from its commit time, and its actor's next due time, and a log that says a timer is due has one
//! set beside it: in the one transaction, the view after any crash shows both or neither. A node that takes
//! the actor over finds them both.
use super::orders::{
    EXPIRY_MS, LogRule, LogView, Orders, PAST_ANY_LEASE_MS, REMINDER_MS, Watching, Workload, applied, ask, body_of,
    log_on, millis, move_of, name, request_of, script_then_faults, stopped, time_of, under_faults,
};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::CommitRecord;
use temper_sim::{Failure, Request, Schedule, Sim, Step};
use temper_step::Planned;

const ORDERS: [&str; 3] = ["w0", "w1", "w2"];
const ACTIONS: [&str; 7] = ["Wait", "Open", "Hold", "Release", "Remind", "Quiet", "Touch"];

#[derive(Debug, Default)]
struct TimerInItsCommit {
    work: Workload,
    /// The nodes that saw a log with a timer due, and its timer beside it.
    due_seen_on: BTreeSet<u64>,
}

/// The timer this action's move must arm, and how long after its commit time that comes due.
fn armed_by(action: &Name) -> Option<(&'static str, i128)> {
    match action.as_str() {
        "Wait" | "Hold" => Some(("expiry", EXPIRY_MS)),
        "Remind" => Some(("reminder", REMINDER_MS)),
        _ => None,
    }
}

/// The timer this action's move must cancel.
fn cancelled_by(action: &Name) -> Option<&'static str> {
    match action.as_str() {
        "Release" => Some("expiry"),
        "Quiet" => Some("reminder"),
        _ => None,
    }
}

fn holds_the_move(commit: &CommitRecord) -> Result<(), String> {
    if let Some((timer, after)) = armed_by(&commit.action) {
        let due = Value::Time(time_of(millis(&commit.commit_time) + after));
        let armed = |one: &Planned<Value>| matches!(one, Planned::ArmTimer { timer: of, at, .. } if *of == name(timer) && *at == due);
        if !commit.follow_ons.iter().any(armed) {
            return Err(format!(
                "its move went into a timed status and its commit holds no {timer} due {after} ms on: it holds {:?}",
                commit.follow_ons
            ));
        }
    }
    if let Some(timer) = cancelled_by(&commit.action) {
        let cancelled = |one: &Planned<Value>| matches!(one, Planned::CancelTimer { timer: of } if *of == name(timer));
        if !commit.follow_ons.iter().any(cancelled) {
            return Err(format!(
                "its move left a timed status and its commit does not cancel {timer}: it holds {:?}",
                commit.follow_ons
            ));
        }
    }
    Ok(())
}

impl LogRule for TimerInItsCommit {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut live: BTreeMap<Name, Time> = BTreeMap::new();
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
            for follow_on in &commit.follow_ons {
                match follow_on {
                    Planned::ArmTimer {
                        timer,
                        at: Value::Time(at),
                        ..
                    } => {
                        live.insert(timer.clone(), at.clone());
                    }
                    Planned::CancelTimer { timer } => {
                        live.remove(timer);
                    }
                    _ => {}
                }
            }
            if commit.cause.of_move() != Some(Cause::Request) {
                continue;
            }
            holds_the_move(commit).map_err(|why| format!("{}: {why}", here()))?;
            let soonest = live.values().min();
            if commit.next_due.as_ref() != soonest {
                return Err(format!(
                    "{}: its commit says the actor is next due at {:?}, and its timers say {soonest:?}",
                    here(),
                    commit.next_due
                ));
            }
        }
        if let Some(due) = view.commits.last().and_then(|last| last.next_due.as_ref()) {
            if view.timers.is_empty() {
                return Err(format!(
                    "{} on node {}: its log says a timer is due at {due:?} and no timer is set",
                    view.actor, view.node
                ));
            }
            self.due_seen_on.insert(view.node);
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<TimerInItsCommit>, seed: u64) -> Result<(), Failure> {
    let reply = ask(
        sim,
        checks,
        seed,
        (1, "made"),
        &body_of(&move_of("Wait", "made", "made-1")),
    )?;
    applied(sim, seed, "a record's first move into a timed status", &reply)?;
    let made = log_on(sim, seed, 1, "made")?;
    let due = made.last().and_then(|last| last.next_due.as_ref()).map(millis);
    let earliest = {
        let world = sim.world();
        let nodes = world.nodes();
        let on_1 = nodes.iter().find(|node| node.id() == 1);
        on_1.and_then(|node| node.earliest_timer_ms("made"))
    };
    if due.is_none() || earliest.map(i128::from) != due {
        return Err(stopped(
            sim,
            seed,
            format!("a first move into a timed status left its log due at {due:?} and its timer due at {earliest:?}"),
        ));
    }

    for (action, key) in [("Open", "moved-1"), ("Hold", "moved-2")] {
        let reply = ask(
            sim,
            checks,
            seed,
            (1, "moved"),
            &body_of(&move_of(action, "moved", key)),
        )?;
        applied(sim, seed, action, &reply)?;
    }
    sim.apply(Step::Crash(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    let reply = ask(
        sim,
        checks,
        seed,
        (2, "moved"),
        &body_of(&move_of("Remind", "moved", "moved-3")),
    )?;
    applied(sim, seed, "a move after a takeover", &reply)?;
    if !checks.rule.due_seen_on.contains(&2) {
        return Err(stopped(
            sim,
            seed,
            "the node that took over never saw the log's timer due with its timer set".to_owned(),
        ));
    }
    for (action, key) in [("Quiet", "moved-4"), ("Release", "moved-5")] {
        let reply = ask(
            sim,
            checks,
            seed,
            (2, "moved"),
            &body_of(&move_of(action, "moved", key)),
        )?;
        applied(sim, seed, action, &reply)?;
    }
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), TimerInItsCommit::default(), script)
}
