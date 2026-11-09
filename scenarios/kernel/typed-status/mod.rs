//! Typed app status (S-CLUSTER-07): what the platform reads of the cluster through the production API, on real nodes,
//! and how it waits on that with nothing polling.
use crate::Entry;

mod a_failure_stays_typed_in_its_actor_or_app;
mod a_status_says_what_each_app_stands_as;
mod a_status_stays_typed_under_faults;
mod a_wait_on_a_status_costs_nothing;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_status_says_what_each_app_stands_as",
        run: a_status_says_what_each_app_stands_as::run,
    },
    Entry {
        name: "a_failure_stays_typed_in_its_actor_or_app",
        run: a_failure_stays_typed_in_its_actor_or_app::run,
    },
    Entry {
        name: "a_wait_on_a_status_costs_nothing",
        run: a_wait_on_a_status_costs_nothing::run,
    },
    Entry {
        name: "a_status_stays_typed_under_faults",
        run: a_status_stays_typed_under_faults::run,
    },
];
