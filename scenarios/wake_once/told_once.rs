//! A wake is told once, under the ask it began in (S-OBSERVE-04, S-CLUSTER-02, B-06), however many asks wait on it.
//!
//! A person opens a desk and every node starts again, so the desk sleeps and no life of a node has seen its files. Then,
//! once the run is quiet and the node the desk's owner record names takes work again, the person reads the desk five
//! times at that node's front, where it wakes, each in a trace of its own, and none waits for another: three begin
//! together, and two more `APART_MS` later, while the first may still be at the door or waiting on the wake. Each read's shell asks its app's control actor and its tenant first,
//! which every node starting again put to sleep too, so those wakes have asks waiting on them at once as well.
//!
//! What it holds the run to, over the wake stages (`owner.claim`, `actor.restore`, `actor.start`) the nodes told inside
//! the asks of these reads and of their shells:
//! - each stage of a wake, by its node and its start, is told once: an ask that only waited on a wake tells none of it;
//! - the ask that tells a wake holds its claim, and when it is a read of the desk, no read of the desk at that node that
//!   began before it held that claim too: the wake is told under the ask it began in, the first that waited on it;
//! - some read of the desk told its claim: the desk was asleep, and its wake was told.
//!
//! check = "a_wake_is_told_once"
//! covers = ["S-OBSERVE-04", "S-CLUSTER-02", "B-06"]
//! route = "dst"
use std::collections::BTreeMap;

use super::{DESK, Line, failed, lines_from, parent_of, quiet_with_a_desk, record_reads, span_of, traced};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_host::told::WAKE_STAGES;
use temper_ir::kinds::principal::CallerKind;
use temper_sim::Failure;

/// How many reads begin together, and how many begin `APART_MS` later, on the run's clock: less than a cold desk's
/// listing and claim take, so the later ones reach the door while the first are still waiting.
const TOGETHER: usize = 3;
const LATER: usize = 2;
const APART_MS: u64 = 5;
/// How many steps the run may take, once quiet, before the node its desk's owner record names takes work again.
const TAKES_WORK_WITHIN: usize = 20_000;

pub fn a_wake_is_told_once(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = told_once(&mut run, seed).err();
    run.ended(failure)
}

fn told_once(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let id = format!("wt-{seed}");
    let relay = quiet_with_a_desk(run, &id)?;
    let node = its_holder(run, (relay, &id))?;
    let said_from = run.sim.node_said().len();
    let mut callers = vec![];
    let mut at = 20;
    for _ in 0..TOGETHER {
        callers.push(begun(run, (relay, &id), node, (seed, at))?);
        at = at.saturating_add(1);
    }
    let began_ms = run.sim.world().elapsed_ms();
    let mut answers = BTreeMap::new();
    while run.sim.world().elapsed_ms() < began_ms.saturating_add(APART_MS) && answers.len() < callers.len() {
        driven(run, &callers, &mut answers)?;
    }
    for _ in 0..LATER {
        callers.push(begun(run, (relay, &id), node, (seed, at))?);
        at = at.saturating_add(1);
    }
    while answers.len() < callers.len() {
        driven(run, &callers, &mut answers)?;
    }
    let told: Vec<Option<u16>> = callers
        .iter()
        .map(|caller| answers.get(caller).copied().flatten())
        .collect();
    if told.iter().any(|status| *status != Some(200)) {
        return Err(failed(
            run,
            format!("the person's reads of {id} begun together were told {told:?}, not 200 each"),
        ));
    }
    let lines = lines_from(run, said_from);
    let asks: Vec<&(u64, Line<'_>)> = lines
        .iter()
        .filter(|(_, line)| matches!(line.what, "read" | "actor.ask"))
        .collect();
    let reads: Vec<(u64, &Line<'_>)> = record_reads(&lines);
    let nanos = |line: &Line<'_>, at: &str| line.fields.get(at).and_then(|one| one.parse::<u64>().ok());
    let mut told_of: BTreeMap<(u64, &str, Option<u64>), Vec<&str>> = BTreeMap::new();
    for (node, stage) in lines.iter().filter(|(_, line)| WAKE_STAGES.contains(&line.what)) {
        told_of
            .entry((*node, stage.what, nanos(stage, "start_unix_nano")))
            .or_default()
            .push(parent_of(stage).unwrap_or("none"));
    }
    if let Some(((node, what, start), under)) = told_of.iter().find(|(_, under)| under.len() > 1) {
        return Err(failed(
            run,
            format!(
                "a wake's {what} on node {node} starting at {start:?} ns was told {} times, under the asks {under:?}",
                under.len()
            ),
        ));
    }
    for (node, claim) in lines.iter().filter(|(_, line)| line.what == "owner.claim") {
        let at = nanos(claim, "start_unix_nano");
        let holds = |ask: &Line<'_>| nanos(ask, "start_unix_nano") <= at && at <= nanos(ask, "end_unix_nano");
        let Some((_, ask)) = asks
            .iter()
            .find(|(on, ask)| on == node && span_of(ask).is_some() && span_of(ask) == parent_of(claim))
        else {
            return Err(failed(
                run,
                format!(
                    "a wake's claim on node {node} was told under no ask: {:?}",
                    claim.fields
                ),
            ));
        };
        if !holds(ask) {
            return Err(failed(
                run,
                format!(
                    "a wake's claim on node {node} was told by an ask that does not hold it: {:?}",
                    claim.fields
                ),
            ));
        }
        if !reads
            .iter()
            .any(|(on, read)| on == node && span_of(read) == span_of(ask))
        {
            continue;
        }
        let earlier: Vec<Option<&str>> = reads
            .iter()
            .filter(|(on, other)| {
                on == node && holds(other) && nanos(other, "start_unix_nano") < nanos(ask, "start_unix_nano")
            })
            .map(|(_, other)| span_of(other))
            .collect();
        if !earlier.is_empty() {
            return Err(failed(
                run,
                format!(
                    "a wake's claim on node {node} was told under the ask {:?}, not the one it began in, which began \
                     before it and waited on that wake: {earlier:?}",
                    span_of(ask)
                ),
            ));
        }
    }
    let reads: Vec<(u64, Option<&str>)> = reads.iter().map(|(node, line)| (*node, span_of(line))).collect();
    if !lines
        .iter()
        .any(|(node, line)| line.what == "owner.claim" && reads.contains(&(*node, parent_of(line))))
    {
        return Err(failed(
            run,
            format!("nothing tested: no read of the sleeping desk {id} told its wake's claim"),
        ));
    }
    Ok(())
}

/// The node the desk's owner record names, which claims it again when asked, once it takes work: every read begins at its
/// front, so that its own door hands each on to the wake there, and tells it.
fn its_holder(run: &mut Run, (relay, id): (Place, &str)) -> Result<u64, Failure> {
    let principal = apps::caller(relay.tenant, CallerKind::Person);
    let desk = apps::a_move(
        relay,
        (DESK, id),
        ("open_desk", vec![]),
        principal,
        &format!("{id}-named"),
    )
    .map_err(|why| failed(run, why))?
    .actor;
    let Some((Some(node), _)) = run.sim.world().owner(&desk) else {
        return Err(failed(
            run,
            format!("nothing tested: no node holds {desk}'s owner record"),
        ));
    };
    let takes_work = |run: &Run| {
        let world = run.sim.world();
        world
            .nodes()
            .iter()
            .any(|one| one.id() == node && one.admitting() && !one.stalled())
    };
    let mut steps = 0;
    while !takes_work(run) {
        if steps >= TAKES_WORK_WITHIN {
            return Err(failed(
                run,
                format!("nothing tested: node {node}, which holds {desk}, took no work in {steps} steps"),
            ));
        }
        run.steps(1)?;
        steps += 1;
    }
    Ok(node)
}

/// The person's read of this desk at this node's front, in a trace of its own, begun and left in flight: its caller.
fn begun(run: &mut Run, (relay, id): (Place, &str), node: u64, (seed, at): (u64, u8)) -> Result<u64, Failure> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let Some((made, app)) = run
        .made
        .iter()
        .find(|made| hex(&made.tenant) == Some(relay.tenant))
        .and_then(|made| {
            let app = made.apps.iter().find(|(_, app)| hex(app) == Some(relay.app))?;
            Some((made.clone(), app.1.clone()))
        })
    else {
        return Err(failed(run, format!("{DESK} {id} is of no app the install path made")));
    };
    let (path, headers) = (format!("/apps/{app}/tdata/{DESK}('{id}')"), traced(seed, at));
    let subject = person_of(0, &made.tenant);
    let request = Box::new(move |now_ms: u64| {
        let credential = made.issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        let mut request = front::get(&path, Some(&credential));
        request.headers.extend(headers.iter().cloned());
        request
    });
    let now_ms = run.sim.world().elapsed_ms();
    Ok(run.front.begin_tries(To::Prefer(node), None, request, (now_ms, None)))
}

/// One turn of the fronts, each of these callers that is over kept with the status it was told.
fn driven(run: &mut Run, callers: &[u64], answers: &mut BTreeMap<u64, Option<u16>>) -> Result<(), Failure> {
    for over in run.front.drive((&mut run.sim, &mut run.judge))?.over {
        if !callers.contains(&over.caller) {
            return Err(failed(
                run,
                format!("the front's caller {} is over with no one waiting on it", over.caller),
            ));
        }
        answers.insert(over.caller, over.answer.map(|answer| answer.status));
    }
    Ok(())
}
