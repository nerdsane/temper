//! covers = ["S-WORK-01", "S-WORK-05", "S-COMMIT-05"]
//! route = "dst"
//!
//! A follow-on may depend on the status its move leaves, which the one step computes and the move's commit keeps, and it
//! happens exactly then and never otherwise. A pager's touch leaves it where it was: from ringing it arms the nag again and
//! nudges the pager, and from quiet it does neither. A press that leaves it ringing nudges it, and the third press leaves
//! it silenced and ends the nag. A script asks each of those of one pager, the node holding it dying in the middle, and
//! leaves another ringing so its nag fires and arms itself again; the seed's workload asks them of many more under the
//! seed's faults; all of it through the one loader, the real door and the real machine as a node's program runs them. Once
//! the faults end, on every pager's log: each move's commit holds the follow-ons the text gives for the status it left
//! and no other; each nudge is the delivery of a move that left its pager ringing, read from that move's commit and not
//! from what the pager came to after, and each such move's nudge came once; each fire of the nag spent an arming a commit
//! made by what the text says; and the silenced pager has no nag left set.
use std::collections::BTreeMap;

use temper_ir::kinds::principal::Cause;
use temper_ir::values::Value;
use temper_kernel::commit::CommitRecord;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Request, Sim};
use temper_step::Planned;

use super::held_logs::{held_log, kill_holder, timers_held, up, variant, wrote};
use super::running::{Run, STEPS, ask, committed, ended, started_as_a_node_runs, stopped};
use super::table_workload::scripted_on;
use super::texts::PAGERS;
use super::touring::faults_then_quiet;
use crate::Ending;

/// The pager the script presses until it is silenced, and the one it leaves ringing.
const PRESSED: &str = "p";
const RINGING: &str = "q";
const NAG: &str = "nagging";
/// Past two of the nag's 30-second waits.
const NAGGED_MS: u64 = 75_000;
/// Tries at reading a pager's timers while a handler has its database open.
const TIMER_LOOKS: usize = 10;

/// A move a script asks of a pager the door names.
fn on(pager: &str, action: &str, key: &str) -> Request {
    scripted_on(&format!("Pager-{pager}"), pager, "Pager", action, vec![], key)
}

/// The actor of a pager a commit has shown: the door's name for the two the script made, and the id for the workload's.
fn actor_of(pager: &str) -> String {
    if pager == PRESSED || pager == RINGING {
        format!("Pager-{pager}")
    } else {
        pager.to_owned()
    }
}

/// What the text says follows a move of this action that left its pager in this status, in its order.
fn follows(action: &str, left: &str) -> Vec<String> {
    let said: &[&str] = match (action, left) {
        ("ring" | "nag", _) => &["arm nagging"],
        ("touch", "Ringing") => &["arm nagging", "intent nudge"],
        ("press", "Ringing") => &["intent nudge"],
        ("press", "Silenced") => &["cancel nagging"],
        _ => &[],
    };
    said.iter().map(|one| (*one).to_owned()).collect()
}

fn shape(planned: &Planned<Value>) -> String {
    match planned {
        Planned::ArmTimer { timer, .. } => format!("arm {}", timer.as_str()),
        Planned::CancelTimer { timer } => format!("cancel {}", timer.as_str()),
        Planned::Intent { action, .. } => format!("intent {}", action.as_str()),
        other => format!("{other:?}"),
    }
}

/// The status a commit left its pager in, if it is a move that wrote it.
fn left_by<'a>(commit: &'a CommitRecord, pager: &str) -> Option<&'a str> {
    if commit.refused.is_some() {
        return None;
    }
    wrote(commit, "Pager", pager).and_then(|one| variant(&one.fields, "status"))
}

/// What one pager's log holds of its follow-ons is what the status each move left says, and each happened once. Counts
/// each kind of move by the status it left.
fn as_each_status_left_says(
    sim: &Sim<ServedMachine>,
    seed: u64,
    (pager, log): (&str, &[CommitRecord]),
    tally: &mut BTreeMap<(String, String), u64>,
) -> Result<(), Failure> {
    let wrong = |why: String| stopped(sim, seed, format!("{}: {why}", actor_of(pager)));
    let at = |position: u64| log.iter().find(|commit| commit.position == position);
    for commit in log {
        let Some(left) = left_by(commit, pager) else {
            continue;
        };
        let want = follows(commit.action.as_str(), left);
        let have: Vec<String> = commit.follow_ons.iter().map(shape).collect();
        if have != want {
            return Err(wrong(format!(
                "{} at {} left it {left} and its commit holds {have:?}, where the text gives {want:?}",
                commit.action.as_str(),
                commit.position
            )));
        }
        *tally
            .entry((commit.action.as_str().to_owned(), left.to_owned()))
            .or_default() += 1;
    }
    let mut nudged: BTreeMap<u64, u64> = BTreeMap::new();
    for commit in log {
        if commit.cause.of_move() != Some(Cause::IntentDelivery) {
            continue;
        }
        if commit.action.as_str() != "nudge" {
            return Err(wrong(format!(
                "an intent at {} delivered {}, and only a nudge is ever sent as one",
                commit.position,
                commit.action.as_str()
            )));
        }
        let cause = commit.caused_by.and_then(at);
        let sent_it = cause.and_then(|cause| left_by(cause, pager).map(|left| (cause.action.as_str(), left)));
        if !matches!(sent_it, Some(("touch" | "press", "Ringing"))) {
            return Err(wrong(format!(
                "the nudge at {} came from {:?}, which left {sent_it:?}, and only a touch or press that left it ringing nudges it",
                commit.position, commit.caused_by
            )));
        }
        if let Some(cause) = commit.caused_by {
            *nudged.entry(cause).or_default() += 1;
        }
    }
    for commit in log {
        let sends = matches!(
            (commit.action.as_str(), left_by(commit, pager)),
            ("touch" | "press", Some("Ringing"))
        );
        let came = nudged.get(&commit.position).copied().unwrap_or(0);
        if (sends && came != 1) || (!sends && came != 0) {
            return Err(wrong(format!(
                "{} at {} left it {:?}, and {came} nudges came of it",
                commit.action.as_str(),
                commit.position,
                left_by(commit, pager)
            )));
        }
    }
    for commit in log
        .iter()
        .filter(|commit| commit.fired.as_ref().is_some_and(|timer| timer.as_str() == NAG))
    {
        let armed = commit.caused_by.and_then(at);
        let armed_it = armed.is_some_and(|armed| armed.follow_ons.iter().any(|one| shape(one) == "arm nagging"));
        if !armed_it {
            return Err(wrong(format!(
                "a fire of the nag at {} spent the arming at {:?}, which armed no nag",
                commit.position, commit.caused_by
            )));
        }
        *tally.entry(("fire".to_owned(), NAG.to_owned())).or_default() += 1;
    }
    Ok(())
}

/// The silenced pager has no nag left set, once a handler lets its timers be read.
fn no_nag_left(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let actor = actor_of(PRESSED);
    for _ in 0..TIMER_LOOKS {
        match timers_held(sim, &actor).map_err(|why| stopped(sim, seed, why))? {
            Some(timers) if timers.iter().any(|timer| timer == NAG) => {
                return Err(stopped(
                    sim,
                    seed,
                    format!("{actor} is silenced and its timers still hold {timers:?}"),
                ));
            }
            Some(_) => return Ok(()),
            None => {
                let nodes = up(sim);
                sim.pass(1_000, &nodes, run)?;
            }
        }
    }
    Err(stopped(
        sim,
        seed,
        format!("{actor}'s timers could not be read on its holder"),
    ))
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let pressed = [
        "set_up", "touch", "ring", "touch", "kill", "press", "touch", "press", "press",
    ];
    for (at, action) in pressed.into_iter().enumerate() {
        if action == "kill" {
            kill_holder(sim, run, seed, &actor_of(PRESSED))?;
            continue;
        }
        let reply = ask(sim, run, seed, &on(PRESSED, action, &format!("script-{PRESSED}-{at}")))?;
        committed(sim, seed, action, &reply)?;
    }
    for (at, action) in ["set_up", "touch", "touch", "ring"].into_iter().enumerate() {
        let reply = ask(sim, run, seed, &on(RINGING, action, &format!("script-{RINGING}-{at}")))?;
        committed(sim, seed, action, &reply)?;
    }
    // Two of the nag's waits, with nothing asking, so it fires and arms itself again before the workload can touch it.
    let nodes = up(sim);
    sim.pass(NAGGED_MS, &nodes, run)?;
    faults_then_quiet(sim, run)?;

    let mut pagers: Vec<String> = run
        .checks
        .seen
        .records
        .iter()
        .filter(|(record, _)| record.as_str() == "Pager")
        .map(|(_, id)| id.as_str().to_owned())
        .collect();
    pagers.sort();
    pagers.dedup();
    let mut tally = BTreeMap::new();
    let mut scripted = BTreeMap::new();
    let mut rung = BTreeMap::new();
    for pager in &pagers {
        let wake = scripted_on(
            &actor_of(pager),
            pager,
            "Pager",
            "set_up",
            vec![],
            &format!("script-wake-{pager}"),
        );
        let log = held_log(sim, run, seed, &actor_of(pager), &wake)?;
        let counts = if pager == PRESSED {
            &mut scripted
        } else if pager == RINGING {
            &mut rung
        } else {
            &mut tally
        };
        as_each_status_left_says(sim, seed, (pager, &log), counts)?;
        if pager == PRESSED {
            let last = log.iter().rev().find_map(|commit| left_by(commit, pager));
            if last != Some("Silenced") {
                return Err(stopped(
                    sim,
                    seed,
                    format!("{} was pressed three times and is {last:?}", actor_of(pager)),
                ));
            }
            no_nag_left(sim, run, seed)?;
        }
    }
    for wanted in [
        ("touch", "Quiet"),
        ("touch", "Ringing"),
        ("press", "Ringing"),
        ("press", "Silenced"),
    ] {
        let key = (wanted.0.to_owned(), wanted.1.to_owned());
        if scripted.get(&key).copied().unwrap_or(0) == 0 {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{}'s log holds no {} that left it {}, which the script asked: {scripted:?}",
                    actor_of(PRESSED),
                    wanted.0,
                    wanted.1
                ),
            ));
        }
    }
    if rung.get(&("fire".to_owned(), NAG.to_owned())).copied().unwrap_or(0) < 2 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} was left ringing past two of its nag's waits, and its log holds {rung:?}",
                actor_of(RINGING)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, PAGERS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), Ok(()))
}
