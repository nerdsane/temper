//! What S-EVOLVE-02, 03, 10 and 15 promise, read off the record and the one log. The last six are this model's, from the second plant
//! round's CV-1 to CV-5 (`../plant-round-2/RESULTS-2.md`): each reads the log or the versions themselves, never a flag a step sets for
//! the rule it keeps.

use crate::model::*;
use stateright::Property;

type M = ConversionModel;

/// S-EVOLVE-02: after every conversion a record's state is one its version holds, or Quarantine. It never reads as a state no one declared.
fn no_record_stands_where_its_version_says_nothing(_: &M, s: &State) -> bool {
    !matches!(M::as_mapped(s), Conversion::Unmapped)
}

/// Each move's version is the served one at that point, and the record it moved was last written under it. Reading the log, a `Move` under a
/// version with the record's own last row under an older one is the wrong thing.
fn each_move_runs_on_a_record_of_its_own_version(_: &M, s: &State) -> bool {
    let mut under = 0;
    for row in &s.log {
        match row {
            Row::Move { version, .. } => {
                if under != *version {
                    return false;
                }
            }
            Row::Converted { to_version, .. } => under = *to_version,
            Row::Released { version, .. } => under = *version,
            _ => {}
        }
    }
    true
}

/// A record reaches a later version through each converter between, so a conversion steps one version at a time, or stops at Quarantine.
fn each_conversion_goes_one_version_at_a_time(_: &M, s: &State) -> bool {
    s.log.iter().all(|row| match row {
        Row::Converted { from_version, to_version, .. } => *to_version == *from_version + 1,
        _ => true,
    })
}

fn no_deploy_wrote_a_record(_: &M, s: &State) -> bool {
    !s.deploy_wrote
}

fn no_read_wrote(_: &M, s: &State) -> bool {
    !s.read_wrote
}

/// S-EVOLVE-15, read off the log: from a row that quarantined the record to the row that released it, no move, no fire, no intent applied.
fn a_quarantined_record_takes_nothing_but_its_release(_: &M, s: &State) -> bool {
    let mut held = false;
    for row in &s.log {
        match row {
            Row::Converted { to: Status::Quarantined, .. } => held = true,
            Row::Released { .. } => held = false,
            Row::Move { .. } | Row::Fired { .. } | Row::IntentApplied { .. } if held => return false,
            _ => {}
        }
    }
    true
}

/// A release lands on a status the served version holds: version 2 holds no Paid.
fn a_release_lands_in_a_state_of_the_served_version(_: &M, s: &State) -> bool {
    s.log.iter().all(|row| match row {
        Row::Released { to, version } => !(*version == 2 && *to == Status::Paid),
        _ => true,
    })
}

/// A fire logged after a deploy runs under what's served, never under the version that created it.
fn each_fire_runs_under_what_is_served(_: &M, s: &State) -> bool {
    let mut newest = 0;
    for row in &s.log {
        match row {
            Row::Move { version, .. } | Row::Released { version, .. } | Row::IntentApplied { version } => newest = newest.max(*version),
            Row::Converted { to_version, .. } => newest = newest.max(*to_version),
            Row::Fired { version, .. } => {
                if *version < newest {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

/// With nothing left to do on its own, a record that isn't quarantined stands under the served version or a background pass could still
/// bring it, and no pending fire or intent names what its version lacks.
fn at_rest_pending_work_has_reached_the_served_version(m: &M, s: &State) -> bool {
    !m.at_rest(s) || s.status == Status::Quarantined || (s.written_under == M::served(s) && !s.timer_pending && !s.intent_pending)
}

/// CV-1, S-EVOLVE-02: a record strands when "a pending timer or intent names an action the new version lacks", so while the timer is
/// pending, the served version has its action or maps it onto one it has.
fn no_pending_timer_names_an_action_its_version_lacks(_: &M, s: &State) -> bool {
    !s.timer_pending || !matches!(s.deployed[M::served(s) as usize].timer_action, Conversion::Unmapped)
}

/// CV-2, S-EVOLVE-10: a timer or intent created under an earlier version "is handled by the served version as its converter maps it", so a
/// fire or an intent runs on a record its own version last wrote (converted, moved or released), and a fire acts on a status that version
/// declares. Read off the log: the version each row names against the version the rows before it left the record under.
fn each_fire_and_intent_runs_on_a_record_of_its_own_version(_: &M, s: &State) -> bool {
    let mut under = 0;
    for row in &s.log {
        match row {
            Row::Fired { version, on } => {
                if under != *version || !(*on == Status::Quarantined || M::holds(&s.deployed[*version as usize], *on)) {
                    return false;
                }
            }
            Row::IntentApplied { version } => {
                if under != *version {
                    return false;
                }
            }
            Row::Move { version, .. } | Row::Released { version, .. } => under = *version,
            Row::Converted { to_version, .. } => under = *to_version,
            _ => {}
        }
    }
    true
}

/// CV-3, S-EVOLVE-10: a record reaches a later version "only through each later version's converter in turn", so each conversion's status
/// is its own version's converter applied to the status the log last gave the record, Quarantine where that converter sends it there.
fn each_conversion_is_its_versions_converter(_: &M, s: &State) -> bool {
    let mut at = Status::Open;
    for row in &s.log {
        match row {
            Row::Move { to, .. } | Row::Released { to, .. } => at = *to,
            Row::Converted { to_version, to, .. } => {
                let want = match M::one_step(&s.deployed[*to_version as usize], at) {
                    Conversion::To(status) => status,
                    Conversion::Quarantine => Status::Quarantined,
                    Conversion::Unmapped => return false,
                };
                if *to != want {
                    return false;
                }
                at = *to;
            }
            _ => {}
        }
    }
    true
}

/// CV-4, S-EVOLVE-02 and S-IR-01: every state a row writes, by a move, a conversion or a release, is one its version declares, or
/// Quarantine for a conversion that sends the record there. S-EVOLVE-02: "a record strands when after conversion its state is not
/// declared", and since "every move is checked", "stored records are valid states of their version".
fn each_written_state_is_one_its_version_holds(_: &M, s: &State) -> bool {
    s.log.iter().all(|row| match row {
        Row::Move { to, version, .. } | Row::Released { to, version } => M::holds(&s.deployed[*version as usize], *to),
        Row::Converted { to_version, to, .. } => *to == Status::Quarantined || M::holds(&s.deployed[*to_version as usize], *to),
        _ => true,
    })
}

/// CV-5, S-EVOLVE-15: a quarantined record "refuses every intent or message addressed to it ... with a typed reason naming Quarantine", so
/// with nothing left to do on its own, no intent is still waiting on it.
fn at_rest_no_intent_waits_on_a_quarantined_record(m: &M, s: &State) -> bool {
    !m.at_rest(s) || !(s.status == Status::Quarantined && s.intent_pending)
}

/// CV-5, S-EVOLVE-15: "an outcome that arrives for it is journaled and held". The ghost is set where the outcome arrives.
fn each_outcome_for_a_quarantined_record_is_journaled(_: &M, s: &State) -> bool {
    !s.outcome_came_while_quarantined || s.log.contains(&Row::OutcomeHeld)
}

pub fn all() -> Vec<Property<M>> {
    vec![
        Property::always("no_record_stands_where_its_version_says_nothing", no_record_stands_where_its_version_says_nothing),
        Property::always("each_move_runs_on_a_record_of_its_own_version", each_move_runs_on_a_record_of_its_own_version),
        Property::always("each_conversion_goes_one_version_at_a_time", each_conversion_goes_one_version_at_a_time),
        Property::always("no_deploy_wrote_a_record", no_deploy_wrote_a_record),
        Property::always("no_read_wrote", no_read_wrote),
        Property::always("a_quarantined_record_takes_nothing_but_its_release", a_quarantined_record_takes_nothing_but_its_release),
        Property::always("a_release_lands_in_a_state_of_the_served_version", a_release_lands_in_a_state_of_the_served_version),
        Property::always("each_fire_runs_under_what_is_served", each_fire_runs_under_what_is_served),
        Property::always("at_rest_pending_work_has_reached_the_served_version", at_rest_pending_work_has_reached_the_served_version),
        Property::always("no_pending_timer_names_an_action_its_version_lacks", no_pending_timer_names_an_action_its_version_lacks),
        Property::always("each_fire_and_intent_runs_on_a_record_of_its_own_version", each_fire_and_intent_runs_on_a_record_of_its_own_version),
        Property::always("each_conversion_is_its_versions_converter", each_conversion_is_its_versions_converter),
        Property::always("each_written_state_is_one_its_version_holds", each_written_state_is_one_its_version_holds),
        Property::always("at_rest_no_intent_waits_on_a_quarantined_record", at_rest_no_intent_waits_on_a_quarantined_record),
        Property::always("each_outcome_for_a_quarantined_record_is_journaled", each_outcome_for_a_quarantined_record_is_journaled),
        Property::sometimes("a_record_crosses_two_versions", |_: &M, s: &State| {
            s.log.iter().filter(|row| matches!(row, Row::Converted { .. })).count() >= 2
        }),
        Property::sometimes("a_record_goes_to_quarantine", |_: &M, s: &State| s.status == Status::Quarantined),
        Property::sometimes("an_intent_is_refused_naming_quarantine", |_: &M, s: &State| s.log.contains(&Row::IntentRefused)),
        Property::sometimes("an_outcome_is_held", |_: &M, s: &State| s.log.contains(&Row::OutcomeHeld)),
        Property::sometimes("a_quarantined_record_is_released", |_: &M, s: &State| {
            s.log.iter().any(|row| matches!(row, Row::Released { .. }))
        }),
        Property::sometimes("a_read_sees_a_record_as_mapped", |_: &M, s: &State| {
            s.written_under < M::served(s) && matches!(M::as_mapped(s), Conversion::To(status) if status != s.status)
        }),
    ]
}
