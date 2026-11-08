//! covers = ["C-09"]
//! route = "dst"
//!
//! Holders keep being replaced while their handlers run, under the rest of the list too. The rules in
//! `fault_list.rs` fail the run at the transition where a caller gets a reply only a replaced holder
//! finished, or a target gets a message only a replaced holder sent. This looks at what those rules
//! met, so that they are not true for want of a replaced holder.
use super::fault_list::look;
use crate::Ending;
use temper_sim::{FaultKind, Options};

const SEEDS: u64 = 12;
const ACTORS_EACH: usize = 2;

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![
            FaultKind::StalledHolder,
            FaultKind::Partition,
            FaultKind::CrashRestart,
            FaultKind::MessageDelayed,
        ],
        rates: vec![
            (FaultKind::StalledHolder, 80),
            (FaultKind::Partition, 10),
            (FaultKind::CrashRestart, 10),
        ],
        steps: 2_000,
        ..Options::default()
    };
    let seen = match look(seed, SEEDS, ACTORS_EACH, &options) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    let checked = if seen.replaced_runs == 0 {
        Err("no handler finished on a holder the bucket had replaced".to_owned())
    } else if !seen.check_fenced() {
        Err("no ownership check ever found its holder replaced".to_owned())
    } else if seen.answered == 0 {
        Err("no write was answered".to_owned())
    } else if seen.relays_landed == 0 {
        Err("no relay's message reached its target".to_owned())
    } else {
        Ok(())
    };
    seen.ending(checked)
}
