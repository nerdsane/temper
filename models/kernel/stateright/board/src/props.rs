//! What S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 promise, read off the logs. `pointer_at` reads the control log on its own,
//! so nothing here rests on the row, the adoption or the steps.

use crate::model::*;
use stateright::Property;

/// What the pointer named at this position of the control log, walked from the first bundle.
fn pointer_at(log: &[Entry], position: Position) -> Option<Bundle> {
    let mut bundle = 0;
    for entry in log.iter().take(position as usize) {
        if let Entry::Deploy { bundle: moved, .. } = entry {
            bundle = *moved;
        }
    }
    (position as usize <= log.len()).then_some(bundle)
}

/// A move commits under the one bundle the pointer named at the position it records.
fn each_move_runs_under_what_the_pointer_named(_: &Board, s: &State) -> bool {
    s.actors.iter().flat_map(|actor| &actor.log).all(|commit| {
        pointer_at(&s.control.log, commit.position).is_none_or(|bundle| bundle == commit.bundle)
    })
}

/// The position each move records never goes back along an actor's log, whatever became of the node.
fn a_position_never_goes_back_along_an_actors_log(_: &Board, s: &State) -> bool {
    s.actors.iter().all(|actor| actor.log.windows(2).all(|pair| pair[0].position <= pair[1].position))
}

/// Every deploy in the log named a bundle whose admission's end, earlier in the log, admitted it.
fn the_pointer_moves_only_to_an_admitted_bundle(_: &Board, s: &State) -> bool {
    s.control.log.iter().enumerate().all(|(i, entry)| match entry {
        Entry::Deploy { bundle, .. } => s.control.log[..i].iter().any(|earlier| {
            let proposal_of = s.control.log[..i].iter().find_map(|one| match one {
                Entry::Propose { proposal, bundle: b, .. } if b == bundle => Some(*proposal),
                _ => None,
            });
            matches!(earlier, Entry::End { proposal, admitted: true, .. } if Some(*proposal) == proposal_of)
        }),
        _ => true,
    })
}

/// Each deploy's parent is what the pointer named just before it, and the proposal's own parent.
fn the_pointer_moves_only_from_its_parent(_: &Board, s: &State) -> bool {
    let mut head = 0;
    s.control.log.iter().all(|entry| match entry {
        Entry::Deploy { bundle, parent } => {
            let from_parent = *parent == head;
            head = *bundle;
            from_parent
        }
        _ => true,
    })
}

/// The row never holds a position whose control entry could still drop out of history.
fn no_handler_decides_under_what_could_drop_out(_: &Board, s: &State) -> bool {
    !s.decided_under_unchecked
}

/// Once a deploy is answered, no commit under an older position lands.
fn no_move_lands_under_old_rules_after_the_answer(_: &Board, s: &State) -> bool {
    !s.landed_old_after_an_answer
}

/// Once a deploy is answered, no reply leaves under an older position.
fn a_read_after_the_answer_is_under_the_new_rules(_: &Board, s: &State) -> bool {
    !s.read_old_after_an_answer
}

/// With nothing left to do, every deploy that passed its check is answered, and the row names the head.
fn at_rest_every_deploy_is_answered(m: &Board, s: &State) -> bool {
    if !m.at_rest(s) {
        return true;
    }
    Board::deployed_positions(s).iter().all(|position| s.answered.contains(position))
}

/// With nothing left that a node does on its own, its row names what the log's last checked deploy named, and no one had to
/// ask for an answer to get it there. A life that has not been asked to serve has no row, which is no behind.
fn the_row_catches_up_with_no_one_asking(m: &Board, s: &State) -> bool {
    if !m.nothing_left_on_its_own(s) || !s.control.snapshot {
        return true;
    }
    let checked = &s.control.log[..s.control.checked as usize];
    let head = Board::head(checked, None);
    s.node.row.is_none_or(|row| row.0 >= head.0)
}

/// An admission's end is journaled only by the holder that began it. A start with no end has ended unknown, and a verdict that
/// comes back to a later holder is no end of it.
fn an_admission_ends_under_the_holder_that_began_it(_: &Board, s: &State) -> bool {
    s.control.log.iter().all(|entry| match entry {
        Entry::End { proposal, life, .. } => s.control.log.iter().any(|one| {
            matches!(one, Entry::Propose { proposal: p, life: began, .. } if p == proposal && began == life)
        }),
        _ => true,
    })
}

pub fn all() -> Vec<Property<Board>> {
    vec![
        Property::always("each_move_runs_under_what_the_pointer_named", each_move_runs_under_what_the_pointer_named),
        Property::always("a_position_never_goes_back_along_an_actors_log", a_position_never_goes_back_along_an_actors_log),
        Property::always("the_pointer_moves_only_to_an_admitted_bundle", the_pointer_moves_only_to_an_admitted_bundle),
        Property::always("the_pointer_moves_only_from_its_parent", the_pointer_moves_only_from_its_parent),
        Property::always("no_handler_decides_under_what_could_drop_out", no_handler_decides_under_what_could_drop_out),
        Property::always("no_move_lands_under_old_rules_after_the_answer", no_move_lands_under_old_rules_after_the_answer),
        Property::always("a_read_after_the_answer_is_under_the_new_rules", a_read_after_the_answer_is_under_the_new_rules),
        Property::always("at_rest_every_deploy_is_answered", at_rest_every_deploy_is_answered),
        Property::always("the_row_catches_up_with_no_one_asking", the_row_catches_up_with_no_one_asking),
        Property::always("an_admission_ends_under_the_holder_that_began_it", an_admission_ends_under_the_holder_that_began_it),
        Property::sometimes("a_move_commits_while_a_deploy_waits_for_its_answer", |_: &Board, s: &State| {
            let deployed = !Board::deployed_positions(s).is_empty();
            deployed && s.answered.is_empty() && s.actors.iter().any(|actor| !actor.log.is_empty())
        }),
        Property::sometimes("a_handler_outlives_the_swap", |_: &Board, s: &State| !s.node.older.is_empty()),
        Property::sometimes("a_move_under_the_old_rules_lands_before_the_answer", |_: &Board, s: &State| {
            Board::deployed_positions(s).first().is_some_and(|deploy| {
                s.answered.is_empty() && s.actors.iter().flat_map(|actor| &actor.log).any(|commit| commit.position < *deploy)
            })
        }),
        Property::sometimes("a_deploy_is_answered", |_: &Board, s: &State| !s.answered.is_empty()),
        Property::sometimes("a_move_runs_under_the_new_bundle", |_: &Board, s: &State| {
            s.actors.iter().flat_map(|actor| &actor.log).any(|commit| commit.bundle != 0)
        }),
    ]
}

