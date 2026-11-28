//! A wake lists its actor's files once and claims it once, and a later request to the actor while it is awake lists and
//! claims nothing (S-CLUSTER-02, B-06); once its node loses it, the next request wakes it again from a new listing and a
//! new claim.
//!
//! A person opens a desk and every node starts again, so the desk sleeps and no life of a node has seen its files. Then,
//! once the run is quiet, the person reads the desk three times, each in a trace of its own. The node that took those
//! reads starts again, so its life, and the desk's wake on it, are gone, and the person reads it twice more.
//!
//! What it holds the run to, over the spans of each read's asks and the doors' listings (`World::doors_listed`):
//! - the first read's asks hold a listing and a claim: the desk woke for it;
//! - the second and third reads' asks hold no listing and no claim;
//! - the first read after the node started again holds a listing and a claim, and the one after it neither;
//! - no life of a node listed the desk's files more than once.
//!
//! check = "a_wake_lists_and_claims_once"
//! covers = ["S-CLUSTER-02", "B-06"]
//! route = "dst"
use std::collections::BTreeMap;

use super::{DESK, failed, lines_from, parent_of, quiet_with_a_desk, span_of, traced};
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
    let listed_from = run.sim.world().doors_listed().len();
    let mut paid = Vec::new();
    for at in 0..3 {
        paid.push(read_paying(run, (relay, &id), (seed, at))?);
    }
    let Some(node) = paid.first().and_then(|(node, _)| *node) else {
        return Err(failed(run, format!("the first read of {id} told no ask of its record")));
    };
    run.apply(Step::Crash(node))?;
    run.apply(Step::Boot(node))?;
    run.drain()?;
    for at in 3..5 {
        paid.push(read_paying(run, (relay, &id), (seed, at))?);
    }
    let woke = |paid: &BTreeMap<&str, usize>| paid.contains_key("door.listing") && paid.contains_key("owner.claim");
    let each: Vec<&BTreeMap<&str, usize>> = paid.iter().map(|(_, one)| one).collect();
    let wakes: Vec<bool> = each.iter().map(|one| woke(one)).collect();
    if wakes.first() != Some(&true) || wakes.get(3) != Some(&true) {
        return Err(failed(
            run,
            format!("a read that found the desk asleep paid no listing and claim: each read paid {each:?}"),
        ));
    }
    let again: Vec<(usize, &&BTreeMap<&str, usize>)> = each
        .iter()
        .enumerate()
        .filter(|(at, one)| [1, 2, 4].contains(at) && !one.is_empty())
        .collect();
    if !again.is_empty() {
        return Err(failed(
            run,
            format!("a read of the awake desk listed or claimed it again: reads {again:?}, of each {each:?}"),
        ));
    }
    let mut by_life: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for one in run.sim.world().doors_listed().get(listed_from..).unwrap_or_default() {
        if one.actor.contains(&id) {
            *by_life.entry((one.node, one.life)).or_default() += 1;
        }
    }
    if by_life.values().any(|count| *count > 1) {
        return Err(failed(
            run,
            format!("a life of a node listed the desk's files more than once: {by_life:?}"),
        ));
    }
    Ok(())
}

/// The person's read of this desk, in a trace of its own, told 200: the node that told its read of the record, and how
/// many of each listing and wake stage its asks paid.
fn read_paying(
    run: &mut Run,
    (relay, id): (Place, &str),
    (seed, at): (u64, u8),
) -> Result<(Option<u64>, BTreeMap<&'static str, usize>), Failure> {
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
    let requests: Vec<Option<&str>> = lines
        .iter()
        .filter(|(_, line)| line.what == "request")
        .map(|(_, line)| span_of(line))
        .collect();
    let asks: Vec<_> = lines
        .iter()
        .filter(|(_, line)| matches!(line.what, "read" | "actor.ask") && requests.contains(&parent_of(line)))
        .collect();
    let node = asks
        .iter()
        .find(|(_, line)| line.what == "read" && line.fields.get("name").copied() == Some("record"))
        .map(|(node, _)| *node);
    let ask_spans: Vec<Option<&str>> = asks.iter().map(|(_, line)| span_of(line)).collect();
    let mut paid: BTreeMap<&'static str, usize> = BTreeMap::new();
    for (_, line) in &lines {
        if ask_spans.contains(&parent_of(line)) {
            for what in ["door.listing", "owner.claim"] {
                if line.what == what {
                    *paid.entry(what).or_default() += 1;
                }
            }
        }
    }
    Ok((node, paid))
}
