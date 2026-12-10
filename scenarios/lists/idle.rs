//! A pass asks no record it caught up and its node then put out idle (S-READ-09): a run that installs the waits through
//! the front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the faults
//! (`Sim::quiet`), opens a few waits of its own and settles each, so no timer of theirs is left to move them, and then
//! moves none of them again. No node is stopped. It lists the waits again and again, so a node holds the app's index all
//! along, as the index of an app people use is held, and lets the index's passes and the waits' idle periods go by.
//!
//! First a pass asks each wait for its rows with no node holding it, which takes it up under a new epoch, and is given
//! the time a pass takes to end. From then on, through three whole periods of the passes, in which each wait's node puts
//! it out once it has been idle, it holds the run to this:
//! - no round of the index's passes, as the node told it, finds an actor behind;
//! - none of the waits holds a file of a later epoch in the bucket, so no pass took one up again.
//!
//! On a live node each round asked every record of the app, 27,905 of them: each was taken up under a new epoch, put out
//! idle or to make room, and asked again by the next round, though nothing had moved it (a production node, 30 November).
//! `a_pass_after_a_restart_asks_only_what_moved` goes round this once, in its first start, which it does not judge: it
//! stops every node before the records taken up again have been idle long enough to be put out, so the files its pass
//! recorded are still their newest and no later start takes them up.
//!
//! check = "a_pass_leaves_an_idle_actor_it_caught_up"
//! covers = ["S-READ-09"]
//! route = "dst"

use super::starting::{A_PASS_MS, BETWEEN_LOOKS, STILL_LOOKS, listed};
use super::{WAIT_SET, Waits, failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_ir::limits::INDEX_PASS_EVERY;
use temper_kernel::commit::index::INDEX_ACTOR;
use temper_sim::Failure;

/// How many waits the scenario opens of its own.
const WAITS: usize = 5;
/// How many periods of the passes may go by before a pass has taken every wait up, or the scenario says nothing was
/// tested.
const PERIODS_TO_TAKE_UP: u64 = 6;
/// How many whole periods of the passes the waits are watched after that: each is put out idle in the first.
const PERIODS_WATCHED: u64 = 3;
/// What a round of the index's passes is.
const ROUND: &str = "index: a round of its passes";

pub fn a_pass_leaves_an_idle_actor_it_caught_up(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = left_at_rest(&mut run, seed);
    run.ended(judged.err())
}

fn left_at_rest(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("iw-{seed}-{at}")).collect();
    for id in &ids {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    let actors: Vec<String> = ids.iter().map(|id| waits.place.record(WAIT_SET, id)).collect();
    let moved_under = newest_epochs(run, &actors);
    let period = INDEX_PASS_EVERY.value().0;
    let until = after(run, period.saturating_mul(PERIODS_TO_TAKE_UP));
    while newest_epochs(run, &actors)
        .iter()
        .zip(&moved_under)
        .any(|(now, then)| now <= then)
    {
        if run.sim.world().elapsed_ms() >= until {
            let said = format!(
                "nothing tested: in {PERIODS_TO_TAKE_UP} periods no pass took every wait up: their newest epochs went \
                 from {moved_under:?} to {:?}",
                newest_epochs(run, &actors)
            );
            return Err(failure_of(run, said));
        }
        looked(run, &waits)?;
    }
    // The pass that took the last of them up ends, its feed taken, well before any of them has been idle long enough.
    let until = after(run, A_PASS_MS);
    while run.sim.world().elapsed_ms() < until {
        looked(run, &waits)?;
    }
    let caught_up_under = newest_epochs(run, &actors);
    let told_before = run.sim.node_said().len();
    let until = after(run, period.saturating_mul(PERIODS_WATCHED));
    let mut put_out = false;
    while run.sim.world().elapsed_ms() < until {
        looked(run, &waits)?;
        put_out |= !held(run, &actors);
    }
    let now = newest_epochs(run, &actors);
    let rounds = rounds_told(run, &waits, told_before);
    let again = now
        .iter()
        .zip(&caught_up_under)
        .filter(|(now, then)| now > then)
        .count();
    let behind = rounds.iter().filter(|(_, behind)| *behind != Some(0)).count();
    if again > 0 || behind > 0 {
        let said = format!(
            "with no move and no restart, passes took up {again} of the {WAITS} waits again after a pass had caught \
             them up (newest epochs {caught_up_under:?} to {now:?}), and {behind} of {} rounds found an actor behind \
             (listed and behind: {rounds:?})",
            rounds.len()
        );
        return Err(failure_of(run, said));
    }
    let least = u64::try_from(WAITS).unwrap_or(u64::MAX);
    let whole = rounds
        .iter()
        .filter(|(listed, _)| listed.is_some_and(|listed| listed >= least))
        .count();
    if !put_out || whole < 2 {
        let said = format!(
            "nothing tested: in {PERIODS_WATCHED} periods {whole} rounds listed the {WAITS} waits, and a look that \
             found none of them held came: {put_out}"
        );
        return Err(failure_of(run, said));
    }
    Ok(())
}

/// The run's clock this long from now.
fn after(run: &Run, ms: u64) -> u64 {
    run.sim.world().elapsed_ms().saturating_add(ms)
}

/// One list of the waits, which keeps the index held, and the run let go on; or the failure that its clock stood still.
fn looked(run: &mut Run, waits: &Waits) -> Result<(), Failure> {
    listed(run, waits, 1, 0)?;
    let before = run.sim.world().elapsed_ms();
    for _ in 0..STILL_LOOKS {
        run.steps(BETWEEN_LOOKS)?;
        if run.sim.world().elapsed_ms() > before {
            return Ok(());
        }
    }
    Err(failure_of(
        run,
        format!("the run's clock stood still for {STILL_LOOKS} looks"),
    ))
}

/// Whether any node holds any of these actors now.
fn held(run: &Run, actors: &[String]) -> bool {
    let world = run.sim.world();
    let nodes = world.nodes();
    nodes.iter().any(|node| actors.iter().any(|actor| node.ready(actor)))
}

/// The newest epoch of each of these actors' files in the bucket, in their order, 0 for one with none.
fn newest_epochs(run: &Run, actors: &[String]) -> Vec<u64> {
    actors
        .iter()
        .map(|actor| {
            let files = run.sim.world().stored_files(actor);
            files.iter().map(|file| file.epoch).max().unwrap_or(0)
        })
        .collect()
}

/// How many actors each round of the waits' index listed, and how many it was behind on, as the nodes told them since
/// this many lines: none for a count its line does not hold.
fn rounds_told(run: &Run, waits: &Waits, since: usize) -> Vec<(Option<u64>, Option<u64>)> {
    let index = waits.place.actor(INDEX_ACTOR);
    let mut parts = index.split('-');
    let (tenant, app) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let (tenant, app) = (format!("tenant={tenant}"), format!("app={app}"));
    run.sim
        .node_said()
        .iter()
        .skip(since)
        .map(|(_, line)| line.as_str())
        .filter(|line| line.starts_with(ROUND))
        .filter(|line| {
            [&tenant, &app]
                .iter()
                .all(|field| line.split_whitespace().any(|word| word == *field))
        })
        .map(|line| {
            let count = |label: &str| {
                line.split_whitespace()
                    .find_map(|word| word.strip_prefix(label)?.strip_prefix('=')?.parse().ok())
            };
            (count("listed"), count("behind"))
        })
        .collect()
}
