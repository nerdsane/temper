//! A refusal says nothing of whether its record is there (S-CLUSTER-02, S-READ-02): a caller the policy lets do this to no
//! record of the type is refused before its door lists, claims or wakes anything, so what it hears, and what it costs,
//! is the same for a record that is there as for one that is not.
//!
//! The relay's policy lets a person open, move and read a desk and lets an agent do none of it. A person opens one desk,
//! every node starts again, so no life of a node has seen that desk's files. Then, at each node's front in turn, an agent
//! acting for that person, in a trace of its own each time:
//! - reads the desk that is there, and one that never was;
//! - opens each of them again.
//!
//! Before each node's turn the person reads desks that were never opened until every node's present life has served
//! one, so every life that may take the agent's asks has its app's grants and pointer and its control actor awake, as
//! a life that has served the app has. A life can begin at any time, a start that fails on its own replaced by the
//! supervisor, and a life that has served nothing pays its first listings as any does: so a turn in which a life began
//! is not judged on what it paid, and at least one turn must be.
//!
//! What it holds the run to:
//! - each read is told 403, and every answer's body is the same once its record's id is taken out;
//! - each move is told 403;
//! - in a turn in which no life began, no node's door listed either desk's files (`World::doors_listed`), and no read of
//!   either desk holds a listing, a claim or a restore;
//! - if no life began in any turn, no node holds either desk once they are told, so nothing woke it: every node started
//!   again after the one was opened, and the other never was.
//!
//! The asks a request's shell makes first, of the app's control actor or of its tenant, go on as ever: a node whose life
//! has not listed them yet lists and wakes them once, whatever the request asks of a desk.
//!
//! check = "a_refusal_says_nothing_of_existence"
//! covers = ["S-CLUSTER-02", "S-READ-02"]
//! route = "dst"
use super::{DESK, failed, paid_by_record_reads, quiet_with_a_desk, traced};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::storm::Run;
use temper_ir::kinds::principal::CallerKind;
use temper_sim::Failure;

/// How many reads of a desk never opened the person makes, at most, before one turn, so that every node's present life
/// serves one: five nodes, and room for a front to hand several asks elsewhere, while a run whose fronts never reach a
/// node fails rather than asks on.
const WARM_ROUNDS: u64 = 32;

pub fn a_refusal_says_nothing_of_existence(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = refused_alike(&mut run, seed).err();
    run.ended(failure)
}

fn refused_alike(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let relay = quiet_with_a_desk(run, &format!("wo-{seed}-here"))?;
    let (here, gone, warm) = (
        format!("wo-{seed}-here"),
        format!("wo-{seed}-gone"),
        format!("wo-{seed}-warm"),
    );
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(|node| node.id()).collect();
    let mut answers = Vec::new();
    let (mut traces, mut judged, mut began) = (0_u8, 0_u32, 0_u32);
    for node in nodes {
        every_life_served(run, relay, &format!("{warm}-{node}"))?;
        let before = lives(run);
        let (listed_from, said_from) = (run.sim.world().doors_listed().len(), run.sim.node_said().len());
        for id in [&here, &gone] {
            traces = traces.saturating_add(1);
            let headers = traced(seed, traces);
            let read = run.read_at(To::Prefer(node), (relay, DESK, id), true, &headers)?;
            let Some(read) = read.filter(|answer| answer.status == 403) else {
                return Err(failed(
                    run,
                    format!("the agent's read of {id} at node {node} was not told 403"),
                ));
            };
            answers.push(String::from_utf8_lossy(&read.body).replace(id.as_str(), "<id>"));
        }
        for id in [&here, &gone] {
            let principal = apps::caller(relay.tenant, CallerKind::AgentForPerson);
            let request = apps::a_move(
                relay,
                (DESK, id),
                ("open_desk", vec![]),
                principal,
                &format!("{id}-agent-{node}"),
            )
            .map_err(|why| failed(run, why))?;
            traces = traces.saturating_add(1);
            let headers = traced(seed, traces);
            let told = run.ask_with(To::Prefer(node), &request, &headers)?.told;
            if told != Some(403) {
                return Err(failed(
                    run,
                    format!("the agent's open_desk of {id} at node {node} was told {told:?}, not 403"),
                ));
            }
        }
        // A life that began in this turn served nothing before it, and lists what it is asked of first, as any life does.
        if lives(run) != before {
            began = began.saturating_add(1);
            continue;
        }
        judged = judged.saturating_add(1);
        let listed: Vec<String> = run
            .sim
            .world()
            .doors_listed()
            .get(listed_from..)
            .unwrap_or_default()
            .iter()
            .filter(|one| one.actor.contains(&here) || one.actor.contains(&gone))
            .map(|one| format!("node {} listed {}", one.node, one.actor))
            .collect();
        if !listed.is_empty() {
            return Err(failed(
                run,
                format!("a refusal no record could escape listed its actor's files first: {listed:?}"),
            ));
        }
        let paid = paid_by_record_reads(run, said_from);
        if !paid.is_empty() {
            return Err(failed(
                run,
                format!("a refused read paid {paid:?} before its refusal, which is decided before any listing or wake"),
            ));
        }
    }
    if judged == 0 {
        return Err(failed(
            run,
            format!("nothing tested: a life began in each of the {began} turns"),
        ));
    }
    if answers.iter().any(|answer| Some(answer) != answers.first()) {
        return Err(failed(
            run,
            format!("the agent's refused reads say whether the desk is there: {answers:?}"),
        ));
    }
    let held: Vec<String> = run
        .sim
        .world()
        .nodes()
        .iter()
        .flat_map(|node| {
            let id = node.id();
            node.actors()
                .into_iter()
                .filter(|actor| actor.contains(&here) || actor.contains(&gone))
                .map(move |actor| format!("node {id} holds {actor}"))
        })
        .collect();
    if began == 0 && !held.is_empty() {
        return Err(failed(
            run,
            format!("a refusal no record could escape woke its desk: {held:?}"),
        ));
    }
    Ok(())
}

/// Each node up now, with the life it is in.
fn lives(run: &Run) -> Vec<(u64, u64)> {
    run.sim
        .world()
        .nodes()
        .iter()
        .map(|node| (node.id(), node.boots()))
        .collect()
}

/// The person reads desks named from `warm` that were never opened until every node's present life has served one: a
/// front may hand an ask to another node, so asking at each front once does not reach each node. A life's first desk
/// ask reads the app's grants and pointer, so from then on it has them, and its control actor awake.
fn every_life_served(run: &mut Run, relay: Place, warm: &str) -> Result<(), Failure> {
    let from = run.sim.world().doors_listed().len();
    let cold = |run: &Run| -> Vec<u64> {
        let world = run.sim.world();
        let listed = world.doors_listed().get(from..).unwrap_or_default();
        lives(run)
            .into_iter()
            .filter(|(node, life)| {
                !listed
                    .iter()
                    .any(|one| one.node == *node && one.life == *life && one.actor.contains(warm))
            })
            .map(|(node, _)| node)
            .collect()
    };
    for round in 0..WARM_ROUNDS {
        let Some(&node) = cold(run).first() else {
            return Ok(());
        };
        let id = format!("{warm}-{round}");
        let first = run
            .read_at(To::Prefer(node), (relay, DESK, &id), false, &[])?
            .map(|answer| answer.status);
        if first != Some(404) {
            return Err(failed(
                run,
                format!("the person's read of {id}, never opened, was told {first:?}, not 404"),
            ));
        }
    }
    let cold = cold(run);
    if cold.is_empty() {
        return Ok(());
    }
    Err(failed(
        run,
        format!("nodes {cold:?} served none of {WARM_ROUNDS} reads of desks never opened, each asked at its front"),
    ))
}
