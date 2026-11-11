//! The policy request (S-AUTH-05) and engine errors (S-AUTH-11), on the real machine under its real door,
//! through the simulator.
use crate::Entry;

mod a_condition_decides_what_it_says;
mod a_condition_with_no_form_is_never_dropped;
mod a_fire_is_decided_under_every_fault_but_a_bad_disk;
mod a_grant_gives_only_what_it_names;
mod a_permit_moves_only_a_record_of_its_actor;
mod a_request_is_weighed_before_it_is_read;
mod acting_for_is_the_person_behind_the_move;
mod an_engine_error_names_one_statement_in_any_order;
mod cause_is_in_every_request;
mod engine_error_on_a_fire_is_journaled;
mod erroring_statement_is_never_skipped;
mod exhausted_budget_is_an_engine_error;
mod input_keys_named_like_the_request;
mod judge;
mod ledger;
mod nested_input_stops_no_one_else;
mod no_person_is_a_value_every_statement_reads;
mod one_action_has_one_spelling;
mod over_deep_request_is_an_engine_error;
mod over_large_request_is_an_engine_error;
mod record_fields_named_like_the_request;
mod record_with_the_callers_id_merges_nothing;
mod twins;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_engine_error_names_one_statement_in_any_order",
        run: an_engine_error_names_one_statement_in_any_order::run,
    },
    Entry {
        name: "a_fire_is_decided_under_every_fault_but_a_bad_disk",
        run: a_fire_is_decided_under_every_fault_but_a_bad_disk::run,
    },
    Entry {
        name: "a_request_is_weighed_before_it_is_read",
        run: a_request_is_weighed_before_it_is_read::run,
    },
    Entry {
        name: "a_permit_moves_only_a_record_of_its_actor",
        run: a_permit_moves_only_a_record_of_its_actor::run,
    },
    Entry {
        name: "a_grant_gives_only_what_it_names",
        run: a_grant_gives_only_what_it_names::run,
    },
    Entry {
        name: "a_condition_decides_what_it_says",
        run: a_condition_decides_what_it_says::run,
    },
    Entry {
        name: "acting_for_is_the_person_behind_the_move",
        run: acting_for_is_the_person_behind_the_move::run,
    },
    Entry {
        name: "record_fields_named_like_the_request",
        run: record_fields_named_like_the_request::run,
    },
    Entry {
        name: "input_keys_named_like_the_request",
        run: input_keys_named_like_the_request::run,
    },
    Entry {
        name: "record_with_the_callers_id_merges_nothing",
        run: record_with_the_callers_id_merges_nothing::run,
    },
    Entry {
        name: "no_person_is_a_value_every_statement_reads",
        run: no_person_is_a_value_every_statement_reads::run,
    },
    Entry {
        name: "cause_is_in_every_request",
        run: cause_is_in_every_request::run,
    },
    Entry {
        name: "one_action_has_one_spelling",
        run: one_action_has_one_spelling::run,
    },
    Entry {
        name: "erroring_statement_is_never_skipped",
        run: erroring_statement_is_never_skipped::run,
    },
    Entry {
        name: "exhausted_budget_is_an_engine_error",
        run: exhausted_budget_is_an_engine_error::run,
    },
    Entry {
        name: "over_large_request_is_an_engine_error",
        run: over_large_request_is_an_engine_error::run,
    },
    Entry {
        name: "over_deep_request_is_an_engine_error",
        run: over_deep_request_is_an_engine_error::run,
    },
    Entry {
        name: "nested_input_stops_no_one_else",
        run: nested_input_stops_no_one_else::run,
    },
    Entry {
        name: "engine_error_on_a_fire_is_journaled",
        run: engine_error_on_a_fire_is_journaled::run,
    },
    Entry {
        name: "a_condition_with_no_form_is_never_dropped",
        run: a_condition_with_no_form_is_never_dropped::run,
    },
];
