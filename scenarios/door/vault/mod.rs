//! One vault per tenant (S-DOOR-03), and secret values that stay inside (S-DOOR-02), each through real platform logs,
//! the real vault and the real door over the simulator's outside world.
use crate::Entry;

mod a_presented_credential_stays_inside;
mod a_secret_stays_inside_when_the_door_fails;
mod a_vault_key_resolves_only_in_its_scope;
mod a_vault_value_opens_only_where_it_was_sealed;
mod a_vault_write_compares_and_sets;
mod an_echoed_secret_goes_no_further;
mod no_template_or_variable_reads_a_secret;
mod the_vault_outlives_any_node;
mod world;
mod writers_are_a_person_or_the_platform;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_secret_stays_inside_when_the_door_fails",
        run: a_secret_stays_inside_when_the_door_fails::run,
    },
    Entry {
        name: "an_echoed_secret_goes_no_further",
        run: an_echoed_secret_goes_no_further::run,
    },
    Entry {
        name: "no_template_or_variable_reads_a_secret",
        run: no_template_or_variable_reads_a_secret::run,
    },
    Entry {
        name: "a_presented_credential_stays_inside",
        run: a_presented_credential_stays_inside::run,
    },
    Entry {
        name: "a_vault_value_opens_only_where_it_was_sealed",
        run: a_vault_value_opens_only_where_it_was_sealed::run,
    },
    Entry {
        name: "a_vault_key_resolves_only_in_its_scope",
        run: a_vault_key_resolves_only_in_its_scope::run,
    },
    Entry {
        name: "writers_are_a_person_or_the_platform",
        run: writers_are_a_person_or_the_platform::run,
    },
    Entry {
        name: "a_vault_write_compares_and_sets",
        run: a_vault_write_compares_and_sets::run,
    },
    Entry {
        name: "the_vault_outlives_any_node",
        run: the_vault_outlives_any_node::run,
    },
];
