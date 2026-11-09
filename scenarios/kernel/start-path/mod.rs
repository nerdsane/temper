//! One start path that adds no move (S-CLUSTER-02), ready means recovered (S-CLUSTER-03) and failure that stays in
//! its actor or app (S-TENANT-05), on the real machines through the simulator.
use crate::Entry;

mod a_configured_value_that_differs_is_reported_not_applied;
mod a_full_store_reports_failed_and_delays_no_one;
mod a_read_of_nothing_claims_nothing;
mod boot_with_a_corrupt_record_and_a_malformed_bundle;
mod first_start_records_the_platform_issuer_once;
mod no_later_start_adds_a_move;
mod ready_means_recovered;
mod starting;

pub const SCENARIOS: &[Entry] = &[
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
];
