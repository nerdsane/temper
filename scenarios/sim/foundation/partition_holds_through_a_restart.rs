//! covers = ["C-09"]
//! route = "dst"
//!
//! A partition holds past a lease and through the restart of a node it cuts off, and then heals.
//! Nothing is handed to the code under test: what crosses the cut just stops arriving, so all it
//! hears is what its own timers make of the silence.
use super::fault_list::{Look, WHAT_SILENCE_REACHES, look};
use crate::Ending;
use temper_sim::{FaultKind, Options};

const SEEDS: u64 = 12;
pub const ACTORS_EACH: usize = 4;

pub fn options() -> Options {
    Options {
        faults: vec![FaultKind::Partition, FaultKind::CrashRestart],
        rates: vec![(FaultKind::Partition, 40), (FaultKind::CrashRestart, 30)],
        steps: 2_500,
        ..Options::default()
    }
}

pub fn check(seen: &Look) -> Result<(), String> {
    let held = seen.sustained;
    if held.partitions_past_a_lease == 0 {
        Err("no partition outlasted a lease".to_owned())
    } else if held.boots_inside_partition == 0 {
        Err("no node restarted while a partition cut it off".to_owned())
    } else if held.held_after_boot == 0 {
        Err("no process that booted inside a partition was held to it".to_owned())
    } else if seen.plain_errors > 0 {
        Err(format!(
            "a partition reached the code under test as {} plain errors",
            seen.plain_errors
        ))
    } else if seen.not_answered == 0 {
        Err("no caller ever heard of a partition".to_owned())
    } else if let Some(path) = WHAT_SILENCE_REACHES.iter().find(|path| !seen.reached.contains(*path)) {
        Err(format!("the real code never reached \"{path}\" behind a partition"))
    } else if held.partitions_healed == 0 || held.answered_after_heal == 0 {
        Err(format!(
            "{} partitions healed and {} callers answered after",
            held.partitions_healed, held.answered_after_heal
        ))
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    match look(seed, SEEDS, ACTORS_EACH, &options()) {
        Ok(seen) => seen.ending(check(&seen)),
        Err(ending) => ending,
    }
}
