//! Platform logs (S-LOG-11) and the ids and lifetime of tenants and apps (S-TENANT-09), each scenario a
//! script of what must happen and then a look under the seed's faults at what must stay true.
use crate::Entry;

mod a_decision_names_the_positions_it_read;
mod a_delete_destroys_each_key_once;
mod a_deleted_app_is_gone_for_good;
mod a_deleted_tenant_is_gone_for_good;
mod a_platform_fact_is_recorded_once;
mod a_platform_log_keeps_its_commit_time;
mod a_platform_move_takes_only_what_it_says;
mod a_rotated_key_stays_rotated;
mod another_move_under_a_key_is_no_second_delivery;
mod caller_text_moves_no_key;
mod caller_text_stops_at_its_type;
mod every_row_of_the_table_is_held;
mod every_view_of_a_platform_log_holds_its_rules;
mod ids_are_the_kernels_and_never_come_back;
mod load;
mod one_request_delivered_twice_is_one_move;
mod only_a_person_makes_an_app;
mod platform_facts_live_in_their_logs;
mod readable_names_are_per_owner;
mod script;
mod the_key_table_does_what_a_commit_names;
mod two_holders_of_one_position_draw_two_ids;
mod who_may_do_what_is_one_closed_table;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "caller_text_stops_at_its_type",
        run: caller_text_stops_at_its_type::run,
    },
    Entry {
        name: "every_view_of_a_platform_log_holds_its_rules",
        run: every_view_of_a_platform_log_holds_its_rules::run,
    },
    Entry {
        name: "another_move_under_a_key_is_no_second_delivery",
        run: another_move_under_a_key_is_no_second_delivery::run,
    },
    Entry {
        name: "a_platform_fact_is_recorded_once",
        run: a_platform_fact_is_recorded_once::run,
    },
    Entry {
        name: "the_key_table_does_what_a_commit_names",
        run: the_key_table_does_what_a_commit_names::run,
    },
    Entry {
        name: "two_holders_of_one_position_draw_two_ids",
        run: two_holders_of_one_position_draw_two_ids::run,
    },
    Entry {
        name: "a_platform_log_keeps_its_commit_time",
        run: a_platform_log_keeps_its_commit_time::run,
    },
    Entry {
        name: "a_delete_destroys_each_key_once",
        run: a_delete_destroys_each_key_once::run,
    },
    Entry {
        name: "a_platform_move_takes_only_what_it_says",
        run: a_platform_move_takes_only_what_it_says::run,
    },
    Entry {
        name: "one_request_delivered_twice_is_one_move",
        run: one_request_delivered_twice_is_one_move::run,
    },
    Entry {
        name: "every_row_of_the_table_is_held",
        run: every_row_of_the_table_is_held::run,
    },
    Entry {
        name: "a_rotated_key_stays_rotated",
        run: a_rotated_key_stays_rotated::run,
    },
    Entry {
        name: "platform_facts_live_in_their_logs",
        run: platform_facts_live_in_their_logs::run,
    },
    Entry {
        name: "a_decision_names_the_positions_it_read",
        run: a_decision_names_the_positions_it_read::run,
    },
    Entry {
        name: "who_may_do_what_is_one_closed_table",
        run: who_may_do_what_is_one_closed_table::run,
    },
    Entry {
        name: "ids_are_the_kernels_and_never_come_back",
        run: ids_are_the_kernels_and_never_come_back::run,
    },
    Entry {
        name: "a_deleted_tenant_is_gone_for_good",
        run: a_deleted_tenant_is_gone_for_good::run,
    },
    Entry {
        name: "a_deleted_app_is_gone_for_good",
        run: a_deleted_app_is_gone_for_good::run,
    },
    Entry {
        name: "only_a_person_makes_an_app",
        run: only_a_person_makes_an_app::run,
    },
    Entry {
        name: "readable_names_are_per_owner",
        run: readable_names_are_per_owner::run,
    },
    Entry {
        name: "caller_text_moves_no_key",
        run: caller_text_moves_no_key::run,
    },
];
