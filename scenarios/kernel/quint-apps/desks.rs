//! What the scripts over the watchers sample ask and read: each ticket and desk asked as a node's door asks it, by its type
//! and id, a request that brings a record's actor up and writes nothing, and what one commit of a ticket's move planned and
//! how each message it sent ended, as the logs hold it.
use std::collections::BTreeMap;

use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MessageEnded, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Request, Sim};
use temper_step::Planned;

use super::held_logs::{held_log, name};
use super::running::{Run, ask, committed, stopped};
use super::table_workload::scripted_on;

/// The actor a node's door names for the record of this type and id, `<Set>-<id>`: the one it asks, and the one every
/// message to that record reaches.
pub fn actor(record: &str, id: &str) -> String {
    name_at_the_door(&name(record), id)
}

/// A desk's Id, as a move's input and a ticket's field hold it.
pub fn desk(id: &str) -> Value {
    Value::Id {
        record: name("Desk"),
        id: OpaqueId::new(id.to_owned()),
    }
}

/// A ticket's `watcher` naming this desk, or none.
pub fn watcher(id: Option<&str>) -> Value {
    match id {
        Some(id) => Value::Sum {
            variant: name("Some"),
            payload: Some(Box::new(desk(id))),
        },
        None => Value::Sum {
            variant: name("None"),
            payload: None,
        },
    }
}

/// This move of a script on the record of this type and id, asked of the actor the door names for it, as one person,
/// under this key.
pub fn asked(record: &str, id: &str, action: &str, input: Vec<(&str, Value)>, key: &str) -> Request {
    let input = input
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    scripted_on(&actor(record, id), id, record, action, input, key)
}

/// A script's move that must commit, and where it did.
pub fn commits(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64, request: &Request) -> Result<u64, Failure> {
    let reply = ask(sim, run, seed, request)?;
    committed(sim, seed, &request.actor, &reply)
}

/// A request that writes nothing and brings this record's actor up: a first move asked of a record that is there, or, of
/// a desk no one opened, a move from a status it can't be in.
pub fn wake(record: &str, id: &str, there: bool) -> Request {
    let action = match (record, there) {
        ("Desk", true) => "open_desk",
        ("Desk", false) => "shut",
        _ => "raise",
    };
    asked(record, id, action, vec![], &format!("script-wake-{record}-{id}"))
}

/// This record's log, from the node holding its actor now.
pub fn log_of(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    (record, id, there): (&str, &str, bool),
) -> Result<Vec<CommitRecord>, Failure> {
    held_log(sim, run, seed, &actor(record, id), &wake(record, id, there))
}

/// One message a commit sent: its step among the commit's follow-ons, the action it asks, the record it goes to, and the
/// key its commit stored for it.
#[derive(Debug)]
pub struct Sent {
    pub step: u64,
    pub action: String,
    pub to: Value,
    pub key: CommitKey,
}

/// What a commit planned, as its follow-ons hold it: each message it sent, and the actions of the intents it left, in order.
pub fn planned(commit: &CommitRecord) -> (Vec<Sent>, Vec<String>) {
    let mut sent = Vec::new();
    let mut intents = Vec::new();
    for (at, follow_on) in commit.follow_ons.iter().enumerate() {
        let step = u64::try_from(at).unwrap_or(u64::MAX);
        match follow_on {
            Planned::Message { action, to, .. } => {
                let key = commit.follow_on_keys.get(at).cloned();
                if let Some(key) = key {
                    sent.push(Sent {
                        step,
                        action: action.as_str().to_owned(),
                        to: to.clone(),
                        key,
                    });
                }
            }
            Planned::Intent { action, .. } => intents.push(action.as_str().to_owned()),
            _ => {}
        }
    }
    (sent, intents)
}

/// The commit at this position of this log, which a script's reply named.
pub fn at<'a>(
    sim: &Sim<ServedMachine>,
    seed: u64,
    (whose, log): (&str, &'a [CommitRecord]),
    position: u64,
) -> Result<&'a CommitRecord, Failure> {
    log.iter().find(|commit| commit.position == position).ok_or_else(|| {
        stopped(
            sim,
            seed,
            format!("{whose}'s log holds nothing at {position}, where its move was answered"),
        )
    })
}

/// How the message at this step of the commit at this position ended, as its sender's log journals it: each end, with the
/// path the commit that journals it took.
pub fn ends(log: &[CommitRecord], position: u64, step: u64) -> Vec<(String, MessageEnded)> {
    let of_it = log.iter().filter_map(|commit| {
        let outcome = commit.message_outcome.as_ref()?;
        let here = outcome.sent_at == position && outcome.step == step;
        here.then(|| (commit.action.as_str().to_owned(), outcome.ended.clone()))
    });
    of_it.collect()
}

/// How the receiver decided a message: each commit of this log under its key, and the refusal each holds if it was refused.
pub fn decided(log: &[CommitRecord], key: &CommitKey) -> Vec<Option<RefusedFor>> {
    let of_it = log
        .iter()
        .filter(|commit| commit.cause == CommitCause::Move(Cause::Message) && commit.key == *key);
    of_it.map(|commit| commit.refused.clone()).collect()
}

/// How many commits of this log carried out the intent at this step of the commit at this position: each under the key that
/// commit stored for it.
pub fn carried(log: &[CommitRecord], commit: &CommitRecord, step: usize) -> usize {
    let Some(key) = commit.follow_on_keys.get(step) else {
        return 0;
    };
    let under_it = |one: &&CommitRecord| one.cause == CommitCause::Move(Cause::IntentDelivery) && one.key == *key;
    log.iter().filter(under_it).count()
}

/// The ticket of this id as this log held it before the commit at this position, by what its earlier commits wrote.
pub fn before<'a>(log: &'a [CommitRecord], id: &str, position: u64) -> Option<&'a BTreeMap<Name, Value>> {
    let earlier = log.iter().filter(|commit| commit.position < position);
    let written = earlier.flat_map(|commit| &commit.written);
    let mut of_it = written.filter(|one| one.record.as_str() == "Ticket" && one.id.as_str() == id);
    of_it.next_back().map(|one| &one.fields)
}
