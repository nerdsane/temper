//! One wake of an actor per request that needs it, and none for a request no record could let through (S-CLUSTER-02):
//! the scenarios of the door's refusal before any wake, and of a wake's one listing and one claim, over the relay's desks,
//! and what they share.
use std::collections::BTreeMap;

use crate::Entry;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::storm::Run;
use temper_ir::kinds::principal::CallerKind;
use temper_sim::{Failure, NodeView, Step};

mod lists_once;
mod no_permit;
mod refused_alike;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_refusal_says_nothing_of_existence",
        run: refused_alike::a_refusal_says_nothing_of_existence,
    },
    Entry {
        name: "a_wake_lists_and_claims_once",
        run: lists_once::a_wake_lists_and_claims_once,
    },
    no_permit::SCENARIO,
];

/// The record type every ask here is of.
pub(super) const DESK: &str = "Desk";
/// The stages of a door and a wake that a refusal before any wake never pays.
pub(super) const PAID: [&str; 3] = ["door.listing", "owner.claim", "actor.restore"];

/// The run once its faults have stopped, with a desk of this id opened by a person, and every node started again after,
/// so no life of a node has seen that desk's files or holds it: the relay's place. Time passes again once they have all
/// started, as the quiet phase passes it, so a start that fails on its own, its probe of the store or its deadline, has
/// failed and been replaced by the supervisor before anything is judged.
pub(super) fn quiet_with_a_desk(run: &mut Run, id: &str) -> Result<Place, Failure> {
    let Some(relay) = run.places.iter().find_map(|tenant| tenant.relay) else {
        return Err(failed(run, "nothing tested: no tenant holds the relay".to_owned()));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let principal = apps::caller(relay.tenant, CallerKind::Person);
    let request = apps::a_move(
        relay,
        (DESK, id),
        ("open_desk", vec![]),
        principal,
        &format!("{id}-open"),
    )
    .map_err(|why| failed(run, why))?;
    let told = run.ask(To::Any, &request)?.told;
    if told != Some(200) {
        return Err(failed(
            run,
            format!("the desk {id} was told {told:?} as it opened, not 200"),
        ));
    }
    every_node_starts_again(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    Ok(relay)
}

/// Each node stops and boots again, and the run settles.
pub(super) fn every_node_starts_again(run: &mut Run) -> Result<(), Failure> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()
}

/// A traceparent of this seed's, the `at`th of the run, so each request has a trace of its own and its spans are told.
pub(super) fn traced(seed: u64, at: u8) -> Vec<(String, String)> {
    let trace = format!("{seed:016x}{:016x}", u64::from(at).saturating_add(1));
    let parent = format!("{:016x}", u64::from(at).saturating_add(0x77));
    vec![("traceparent".to_owned(), format!("00-{trace}-{parent}-01"))]
}

/// One span line: its view and its fields by label.
pub(super) struct Line<'a> {
    pub(super) what: &'a str,
    pub(super) fields: BTreeMap<&'a str, &'a str>,
}

/// Every span line the nodes said from `from` on, each with the node that said it.
pub(super) fn lines_from(run: &Run, from: usize) -> Vec<(u64, Line<'_>)> {
    let said = run.sim.node_said().get(from..).unwrap_or_default();
    said.iter()
        .filter_map(|(node, whole)| {
            let mut words = whole.split(' ');
            let what = words.next()?;
            let fields: BTreeMap<&str, &str> = words.filter_map(|word| word.split_once('=')).collect();
            fields
                .contains_key("trace_id")
                .then_some((*node, Line { what, fields }))
        })
        .collect()
}

/// A span line's own span.
pub(super) fn span_of<'a>(line: &Line<'a>) -> Option<&'a str> {
    line.fields.get("span_id").copied()
}

/// A span line's parent's span.
pub(super) fn parent_of<'a>(line: &Line<'a>) -> Option<&'a str> {
    line.fields.get("parent_span_id").copied()
}

/// Each ask that read a record, of a request told from `from` on, each with the node that told it: the record's own
/// asks, apart from those its shell made first of its app's control actor or of its tenant, which a node's life lists
/// and wakes once, whatever their request asks of the record.
pub(super) fn record_reads<'a>(lines: &'a [(u64, Line<'a>)]) -> Vec<(u64, &'a Line<'a>)> {
    let requests: Vec<Option<&str>> = lines
        .iter()
        .filter(|(_, line)| line.what == "request")
        .map(|(_, line)| span_of(line))
        .collect();
    lines
        .iter()
        .filter(|(_, line)| {
            line.what == "read"
                && line.fields.get("name").copied() == Some("record")
                && requests.contains(&parent_of(line))
        })
        .map(|(node, line)| (*node, line))
        .collect()
}

/// Each stage a door or a wake paid inside a record's own read of any request told from `from` on.
pub(super) fn paid_by_record_reads(run: &Run, from: usize) -> Vec<String> {
    let lines = lines_from(run, from);
    let reads: Vec<Option<&str>> = record_reads(&lines)
        .into_iter()
        .map(|(_, line)| span_of(line))
        .collect();
    lines
        .iter()
        .filter(|(_, line)| PAID.contains(&line.what) && reads.contains(&parent_of(line)))
        .map(|(node, line)| format!("{} on node {node}", line.what))
        .collect()
}

pub(super) fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
