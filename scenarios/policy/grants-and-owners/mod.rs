//! Who an app's owners are (S-POLICY-09): real credentials through the production door to a real tenant's log, and
//! what that log says to the app's real control actor, on real nodes.
use crate::Entry;

mod a_grant_comes_by_its_follow_on;
mod a_role_called_owner_is_no_owner;
mod a_role_on_the_log_decides_a_move;
mod after_the_last_owner_is_erased_the_platform_names_the_next;
mod an_install_names_its_first_owner;
mod only_a_current_owner_changes_the_owners;
mod owners;
mod owners_hold_under_faults;
mod the_last_owner_stays;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "an_install_names_its_first_owner",
        run: an_install_names_its_first_owner::run,
    },
    Entry {
        name: "only_a_current_owner_changes_the_owners",
        run: only_a_current_owner_changes_the_owners::run,
    },
    Entry {
        name: "the_last_owner_stays",
        run: the_last_owner_stays::run,
    },
    Entry {
        name: "a_role_called_owner_is_no_owner",
        run: a_role_called_owner_is_no_owner::run,
    },
    Entry {
        name: "after_the_last_owner_is_erased_the_platform_names_the_next",
        run: after_the_last_owner_is_erased_the_platform_names_the_next::run,
    },
    Entry {
        name: "owners_hold_under_faults",
        run: owners_hold_under_faults::run,
    },
    Entry {
        name: "a_grant_comes_by_its_follow_on",
        run: a_grant_comes_by_its_follow_on::run,
    },
    Entry {
        name: "a_role_on_the_log_decides_a_move",
        run: a_role_on_the_log_decides_a_move::run,
    },
];
