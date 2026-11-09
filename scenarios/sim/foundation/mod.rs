//! That the simulator keeps to its standard, each checked by running it.
use crate::Entry;

mod corrupted_upload_never_lands;
mod crash_between_every_pair_of_writes;
mod every_fault_kind_fires;
mod fault_list;
mod faults_stay_on_through_an_install_and_a_roll;
mod fence_holds_under_the_fault_list;
mod full_disk_stays_full_through_a_restart;
mod holder_serves_again_once_its_disk_has_room;
mod machine_faults_outlast_a_restart;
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
        name: "holder_serves_again_once_its_disk_has_room",
        run: holder_serves_again_once_its_disk_has_room::run,
    },
    Entry {
        name: "machine_faults_outlast_a_restart",
        run: machine_faults_outlast_a_restart::run,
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

/// What a set of seeds says about the faults: each kind did harm, and did it to a node in its own
/// recovery.
pub mod faults {
    use crate::sample::Sample;
    use crate::workload::{Writes, folded, run_seed};
    use std::collections::BTreeMap;
    use temper_sim::{FaultKind, Landings, Options, Plant, Request, Scenario, Schedule};

    /// Every kind AGENTS.md's "What DST means" and C-09 name but one. Damage to a node's disk is left
    /// out, because the pinned runtime does not keep its facts under it, so it runs only in
    /// `corrupted_disk_keeps_answered_writes` until someone rules on that. The list is the check's own,
    /// so a kind left out of what the simulator runs still has to land.
    pub const REQUIRED: [FaultKind; 18] = [
        FaultKind::CrashRestart,
        FaultKind::CrashInCommit,
        FaultKind::CrashBetweenWrites,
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
    /// A set of seeds is at least this many, and goes on to the most for as long as it has not met the
    /// standard, so a set that passes usually takes the least and a rare fault has room to land.
    const LEAST_SEEDS: u64 = 16;
    const MOST_SEEDS: u64 = 48;
    /// A seed with few faults can be quiet at its end by chance, but not many of them: one in this many.
    const QUIET_SEEDS_IN: u64 = 8;

    struct Load(Writes);
    impl Scenario for Load {
        fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
            self.0.next(rng)
        }
    }

    /// What a set of seeds has shown so far.
    #[derive(Default)]
    struct Shown {
        seeds: u64,
        landed: BTreeMap<FaultKind, Landings>,
        killed_in_own_recovery: usize,
        most_nodes: usize,
        quiet_at_the_end: u64,
    }
    impl Shown {
        fn kinds_without(&self, of: fn(&Landings) -> u64) -> Vec<FaultKind> {
            let without = REQUIRED.iter().copied();
            without
                .filter(|kind| self.landed.get(kind).map_or(0, of) == 0)
                .collect()
        }
        /// Whether these seeds' faults meet the standard.
        fn verdict(&self) -> Result<(), String> {
            let (seeds, landed) = (self.seeds, &self.landed);
            let (never, never_recovering) = (self.kinds_without(|l| l.times), self.kinds_without(|l| l.in_recovery));
            if !never.is_empty() {
                Err(format!("over {seeds} seeds these did no harm: {never:?}; {landed:?}"))
            } else if !never_recovering.is_empty() {
                Err(format!(
                    "over {seeds} seeds these did no harm to a node in its own recovery: {never_recovering:?}; {landed:?}"
                ))
            } else if self.killed_in_own_recovery == 0 {
                Err(format!("over {seeds} seeds no node died during its own recovery"))
            } else if self.quiet_at_the_end > seeds / QUIET_SEEDS_IN {
                Err(format!(
                    "on {} of {seeds} seeds no fault did harm in the last quarter of the run, so faults stop",
                    self.quiet_at_the_end
                ))
            } else if self.most_nodes < 2 {
                Err("handlers ran on one node only".to_owned())
            } else {
                Ok(())
            }
        }
    }

    /// The trace of a set of seeds from this one, and whether its faults meet the standard.
    pub fn verdict(seed: u64, plant: Option<Plant>) -> (String, Result<(), String>) {
        let mut shown = Shown::default();
        let mut hashes = vec![];
        for s in seed..seed.saturating_add(MOST_SEEDS) {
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
                let total = shown.landed.entry(kind).or_default();
                total.times += landings.times;
                total.in_recovery += landings.in_recovery;
            }
            shown.seeds += 1;
            shown.killed_in_own_recovery += sim.killed_in_own_recovery();
            shown.most_nodes = shown.most_nodes.max(sim.nodes_that_ran());
            shown.quiet_at_the_end += u64::from(sim.harm_in_last_quarter() == 0);
            if shown.seeds >= LEAST_SEEDS && shown.verdict().is_ok() {
                break;
            }
        }
        (folded(&hashes), shown.verdict())
    }
}

/// The small recovery bug two scenarios look for.
pub mod canary {
    use crate::workload::Writes;
    use std::collections::BTreeSet;
    use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
    use temper_sim::{Event, FaultKind, Options, Request, Scenario, Schedule, World};

    const LAST_EPOCH: &[u8] = b"canary/epoch";
    const SKIPPED: &str = "skipped";

    /// It tells which epochs it never ran under, keeping nothing in memory, so an error returned to it
    /// or an instance dropped moves no epoch. `Looking` holds the rest of the bug: it takes each epoch
    /// skipped to be a holder that finished its restore. So the bug shows only when a node dies during
    /// its own restore, after it has begun and before its database is ready. A death after the restore
    /// skips an epoch too, and so does one before the node has heard its claim went through, and those
    /// show nothing.
    #[derive(Debug, Default)]
    pub struct Canary;
    impl ActorMachine for Canary {
        fn handle(&mut self, _: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
            let epoch = txn.epoch();
            let last = txn
                .get(LAST_EPOCH)?
                .and_then(|bytes| bytes.as_slice().try_into().ok())
                .map(u64::from_be_bytes);
            if last != Some(epoch) {
                txn.put(LAST_EPOCH, &epoch.to_be_bytes())?;
            }
            Ok(match last {
                Some(last) if epoch > last + 1 => format!("{SKIPPED} {} {epoch}", last + 1).into_bytes(),
                _ => b"ok".to_vec(),
            })
        }
        fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
            Ok(())
        }
    }

    /// Requests, and listening for the bug.
    #[derive(Debug)]
    pub struct Looking {
        pub writes: Writes,
        /// The holders that began a restore and those that finished it.
        began: BTreeSet<(String, u64)>,
        restored: BTreeSet<(String, u64)>,
        pub found: bool,
    }
    impl Looking {
        pub fn new() -> Self {
            Self {
                writes: Writes::of(&["add"]),
                began: BTreeSet::new(),
                restored: BTreeSet::new(),
                found: false,
            }
        }
    }
    impl Scenario for Looking {
        fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
            self.writes.next(rng)
        }
        fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
            match event {
                Event::RestoreBegan { actor, epoch, .. } => {
                    self.began.insert((actor.clone(), *epoch));
                }
                Event::Restored { actor, epoch, .. } => {
                    self.restored.insert((actor.clone(), *epoch));
                }
                Event::Answered { actor, reply, .. } => {
                    let text = String::from_utf8_lossy(reply);
                    let mut words = text.split_ascii_whitespace();
                    if words.next() == Some(SKIPPED) {
                        let mut number = || words.next().and_then(|word| word.parse::<u64>().ok()).unwrap_or(0);
                        let (first, next) = (number(), number());
                        let died_restoring = |epoch: u64| {
                            let holder = (actor.clone(), epoch);
                            self.began.contains(&holder) && !self.restored.contains(&holder)
                        };
                        self.found |= (first..next).any(died_restoring);
                    }
                }
                _ => {}
            }
            Ok(())
        }
        fn done(&self, _: &World<'_>) -> bool {
            self.found
        }
    }

    /// Only deaths, at a rate that lets actors load and run between them.
    pub fn options() -> Options {
        Options {
            faults: vec![
                FaultKind::CrashRestart,
                FaultKind::CrashInCommit,
                FaultKind::CrashBetweenWrites,
            ],
            steps: 2_500,
            ..Options::default()
        }
    }
    /// How many seeds a look at the bug takes.
    pub const SEEDS: u64 = 12;
}
