//! The facts the actor machine relies on from its host, one scenario each. A fact that fails on the
//! pinned runtime stays here, in `KNOWN_FAILING`, as news for whoever owns the seam.
use crate::Entry;

mod all_or_nothing;
mod answered_writes_are_in_every_later_restore;
mod barrier_can_tell_a_node_can_no_longer_reply;
mod lost_node_actors_are_taken_over;
mod one_handler_at_a_time_per_node;
mod replaced_holder_late_write_may_return;
mod replaced_holder_reply_and_sends_never_leave;
mod restore_after_first_snapshot_excludes_replaced_work;
mod scripted;
mod timer_give_up_is_recorded;
mod timer_is_delivered_while_set;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "one_handler_at_a_time_per_node",
        run: one_handler_at_a_time_per_node::run,
    },
    Entry {
        name: "replaced_holder_reply_and_sends_never_leave",
        run: replaced_holder_reply_and_sends_never_leave::run,
    },
    Entry {
        name: "replaced_holder_late_write_may_return",
        run: replaced_holder_late_write_may_return::run,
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
        name: "restore_after_first_snapshot_excludes_replaced_work",
        run: restore_after_first_snapshot_excludes_replaced_work::run,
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
    Entry {
        name: "barrier_can_tell_a_node_can_no_longer_reply",
        run: barrier_can_tell_a_node_can_no_longer_reply::run,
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
        scenario: "timer_give_up_is_recorded",
        fact: "a give-up is recorded",
        seed: 0,
        description: "a timer out of retries is deleted with no record the actor or anyone else can read",
    },
    KnownFailing {
        scenario: "barrier_can_tell_a_node_can_no_longer_reply",
        fact: "a way to tell that every node has adopted a change or can no longer reply",
        seed: 0,
        description: "no such signal exists, and a node whose lease ran out on every other clock can still answer",
    },
];
