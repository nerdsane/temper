//! What S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 promise, read off the logs. `pointer_at` reads the control log on its own,
//! so nothing here rests on the row, the adoption or the steps. "No gap" is read through `next_state`, as `at_rest` is: it is
//! about what can happen next, not what has.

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

/// S-EVOLVE-03 ("stops no new move", "reads and moves continue across the deploy with no gap") and S-VERIFY-02 ("serves its
/// old hash with no gap while admission runs and across the flip"): while a deploy that landed waits for its answer, a handler
/// starts on any actor this life has its first snapshot of, once the node has a row and work is left to start (plant-round-2's
/// B-2). A life with no row yet waits for its first read, which is S-CLUSTER-02's and no gap of the deploy's.
fn no_gap_while_a_deploy_waits_for_its_answer(m: &Board, s: &State) -> bool {
    let work_left = s.moves < m.size.moves || s.reads < m.size.reads;
    if !Board::a_deploy_waits(s) || s.node.row.is_none() || !work_left {
        return true;
    }
    (0..m.size.actors).all(|actor| !s.actors[actor as usize].snapshot || m.a_handler_can_start(s, actor))
}

/// Plant round 4, S-VERIFY-02 ("serves its old hash with no gap while admission runs"), the half `no_gap_while_a_deploy_waits_
/// for_its_answer` doesn't read: while one of this life's proposals has an admission start with no end, read off the control
/// log, a handler starts on any actor this life has its first snapshot of, once the node has a row and work is left to start.
/// A lock from an admission's start to its end removes only orders of steps, not states, so no other property sees it.
fn no_gap_while_an_admission_runs(m: &Board, s: &State) -> bool {
    let entries: Vec<&Entry> = s.control.log.iter().chain(s.control.tail.iter()).collect();
    let runs = entries.iter().any(|entry| match entry {
        Entry::Propose { proposal, life, .. } if *life == s.node.life => {
            !entries.iter().any(|other| matches!(other, Entry::End { proposal: p, .. } if p == proposal))
        }
        _ => false,
    });
    let work_left = s.moves < m.size.moves || s.reads < m.size.reads;
    if !runs || s.node.row.is_none() || !work_left {
        return true;
    }
    (0..m.size.actors).all(|actor| !s.actors[actor as usize].snapshot || m.a_handler_can_start(s, actor))
}

/// Plant round 4, S-LOG-02 ("the runtime has confirmed, after that write, that the holder still owns the actor") and section 0
/// (a reply leaves only if "an ownership check begun after that" finds the holder still owns it): no control entry passes a
/// reply check before its write has landed. `no_handler_decides_under_what_could_drop_out` reads the count of what passed, so a
/// check that counts an entry still on its way passes it with that count; this reads the count against the log.
fn a_reply_check_passes_only_what_has_landed(_: &Board, s: &State) -> bool {
    s.control.checked as usize <= s.control.log.len()
}

/// S-LOG-02, and the drain of S-CLUSTER-01 and S-VERIFY-02: a move's reply says its write is durable, so it leaves only once
/// that write has landed.
fn no_move_replies_before_its_write_has_landed(_: &Board, s: &State) -> bool {
    !s.replied_before_its_write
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

/// BH-R3-1, S-VERIFY-02 (a refused admission ends in a typed outcome), S-VERIFY-08 (a rejection is final for that proposal) and
/// S-WORK-07 (a start has one end): each deploy in the control log follows its proposal's first end, and that end admitted it.
/// `the_pointer_moves_only_to_an_admitted_bundle` asks only that some end before the deploy admitted it, so a proposal refused
/// and then ended again as admitted passes that one, not this.
fn a_deploy_follows_the_first_end_of_its_proposal(_: &Board, s: &State) -> bool {
    s.control.log.iter().enumerate().all(|(i, entry)| match entry {
        Entry::Deploy { bundle, .. } => {
            let before = &s.control.log[..i];
            let proposal = before.iter().find_map(|one| match one {
                Entry::Propose { proposal, bundle: b, .. } if b == bundle => Some(*proposal),
                _ => None,
            });
            let first_end = before.iter().find_map(|one| match one {
                Entry::End { proposal: p, admitted, .. } if Some(*p) == proposal => Some(*admitted),
                _ => None,
            });
            first_end == Some(true)
        }
        _ => true,
    })
}

/// BH-R3-1, S-WORK-07: an admission's end is journaled once. No proposal has two ends in the control log, whatever they say.
fn a_proposal_ends_once(_: &Board, s: &State) -> bool {
    let ends = |proposal: u8| {
        s.control.log.iter().filter(|entry| matches!(entry, Entry::End { proposal: p, .. } if *p == proposal)).count()
    };
    s.control.log.iter().all(|entry| match entry {
        Entry::End { proposal, .. } => ends(*proposal) == 1,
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
        Property::always("no_gap_while_a_deploy_waits_for_its_answer", no_gap_while_a_deploy_waits_for_its_answer),
        Property::always("no_move_replies_before_its_write_has_landed", no_move_replies_before_its_write_has_landed),
        Property::always("a_deploy_follows_the_first_end_of_its_proposal", a_deploy_follows_the_first_end_of_its_proposal),
        Property::always("a_proposal_ends_once", a_proposal_ends_once),
        Property::always("no_gap_while_an_admission_runs", no_gap_while_an_admission_runs),
        Property::always("a_reply_check_passes_only_what_has_landed", a_reply_check_passes_only_what_has_landed),
        Property::sometimes("a_move_commits_while_a_deploy_waits_for_its_answer", |_: &Board, s: &State| {
            let deployed = !Board::deployed_positions(s).is_empty();
            deployed && s.answered.is_empty() && s.actors.iter().any(|actor| !actor.log.is_empty())
        }),
        Property::sometimes("a_handler_starts_while_a_deploy_waits_for_its_answer", |m: &Board, s: &State| {
            Board::a_deploy_waits(s) && (0..m.size.actors).any(|actor| m.a_handler_can_start(s, actor))
        }),
        // B-1's case: a late write of a life two or more back, behind a later life's stored snapshot, with this life's not yet
        // stored. `board` lands it here, and the restore of section 0 never holds it.
        Property::sometimes("a_late_write_waits_behind_a_later_lifes_snapshot", |_: &Board, s: &State| {
            let behind = |life: u8, by: Option<u8>| by.is_some_and(|by| life < by && by < s.node.life);
            s.actors.iter().any(|actor| actor.late.iter().any(|(_, life, _)| behind(*life, actor.stored_by)))
                || s.control.late.iter().any(|(_, life, _)| behind(*life, s.control.stored_by))
        }),
        // The other half of B-1: a restart with nothing on its way keeps an older life's late control entry, which `board`'s
        // `Restart` dropped.
        Property::sometimes("a_late_control_entry_outlives_the_next_restart", |_: &Board, s: &State| {
            s.control.late.iter().any(|(_, life, _)| *life + 1 < s.node.life)
        }),
        Property::sometimes("a_handler_outlives_the_swap", |_: &Board, s: &State| !s.node.older.is_empty()),
        Property::sometimes("a_move_under_the_old_rules_lands_before_the_answer", |_: &Board, s: &State| {
            Board::deployed_positions(s).first().is_some_and(|deploy| {
                s.answered.is_empty() && s.actors.iter().flat_map(|actor| &actor.log).any(|commit| commit.position < *deploy)
            })
        }),
        Property::sometimes("a_deploy_is_answered", |_: &Board, s: &State| !s.answered.is_empty()),
        // Option B's cases. An older life's write lands in a later life, before that life's answer, by the clock alone.
        Property::sometimes("an_older_lifes_write_lands_in_a_later_life", |_: &Board, s: &State| s.an_older_lifes_write_landed),
        // The fence holds an answer back: the barrier has everything else, and the clock is short of the fence.
        Property::sometimes("the_fence_holds_an_answer_back", |_: &Board, s: &State| {
            !s.node.older_life_settled && s.node.adopted.is_some() && s.node.older.is_empty() && s.now < s.node.fence_until
        }),
        // A clean end costs nothing: the life after it answers a deploy with no tick passed since it began.
        Property::sometimes("a_life_after_a_clean_end_answers_at_once", |_: &Board, s: &State| {
            s.node.began_clean && s.node.passed.is_some() && s.now == s.node.began_at
        }),
        Property::sometimes("a_move_runs_under_the_new_bundle", |_: &Board, s: &State| {
            s.actors.iter().flat_map(|actor| &actor.log).any(|commit| commit.bundle != 0)
        }),
    ]
}

