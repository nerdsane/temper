//! S-LOG-06's conformance kit: one scenario for each host fact the simulator can reach and each item of
//! the seam's node part, each under the condition its seed draws, and one each for the v1 defects the
//! entry describes.
use crate::Entry;

mod kit;
mod kit_a_run_that_ran_nothing_fails;
#[path = "../conformance/kit_actor.rs"]
mod kit_actor;
mod kit_all_or_nothing;
mod kit_answered_writes_are_in_every_later_restore;
mod kit_barrier_tells_adopted_or_cannot_reply;
mod kit_blocked_reply_is_a_typed_unknown;
mod kit_cached_snapshot_stays_in_its_epoch;
mod kit_drain_hands_actors_on;
mod kit_earlier_epochs_outlast_the_next_first_snapshot;
mod kit_failed_timer_run_commits_nothing;
mod kit_full_disk_refuses_writes_and_recovers;
mod kit_handler_sees_its_holders_earlier_writes;
mod kit_holder_replaced_while_unloaded_answers_nothing;
#[path = "../conformance/kit_journals.rs"]
mod kit_journals;
mod kit_late_write_is_in_the_first_snapshot;
mod kit_lease_state_and_revocation;
mod kit_list_reads_one_page;
mod kit_lost_node_actors_are_taken_over;
mod kit_lost_ownership_signal;
mod kit_machine_commits_a_give_ups_outcome;
mod kit_membership_and_placement;
mod kit_no_restore_holds_replaced_writes_after_first_snapshot;
mod kit_node_task_gets_its_go_ahead;
mod kit_one_handler_at_a_time;
mod kit_point_in_time_read_and_actor_from_image;
mod kit_read_only_reply_over_a_lost_write;
mod kit_read_only_reply_waits;
mod kit_reads_keep_their_page_cache;
mod kit_replaced_holder_keeps_no_reply_or_send;
mod kit_restore_is_a_whole_prefix;
mod kit_restore_starts_from_a_first_snapshot;
mod kit_restored_write_still_sends_its_message;
mod kit_same_answers_under_every_condition;
mod kit_send_to_another_apps_actor;
mod kit_send_waits_for_its_commit;
mod kit_start_hook_finds_its_holder_replaced;
mod kit_start_hook_reads_the_pointer_where_it_is_held;
mod kit_start_hook_runs_before_an_actor_serves;
mod kit_task_hears_a_timer_runs_commit;
mod kit_task_hears_each_confirmed_commit;
mod kit_timer_give_up_is_recorded;
mod kit_timer_is_delivered_while_set;
mod kit_timer_run_waits_behind_the_fence;
mod kit_unload_or_pin;
#[path = "../conformance/kit_timer_runs.rs"]
mod timer_runs;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "kit_handler_sees_its_holders_earlier_writes",
        run: kit_handler_sees_its_holders_earlier_writes::run,
    },
    Entry {
        name: "kit_read_only_reply_over_a_lost_write",
        run: kit_read_only_reply_over_a_lost_write::run,
    },
    Entry {
        name: "kit_holder_replaced_while_unloaded_answers_nothing",
        run: kit_holder_replaced_while_unloaded_answers_nothing::run,
    },
    Entry {
        name: "kit_send_waits_for_its_commit",
        run: kit_send_waits_for_its_commit::run,
    },
    Entry {
        name: "kit_restored_write_still_sends_its_message",
        run: kit_restored_write_still_sends_its_message::run,
    },
    Entry {
        name: "kit_restore_is_a_whole_prefix",
        run: kit_restore_is_a_whole_prefix::run,
    },
    Entry {
        name: "kit_restore_starts_from_a_first_snapshot",
        run: kit_restore_starts_from_a_first_snapshot::run,
    },
    Entry {
        name: "kit_late_write_is_in_the_first_snapshot",
        run: kit_late_write_is_in_the_first_snapshot::run,
    },
    Entry {
        name: "kit_cached_snapshot_stays_in_its_epoch",
        run: kit_cached_snapshot_stays_in_its_epoch::run,
    },
    Entry {
        name: "kit_earlier_epochs_outlast_the_next_first_snapshot",
        run: kit_earlier_epochs_outlast_the_next_first_snapshot::run,
    },
    Entry {
        name: "kit_one_handler_at_a_time",
        run: kit_one_handler_at_a_time::run,
    },
    Entry {
        name: "kit_replaced_holder_keeps_no_reply_or_send",
        run: kit_replaced_holder_keeps_no_reply_or_send::run,
    },
    Entry {
        name: "kit_all_or_nothing",
        run: kit_all_or_nothing::run,
    },
    Entry {
        name: "kit_read_only_reply_waits",
        run: kit_read_only_reply_waits::run,
    },
    Entry {
        name: "kit_answered_writes_are_in_every_later_restore",
        run: kit_answered_writes_are_in_every_later_restore::run,
    },
    Entry {
        name: "kit_no_restore_holds_replaced_writes_after_first_snapshot",
        run: kit_no_restore_holds_replaced_writes_after_first_snapshot::run,
    },
    Entry {
        name: "kit_timer_is_delivered_while_set",
        run: kit_timer_is_delivered_while_set::run,
    },
    Entry {
        name: "kit_timer_give_up_is_recorded",
        run: kit_timer_give_up_is_recorded::run,
    },
    Entry {
        name: "kit_lost_node_actors_are_taken_over",
        run: kit_lost_node_actors_are_taken_over::run,
    },
    Entry {
        name: "kit_barrier_tells_adopted_or_cannot_reply",
        run: kit_barrier_tells_adopted_or_cannot_reply::run,
    },
    Entry {
        name: "kit_blocked_reply_is_a_typed_unknown",
        run: kit_blocked_reply_is_a_typed_unknown::run,
    },
    Entry {
        name: "kit_lease_state_and_revocation",
        run: kit_lease_state_and_revocation::run,
    },
    Entry {
        name: "kit_start_hook_runs_before_an_actor_serves",
        run: kit_start_hook_runs_before_an_actor_serves::run,
    },
    Entry {
        name: "kit_membership_and_placement",
        run: kit_membership_and_placement::run,
    },
    Entry {
        name: "kit_drain_hands_actors_on",
        run: kit_drain_hands_actors_on::run,
    },
    Entry {
        name: "kit_unload_or_pin",
        run: kit_unload_or_pin::run,
    },
    Entry {
        name: "kit_lost_ownership_signal",
        run: kit_lost_ownership_signal::run,
    },
    Entry {
        name: "kit_node_task_gets_its_go_ahead",
        run: kit_node_task_gets_its_go_ahead::run,
    },
    Entry {
        name: "kit_task_hears_each_confirmed_commit",
        run: kit_task_hears_each_confirmed_commit::run,
    },
    Entry {
        name: "kit_send_to_another_apps_actor",
        run: kit_send_to_another_apps_actor::run,
    },
    Entry {
        name: "kit_list_reads_one_page",
        run: kit_list_reads_one_page::run,
    },
    Entry {
        name: "kit_point_in_time_read_and_actor_from_image",
        run: kit_point_in_time_read_and_actor_from_image::run,
    },
    Entry {
        name: "kit_full_disk_refuses_writes_and_recovers",
        run: kit_full_disk_refuses_writes_and_recovers::run,
    },
    Entry {
        name: "kit_reads_keep_their_page_cache",
        run: kit_reads_keep_their_page_cache::run,
    },
    Entry {
        name: "kit_a_run_that_ran_nothing_fails",
        run: kit_a_run_that_ran_nothing_fails::run,
    },
    Entry {
        name: "kit_same_answers_under_every_condition",
        run: kit_same_answers_under_every_condition::run,
    },
    Entry {
        name: "kit_failed_timer_run_commits_nothing",
        run: kit_failed_timer_run_commits_nothing::run,
    },
    Entry {
        name: "kit_machine_commits_a_give_ups_outcome",
        run: kit_machine_commits_a_give_ups_outcome::run,
    },
    Entry {
        name: "kit_start_hook_finds_its_holder_replaced",
        run: kit_start_hook_finds_its_holder_replaced::run,
    },
    Entry {
        name: "kit_start_hook_reads_the_pointer_where_it_is_held",
        run: kit_start_hook_reads_the_pointer_where_it_is_held::run,
    },
    Entry {
        name: "kit_task_hears_a_timer_runs_commit",
        run: kit_task_hears_a_timer_runs_commit::run,
    },
    Entry {
        name: "kit_timer_run_waits_behind_the_fence",
        run: kit_timer_run_waits_behind_the_fence::run,
    },
];
