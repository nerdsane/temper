//! covers = ["C-09"]
//! route = "dst"
//!
//! A disk fills, stays full through the restart of its node, and gets its room back. The refusal is
//! the disk's: SQLite meets it at its own I/O boundary, as it would meet ENOSPC, and a caller hears it
//! in SQLite's words. No answered write goes missing and no commit lands by halves.
use super::fault_list::{Look, look};
use crate::Ending;
use temper_sim::{FaultKind, Options};

const SEEDS: u64 = 8;
pub const ACTORS_EACH: usize = 8;

pub fn options() -> Options {
    Options {
        faults: vec![FaultKind::DiskFull, FaultKind::CrashRestart],
        nodes: vec![1, 2],
        rates: vec![(FaultKind::DiskFull, 40), (FaultKind::CrashRestart, 10)],
        steps: 2_500,
        ..Options::default()
    }
}

pub fn check(seen: &Look) -> Result<(), String> {
    let held = seen.sustained;
    if held.refused_writes == 0 {
        Err("no write ever met a full disk".to_owned())
    } else if held.boots_on_full_disk == 0 {
        Err("no node restarted on a disk that was still full".to_owned())
    } else if held.refused_after_boot == 0 {
        Err("no process that booted on a full disk had a write refused".to_owned())
    } else if seen.disk_full_heard == 0 {
        Err("no caller heard the disk was full in SQLite's own words".to_owned())
    } else if seen.restores_checked == 0 {
        Err("no restore looked for an answered write".to_owned())
    } else if held.disks_freed == 0 || held.finished_after_free == 0 {
        Err(format!(
            "{} disks got room back and {} runs ended on them after",
            held.disks_freed, held.finished_after_free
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
