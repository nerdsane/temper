//! The promises, named for what they say, and the witnesses that show each case was reached. Properties read state and
//! ghost state only. A witness never reached leaves the promises that lean on it vacuous, and the run's label says so.

use crate::model::*;
use stateright::Property;

fn changes_in(list: &[Record]) -> impl Iterator<Item = &Record> {
    list.iter().filter(|record| record.is_change)
}

/// S-POLICY-04 and S-CLUSTER-01 for moves, stated over `restore(a)`: no record that landed after the answer under older
/// rules is in what a restore would carry. A move is judged by when it was written, because no reply check or snapshot
/// can show anyone a history without it (FOR-SESH item 72's reading).
fn no_move_written_after_the_answer_under_old_rules_can_commit(model: &Barrier, state: &State) -> bool {
    (0..model.size.actors).all(|actor| Barrier::restore(state, actor).iter().all(|record| !record.late))
}

/// No reply under older rules, a refusal or a task's included, passes its check after the answer.
fn no_reply_under_old_rules_passes_its_check_after_the_answer(_: &Barrier, state: &State) -> bool {
    !state.old_rules_reply_passed
}

/// S-POLICY-04 for reads: a reply decided after the answer, a handler's or a task's, and given at all, was decided
/// under the change.
fn each_read_decided_after_the_answer_uses_the_new_rules(_: &Barrier, state: &State) -> bool {
    !state.stale_read_answered
}

/// No state reaches itself (the `cycles` command), so every run ends, and a run that ends with a change in the control
/// log unanswered is a failure. Crashes are bounded and leave a life to carry on.
fn each_change_is_eventually_answered(model: &Barrier, state: &State) -> bool {
    let list = Barrier::restore(state, CONTROL);
    let newest = changes_in(&list).map(|record| record.id).max().unwrap_or(0);
    newest <= state.answered || model.some_step_is_enabled(state)
}

/// An answer names a change every later restore holds.
fn each_answered_change_is_in_every_later_restore(_: &Barrier, state: &State) -> bool {
    let list = Barrier::restore(state, CONTROL);
    state.answered == 0 || changes_in(&list).any(|record| record.id == state.answered)
}

/// The host's fact: every answered write is in every later restore.
fn each_replied_move_is_in_every_later_restore(model: &Barrier, state: &State) -> bool {
    let was_replied = |id: &u8| state.replied_ids & (1 << id) != 0;
    (1..state.next_id).filter(was_replied).all(|id| {
        (0..model.size.actors).any(|actor| Barrier::restore(state, actor).iter().any(|record| record.id == id))
    })
}

/// S-POLICY-04's "nothing takes effect before its commit": the pointer, and every change a node decides under, is in
/// every later restore. `../barrier-on-host` calls this "adopted kept", P4's cause.
fn nothing_takes_effect_before_its_commit(_: &Barrier, state: &State) -> bool {
    let list = Barrier::restore(state, CONTROL);
    let is_held = |change: u8| change == 0 || changes_in(&list).any(|record| record.id == change);
    is_held(state.pointer) && state.nodes.iter().all(|node| is_held(node.adopted))
}

fn tail_of_restore(state: &State, actor: usize) -> &[Record] {
    let newest = state.actors[actor]
        .areas
        .iter()
        .rev()
        .find(|area| area.snapshot.is_some());
    newest.map_or(&[], |area| area.records.as_slice())
}

fn landed_records(state: &State, actor: usize) -> impl Iterator<Item = &Record> {
    state.actors[actor].areas.iter().flat_map(|area| area.records.iter())
}

fn every_hold(state: &State) -> impl Iterator<Item = &Hold> {
    state.nodes.iter().flat_map(|node| node.holds.iter().flatten())
}

fn a_late_write_lands_where_no_restore_sees_it(model: &Barrier, state: &State) -> bool {
    (0..model.size.actors).any(|actor| {
        let carried = Barrier::restore(state, actor);
        landed_records(state, actor).any(|record| record.late && !carried.iter().any(|kept| kept.id == record.id))
    })
}

fn a_stale_read_is_decided_after_the_answer(_: &Barrier, state: &State) -> bool {
    every_hold(state).any(|hold| {
        hold.read.is_some_and(|read| read.stale)
            || hold
                .running
                .is_some_and(|running| running.doing == Doing::Read && running.stale)
    })
}

fn a_stale_task_reply_is_decided_after_the_answer(_: &Barrier, state: &State) -> bool {
    every_hold(state).any(|hold| hold.task.is_some_and(|task| task.stale))
}

/// A handler started under rules older than what its node has adopted since is still running.
fn a_handler_runs_across_its_nodes_adoption(_: &Barrier, state: &State) -> bool {
    state.nodes.iter().any(|node| {
        node.holds
            .iter()
            .flatten()
            .any(|hold| hold.running.is_some_and(|running| running.rules < node.adopted))
    })
}

/// BA-1: a handler of a fenced activation, started under rules older than what its node has adopted since, is still
/// running, with its node up. This is the state `the_ack_waits_for_fenced_handlers` holds the ack in.
fn a_fenced_handler_runs_across_its_nodes_adoption(_: &Barrier, state: &State) -> bool {
    state.nodes.iter().any(|node| {
        node.up
            && node
                .orphaned
                .iter()
                .any(|upload| matches!(upload.what, Written::Record(record) if record.rules < node.adopted))
    })
}

/// A life that started after the holder read its list, and so is not on it.
fn a_life_starts_after_the_list(_: &Barrier, state: &State) -> bool {
    every_hold(state).filter_map(|hold| hold.listed).any(|mask| {
        state
            .nodes
            .iter()
            .enumerate()
            .any(|(index, node)| node.started && mask & (1 << index) == 0)
    })
}

fn answered_with_every_listed_life_acked(_: &Barrier, state: &State) -> bool {
    state.answered_by_acks
}

fn answered_after_a_node_is_taken_over(_: &Barrier, state: &State) -> bool {
    state.answered_after_takeover
}

/// Written, never replied, kept: open after the answer.
fn a_written_unreplied_move_is_open_after_the_answer(model: &Barrier, state: &State) -> bool {
    (1..model.size.actors).any(|actor| {
        tail_of_restore(state, actor)
            .iter()
            .any(|record| record.rules < state.answered && state.passed_ids & (1 << record.id) == 0)
    })
}

/// Written, never replied, dropped by a later snapshot.
fn a_written_unreplied_move_is_dropped(model: &Barrier, state: &State) -> bool {
    (1..model.size.actors).any(|actor| {
        let carried = Barrier::restore(state, actor);
        landed_records(state, actor)
            .any(|record| state.passed_ids & (1 << record.id) == 0 && !carried.iter().any(|kept| kept.id == record.id))
    })
}

/// A stored change no holder could answer: what P4 found nodes adopting.
fn a_stored_change_is_dropped(_: &Barrier, state: &State) -> bool {
    let carried = Barrier::restore(state, CONTROL);
    landed_records(state, CONTROL).any(|record| record.is_change && !carried.iter().any(|kept| kept.id == record.id))
}

/// A check passed before the answer; the reply itself leaves after it. Allowed.
fn a_reply_leaves_after_the_answer_for_older_rules(_: &Barrier, state: &State) -> bool {
    every_hold(state).any(|hold| {
        hold.passed_move.is_some_and(|record| record.rules < state.answered)
            || hold.passed_read.is_some_and(|read| read.rules < state.answered)
            || hold.passed_task.is_some_and(|task| task.rules < state.answered)
    })
}

/// Every promise and witness that applies to this size.
pub fn all(model: &Barrier) -> Vec<Property<Barrier>> {
    type Check = fn(&Barrier, &State) -> bool;
    let promise = |name: &'static str, check: Check| Property::always(name, check);
    let witness = |name: &'static str, check: Check| Property::sometimes(name, check);
    let size = &model.size;
    let mut list = vec![
        promise(
            "no_move_written_after_the_answer_under_old_rules_can_commit",
            no_move_written_after_the_answer_under_old_rules_can_commit,
        ),
        promise(
            "no_reply_under_old_rules_passes_its_check_after_the_answer",
            no_reply_under_old_rules_passes_its_check_after_the_answer,
        ),
        promise(
            "each_read_decided_after_the_answer_uses_the_new_rules",
            each_read_decided_after_the_answer_uses_the_new_rules,
        ),
        promise("each_change_is_eventually_answered", each_change_is_eventually_answered),
        promise(
            "each_answered_change_is_in_every_later_restore",
            each_answered_change_is_in_every_later_restore,
        ),
        promise(
            "each_replied_move_is_in_every_later_restore",
            each_replied_move_is_in_every_later_restore,
        ),
        promise(
            "nothing_takes_effect_before_its_commit",
            nothing_takes_effect_before_its_commit,
        ),
        witness(
            "a_late_write_lands_where_no_restore_sees_it",
            a_late_write_lands_where_no_restore_sees_it,
        ),
        witness(
            "a_handler_runs_across_its_nodes_adoption",
            a_handler_runs_across_its_nodes_adoption,
        ),
        witness(
            "answered_after_a_node_is_taken_over",
            answered_after_a_node_is_taken_over,
        ),
        witness(
            "answered_with_every_listed_life_acked",
            answered_with_every_listed_life_acked,
        ),
        witness("a_stored_change_is_dropped", a_stored_change_is_dropped),
    ];
    if size.reads > 0 {
        list.push(witness(
            "a_stale_read_is_decided_after_the_answer",
            a_stale_read_is_decided_after_the_answer,
        ));
    }
    if size.tasks > 0 {
        list.push(witness(
            "a_stale_task_reply_is_decided_after_the_answer",
            a_stale_task_reply_is_decided_after_the_answer,
        ));
    }
    if size.moves > 0 {
        list.push(witness(
            "a_written_unreplied_move_is_open_after_the_answer",
            a_written_unreplied_move_is_open_after_the_answer,
        ));
        list.push(witness(
            "a_written_unreplied_move_is_dropped",
            a_written_unreplied_move_is_dropped,
        ));
        list.push(witness(
            "a_fenced_handler_runs_across_its_nodes_adoption",
            a_fenced_handler_runs_across_its_nodes_adoption,
        ));
    }
    if size.spares > 0 {
        list.push(witness("a_life_starts_after_the_list", a_life_starts_after_the_list));
    }
    if size.slow_reply {
        list.push(witness(
            "a_reply_leaves_after_the_answer_for_older_rules",
            a_reply_leaves_after_the_answer_for_older_rules,
        ));
    }
    list
}
