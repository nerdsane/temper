//! That the simulator keeps to its standard, each checked by running it.
use crate::Entry;

mod corrupted_upload_never_lands;
mod every_fault_kind_fires;
mod fault_list;
mod faults_stay_on_through_an_install_and_a_roll;
mod fence_holds_under_the_fault_list;
mod full_disk_stays_full_through_a_restart;
mod node_lost_with_its_disk_restores_from_the_bucket;
mod partition_holds_through_a_restart;
mod plant_faults_off_before_restart_is_caught;
mod plant_hashmap_decision_changes_the_trace;
mod plant_sustained_faults_off_before_restart_is_caught;
mod recovery_bug_is_found_while_faults_stay_on;
mod rule_broken_for_a_moment_is_caught;
mod sample_bug_is_caught_and_replays;
mod seed_replays_to_an_identical_trace;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "seed_replays_to_an_identical_trace",
        run: seed_replays_to_an_identical_trace::run,
    },
    Entry {
        name: "sample_bug_is_caught_and_replays",
        run: sample_bug_is_caught_and_replays::run,
    },
    Entry {
        name: "every_fault_kind_fires",
        run: every_fault_kind_fires::run,
    },
    Entry {
        name: "rule_broken_for_a_moment_is_caught",
        run: rule_broken_for_a_moment_is_caught::run,
    },
    Entry {
        name: "recovery_bug_is_found_while_faults_stay_on",
        run: recovery_bug_is_found_while_faults_stay_on::run,
    },
    Entry {
        name: "plant_faults_off_before_restart_is_caught",
        run: plant_faults_off_before_restart_is_caught::run,
    },
    Entry {
        name: "plant_hashmap_decision_changes_the_trace",
        run: plant_hashmap_decision_changes_the_trace::run,
    },
    Entry {
        name: "partition_holds_through_a_restart",
        run: partition_holds_through_a_restart::run,
    },
    Entry {
        name: "full_disk_stays_full_through_a_restart",
        run: full_disk_stays_full_through_a_restart::run,
    },
    Entry {
        name: "corrupted_upload_never_lands",
        run: corrupted_upload_never_lands::run,
    },
    Entry {
        name: "node_lost_with_its_disk_restores_from_the_bucket",
        run: node_lost_with_its_disk_restores_from_the_bucket::run,
    },
    Entry {
        name: "faults_stay_on_through_an_install_and_a_roll",
        run: faults_stay_on_through_an_install_and_a_roll::run,
    },
    Entry {
        name: "plant_sustained_faults_off_before_restart_is_caught",
        run: plant_sustained_faults_off_before_restart_is_caught::run,
    },
    Entry {
        name: "fence_holds_under_the_fault_list",
        run: fence_holds_under_the_fault_list::run,
    },
];

/// The small recovery bug two scenarios look for.
pub mod canary {
    use crate::workload::Writes;
    use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
    use temper_sim::{Event, FaultKind, Options, Request, Scenario, Schedule, World};

    pub const FOUND: &str = "canary found";
    const STARTED: &[u8] = b"canary/started";
    const RECOVERING: &[u8] = b"canary/recovering";

    /// Its first run after a recovery marks the recovery, and its second clears the mark. A second
    /// death between the two leaves the mark for the next instance, which should never trust it,
    /// and does. So this shows only if a fault lands in a recovery.
    #[derive(Debug, Default)]
    pub struct Canary {
        runs: u32,
    }
    impl ActorMachine for Canary {
        fn handle(&mut self, _: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
            self.runs += 1;
            let recovering = txn.get(RECOVERING)?.is_some();
            match self.runs {
                1 if recovering => return Ok(FOUND.as_bytes().to_vec()),
                1 if txn.get(STARTED)?.is_some() => txn.put(RECOVERING, b"1")?,
                1 => txn.put(STARTED, b"1")?,
                _ => txn.delete(RECOVERING)?,
            }
            Ok(b"ok".to_vec())
        }
        fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
            Ok(())
        }
    }

    /// Requests, and listening for the bug.
    #[derive(Debug)]
    pub struct Looking {
        pub writes: Writes,
        pub found: bool,
    }
    impl Scenario for Looking {
        fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
            self.writes.next(rng)
        }
        fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
            if let Event::Answered { reply, .. } = event {
                self.found |= reply.as_slice() == FOUND.as_bytes();
            }
            Ok(())
        }
        fn done(&self, _: &World<'_>) -> bool {
            self.found
        }
    }

    /// Only process deaths, at a rate that lets actors load and run between them.
    pub fn options() -> Options {
        Options {
            faults: vec![FaultKind::CrashRestart, FaultKind::CrashInCommit],
            steps: 2_500,
            ..Options::default()
        }
    }
    /// How many seeds a look at the bug takes.
    pub const SEEDS: u64 = 12;
}
