//! A real app's move and a real binding's kinds, over the production API, on real nodes under the seed's faults: a
//! move's input is read by what its app declares (S-IR-06), a path's set is held to its action's record (S-COMMIT-04), a
//! repeat is compared by what its caller sent (S-COMMIT-03), and an agent's kind comes from a binding's list through its
//! route and a verified credential (S-AUTH-08).
use crate::Entry;

mod a_binding_lists_its_agents_kinds;
mod a_kind_comes_from_its_credential_alone;
mod a_long_id_is_kept_as_a_short_one;
mod a_move_reads_what_its_app_declares;
mod a_path_names_its_actions_record;
mod a_program_id_that_is_no_text_is_no_person;
mod a_repeat_is_read_as_it_was_sent;
mod a_value_is_claimed_through_the_route;
mod a_wrong_value_moves_nothing;
mod an_input_option_takes_what_it_holds;
mod any_valid_id_reaches_its_record;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_move_reads_what_its_app_declares",
        run: a_move_reads_what_its_app_declares::run,
    },
    Entry {
        name: "a_wrong_value_moves_nothing",
        run: a_wrong_value_moves_nothing::run,
    },
    Entry {
        name: "a_path_names_its_actions_record",
        run: a_path_names_its_actions_record::run,
    },
    Entry {
        name: "a_repeat_is_read_as_it_was_sent",
        run: a_repeat_is_read_as_it_was_sent::run,
    },
    Entry {
        name: "a_value_is_claimed_through_the_route",
        run: a_value_is_claimed_through_the_route::run,
    },
    Entry {
        name: "an_input_option_takes_what_it_holds",
        run: an_input_option_takes_what_it_holds::run,
    },
    Entry {
        name: "a_binding_lists_its_agents_kinds",
        run: a_binding_lists_its_agents_kinds::run,
    },
    Entry {
        name: "a_kind_comes_from_its_credential_alone",
        run: a_kind_comes_from_its_credential_alone::run,
    },
    Entry {
        name: "a_long_id_is_kept_as_a_short_one",
        run: a_long_id_is_kept_as_a_short_one::run,
    },
    Entry {
        name: "a_program_id_that_is_no_text_is_no_person",
        run: a_program_id_that_is_no_text_is_no_person::run,
    },
    Entry {
        name: "any_valid_id_reaches_its_record",
        run: any_valid_id_reaches_its_record::run,
    },
];
