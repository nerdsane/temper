//! What an entity group promises, read from each log as it stands and what callers heard, and never from what a rule says.
//! What holds a value is read over every log, never from the registry the steps read.

use crate::model::*;
use stateright::Property;

/// A record the step made is in the log a request naming its id reaches.
fn what_the_step_made_is_reached_by_its_id(m: &EntityGroups, s: &State) -> bool {
    s.logs
        .iter()
        .all(|(actor, log)| log.iter().all(|held| m.actor name encoder(&held.record) == *actor))
}

/// Each record is in one log, so its moves are one order.
fn a_record_is_in_one_log(_: &EntityGroups, s: &State) -> bool {
    let mut seen: Vec<&Record> = s.logs.values().flatten().map(|held| &held.record).collect();
    let before = seen.len();
    seen.sort();
    seen.dedup();
    seen.len() == before
}

/// One log holds one group: a parent and the children its own id makes, and no other root.
fn an_actor_holds_one_group(_: &EntityGroups, s: &State) -> bool {
    s.logs.values().all(|log| log.iter().filter(|held| held.record.0 == Set::Parent).count() <= 1)
}

/// What a parent and a part gave is theirs alone.
fn no_two_makings_give_one_id(_: &EntityGroups, s: &State) -> bool {
    s.made.iter().enumerate().all(|(at, (parent, part, id))| {
        s.made[..at].iter().all(|(other_parent, other_part, other_id)| {
            id != other_id || (parent == other_parent && part == other_part)
        })
    })
}

/// A request or a message naming a record that exists finds it.
fn a_message_lands_where_its_record_is(_: &EntityGroups, s: &State) -> bool {
    !s.missed
}

/// Whoever hears a value is held hears which record holds it, when that one may be read.
fn a_conflict_names_who_holds_the_value(_: &EntityGroups, s: &State) -> bool {
    !s.misnamed
}

/// E-1, S-COMMIT-04: a value of a declared unique key is held by one record, read over every log.
fn a_value_is_held_by_one_record(_: &EntityGroups, s: &State) -> bool {
    let mut values: Vec<u8> = s.logs.values().flatten().filter_map(|held| held.value).collect();
    let before = values.len();
    values.sort();
    values.dedup();
    values.len() == before
}

/// E-2, S-COMMIT-04: a move that would give a value another record already holds is refused as a typed conflict, and "leaves
/// every record untouched".
fn a_move_giving_a_held_value_leaves_every_record_untouched(_: &EntityGroups, s: &State) -> bool {
    !s.gave_a_held_value
}

/// E-3, S-COMMIT-04: "a record exists only once a move of one of its type's declared initial actions commits", so each record a log
/// holds was opened by a caller's first move or made by its parent's spawn.
fn a_record_exists_only_by_its_initial_action(_: &EntityGroups, s: &State) -> bool {
    s.logs.values().flatten().all(|held| match held.record.0 {
        Set::Parent => s.opened.contains(&held.record.1),
        Set::Child => s.made.iter().any(|(_, _, id)| *id == held.record.1),
    })
}

/// EG3-1, S-COMMIT-04: a spawn is its parent's move, and "any other action on an absent id" is refused as not found, so each
/// child was made by a parent a caller had opened. `a_record_exists_only_by_its_initial_action` counts the spawn as the child's
/// initial action whether or not its parent existed.
fn a_child_is_made_only_by_a_parent_that_exists(_: &EntityGroups, s: &State) -> bool {
    s.made.iter().all(|(parent, _, _)| s.opened.contains(parent))
}

/// EG3-2, S-COMMIT-02 ("a refusal writes nothing of its own") and S-COMMIT-04: a request or a landing changes only the record it
/// names. Read by a ghost comparing every other record across the step, so a refused request that moves the group's root, or a
/// group's actor that applies each move to its root, fails here.
fn a_move_changes_only_the_record_it_names(_: &EntityGroups, s: &State) -> bool {
    !s.moved_another
}

/// EG3-3, S-COMMIT-04: a create or spawn onto an id another record holds is refused as a typed conflict and leaves every record
/// untouched. The step is offered here and refused, so a create that restarts its root fails.
fn a_create_onto_a_held_id_leaves_every_record_untouched(_: &EntityGroups, s: &State) -> bool {
    !s.touched_an_existing_id
}

pub fn all() -> Vec<Property<EntityGroups>> {
    vec![
        Property::always("what_the_step_made_is_reached_by_its_id", what_the_step_made_is_reached_by_its_id),
        Property::always("a_record_is_in_one_log", a_record_is_in_one_log),
        Property::always("an_actor_holds_one_group", an_actor_holds_one_group),
        Property::always("no_two_makings_give_one_id", no_two_makings_give_one_id),
        Property::always("a_message_lands_where_its_record_is", a_message_lands_where_its_record_is),
        Property::always("a_conflict_names_who_holds_the_value", a_conflict_names_who_holds_the_value),
        Property::always("a_value_is_held_by_one_record", a_value_is_held_by_one_record),
        Property::always("a_move_giving_a_held_value_leaves_every_record_untouched", a_move_giving_a_held_value_leaves_every_record_untouched),
        Property::always("a_record_exists_only_by_its_initial_action", a_record_exists_only_by_its_initial_action),
        Property::always("a_child_is_made_only_by_a_parent_that_exists", a_child_is_made_only_by_a_parent_that_exists),
        Property::always("a_move_changes_only_the_record_it_names", a_move_changes_only_the_record_it_names),
        Property::always(
            "a_create_onto_a_held_id_leaves_every_record_untouched",
            a_create_onto_a_held_id_leaves_every_record_untouched,
        ),
        Property::sometimes("a_child_moves", |_: &EntityGroups, s: &State| {
            s.logs.values().flatten().any(|held| held.record.0 == Set::Child && held.moves > 0)
        }),
        Property::sometimes("a_root_with_a_dot_has_a_child", |_: &EntityGroups, s: &State| {
            s.made.iter().any(|(parent, _, _)| parent.contains('.'))
        }),
        Property::sometimes("a_conflict_is_named", |_: &EntityGroups, s: &State| s.named),
        Property::sometimes("a_request_on_an_id_nobody_made_is_refused", |_: &EntityGroups, s: &State| s.refused_not_found),
        Property::sometimes("a_create_onto_a_held_id_is_refused", |_: &EntityGroups, s: &State| s.refused_a_held_id),
        Property::sometimes("a_message_to_an_id_nobody_made_is_refused", |_: &EntityGroups, s: &State| {
            s.message_refused_not_found
        }),
        // EG3-4: a parent with two children, so one value given twice inside a group can show.
        Property::sometimes("a_parent_has_two_children", |_: &EntityGroups, s: &State| {
            s.made.iter().any(|(parent, _, id)| s.made.iter().any(|(other, _, other_id)| other == parent && other_id != id))
        }),
    ]
}
