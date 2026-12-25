//! The suite (decision 189, run/unit-notes/new-dst-design.md): seeded storms over production, through its seams, judged
//! after every step by invariants that read only what an observer could see and say which SPEC promises they hold.
use crate::{Ending, Entry};
use temper_sim::Failure;

pub mod apps;
mod audit;
pub mod caller;
mod callers_across;
mod failed_starts;
pub mod front;
mod grants_cut_off;
mod grants_wait;
mod inv_acts_in;
mod inv_answered_in_life;
mod inv_authz;
mod inv_commit;
mod inv_deploy;
mod inv_due_armings;
mod inv_durable;
mod inv_grants;
mod inv_grants_told;
mod inv_heard_replies;
mod inv_holder;
mod inv_keys;
mod inv_log_position;
mod inv_modules;
mod inv_no_gap;
mod inv_no_panic;
mod inv_nonces;
mod inv_outside;
mod inv_pointer;
mod inv_policy;
mod inv_reads;
mod inv_status_timers;
mod inv_tenant;
mod inv_timers_messages;
mod inv_vault;
mod inv_who;
pub mod invariant;
pub(crate) mod mbt;
pub(crate) mod quiet;
mod schedules;
pub mod storm;
mod unread;
mod verdict_end;

/// The storm's invariants, as `temper-scenarios --invariants` lists them: a registry, as `SCENARIOS` is, so naming it
/// shares no folder's code with every scenario (the ledger's `main_shares`).
pub const INVARIANTS: fn() -> Vec<Box<dyn invariant::Invariant>> = invariant::every;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_storm_holds_every_invariant",
        run: |seed| a_storm(seed, &storm::EVERY_INVARIANT),
    },
    Entry {
        name: "commits_and_logs_hold_through_a_storm",
        run: |seed| a_storm(seed, &storm::COMMITS_AND_LOGS),
    },
    Entry {
        name: "follow_ons_hold_through_a_storm",
        run: |seed| a_storm(seed, &storm::FOLLOW_ONS),
    },
    Entry {
        name: "outside_work_holds_through_a_storm",
        run: |seed| a_storm(seed, &storm::OUTSIDE_WORK),
    },
    Entry {
        name: "tenants_and_sign_in_hold_through_a_storm",
        run: |seed| a_storm(seed, &storm::TENANTS_AND_SIGN_IN),
    },
    Entry {
        name: "installs_hold_through_a_storm",
        run: |seed| a_storm(seed, &storm::INSTALLS),
    },
    Entry {
        name: "a_refused_admission_names_its_refusal",
        run: a_refused_admission_names_its_refusal,
    },
    Entry {
        name: "the_log_models_traces_replay_on_the_cluster",
        run: mbt::run,
    },
    Entry {
        name: "a_failed_start_costs_nothing_per_ask",
        run: a_failed_start_costs_nothing_per_ask,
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
        name: "a_start_waits_for_its_apps_grants",
        run: a_start_waits_for_its_apps_grants,
    },
    Entry {
        name: "a_wait_settled_before_its_timer",
        run: schedules::a_wait_settled_before_its_timer,
    },
    Entry {
        name: "a_grant_revoked_while_its_holder_is_cut_off",
        run: grants_cut_off::a_grant_revoked_while_its_holder_is_cut_off,
    },
    Entry {
        name: "a_grant_revoked_while_its_holders_wall_clock_steps_back",
        run: grants_cut_off::a_grant_revoked_while_its_holders_wall_clock_steps_back,
    },
    Entry {
        name: "a_fire_on_the_rows_a_new_holder_inherited",
        run: schedules::a_fire_on_the_rows_a_new_holder_inherited,
    },
    Entry {
        name: "a_commit_after_its_new_holders_clock_steps_back",
        run: schedules::a_commit_after_its_new_holders_clock_steps_back,
    },
    Entry {
        name: "a_life_begun_where_its_last_life_began",
        run: schedules::a_life_begun_where_its_last_life_began,
    },
];

/// One seed of a storm (decision 208: each storm is data, `storm::Storm`, run the same way): judged after every step,
/// then its audit (audit.rs), and then its quiet phase (quiet.rs). The suite's phases after the storm come here, in
/// their order, so that storm.rs never names one, and every storm takes the same ones. Every storm's quiet phase asks
/// again every storm move whose caller was told nothing (`Storm::asks_again_in_the_quiet`), and the audit's floor is
/// held after it.
fn a_storm(seed: u64, shape: &'static storm::Storm) -> Ending {
    match storm::Run::start_for_the_storm(seed, shape) {
        // The audit holds what the client heard to the bucket as the storm left it (audit.rs), before the quiet phase.
        Ok(run) => then_quiet(run, |run| run.storm().and_then(|()| audit::after_the_storm(run))),
        Err(ending) => ending,
    }
}

/// The grants-wait schedule's tries under the seed's faults (grants_wait.rs), and then its quiet phase, inside which
/// the cut its last try placed ends.
fn a_start_waits_for_its_apps_grants(seed: u64) -> Ending {
    match grants_wait::run_of(seed) {
        Ok(run) => then_quiet(run, grants_wait::tries),
        Err(ending) => ending,
    }
}

/// The refused admission's proposal under the seed's faults (verdict_end.rs), and then its quiet phase.
fn a_refused_admission_names_its_refusal(seed: u64) -> Ending {
    match verdict_end::run_of(seed) {
        Ok(run) => then_quiet(run, verdict_end::refused),
        Err(ending) => ending,
    }
}

/// The proposals to the control actor of an app no node can read, under the seed's faults (failed_starts.rs), and then
/// its quiet phase.
fn a_failed_start_costs_nothing_per_ask(seed: u64) -> Ending {
    match failed_starts::run_of(seed) {
        Ok(run) => then_quiet(run, failed_starts::asked_and_never_claimed),
        Err(ending) => ending,
    }
}

/// A run's own steps under its faults, then the suite's one quiet phase (quiet.rs), then the invariants' last look: the
/// one way every entry here comes to the quiet phase.
fn then_quiet(mut run: storm::Run, under_faults: impl FnOnce(&mut storm::Run) -> Result<(), Failure>) -> Ending {
    let failure = under_faults(&mut run)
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
