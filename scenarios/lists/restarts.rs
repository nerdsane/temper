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
//! covers = ["S-READ-09"]
//! route = "dst"

use std::collections::BTreeMap;

use super::starting::{listed, past_its_passes, restarted};
use super::{WAIT_SET, failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_sim::Failure;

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
