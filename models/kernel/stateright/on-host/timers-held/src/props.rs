//! Section 5's properties for timers, stated for a fence at the reply (2.2's FENCE row and 5.1's
//! last line: every property that names `store.log[a]` is over `restore(a)`), each with its
//! witness (section 6). L-3 under fairness is in fair.rs. SC-1, SC-3 and the replaced SC-2 belong
//! to the log model, whose steps these are.
//!
//! timers-held adds SC-5t (TM-1): the steps are this model's own copy (../README.md: "the steps
//! stay copied in each model"), so the log model's SC-5r does not guard them, and every property
//! here read only the restore as it now is. SC-5t reads the ghost `confirmed`, set where a reply is
//! released, against every later restore. L-3q reads S-WORK-03's "while at least one node runs"
//! (TM-3).

use crate::model::*;
use stateright::{Model, Property};

/// The armings live after this list, worked out here on its own, so that no property rests on the
/// fold the steps use.
fn armings_live_after(list: &[Record]) -> Vec<(ArmingId, Time)> {
    let mut live = vec![];
    for (position, record) in list.iter().enumerate() {
        if let Move::Replace { arming, .. } | Move::Cancel { arming } | Move::Fire { arming } | Move::GiveUp { arming } = record.action {
            live.retain(|(id, _)| *id != arming);
        }
        if let Move::Arm { due } | Move::Replace { due, .. } = record.action {
            live.push((position as ArmingId, due));
        }
    }
    live
}

/// For a fire or a give-up at this position, the due time its arming holds just before it, inside
/// a Some, or Some(None) if its arming is not live there. For any other move, None.
fn ended_arming_due(list: &[Record], position: usize) -> Option<Option<Time>> {
    match list[position].action {
        Move::Fire { arming } | Move::GiveUp { arming } => {
            Some(armings_live_after(&list[..position]).iter().find(|(id, _)| *id == arming).map(|(_, due)| *due))
        }
        _ => None,
    }
}

/// SC-4 OneFirePerArming, over `restore(a)`: every fire and every give-up applies at a position
/// where its arming is live. So an arming fires once, never after its cancel or replace, and
/// never after its give-up. This holds with no help from dedup.
fn a_fire_applies_once_and_only_while_its_arming_is_live(_: &TimersModel, s: &State) -> bool {
    let list = s.store.restore();
    (0..list.len()).all(|position| ended_arming_due(&list, position) != Some(None))
}

/// S-5 FireNotEarly (a), over `restore(a)`: a fire's stored time is at or after the due time its
/// arming holds in the prefix before it. A give-up too.
fn a_fire_is_never_early_against_stored_time(_: &TimersModel, s: &State) -> bool {
    let list = s.store.restore();
    (0..list.len()).all(|position| ended_arming_due(&list, position).flatten().is_none_or(|due| list[position].at >= due))
}

fn earliest_due(list: &[Record]) -> Option<Time> {
    armings_live_after(list).iter().map(|(_, due)| *due).min()
}

/// OPEN-5, 3.2's `next`: every restored record's `next` is the earliest due time after that move.
fn each_commit_stores_the_next_due_time_after_it(_: &TimersModel, s: &State) -> bool {
    let list = s.store.restore();
    (0..list.len()).all(|position| list[position].next == earliest_due(&list[..=position]))
}

/// OPEN-2, OPEN-5, G-WAKE: a Holder of the current epoch, loaded or not, has its timer row at the
/// earliest due time of what it holds, counting a write it has not yet stored. So a live arming
/// always has a timer, also after a takeover and on an unloaded actor, and a row never goes
/// without a record of why.
fn a_holders_timer_is_the_next_due_time(_: &TimersModel, s: &State) -> bool {
    s.nodes.iter().filter(|x| x.up && x.role == Role::Holder && x.epoch == s.store.epoch).all(|x| {
        let write_not_stored = x.in_flight.as_ref().and_then(|part| match &part.body {
            Body::Write(record) if !s.store.holds(part) => Some(record.next),
            _ => None,
        });
        x.timer == write_not_stored.unwrap_or_else(|| earliest_due(&s.store.restore()))
    })
}

/// L-3 as quiescence (5.3): once no step can change the state, no arming is live. S-WORK-03
/// promises the fire "while at least one node runs", and this model has no Restart, so a state with
/// every node down is excused (TM-3): at a size whose crash budget reaches its node count none runs.
fn at_rest_no_arming_is_live(m: &TimersModel, s: &State) -> bool {
    if armings_live_after(&s.store.restore()).is_empty() || !s.nodes.iter().any(|x| x.up) {
        return true;
    }
    let mut steps = vec![];
    m.actions(s, &mut steps);
    steps.into_iter().any(|step| m.next_state(s, step).is_some_and(|t| t != *s))
}

/// SC-5t (TM-1), S-CLUSTER-05's "a change of holder never loses a confirmed move" and S-WORK-03's
/// "through restarts and failovers", over the ghost of the truth: every write whose reply the recheck
/// released, a fire's commit too, is in every later restore. A takeover that restores from its own
/// memory, not the bucket, fails it; SC-4, S-5a, NX-1, NX-2 and L-3q read only the restore as it is.
fn every_confirmed_write_is_in_every_later_restore(_: &TimersModel, s: &State) -> bool {
    let restored = s.store.restore();
    s.confirmed.iter().all(|r| restored.contains(r))
}

/// The epoch whose area `restore(a)` reads: the highest that starts with a Snap.
fn restored_epoch(s: &State) -> Option<usize> {
    s.store.areas.iter().rposition(|area| area.snap.is_some())
}

/// A state where a repeat of an earlier row would find nothing: a due time in the list has come
/// on a serving holder's clock and no live arming is due, since its arming ended or moved.
fn a_repeat_finds_nothing(s: &State) -> bool {
    s.nodes.iter().filter(|x| serving(x)).any(|x| {
        let an_earlier_row_is_due = x.view.iter().any(|r| matches!(r.action, Move::Arm { due } | Move::Replace { due, .. } if clock(s, x) >= due));
        an_earlier_row_is_due && !fold(&x.view).iter().any(|(_, due)| clock(s, x) >= *due)
    })
}

fn is_fire(record: &Record) -> bool {
    matches!(record.action, Move::Fire { .. })
}

/// The witnesses of section 6, in this model's terms.
fn witnesses() -> Vec<Property<TimersModel>> {
    vec![
        // SC-4, S-5: a replaced holder's fire reaches a dead area, and the restore holds one fire.
        Property::sometimes("W-dead a_replaced_holders_fire_lands_in_a_dead_area", |_, s: &State| {
            let list = s.store.restore();
            list.iter().any(is_fire) && s.store.areas.iter().flat_map(|area| &area.writes).any(|dead| is_fire(dead) && dead.late && !list.contains(dead))
        }),
        // F-T2: a replaced holder's fire is in the restore, unanswered by its holder.
        Property::sometimes("W-late a_replaced_holders_fire_is_restored", |_, s: &State| s.store.restore().iter().any(|r| is_fire(r) && r.late)),
        // The host's at-least-once: a repeat finds its arming ended or moved.
        Property::sometimes("W-copy a_repeated_delivery_would_find_nothing", |_, s: &State| a_repeat_finds_nothing(s)),
        // S-5, G-DUE: a holder's row is due while a live arming is not, so G-DUE has work to do.
        Property::sometimes("W-due a_row_is_due_while_an_arming_is_not", |_, s: &State| {
            s.nodes.iter().filter(|x| serving(x)).any(|x| x.timer.is_some_and(|row| clock(s, x) >= row) && fold(&x.view).iter().any(|(_, due)| clock(s, x) < *due))
        }),
        // S-5: a fire by a node whose clock is behind the other's.
        Property::sometimes("W-behind a_fire_on_a_clock_behind", |_, s: &State| {
            let lowest = s.nodes.iter().map(|x| x.offset).min();
            s.store.restore().iter().any(|r| is_fire(r) && Some(s.nodes[r.by as usize].offset) == lowest)
        }),
        // S-WORK-03: an unloaded actor's timer row comes due; L-3 then says it fires.
        Property::sometimes("W-unload an_unloaded_actors_timer_comes_due", |_, s: &State| {
            s.nodes.iter().any(|x| x.up && x.role == Role::Holder && !x.loaded && x.epoch == s.store.epoch && x.timer.is_some_and(|row| clock(s, x) >= row))
        }),
        // OPEN-5: a new holder fires an arming armed under an earlier epoch.
        Property::sometimes("W-next a_new_holder_fires_an_earlier_epochs_arming", |_, s: &State| {
            let list = s.store.restore();
            list.iter().any(|r| matches!(r.action, Move::Fire { arming } if list[arming as usize].epoch < r.epoch))
        }),
        // A replace moved an arming, and the new arming fired.
        Property::sometimes("W-replace a_replaced_arming_fires_at_its_new_time", |_, s: &State| {
            let list = s.store.restore();
            list.iter().enumerate().any(|(position, r)| {
                matches!(r.action, Move::Replace { .. }) && list[position + 1..].iter().any(|later| matches!(later.action, Move::Fire { arming } if arming as usize == position))
            })
        }),
        // A cancel ended an arming whose due time has come on a serving holder's clock.
        Property::sometimes("W-cancel a_cancel_beats_a_due_timer", |_, s: &State| {
            a_repeat_finds_nothing(s) && s.store.restore().iter().any(|r| matches!(r.action, Move::Cancel { .. }))
        }),
        // SC-5t: a write confirmed under an earlier epoch is in the restore a later owner's Snap started.
        Property::sometimes("W-kept a_confirmed_write_is_restored_after_a_takeover", |_, s: &State| {
            let restored = s.store.restore();
            restored_epoch(s).is_some_and(|e| s.confirmed.iter().any(|r| (r.epoch as usize) < e && restored.contains(r)))
        }),
        // The seam's give-up: recorded in the restore.
        Property::sometimes("W-giveup a_give_up_is_recorded", |_, s: &State| s.store.restore().iter().any(|r| matches!(r.action, Move::GiveUp { .. }))),
    ]
}

pub fn all() -> Vec<Property<TimersModel>> {
    let mut properties = vec![
        Property::always("SC-4 a_fire_applies_once_and_only_while_its_arming_is_live", a_fire_applies_once_and_only_while_its_arming_is_live),
        Property::always("S-5a a_fire_is_never_early_against_stored_time", a_fire_is_never_early_against_stored_time),
        Property::always("NX-1 each_commit_stores_the_next_due_time_after_it", each_commit_stores_the_next_due_time_after_it),
        Property::always("NX-2 a_holders_timer_is_the_next_due_time", a_holders_timer_is_the_next_due_time),
        Property::always("L-3q at_rest_no_arming_is_live", at_rest_no_arming_is_live),
        Property::always("SC-5t every_confirmed_write_is_in_every_later_restore", every_confirmed_write_is_in_every_later_restore),
    ];
    properties.extend(witnesses());
    properties
}
