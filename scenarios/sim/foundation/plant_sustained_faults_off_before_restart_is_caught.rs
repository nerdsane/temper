//! covers = ["C-09"]
//! route = "dst"
//!
//! The plant: a partition heals and a full disk gets its room back as soon as a node is down, and neither
//! starts while one is, so a restart never meets them. The run's own watch must catch it, at the
//! transition where the fault ends before its time.
use super::fault_list::Rules;
use super::{full_disk_stays_full_through_a_restart as full_disk, partition_holds_through_a_restart as partition};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{folded, run_seed};
use std::collections::BTreeMap;
use temper_sim::{ENDED_EARLY, FaultKind, Options, Plant};

const SEEDS: u64 = 6;

fn planted(options: Options) -> Options {
    Options {
        plant: Some(Plant::LastingFaultsOffWhileANodeIsDown),
        ..options
    }
}

/// Runs under the plant, and whether its watch caught it.
fn caught(
    seed: u64,
    kind: FaultKind,
    options: &Options,
    actors_each: usize,
    hashes: &mut Vec<String>,
) -> Result<(), String> {
    let mut fired = BTreeMap::<FaultKind, u64>::new();
    let mut caught = 0;
    for s in seed..seed.saturating_add(SEEDS) {
        let mut rules = Rules::new(actors_each);
        let (sim, failure) = run_seed::<Sample>(s, planted(options.clone()), &mut rules);
        hashes.push(sim.trace_hash());
        for (fault, count) in sim.fired() {
            *fired.entry(fault).or_default() += count;
        }
        match failure {
            Some(failure) if failure.message.contains(ENDED_EARLY) => caught += 1,
            Some(failure) => {
                return Err(format!(
                    "seed {s} transition {}: {}",
                    failure.transition, failure.message
                ));
            }
            None if sim.sustained().boots_inside_partition + sim.sustained().boots_on_full_disk > 0 => {
                return Err("a restart met the fault with the plant in place".to_owned());
            }
            None => {}
        }
    }
    if !fired.contains_key(&kind) || !fired.contains_key(&FaultKind::CrashRestart) {
        Err(format!("the plant never ran: {kind:?} fired {fired:?}"))
    } else if caught == 0 {
        Err(format!("the plant went unnoticed for {kind:?}"))
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let checked = caught(
        seed,
        FaultKind::Partition,
        &partition::options(),
        partition::ACTORS_EACH,
        &mut hashes,
    )
    .and_then(|()| {
        caught(
            seed,
            FaultKind::DiskFull,
            &full_disk::options(),
            full_disk::ACTORS_EACH,
            &mut hashes,
        )
    });
    match checked {
        Ok(()) => Ending::passed(folded(&hashes)),
        Err(message) => Ending::failed(folded(&hashes), message),
    }
}
