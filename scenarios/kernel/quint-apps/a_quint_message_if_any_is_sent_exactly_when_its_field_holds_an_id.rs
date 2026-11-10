//! covers = ["S-COMMIT-01", "S-WORK-05"]
//! route = "dst"
//!
//! Under the seed's faults and its workload, through the one loader, the real door and the real machine as a node's program
//! runs them, a message sent only when an optional Id field holds an Id is in a commit exactly when that field held one
//! before the move, and goes to the record that Id names. Some tickets here start watched by a desk and some by none, and
//! the clients nudge them, pass them on and watch and unwatch them as they please. Once the faults end, each log of the
//! script's tickets and desks is read from the node holding it, woken if it sleeps, and so is every other log a node up
//! holds then. On each, each nudge and each hand-over a ticket committed is held to the ticket as that log held it before
//! the move: with a desk named it holds one message to that desk at the place the text gives it, with none it holds no
//! message, and a nudge asks for its count either way, last. Every decision of such a message on those logs is in the
//! actor the door names for the desk its commit planned it to, and no other.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::principal::Cause;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

use super::desks::{actor, asked, before, commits, desk, log_of, planned, watcher};
use super::held_logs::name;
use super::running::{Run, STEPS, ended, started_as_a_node_runs, stopped};
use super::texts::WATCHERS;
use super::touring::faults_then_quiet;
use crate::Ending;

const DESKS: [&str; 2] = ["d-north", "d-south"];
/// Tickets the script raises: the first two each watched by a desk, the last by none.
const TICKETS: [&str; 3] = ["t-north", "t-south", "t-none"];

/// What the logs every node holds came to: the messages each held commit planned, by key, to the actor the door names
/// for the desk it names, and each actor that decided one, by key.
#[derive(Default)]
struct Read {
    planned_to: BTreeMap<CommitKey, String>,
    decided_in: BTreeMap<CommitKey, BTreeSet<String>>,
    /// How many held commits of a nudge or a hand-over sent one message, and how many sent none.
    sent: u64,
    left_out: u64,
}

/// A commit of a ticket's nudge or hand-over against the ticket as its log held it before the move.
fn as_its_field_held(place: &str, log: &[CommitRecord], commit: &CommitRecord, read: &mut Read) -> Result<(), String> {
    let action = commit.action.as_str();
    if commit.refused.is_some() || !matches!(action, "nudge" | "pass_on") {
        return Ok(());
    }
    let Some(own) = commit.written.iter().find(|one| one.record.as_str() == "Ticket") else {
        return Err(format!("{place}: its {action} at {} wrote no ticket", commit.position));
    };
    // A copy of a log that starts past its first row can't say what the ticket was, and one that starts there must.
    let Some(was) = before(log, own.id.as_str(), commit.position) else {
        if log.first().is_some_and(|first| first.position == 0) {
            return Err(format!(
                "{place}: its {action} at {} moved a ticket its log held nothing of before",
                commit.position
            ));
        }
        return Ok(());
    };
    let held = was.get(&name("watcher"));
    let named = match held {
        Some(Value::Sum {
            variant,
            payload: Some(id),
        }) if variant.as_str() == "Some" => Some(id.as_ref().clone()),
        Some(none) if *none == watcher(None) => None,
        other => {
            return Err(format!(
                "{place}: before its {action} at {} the ticket's watcher was {other:?}, an optional desk",
                commit.position
            ));
        }
    };
    let (sent, intents) = planned(commit);
    let counts = action == "nudge";
    let wanted_intents: Vec<String> = if counts { vec!["count".to_owned()] } else { vec![] };
    let messages: Vec<&Value> = sent.iter().map(|one| &one.to).collect();
    let right = match &named {
        Some(to) => messages == [to] && sent.iter().all(|one| one.step == 0 && one.action == "hear"),
        None => messages.is_empty(),
    };
    let last_is_the_count = !counts || commit.follow_ons.len() == usize::from(named.is_some()).saturating_add(1);
    if !right || intents != wanted_intents || !last_is_the_count {
        return Err(format!(
            "{place}: before its {action} at {} the ticket's watcher was {held:?}, and its commit holds {:?}",
            commit.position, commit.follow_ons
        ));
    }
    match (&named, sent.first()) {
        (Some(Value::Id { record, id }), Some(one)) => {
            let to = actor(record.as_str(), id.as_str());
            if let Some(earlier) = read.planned_to.insert(one.key.clone(), to.clone())
                && earlier != to
            {
                return Err(format!(
                    "{place}: its {action} at {} sends to {to}, and another copy of its log sent that message to {earlier}",
                    commit.position
                ));
            }
            read.sent = read.sent.saturating_add(1);
        }
        (None, None) => read.left_out = read.left_out.saturating_add(1),
        (named, _) => {
            return Err(format!(
                "{place}: its {action} at {} names {named:?}, which is no desk's Id",
                commit.position
            ));
        }
    }
    Ok(())
}

/// One log, read: each commit of a nudge or a hand-over held to its ticket, and every decision of a message noted where it is.
fn one_log(read: &mut Read, (actor_here, place): (&str, &str), log: &[CommitRecord]) -> Result<(), String> {
    for commit in log {
        as_its_field_held(place, log, commit, read)?;
        if commit.cause == CommitCause::Move(Cause::Message) && commit.message_outcome.is_none() {
            read.decided_in
                .entry(commit.key.clone())
                .or_default()
                .insert(actor_here.to_owned());
        }
    }
    Ok(())
}

/// The script's tickets' and desks' logs, each from the node holding it, woken if it sleeps, and then every other log a node
/// up holds now: an actor nothing asks unloads, so what a node holds once the faults end may be none of them.
fn every_log(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<Read, Failure> {
    let mut read = Read::default();
    let scripted = DESKS
        .map(|id| ("Desk", id))
        .into_iter()
        .chain(TICKETS.map(|id| ("Ticket", id)));
    let scripted: Vec<(&str, &str)> = scripted.collect();
    for &(record, id) in &scripted {
        let log = log_of(sim, run, seed, (record, id, true))?;
        let here = actor(record, id);
        let place = format!("{here} on its holder");
        one_log(&mut read, (here.as_str(), place.as_str()), &log).map_err(|why| stopped(sim, seed, why))?;
    }
    let held: Vec<String> = scripted.iter().map(|&(record, id)| actor(record, id)).collect();
    for node in sim.world().nodes() {
        for actor_here in node.actors() {
            let rows = node
                .rows(&actor_here, LOG_PREFIX)
                .map_err(|why| stopped(sim, seed, why))?;
            let Some(rows) = rows.filter(|_| !held.contains(&actor_here)) else {
                continue;
            };
            let place = format!("{actor_here} on node {}", node.id());
            let mut log = Vec::with_capacity(rows.len());
            for (_, row) in &rows {
                let commit = CommitRecord::from_row(row)
                    .map_err(|why| stopped(sim, seed, format!("{place}: a row does not read: {why:?}")))?;
                log.push(commit);
            }
            one_log(&mut read, (actor_here.as_str(), place.as_str()), &log).map_err(|why| stopped(sim, seed, why))?;
        }
    }
    Ok(read)
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    for id in DESKS {
        commits(
            sim,
            run,
            seed,
            &asked("Desk", id, "open_desk", vec![], &format!("script-open-{id}")),
        )?;
    }
    for id in TICKETS {
        commits(
            sim,
            run,
            seed,
            &asked("Ticket", id, "raise", vec![], &format!("script-raise-{id}")),
        )?;
    }
    for (ticket, on) in TICKETS.into_iter().zip(DESKS) {
        let watch = asked(
            "Ticket",
            ticket,
            "watch",
            vec![("desk", desk(on))],
            &format!("script-watch-{ticket}"),
        );
        commits(sim, run, seed, &watch)?;
    }
    for ticket in TICKETS {
        commits(
            sim,
            run,
            seed,
            &asked("Ticket", ticket, "nudge", vec![], &format!("script-nudge-{ticket}")),
        )?;
    }
    faults_then_quiet(sim, run)?;

    let read = every_log(sim, run, seed)?;
    for (key, actors) in &read.decided_in {
        let Some(to) = read.planned_to.get(key) else {
            continue;
        };
        if actors.iter().any(|one| one != to) {
            return Err(stopped(
                sim,
                seed,
                format!("a message its commit sent to {to} was decided in {actors:?}"),
            ));
        }
    }
    if read.sent == 0 || read.left_out == 0 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "the logs held {} commits that sent a desk a message and {} that sent none, and each kind needs one to be tested",
                read.sent, read.left_out
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, WATCHERS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), Ok(()))
}
