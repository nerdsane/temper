//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A timer's fire is a move like any other: one append that holds the whole of it, follow-on work included
//! and written in no second place (L2-030, L2-042). Here the orders' timers come due within a run, so they
//! fire. On every view of every log, a fire's commit runs as the identity its arming stored, under the
//! bundle and control position it ran under, keeps a key no caller can send and no other fire in that log
//! shares, and is in the log no more times than runs of it began. It consumes the arming it fires, so its
//! commit and every later one name the actor's next due time without that timer, and the timers set beside
//! the log are the ones the log holds armed. A fire its action refuses commits too, writes no record and
//! consumes its arming the same. A node that takes the actor over fires what it inherits by the same rules.
//!
//! What happens to a fire the runtime gives up on, and that one arming fires once, are S-WORK-02's and
//! S-WORK-03's to hold.
use super::orders::{
    BUNDLE, CONTROL_POSITION, LogRule, LogView, PAST_ANY_LEASE_MS, STEPS_UNDER_FAULTS, Watching, Workload, app,
    body_of, millis, move_of, request_of,
};
use crate::Ending;
use crate::workload::ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Failure, Options, Request, Schedule, Sim, Step};
use temper_step::{Planned, TransitionTable};

const ORDER: &str = "fired";
const ORDERS: [&str; 3] = ["f0", "f1", "f2"];
const ACTIONS: [&str; 7] = ["Wait", "Open", "Hold", "Release", "Remind", "Quiet", "Touch"];
/// How soon after the move that arms it each timer of these orders comes due.
const DUE_IN_MS: i128 = 2_000;
/// Long enough for every timer armed before it to come due and fire, and for a lease to be taken or lost.
const FIRES_WITHIN_MS: u64 = 2 * PAST_ANY_LEASE_MS;
/// How much time passes before looking again.
const LOOK_EVERY_MS: u64 = 1_000;

/// The orders' app, with its timers due soon enough to fire in a run.
fn app_due_soon() -> App {
    let mut app = app();
    for timer in &mut app.timers {
        timer.when = TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(DUE_IN_MS))),
        };
    }
    app
}

/// The real machine serving that app, as a host makes one.
#[derive(Debug)]
struct FiringOrders(MoveMachine);
impl Default for FiringOrders {
    fn default() -> Self {
        let serving = Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        };
        Self(MoveMachine::new(TransitionTable::new(app_due_soon()), serving))
    }
}
impl ActorMachine for FiringOrders {
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.start(txn)
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.0.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// A timer as the log holds it armed.
#[derive(Debug)]
struct Armed {
    due: Time,
    by: Principal,
}

#[derive(Debug)]
struct FireInItsCommit {
    app: App,
    work: Workload,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
    /// How many runs of each timer of each actor have begun.
    runs: BTreeMap<(String, String), u64>,
    /// The nodes that began a run of a timer.
    fired_on: BTreeSet<u64>,
    /// The fires read in a log, whole, by actor and position.
    fires_read: BTreeSet<(String, u64)>,
    /// How many of those a refusal ended.
    refused_read: BTreeSet<(String, u64)>,
}

impl FireInItsCommit {
    fn new() -> Self {
        Self {
            app: app_due_soon(),
            work: Workload::default(),
            reply: None,
            not_answered: None,
            runs: BTreeMap::new(),
            fired_on: BTreeSet::new(),
            fires_read: BTreeSet::new(),
            refused_read: BTreeSet::new(),
        }
    }

    /// The timer whose fire this action is.
    fn timer_fired_by(&self, commit: &CommitRecord) -> Result<Name, String> {
        let mut timers = self.app.timers.iter();
        let timer = timers.find(|timer| timer.fires == commit.action);
        timer
            .map(|timer| timer.name.clone())
            .ok_or_else(|| "its action is no timer's fire".to_owned())
    }

    fn holds_the_fire(commit: &CommitRecord, armed: Option<&Armed>) -> Result<(), String> {
        if !matches!(&commit.key, CommitKey::Kernel(key) if !key.is_empty()) {
            return Err(format!(
                "its commit keeps the key {:?}, and a fire's is one no caller can send",
                commit.key
            ));
        }
        let Some(armed) = armed else {
            return Err("it fires a timer its log does not hold armed".to_owned());
        };
        if commit.principal != armed.by {
            return Err(format!(
                "it ran as {:?}, and its arming stored {:?}",
                commit.principal, armed.by
            ));
        }
        if commit.bundle != BUNDLE || commit.control_position != CONTROL_POSITION {
            return Err(format!(
                "its commit says it ran under {:?} at {}",
                commit.bundle, commit.control_position
            ));
        }
        if commit.refused.is_some() && !commit.written.is_empty() {
            return Err("its action refused it, and its commit wrote records".to_owned());
        }
        Ok(())
    }
}

impl LogRule for FireInItsCommit {
    fn heard(&mut self, event: &Event) {
        match event {
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            Event::TimerStarted { node, actor, timer, .. } => {
                *self.runs.entry((actor.clone(), timer.clone())).or_default() += 1;
                self.fired_on.insert(*node);
            }
            _ => {}
        }
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut live: BTreeMap<Name, Armed> = BTreeMap::new();
        let mut keys = BTreeSet::new();
        let mut fires: BTreeMap<Name, u64> = BTreeMap::new();
        let mut last_time: Option<&Time> = None;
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
            if last_time.is_some_and(|last| commit.commit_time < *last) {
                return Err(format!("{}: its commit time went back", here()));
            }
            last_time = Some(&commit.commit_time);
            if commit.cause == CommitCause::Move(Cause::TimerFire) {
                let timer = self
                    .timer_fired_by(commit)
                    .map_err(|why| format!("{}: {why}", here()))?;
                let armed = live.remove(&timer);
                Self::holds_the_fire(commit, armed.as_ref()).map_err(|why| format!("{}: {why}", here()))?;
                if !keys.insert(&commit.key) {
                    return Err(format!("{}: another fire keeps its key {:?}", here(), commit.key));
                }
                let count = fires.entry(timer.clone()).or_default();
                *count += 1;
                let of_this = (view.actor.clone(), timer.as_str().to_owned());
                let runs = self.runs.get(&of_this).copied().unwrap_or(0);
                if *count > runs {
                    return Err(format!(
                        "{}: {} is in {count} commits of this log, and {runs} runs of it began",
                        here(),
                        timer.as_str()
                    ));
                }
                self.fires_read.insert((view.actor.clone(), commit.position));
                if commit.refused.is_some() {
                    self.refused_read.insert((view.actor.clone(), commit.position));
                }
            }
            for follow_on in &commit.follow_ons {
                match follow_on {
                    Planned::ArmTimer {
                        timer,
                        at: Value::Time(at),
                        ..
                    } => {
                        let armed = Armed {
                            due: at.clone(),
                            by: commit.principal.clone(),
                        };
                        live.insert(timer.clone(), armed);
                    }
                    Planned::CancelTimer { timer } => {
                        live.remove(timer);
                    }
                    _ => {}
                }
            }
            let soonest = live.values().map(|armed| &armed.due).min();
            if commit.next_due.as_ref() != soonest {
                return Err(format!(
                    "{}: its commit says the actor is next due at {:?}, and its log holds armed {:?}",
                    here(),
                    commit.next_due.as_ref().map(millis),
                    live.keys().map(Name::as_str).collect::<Vec<_>>()
                ));
            }
        }
        let set: BTreeSet<&str> = view.timers.iter().map(String::as_str).collect();
        let armed: BTreeSet<&str> = live.keys().map(Name::as_str).collect();
        // A timer whose run began and left no commit may have been given up, which S-WORK-03 journals.
        let given_up = |timer: &&&str| {
            let of_this = (view.actor.clone(), (**timer).to_owned());
            let began = self.runs.get(&of_this).copied().unwrap_or(0);
            let fired = fires.iter().find(|(name, _)| name.as_str() == **timer);
            began > fired.map_or(0, |(_, count)| *count)
        };
        let unset = armed.difference(&set).find(|timer| !given_up(timer));
        if !set.is_subset(&armed) || unset.is_some() {
            return Err(format!(
                "{} on node {}: its log holds {armed:?} armed, and the timers set beside it are {set:?}",
                view.actor, view.node
            ));
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

type Checks = Watching<FireInItsCommit>;

fn stopped(sim: &Sim<FiringOrders>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// This move commits, with no faults drawn and no time passing unless the work needs it.
fn commits(
    sim: &mut Sim<FiringOrders>,
    checks: &mut Checks,
    seed: u64,
    node: u64,
    request: &MoveRequest,
) -> Result<(), Failure> {
    checks.rule.reply = None;
    checks.rule.not_answered = None;
    sim.send(node, ORDER, &body_of(request), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.rule.reply.is_none() && checks.rule.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(|node| node.id()).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    let answer = checks.rule.reply.as_deref().map(MoveReply::from_bytes);
    if !matches!(answer, Some(Ok(MoveReply::Applied { .. }))) {
        let said = checks.rule.not_answered.take();
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} did not commit: it answered {answer:?}, and a caller heard {said:?}",
                request.action.as_str()
            ),
        ));
    }
    Ok(())
}

/// Time passes on these nodes until this many fires are in the log, every timer armed by now among them.
fn all_due_fire(
    sim: &mut Sim<FiringOrders>,
    checks: &mut Checks,
    seed: u64,
    nodes: &[u64],
    wanted: usize,
) -> Result<(), Failure> {
    let mut waited = 0;
    while checks.rule.fires_read.len() < wanted && waited < FIRES_WITHIN_MS {
        sim.pass(LOOK_EVERY_MS, nodes, checks)?;
        waited += LOOK_EVERY_MS;
    }
    let read = checks.rule.fires_read.len();
    if read < wanted {
        return Err(stopped(
            sim,
            seed,
            format!("{wanted} timers were due by now, and the log holds {read} fires"),
        ));
    }
    Ok(())
}

/// What a machine stores about its moves is its log. The timers set beside it are the seam's.
fn only_the_log_is_stored(sim: &Sim<FiringOrders>, seed: u64) -> Result<(), Failure> {
    let world = sim.world();
    for node in world.nodes() {
        let rows = node.rows(ORDER, b"").map_err(|why| stopped(sim, seed, why))?;
        for (key, _) in rows.iter().flatten() {
            if !key.starts_with(LOG_PREFIX) {
                let key = String::from_utf8_lossy(key);
                return Err(stopped(
                    sim,
                    seed,
                    format!("{ORDER} on node {} stores {key} outside its log", node.id()),
                ));
            }
        }
    }
    Ok(())
}

fn script(sim: &mut Sim<FiringOrders>, checks: &mut Checks, seed: u64) -> Result<(), Failure> {
    commits(sim, checks, seed, 1, &move_of("Wait", ORDER, "fired-1"))?;
    commits(sim, checks, seed, 1, &move_of("Remind", ORDER, "fired-2"))?;
    all_due_fire(sim, checks, seed, &[1, 2, 3], 2)?;

    // The same timer armed again is another arming, and its fire is another move.
    commits(sim, checks, seed, 1, &move_of("Remind", ORDER, "fired-3"))?;
    all_due_fire(sim, checks, seed, &[1, 2, 3], 3)?;

    // Its action refuses this fire, since the order has left the status it fires from.
    commits(sim, checks, seed, 1, &move_of("Remind", ORDER, "fired-4"))?;
    commits(sim, checks, seed, 1, &move_of("Release", ORDER, "fired-5"))?;
    all_due_fire(sim, checks, seed, &[1, 2, 3], 4)?;
    if checks.rule.refused_read.is_empty() {
        return Err(stopped(
            sim,
            seed,
            "a fire from a status its action does not start from left no refused commit".to_owned(),
        ));
    }

    // A person arms it, and the node that takes the actor over fires it as that person.
    let person = Principal::verified(CallerKind::Person, OpaqueId::new("person-2".to_owned()), None);
    let by_a_person = MoveRequest {
        principal: person,
        ..move_of("Hold", ORDER, "fired-6")
    };
    commits(sim, checks, seed, 1, &by_a_person)?;
    only_the_log_is_stored(sim, seed)?;
    sim.apply(Step::Crash(1), checks)?;
    checks.rule.fired_on.clear();
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    commits(sim, checks, seed, 2, &move_of("Touch", ORDER, "fired-7"))?;
    all_due_fire(sim, checks, seed, &[2, 3], 5)?;
    if checks.rule.fired_on.is_empty() {
        return Err(stopped(
            sim,
            seed,
            "no node that took the actor over ran the timer it inherited".to_owned(),
        ));
    }
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    };
    let mut checks = Watching::with(FireInItsCommit::new());
    let mut sim = match Sim::<FiringOrders>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| sim.run(&mut checks));
    ending(&sim, went.err(), Ok(()))
}
