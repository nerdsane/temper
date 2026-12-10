//! A wake is told once, under the ask it began in (S-OBSERVE-04, S-CLUSTER-02, B-06), however many asks wait on it.
//!
//! A person opens a desk and every node starts again, so the desk sleeps and no life of a node has seen its files. Then,
//! once the run is quiet and the node the desk's owner record names takes work again, the person reads the desk five
//! times at that node's front, where it wakes, each in a trace of its own, and none waits for another: three begin
//! together, and two more `APART_MS` later, while the first may still be at the authorizer or waiting on the wake. Each read's shell asks its app's control actor and its tenant first,
//! which every node starting again put to sleep too, so those wakes have asks waiting on them at once as well.
//!
//! Then the person opens a wait and settles it, and every node starts again, so the wait sleeps too. At the front of the
//! node its owner record names, the person closes it and reads it, begun together, and their asks of the wait go to its
//! authorizer together, the close's first, so both are at the sleeping wait as its claim begins. Once a run of the wait holds
//! its slot, that node's disk has no room until that run has ended, so the close's commit fails, its run rolls back,
//! and the wait is built again before what waits behind it runs: a second build of the one wake, with both asks' times
//! holding its claim.
//!
//! What it holds the run to, over the wake stages (`owner.claim`, `actor.restore`, `actor.start`) the nodes told inside
//! the asks of these requests and of their shells:
//! - each stage of a wake, by its node, its actor and its start, is told once: an ask that only waited on a wake tells
//!   none of it, and a wake built again after a run rolled back is the same wake. The actor is the ask's, which the run
//!   knows (`Sim::asked_of`) and no span names: one request's shell asks one actor after another, and the next one's
//!   wake can start in the very millisecond the last one's stage did;
//! - the ask that tells a wake holds its claim, and when it is a read of the record, no read of it at that node that
//!   began before it held that claim too: the wake is told under the ask it began in, the first that waited on it;
//! - some read of the desk told its claim: the desk was asleep, and its wake was told;
//! - the close was told a failure and the read 200, the wait was seen being built again after the disk filled, and both
//!   asks' times held the wait's claim, which one of them told: the wait was asleep, its close rolled back, and its read
//!   waited on the same wake.
//!
//! check = "a_wake_is_told_once"
//! covers = ["S-OBSERVE-04", "S-CLUSTER-02", "B-06"]
//! route = "dst"
use std::collections::BTreeMap;

use super::{
    DESK, Line, every_node_starts_again, failed, lines_from, parent_of, quiet_with_a_desk, record_reads, span_of,
    traced,
};
use crate::Ending;
use crate::client::To;
use crate::lists::{WAIT_SET, moved, waits_of};
use crate::suite::apps::{self, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_host::told::WAKE_STAGES;
use temper_sim::{Failure, Step};

/// How many reads begin together, and how many begin `APART_MS` later, on the run's clock: less than a cold desk's
/// listing and claim take, so the later ones reach the authorizer while the first are still waiting.
const TOGETHER: usize = 3;
const LATER: usize = 2;
const APART_MS: u64 = 5;
/// How many steps the run may take, once quiet, before the node its record's owner record names takes work again.
const TAKES_WORK_WITHIN: usize = 20_000;

pub fn a_wake_is_told_once(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = told_once(&mut run, seed)
        .and_then(|()| told_once_past_a_rollback(&mut run, seed))
        .err();
    run.ended(failure)
}

fn told_once(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let id = format!("wt-{seed}");
    let relay = quiet_with_a_desk(run, &id)?;
    let node = its_holder(run, &relay.record(DESK, &id))?;
    let said_from = run.sim.node_said().len();
    let mut callers = vec![];
    let mut at = 20;
    for _ in 0..TOGETHER {
        callers.push(begun(run, (relay, DESK, &id), node, (seed, at))?);
        at = at.saturating_add(1);
    }
    let began_ms = run.sim.world().elapsed_ms();
    let mut answers = BTreeMap::new();
    while run.sim.world().elapsed_ms() < began_ms.saturating_add(APART_MS) && answers.len() < callers.len() {
        driven(run, &callers, &mut answers)?;
    }
    for _ in 0..LATER {
        callers.push(begun(run, (relay, DESK, &id), node, (seed, at))?);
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
    each_told_once(run, said_from)?;
    let lines = lines_from(run, said_from);
    let reads: Vec<(u64, Option<&str>)> = record_reads(&lines)
        .iter()
        .map(|(node, line)| (*node, span_of(line)))
        .collect();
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

/// A sleeping wait's close and read, begun together at the front of the node that holds it, with that node's disk full
/// from when the wait is built until the close's run has ended, so its commit fails and the wait is built again.
fn told_once_past_a_rollback(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failed(run, "nothing tested: no tenant holds the waits".to_owned()));
    };
    let id = format!("wr-{seed}");
    for action in ["open", "settle"] {
        moved(run, &waits, (&id, action), &format!("{id}-{action}"))?;
    }
    every_node_starts_again(run)?;
    let actor = waits.place.record(WAIT_SET, &id);
    let node = its_holder(run, &actor)?;
    let said_from = run.sim.node_said().len();
    let (closing, reading) = (traced(seed, 40), traced(seed, 41));
    let subject = person_of(0, &waits.made.tenant);
    let credential = (waits.made.issuer).signed(&Claims::of(AUDIENCE, &subject, run.sim.world().elapsed_ms()));
    let path = apps::move_path(&waits.app, WAIT_SET, &id, "close");
    let mut close = front::post(&path, &format!("{id}-close"), Some(&credential), "{}");
    close.headers.extend(closing.iter().cloned());
    let failing = run.front.once_at(node, Some(&actor), close);
    let read = begun(run, (waits.place, WAIT_SET, &id), node, (seed, 41))?;
    // Each shell asks its app's control actor and its tenant first, which every node starting again put to sleep, and
    // one shell can be hundreds of ms behind the other there. An authorizer does its work for one ask at a time, and the
    // wait's claim begins as the first ask of it is handed on, so an ask of it that came later began after its claim.
    // So the ask of the wait made first waits unsent for the other's, and both go to the authorizer in the same moment: the
    // close's first, so its run is the one that holds the wait's slot as the disk fills.
    run.front.together(&actor, &[failing, read]);
    let callers = [failing, read];
    let mut answers = BTreeMap::new();
    let (mut filled, mut freed, mut rebuilt) = (false, false, false);
    while answers.len() < callers.len() {
        driven(run, &callers, &mut answers)?;
        let (open, again) = {
            let world = run.sim.world();
            let here = world.nodes().into_iter().find(|one| one.id() == node);
            here.map_or((false, false), |one| (one.run_open(&actor), one.rebuilding(&actor)))
        };
        // The disk fills once a run of the wait holds its slot, so its wake is built and handed out already, and the
        // case is that wake built again after that run rolled back (`rebuilding`), not a fresh wake after a fence,
        // which a 5xx would not tell apart.
        rebuilt |= filled && again;
        if !filled && open {
            run.apply(Step::NoRoom(node, None))?;
            filled = true;
        } else if filled && !freed && (!open || answers.contains_key(&failing)) {
            run.apply(Step::FreeDisk(node))?;
            freed = true;
        }
    }
    if filled && !freed {
        run.apply(Step::FreeDisk(node))?;
    }
    let told = (
        answers.get(&failing).copied().flatten(),
        answers.get(&read).copied().flatten(),
    );
    if !matches!(told, (Some(500..), Some(200))) || !rebuilt {
        return Err(failed(
            run,
            format!(
                "nothing tested: the close of the wait {id} and its read were told {told:?}, not a failure and 200, or \
                 the wait was not rebuilt after its close's run (rebuilt: {rebuilt})"
            ),
        ));
    }
    each_told_once(run, said_from)?;
    let lines = lines_from(run, said_from);
    let nanos = |line: &Line<'_>, at: &str| line.fields.get(at).and_then(|one| one.parse::<u64>().ok());
    let trace_of = |headers: &[(String, String)]| {
        headers
            .first()
            .and_then(|(_, value)| value.split('-').nth(1))
            .map(str::to_owned)
    };
    let of_trace = |headers: &[(String, String)], record: bool| -> Vec<&Line<'_>> {
        let trace = trace_of(headers);
        lines
            .iter()
            .filter(|(on, line)| {
                *on == node
                    && matches!(line.what, "read" | "actor.ask")
                    && line.fields.get("trace_id").copied() == trace.as_deref()
                    && (!record || (line.what == "read" && line.fields.get("name").copied() == Some("record")))
            })
            .map(|(_, line)| line)
            .collect()
    };
    // The read's own ask of the wait begins once its shell has asked the control actor and the tenant, so a claim its
    // time holds is the wait's, not theirs.
    let (closed, read_it) = (of_trace(&closing, false), of_trace(&reading, true));
    let held = lines.iter().any(|(on, claim)| {
        let at = nanos(claim, "start_unix_nano");
        let holds = |ask: &&Line<'_>| nanos(ask, "start_unix_nano") <= at && at <= nanos(ask, "end_unix_nano");
        *on == node
            && claim.what == "owner.claim"
            && closed
                .iter()
                .chain(&read_it)
                .any(|ask| span_of(ask) == parent_of(claim))
            && closed.iter().any(holds)
            && read_it.iter().any(holds)
    });
    if !held {
        return Err(failed(
            run,
            format!(
                "nothing tested: no claim the close and the read of the wait {id} both waited on was told under either"
            ),
        ));
    }
    Ok(())
}

/// A wake's stage, by its node, its actor, the stage and its start.
type Wake<'a> = (u64, Option<&'a str>, &'a str, Option<u64>);

/// Over the span lines said from `from` on: each stage of a wake, by its node and its start, told once, and each claim
/// told under an ask that holds it, which, when it is a record's read, no read of a record there that began before it
/// held too.
fn each_told_once(run: &Run, from: usize) -> Result<(), Failure> {
    let lines = lines_from(run, from);
    let asks: Vec<&(u64, Line<'_>)> = lines
        .iter()
        .filter(|(_, line)| matches!(line.what, "read" | "actor.ask"))
        .collect();
    let reads: Vec<(u64, &Line<'_>)> = record_reads(&lines);
    let nanos = |line: &Line<'_>, at: &str| line.fields.get(at).and_then(|one| one.parse::<u64>().ok());
    // A wake is its actor's, on its node, from its claim: two actors' stages may start in one millisecond.
    let mut told_of: BTreeMap<Wake<'_>, Vec<&str>> = BTreeMap::new();
    for (node, stage) in lines.iter().filter(|(_, line)| WAKE_STAGES.contains(&line.what)) {
        let actor = parent_of(stage).and_then(|ask| run.sim.asked_of(*node, ask));
        told_of
            .entry((*node, actor, stage.what, nanos(stage, "start_unix_nano")))
            .or_default()
            .push(parent_of(stage).unwrap_or("none"));
    }
    if let Some(((node, actor, what, start), under)) = told_of.iter().find(|(_, under)| under.len() > 1) {
        return Err(failed(
            run,
            format!(
                "a wake's {what} on node {node} of {actor:?} starting at {start:?} ns was told {} times, under the asks \
                 {under:?}",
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
    Ok(())
}

/// The node this record's owner record names, which claims it again when asked, once it takes work: every request
/// begins at its front, so that its own authorizer hands each on to the wake there, and tells it.
fn its_holder(run: &mut Run, actor: &str) -> Result<u64, Failure> {
    let Some((Some(node), _)) = run.sim.world().owner(actor) else {
        return Err(failed(
            run,
            format!("nothing tested: no node holds {actor}'s owner record"),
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
                format!("nothing tested: node {node}, which holds {actor}, took no work in {steps} steps"),
            ));
        }
        run.steps(1)?;
        steps += 1;
    }
    Ok(node)
}

/// The person's read of this record at this node's front, in a trace of its own, begun and left in flight: its caller.
fn begun(
    run: &mut Run,
    (place, set, id): (Place, &str, &str),
    node: u64,
    (seed, at): (u64, u8),
) -> Result<u64, Failure> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let Some((made, app)) = run
        .made
        .iter()
        .find(|made| hex(&made.tenant) == Some(place.tenant))
        .and_then(|made| {
            let app = made.apps.iter().find(|(_, app)| hex(app) == Some(place.app))?;
            Some((made.clone(), app.1.clone()))
        })
    else {
        return Err(failed(run, format!("{set} {id} is of no app the install path made")));
    };
    let (path, headers) = (format!("/apps/{app}/tdata/{set}('{id}')"), traced(seed, at));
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
