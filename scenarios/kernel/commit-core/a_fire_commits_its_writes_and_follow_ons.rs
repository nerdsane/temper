//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A timer's fire is a move, and its one commit holds all of it (L2-030, L2-042). Here a fire writes records,
//! spawns a child, arms a timer, cancels one, tells another actor and leaves an intent. On every view of every
//! log, the commit of a fire that happened holds each record it wrote, as it left them, and each follow-on it
//! left, in order; the commit of a fire its action refused holds neither; a fire names the commit that armed it;
//! and every commit names the actor's next due time as its log's rows leave it. So a fire's timers, intents and
//! messages can't vanish from its row.
//!
//! What a fire wrote is what the next move is decided on, so the script asks for moves only that write lets
//! through, and moves it stops, and has a later fire refused for the child an earlier fire spawned. It hands the
//! actor to another node between a fire and the timer that fire armed.
//!
//! That a fire's move is decided at the position it fills is `a_fire_is_checked_at_the_position_it_fills`'s to
//! hold. That a message or an intent in a commit is carried out is S-WORK-05's.
use super::fires::{
    ArmedInTheLog, Firing, Heard, Hearing, commits, left_by_the_fire, log_on, refused, script_then_faults, stopped,
    until_fires,
};
use super::orders::{LogRule, LogView, PAST_ANY_LEASE_MS, Watching, Workload, millis, name, request_of, under_faults};
use crate::Ending;
use std::collections::BTreeSet;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitCause, CommitRecord, WrittenRecord};
use temper_kernel::effects::WAKE_TIMER;
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};

const ORDER: &str = "fired";
const INHERITED: &str = "inherited";
const ORDERS: [&str; 3] = ["w0", "w1", "w2"];
const ACTIONS: [&str; 7] = ["Wait", "Hold", "Release", "Touch", "Reopen", "FinishLapse", "Remind"];
/// How long before a fire the script moves the order again, so what the fire copies is that move's.
const BEFORE_IT_FIRES_MS: u64 = 500;

#[derive(Debug, Default)]
struct FireHoldsItsMove {
    work: Workload,
    heard: Heard,
    /// The fires that happened, read whole, by action.
    happened: BTreeSet<String>,
    /// How many fires a log held as refused.
    refused_read: BTreeSet<(String, u64)>,
}

/// One record of this type a commit wrote, if it wrote just one.
fn wrote_one<'a>(commit: &'a CommitRecord, record: &str) -> Result<&'a WrittenRecord, String> {
    let mut of_it = commit.written.iter().filter(|one| one.record == name(record));
    match (of_it.next(), of_it.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(format!(
            "its move wrote one {record}, and its commit holds {:?}",
            commit.written
        )),
    }
}

fn is_status(variant: &str) -> Value {
    Value::Sum {
        variant: name(variant),
        payload: None,
    }
}

/// A field a commit wrote holds this value.
fn holds(written: &WrittenRecord, field: &str, wanted: &Value) -> Result<(), String> {
    let found = written.fields.get(&name(field));
    if found == Some(wanted) {
        return Ok(());
    }
    Err(format!(
        "its move left {} {field} {wanted:?}, and its commit holds {found:?}",
        written.record.as_str()
    ))
}

impl FireHoldsItsMove {
    /// What a fire that happened wrote and left. `seen` is what the order saw before it.
    fn holds_what_it_did(commit: &CommitRecord, actor: &str, seen: Option<&Value>) -> Result<(), String> {
        let left = left_by_the_fire(&commit.action, &commit.commit_time);
        if commit.follow_ons != left {
            return Err(format!(
                "its action leaves {left:?}, and its commit holds {:?}",
                commit.follow_ons
            ));
        }
        let wanted_rows = if commit.action == name("Expired") { 2 } else { 1 };
        if commit.written.len() != wanted_rows {
            return Err(format!(
                "its move wrote {wanted_rows} records, and its commit holds {:?}",
                commit.written
            ));
        }
        let order = wrote_one(commit, "Order")?;
        if order.id.as_str() != actor {
            return Err(format!("its move wrote the order {:?}", order.id));
        }
        let at = Value::Time(commit.commit_time.clone());
        holds(order, "updated", &at)?;
        if commit.action == name("Expired") {
            holds(order, "status", &is_status("Lapsed"))?;
            holds(wrote_one(commit, "Line")?, "status", &is_status("Fresh"))?;
            let Some(seen) = seen else {
                return Err("it fired on an order no commit saw".to_owned());
            };
            holds(order, "seen_then", seen)?;
        } else {
            holds(order, "status", &is_status("Open"))?;
            holds(order, "reminded", &at)?;
        }
        Ok(())
    }
}

impl Hearing for FireHoldsItsMove {
    fn ears(&mut self) -> &mut Heard {
        &mut self.heard
    }
}

impl LogRule for FireHoldsItsMove {
    fn heard(&mut self, event: &Event) {
        self.heard.event(event);
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        self.heard.read(view);
        let mut armed = ArmedInTheLog::default();
        let mut seen = None;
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
            let armed_at = armed.follow(commit);
            if commit.cause == CommitCause::Move(Cause::TimerFire) {
                if commit.fired.is_none() || commit.caused_by != armed_at || armed_at.is_none() {
                    return Err(format!(
                        "{}: it fires {:?} and names the commit at {:?} as its arming, and its log holds that at {armed_at:?}",
                        here(),
                        commit.fired,
                        commit.caused_by
                    ));
                }
                if commit.refused.is_none() {
                    Self::holds_what_it_did(commit, &view.actor, seen).map_err(|why| format!("{}: {why}", here()))?;
                    self.happened.insert(commit.action.as_str().to_owned());
                } else if !commit.written.is_empty() || !commit.follow_ons.is_empty() {
                    return Err(format!(
                        "{}: its action refused it, and its commit holds {:?} and {:?}",
                        here(),
                        commit.written,
                        commit.follow_ons
                    ));
                } else {
                    self.refused_read.insert((view.actor.clone(), commit.position));
                }
            }
            if commit.next_due.as_ref() != armed.soonest() {
                return Err(format!(
                    "{}: its commit says the actor is next due at {:?}, and its log holds {:?} armed, the soonest at {:?}",
                    here(),
                    commit.next_due.as_ref().map(millis),
                    armed.names(),
                    armed.soonest().map(millis)
                ));
            }
            let order = commit.written.iter().find(|one| one.record == name("Order"));
            if let Some(saw) = order.and_then(|order| order.fields.get(&name("seen"))) {
                seen = Some(saw);
            }
        }
        // The machine's own wake-up behind pending work is no timer of the IR's (S-WORK-01). Every other timer set
        // beside the log is one the log holds armed.
        let declared = view.timers.iter().map(String::as_str);
        let set: BTreeSet<&str> = declared.filter(|one| *one != WAKE_TIMER).collect();
        if !set.is_subset(&armed.names()) {
            return Err(format!(
                "{} on node {}: its log holds {:?} armed, and the timers set beside it are {set:?}",
                view.actor,
                view.node,
                armed.names()
            ));
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

type Checks = Watching<FireHoldsItsMove>;

fn script(sim: &mut Sim<Firing>, checks: &mut Checks, seed: u64) -> Result<(), Failure> {
    // A fire that does all a move can, after a move it reads.
    commits(sim, checks, seed, 1, ("Wait", ORDER, "fired-1"))?;
    sim.pass(BEFORE_IT_FIRES_MS, &[1, 2, 3], checks)?;
    commits(sim, checks, seed, 1, ("Touch", ORDER, "fired-2"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 1)?;

    // What it wrote is what the next moves are decided on: the status it left, and the child it made.
    refused(sim, checks, seed, 1, ("Release", ORDER, "fired-3"))?;
    commits(sim, checks, seed, 1, ("FinishLapse", ORDER, "fired-4"))?;
    let reopened = commits(sim, checks, seed, 1, ("Reopen", ORDER, "fired-5"))?;

    // The timer it armed fires, and is refused by the status the last request left.
    until_fires(sim, checks, seed, &[1, 2, 3], 2)?;
    let log = log_on(sim, seed, 1, ORDER)?;
    let reminded = log.iter().find(|commit| commit.position == reopened + 1);
    if !reminded.is_some_and(|commit| commit.refused.is_some() && commit.action == name("Reminded")) {
        return Err(stopped(
            sim,
            seed,
            format!("the timer a fire armed should have fired after {reopened} and been refused: {reminded:?}"),
        ));
    }

    // Armed again, it finds the child the earlier fire spawned, and is refused.
    commits(sim, checks, seed, 1, ("Hold", ORDER, "fired-6"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 3)?;
    if checks.rule.refused_read.len() != 2 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a fire for a child an earlier fire spawned should be refused, and the logs hold {:?} refused",
                checks.rule.refused_read
            ),
        ));
    }

    // Another node takes the actor between a fire and the timer it armed, and fires that as its own.
    commits(sim, checks, seed, 1, ("Wait", INHERITED, "inherited-1"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 4)?;
    sim.apply(Step::Crash(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    until_fires(sim, checks, seed, &[2, 3], 5)?;
    if !checks.rule.happened.contains("Reminded") {
        return Err(stopped(
            sim,
            seed,
            "no node that took the actor over fired the timer a fire armed".to_owned(),
        ));
    }
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), FireHoldsItsMove::default(), script)
}
