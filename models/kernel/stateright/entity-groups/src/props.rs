//! What an entity group promises, read from each log as it stands and what callers heard, and never from what a rule says.

use crate::model::*;
use stateright::Property;

/// A record the step made is in the log a request naming its id reaches.
fn what_the_step_made_is_reached_by_its_id(m: &EntityGroups, s: &State) -> bool {
    s.logs
        .iter()
        .all(|(actor, log)| log.iter().all(|held| m.door(&held.record) == *actor))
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

pub fn all() -> Vec<Property<EntityGroups>> {
    vec![
        Property::always("what_the_step_made_is_reached_by_its_id", what_the_step_made_is_reached_by_its_id),
        Property::always("a_record_is_in_one_log", a_record_is_in_one_log),
        Property::always("an_actor_holds_one_group", an_actor_holds_one_group),
        Property::always("no_two_makings_give_one_id", no_two_makings_give_one_id),
        Property::always("a_message_lands_where_its_record_is", a_message_lands_where_its_record_is),
        Property::always("a_conflict_names_who_holds_the_value", a_conflict_names_who_holds_the_value),
        Property::sometimes("a_child_moves", |_: &EntityGroups, s: &State| {
            s.logs.values().flatten().any(|held| held.record.0 == Set::Child && held.moves > 0)
        }),
        Property::sometimes("a_root_with_a_dot_has_a_child", |_: &EntityGroups, s: &State| {
            s.made.iter().any(|(parent, _, _)| parent.contains('.'))
        }),
        Property::sometimes("a_conflict_is_named", |_: &EntityGroups, s: &State| s.named),
    ]
}
