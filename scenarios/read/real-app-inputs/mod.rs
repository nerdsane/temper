//! A real app's move and a real binding's kinds, over the production API, on real nodes under the seed's faults: a
//! move's input is read by what its app declares (S-IR-06), a path's set is held to its action's record (S-COMMIT-04), a
//! repeat is compared by what its caller sent (S-COMMIT-03), and an agent's kind comes from a binding's list through its
//! route and a verified credential (S-AUTH-08).
use crate::Entry;

mod a_bare_value_is_no_form_of_an_option;
mod a_binding_lists_its_agents_kinds;
mod a_body_past_its_cap_is_heard_refused;
mod a_caller_past_the_cap_is_told_the_node_is_busy;
mod a_child_is_reached_after_a_live_deploy;
mod a_child_is_reached_by_its_id;
mod a_conflict_names_the_child_that_holds_a_value;
mod a_kind_comes_from_its_credential_alone;
mod a_long_id_is_kept_as_a_short_one;
mod a_message_reaches_a_child_of_another_group;
mod a_move_reads_what_its_app_declares;

mod a_create_with_no_id_gets_one_by_its_key;
mod a_path_names_its_actions_record;
mod a_program_id_that_is_no_text_is_no_person;
mod a_read_gives_what_a_move_takes;
mod a_refused_page_says_why;
mod a_repeat_is_read_as_it_was_sent;
mod a_value_is_claimed_through_the_route;
mod a_wrong_value_moves_nothing;
mod an_actors_name_fits_a_file_name;
mod an_id_no_record_can_have_is_absent;
mod an_input_option_takes_what_it_holds;
mod any_id_names_one_actor;
mod any_valid_id_reaches_its_record;
mod groups;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_child_is_reached_after_a_live_deploy",
        run: a_child_is_reached_after_a_live_deploy::run,
    },
    Entry {
        name: "a_child_is_reached_by_its_id",
        run: a_child_is_reached_by_its_id::run,
    },
    Entry {
        name: "any_id_names_one_actor",
        run: any_id_names_one_actor::run,
    },
    Entry {
        name: "a_conflict_names_the_child_that_holds_a_value",
        run: a_conflict_names_the_child_that_holds_a_value::run,
    },
    Entry {
        name: "a_message_reaches_a_child_of_another_group",
        run: a_message_reaches_a_child_of_another_group::run,
    },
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
        name: "a_read_gives_what_a_move_takes",
        run: a_read_gives_what_a_move_takes::run,
    },
    Entry {
        name: "a_refused_page_says_why",
        run: a_refused_page_says_why::run,
    },
    Entry {
        name: "a_create_with_no_id_gets_one_by_its_key",
        run: a_create_with_no_id_gets_one_by_its_key::run,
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
        name: "a_caller_past_the_cap_is_told_the_node_is_busy",
        run: a_caller_past_the_cap_is_told_the_node_is_busy::run,
    },
    Entry {
        name: "a_body_past_its_cap_is_heard_refused",
        run: a_body_past_its_cap_is_heard_refused::run,
    },
    Entry {
        name: "any_valid_id_reaches_its_record",
        run: any_valid_id_reaches_its_record::run,
    },
];

/// This folder's known-failing facts (`crate::known`): strict checks restored from main's history that fail on today's
/// code, kept out of `--list` until what each waits on is settled.
pub const KNOWN_FAILING: &[crate::known::KnownFailing] = &[
    crate::known::KnownFailing {
        scenario: "a_bare_value_is_no_form_of_an_option",
        run: a_bare_value_is_no_form_of_an_option::run,
        fact: "a bare value for an option is refused, as S-IR-06's table has it",
        seed: 0,
        every_seed: true,
        fails_with: &["holds never_a_value"],
        description: "held for Sesh against decision 103, a lead's ruling: an option takes a bare value of what it holds as Some (S-IR-06's default), so a bare \"never_a_value\" for aside commits (history row 35, 85240fa0f; a_value_is_claimed_through_the_route's bare nick was the same fact)",
    },
    crate::known::KnownFailing {
        scenario: "an_actors_name_fits_a_file_name",
        run: an_actors_name_fits_a_file_name::run,
        fact: "an actor's name is at most 200 bytes, what a file's name holds",
        seed: 0,
        every_seed: true,
        fails_with: &["past what a file's name holds"],
        description: "held for Sesh against decision 135, a lead's ruling: the door names a 200-byte id's actor in 274 bytes, and a node names a long directory by its digest (history row 91, f6ea6beb6)",
    },
    crate::known::KnownFailing {
        scenario: "an_id_no_record_can_have_is_absent",
        run: an_id_no_record_can_have_is_absent::run,
        fact: "an id no record can have is absent for a read, with its code, and a typed refusal for a first move",
        seed: 0,
        every_seed: true,
        fails_with: &["should have been refused as no_such_record"],
        description: "DST-FINDINGS 162: a read of Order('bell\\u{7}') answers 404 undeclared_route, where S-IR-05's default has a read on an invalid id absent with its code (history row 41, 73fcdd21a)",
    },
];
