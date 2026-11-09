//! What a script reads off a Quint app's actors once its run is over, each log as the node that holds that actor now has it
//! and never as a node it moved away from left it, and how a script kills the node holding an actor, which then comes back.
use std::collections::BTreeMap;

use temper_ir::values::{Name, Value};
use temper_kernel::commit::{CommitRecord, MessageEnded, WrittenRecord};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Request, Sim, Step};

use super::running::{PAST_ANY_LEASE_MS, Run, ask, stopped};

/// The nodes up now.
pub fn up(sim: &Sim<ServedMachine>) -> Vec<u64> {
    sim.world().nodes().iter().map(NodeView::id).collect()
}

/// The node whose holder of this actor has finished its restore, if one has.
pub fn holder(sim: &Sim<ServedMachine>, actor: &str) -> Option<u64> {
    sim.world()
        .nodes()
        .iter()
        .find(|node| node.ready(actor))
        .map(NodeView::id)
}

/// The node holding this actor dies, its lease runs out with nobody asking, and the node comes back. An actor no node
/// holds has no holder to kill, and the script that asked for one said wrong.
pub fn kill_holder(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64, actor: &str) -> Result<u64, Failure> {
    let Some(node) = holder(sim, actor) else {
        return Err(stopped(
            sim,
            seed,
            format!("no node holds {actor}, so its holder can't be killed"),
        ));
    };
    sim.apply(Step::Crash(node), run)?;
    let left = up(sim);
    sim.pass(PAST_ANY_LEASE_MS, &left, run)?;
    sim.apply(Step::Boot(node), run)?;
    Ok(node)
}

/// This actor's log, as the node whose holder of it is ready has it. `wake` is a request that writes nothing, asked first
/// if no node holds it, since an actor nothing asks unloads.
pub fn held_log(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    actor: &str,
    wake: &Request,
) -> Result<Vec<CommitRecord>, Failure> {
    if holder(sim, actor).is_none() {
        ask(sim, run, seed, wake)?;
    }
    let Some(node) = holder(sim, actor) else {
        return Err(stopped(sim, seed, format!("{actor} was asked, and no node holds it")));
    };
    let world = sim.world();
    let nodes = world.nodes();
    let Some(view) = nodes.iter().find(|view| view.id() == node) else {
        return Err(stopped(sim, seed, format!("node {node} holds {actor} and is not up")));
    };
    let rows = view.rows(actor, LOG_PREFIX).map_err(|why| stopped(sim, seed, why))?;
    let Some(rows) = rows else {
        return Err(stopped(
            sim,
            seed,
            format!("node {node} holds {actor}, and its log can't be read there now"),
        ));
    };
    let mut log = Vec::new();
    for (_, row) in &rows {
        let commit = CommitRecord::from_row(row)
            .map_err(|why| stopped(sim, seed, format!("{actor}: a row of its log does not read: {why:?}")))?;
        log.push(commit);
    }
    Ok(log)
}

/// The timers committed for this actor on the node holding it, by name: none while no node holds it or a handler has its
/// database open.
pub fn timers_held(sim: &Sim<ServedMachine>, actor: &str) -> Result<Option<Vec<String>>, String> {
    let Some(node) = holder(sim, actor) else {
        return Ok(None);
    };
    let world = sim.world();
    let nodes = world.nodes();
    match nodes.iter().find(|view| view.id() == node) {
        Some(view) => view.timers(actor),
        None => Ok(None),
    }
}

/// Whether any node up has a log under this actor's name.
pub fn any_log_under(sim: &Sim<ServedMachine>, actor: &str) -> Result<bool, String> {
    for node in sim.world().nodes() {
        if node.rows(actor, LOG_PREFIX)?.is_some_and(|rows| !rows.is_empty()) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a script names what its app declares")
}

/// What a commit wrote of the one record of this type and id, if it wrote it.
pub fn wrote<'a>(commit: &'a CommitRecord, record: &str, id: &str) -> Option<&'a WrittenRecord> {
    commit
        .written
        .iter()
        .find(|one| one.record.as_str() == record && one.id.as_str() == id)
}

/// The variant a field holds, for a status or any payload-free sum.
pub fn variant<'a>(fields: &'a BTreeMap<Name, Value>, field: &str) -> Option<&'a str> {
    match fields.get(&name(field)) {
        Some(Value::Sum { variant, .. }) => Some(variant.as_str()),
        _ => None,
    }
}

/// The record of this type and id as the last commit of the log that wrote it left it.
pub fn last_of<'a>(log: &'a [CommitRecord], record: &str, id: &str) -> Option<&'a BTreeMap<Name, Value>> {
    log.iter()
        .rev()
        .find_map(|commit| wrote(commit, record, id))
        .map(|one| &one.fields)
}

/// How each message the commit at this position sent ended, by its step, as the sender's log journals it.
pub fn ends_of(log: &[CommitRecord], sent_at: u64) -> BTreeMap<u64, Vec<MessageEnded>> {
    let mut ends: BTreeMap<u64, Vec<MessageEnded>> = BTreeMap::new();
    for commit in log {
        if let Some(outcome) = &commit.message_outcome
            && outcome.sent_at == sent_at
        {
            ends.entry(outcome.step).or_default().push(outcome.ended.clone());
        }
    }
    ends
}
