//! A node holds more records than its file table holds loaded actors (S-CLUSTER-06: a node's cost follows pending
//! work, not data). Each loaded actor keeps its store's files open, so a node whose loaded actors are bounded by a
//! number of its own, and not by the files its process may open, runs out of files once enough records have been
//! touched, and from then on can start no actor (on the staging node, 21 November: "too many open files" at about
//! 11,000 records, under a file table of 65,536).
//!
//! A run started as the storm starts one, faults on from its first step, installs the waits through the front, and then
//! every node restarts under a file table of `OPEN_FILES`, as a node under `ulimit -n` does, too small to hold every
//! record it opens next loaded at once. It opens `WAITS` waits of its own and reads each back, asking again in rounds,
//! faults on, what it has not read yet. It holds the run to:
//! - no node's disk refuses an open for a full file table, from the restart on;
//! - every wait it opened is read back.
//!
//! check = "a_node_holds_more_records_than_its_open_files"
//! covers = ["S-CLUSTER-06"]
//! route = "dst"

use crate::lists::{failure_of, moved, read_one, waits_of};
use crate::suite::storm::Run;
use crate::{Ending, Entry};
use temper_sim::Failure;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_node_holds_more_records_than_its_open_files",
    run: a_node_holds_more_records_than_its_open_files,
}];

/// The files each node's process may hold open after the restart: what about 16 loaded actors keep open, at the 7
/// files each the vendored storage holds (docs/execution.md: 70,024 files for 10,000 loaded actors).
const OPEN_FILES: u64 = 112;
/// How many waits the scenario opens: more than every node of a run could hold loaded at once under `OPEN_FILES`.
const WAITS: usize = 72;
/// How many rounds the reads have to find every wait, each round opening again what is not read yet.
const ROUNDS: usize = 8;
/// How many steps of the run go by between rounds, faults on.
const BETWEEN_ROUNDS: usize = 40;

pub fn a_node_holds_more_records_than_its_open_files(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    let judged = held_within_its_files(&mut run, seed);
    run.ended(judged.err())
}

fn held_within_its_files(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to open".to_owned(),
        ));
    };
    run.sim.restart_holding_open_files(OPEN_FILES, &mut run.judge)?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("fw-{seed}-{at}")).collect();
    for id in &ids {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
    }
    let mut unread = ids;
    for _ in 0..ROUNDS {
        run.steps(BETWEEN_ROUNDS)?;
        let mut still = vec![];
        for id in unread {
            if read_one(run, &waits, &id)?.is_none() {
                still.push(id);
            }
        }
        unread = still;
        if unread.is_empty() {
            break;
        }
        for id in &unread {
            moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        }
    }
    let refused = run.sim.take_refused_opens();
    if refused > 0 {
        return Err(failure_of(
            run,
            format!(
                "the nodes' disks refused {refused} opens for a full file table of {OPEN_FILES}: a node held more \
                 actors loaded than its files allow"
            ),
        ));
    }
    if !unread.is_empty() {
        return Err(failure_of(
            run,
            format!(
                "{} of the {WAITS} waits opened were never read back in {ROUNDS} rounds: {}",
                unread.len(),
                unread.join(", ")
            ),
        ));
    }
    Ok(())
}
