//! A node keeps its app's grants current while callers keep asking (S-POLICY-04, with S-WORK-04's "ask only when
//! asked", decision 177). SPEC's words: a node that doesn't hold the app's control actor "may decide a caller's request
//! under the grants it last heard for a named window of at most 10 s, since it asks that control actor again before
//! deciding one once 10 s have passed since it last asked". So a request its node decides, with the control actor up and
//! reachable, is decided under grants heard within the window: it is never refused because they were heard more than the
//! window ago, which is what the staging node did to 5-7% of its cold reads and 20% of the moves on a hot record on 21
//! November (r2-benchmark-2026-11-21.md, "Cold read 503, reproduced"): its grants were asked again only when a request
//! found the window over at its own request handler, so a request that came in through another node's request handler, or whose handler ran
//! after the window ended, was refused before its key, told unknown, though nothing was written.
//!
//! The app is the guarded counter (apps/guarded.qnt), whose stop takes a role, so its policy reads a grant and a node
//! decides its moves only under what it has heard of the app's control actor's log. The run's first tenant installs it
//! through the front, by the storm's own setup with the seed's faults held, and the faults then begin
//! (`Run::start_set_up_before_the_faults`, decision 207).
//!
//! Under the seed's faults, a counter is started through a node's front and bumped, one bump a second for `UNDER_MS`
//! of the run's clock, each through a front the client's tries choose, the suite's invariants judging every step as in
//! the storm: whatever the faults make of the bumps, no request is decided under grants past their window
//! (`inv_grants`), and every answer holds to what its shell heard.
//!
//! Then the faults stop (`Sim::quiet`), and the liveness tail: fresh counters are started until one is held by a node
//! that holds neither the app's control actor nor the request handler the bumps come in through, so that node's own request handler is never
//! asked and only its machines' runs can tell it to ask for the app's grants. It is bumped through that request handler once a
//! second for `STREAM_MS` of the run's clock, several windows. Each bump's every ask of the counter, as its shell heard
//! it, must be decided: applied, or refused by the app's own rules. One stopped before its key, or failed in its
//! handler, while the control actor was up and could answer, is the break: its node let the window run out though it
//! was being asked. A bump told nothing is the break too. If no counter is placed so within `PLACING` tries, the run
//! says "nothing tested" and fails.
//!
//! Then, still with no faults, a node's own work: each node booted again, a few counters are started through the front,
//! and no caller asks anything for two whole periods of the index's passes (S-READ-04), which ask the index what it is
//! behind on and each record it is behind on for its rows, as any caller asks. Each ask a node made of an actor of the
//! app that node holds, heard in that time, must be answered, and none told before its key: SPEC's "asks that control
//! actor again before deciding one" holds of what a node asks for itself as of a request at its request handler. A node that asked
//! again only before a request handler's request let each pass's first asks, with no request handler asked for longer than the window, find
//! the grants past it: on the staging node 26 in one life, a bulk app's records and its index, each a page of 1,000 of
//! the index's listing or 64 records' rows left to the next pass five minutes later (Forum a Forum post, 21
//! November). If no pass asks the index what it is behind on there, no pass was seen, and the run says "nothing tested"
//! and fails. An ask handed on to another node, the actor's holder, is decided there under that node's grants, and is
//! held to the same: a holder no request handler had asked for longer than the window refused what was handed on to it, though its
//! own program could have asked again first (DST-FINDINGS 248).
//!
//! Why the tails have no faults (its row in checks/dst-guards/fault-free.txt names S-POLICY-04): that a node asks again
//! in time is seen only while the control actor can answer it; with the seed's faults on, a crash, a cut or a paused
//! node legitimately leaves a request to be refused, and the window's safety under them is the storm's and
//! grants_cut_off.rs's.
//!
//! check = "grants_kept_current_while_asked"
//! covers = ["S-POLICY-04"]
//! route = "dst"

mod listings;

use std::collections::BTreeMap;

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::storm::Run;
use crate::{Ending, Entry};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{GRANTS_ASK_AGAIN, INDEX_PASS_EVERY};
use temper_kernel::commit::MoveReply;
use temper_kernel::commit::index::{INDEX_ACTOR, behind_ask};
use temper_sim::{Event, Failure, NodeView, Request, Step};

mod bundles;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "grants_kept_current_while_asked",
        run: grants_kept_current_while_asked,
    },
    Entry {
        name: "a_record_is_listed_once_by_its_node",
        run: listings::a_record_is_listed_once_by_its_node,
    },
    Entry {
        name: "a_stored_bundle_loads_once_per_life",
        run: bundles::a_stored_bundle_loads_once_per_life,
    },
];

/// The guarded counter's one record type.
const COUNTER: &str = "Counter";
/// How long on the run's clock the bumps under the seed's faults go on: three of the grants' windows.
const UNDER_MS: u64 = 3 * GRANTS_ASK_AGAIN.value().0;
/// How long on the run's clock the bumps of the liveness tail go on: four of the grants' windows, so a node that lets
/// them run out does so at least three times.
const STREAM_MS: u64 = 4 * GRANTS_ASK_AGAIN.value().0;
/// The time between two bumps, on the run's clock: a caller asking about once a second, as the staging node's were.
const EVERY_MS: u64 = 1_000;
/// How many fresh counters the tail starts, at most, to find one placed as it needs.
const PLACING: usize = 12;
/// How many counters the pass scenario starts, so the app's index has records its passes ask after.
const PASSED: usize = 3;
/// How long on the run's clock past two whole periods of the passes a pass may take to list the store and ask.
const A_PASS_MS: u64 = 60_000;

pub fn grants_kept_current_while_asked(seed: u64) -> Ending {
    let started = apps::guarded()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|guarded| Run::start_set_up_before_the_faults(seed, vec![("guarded", guarded)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = kept_current(&mut run).err();
    run.ended(failure)
}

fn kept_current(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(
            run,
            "nothing tested: the guarded counter was not installed".to_owned(),
        ));
    };
    // Under the seed's faults: bumps through whichever front the client's tries reach, the suite's invariants judging.
    let under = "kept-under";
    if started(run, place, under, To::Any)? {
        let until = run.sim.world().elapsed_ms().saturating_add(UNDER_MS);
        let mut at = 0;
        while run.sim.world().elapsed_ms() < until {
            let bump = bump_of(run, place, under, at)?;
            run.ask(To::Any, &bump)?;
            at += 1;
            pass(run, EVERY_MS)?;
        }
    } else {
        eprintln!(
            "note: seed {}: {under}'s start was not told 200 under the faults, so none was bumped there",
            run.swarm.seed
        );
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    // The liveness tail: a counter held by a node no bump's request handler is, and that holds no control actor.
    let mut why_not = vec![];
    for at in 0..PLACING {
        let id = format!("kept-{at}");
        let through = nodes(run).get(at % nodes(run).len().max(1)).copied();
        match placed(run, place, &id, through)? {
            Ok((entry_node, node)) => {
                streamed(run, place, &id, (entry_node, node))?;
                return passes_asked_under_current_grants(run, place);
            }
            Err(why) => why_not.push(format!("{id}: {why}")),
        }
        // A lease passes before the next, so the nodes' leases, which say how much each holds and so where a fresh
        // actor goes, are read again.
        let lease_ms = run.sim.lease_ms();
        pass(run, lease_ms)?;
    }
    Err(failed(
        run,
        format!(
            "nothing tested: in {PLACING} fresh counters none was held by a node apart from the control actor's and \
             an entry node's ({})",
            why_not.join("; ")
        ),
    ))
}

/// A fresh counter started through this front, under the client's tries: whether it committed.
fn started(run: &mut Run, place: Place, id: &str, to: To) -> Result<bool, Failure> {
    let input = vec![("from_count".to_owned(), apps::int(0))];
    let start = apps::a_move(
        place,
        (COUNTER, id),
        ("start", input),
        apps::caller(place.tenant, CallerKind::Person),
        &format!("{id}-start"),
    )
    .map_err(|why| failed(run, why))?;
    let asked = run.ask(to, &start)?;
    Ok(asked.told == Some(200))
}

/// The `at`th bump of this counter, by a person of its tenant, under a key of its own.
fn bump_of(run: &Run, place: Place, id: &str, at: usize) -> Result<Request, Failure> {
    let input = vec![("amount".to_owned(), apps::int(1))];
    apps::a_move(
        place,
        (COUNTER, id),
        ("bump", input),
        apps::caller(place.tenant, CallerKind::Person),
        &format!("{id}-bump-{at}"),
    )
    .map_err(|why| failed(run, why))
}

/// A fresh counter started through this node's front (each try another), and where it went: `Ok((request handler, node))` when a node up that
/// doesn't hold the control actor holds it and another node, the request handler the bumps come in through, is up too.
fn placed(run: &mut Run, place: Place, id: &str, through: Option<u64>) -> Result<Result<(u64, u64), String>, Failure> {
    if !started(run, place, id, through.map_or(To::Any, To::Prefer))? {
        return Ok(Err("its start was not told 200".to_owned()));
    }
    // Its start asked the control actor which bundle serves the app, so a node holds that actor now.
    let Some(held_on) = holder(run, &place.control()) else {
        return Ok(Err("no node was seen to hold the control actor".to_owned()));
    };
    let Some(node) = holder(run, &place.record(COUNTER, id)) else {
        return Ok(Err("no node was seen to hold it".to_owned()));
    };
    if node == held_on {
        return Ok(Err(format!("node {node} holds it and the control actor")));
    }
    // The request handler: any node up but the counter's, the control actor's first.
    let entry_nodes: Vec<u64> = nodes(run).into_iter().filter(|one| *one != node).collect();
    let entry_node = if entry_nodes.contains(&held_on) {
        held_on
    } else {
        match entry_nodes.first() {
            Some(entry_node) => *entry_node,
            None => return Ok(Err(format!("no node but node {node}, its holder, was up"))),
        }
    };
    Ok(Ok((entry_node, node)))
}

/// The bumps of the liveness tail, through `request handler`, of a counter `node` holds, and what came of every ask of it.
fn streamed(run: &mut Run, place: Place, id: &str, (entry_node, node): (u64, u64)) -> Result<(), Failure> {
    let actor = place.record(COUNTER, id);
    let control = place.control();
    let from = run.judge.heard.len();
    let until = run.sim.world().elapsed_ms().saturating_add(STREAM_MS);
    let mut at = 0;
    while run.sim.world().elapsed_ms() < until {
        let bump = bump_of(run, place, id, at)?;
        let asked = run.ask(To::Prefer(entry_node), &bump)?;
        if asked.told.is_none() {
            return Err(failed(
                run,
                format!(
                    "{id}'s bump {at}, through node {entry_node}'s front with the faults over, was told nothing but that \
                     the node could not answer"
                ),
            ));
        }
        at += 1;
        pass(run, EVERY_MS)?;
    }
    // Every ask of the counter in the tail, by every shell, as it heard it.
    let mut undecided = vec![];
    for heard in run.judge.heard.get(from..).unwrap_or_default() {
        if heard.actor != actor {
            continue;
        }
        match heard.ended.as_ref() {
            Some(Event::Answered { reply, .. }) => match MoveReply::from_bytes(reply) {
                Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. } | MoveReply::Refused { .. }) => {}
                Ok(MoveReply::BeforeItsKey { why }) => {
                    undecided.push(format!("ask {}: before its key: {why}", heard.id))
                }
                Err(why) => undecided.push(format!("ask {}: a reply that reads as {why:?}", heard.id)),
            },
            Some(ended) => undecided.push(format!(
                "ask {}: {:?}",
                heard.id,
                ended.call_ended().map(|(_, end)| end)
            )),
            None => undecided.push(format!("ask {}: no end heard", heard.id)),
        }
    }
    let still = holder(run, &control).is_some() && holder(run, &actor) == Some(node);
    if !undecided.is_empty() {
        return Err(failed(
            run,
            format!(
                "with the faults over and the control actor up{}, node {node} left {} of the asks of {id} undecided \
                 over {at} bumps through node {entry_node}'s front, one a second: {}",
                if still { "" } else { " (placement moved by the end)" },
                undecided.len(),
                undecided.join("; ")
            ),
        ));
    }
    let asks = run
        .judge
        .heard
        .get(from..)
        .unwrap_or_default()
        .iter()
        .filter(|heard| heard.actor == actor)
        .count();
    eprintln!(
        "note: seed {}: {asks} asks of {id} on node {node}, over {at} bumps through node {entry_node}'s front, all decided",
        run.swarm.seed
    );
    Ok(())
}

/// The second tail: a few counters started through the front, and then no caller at any request handler for two whole periods of
/// the passes, while every node's outside work goes on. Every ask a node made of an actor of the app, heard in that
/// time, the passes' and their grants' asks among them, must be answered and none told before its key, whether the
/// asking node holds the actor or hands the ask on to the node that does (DST-FINDINGS 247, 248). Each refusal says
/// where the actor was held. A node's first life began its outside work before the storm said where a found app's
/// modules are read (`Sim::reading_modules_in`), so it never finds the counter's app installed after it booted, and
/// never feeds or passes over its index (`one_trace`'s note): a seed whose faults rebooted no node had no pass to see
/// (t-v2-adopt-settle, seeds 1 and 3). Each node is booted again first, as a deploy restarts it, so each finds the app
/// as serve's does, its stores configured from its start.
fn passes_asked_under_current_grants(run: &mut Run, place: Place) -> Result<(), Failure> {
    for node in nodes(run) {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()?;
    for at in 0..PASSED {
        let id = format!("passed-{at}");
        if !started(run, place, &id, To::Any)? {
            return Err(failed(
                run,
                format!("nothing tested: {id}'s start, with the faults over, was not told 200"),
            ));
        }
    }
    run.drain()?;
    let prefix = place.actor("");
    // Where each of the app's actors is held as the quiet begins, by the node seen to serve it; each handler started in
    // the quiet says where from then on.
    let mut held_on: BTreeMap<String, u64> = BTreeMap::new();
    for id in (0..PASSED).map(|at| format!("passed-{at}")) {
        let actor = place.record(COUNTER, &id);
        if let Some(node) = holder(run, &actor) {
            held_on.insert(actor, node);
        }
    }
    for actor in [place.actor(INDEX_ACTOR), place.control()] {
        if let Some(node) = holder(run, &actor) {
            held_on.insert(actor, node);
        }
    }
    run.judge.listened = Some(Vec::new());
    pass(run, 2 * INDEX_PASS_EVERY.value().0 + A_PASS_MS)?;
    let listened = run.judge.listened.take().unwrap_or_default();
    // A pass asks the index first which actors it is behind on: a feed of a commit is no pass.
    let (index, behind) = (
        place.actor(INDEX_ACTOR),
        behind_ask(&[]).ok().and_then(|ask| ask.first().copied()),
    );
    let (mut asks, mut passes, mut refused) = (0_usize, 0_usize, vec![]);
    for (transition, _, event) in &listened {
        let (node, actor, why) = match event {
            Event::Started { node, actor, .. } => {
                held_on.insert(actor.clone(), *node);
                continue;
            }
            Event::Called { actor, body } if actor.starts_with(&prefix) => {
                asks += 1;
                passes += usize::from(*actor == index && body.first().copied() == behind);
                continue;
            }
            Event::NotAnswered { node, actor, error, .. } if actor.starts_with(&prefix) => (node, actor, error.clone()),
            Event::Answered { node, actor, reply, .. } if actor.starts_with(&prefix) => {
                match MoveReply::from_bytes(reply) {
                    Ok(MoveReply::BeforeItsKey { why }) => (node, actor, format!("before its key: {why}")),
                    _ => continue,
                }
            }
            _ => continue,
        };
        let said = format!("transition {transition}: {actor} asked on node {node}: {why}");
        refused.push(match held_on.get(actor) {
            Some(holder) if holder != node => format!("{said} (handed on: held on node {holder})"),
            _ => format!("{said} (held there)"),
        });
    }
    if passes == 0 {
        return Err(failed(
            run,
            format!(
                "nothing tested: no pass asked the guarded counter's index what it is behind on over two periods of \
                 the passes ({asks} asks of its actors heard)"
            ),
        ));
    }
    if !refused.is_empty() {
        return Err(failed(
            run,
            format!(
                "with the faults over and no caller at any entry node, {} of the {asks} asks of the guarded counter's actors \
                 over two periods of the passes were not decided: {}",
                refused.len(),
                refused.join("; ")
            ),
        ));
    }
    eprintln!(
        "note: seed {}: {asks} asks of the guarded counter's actors over two periods of the passes, all decided",
        run.swarm.seed
    );
    Ok(())
}

fn nodes(run: &Run) -> Vec<u64> {
    run.sim.world().nodes().iter().map(NodeView::id).collect()
}

/// The node seen to serve this actor, or else the one its owner record names.
fn holder(run: &Run, actor: &str) -> Option<u64> {
    let serving = nodes(run).into_iter().find(|node| {
        run.observed(|seen| seen.holding(*node))
            .iter()
            .any(|held| held == actor)
    });
    serving.or_else(|| run.sim.world().owner(actor).and_then(|(node, _)| node))
}

fn pass(run: &mut Run, ms: u64) -> Result<(), Failure> {
    let every = run.swarm.nodes.clone();
    run.sim.pass(ms, &every, &mut run.judge)
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
