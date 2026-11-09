//! Platform logs (S-LOG-11) and the ids and lifetime of tenants and apps (S-TENANT-09), each scenario a
//! script of what must happen and then a look under the seed's faults at what must stay true.
use crate::Entry;

mod a_decision_names_the_positions_it_read;
mod a_deleted_app_is_gone_for_good;
mod a_deleted_tenant_is_gone_for_good;
mod a_rotated_key_stays_rotated;
mod caller_text_moves_no_key;
mod ids_are_the_kernels_and_never_come_back;
mod load;
mod only_a_person_makes_an_app;
mod platform_facts_live_in_their_logs;
mod readable_names_are_per_owner;
mod script;
mod who_may_do_what_is_one_closed_table;

pub const SCENARIOS: &[Entry] = &[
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
