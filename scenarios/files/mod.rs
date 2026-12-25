//! Records a node has touched stop no other actor from serving (S-TENANT-05: a failure never stops, blocks or delays
//! serving any other actor). Each loaded actor keeps its store's files open, so a node whose loaded actors are bounded
//! by a number of its own, and not by the files its process may open, fills its file table once enough records have
//! been touched, and from then on every other actor's start fails to open its store: one app's busy records stop
//! every actor of every app on the node (on the staging node, 21 November: "too many open files" at about 11,000
//! records, under a file table of 65,536). What a node's files cost as its records grow is a budget's, S-CLUSTER-06's
//! (checks/83-open-files).
//!
//! The cluster is production's machine for a transition table on two nodes (the suite's `Things`, as `mbt` runs it).
//! Every node restarts under a file table of `OPEN_FILES`, as a node under `ulimit -n` does: too small to hold
//! `RECORDS` records loaded at once. Clients then move each record, all at once; every node crashes and boots again,
//! and clients move each record a second time, so each is loaded anew from its store. A client sends again, under the
//! same key, what was not answered or stopped before its key. It holds the run to:
//! - every record's first move commits, its receipt naming a position of the record's log;
//! - every record's second move commits after the restart at a later position of the same record's log, so the
//!   record came back from its store with its first move in it;
//! - no node's disk refuses an open for a full file table, from the restart on;
//! - a node put an idle actor out to make room for another (its engine's `ClosedToMakeRoom`), so the run did press
//!   on what a node holds: with nothing put out, nothing was tested.
//!
//! The file table is the fault this run injects, at the disk's seam, and its crashes are its own, as `mbt`'s runs take
//! only their model's faults (decision 189): under the simulator's seeded faults nodes crash and boot so often that,
//! across seeds 0 to 5 with clients sending again, no node held more than 16 actors loaded at once, and the platform's
//! storm no more than 8, so the table was never full and nothing was tested.
//!
//! check = "a_node_holds_more_records_than_its_open_files"
//! covers = ["S-TENANT-05"]
//! route = "dst"

use std::collections::BTreeMap;

use crate::suite::mbt::{ThingsMachine, a_things_actor, a_things_move};
use crate::{Ending, Entry};
use temper_kernel::commit::MoveReply;
use temper_sim::{Event, Failure, Options, Scenario, Sim, Step, World};

mod imported;
mod stream;
mod unnamed_upload;
mod unpermitted;
mod upload;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_node_holds_more_records_than_its_open_files",
        run: a_node_holds_more_records_than_its_open_files,
    },
    Entry {
        name: "a_file_reads_back_as_it_went_in",
        run: upload::a_file_reads_back_as_it_went_in,
    },
    Entry {
        name: "a_file_is_read_only_by_whom_its_app_lets",
        run: unpermitted::a_file_is_read_only_by_whom_its_app_lets,
    },
    Entry {
        name: "a_file_brought_in_keeps_its_times_and_bytes_by_one_move",
        run: imported::a_file_brought_in_keeps_its_times_and_bytes_by_one_move,
    },
    Entry {
        name: "an_unnamed_upload_skips_import",
        run: unnamed_upload::an_unnamed_upload_skips_import,
    },
    Entry {
        name: "a_large_file_streams_past_request_body",
        run: stream::a_large_file_streams_past_request_body,
    },
];

/// The files each node's process may hold open after the restart: what 14 loaded actors hold open at once, at the 8
/// files each the vendored storage holds at most (`temperd_storage::FILES_PER_LOADED_ACTOR`).
const OPEN_FILES: u64 = 112;
/// How many records the clients move: more than both nodes together could hold loaded at once under `OPEN_FILES`.
const RECORDS: usize = 48;
/// How many times a client sends a move that was not answered, under its one key, before it gives up.
const ATTEMPTS: usize = 6;
/// The nodes of the run.
const NODES: [u64; 2] = [1, 2];

/// What each answered call was told, by its id, as the run's events said: its reply's bytes.
#[derive(Default)]
struct Calls {
    replies: BTreeMap<u64, Vec<u8>>,
}
impl Scenario for Calls {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { call, reply, .. } = event {
            self.replies.insert(*call, reply.clone());
        }
        Ok(())
    }
}

/// What a call came to: committed at a position of its record's log, or nothing yet, so its client sends it again.
fn receipt(calls: &Calls, call: u64, id: &str) -> Result<Option<u64>, String> {
    let Some(reply) = calls.replies.get(&call) else {
        return Ok(None);
    };
    match MoveReply::from_bytes(reply).map_err(|why| format!("{id}'s reply reads as {why:?}"))? {
        MoveReply::Applied { position } | MoveReply::Replayed { position } => Ok(Some(position)),
        // Nothing of the move ran and nothing is decided: only a repeat under its key settles it.
        MoveReply::BeforeItsKey { .. } => Ok(None),
        refused @ MoveReply::Refused { .. } => Err(format!("{id}'s move was refused: {refused:?}")),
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
    let failed = |sim: &Sim<ThingsMachine>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    // Each record's receipt in each round: the position of its log its move committed at.
    let mut receipts: [BTreeMap<usize, u64>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for (round, move_name) in ["a", "b"].into_iter().enumerate() {
        if round == 1 {
            for node in NODES {
                sim.apply(Step::Crash(node), calls)?;
                sim.apply(Step::Boot(node), calls)?;
            }
        }
        for _ in 0..ATTEMPTS {
            let mut sent = vec![];
            for at in (0..RECORDS).filter(|at| !receipts[round].contains_key(at)) {
                let id = format!("f{at}");
                let body = a_things_move(&id, &format!("{id}-{move_name}"), move_name);
                sent.push((
                    at,
                    sim.send(NODES[at % NODES.len()], &a_things_actor(&id), &body, calls)?,
                ));
            }
            if sent.is_empty() {
                break;
            }
            sim.drive(calls, |_| true, |_| false)?;
            for (at, call) in sent {
                let id = format!("f{at}");
                match receipt(calls, call, &id) {
                    Ok(Some(position)) => {
                        receipts[round].insert(at, position);
                    }
                    Ok(None) => {}
                    Err(why) => return Err(failed(sim, why)),
                }
            }
        }
        let held = receipts[round].len();
        if held < RECORDS {
            return Err(failed(
                sim,
                format!(
                    "{held} of the {RECORDS} records' {} moves committed in {ATTEMPTS} sends, under a file table of \
                     {OPEN_FILES}",
                    ["first", "second"][round]
                ),
            ));
        }
    }
    for (at, second) in &receipts[1] {
        let first = receipts[0][at];
        if *second <= first {
            return Err(failed(
                sim,
                format!(
                    "f{at}'s second move committed at position {second} of its log after the restart, not past its \
                     first's {first}: the record came back without its first move"
                ),
            ));
        }
    }
    let refused = sim.take_refused_opens();
    let most_loaded = sim
        .loaded_on_each_node()
        .iter()
        .map(|(_, count)| *count)
        .max()
        .unwrap_or(0);
    if refused > 0 {
        return Err(failed(
            sim,
            format!(
                "the nodes' disks refused {refused} opens for a full file table of {OPEN_FILES}, so the actors they \
                 were for could not serve: a node held more actors loaded than its files allow ({most_loaded} on one \
                 at the end)"
            ),
        ));
    }
    if !sim.closed_an_idle_actor_to_make_room() {
        return Err(failed(
            sim,
            format!(
                "nothing tested: no node put an idle actor out to make room under a file table of {OPEN_FILES} \
                 ({most_loaded} on one at the end)"
            ),
        ));
    }
    Ok(())
}
