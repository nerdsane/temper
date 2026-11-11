//! One start path that adds no move (S-CLUSTER-02), ready means recovered (S-CLUSTER-03) and failure that stays in
//! its actor or app (S-TENANT-05), on the real machines through the simulator.
use crate::Entry;

mod a_bad_row_fails_its_own_start;
mod a_configured_value_that_differs_is_reported_not_applied;
mod a_door_asks_a_dropped_listing_again;
mod a_door_cut_off_from_the_bucket_says_nothing_of_what_is_there;
mod a_door_judges_by_its_nodes_own_clock;
mod a_door_lists_its_own_actors_files_alone;
mod a_drawn_fault_reaches_a_doors_listing;
mod a_first_ask_that_fails_is_asked_again;
mod a_full_store_reports_failed_and_delays_no_one;
mod a_held_request_is_answered_by_its_deadline;
mod a_read_of_no_control_actor_claims_nothing;
mod a_read_of_no_platform_log_claims_nothing;
mod a_read_of_nothing_claims_nothing;
mod a_request_before_ready_waits_for_its_answer;
mod a_start_reads_through_its_door;
mod a_start_that_panics_stays_in_its_app;
mod a_stored_bundle_that_reads_serves_beside_one_that_does_not;
mod a_stored_file_that_does_not_read_ends_its_start;
mod boot_with_a_corrupt_record_and_a_malformed_bundle;
mod first_start_records_the_platform_issuer_once;
mod no_later_start_adds_a_move;
mod ready_means_recovered;
mod starting;
mod the_door_answers_under_the_apps_own_bundle;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_start_reads_through_its_door",
        run: a_start_reads_through_its_door::run,
    },
    Entry {
        name: "a_stored_file_that_does_not_read_ends_its_start",
        run: a_stored_file_that_does_not_read_ends_its_start::run,
    },
    Entry {
        name: "first_start_records_the_platform_issuer_once",
        run: first_start_records_the_platform_issuer_once::run,
    },
    Entry {
        name: "no_later_start_adds_a_move",
        run: no_later_start_adds_a_move::run,
    },
    Entry {
        name: "a_configured_value_that_differs_is_reported_not_applied",
        run: a_configured_value_that_differs_is_reported_not_applied::run,
    },
    Entry {
        name: "a_read_of_nothing_claims_nothing",
        run: a_read_of_nothing_claims_nothing::run,
    },
    Entry {
        name: "a_door_judges_by_its_nodes_own_clock",
        run: a_door_judges_by_its_nodes_own_clock::run,
    },
    Entry {
        name: "a_drawn_fault_reaches_a_doors_listing",
        run: a_drawn_fault_reaches_a_doors_listing::run,
    },
    Entry {
        name: "a_door_asks_a_dropped_listing_again",
        run: a_door_asks_a_dropped_listing_again::run,
    },
    Entry {
        name: "a_door_lists_its_own_actors_files_alone",
        run: a_door_lists_its_own_actors_files_alone::run,
    },
    Entry {
        name: "ready_means_recovered",
        run: ready_means_recovered::run,
    },
    Entry {
        name: "a_full_store_reports_failed_and_delays_no_one",
        run: a_full_store_reports_failed_and_delays_no_one::run,
    },
    Entry {
        name: "boot_with_a_corrupt_record_and_a_malformed_bundle",
        run: boot_with_a_corrupt_record_and_a_malformed_bundle::run,
    },
    Entry {
        name: "a_start_that_panics_stays_in_its_app",
        run: a_start_that_panics_stays_in_its_app::run,
    },
    Entry {
        name: "a_bad_row_fails_its_own_start",
        run: a_bad_row_fails_its_own_start::run,
    },
    Entry {
        name: "a_first_ask_that_fails_is_asked_again",
        run: a_first_ask_that_fails_is_asked_again::run,
    },
    Entry {
        name: "a_read_of_no_platform_log_claims_nothing",
        run: a_read_of_no_platform_log_claims_nothing::run,
    },
    Entry {
        name: "the_door_answers_under_the_apps_own_bundle",
        run: the_door_answers_under_the_apps_own_bundle::run,
    },
    Entry {
        name: "a_read_of_no_control_actor_claims_nothing",
        run: a_read_of_no_control_actor_claims_nothing::run,
    },
    Entry {
        name: "a_request_before_ready_waits_for_its_answer",
        run: a_request_before_ready_waits_for_its_answer::run,
    },
    Entry {
        name: "a_held_request_is_answered_by_its_deadline",
        run: a_held_request_is_answered_by_its_deadline::run,
    },
    Entry {
        name: "a_stored_bundle_that_reads_serves_beside_one_that_does_not",
        run: a_stored_bundle_that_reads_serves_beside_one_that_does_not::run,
    },
    Entry {
        name: "a_door_cut_off_from_the_bucket_says_nothing_of_what_is_there",
        run: a_door_cut_off_from_the_bucket_says_nothing_of_what_is_there::run,
    },
];
