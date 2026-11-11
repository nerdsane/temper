//! Records are created only by their initial action, and a registry actor keeps each unique value to one record
//! (S-COMMIT-04), on the real machine through the simulator.
use crate::Entry;

mod a_claim_is_released_only_once_its_move_cannot_commit;
mod a_first_create_through_the_door_claims_its_value_once;
mod a_grant_for_one_value_is_not_taken_for_another;
mod a_move_whose_position_moved_runs_again;
mod a_value_given_up_goes_by_its_follow_on_under_every_fault;
mod a_value_given_up_goes_by_the_kernels_own_follow_on;
mod a_value_given_up_is_released_after_its_move;
mod a_value_is_claimed_under_the_name_the_door_gives_its_actor;
mod accounts;
mod each_value_stays_with_one_record_under_faults;
mod only_an_initial_action_makes_a_record;
mod only_the_attempt_that_asked_takes_a_taken_answer;
mod two_creates_of_one_value_make_one_record;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "only_an_initial_action_makes_a_record",
        run: only_an_initial_action_makes_a_record::run,
    },
    Entry {
        name: "two_creates_of_one_value_make_one_record",
        run: two_creates_of_one_value_make_one_record::run,
    },
    Entry {
        name: "a_grant_for_one_value_is_not_taken_for_another",
        run: a_grant_for_one_value_is_not_taken_for_another::run,
    },
    Entry {
        name: "only_the_attempt_that_asked_takes_a_taken_answer",
        run: only_the_attempt_that_asked_takes_a_taken_answer::run,
    },
    Entry {
        name: "a_claim_is_released_only_once_its_move_cannot_commit",
        run: a_claim_is_released_only_once_its_move_cannot_commit::run,
    },
    Entry {
        name: "a_value_given_up_goes_by_the_kernels_own_follow_on",
        run: a_value_given_up_goes_by_the_kernels_own_follow_on::run,
    },
    Entry {
        name: "a_value_given_up_is_released_after_its_move",
        run: a_value_given_up_is_released_after_its_move::run,
    },
    Entry {
        name: "a_move_whose_position_moved_runs_again",
        run: a_move_whose_position_moved_runs_again::run,
    },
    Entry {
        name: "a_value_is_claimed_under_the_name_the_door_gives_its_actor",
        run: a_value_is_claimed_under_the_name_the_door_gives_its_actor::run,
    },
    Entry {
        name: "a_first_create_through_the_door_claims_its_value_once",
        run: a_first_create_through_the_door_claims_its_value_once::run,
    },
    Entry {
        name: "each_value_stays_with_one_record_under_faults",
        run: each_value_stays_with_one_record_under_faults::run,
    },
];

/// This folder's known-failing facts (`crate::known`): strict checks restored from main's history that fail on today's
/// code, kept out of `--list` until what each waits on is fixed.
pub const KNOWN_FAILING: &[crate::known::KnownFailing] = &[crate::known::KnownFailing {
    scenario: "a_value_given_up_goes_by_its_follow_on_under_every_fault",
    run: a_value_given_up_goes_by_its_follow_on_under_every_fault::run,
    fact: "a value given up goes by the kernel's own follow-on under every default fault, a full disk among them",
    seed: 8,
    every_seed: false,
    fails_with: &["a task could not tell how its move ended"],
    description: "DST-FINDINGS 165: with the full disk back among its faults (decision 104, history row 83, 1508b7800), the create of the value given up ends with its task unable to tell how its move ended, every node up and no fault drawn",
}];
