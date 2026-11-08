//! covers = ["C-09"]
//! route = "dst"
//!
//! A machine is gone, disk and all, also while another is recovering. Sometimes a blank one takes its
//! number and sometimes nothing does. Either way every write answered before the loss is in the restore
//! that follows it, from the bucket alone.
//!
//! Each run's watch fails it at the transition where a node lost for good boots, or one that lost its
//! disk boots on the old one. This looks at what the loss hit: machines that held actors with answered
//! writes on them, whose next restore looked for those writes.
use super::fault_list::look;
use crate::Ending;
use temper_sim::{FaultKind, Options, Window};

const SEEDS: u64 = 8;
const ACTORS_EACH: usize = 1;

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![
            FaultKind::NodeLostWithDisk,
            FaultKind::CrashRestart,
            FaultKind::StalledHolder,
        ],
        rates: vec![
            (FaultKind::NodeLostWithDisk, 20),
            (FaultKind::CrashRestart, 20),
            (FaultKind::StalledHolder, 10),
        ],
        steps: 2_500,
        ..Options::default()
    };
    let seen = match look(seed, SEEDS, ACTORS_EACH, &options) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    let held = seen.sustained;
    let checked = if !seen.fired(FaultKind::NodeLostWithDisk) {
        Err("no node was lost with its disk".to_owned())
    } else if seen.holders_lost == 0 {
        Err("no node was lost while it held an actor with answered writes".to_owned())
    } else if seen.orphans_restored == 0 {
        Err("no restore looked for the answered writes of a holder that was lost".to_owned())
    } else if held.blank_boots == 0 {
        Err("no node came back on a blank disk".to_owned())
    } else if seen.blank_restores == 0 {
        Err("no blank node restored an answered write".to_owned())
    } else if held.gone_for_good == 0 {
        Err("no lost node stayed gone".to_owned())
    } else if seen.restores_after_gone == 0 {
        Err("no restore looked for an answered write after a node left for good".to_owned())
    } else if !seen.landed(FaultKind::NodeLostWithDisk, Window::Recovery) {
        Err("no node was lost during a recovery".to_owned())
    } else {
        Ok(())
    };
    seen.ending(checked)
}
