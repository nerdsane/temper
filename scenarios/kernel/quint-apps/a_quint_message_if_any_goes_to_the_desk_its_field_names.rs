//! covers = ["S-COMMIT-01", "S-COMMIT-05", "S-WORK-05"]
//! route = "dst"
//!
//! A follow-on sent only when an optional Id field holds an Id, `SendToRecordIfAny`, goes to the record that Id names and
//! is left out of the commit while the field holds none. A ticket here names the desk watching it, or none, and a nudge
//! tells that desk and asks for its own count by an intent. So a nudge of a watched ticket commits one message to its desk
//! and then the intent, and a nudge of a ticket nobody watches commits the intent alone. Passing a ticket on tells the desk
//! that watched it before the move, as the record was, and not the one it is passed to, so a ticket nobody watched sends
//! nothing as it is passed on, and its next nudge tells its new desk. A desk the field names that nobody opened is still
//! the one the message goes to, and refuses it there. Each record is asked and read as a node's door does, by its type and
//! id; the node holding the first ticket dies once the script is done, and the seed's workload runs under the seed's
//! faults, all through the one loader, the real door and the real machine as a node's program runs them. Once the faults
//! end, each message the script's moves sent was decided once by the desk it names and by no other, and ended once in its
//! ticket's log on the path for how it was decided, and each count came once.
use temper_ir::values::Value;
use temper_kernel::commit::{CommitRecord, MessageEnded, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Request, Sim};

use super::desks::{Sent, actor, asked, at, carried, commits, decided, desk, ends, log_of, planned, watcher};
use super::held_logs::{any_log_under, kill_holder, name, wrote};
use super::running::{Run, STEPS, ended, started_as_a_node_runs, stopped};
use super::texts::WATCHERS;
use super::touring::faults_then_quiet;
use crate::Ending;

const FRONT: &str = "d-front";
const BACK: &str = "d-back";
/// A desk a ticket names that nobody opens.
const GONE: &str = "d-gone";
const WATCHED: &str = "t-watched";
const ALONE: &str = "t-alone";
const PASSED: &str = "t-passed";

/// What one scripted move of a ticket planned, and how its message, if it sent one, must have ended.
struct Expected {
    ticket: &'static str,
    position: u64,
    /// The desk its one message goes to, and whether that desk is there to apply it; none if it sends none.
    desk: Option<(&'static str, bool)>,
    /// Whether it asks for its count, after the message if there is one.
    counts: bool,
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<Vec<Expected>, Failure> {
    let mut key = 0;
    let mut next = || {
        key += 1;
        format!("script-{key}")
    };
    for id in [FRONT, BACK] {
        commits(sim, run, seed, &asked("Desk", id, "open_desk", vec![], &next()))?;
    }
    for id in [WATCHED, ALONE, PASSED] {
        commits(sim, run, seed, &asked("Ticket", id, "raise", vec![], &next()))?;
    }
    let watch = |id: &'static str, on: &str, key: String| asked("Ticket", id, "watch", vec![("desk", desk(on))], &key);
    let pass_on =
        |id: &'static str, to: &str, key: String| asked("Ticket", id, "pass_on", vec![("desk", desk(to))], &key);
    let nudge = |id: &'static str, key: String| asked("Ticket", id, "nudge", vec![], &key);
    commits(sim, run, seed, &watch(WATCHED, FRONT, next()))?;
    commits(sim, run, seed, &watch(PASSED, BACK, next()))?;

    let mut expected = Vec::new();
    type Sends = (&'static str, Option<(&'static str, bool)>, bool);
    let mut moved = |sim: &mut Sim<ServedMachine>, run: &mut Run, request: Request, (ticket, desk, counts): Sends| {
        let position = commits(sim, run, seed, &request)?;
        expected.push(Expected {
            ticket,
            position,
            desk,
            counts,
        });
        Ok::<(), Failure>(())
    };
    // Watched by the front desk: one message there, then the count.
    moved(sim, run, nudge(WATCHED, next()), (WATCHED, Some((FRONT, true)), true))?;
    // Watched by nobody: the count alone.
    moved(sim, run, nudge(ALONE, next()), (ALONE, None, true))?;
    // Watched by the back desk before the move, passed to the front one: the back desk hears.
    moved(
        sim,
        run,
        pass_on(PASSED, FRONT, next()),
        (PASSED, Some((BACK, true)), false),
    )?;
    // Watched by nobody before the move, passed to the back desk: nothing is sent.
    moved(sim, run, pass_on(ALONE, BACK, next()), (ALONE, None, false))?;
    // Now watched by the back desk: one message there.
    moved(sim, run, nudge(ALONE, next()), (ALONE, Some((BACK, true)), true))?;
    // Now watched by the front desk, which it was passed to.
    moved(sim, run, nudge(PASSED, next()), (PASSED, Some((FRONT, true)), true))?;
    // Watched by a desk nobody opened: the message still goes to it, and is refused there.
    commits(sim, run, seed, &watch(WATCHED, GONE, next()))?;
    moved(sim, run, nudge(WATCHED, next()), (WATCHED, Some((GONE, false)), true))?;
    // Watched by nobody again.
    commits(sim, run, seed, &asked("Ticket", PASSED, "unwatch", vec![], &next()))?;
    moved(sim, run, nudge(PASSED, next()), (PASSED, None, true))?;

    kill_holder(sim, run, seed, &actor("Ticket", WATCHED))?;
    faults_then_quiet(sim, run)?;
    Ok(expected)
}

/// What the commit of one scripted move planned: one message to the desk it names, or none, and the count after it.
fn planned_as_expected(
    sim: &Sim<ServedMachine>,
    seed: u64,
    commit: &CommitRecord,
    expected: &Expected,
) -> Result<Option<Sent>, Failure> {
    let ticket = actor("Ticket", expected.ticket);
    let (mut sent, intents) = planned(commit);
    let wanted_intents: Vec<String> = if expected.counts {
        vec!["count".to_owned()]
    } else {
        vec![]
    };
    let sent_to: Vec<&Value> = sent.iter().map(|one| &one.to).collect();
    let right = match expected.desk {
        Some((id, _)) => sent_to == [&desk(id)] && sent.iter().all(|one| one.action == "hear" && one.step == 0),
        None => sent.is_empty(),
    };
    let follow_ons = usize::from(expected.desk.is_some()) + usize::from(expected.counts);
    if !right || intents != wanted_intents || commit.follow_ons.len() != follow_ons {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ticket}'s {} at {} should send one message to {:?} and then {wanted_intents:?}, and its commit holds {:?}",
                commit.action.as_str(),
                commit.position,
                expected.desk.map(|(id, _)| actor("Desk", id)),
                commit.follow_ons
            ),
        ));
    }
    Ok(sent.pop())
}

/// The message one scripted move sent was decided once by the desk it names, as that desk could, and by no other desk
/// here, and ended once in its ticket's log on the path for that.
fn ended_where_it_went(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    (expected, sent, log): (&Expected, &Sent, &[CommitRecord]),
) -> Result<(), Failure> {
    let ticket = actor("Ticket", expected.ticket);
    let Some((to, there)) = expected.desk else {
        return Ok(());
    };
    for other in [FRONT, BACK, GONE] {
        let desk_log = log_of(sim, run, seed, ("Desk", other, other != GONE))?;
        let decisions = decided(&desk_log, &sent.key);
        let wanted: Vec<Option<RefusedFor>> = match (other == to, there) {
            (false, _) => vec![],
            (true, true) => vec![None],
            (true, false) => vec![Some(RefusedFor::NoSuchRecord)],
        };
        if decisions != wanted {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket}'s message from {} to {} should be decided {wanted:?} in {}, and it holds {decisions:?}",
                    expected.position,
                    actor("Desk", to),
                    actor("Desk", other)
                ),
            ));
        }
    }
    let heard = ends(log, expected.position, sent.step);
    let path = if there { "told" } else { "turned" };
    let on_its_path = match &heard[..] {
        [(took, MessageEnded::Applied)] => there && took == path,
        [(took, MessageEnded::Refused { reason })] => !there && *reason == RefusedFor::NoSuchRecord && took == path,
        _ => false,
    };
    if !on_its_path {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ticket}'s message from {} to {} ended {heard:?} in its log, and it should end once by {path}",
                expected.position,
                actor("Desk", to)
            ),
        ));
    }
    Ok(())
}

fn holds(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64, expected: &[Expected]) -> Result<(), Failure> {
    for one in expected {
        let ticket = actor("Ticket", one.ticket);
        let log = log_of(sim, run, seed, ("Ticket", one.ticket, true))?;
        let commit = at(sim, seed, (&ticket, &log), one.position)?.clone();
        if commit.refused.is_some() || wrote(&commit, "Ticket", one.ticket).is_none() {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket}'s {} at {} was answered as applied, and its commit holds {:?}",
                    commit.action.as_str(),
                    one.position,
                    commit.refused
                ),
            ));
        }
        let sent = planned_as_expected(sim, seed, &commit, one)?;
        if let Some(sent) = &sent {
            ended_where_it_went(sim, run, seed, (one, sent, &log))?;
        } else {
            let steps = 0..u64::try_from(commit.follow_ons.len()).unwrap_or(u64::MAX);
            let heard: Vec<_> = steps.flat_map(|step| ends(&log, one.position, step)).collect();
            if !heard.is_empty() {
                return Err(stopped(
                    sim,
                    seed,
                    format!(
                        "{ticket}'s {} at {} sent no message, and its log journals {heard:?} of one",
                        commit.action.as_str(),
                        one.position
                    ),
                ));
            }
        }
        if one.counts {
            let step = commit.follow_ons.len().saturating_sub(1);
            let counted = carried(&log, &commit, step);
            if counted != 1 {
                return Err(stopped(
                    sim,
                    seed,
                    format!(
                        "{ticket}'s {} at {} asked for its count once, and {counted} commits carried it out",
                        commit.action.as_str(),
                        one.position
                    ),
                ));
            }
        }
    }
    // The passed-on ticket nobody watched left the back desk named, though it told nobody.
    let alone = log_of(sim, run, seed, ("Ticket", ALONE, true))?;
    let passed = alone
        .iter()
        .find(|commit| commit.action.as_str() == "pass_on" && commit.refused.is_none());
    let written = passed.and_then(|commit| wrote(commit, "Ticket", ALONE));
    let left = written.and_then(|one| one.fields.get(&name("watcher")));
    if left != Some(&watcher(Some(BACK))) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} was passed on to {BACK}, and its pass_on left its watcher {left:?}",
                actor("Ticket", ALONE)
            ),
        ));
    }
    for id in [FRONT, BACK, GONE, WATCHED, ALONE, PASSED] {
        if any_log_under(sim, id).map_err(|why| stopped(sim, seed, why))? {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "a node holds a log under the bare id {id}, and every record's actor is named by its type and id"
                ),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, WATCHERS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed).and_then(|expected| holds(&mut sim, &mut run, seed, &expected));
    ended(&sim, went.err(), Ok(()))
}
