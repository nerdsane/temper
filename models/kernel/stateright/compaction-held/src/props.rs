//! What S-LOG-10 promises, read off `truth` and what the bucket holds, never off what the holder believes it holds.

use crate::model::*;
use stateright::Property;

/// State: every confirmed move is in the log or under the snapshot the bucket holds, so the fold misses nothing.
fn every_confirmed_move_reads_from_the_log_or_a_snapshot(_: &Compaction, s: &State) -> bool {
    s.compacted_to <= s.snapshot_stored_to || s.truth.is_empty()
}

/// History: a move inside the window reads from the log, since the columnar copy is read only by the operator's tool.
fn a_move_in_the_window_reads_from_the_log(_: &Compaction, s: &State) -> bool {
    !s.history_read_nothing
}

/// What has left the log is in the sealed columnar copy, for the operator's long-term audit (C-1: the copy the bucket holds, not the one
/// the holder counts).
fn the_columnar_copy_holds_what_left_the_log(_: &Compaction, s: &State) -> bool {
    s.compacted_to <= s.columnar_sealed_to
}

/// A repeat inside the window finds its first receipt, in the log or the index a snapshot kept.
fn a_repeat_in_the_window_gets_its_first_receipt(_: &Compaction, s: &State) -> bool {
    !s.second_commit_in_the_window
}

/// S-COMMIT-03: past the window "a repeat is treated as new" (C-2). No repeat past it is answered from its first receipt.
fn a_repeat_past_the_window_is_treated_as_new(_: &Compaction, s: &State) -> bool {
    !s.answered_past_the_window
}

/// S-LOG-10: "compaction runs when an actor next loads" (C-3). A load leaves in the log no entry the stored snapshot covers, the sealed
/// copy holds and the window has passed.
fn a_load_compacts_what_may_go(_: &Compaction, s: &State) -> bool {
    !s.a_load_left_what_may_go
}

/// With nothing left it does on its own, no entry stays in the log past its window: the wake-up behind the oldest brought it back.
fn at_rest_nothing_outlasts_the_window_in_the_log(m: &Compaction, s: &State) -> bool {
    !m.at_rest(s) || s.truth[s.compacted_to as usize..].iter().all(|entry| s.now < entry.at + m.size.window)
}

pub fn all() -> Vec<Property<Compaction>> {
    vec![
        Property::always("every_confirmed_move_reads_from_the_log_or_a_snapshot", every_confirmed_move_reads_from_the_log_or_a_snapshot),
        Property::always("a_move_in_the_window_reads_from_the_log", a_move_in_the_window_reads_from_the_log),
        Property::always("the_columnar_copy_holds_what_left_the_log", the_columnar_copy_holds_what_left_the_log),
        Property::always("a_repeat_in_the_window_gets_its_first_receipt", a_repeat_in_the_window_gets_its_first_receipt),
        Property::always("a_repeat_past_the_window_is_treated_as_new", a_repeat_past_the_window_is_treated_as_new),
        Property::always("a_load_compacts_what_may_go", a_load_compacts_what_may_go),
        Property::always("at_rest_nothing_outlasts_the_window_in_the_log", at_rest_nothing_outlasts_the_window_in_the_log),
        Property::sometimes("an_entry_goes_behind_both", |_: &Compaction, s: &State| s.compacted_to > 0),
        Property::sometimes("a_crash_loses_a_snapshot_on_its_way", |_: &Compaction, s: &State| {
            s.crashes > 0 && s.snapshot_stored_to == 0 && !s.truth.is_empty()
        }),
        // A repeat past the window that was decided as new: before the second round this witness read no repeat (C-2).
        Property::sometimes("a_repeat_past_the_window_is_new", |_: &Compaction, s: &State| s.taken_as_new),
        Property::sometimes("a_repeat_is_answered_from_the_index_of_a_snapshot", |m: &Compaction, s: &State| {
            (0..s.snapshot_to).any(|key| m.answers_repeat(s, key).is_some())
        }),
        Property::sometimes("a_load_compacts", |_: &Compaction, s: &State| s.a_load_compacted),
    ]
}
