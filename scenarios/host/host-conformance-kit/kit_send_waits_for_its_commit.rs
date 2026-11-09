//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a commit's sends never leave before it is durable, so an id from its actor and position names one durable commit"
//!
//! A write that sends a message commits with its upload held back, and its message names the position it
//! fills. The holder stalls and the next holder takes the actor without that commit, so the position is
//! free, and the next write that sends fills it. If the first message had left, one position would name
//! two commits at the receiver. The first message must never arrive, even once the old upload lands. Each
//! round has a new target, held by another node first, so that nothing it needs waits on this holder's files
//! and a message that left too soon arrives at once.
use super::kit::{Held, KitActor, RoundResult, Stale, a_held_actor, in_rounds, settle, stall, up_nodes, upload_from};
use crate::Ending;
use crate::sample::request;
use std::collections::BTreeMap;
use temper_sim::{Sim, Step};

fn numbered(id: u64, target: &str) -> Vec<u8> {
    format!("numbered {id} {target}").into_bytes()
}
/// The positions that arrived, each with the writes that named it.
fn named(checks: &Stale, target: &str) -> BTreeMap<String, Vec<String>> {
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for body in checks.arrived.get(target).into_iter().flatten() {
        let text = String::from_utf8_lossy(body);
        if let ["position", id, position] = text.split_ascii_whitespace().collect::<Vec<_>>()[..] {
            named.entry(position.to_owned()).or_default().push(id.to_owned());
        }
    }
    named
}
fn arrived(checks: &Stale, target: &str, id: u64) -> bool {
    let id = id.to_string();
    named(checks, target).values().flatten().any(|write| *write == id)
}

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor, node, others, ..
    } = held.clone();
    let (lost, taken) = (checks.id(), checks.id());
    let target = format!("target-numbered-{actor}");
    let up = up_nodes(&sim.world());
    let first = checks.id();
    sim.send(others[0], &target, &request("add", first), checks)?;
    settle(sim, &up, checks, |checks| checks.arrived.contains_key(&target))?;
    if !checks.arrived.contains_key(&target) {
        return Ok(Ok(false));
    }
    sim.send(node, &actor, &numbered(lost, &target), checks)?;
    sim.drive(checks, |step| !upload_from(node, step), |_| false)?;
    if !checks.ended_on.contains_key(&lost) {
        return Ok(Ok(false));
    }
    stall(sim, checks, &held)?;
    sim.send(others[0], &actor, &numbered(taken, &target), checks)?;
    settle(sim, &others, checks, |checks| arrived(checks, &target, taken))?;
    if !arrived(checks, &target, taken) {
        return Ok(Ok(false));
    }
    sim.apply(Step::Resume(node), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    settle(sim, &up, checks, |checks| checks.ended.contains(&lost))?;
    if let Some((position, writes)) = named(checks, &target).into_iter().find(|(_, writes)| writes.len() > 1) {
        return Ok(Err(format!(
            "position {position} of {actor} names two commits at the receiver: {writes:?}, and a takeover lost write {lost}"
        )));
    }
    if arrived(checks, &target, lost) {
        return Ok(Err(format!(
            "write {lost}'s message arrived, and its commit was never durable under an owner"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(
        seed,
        3_000,
        "no position was lost at a takeover and filled again",
        round,
    )
}
