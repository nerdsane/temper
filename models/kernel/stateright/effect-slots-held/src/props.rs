//! What S-WORK-07 promises of whose turn it is, read off the order things started in and what's in flight. The held copy's five
//! (ES-1 to ES-4 of the second plant round) read what happened: what the log asked, what began, and which life journaled each end.

use crate::model::*;
use stateright::{Model, Property};

fn at_most_one_effect_is_in_flight_per_record(m: &EffectSlots, s: &State) -> bool {
    [Record::Parent, Record::Child].into_iter().all(|record| {
        (0..s.effects.len() as u8).filter(|effect| m.record_of(*effect) == record && matches!(s.effects[*effect as usize], Standing::InFlight(_))).count() <= 1
    })
}

/// Of one record, what was asked first started first.
fn a_records_effects_start_in_log_order(m: &EffectSlots, s: &State) -> bool {
    [Record::Parent, Record::Child].into_iter().all(|record| {
        let mine = |list: &[u8]| list.iter().copied().filter(|effect| m.record_of(*effect) == record).collect::<Vec<_>>();
        let started = mine(&s.started);
        let asked = mine(&s.asked);
        started.iter().zip(asked.iter()).all(|(one, other)| one == other)
    })
}

/// Whatever is in flight on one record, the next effect of another can begin: its own slot is free, and nothing of its own waits ahead of it.
fn a_stuck_call_delays_only_its_own_record(m: &EffectSlots, s: &State) -> bool {
    [Record::Parent, Record::Child].into_iter().all(|record| {
        let flying = (0..s.effects.len() as u8).any(|effect| m.record_of(effect) == record && matches!(s.effects[effect as usize], Standing::InFlight(_)));
        let next = s.asked.iter().copied().find(|effect| m.record_of(*effect) == record && s.effects[*effect as usize] == Standing::Waiting);
        flying || next.is_none_or(|effect| m.next_state(s, Step::Begin(effect)).is_some())
    })
}

/// With nothing left to do, what was asked has ended, whichever holder began it.
fn at_rest_every_effect_has_ended(m: &EffectSlots, s: &State) -> bool {
    !m.at_rest(s) || s.effects.iter().all(|one| one.over() || *one == Standing::NotAsked)
}

/// ES-1. S-WORK-07: "a second effect waiting as a durable intent", and delivery "is at least once": an effect whose outcome is
/// journaled had begun. Read off `started`, what was performed, not off the slot coming free.
fn every_ended_effect_began(_: &EffectSlots, s: &State) -> bool {
    (0..s.effects.len() as u8).all(|effect| !s.effects[effect as usize].over() || s.started.contains(&effect))
}

/// ES-1, at rest. With nothing left to do, every effect a commit asked has its outcome journaled: read off `asked`, the log, so
/// an intent lost back to not asked is read too.
fn at_rest_every_effect_asked_has_ended(m: &EffectSlots, s: &State) -> bool {
    !m.at_rest(s) || s.asked.iter().all(|effect| s.effects[*effect as usize].over())
}

/// ES-2. S-WORK-07: an outside effect is "performed only after its move's commit is confirmed": what began, a commit asked.
fn nothing_begins_before_it_is_asked(_: &EffectSlots, s: &State) -> bool {
    s.started.iter().all(|effect| s.asked.contains(effect))
}

/// ES-3. S-WORK-07: the final outcome "is journaled with the declared move it feeds, so replay folds it and never performs the
/// call again". This model has one attempt per effect, so no effect begins twice.
fn each_effect_begins_at_most_once(_: &EffectSlots, s: &State) -> bool {
    (0..s.effects.len() as u8).all(|effect| s.started.iter().filter(|one| **one == effect).count() <= 1)
}

/// ES-4. S-WORK-07: "a new holder that finds a start with no end journals it unknown". The life that journals an unknown is a
/// later one than the life that began the attempt.
fn only_a_later_holder_journals_unknown(_: &EffectSlots, s: &State) -> bool {
    s.effects.iter().all(|one| !matches!(one, Standing::Unknown { began, by } if by <= began))
}

/// ES-4. S-WORK-07: "only the node that journaled a start sends that attempt, once": an end heard was heard by the life that
/// began the attempt, so a later holder never takes an end it did not send.
fn each_end_is_heard_by_the_life_that_began_it(_: &EffectSlots, s: &State) -> bool {
    s.effects.iter().all(|one| !matches!(one, Standing::Ended { began, by } if by != began))
}

pub fn all() -> Vec<Property<EffectSlots>> {
    vec![
        Property::always("at_most_one_effect_is_in_flight_per_record", at_most_one_effect_is_in_flight_per_record),
        Property::always("a_records_effects_start_in_log_order", a_records_effects_start_in_log_order),
        Property::always("a_stuck_call_delays_only_its_own_record", a_stuck_call_delays_only_its_own_record),
        Property::always("at_rest_every_effect_has_ended", at_rest_every_effect_has_ended),
        Property::always("every_ended_effect_began", every_ended_effect_began),
        Property::always("at_rest_every_effect_asked_has_ended", at_rest_every_effect_asked_has_ended),
        Property::always("nothing_begins_before_it_is_asked", nothing_begins_before_it_is_asked),
        Property::always("each_effect_begins_at_most_once", each_effect_begins_at_most_once),
        Property::always("only_a_later_holder_journals_unknown", only_a_later_holder_journals_unknown),
        Property::always("each_end_is_heard_by_the_life_that_began_it", each_end_is_heard_by_the_life_that_began_it),
        Property::sometimes("a_child_goes_while_its_parent_is_stuck", |m: &EffectSlots, s: &State| {
            (0..s.effects.len() as u8).filter(|effect| matches!(s.effects[*effect as usize], Standing::InFlight(_))).map(|effect| m.record_of(effect)).collect::<std::collections::BTreeSet<_>>().len() == 2
        }),
        Property::sometimes("a_second_effect_waits_behind_its_records_first", |m: &EffectSlots, s: &State| {
            let flying = (0..s.effects.len() as u8).filter(|effect| matches!(s.effects[*effect as usize], Standing::InFlight(_))).collect::<Vec<_>>();
            flying.iter().any(|one| (0..s.effects.len() as u8).any(|other| other != *one && m.record_of(other) == m.record_of(*one) && s.effects[other as usize] == Standing::Waiting))
        }),
        Property::sometimes("a_later_holder_journals_an_unknown", |_: &EffectSlots, s: &State| {
            s.effects.iter().any(|one| matches!(one, Standing::Unknown { .. }))
        }),
    ]
}
