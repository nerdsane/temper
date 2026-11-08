//! The promises, named for what they say, and the witnesses that show each case was reached.
//! Properties read state and ghost state only. A witness that is never reached makes the
//! properties that lean on it vacuous, and main.rs says so.

use crate::model::*;
use stateright::Property;

fn changes_in(list: &[Record]) -> impl Iterator<Item = &Record> {
    list.iter().filter(|record| record.is_change)
}

/// BR-1, its moves, stated over `restore(a)` as FENCE's row asks: no record that landed after the
/// answer under older rules is in what a restore would carry. A move is judged by when it was
/// written, because no reply check or snapshot can show anyone a history without it.
pub fn no_move_written_after_the_answer_under_old_rules_can_commit(model: &BarrierOnHost, state: &State) -> bool {
    (0..model.config.actors).all(|actor| model.next_restore(state, actor).iter().all(|record| !record.late))
}

/// BR-1, its replies (a refusal is one): no reply under older rules passes its check after the answer.
pub fn no_reply_under_old_rules_passes_its_check_after_the_answer(_: &BarrierOnHost, state: &State) -> bool {
    !state.old_rules_reply_passed
}

/// BR-2: a read decided after the answer and answered at all was decided under the change.
pub fn each_read_decided_after_the_answer_uses_the_new_rules(_: &BarrierOnHost, state: &State) -> bool {
    !state.stale_read_answered
}

/// L-7. No state reaches itself (`--check=cycles`), so every run ends, and a run that ends with a
/// change in the control log unanswered is a failure. Crashes are bounded and leave a node to carry on.
pub fn each_change_is_eventually_answered(model: &BarrierOnHost, state: &State) -> bool {
    let list = model.next_restore(state, CONTROL);
    let newest = changes_in(&list).map(|record| record.id).max().unwrap_or(0);
    newest <= state.answered || model.some_step_is_enabled(state)
}

/// BR-0 and SC-5(b): an answer names a change every later restore holds.
pub fn each_answered_change_is_in_every_later_restore(model: &BarrierOnHost, state: &State) -> bool {
    let list = model.next_restore(state, CONTROL);
    state.answered == 0 || changes_in(&list).any(|record| record.id == state.answered)
}

/// The host's fact "every answered write is in every later restore", FENCE's replacement of SC-2.
pub fn each_replied_move_is_in_every_later_restore(model: &BarrierOnHost, state: &State) -> bool {
    let was_replied = |id: &u8| state.replied_ids & (1 << id) != 0;
    (1..state.next_id).filter(was_replied).all(|id| {
        (0..model.config.actors).any(|actor| model.next_restore(state, actor).iter().any(|record| record.id == id))
    })
}

/// P4's cause: nothing a node has adopted, and nothing the pointer names, can drop out of history.
pub fn each_adopted_change_is_in_every_later_restore(model: &BarrierOnHost, state: &State) -> bool {
    let list = model.next_restore(state, CONTROL);
    let is_held = |change: u8| change == 0 || changes_in(&list).any(|record| record.id == change);
    is_held(state.pointer) && state.nodes.iter().all(|node| is_held(node.adopted))
}

/// With settle_fenced_writes, the stricter reading: at the answer no older-rules write that never
/// passed its check is still open in a tail a restore would carry.
pub fn no_unconfirmed_old_write_is_open_after_the_answer(model: &BarrierOnHost, state: &State) -> bool {
    !a_written_unreplied_move_is_open_after_the_answer(model, state)
}

/// The records after the snapshot of the newest epoch that has one: what a restore has not fixed yet.
fn tail_of_restore(state: &State, actor: usize) -> &[Record] {
    let newest = state.actors[actor].areas.iter().rev().find(|area| area.snapshot.is_some());
    newest.map_or(&[], |area| area.records.as_slice())
}

fn landed_records(state: &State, actor: usize) -> impl Iterator<Item = &Record> {
    state.actors[actor].areas.iter().flat_map(|area| area.records.iter())
}

fn every_hold(state: &State) -> impl Iterator<Item = &Hold> {
    state.nodes.iter().flat_map(|node| node.holds.iter().flatten())
}

fn a_late_write_lands_where_no_restore_sees_it(model: &BarrierOnHost, state: &State) -> bool {
    (0..model.config.actors).any(|actor| {
        let carried = model.next_restore(state, actor);
        landed_records(state, actor).any(|record| record.late && !carried.iter().any(|kept| kept.id == record.id))
    })
}

fn a_stale_read_is_decided_after_the_answer(_: &BarrierOnHost, state: &State) -> bool {
    every_hold(state).any(|hold| hold.read.is_some_and(|read| read.stale))
}

fn answered_with_every_node_acked(_: &BarrierOnHost, state: &State) -> bool {
    state.answered_by_acks
}

fn answered_after_a_node_is_taken_over(_: &BarrierOnHost, state: &State) -> bool {
    state.answered_after_takeover
}

/// The case the question asks about, one way: written, never replied, kept.
pub fn a_written_unreplied_move_is_open_after_the_answer(model: &BarrierOnHost, state: &State) -> bool {
    (1..model.config.actors).any(|actor| {
        tail_of_restore(state, actor)
            .iter()
            .any(|record| record.rules < state.answered && state.passed_ids & (1 << record.id) == 0)
    })
}

/// The same case, the other way: written, never replied, dropped by a later snapshot.
fn a_written_unreplied_move_is_dropped(model: &BarrierOnHost, state: &State) -> bool {
    (1..model.config.actors).any(|actor| {
        let carried = model.next_restore(state, actor);
        landed_records(state, actor).any(|record| {
            state.passed_ids & (1 << record.id) == 0 && !carried.iter().any(|kept| kept.id == record.id)
        })
    })
}

/// A stored change no holder could answer: what P4 found nodes adopting.
fn a_stored_change_is_dropped(model: &BarrierOnHost, state: &State) -> bool {
    let carried = model.next_restore(state, CONTROL);
    landed_records(state, CONTROL).any(|record| record.is_change && !carried.iter().any(|kept| kept.id == record.id))
}

/// A check passed before the answer; the reply itself leaves after it. Allowed.
fn a_reply_leaves_after_the_answer_for_older_rules(_: &BarrierOnHost, state: &State) -> bool {
    every_hold(state).any(|hold| {
        hold.passed_move.is_some_and(|record| record.rules < state.answered)
            || hold.passed_read.is_some_and(|read| read.rules < state.answered)
    })
}

/// Every promise and witness that applies to this configuration. A witness not reached makes the
/// promises that lean on it vacuous.
pub fn all(config: &Config) -> Vec<Property<BarrierOnHost>> {
    type Check = fn(&BarrierOnHost, &State) -> bool;
    let promise = |name: &'static str, check: Check| Property::always(name, check);
    let witness = |name: &'static str, check: Check| Property::sometimes(name, check);
    let mut list = vec![
        promise("no_move_written_after_the_answer_under_old_rules_can_commit", no_move_written_after_the_answer_under_old_rules_can_commit),
        promise("no_reply_under_old_rules_passes_its_check_after_the_answer", no_reply_under_old_rules_passes_its_check_after_the_answer),
        promise("each_read_decided_after_the_answer_uses_the_new_rules", each_read_decided_after_the_answer_uses_the_new_rules),
        promise("each_change_is_eventually_answered", each_change_is_eventually_answered),
        promise("each_answered_change_is_in_every_later_restore", each_answered_change_is_in_every_later_restore),
        promise("each_replied_move_is_in_every_later_restore", each_replied_move_is_in_every_later_restore),
        promise("each_adopted_change_is_in_every_later_restore", each_adopted_change_is_in_every_later_restore),
        witness("a_late_write_lands_where_no_restore_sees_it", a_late_write_lands_where_no_restore_sees_it),
        witness("a_stale_read_is_decided_after_the_answer", a_stale_read_is_decided_after_the_answer),
        witness("answered_after_a_node_is_taken_over", answered_after_a_node_is_taken_over),
        witness("a_written_unreplied_move_is_open_after_the_answer", a_written_unreplied_move_is_open_after_the_answer),
        witness("a_written_unreplied_move_is_dropped", a_written_unreplied_move_is_dropped),
        witness("a_stored_change_is_dropped", a_stored_change_is_dropped),
    ];
    if config.settle_fenced_writes {
        list.push(promise("no_unconfirmed_old_write_is_open_after_the_answer", no_unconfirmed_old_write_is_open_after_the_answer));
    }
    if config.design != Design::VersionAtReply {
        list.push(witness("answered_with_every_node_acked", answered_with_every_node_acked));
    }
    if config.slow_reply {
        list.push(witness("a_reply_leaves_after_the_answer_for_older_rules", a_reply_leaves_after_the_answer_for_older_rules));
    }
    list
}
