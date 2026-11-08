//! covers = ["C-09"]
//! route = "dst"
//!
//! The plant: a partition heals and a full disk gets its room back as soon as a node is down, and neither
//! starts while one is, so a restart never meets them. The checks of the partition and full disk scenarios
//! must notice.
use super::fault_list::{Look, look};
use super::{full_disk_stays_full_through_a_restart as full_disk, partition_holds_through_a_restart as partition};
use crate::Ending;
use temper_sim::{FaultKind, Options};

const SEEDS: u64 = 6;

fn planted(options: Options) -> Options {
    Options {
        plant_sustained_faults_off_while_a_node_is_down: true,
        ..options
    }
}

fn caught(seen: &Look, kind: FaultKind, checked: Result<(), String>) -> Result<(), String> {
    if !seen.fired(kind) || !seen.fired(FaultKind::CrashRestart) {
        Err(format!("the plant never ran: {kind:?} fired {:?}", seen.fired))
    } else if seen.sustained.boots_inside_partition + seen.sustained.boots_on_full_disk > 0 {
        Err("a restart met the fault with the plant in place".to_owned())
    } else if checked.is_ok() {
        Err(format!("the plant went unnoticed for {kind:?}"))
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    let seen = match look(seed, SEEDS, partition::ACTORS_EACH, &planted(partition::options())) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    if let Err(message) = caught(&seen, FaultKind::Partition, partition::check(&seen)) {
        return seen.ending(Err(message));
    }
    let seen = match look(seed, SEEDS, full_disk::ACTORS_EACH, &planted(full_disk::options())) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    let checked = caught(&seen, FaultKind::DiskFull, full_disk::check(&seen));
    seen.ending(checked)
}
