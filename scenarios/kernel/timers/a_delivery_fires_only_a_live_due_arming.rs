//! covers = ["S-WORK-02"]
//! route = "dst"
//!
//! A delivery only wakes the machine: it fires an arming only if the log holds it live and only once commit time
//! has reached its due time, whatever the host delivers and however often, so each arming fires at most once
//! (L2-055, L2-065). The seam lets a host deliver a timer again, and the pinned runtime never does, so the
//! simulator does it for it: a row before its time, the row of an arming already fired, and the row of an arming
//! since replaced, by the same name as the live one. Then the same under the seed's faults, with crashes and
//! takeovers around each repeat. Read from the log that survives, each arming fired at most once, none before it
//! was due, each fire names the commit that armed it, and no fire's key repeats.
use super::tickets::{
    NODES, Tickets, WATCHED_MS, Watching, Work, faults_here, is_fire, live_armings, log_when_asked, moved, scripted,
    settle, stopped, watch,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::values::{Name, Time, Value};
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_sim::{Failure, FaultKind, Options, Sim, Step};
use temper_step::Planned;

const QUIET: &str = "quiet-ticket";
const UNDER_FAULTS: &str = "faulted-ticket";
const EXPIRY: &str = "expiry";
const REMINDER: &str = "reminder";
/// What the harness says once it has made such a delivery.
const A_CHOSEN_DELIVERY: &str = "a host delivered a timer of its own choosing";
const ROUNDS: usize = 8;
const STEPS_PER_ROUND: usize = 250;
const WORK_UNDER_FAULTS: [&str; 5] = ["Rehold", "Release", "Remind", "Quiet", "Note"];
const MOVES_UNDER_FAULTS: u64 = 40;
/// How far time moves between looks at a log, short enough to see one fire before the next is due.
const LOOK_EVERY_MS: u64 = 2_000;
const LOOKS: usize = 60;

fn deliver(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    ticket: &str,
    timer: &str,
    again: bool,
) -> Result<(), Failure> {
    let step = Step::DeliverTimer {
        actor: ticket.to_owned(),
        timer: timer.to_owned(),
        again,
    };
    sim.apply(step, checks)
}

/// How many fires this log holds of this action.
fn fires_of(log: &[CommitRecord], action: &str) -> usize {
    let fired = log.iter().filter(|commit| is_fire(commit));
    fired.filter(|commit| commit.action.as_str() == action).count()
}

/// Time passes until this ticket's log holds so many fires of this action.
fn time_passes_until(
    sim: &mut Sim<Tickets>,
    checks: &mut Watching,
    seed: u64,
    (ticket, action, fires): (&str, &str, usize),
) -> Result<Vec<CommitRecord>, Failure> {
    for _ in 0..LOOKS {
        sim.pass(LOOK_EVERY_MS, &NODES, checks)?;
        let log = checks.longest.get(ticket).map(|view| view.commits.as_slice());
        if let Some(log) = log.filter(|log| fires_of(log, action) >= fires) {
            return Ok(log.to_vec());
        }
    }
    Err(stopped(
        sim,
        seed,
        format!("{ticket} was due {fires} fires of {action}, and they never came"),
    ))
}

/// One arming, as the commit that made it left it.
struct Armed {
    timer: Name,
    due: Time,
}

/// The rules on a log, taken from its commits alone, not from the machine's fold.
fn each_arming_fired_once_when_due(log: &[CommitRecord]) -> Result<(), String> {
    let mut armed: BTreeMap<u64, Vec<Armed>> = BTreeMap::new();
    let mut fired: BTreeMap<(u64, Name), u64> = BTreeMap::new();
    let mut keys: BTreeMap<&CommitKey, u64> = BTreeMap::new();
    for commit in log {
        if is_fire(commit) {
            let Some(arming) = commit.caused_by() else {
                return Err(format!(
                    "the fire of {} at {} names no arming, so it fired one its log did not hold live",
                    commit.action.as_str(),
                    commit.position
                ));
            };
            let Some(timer) = commit.fired.clone() else {
                return Err(format!("the fire at {} spent no timer", commit.position));
            };
            let holding = armed.get(&arming).into_iter().flatten();
            let Some(one) = holding.into_iter().find(|one| one.timer == timer) else {
                return Err(format!(
                    "the fire at {} names the arming at {arming}, which armed no {}",
                    commit.position,
                    timer.as_str()
                ));
            };
            if commit.commit_time < one.due {
                return Err(format!(
                    "the fire at {} committed at {:?}, before its arming's due time {:?}",
                    commit.position, commit.commit_time, one.due
                ));
            }
            if let Some(first) = fired.insert((arming, timer.clone()), commit.position) {
                return Err(format!(
                    "the arming of {} at {arming} fired at {first} and again at {}",
                    timer.as_str(),
                    commit.position
                ));
            }
            if let Some(first) = keys.insert(&commit.key, commit.position) {
                return Err(format!("the fires at {first} and {} keep one key", commit.position));
            }
        }
        for follow_on in &commit.follow_ons {
            if let Planned::ArmTimer {
                timer,
                at: Value::Time(due),
                ..
            } = follow_on
            {
                let one = Armed {
                    timer: timer.clone(),
                    due: due.clone(),
                };
                armed.entry(commit.position).or_default().push(one);
            }
        }
    }
    Ok(())
}

fn with_no_faults(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (1, QUIET), "Hold")?;
    moved(sim, checks, seed, (1, QUIET), "Remind")?;
    // Before its time: the reminder's run delivers the expiry, which is not due, and nothing of it may show.
    deliver(sim, checks, QUIET, EXPIRY, false)?;
    let log = time_passes_until(sim, checks, seed, (QUIET, "Reminded", 1))?;
    each_arming_fired_once_when_due(&log).map_err(|why| stopped(sim, seed, why))?;
    // The row of an arming since replaced, by the name of the live one.
    moved(sim, checks, seed, (1, QUIET), "Remind")?;
    deliver(sim, checks, QUIET, REMINDER, true)?;
    let log = time_passes_until(sim, checks, seed, (QUIET, "Reminded", 2))?;
    each_arming_fired_once_when_due(&log).map_err(|why| stopped(sim, seed, why))?;
    // The row of an arming already fired: the expiry's run delivers it, and it must find nothing.
    deliver(sim, checks, QUIET, REMINDER, true)?;
    let log = time_passes_until(sim, checks, seed, (QUIET, "Expire", 1))?;
    each_arming_fired_once_when_due(&log).map_err(|why| stopped(sim, seed, why))?;
    if !sim.reached(A_CHOSEN_DELIVERY) {
        return Err(stopped(
            sim,
            seed,
            "the host delivered nothing of its own choosing: nothing tested".to_owned(),
        ));
    }
    let reminded = fires_of(&log, "Reminded");
    if reminded != 2 {
        return Err(stopped(
            sim,
            seed,
            format!("{QUIET} armed its reminder twice, and its log holds {reminded} fires of it"),
        ));
    }
    Ok(())
}

fn under_faults(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (1, UNDER_FAULTS), "Hold")?;
    checks.work = Some(Work {
        tickets: &[UNDER_FAULTS],
        actions: &WORK_UNDER_FAULTS,
        left: MOVES_UNDER_FAULTS,
    });
    for round in 0..ROUNDS {
        let timer = if round % 2 == 0 { REMINDER } else { EXPIRY };
        deliver(sim, checks, UNDER_FAULTS, timer, round % 3 != 0)?;
        sim.run(checks)?;
    }
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    let log = log_when_asked(sim, checks, seed, UNDER_FAULTS)?;
    each_arming_fired_once_when_due(&log).map_err(|why| stopped(sim, seed, why))?;
    let live = live_armings(&log);
    if !live.is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!("{UNDER_FAULTS} has {live:?} still live, with nothing to stop it firing"),
        ));
    }
    Ok(())
}

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    with_no_faults(sim, checks, seed)?;
    under_faults(sim, checks, seed)
}

pub fn run(seed: u64) -> Ending {
    // A request a frame delivers twice commits twice until a key dedups (S-COMMIT-03), and what is owed for one
    // reply is then not what a check let go for it. That is no timer's, and it is held where it is built.
    let once = |kind: &FaultKind| *kind != FaultKind::MessageDuplicated;
    let options = Options {
        faults: faults_here().into_iter().filter(once).collect(),
        steps: STEPS_PER_ROUND,
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
