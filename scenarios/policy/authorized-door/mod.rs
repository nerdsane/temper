//! One default-deny policy set per app (S-POLICY-01), on the real machine through the simulator.
use crate::Entry;

mod a_fire_no_statement_permits_changes_nothing;
mod a_new_version_replaces_the_policy_whole;
mod an_app_with_no_statements_moves_nothing;
mod another_apps_statements_decide_nothing;
mod no_statement_permits_no_move;
mod notes;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "no_statement_permits_no_move",
        run: no_statement_permits_no_move::run,
    },
    Entry {
        name: "an_app_with_no_statements_moves_nothing",
        run: an_app_with_no_statements_moves_nothing::run,
    },
    Entry {
        name: "a_fire_no_statement_permits_changes_nothing",
        run: a_fire_no_statement_permits_changes_nothing::run,
    },
    Entry {
        name: "a_new_version_replaces_the_policy_whole",
        run: a_new_version_replaces_the_policy_whole::run,
    },
    Entry {
        name: "another_apps_statements_decide_nothing",
        run: another_apps_statements_decide_nothing::run,
    },
];
