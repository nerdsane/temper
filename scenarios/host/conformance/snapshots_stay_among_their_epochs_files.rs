//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "A cached snapshot stays among its own epoch's files, and an earlier epoch's files are deleted only behind a later owner's stored first snapshot"
//!
//! The harness's audit ends a run if a process writes into an epoch it does not own, if a file holds
//! other than its name says, if an epoch starts with anything but a snapshot, or if a file skips a number,
//! so a snapshot can be nowhere but among its own epoch's files. Here the hook adds what the bucket must
//! show on every transition: each epoch's files run from a first snapshot with no gap, and a file gone
//! from an earlier epoch has a later epoch's first snapshot in front of it. The pinned runtime deletes
//! none of an actor's files today, so the last part waits on a runtime that does. This runs under the seed's
//! faults, and then on a script in which one holder stores enough for a later snapshot and another takes
//! over, so that both are surely there, or this says nothing.
use super::scripted::{ACTOR, held_by_node_1, lease_runs_out};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Failure, Options, Request, Scenario, Schedule, Sim, Step, StoredFile, World};

/// More files than a holder stores between snapshots.
const WRITES: u64 = 20;

struct Files {
    writes: Writes,
    actors: BTreeSet<String>,
    /// What the bucket held of each actor at the last look.
    seen: BTreeMap<String, BTreeSet<StoredFile>>,
    /// Snapshots past an epoch's first, and epochs after an actor's first.
    later_snapshots: u64,
    later_epochs: u64,
}
impl Scenario for Files {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let request = self.writes.next(rng)?;
        self.actors.insert(request.actor.clone());
        Some(request)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for actor in &self.actors {
            let files: BTreeSet<StoredFile> = world.stored_files(actor).into_iter().collect();
            let before = self.seen.get(actor);
            let new_since = |file: &&StoredFile| before.is_none_or(|before| !before.contains(file));
            let mut epochs = BTreeSet::new();
            for file in &files {
                epochs.insert(file.epoch);
                let first = files.contains(&StoredFile {
                    epoch: file.epoch,
                    txid: 1,
                    snapshot: true,
                });
                let previous = file.txid == 1
                    || files
                        .iter()
                        .any(|other| other.epoch == file.epoch && other.txid == file.txid - 1);
                if new_since(&file) && (!first || !previous) {
                    return Err(format!(
                        "{actor}'s {file:?} landed in an epoch that does not run from a first snapshot to it"
                    ));
                }
            }
            for gone in before.into_iter().flatten().filter(|file| !files.contains(file)) {
                let behind = epochs.iter().any(|epoch| {
                    *epoch > gone.epoch
                        && files.contains(&StoredFile {
                            epoch: *epoch,
                            txid: 1,
                            snapshot: true,
                        })
                });
                if !behind {
                    return Err(format!(
                        "{actor}'s {gone:?} was deleted with no later owner's first snapshot stored"
                    ));
                }
            }
            let new = files.iter().filter(new_since);
            self.later_snapshots += u64::from(new.into_iter().any(|file| file.snapshot && file.txid > 1));
            self.later_epochs += u64::from(epochs.len() > 1);
            self.seen.insert(actor.clone(), files);
        }
        Ok(())
    }
}

impl Files {
    fn new() -> Self {
        Self {
            writes: Writes::of(&["add"]),
            actors: BTreeSet::new(),
            seen: BTreeMap::new(),
            later_snapshots: 0,
            later_epochs: 0,
        }
    }
}

fn scripted(seed: u64, checks: &mut Files) -> Result<Sim<Sample>, Failure> {
    checks.actors.insert(ACTOR.to_owned());
    let mut sim = held_by_node_1(seed, checks)?;
    for write in 2..WRITES {
        sim.send(1, ACTOR, &request("add", write), checks)?;
        sim.drive(checks, |_| true, |_| false)?;
    }
    sim.apply(Step::Crash(1), checks)?;
    lease_runs_out(&mut sim, &[2, 3], checks)?;
    sim.send(2, ACTOR, &request("add", WRITES), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Files::new();
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut checks);
    let under_faults = ending(&sim, failure, Ok(()));
    if under_faults.failed.is_some() {
        return under_faults;
    }
    drop(sim);
    let mut checks = Files::new();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(folded(&[under_faults.trace, failure.trace]), failure.message),
    };
    let last = if checks.later_epochs == 0 {
        Err("no actor had files in two epochs: nothing tested".to_owned())
    } else if checks.later_snapshots == 0 {
        Err("no epoch stored a snapshot past its first: nothing tested".to_owned())
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[under_faults.trace, end.trace]);
    end
}
