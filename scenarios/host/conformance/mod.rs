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
        name: "one_handler_at_a_time",
        run: one_handler_at_a_time::run,
    },
    Entry {
        name: "all_or_nothing",
        run: all_or_nothing::run,
    },
    Entry {
        name: "answered_writes_are_in_every_later_restore",
        run: answered_writes_are_in_every_later_restore::run,
    },
    Entry {
        name: "replaced_holder_work_stays_invisible",
        run: replaced_holder_work_stays_invisible::run,
    },
    Entry {
        name: "timer_is_delivered_while_set",
        run: timer_is_delivered_while_set::run,
    },
    Entry {
        name: "timer_give_up_is_recorded",
        run: timer_give_up_is_recorded::run,
    },
    Entry {
        name: "lost_node_actors_are_taken_over",
        run: lost_node_actors_are_taken_over::run,
    },
];

/// A fact the pinned runtime does not keep. `--list` leaves these out, so that they are read as news
/// and not as a broken build, and `--run` runs them as any other.
pub struct KnownFailing {
    pub scenario: &'static str,
    pub fact: &'static str,
    /// A seed it fails on, and it fails on every seed tried.
    pub seed: u64,
    pub description: &'static str,
}

pub const KNOWN_FAILING: &[KnownFailing] = &[
    KnownFailing {
        scenario: "one_handler_at_a_time",
        fact: "one handler at a time per actor",
        seed: 0,
        description: "a holder stalled with a run open and its replacement both have a run open, each on its own copy",
    },
    KnownFailing {
        scenario: "replaced_holder_work_stays_invisible",
        fact: "a replaced holder's work never becomes visible",
        seed: 0,
        description: "a write committed after a newer claim landed is shown by a later restore, when the new holder died before storing anything",
    },
    KnownFailing {
        scenario: "timer_give_up_is_recorded",
        fact: "a give-up is recorded",
        seed: 0,
        description: "a timer out of retries is deleted with no record the actor or anyone else can read",
    },
];
