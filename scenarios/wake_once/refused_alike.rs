//! A refusal says nothing of whether its record is there (S-CLUSTER-02, S-READ-02): a caller the policy lets do this to no
//! record of the type is refused before its door lists, claims or wakes anything, so what it hears, and what it costs,
//! is the same for a record that is there as for one that is not.
//!
//! The relay's policy lets a person open, move and read a desk and lets an agent do none of it. A person opens one desk,
//! every node starts again, so no life of a node has seen that desk's files, and the person opens a desk of its own on
//! each node, so each node has its app's grants and pointer and its control actor awake, as any node that has served the
//! app has. Then an agent acting for that person, in a trace of its own each time:
//! - reads the desk that is there, and one that never was;
//! - opens each of them again.
//!
//! What it holds the run to:
//! - each read is told 403, and the two answers' bodies are the same once each record's id is taken out;
//! - each move is told 403;
//! - no node's door listed either desk's files from the first of those asks on (`World::doors_listed`);
//! - no read of either desk holds a listing, a claim or a restore;
//! - no node holds either desk once they are told, so nothing woke it: every node started again after the one was
//!   opened, and the other never was.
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
use crate::suite::apps;
use crate::suite::storm::Run;
use temper_ir::kinds::principal::CallerKind;
use temper_sim::Failure;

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
    // Each node opens a desk of its own for the person, so each has its app's grants and pointer, and its control
    // actor awake, as any node that has served the app has.
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(|node| node.id()).collect();
    for node in nodes {
        let warm = format!("{warm}-{node}");
        let principal = apps::caller(relay.tenant, CallerKind::Person);
        let request = apps::a_move(
            relay,
            (DESK, &warm),
            ("open_desk", vec![]),
            principal,
            &format!("{warm}-open"),
        )
        .map_err(|why| failed(run, why))?;
        let told = run.ask_with(To::Prefer(node), &request, &[])?.told;
        if told != Some(200) {
            return Err(failed(
                run,
                format!("the person's open_desk of {warm} on node {node} was told {told:?}, not 200"),
            ));
        }
    }
    run.drain()?;
    let (listed_from, said_from) = (run.sim.world().doors_listed().len(), run.sim.node_said().len());
    let mut answers = Vec::new();
    for (at, id) in [&here, &gone].into_iter().enumerate() {
        let headers = traced(seed, u8::try_from(at).unwrap_or(u8::MAX));
        let read = run.read_with((relay, DESK, id), true, &headers)?;
        let Some(read) = read.filter(|answer| answer.status == 403) else {
            return Err(failed(run, format!("the agent's read of {id} was not told 403")));
        };
        answers.push(String::from_utf8_lossy(&read.body).replace(id.as_str(), "<id>"));
    }
    if answers.first() != answers.last() {
        return Err(failed(
            run,
            format!("the agent's refused reads say whether the desk is there: {answers:?}"),
        ));
    }
    for (at, id) in [&here, &gone].into_iter().enumerate() {
        let principal = apps::caller(relay.tenant, CallerKind::AgentForPerson);
        let request = apps::a_move(
            relay,
            (DESK, id),
            ("open_desk", vec![]),
            principal,
            &format!("{id}-agent"),
        )
        .map_err(|why| failed(run, why))?;
        let headers = traced(seed, u8::try_from(at + 2).unwrap_or(u8::MAX));
        let told = run.ask_with(To::Any, &request, &headers)?.told;
        if told != Some(403) {
            return Err(failed(
                run,
                format!("the agent's open_desk of {id} was told {told:?}, not 403"),
            ));
        }
    }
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
    if !held.is_empty() {
        return Err(failed(
            run,
            format!("a refusal no record could escape woke its desk: {held:?}"),
        ));
    }
    Ok(())
}
