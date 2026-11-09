//! One default-deny policy set per app (S-POLICY-01), on the real machine through the simulator.
use crate::Entry;

mod a_commit_writes_what_the_door_let_through_there;
mod a_door_is_over_the_bundle_its_actor_loads;
mod a_door_that_answers_for_another_write_moves_nothing;
mod a_fire_no_statement_permits_changes_nothing;
mod a_guard_at_a_nodes_door_says_nothing_to_a_stranger;
mod a_machine_no_one_handed_a_door_reads_nothing;
mod a_new_version_replaces_the_policy_whole;
mod a_repeated_statement_still_weighs;
mod an_app_with_no_statements_moves_nothing;
mod an_ask_at_a_nodes_door_is_its_statements_to_answer;
mod another_apps_statements_decide_nothing;
mod no_statement_permits_no_move;
mod notes;
mod the_same_words_in_two_apps_are_two_statements;
mod witnessed;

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
    Entry {
        name: "an_ask_at_a_nodes_door_is_its_statements_to_answer",
        run: an_ask_at_a_nodes_door_is_its_statements_to_answer::run,
    },
    Entry {
        name: "a_commit_writes_what_the_door_let_through_there",
        run: a_commit_writes_what_the_door_let_through_there::run,
    },
    Entry {
        name: "a_door_that_answers_for_another_write_moves_nothing",
        run: a_door_that_answers_for_another_write_moves_nothing::run,
    },
    Entry {
        name: "the_same_words_in_two_apps_are_two_statements",
        run: the_same_words_in_two_apps_are_two_statements::run,
    },
    Entry {
        name: "a_machine_no_one_handed_a_door_reads_nothing",
        run: a_machine_no_one_handed_a_door_reads_nothing::run,
    },
    Entry {
        name: "a_door_is_over_the_bundle_its_actor_loads",
        run: a_door_is_over_the_bundle_its_actor_loads::run,
    },
    Entry {
        name: "a_repeated_statement_still_weighs",
        run: a_repeated_statement_still_weighs::run,
    },
    Entry {
        name: "a_guard_at_a_nodes_door_says_nothing_to_a_stranger",
        run: a_guard_at_a_nodes_door_says_nothing_to_a_stranger::run,
    },
];
