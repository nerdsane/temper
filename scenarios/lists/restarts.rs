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
//! Then it takes the index up late: it opens and settles one wait more and stops every node at once, right as the settle
//! is answered, so its feed may go with its node; starts them all again; lets the run go on, asking only single reads of
//! that wait, past the first pass of each node's passes, which found the index held nowhere; and lists the waits once, so
//! a node takes the index up with no commit of it. Within the first pass after a take-up and the time a pass takes
//! (`INDEX_PASS_AFTER_START` and `A_PASS_MS`, a fraction of `INDEX_PASS_EVERY`), the list holds that wait as its single
//! read does: a node that takes an index up passes over its app soon after, as one that takes it up with a commit does.
//!
//! check = "a_pass_after_a_restart_asks_only_what_moved"
//! covers = ["S-READ-09"]
//! route = "dst"

use std::collections::BTreeMap;

use super::starting::{A_PASS_MS, BETWEEN_LOOKS, STILL_LOOKS, listed, past_its_passes, restarted};
use super::{Read, WAIT_SET, failure_of, moved, read_of, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_ir::limits::INDEX_PASS_AFTER_START;
use temper_sim::{Failure, Step};

/// How many waits the scenario opens of its own.
const WAITS: usize = 5;
/// How many times every node starts again: the first start's passes catch the waits up, and each start after it must
/// leave them as they are.
const STARTS: usize = 3;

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
        listed(run, &waits, 1, start)?;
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
    caught_up_soon_after_a_late_take_up(run, &waits, seed)
}

/// One wait more, opened and settled, every node stopped at once as the settle is answered and started again, only single
/// reads of it past each start's first pass, then one list that takes the index up: within a pass after that take-up the
/// list holds the wait as its single read does.
fn caught_up_soon_after_a_late_take_up(run: &mut Run, waits: &super::Waits, seed: u64) -> Result<(), Failure> {
    let id = format!("rw-{seed}-late");
    moved(run, waits, (&id, "open"), &format!("{id}-open"))?;
    moved(run, waits, (&id, "settle"), &format!("{id}-settle"))?;
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in &nodes {
        run.apply(Step::Crash(*node))?;
    }
    for node in &nodes {
        run.apply(Step::Boot(*node))?;
    }
    run.drain()?;
    // Each node's work begins once its start has ended, and its first pass waits `INDEX_PASS_AFTER_START` after that and
    // takes up to `A_PASS_MS`: past both, every pass this start began has listed, and found the index held nowhere. The
    // run is kept busy with single reads of the wait, which ask its record and never the index, since a simulated node's
    // work takes its turns only while the run moves.
    let first_passes = INDEX_PASS_AFTER_START.value().0.saturating_add(A_PASS_MS);
    let until = run.sim.world().elapsed_ms().saturating_add(first_passes);
    let mut read = None;
    let mut still = 0;
    while run.sim.world().elapsed_ms() < until {
        let before = run.sim.world().elapsed_ms();
        if let Read::Record(seen) = read_of(run, waits, &id)? {
            read = Some(seen);
        }
        run.steps(BETWEEN_LOOKS)?;
        still = if run.sim.world().elapsed_ms() == before {
            still + 1
        } else {
            0
        };
        if still >= STILL_LOOKS {
            return Err(failure_of(
                run,
                format!("the run's clock stood still for {still} looks after the late start"),
            ));
        }
    }
    let Some(read) = read else {
        return Err(failure_of(
            run,
            format!("after the late start, {id} had no single read in {first_passes} ms"),
        ));
    };
    listed(run, waits, 1, STARTS)?;
    let taken_up_at = run.sim.world().elapsed_ms();
    let within = INDEX_PASS_AFTER_START.value().0.saturating_add(A_PASS_MS);
    let mut last = String::from("no list after the take-up");
    let mut first = true;
    while run.sim.world().elapsed_ms() <= taken_up_at.saturating_add(within) {
        match super::converges::the_whole_list(run, waits)? {
            Ok(Some((rows, _))) => {
                let row = rows.iter().find(|row| row.id == id);
                if row.is_some_and(|row| row.position == read.position && row.fields == read.fields) {
                    let after = run.sim.world().elapsed_ms().saturating_sub(taken_up_at);
                    let was = if first { "at once" } else { "behind at first" };
                    eprintln!("note: seed {seed}: {id} listed as read {after} ms after the take-up ({was})");
                    return Ok(());
                }
                last = row.map_or_else(
                    || format!("{id} not listed, read at {}", read.position),
                    |row| {
                        format!(
                            "{id} listed at {} as {}, read at {} as {}",
                            row.position, row.fields, read.position, read.fields
                        )
                    },
                );
            }
            Ok(None) => last = "a page of the list was not answered".to_owned(),
            Err(why) => return Err(failure_of(run, why)),
        }
        first = false;
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!(
            "a list took the index up after the late start, and in {within} ms no pass caught it up with {id}'s single read: {last}"
        ),
    ))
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
