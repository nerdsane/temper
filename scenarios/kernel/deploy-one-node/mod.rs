//! A deploy on one node (S-VERIFY-02, S-EVOLVE-03): an app's control actor and its one pointer, on the real
//! machine through the simulator.
use crate::Entry;

mod a_deploy_answers_after_moves_already_sent;
mod a_deploy_is_one_small_move;
mod a_deploy_survives_a_restart;
mod a_second_proposal_on_one_base_is_a_conflict;
mod converted_records_move_by_their_own_commits;
mod crashed_admission_ends_refused_and_unknown;
mod deploying;
mod moves_run_under_the_hash_their_position_named;
mod refused_admission_leaves_every_app_as_it_was;
mod the_old_hash_serves_through_admission_and_the_flip;

pub const SCENARIOS: &[Entry] = &[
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
];
