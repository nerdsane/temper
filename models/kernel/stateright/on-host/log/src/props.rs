//! Section 5's properties these steps can break, stated for a fence at the reply (2.2's FENCE
//! row and 5.1's last line: every property that names `store.log[a]` is over `restore(a)`, and
//! SC-2 and SC-5(a) are replaced by the promise they name), each with its witness (section 6).

use crate::model::*;
use stateright::{Model, Property};
use std::collections::BTreeSet;

/// SC-1 OneHolderPerEpoch. (a) No two nodes are Recovering or Holder under one epoch. (b) Every
/// stored write was sent by the node its epoch was granted to.
fn one_holder_per_epoch(_: &LogModel, s: &State) -> bool {
    let active: Vec<_> = s.nodes.iter().filter(|x| x.up && x.role != Role::Follower).collect();
    let two_share_an_epoch = (0..active.len()).any(|i| active[..i].iter().any(|x| x.epoch == active[i].epoch));
    let writes_by_grantee =
        s.store.areas.iter().flat_map(|area| &area.writes).all(|c| s.grantee[c.epoch as usize] == Some(c.by));
    !two_share_an_epoch && writes_by_grantee
}

/// SC-5, as FENCE's row replaces it: every answered record is in every later restore, and every
/// list a read returned is the start of every later restore. Checked at every state, so at
/// every restore that could run.
fn an_answered_commit_is_in_every_later_restore(_: &LogModel, s: &State) -> bool {
    let restored = s.store.restore();
    s.receipts.iter().all(|c| restored.contains(c)) && s.read_answers.iter().all(|list| restored.starts_with(list))
}

/// SC-2, as FENCE's row replaces it: no restore that follows a later owner's `Snap` holds a
/// record the replaced owner stored after that `Snap`.
fn a_write_stored_after_a_later_snap_is_never_restored(_: &LogModel, s: &State) -> bool {
    s.store.restore().iter().all(|c| c.landed != Landed::AfterALaterSnap)
}

/// SC-3 OneCommitPerMove over `restore(a)`, WINDOW none: no key is restored twice.
fn one_commit_per_key(_: &LogModel, s: &State) -> bool {
    let restored = s.store.restore();
    restored.iter().map(|c| c.key).collect::<BTreeSet<_>>().len() == restored.len()
}

/// S-4 RecoveredBeforeServe: a loaded Holder of the current epoch has loaded everything, so its
/// view is the restore, less only the write it has in flight.
fn a_holder_has_loaded_everything_before_it_serves(_: &LogModel, s: &State) -> bool {
    let restored = s.store.restore();
    s.nodes.iter().filter(|x| x.up && x.role == Role::Holder && x.loaded && x.epoch == s.store.epoch).all(|x| {
        let extra = restored.len().checked_sub(x.view.len());
        let own_write_landed = x.in_flight.as_ref().is_some_and(|part| matches!(part.body, Body::Write(_)));
        restored.starts_with(&x.view) && (extra == Some(0) || (extra == Some(1) && own_write_landed))
    })
}

/// A read returned only after the recheck sees every commit answered before it.
fn a_read_sees_every_earlier_answer(_: &LogModel, s: &State) -> bool {
    !s.stale_read
}

/// X-1: the seam's words, "a replaced holder's work never becomes visible", read as no client ever
/// being told of a write that reached the store after its holder was replaced. Not a promise
/// of the protocol: FENCE's row says such a record is restored. It is kept as the check of those
/// words, and its failure is finding F-L1 in RESULTS.md.
fn no_client_is_told_of_a_write_stored_after_its_holder_was_replaced(_: &LogModel, s: &State) -> bool {
    let late = |c: &Commit| c.landed != Landed::WhileItsEpochWasCurrent;
    !s.receipts.iter().any(late) && !s.read_answers.iter().flatten().any(late)
}

/// L-1 and L-2 as quiescence (5.3): once no step can change the state, some node holds the actor
/// and every key has its receipt, since clients are free to retry and no fault budget is left.
fn at_rest_every_key_has_its_receipt(m: &LogModel, s: &State) -> bool {
    if s.receipts.len() == m.size.keys as usize {
        return true;
    }
    let mut steps = vec![];
    m.actions(s, &mut steps);
    steps.into_iter().any(|step| m.next_state(s, step).is_some_and(|t| t != *s))
}

pub const EXPECTED_TO_FAIL: &[&str] = &["X-1 no_client_is_told_of_a_write_stored_after_its_holder_was_replaced"];

/// The witnesses of section 6, in this model's terms. A property whose witness a run did not reach
/// is labelled vacuous.
fn witnesses() -> Vec<Property<LogModel>> {
    vec![
        // SC-1, S-4: a write stored by a replaced holder, whose reply the recheck then refused.
        Property::sometimes("W-gate replaced_holders_write_refused_at_the_gate", |_, s: &State| s.shown.reply_refused_for_a_stored_write),
        // SC-3: a repeat of a committed key answered by a holder that took over.
        Property::sometimes("W-repeat repeat_reaches_a_holder_that_took_over", |_, s: &State| s.shown.repeat_answered_after_takeover),
        // SC-5: a receipt answered, then a takeover whose owner stored its `Snap`.
        Property::sometimes("W-takeover receipt_answered_then_a_takeover", |_, s: &State| {
            s.receipts.iter().any(|c| s.store.a_later_snap_is_stored(c.epoch))
        }),
        // SC-5: an answered commit outlives an owner that failed before it stored its `Snap`.
        Property::sometimes("W-failed a_failed_successor_leaves_the_answer_in_place", |_, s: &State| {
            let failed_successor = s.store.areas.iter().rposition(|area| area.snap.is_some()).is_some_and(|e| e + 1 < s.store.areas.len());
            failed_successor && s.store.owner.is_some_and(|o| !s.nodes[o as usize].up) && !s.receipts.is_empty()
        }),
        // The replaced SC-2: a late write that a later `Snap` left out for good.
        Property::sometimes("W-dead a_late_write_lands_behind_a_later_snap", |_, s: &State| {
            s.store.areas.iter().flat_map(|area| &area.writes).any(|c| c.landed == Landed::AfterALaterSnap)
        }),
        // X-1's other side: a late write that the next owner restored.
        Property::sometimes("W-late a_late_write_is_restored", |_, s: &State| s.store.restore().iter().any(|c| c.landed == Landed::AfterTheEpochMovedOn)),
        // 4.2: a replaced holder reloads and holds a later owner's list.
        Property::sometimes("W-reload a_replaced_holder_reloads", |_, s: &State| s.shown.replaced_holder_reloaded),
        // 4.9: whose `Snap` counts is settled by epoch. Of two stored `Snap`s with none between them, the later
        // holds a write the earlier owner's history left out, so no one history runs through both: a restore
        // can shrink and then grow again. This is what the proof's `take_over` must allow.
        Property::sometimes("W-regrown a_later_snap_holds_a_write_the_snap_before_it_left_out", |_, s: &State| {
            let stored: Vec<_> = s.store.areas.iter().filter(|area| area.snap.is_some()).collect();
            stored.windows(2).any(|pair| {
                let earlier_history: Vec<Commit> = pair[0].snap.iter().flatten().chain(&pair[0].writes).copied().collect();
                !earlier_history.starts_with(pair[1].snap.as_deref().unwrap_or(&[]))
            })
        }),
        // S-4: a read answered from a list the holder restored.
        Property::sometimes("W-read a_read_after_takeover", |_, s: &State| s.shown.read_after_takeover),
    ]
}

pub fn all() -> Vec<Property<LogModel>> {
    let mut properties = vec![
        Property::always("SC-1 one_holder_per_epoch", one_holder_per_epoch),
        Property::always("SC-5r an_answered_commit_is_in_every_later_restore", an_answered_commit_is_in_every_later_restore),
        Property::always("SC-2r a_write_stored_after_a_later_snap_is_never_restored", a_write_stored_after_a_later_snap_is_never_restored),
        Property::always("SC-3 one_commit_per_key", one_commit_per_key),
        Property::always("S-4 a_holder_has_loaded_everything_before_it_serves", a_holder_has_loaded_everything_before_it_serves),
        Property::always("R-1 a_read_sees_every_earlier_answer", a_read_sees_every_earlier_answer),
        Property::always("L-2q at_rest_every_key_has_its_receipt", at_rest_every_key_has_its_receipt),
        Property::always("X-1 no_client_is_told_of_a_write_stored_after_its_holder_was_replaced", no_client_is_told_of_a_write_stored_after_its_holder_was_replaced),
    ];
    properties.extend(witnesses());
    properties
}
