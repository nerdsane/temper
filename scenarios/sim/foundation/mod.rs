//! That the simulator keeps to its standard, each checked by running it.
use crate::Entry;

mod crash_between_every_pair_of_writes;
mod every_fault_kind_fires;
mod plant_faults_off_before_restart_is_caught;
mod plant_hashmap_decision_changes_the_trace;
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
        name: "crash_between_every_pair_of_writes",
        run: crash_between_every_pair_of_writes::run,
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
];

/// What a set of seeds says about the faults: each kind did harm, and did it during a recovery.
pub mod faults {
    use crate::sample::Sample;
    use crate::workload::{Writes, folded, run_seed};
    use std::collections::BTreeMap;
    use temper_sim::{FaultKind, Landings, Options, Plant, Request, Scenario, Schedule};

    /// Every kind AGENTS.md's "What DST means" and C-09 name. The list is the check's own, so a kind
    /// left out of what the simulator runs still has to land.
    pub const REQUIRED: [FaultKind; 17] = [
        FaultKind::CrashRestart,
        FaultKind::CrashInCommit,
        FaultKind::NodeLost,
        FaultKind::StalledHolder,
        FaultKind::Takeover,
        FaultKind::Partition,
        FaultKind::MessageLost,
        FaultKind::MessageDelayed,
        FaultKind::MessageDuplicated,
        FaultKind::MessageReordered,
        FaultKind::StoreReplyLost,
        FaultKind::UploadCorrupted,
        FaultKind::TornWrite,
        FaultKind::LostFsync,
        FaultKind::DiskError,
        FaultKind::DiskFull,
        FaultKind::ClockSkew,
    ];
    const SEEDS: u64 = 24;
    /// A seed with few faults can be quiet at its end by chance, but not many of them.
    const MOST_QUIET_AT_THE_END: u64 = 3;

    struct Load(Writes);
    impl Scenario for Load {
        fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
            self.0.next(rng)
        }
    }

    /// The trace of a set of seeds from this one, and whether its faults meet the standard.
    pub fn verdict(seed: u64, plant: Option<Plant>) -> (String, Result<(), String>) {
        let mut landed = BTreeMap::<FaultKind, Landings>::new();
        let mut hashes = vec![];
        let (mut killed_recovering, mut most_nodes, mut quiet_at_the_end) = (0, 0, 0);
        for s in seed..seed.saturating_add(SEEDS) {
            let options = Options {
                plant,
                ..Options::default()
            };
            let (sim, failure) = run_seed::<Sample>(s, options, &mut Load(Writes::new()));
            hashes.push(sim.trace_hash());
            if let Some(failure) = failure {
                return (folded(&hashes), Err(format!("seed {s}: {}", failure.message)));
            }
            for (kind, landings) in sim.landed() {
                let total = landed.entry(kind).or_default();
                total.times += landings.times;
                total.in_recovery += landings.in_recovery;
            }
            killed_recovering += sim.killed_in_own_recovery();
            most_nodes = most_nodes.max(sim.nodes_that_ran());
            quiet_at_the_end += u64::from(sim.harm_in_last_quarter() == 0);
        }
        let count = |of: fn(&Landings) -> u64| {
            REQUIRED
                .iter()
                .copied()
                .filter(|kind| landed.get(kind).map_or(0, of) == 0)
                .collect::<Vec<FaultKind>>()
        };
        let (never, never_recovering) = (count(|l| l.times), count(|l| l.in_recovery));
        let last = if !never.is_empty() {
            Err(format!("over {SEEDS} seeds these did no harm: {never:?}; {landed:?}"))
        } else if !never_recovering.is_empty() {
            Err(format!(
                "over {SEEDS} seeds these did no harm during a recovery: {never_recovering:?}; {landed:?}"
            ))
        } else if killed_recovering == 0 {
            Err(format!("over {SEEDS} seeds no node died during its own recovery"))
        } else if quiet_at_the_end > MOST_QUIET_AT_THE_END {
            Err(format!(
                "on {quiet_at_the_end} of {SEEDS} seeds no fault did harm in the last quarter of the run, so faults stop"
            ))
        } else if most_nodes < 2 {
            Err("handlers ran on one node only".to_owned())
        } else {
            Ok(())
        };
        (folded(&hashes), last)
    }
}

/// The small recovery bug two scenarios look for.
pub mod canary {
    use crate::workload::Writes;
    use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
    use temper_sim::{Event, FaultKind, Options, Request, Scenario, Schedule, World};

    pub const FOUND: &str = "canary found";
    const LAST_EPOCH: &[u8] = b"canary/epoch";

    /// It takes each holder's epoch to come right after the last one it saw, as if no holder could
    /// die before it has run anything. So this shows only if a node dies during a recovery, between
    /// its claim and its first durable run. It keeps nothing in memory: an error returned to it, or
    /// an instance dropped, moves no epoch.
    #[derive(Debug, Default)]
    pub struct Canary;
    impl ActorMachine for Canary {
        fn handle(&mut self, _: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
            let epoch = txn.epoch();
            let last = txn
                .get(LAST_EPOCH)?
                .and_then(|bytes| bytes.as_slice().try_into().ok())
                .map(u64::from_be_bytes);
            if last.is_some_and(|last| epoch > last + 1) {
                return Ok(FOUND.as_bytes().to_vec());
            }
            if last != Some(epoch) {
                txn.put(LAST_EPOCH, &epoch.to_be_bytes())?;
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
    impl Looking {
        pub fn new() -> Self {
            Self {
                writes: Writes::of(&["add"]),
                found: false,
            }
        }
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
