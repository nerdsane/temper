//! A wake lists its actor's files once and is told once (S-CLUSTER-02, B-06): an authorizer whose node's life has seen an
//! actor's files lists nothing more of it and tells no listing, and a wake's claim is told inside the one ask it began
//! in; once a node loses its life, its next request of the actor lists it again.
//!
//! A person opens a desk and every node starts again, so the desk sleeps and no life of a node has seen its files. Then,
//! once the run is quiet, the person reads the desk four times, each in a trace of its own, whichever node takes each.
//! The node that told the first read starts again, so its life, and what it had seen, are gone, and the person reads the
//! desk twice more.
//!
//! What it holds the run to, over the spans of the desk's own reads (`read record`, apart from the asks a request's shell
//! makes first of its app's control actor or its tenant) and the authorizers' listings (`World::actor_listings`):
//! - a desk's read tells an `intercept.listing` only for a listing its node's request handler made: no node tells more of them than its
//!   authorizer listed the desk;
//! - some read listed the desk: it was asleep;
//! - no life of a node listed the desk's files more than once;
//! - every wake's claim told, in the asks of these reads or of their shells, lies inside the ask that tells it: a wake
//!   is told by the ask it began in, and by no ask that only waited on it.
//!
//! check = "a_wake_lists_and_claims_once"
//! covers = ["S-CLUSTER-02", "B-06"]
//! route = "dst"
use std::collections::BTreeMap;

use super::{DESK, Line, failed, lines_from, parent_of, quiet_with_a_desk, record_reads, span_of, traced};
use crate::Ending;
use crate::suite::apps::Place;
use crate::suite::storm::Run;
use temper_sim::{Failure, Step};

pub fn a_wake_lists_and_claims_once(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = listed_once(&mut run, seed).err();
    run.ended(failure)
}

fn listed_once(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let id = format!("wl-{seed}");
    let relay = quiet_with_a_desk(run, &id)?;
    let (listed_from, said_from) = (run.sim.world().actor_listings().len(), run.sim.node_said().len());
    let mut first = None;
    for at in 0..4 {
        let node = read_of_the_desk(run, (relay, &id), (seed, at))?;
        first = first.or(node);
    }
    let Some(node) = first else {
        return Err(failed(
            run,
            format!("the first read of {id} told no read of its record"),
        ));
    };
    run.apply(Step::Crash(node))?;
    run.apply(Step::Boot(node))?;
    run.drain()?;
    for at in 4..6 {
        read_of_the_desk(run, (relay, &id), (seed, at))?;
    }
    let lines = lines_from(run, said_from);
    let reads: Vec<(u64, Option<&str>)> = record_reads(&lines)
        .into_iter()
        .map(|(node, line)| (node, span_of(line)))
        .collect();
    let mut told: BTreeMap<u64, usize> = BTreeMap::new();
    for (node, line) in &lines {
        if line.what == "intercept.listing" && reads.contains(&(*node, parent_of(line))) {
            *told.entry(*node).or_default() += 1;
        }
    }
    let mut listed: BTreeMap<u64, usize> = BTreeMap::new();
    let mut by_life: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for one in run.sim.world().actor_listings().get(listed_from..).unwrap_or_default() {
        if one.actor.contains(&id) {
            *listed.entry(one.node).or_default() += 1;
            *by_life.entry((one.node, one.life)).or_default() += 1;
        }
    }
    let more: Vec<(&u64, &usize)> = told
        .iter()
        .filter(|(node, count)| **count > listed.get(node).copied().unwrap_or(0))
        .collect();
    if !more.is_empty() {
        return Err(failed(
            run,
            format!(
                "a node told more listings of the desk than its request handler made: told {told:?}, listed {listed:?}, by node \
                 {more:?}"
            ),
        ));
    }
    if told.is_empty() {
        return Err(failed(
            run,
            format!("no read of the sleeping desk {id} told a listing: listed {listed:?}"),
        ));
    }
    if by_life.values().any(|count| *count > 1) {
        return Err(failed(
            run,
            format!("a life of a node listed the desk's files more than once: {by_life:?}"),
        ));
    }
    // A wake is told once, inside the ask it began in (B-06): every claim told lies inside the ask that tells it.
    let nanos = |line: &Line<'_>, at: &str| line.fields.get(at).and_then(|one| one.parse::<u64>().ok());
    for (node, claim) in lines.iter().filter(|(_, line)| line.what == "owner.claim") {
        let ask = lines
            .iter()
            .find(|(at, line)| at == node && span_of(line).is_some() && span_of(line) == parent_of(claim));
        let inside = ask.is_some_and(|(_, ask)| {
            let start = nanos(claim, "start_unix_nano");
            nanos(ask, "start_unix_nano") <= start && start <= nanos(ask, "end_unix_nano")
        });
        if !inside {
            return Err(failed(
                run,
                format!(
                    "a wake's claim on node {node} was told by an ask it did not begin in: {:?}",
                    claim.fields
                ),
            ));
        }
    }
    Ok(())
}

/// The person's read of this desk, in a trace of its own, told 200, and the node that told its read of the record.
fn read_of_the_desk(run: &mut Run, (relay, id): (Place, &str), (seed, at): (u64, u8)) -> Result<Option<u64>, Failure> {
    let from = run.sim.node_said().len();
    let headers = traced(seed, at.saturating_add(10));
    let told = run
        .read_with((relay, DESK, id), false, &headers)?
        .map(|answer| answer.status);
    if told != Some(200) {
        return Err(failed(
            run,
            format!("the person's read {at} of {id} was told {told:?}, not 200"),
        ));
    }
    let lines = lines_from(run, from);
    Ok(record_reads(&lines).first().map(|(node, _)| *node))
}
