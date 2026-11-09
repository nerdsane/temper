//! An agent's kind (S-AUTH-08): the agent type apps read, from a Quint app through the one loader to the real machine.
use crate::Entry;

mod a_forged_claim_changes_nothing;
mod a_guard_reads_an_agents_kind;
mod a_kind_on_the_list_is_read_and_no_other;
mod credentials;
mod the_cap_and_the_forbid_through_the_real_door;
mod world;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_guard_reads_an_agents_kind",
        run: a_guard_reads_an_agents_kind::run,
    },
    Entry {
        name: "a_kind_on_the_list_is_read_and_no_other",
        run: a_kind_on_the_list_is_read_and_no_other::run,
    },
    Entry {
        name: "a_forged_claim_changes_nothing",
        run: a_forged_claim_changes_nothing::run,
    },
    Entry {
        name: "the_cap_and_the_forbid_through_the_real_door",
        run: the_cap_and_the_forbid_through_the_real_door::run,
    },
];
