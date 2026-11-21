//! A node holds more records than its file table holds loaded actors (S-CLUSTER-06: a node's cost follows pending
//! work, not data). Each loaded actor keeps its store's files open, so a node whose loaded actors are bounded by a
//! number of its own, and not by the files its process may open, runs out of files once enough records have been
//! touched, and from then on can start no actor (on the staging node, 21 November: "too many open files" at about
//! 11,000 records, under a file table of 65,536).
//!
//! The cluster is production's machine for a transition table on two nodes (the suite's `Things`, as `mbt` runs it).
//! Every node restarts under a file table of `OPEN_FILES`, as a node under `ulimit -n` does: too small to hold
//! `RECORDS` records loaded at once. Clients then move each record, all at once; every node crashes and boots again,
//! and clients move each record a second time, so each is loaded anew from its store. A client sends again, under the
//! same key, what was not answered. It holds the run to:
//! - no node's disk refuses an open for a full file table, from the restart on;
//! - a node put an idle actor out to make room for another (its engine's `ClosedToMakeRoom`), so the run did press
//!   on what a node holds: with nothing put out, nothing was tested;
//! - every record's second move was answered.
//!
//! The file table is the fault this run injects, at the disk's seam, and its crashes are its own, as `mbt`'s runs take
//! only their model's faults (decision 189): under the simulator's seeded faults nodes crash and boot so often that,
//! across seeds 0 to 5 with clients sending again, no node held more than 16 actors loaded at once, and the platform's
//! storm no more than 8, so the table was never full and nothing was tested.
//!
//! check = "a_node_holds_more_records_than_its_open_files"
//! covers = ["S-CLUSTER-06"]
//! route = "dst"

use std::collections::BTreeMap;

use crate::suite::mbt::{ThingsMachine, a_things_actor, a_things_move};
use crate::{Ending, Entry};
use temper_sim::{Event, Failure, Options, Scenario, Sim, Step, World};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_node_holds_more_records_than_its_open_files",
    run: a_node_holds_more_records_than_its_open_files,
}];

/// The files each node's process may hold open after the restart: what 16 loaded actors keep open, at the 7 files
/// each the vendored storage holds (docs/execution.md: 70,024 files for 10,000 loaded actors).
const OPEN_FILES: u64 = 112;
/// How many records the clients move: more than both nodes together could hold loaded at once under `OPEN_FILES`.
const RECORDS: usize = 48;
/// How many times a client sends a move that was not answered, under its one key, before it gives up.
const ATTEMPTS: usize = 6;
/// The nodes of the run.
const NODES: [u64; 2] = [1, 2];

/// How each call ended, by its id, as the run's events said: answered or not.
#[derive(Default)]
struct Calls {
    ended: BTreeMap<u64, bool>,
}
impl Scenario for Calls {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, .. } => {
                self.ended.insert(*call, true);
            }
            Event::NotAnswered { call, .. } => {
                self.ended.insert(*call, false);
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn a_node_holds_more_records_than_its_open_files(seed: u64) -> Ending {
    let options = Options {
        nodes: NODES.to_vec(),
        faults: vec![],
        ..Options::default()
    };
    let mut calls = Calls::default();
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut calls)
        .and_then(|mut sim| held_within_its_files(&mut sim, &mut calls, seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn held_within_its_files(sim: &mut Sim<ThingsMachine>, calls: &mut Calls, seed: u64) -> Result<(), Failure> {
    sim.restart_holding_open_files(OPEN_FILES, calls)?;
    let mut answered_twice = 0;
    for (round, move_name) in ["a", "b"].into_iter().enumerate() {
        if round == 1 {
            for node in NODES {
                sim.apply(Step::Crash(node), calls)?;
                sim.apply(Step::Boot(node), calls)?;
            }
        }
        let mut unanswered: Vec<usize> = (0..RECORDS).collect();
        for _ in 0..ATTEMPTS {
            let mut sent = vec![];
            for &at in &unanswered {
                let id = format!("f{at}");
                let body = a_things_move(&id, &format!("{id}-{move_name}"), move_name);
                sent.push((
                    at,
                    sim.send(NODES[at % NODES.len()], &a_things_actor(&id), &body, calls)?,
                ));
            }
            sim.drive(calls, |_| true, |_| false)?;
            unanswered = sent
                .into_iter()
                .filter(|(_, call)| calls.ended.get(call) != Some(&true))
                .map(|(at, _)| at)
                .collect();
            if unanswered.is_empty() {
                break;
            }
        }
        if round == 1 {
            answered_twice = RECORDS - unanswered.len();
        }
    }
    let refused = sim.take_refused_opens();
    let most_loaded = sim
        .loaded_on_each_node()
        .iter()
        .map(|(_, count)| *count)
        .max()
        .unwrap_or(0);
    let failed = |message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    if refused > 0 {
        return Err(failed(format!(
            "the nodes' disks refused {refused} opens for a full file table of {OPEN_FILES}: a node held more actors \
             loaded than its files allow ({most_loaded} on one at the end)"
        )));
    }
    if !sim.closed_an_idle_actor_to_make_room() {
        return Err(failed(format!(
            "nothing tested: no node put an idle actor out to make room under a file table of {OPEN_FILES} \
             ({most_loaded} on one at the end)"
        )));
    }
    if answered_twice < RECORDS {
        return Err(failed(format!(
            "{answered_twice} of the {RECORDS} records' second moves were answered in {ATTEMPTS} sends, under a file \
             table of {OPEN_FILES}"
        )));
    }
    Ok(())
}
