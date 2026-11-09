//! What S-LOG-12 promises of a restore, asked of `restore` at every state. `greatest_cut` works out what that should be by trying every
//! cut, with no loop of moving back, so the two can differ.

use crate::model::*;
use stateright::Property;

/// A cut is whole if nothing it keeps rests on what it doesn't.
fn is_whole(s: &State, cut: &[u8]) -> bool {
    (0..cut.len()).all(|actor| {
        s.logs[actor][..cut[actor] as usize].iter().all(|commit| {
            commit.rests.is_none_or(|rests| rests.at_position < cut[rests.on_actor as usize])
        })
    })
}

/// The whole cut no further on than the copies reach, reaching furthest, by trying each one. Whole cuts are closed under taking each
/// actor's further reach, so there is one that's furthest on every actor.
fn greatest_cut(s: &State, reach: &[u8]) -> Vec<u8> {
    let mut best = vec![0; reach.len()];
    let mut cut = vec![0u8; reach.len()];
    loop {
        if is_whole(s, &cut) {
            for actor in 0..cut.len() {
                best[actor] = best[actor].max(cut[actor]);
            }
        }
        let mut carry = 0;
        loop {
            if carry == cut.len() {
                return best;
            }
            if cut[carry] < reach[carry] {
                cut[carry] += 1;
                break;
            }
            cut[carry] = 0;
            carry += 1;
        }
    }
}

fn no_restored_move_rests_on_what_was_not_restored(m: &RestoreCut, s: &State) -> bool {
    is_whole(s, &m.restore(s))
}

/// A restore keeps every move a whole cut can, from what the copies reached. The copy's own reach is what a real copy holds: its log.
fn a_restore_keeps_all_that_the_move_back_allows(m: &RestoreCut, s: &State) -> bool {
    let reach: Vec<u8> = s.copies.iter().map(|copy| copy.log_to).collect();
    m.restore(s) == greatest_cut(s, &reach)
}

/// A loss of the store costs at most the moves since the last copy: each copy is no older than the stated interval.
fn a_loss_costs_at_most_one_interval_of_moves(m: &RestoreCut, s: &State) -> bool {
    s.copies.iter().all(|copy| s.now - copy.taken_at <= m.size.interval)
}

fn no_restore_brings_back_an_erased_value(m: &RestoreCut, s: &State) -> bool {
    !m.reads_a_sealed_value_back(s)
}

fn the_live_log_only_grows(_: &RestoreCut, s: &State) -> bool {
    !s.live_rewound
}

pub fn all() -> Vec<Property<RestoreCut>> {
    vec![
        Property::always("no_restored_move_rests_on_what_was_not_restored", no_restored_move_rests_on_what_was_not_restored),
        Property::always("a_restore_keeps_all_that_the_move_back_allows", a_restore_keeps_all_that_the_move_back_allows),
        Property::always("a_loss_costs_at_most_one_interval_of_moves", a_loss_costs_at_most_one_interval_of_moves),
        Property::always("no_restore_brings_back_an_erased_value", no_restore_brings_back_an_erased_value),
        Property::always("the_live_log_only_grows", the_live_log_only_grows),
        Property::sometimes("a_restore_moves_an_actor_back", |m: &RestoreCut, s: &State| {
            m.restore(s).iter().zip(s.copies.iter()).any(|(cut, copy)| *cut < copy.log_to)
        }),
        Property::sometimes("a_chain_of_move_backs_crosses_three_actors", |m: &RestoreCut, s: &State| {
            m.restore(s).iter().zip(s.copies.iter()).filter(|(cut, copy)| **cut < copy.log_to).count() >= 2
        }),
        Property::sometimes("a_restore_holds_a_move_past_its_snapshot", |m: &RestoreCut, s: &State| {
            m.restore(s).iter().zip(s.copies.iter()).any(|(cut, copy)| *cut > copy.snapshot_to)
        }),
        Property::sometimes("the_copies_are_not_one_moment", |_: &RestoreCut, s: &State| {
            s.copies.iter().map(|copy| copy.taken_at).min() != s.copies.iter().map(|copy| copy.taken_at).max()
        }),
    ]
}
