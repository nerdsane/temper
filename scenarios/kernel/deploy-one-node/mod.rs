//! An app's control actor (S-VERIFY-02, S-EVOLVE-03), its one pointer and a deploy on one node, on the real machine
//! through the simulator.
use crate::Entry;

mod a_deploy_answers_after_moves_already_sent;
mod a_deploy_is_one_small_move;
mod a_deploy_on_an_old_base_is_a_conflict;
mod a_deploy_survives_a_restart;
mod a_handler_between_a_turn_and_its_row_is_in_the_drain;
mod a_key_on_the_control_actor_answers_only_its_move;
mod a_move_names_a_record_of_its_actor;
mod a_node_serves_a_bundle_it_was_not_started_with;
mod a_node_with_no_bundle_serves_only_the_control_actor;
mod a_proposal_holds_only_bundle_hashes;
mod a_refused_admission_moves_no_pointer;
mod a_role_given_holds_under_a_deployed_bundle;
mod a_second_proposal_on_one_base_is_a_conflict;
mod a_start_with_no_end_ends_unknown;
mod an_admission_ends_once_by_its_verdict;
mod converted_records_move_by_their_own_commits;
mod crashed_admission_ends_refused_and_unknown;
mod deploying;
mod moves_run_under_the_hash_their_position_named;
mod one_apps_move_cant_reach_anothers_pointer;
mod refused_admission_leaves_every_app_as_it_was;
mod the_old_hash_serves_through_admission_and_the_flip;
mod the_pointer_moves_from_its_head_under_faults;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_role_given_holds_under_a_deployed_bundle",
        run: a_role_given_holds_under_a_deployed_bundle::run,
    },
    Entry {
        name: "a_proposal_holds_only_bundle_hashes",
        run: a_proposal_holds_only_bundle_hashes::run,
    },
    Entry {
        name: "a_move_names_a_record_of_its_actor",
        run: a_move_names_a_record_of_its_actor::run,
    },
    Entry {
        name: "an_admission_ends_once_by_its_verdict",
        run: an_admission_ends_once_by_its_verdict::run,
    },
    Entry {
        name: "a_key_on_the_control_actor_answers_only_its_move",
        run: a_key_on_the_control_actor_answers_only_its_move::run,
    },
    Entry {
        name: "a_node_with_no_bundle_serves_only_the_control_actor",
        run: a_node_with_no_bundle_serves_only_the_control_actor::run,
    },
    Entry {
        name: "a_refused_admission_moves_no_pointer",
        run: a_refused_admission_moves_no_pointer::run,
    },
    Entry {
        name: "a_deploy_on_an_old_base_is_a_conflict",
        run: a_deploy_on_an_old_base_is_a_conflict::run,
    },
    Entry {
        name: "a_start_with_no_end_ends_unknown",
        run: a_start_with_no_end_ends_unknown::run,
    },
    Entry {
        name: "the_pointer_moves_from_its_head_under_faults",
        run: the_pointer_moves_from_its_head_under_faults::run,
    },
    Entry {
        name: "moves_run_under_the_hash_their_position_named",
        run: moves_run_under_the_hash_their_position_named::run,
    },
    Entry {
        name: "refused_admission_leaves_every_app_as_it_was",
        run: refused_admission_leaves_every_app_as_it_was::run,
    },
    Entry {
        name: "crashed_admission_ends_refused_and_unknown",
        run: crashed_admission_ends_refused_and_unknown::run,
    },
    Entry {
        name: "the_old_hash_serves_through_admission_and_the_flip",
        run: the_old_hash_serves_through_admission_and_the_flip::run,
    },
    Entry {
        name: "a_deploy_survives_a_restart",
        run: a_deploy_survives_a_restart::run,
    },
    Entry {
        name: "a_deploy_is_one_small_move",
        run: a_deploy_is_one_small_move::run,
    },
    Entry {
        name: "a_second_proposal_on_one_base_is_a_conflict",
        run: a_second_proposal_on_one_base_is_a_conflict::run,
    },
    Entry {
        name: "a_deploy_answers_after_moves_already_sent",
        run: a_deploy_answers_after_moves_already_sent::run,
    },
    Entry {
        name: "converted_records_move_by_their_own_commits",
        run: converted_records_move_by_their_own_commits::run,
    },
    Entry {
        name: "a_node_serves_a_bundle_it_was_not_started_with",
        run: a_node_serves_a_bundle_it_was_not_started_with::run,
    },
    Entry {
        name: "a_handler_between_a_turn_and_its_row_is_in_the_drain",
        run: a_handler_between_a_turn_and_its_row_is_in_the_drain::run,
    },
    Entry {
        name: "one_apps_move_cant_reach_anothers_pointer",
        run: one_apps_move_cant_reach_anothers_pointer::run,
    },
];
