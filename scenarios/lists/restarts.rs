//! A pass after a restart asks only the records that moved (S-READ-04): a run that installs the waits through the front
//! with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the faults (`Sim::quiet`),
//! opens a few waits of its own and settles each, so no timer of theirs is left to move them, and then restarts every
//! node again and again, as a deploy does (each stop sudden), with no move in between. After each start it lists the waits once, so a node
//! takes up the app's index and its passes over the app list the store, and lets the run go on past that start's first
//! pass and one whole period of them.
//!
//! What it holds the run to, as the bucket shows it: from the second start on, a pass takes up no wait that no move has
//! moved since the index caught it up, so none of them holds a file of an epoch it did not hold before that start. A
//! pass that keeps the place of a record's files as it listed them, before its ask took the record up, finds the
//! snapshot of that take-up newer at the next start and takes the record up again, every record it ever asked, at every
//! start. On a live node that is every record of the app, in order, for minutes, and the next deploy comes before the
//! last of them is reached (DST-FINDINGS 242).
//!
//! check = "a_pass_after_a_restart_asks_only_what_moved"
//! covers = ["S-READ-04"]
//! route = "dst"

use std::collections::BTreeMap;

use super::{failure_of, got, moved, waits_of};
use crate::Ending;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_ir::limits::{INDEX_PASS_AFTER_START, INDEX_PASS_EVERY};
use temper_sim::{Failure, Step};

/// The record type the waits app keeps.
const WAIT_SET: &str = "Wait";
/// How many waits the scenario opens of its own.
const WAITS: usize = 5;
/// How many times every node starts again: the first start's passes catch the waits up, and each start after it must
/// leave them as they are.
const STARTS: usize = 3;
/// How long on the run's clock past a start a pass may take to list the store and ask what it found behind.
const A_PASS_MS: u64 = 60_000;
/// How many steps of the run go by between looks at its clock.
const BETWEEN_LOOKS: usize = 60;
/// How many tries a list gets after a start before the scenario says no node took up the index.
const LIST_TRIES: usize = 20;

pub fn a_pass_after_a_restart_asks_only_what_moved(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = left_as_they_are(&mut run, seed);
    run.ended(judged.err())
}

fn left_as_they_are(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("rw-{seed}-{at}")).collect();
    for id in &ids {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    let actors: Vec<(String, String)> = ids
        .iter()
        .map(|id| (id.clone(), waits.place.record(WAIT_SET, id)))
        .collect();
    let mut epochs = newest_epochs(run, &actors);
    for start in 0..STARTS {
        restarted(run)?;
        listed(run, &waits, start)?;
        past_its_passes(run, start)?;
        let now = newest_epochs(run, &actors);
        if start > 0 {
            let taken: Vec<String> = actors
                .iter()
                .filter(|(id, _)| now.get(id) > epochs.get(id))
                .map(|(id, _)| format!("{id} (epoch {:?} to {:?})", epochs.get(id), now.get(id)))
                .collect();
            if !taken.is_empty() {
                let said = format!(
                    "after start {start}, with no move since the last, a pass took up {} of the {WAITS} waits again: {}",
                    taken.len(),
                    taken.join(", ")
                );
                return Err(failure_of(run, said));
            }
        }
        epochs = now;
    }
    Ok(())
}

/// The newest epoch of each wait's files in the bucket, by its id.
fn newest_epochs(run: &Run, actors: &[(String, String)]) -> BTreeMap<String, u64> {
    actors
        .iter()
        .filter_map(|(id, actor)| {
            let newest = run
                .sim
                .world()
                .stored_files(actor)
                .iter()
                .map(|file| file.epoch)
                .max()?;
            Some((id.clone(), newest))
        })
        .collect()
}

/// Every node stopped and booted again, one after another, as a deploy restarts them, each stop as sudden as the
/// simulator's own restart's (`Sim::restart_holding_open_files`).
fn restarted(run: &mut Run) -> Result<(), Failure> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()
}

/// One list of the waits answered, so a node holds the app's index and its passes list the store.
fn listed(run: &mut Run, waits: &super::Waits, start: usize) -> Result<(), Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}?$top=1", waits.app);
    for _ in 0..LIST_TRIES {
        if got(run, waits, &path)?.is_some_and(|answer| front::done(&answer)) {
            return Ok(());
        }
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!("after start {start}, no list was answered in {LIST_TRIES} tries"),
    ))
}

/// The run's clock past this start's first pass and one whole period of them, with time for each to end.
fn past_its_passes(run: &mut Run, start: usize) -> Result<(), Failure> {
    let wait = INDEX_PASS_AFTER_START
        .value()
        .0
        .saturating_add(INDEX_PASS_EVERY.value().0)
        .saturating_add(A_PASS_MS);
    let until = run.sim.world().elapsed_ms().saturating_add(wait);
    while run.sim.world().elapsed_ms() < until {
        let before = run.sim.world().elapsed_ms();
        run.steps(BETWEEN_LOOKS)?;
        if run.sim.world().elapsed_ms() == before {
            return Err(failure_of(
                run,
                format!("the run's clock stood still after start {start}"),
            ));
        }
    }
    run.drain()
}
