//! covers = ["S-WORK-05", "S-COMMIT-03"]
//! route = "dst"
//!
//! One id may name records of several types, each in an actor of its own (decision 164 (s)). Here a runner and a courier
//! share the id `x`, and each sends the desk a message from its first move. Both moves come under one caller's key, which
//! is a key of each actor's own log, and each commit sits at the same place in its log. A message is told apart from any
//! other actor's by its key, so the desk takes each once: two takes, one from each sender and no other, and each
//! sender lands, the seed's faults going on around them.
use super::held_logs::{held_log, last_of};
use super::running::{Run, STEPS, ask, committed, ended, started_as_a_node_runs, stopped};
use super::table_workload::scripted_on;
use super::texts::MESSENGERS;
use crate::Ending;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::CommitRecord;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

const DESK: &str = "d1";
const DESK_ACTOR: &str = "Desk-d1";
/// The id the runner and the courier share.
const SHARED: &str = "x";
/// The one key both first moves come under.
const ONE_KEY: &str = "one-key-for-both";

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let open = scripted_on(DESK_ACTOR, DESK, "open_desk", vec![], "script-open");
    let reply = ask(sim, run, seed, &open)?;
    committed(sim, seed, "open_desk", &reply)?;
    let to_desk = Value::Id {
        record: Name::parse("Desk").expect("a script names a record"),
        id: OpaqueId::new(DESK.to_owned()),
    };
    let senders = [
        ("Runner", "send_run", "run_landed"),
        ("Courier", "send_post", "post_landed"),
    ];
    let mut at = Vec::new();
    for (record, action, _) in senders {
        let send = scripted_on(
            &format!("{record}-{SHARED}"),
            SHARED,
            action,
            vec![("desk".to_owned(), to_desk.clone())],
            ONE_KEY,
        );
        let reply = ask(sim, run, seed, &send)?;
        at.push(committed(sim, seed, action, &reply)?);
    }
    if at.first() != at.last() {
        return Err(stopped(
            sim,
            seed,
            format!("the two first moves came at {at:?} in their logs, so this tests no two commits at one place"),
        ));
    }
    // The seed's run goes on, its faults with it, and both messages are sent again until each lands. Then the faults end
    // and what is under way settles, so the desk is read as it came to stand (S-WORK-05).
    sim.run(run)?;
    sim.quiet(run)?;

    let log = held_log(sim, run, seed, DESK_ACTOR, &open)?;
    let from_of = |commit: &CommitRecord| {
        commit
            .written
            .iter()
            .find_map(|written| written.fields.get(&Name::parse("last_from").ok()?).cloned())
    };
    let taken: Vec<(u64, Option<Value>)> = log
        .iter()
        .filter(|commit| commit.action.as_str() == "take")
        .map(|commit| (commit.position, from_of(commit)))
        .collect();
    let takes: Vec<String> = taken.iter().map(|(at, from)| format!("{at}:{from:?}")).collect();
    // One take from each sender, and no other: a message taken twice and another dropped is no pass.
    let from = |who: &str| {
        taken
            .iter()
            .filter(|(_, from)| *from == Some(Value::Text(who.into())))
            .count()
    };
    if taken.len() != 2 || from("a runner") != 1 || from("a courier") != 1 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a runner and a courier sharing the id {SHARED} each sent {DESK_ACTOR} a message, and it took {takes:?}"
            ),
        ));
    }
    for (record, _, landed) in senders {
        let actor = format!("{record}-{SHARED}");
        let wake = scripted_on(&actor, SHARED, landed, vec![], &format!("script-wake-{record}"));
        let log = held_log(sim, run, seed, &actor, &wake)?;
        let status = last_of(&log, record, SHARED).and_then(|fields| fields.get(&Name::parse("status").ok()?).cloned());
        if !matches!(&status, Some(Value::Sum { variant, .. }) if variant.as_str() == "Landed") {
            return Err(stopped(
                sim,
                seed,
                format!("{actor}'s message was taken once, and {actor} reads {status:?}, not landed"),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, MESSENGERS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), Ok(()))
}
