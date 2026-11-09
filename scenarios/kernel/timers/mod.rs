//! Due timers fire even when nothing else happens (S-WORK-03), on the real machine through the simulator.
use crate::Entry;

mod a_409_on_a_timers_entry_loses_no_timer;
mod a_delivery_fires_only_a_live_due_arming;
mod a_give_up_is_one_commit_of_its_arming;
mod actor_that_cannot_run_delays_only_its_own_timers;
mod an_early_delivery_keeps_the_timers_retries;
mod armings_end_under_every_fault;
mod log_with_a_live_arming_has_its_timer;
mod lost_nodes_timers_fire_with_nothing_asking;
mod real_log;
mod tickets;
mod timer_fires_on_an_unloaded_actor;
mod timer_out_of_retries_ends_in_a_journaled_give_up;
mod timers_fire_after_every_node_restarts;
mod timers_fire_once_under_heavy_load;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_409_on_a_timers_entry_loses_no_timer",
        run: a_409_on_a_timers_entry_loses_no_timer::run,
    },
    Entry {
        name: "an_early_delivery_keeps_the_timers_retries",
        run: an_early_delivery_keeps_the_timers_retries::run,
    },
    Entry {
        name: "a_give_up_is_one_commit_of_its_arming",
        run: a_give_up_is_one_commit_of_its_arming::run,
    },
    Entry {
        name: "timers_fire_once_under_heavy_load",
        run: timers_fire_once_under_heavy_load::run,
    },
    Entry {
        name: "a_delivery_fires_only_a_live_due_arming",
        run: a_delivery_fires_only_a_live_due_arming::run,
    },
    Entry {
        name: "timer_fires_on_an_unloaded_actor",
        run: timer_fires_on_an_unloaded_actor::run,
    },
    Entry {
        name: "timers_fire_after_every_node_restarts",
        run: timers_fire_after_every_node_restarts::run,
    },
    Entry {
        name: "lost_nodes_timers_fire_with_nothing_asking",
        run: lost_nodes_timers_fire_with_nothing_asking::run,
    },
    Entry {
        name: "armings_end_under_every_fault",
        run: armings_end_under_every_fault::run,
    },
    Entry {
        name: "log_with_a_live_arming_has_its_timer",
        run: log_with_a_live_arming_has_its_timer::run,
    },
    Entry {
        name: "timer_out_of_retries_ends_in_a_journaled_give_up",
        run: timer_out_of_retries_ends_in_a_journaled_give_up::run,
    },
    Entry {
        name: "actor_that_cannot_run_delays_only_its_own_timers",
        run: actor_that_cannot_run_delays_only_its_own_timers::run,
    },
];
