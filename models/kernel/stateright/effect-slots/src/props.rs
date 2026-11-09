//! What S-WORK-07 promises of whose turn it is, read off the order things started in and what's in flight.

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
    !m.at_rest(s) || s.effects.iter().all(|one| matches!(one, Standing::Ended | Standing::NotAsked))
}

pub fn all() -> Vec<Property<EffectSlots>> {
    vec![
        Property::always("at_most_one_effect_is_in_flight_per_record", at_most_one_effect_is_in_flight_per_record),
        Property::always("a_records_effects_start_in_log_order", a_records_effects_start_in_log_order),
        Property::always("a_stuck_call_delays_only_its_own_record", a_stuck_call_delays_only_its_own_record),
        Property::always("at_rest_every_effect_has_ended", at_rest_every_effect_has_ended),
        Property::sometimes("a_child_goes_while_its_parent_is_stuck", |m: &EffectSlots, s: &State| {
            (0..s.effects.len() as u8).filter(|effect| matches!(s.effects[*effect as usize], Standing::InFlight(_))).map(|effect| m.record_of(effect)).collect::<std::collections::BTreeSet<_>>().len() == 2
        }),
        Property::sometimes("a_second_effect_waits_behind_its_records_first", |m: &EffectSlots, s: &State| {
            let flying = (0..s.effects.len() as u8).filter(|effect| matches!(s.effects[*effect as usize], Standing::InFlight(_))).collect::<Vec<_>>();
            flying.iter().any(|one| (0..s.effects.len() as u8).any(|other| other != *one && m.record_of(other) == m.record_of(*one) && s.effects[other as usize] == Standing::Waiting))
        }),
    ]
}
