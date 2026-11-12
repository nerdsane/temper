//! The suite (decision 189, run/unit-notes/new-dst-design.md): seeded storms over production, through its seams, judged
//! after every step by invariants that read only what an observer could see and say which SPEC promises they hold.
use crate::{Ending, Entry};

pub mod apps;
mod audit;
pub mod caller;
pub mod front;
mod inv_door;
mod inv_durable;
mod inv_grants;
mod inv_holder;
mod inv_modules;
mod inv_no_gap;
mod inv_no_panic;
mod inv_policy;
mod inv_status_timers;
mod inv_tenant;
mod inv_timers_messages;
pub mod invariant;
mod mbt;
mod quiet;
mod schedules;
pub mod storm;
mod unread;

/// The storm's invariants, as `temper-scenarios --invariants` lists them: a registry, as `SCENARIOS` is, so naming it
/// shares no folder's code with every scenario (the ledger's `main_shares`).
pub const INVARIANTS: fn() -> Vec<Box<dyn invariant::Invariant>> = invariant::every;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_storm_holds_every_invariant",
        run: a_storm,
    },
    Entry {
        name: "the_log_models_traces_replay_on_the_cluster",
        run: mbt::run,
    },
    Entry {
        name: "a_takeover_with_an_upload_in_flight",
        run: schedules::a_takeover_with_an_upload_in_flight,
    },
    Entry {
        name: "a_stale_permit_after_a_commit_moves_the_log_on",
        run: schedules::a_stale_permit_after_a_commit_moves_the_log_on,
    },
    Entry {
        name: "two_writes_to_one_record_from_two_nodes_at_once",
        run: schedules::two_writes_to_one_record_from_two_nodes_at_once,
    },
    Entry {
        name: "a_wait_settled_before_its_timer",
        run: schedules::a_wait_settled_before_its_timer,
    },
];

/// One seed's storm, judged after every step, then its audit (audit.rs), and then its quiet phase (quiet.rs). The suite's
/// phases after the storm come here, in their order, so that storm.rs never names one.
fn a_storm(seed: u64) -> Ending {
    let mut run = match storm::Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    // The audit holds what the client heard to the bucket as the storm left it (audit.rs), before the quiet phase.
    let failure = run
        .storm()
        .and_then(|()| audit::after_the_storm(&run))
        .err()
        .or_else(|| quiet::settle(&mut run).err())
        .or_else(|| run.judge.at_the_end(run.snapshot()).err());
    // Nothing runs after the quiet phase but the invariants' last look, at a snapshot of plain data that holds no handle
    // to the run, and the run's end, made here (checks/dst-guards holds it so).
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(run.sim.trace_hash()),
    }
}
