//! The facts the actor machine relies on from its host, one scenario each, with the node part of the
//! seam after them. A fact that fails on the pinned runtime stays here, in `KNOWN_FAILING`, as news for
//! whoever owns the seam.
use crate::{Ending, Entry};

mod all_or_nothing;
mod answered_writes_are_in_every_later_restore;
mod any_node_reaches_the_holder;
mod barrier_can_tell_a_node_can_no_longer_reply;
mod corrupted_disk_keeps_answered_writes;
mod drain_hands_actors_off;
mod handler_sees_its_holders_earlier_writes;
mod idle_actor_unloads_and_comes_back;
mod known_failing_facts_still_fail;
mod lease_lapse_stops_the_node;
mod list_takes_a_start_and_a_limit;
mod lost_node_actors_are_taken_over;
mod lost_ownership_is_signalled;
mod node_local_ask_needs_no_network;
mod one_handler_at_a_time_per_node;
mod reclaim_restores_from_the_bucket;
mod replaced_holder_late_write_may_return;
mod replaced_holder_reply_and_sends_never_leave;
mod restore_after_first_snapshot_excludes_replaced_work;
mod restore_is_a_whole_prefix;
mod scripted;
mod snapshots_stay_among_their_epochs_files;
mod start_hook_can_store_its_first_snapshot;
mod timer_give_up_is_recorded;
mod timer_is_delivered_on_one_node;
mod timer_is_delivered_through_network_faults;
mod timer_is_delivered_while_set;
mod timer_runs_with_no_faults_at_all;
mod wake_arrives_twice;
mod wake_burst_leaves_a_caller_room;
mod wake_follows_an_owner_change;
mod wake_lost_on_its_way_leaves_the_entry;
mod wake_past_a_peers_limit_goes_on_the_next_scan;
mod wake_scripted;
mod wake_to_a_node_that_just_died;
mod wake_to_a_stopped_owner;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "one_handler_at_a_time_per_node",
        run: one_handler_at_a_time_per_node::run,
    },
    Entry {
        name: "handler_sees_its_holders_earlier_writes",
        run: handler_sees_its_holders_earlier_writes::run,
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
        name: "restore_is_a_whole_prefix",
        run: restore_is_a_whole_prefix::run,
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
        name: "reclaim_restores_from_the_bucket",
        run: reclaim_restores_from_the_bucket::run,
    },
    Entry {
        name: "timer_runs_with_no_faults_at_all",
        run: timer_runs_with_no_faults_at_all::run,
    },
    Entry {
        name: "timer_is_delivered_while_set",
        run: timer_is_delivered_while_set::run,
    },
    Entry {
        name: "snapshots_stay_among_their_epochs_files",
        run: snapshots_stay_among_their_epochs_files::run,
    },
    Entry {
        name: "timer_is_delivered_on_one_node",
        run: timer_is_delivered_on_one_node::run,
    },
    Entry {
        name: "timer_is_delivered_through_network_faults",
        run: timer_is_delivered_through_network_faults::run,
    },
    Entry {
        name: "wake_to_a_node_that_just_died",
        run: wake_to_a_node_that_just_died::run,
    },
    Entry {
        name: "wake_follows_an_owner_change",
        run: wake_follows_an_owner_change::run,
    },
    Entry {
        name: "wake_arrives_twice",
        run: wake_arrives_twice::run,
    },
    Entry {
        name: "wake_lost_on_its_way_leaves_the_entry",
        run: wake_lost_on_its_way_leaves_the_entry::run,
    },
    Entry {
        name: "wake_to_a_stopped_owner",
        run: wake_to_a_stopped_owner::run,
    },
    Entry {
        name: "wake_burst_leaves_a_caller_room",
        run: wake_burst_leaves_a_caller_room::run,
    },
    Entry {
        name: "wake_past_a_peers_limit_goes_on_the_next_scan",
        run: wake_past_a_peers_limit_goes_on_the_next_scan::run,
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
        name: "lease_lapse_stops_the_node",
        run: lease_lapse_stops_the_node::run,
    },
    Entry {
        name: "drain_hands_actors_off",
        run: drain_hands_actors_off::run,
    },
    Entry {
        name: "idle_actor_unloads_and_comes_back",
        run: idle_actor_unloads_and_comes_back::run,
    },
    Entry {
        name: "node_local_ask_needs_no_network",
        run: node_local_ask_needs_no_network::run,
    },
    Entry {
        name: "any_node_reaches_the_holder",
        run: any_node_reaches_the_holder::run,
    },
    Entry {
        name: "list_takes_a_start_and_a_limit",
        run: list_takes_a_start_and_a_limit::run,
    },
    Entry {
        name: "known_failing_facts_still_fail",
        run: known_failing_facts_still_fail::run,
    },
];

/// A fact the pinned runtime does not keep. `--list` leaves these out, so that they are read as news
/// and not as a broken build, `--run` runs them as any other, and `known_failing_facts_still_fail`
/// holds those that fail on every seed to their recorded failure.
pub struct KnownFailing {
    pub scenario: &'static str,
    pub run: fn(u64) -> Ending,
    pub fact: &'static str,
    /// A seed it fails on, as of when it was recorded.
    pub seed: u64,
    /// It fails whatever the seed, so a change to the schedule cannot change that it does.
    pub every_seed: bool,
    /// Each way its failure is known to go, by a part of the failure's message. A fact may fail at more than one
    /// place in a run, and each is recorded where it was seen.
    pub fails_with: &'static [&'static str],
    pub description: &'static str,
}

pub const KNOWN_FAILING: &[KnownFailing] = &[
    KnownFailing {
        scenario: "barrier_can_tell_a_node_can_no_longer_reply",
        run: barrier_can_tell_a_node_can_no_longer_reply::run,
        fact: "a way to tell that every node has adopted a change or can no longer reply",
        seed: 0,
        every_seed: true,
        fails_with: &["ran a message before its timers"],
        description: "no such signal exists, and a node whose lease ran out on every other clock answers if it runs a message before its next look at its timers",
    },
    KnownFailing {
        scenario: "corrupted_disk_keeps_answered_writes",
        run: corrupted_disk_keeps_answered_writes::run,
        fact: "every answered write is in every later restore, on a disk that returns what no one wrote",
        seed: 0,
        every_seed: true,
        fails_with: &["rows hash to"],
        description: "a byte changed in a node's database file goes unnoticed, and the next snapshot carries it to the bucket, holding what its owner never committed",
    },
    KnownFailing {
        scenario: "lost_ownership_is_signalled",
        run: lost_ownership_is_signalled::run,
        fact: "a lost-ownership signal",
        seed: 0,
        every_seed: true,
        fails_with: &["heard nothing"],
        description: "the release runtime tells whoever runs a node only of handed-off actors, stops and failed replies, so a holder replaced while idle hears nothing",
    },
    KnownFailing {
        scenario: "start_hook_can_store_its_first_snapshot",
        run: start_hook_can_store_its_first_snapshot::run,
        fact: "a start hook that can store the first snapshot, recheck ownership and read the app's pointer",
        seed: 0,
        every_seed: true,
        fails_with: &["could not store"],
        description: "the only hook is activation, whose context refuses writes and has no way to reach ownership or another actor",
    },
];
