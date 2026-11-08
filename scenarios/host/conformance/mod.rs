//! The facts the actor machine relies on from its host, one scenario each. A fact that fails on the
//! pinned runtime stays here, in `KNOWN_FAILING`, as news for whoever owns the seam.
use crate::Entry;

mod all_or_nothing;
mod answered_writes_are_in_every_later_restore;
mod lost_node_actors_are_taken_over;
mod one_handler_at_a_time;
mod replaced_holder_work_stays_invisible;
mod timer_give_up_is_recorded;
mod timer_is_delivered_while_set;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "host/conformance/one_handler_at_a_time",
        run: one_handler_at_a_time::run,
    },
    Entry {
        name: "host/conformance/all_or_nothing",
        run: all_or_nothing::run,
    },
    Entry {
        name: "host/conformance/answered_writes_are_in_every_later_restore",
        run: answered_writes_are_in_every_later_restore::run,
    },
    Entry {
        name: "host/conformance/replaced_holder_work_stays_invisible",
        run: replaced_holder_work_stays_invisible::run,
    },
    Entry {
        name: "host/conformance/timer_is_delivered_while_set",
        run: timer_is_delivered_while_set::run,
    },
    Entry {
        name: "host/conformance/timer_give_up_is_recorded",
        run: timer_give_up_is_recorded::run,
    },
    Entry {
        name: "host/conformance/lost_node_actors_are_taken_over",
        run: lost_node_actors_are_taken_over::run,
    },
];

/// A fact the pinned runtime does not keep, with a seed that shows it.
pub struct KnownFailing {
    pub scenario: &'static str,
    pub fact: &'static str,
    pub seed: u64,
}

/// Filled in only by running the scenarios. See `KNOWN-FAILING.md`.
pub const KNOWN_FAILING: &[KnownFailing] = &[];
