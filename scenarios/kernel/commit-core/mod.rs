//! One move, one commit (S-COMMIT-01), on the real machine through the simulator.
use crate::Entry;

mod a_fire_commits_its_writes_and_follow_ons;
mod a_fire_is_checked_at_the_position_it_fills;
mod a_fire_is_one_append_of_the_whole_move;
mod a_kernel_commit_holds_its_time_due_and_bundle;
mod a_row_stays_once_written;
mod answers_hold_under_heavy_load;
mod commit_holds_the_whole_move;
mod commit_time_never_goes_back;
mod every_move_is_checked_at_the_position_it_fills;
mod fires;
mod kernel_commit_is_one_append_as_the_platform;
#[allow(clippy::type_complexity)]
pub mod orders;
mod spawned_children_land_in_their_parents_commit;
mod timer_lands_in_the_commit_that_arms_it;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "answers_hold_under_heavy_load",
        run: answers_hold_under_heavy_load::run,
    },
    Entry {
        name: "timer_lands_in_the_commit_that_arms_it",
        run: timer_lands_in_the_commit_that_arms_it::run,
    },
    Entry {
        name: "spawned_children_land_in_their_parents_commit",
        run: spawned_children_land_in_their_parents_commit::run,
    },
    Entry {
        name: "commit_time_never_goes_back",
        run: commit_time_never_goes_back::run,
    },
    Entry {
        name: "commit_holds_the_whole_move",
        run: commit_holds_the_whole_move::run,
    },
    Entry {
        name: "kernel_commit_is_one_append_as_the_platform",
        run: kernel_commit_is_one_append_as_the_platform::run,
    },
    Entry {
        name: "every_move_is_checked_at_the_position_it_fills",
        run: every_move_is_checked_at_the_position_it_fills::run,
    },
    Entry {
        name: "a_fire_is_one_append_of_the_whole_move",
        run: a_fire_is_one_append_of_the_whole_move::run,
    },
    Entry {
        name: "a_fire_commits_its_writes_and_follow_ons",
        run: a_fire_commits_its_writes_and_follow_ons::run,
    },
    Entry {
        name: "a_kernel_commit_holds_its_time_due_and_bundle",
        run: a_kernel_commit_holds_its_time_due_and_bundle::run,
    },
    Entry {
        name: "a_row_stays_once_written",
        run: a_row_stays_once_written::run,
    },
    Entry {
        name: "a_fire_is_checked_at_the_position_it_fills",
        run: a_fire_is_checked_at_the_position_it_fills::run,
    },
];
