//! A list after a restart lists what the store holds, whatever was asked first (S-READ-04): a run that installs the waits
//! through the front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the faults
//! (`Sim::quiet`), opens a few waits of its own and settles each, so no move is left to them, and then restarts every
//! node, as a deploy does, and reads every one of its waits once before it asks any list. Then it lists them, and lets
//! the run go on past that start's first index pass and one whole period of them, and lists them again.
//!
//! What it holds the run to, as that last list answers: every wait the scenario settled before the start is listed. A
//! list is answered from the app's index; if reads that came first leave no node to take the index up, its passes never
//! run, nothing catches it up from the records' logs, and the list answers that the app holds no waits.
//!
//! check = "a_list_after_reads_lists_what_is_stored"
//! covers = ["S-READ-04"]
//! route = "dst"

use super::starting::{listed, past_its_passes, read, restarted};
use super::{failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_sim::Failure;

/// How many waits the scenario opens of its own.
const WAITS: usize = 8;
/// How many rows the scenario's list asks for: every wait it opened, with room for the setup's own.
const TOP: usize = 50;

pub fn a_list_after_reads_lists_what_is_stored(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = all_listed(&mut run, seed);
    run.ended(judged.err())
}

fn all_listed(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("lr-{seed}-{at}")).collect();
    for id in &ids {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    restarted(run)?;
    for id in &ids {
        read(run, &waits, id, 0)?;
    }
    let first = listed(run, &waits, TOP, 0)?;
    past_its_passes(run, 0)?;
    let last = listed(run, &waits, TOP, 0)?;
    let missing: Vec<&String> = ids
        .iter()
        .filter(|id| !last.contains(&format!("\"id\":\"{id}\"")))
        .collect();
    if !missing.is_empty() {
        return Err(failure_of(
            run,
            format!(
                "after a restart and a read of each of the {WAITS} settled waits, a list past the start's first index \
                 pass and one period leaves out {} of them ({}): it answered {}, and the list right after the reads {}",
                missing.len(),
                missing.iter().map(|id| id.as_str()).collect::<Vec<_>>().join(", "),
                last.chars().take(300).collect::<String>(),
                first.chars().take(300).collect::<String>()
            ),
        ));
    }
    Ok(())
}
