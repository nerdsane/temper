//! The API and the install gate (S-READ-03, S-VERIFY-01), on real nodes through the production API.
use crate::Entry;

mod a_first_move_on_anothers_app_records_the_mover;
mod a_first_version_is_compared_with_nothing_stored;
mod a_proposal_may_only_check;
mod a_range_of_commits_is_an_owners_alone;
mod a_read_takes_what_the_subset_lets_it;
mod a_refusal_says_what_to_do_instead;
mod a_request_says_what_it_was_built_for;
mod an_app_is_described_from_what_it_serves;
mod an_owner_by_grant_deploys_and_one_taken_does_not;
mod authorize_answers_each_move_and_writes_nothing;
mod each_log_holds_its_heads_with_no_ask_again;
mod each_log_names_its_head_on_a_receipt;
mod what_is_outside_the_subset_is_refused_by_name;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "what_is_outside_the_subset_is_refused_by_name",
        run: what_is_outside_the_subset_is_refused_by_name::run,
    },
    Entry {
        name: "an_owner_by_grant_deploys_and_one_taken_does_not",
        run: an_owner_by_grant_deploys_and_one_taken_does_not::run,
    },
    Entry {
        name: "an_app_is_described_from_what_it_serves",
        run: an_app_is_described_from_what_it_serves::run,
    },
    Entry {
        name: "a_request_says_what_it_was_built_for",
        run: a_request_says_what_it_was_built_for::run,
    },
    Entry {
        name: "a_proposal_may_only_check",
        run: a_proposal_may_only_check::run,
    },
    Entry {
        name: "a_refusal_says_what_to_do_instead",
        run: a_refusal_says_what_to_do_instead::run,
    },
    Entry {
        name: "a_range_of_commits_is_an_owners_alone",
        run: a_range_of_commits_is_an_owners_alone::run,
    },
    Entry {
        name: "a_read_takes_what_the_subset_lets_it",
        run: a_read_takes_what_the_subset_lets_it::run,
    },
    Entry {
        name: "each_log_names_its_head_on_a_receipt",
        run: each_log_names_its_head_on_a_receipt::run,
    },
    Entry {
        name: "authorize_answers_each_move_and_writes_nothing",
        run: authorize_answers_each_move_and_writes_nothing::run,
    },
    Entry {
        name: "a_first_version_is_compared_with_nothing_stored",
        run: a_first_version_is_compared_with_nothing_stored::run,
    },
    Entry {
        name: "a_first_move_on_anothers_app_records_the_mover",
        run: a_first_move_on_anothers_app_records_the_mover::run,
    },
];

/// This folder's known-failing facts (`crate::known`): strict checks restored from main's history that fail on today's
/// code, kept out of `--list` until what each waits on is settled.
pub const KNOWN_FAILING: &[crate::known::KnownFailing] = &[crate::known::KnownFailing {
    scenario: "each_log_holds_its_heads_with_no_ask_again",
    run: each_log_holds_its_heads_with_no_ask_again::run,
    fact: "every head a log's answers named holds in a copy of that log, with no ask of it again",
    seed: 1,
    every_seed: false,
    fails_with: &["no copy of"],
    description: "DST-FINDINGS 163, a harness bug (Part 2): the world's copies_of_log reads only nodes' copies, so a log whose holder the seed killed has none to walk; it failed seeds 1, 2, 3, 5, 9, 12, 13, 14, 16, 17, 18 and 19 of 0-19 at e6df11361 (history row 90, 3e69e273e)",
}];
