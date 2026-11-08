//! covers = ["C-09"]
//! route = "dst"
//!
//! A partition holds past a lease and through the restart of a node it cuts off, and then heals.
//! Nothing is handed to the code under test: what crosses the cut just stops arriving, so all it
//! hears is what its own timers make of the silence.
//!
//! Each run's watch fails it at the transition where anything crosses a cut, a sender hears of a death
//! across one before keepalive has run out, or a cut ends before its time. This looks at what those
//! rules met: every kind of cut, each keeping apart what it should, what the real code did behind it,
//! and processes that booted behind one and stayed held to it for a lease.
use super::fault_list::{Look, WHAT_SILENCE_REACHES, look};
use crate::Ending;
use temper_sim::{CutSeen, CutShape, FaultKind, Options};

const SEEDS: u64 = 12;
const KEEPALIVE_SEEDS: u64 = 6;
pub const ACTORS_EACH: usize = 4;

pub fn options() -> Options {
    Options {
        faults: vec![FaultKind::Partition, FaultKind::CrashRestart, FaultKind::StalledHolder],
        rates: vec![
            (FaultKind::Partition, 40),
            (FaultKind::CrashRestart, 30),
            (FaultKind::StalledHolder, 6),
        ],
        steps: 2_500,
        scan_every: 20,
        ..Options::default()
    }
}

/// Keepalive takes longer than most processes last under `options`, so a few runs have nothing else on
/// and every node keeps the bucket, to let a sender live to hear it run out.
fn outlasting_keepalive() -> Options {
    Options {
        faults: vec![FaultKind::Partition],
        rates: vec![(FaultKind::Partition, 40)],
        cut_shapes: vec![CutShape::Peers],
        steps: 3_000,
        ..Options::default()
    }
}

/// Every kind of cut outlasted a lease and kept apart what that kind keeps apart.
fn each_shape(seen: &Look) -> Result<(), String> {
    for shape in CutShape::ALL {
        let of_shape = |cut: &&CutSeen| cut.shape == shape && cut.outlasted_a_lease();
        let cuts: Vec<&CutSeen> = seen.cuts.iter().filter(of_shape).collect();
        if cuts.is_empty() {
            return Err(format!("no {shape:?} partition outlasted a lease"));
        }
        let total = |held: fn(&CutSeen) -> u64| cuts.iter().map(|cut| held(cut)).sum::<u64>();
        if shape.cuts_bucket() && total(|cut| cut.held.requests) == 0 {
            return Err(format!("no {shape:?} partition held a request back from the bucket"));
        }
        if shape == CutShape::Peers && total(|cut| cut.held.frames + cut.held.opens) == 0 {
            return Err(format!(
                "no {shape:?} partition held back a frame or a connection opening"
            ));
        }
    }
    Ok(())
}

/// A partition that ended soon after a boot would meet the restart and no recovery.
fn held_past_a_boot(seen: &Look) -> bool {
    let long = |cut: &CutSeen| cut.boots.iter().any(|boot| boot.held_for_ms() >= cut.lease_ms);
    seen.cuts.iter().any(long)
}

pub fn check(seen: &Look) -> Result<(), String> {
    let held = seen.sustained;
    each_shape(seen)?;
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
    } else if !held_past_a_boot(seen) {
        Err("no process that booted inside a partition stayed held to it for a lease".to_owned())
    } else if seen.not_answered == 0 {
        Err("no caller ever heard of a partition".to_owned())
    } else if seen.cuts.iter().all(|cut| cut.callers_told == 0) {
        Err("no caller on a node a partition cut off heard from its own node that its send ended".to_owned())
    } else if let Some((path, _)) = WHAT_SILENCE_REACHES.iter().find(|(path, shape)| {
        let behind = |cut: &CutSeen| shape(cut.shape) && cut.heard.contains(path);
        !seen.cuts.iter().any(behind)
    }) {
        Err(format!("the real code never reached \"{path}\" behind a partition"))
    } else if seen.cuts.iter().all(|cut| cut.held.frames == 0) {
        Err("no partition held back a frame on its way".to_owned())
    } else if seen.cuts.iter().all(|cut| cut.held.opens == 0) {
        Err("no partition held a connection opening".to_owned())
    } else if seen.cuts.iter().all(|cut| cut.held.answers == 0) {
        Err("no partition held back an answer on its way".to_owned())
    } else if seen.cuts.iter().all(|cut| cut.held.wakes == 0) {
        Err("no wake on its way met a partition".to_owned())
    } else if seen.relays_landed == 0 {
        Err("no relay's message reached its target".to_owned())
    } else if seen.timers_fired == 0 {
        Err("no timer ran".to_owned())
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
    let mut seen = match look(seed, SEEDS, ACTORS_EACH, &options()) {
        Ok(seen) => seen,
        Err(ending) => return ending,
    };
    match look(seed, KEEPALIVE_SEEDS, ACTORS_EACH, &outlasting_keepalive()) {
        Ok(quiet) => {
            seen.hashes.extend(quiet.hashes);
            seen.cuts.extend(quiet.cuts);
            seen.plain_errors += quiet.plain_errors;
        }
        Err(ending) => return ending,
    }
    seen.ending(check(&seen))
}
