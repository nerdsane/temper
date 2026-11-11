//! What S-READ-08 promises of bytes and the moves that name them, read off the store, the log and the ghosts, never off a rule.

use crate::model::*;
use stateright::Property;

fn a_commit_names_only_bytes_the_store_has(_: &Upload, s: &State) -> bool {
    !s.named_nothing
}

/// U-1, L2-012: "a caller's claimed hash or content type is never used". Each commit names the bytes its own upload stored.
fn a_commit_names_the_bytes_its_upload_stored(_: &Upload, s: &State) -> bool {
    !s.named_other_bytes
}

/// What once stood under a name stays there. A move's copy is the one that lasts.
fn named_bytes_stay_readable(_: &Upload, s: &State) -> bool {
    s.ever_named.iter().all(|hash| s.named.contains(hash))
}

/// Bytes stand under a name only if a commit named them.
fn what_stands_under_a_name_has_a_commit(_: &Upload, s: &State) -> bool {
    s.named.iter().all(|hash| s.log.iter().any(|commit| commit.hash == *hash))
}

fn at_most_one_sweep_a_window(_: &Upload, s: &State) -> bool {
    !s.swept_early
}

/// Plant round 4, S-READ-08 ("asks each old object's actor ... and keeps the object if one does or if the actor doesn't
/// answer") and S-TENANT-05 (a failure "never stops, blocks or delays serving any other actor"), read through `next_state`:
/// while a sweep is due and not paused, it can run, and it takes each object past its window whose actor answers and whose
/// actor's log names nothing of it. `unnamed_bytes_do_not_stay_for_good` reads only at rest, which a failed actor never is, and
/// not just after a sweep, so a sweep that stops at the first actor that doesn't answer, leaving other actors' old bytes for a
/// later window, passes it and fails this. What the actor's log names is read here, not from the sweep's own rule.
fn a_sweep_takes_each_old_object_its_actor_lets_go(m: &Upload, s: &State) -> bool {
    let due = s.last_sweep.is_none_or(|last| s.now >= last + m.size.window);
    if !due || m.pauses(s) {
        return true;
    }
    let named_by_its_actor = |one: &Unnamed| s.log.iter().any(|commit| commit.record == one.record && commit.hash == one.hash);
    let lets_go: Vec<&Unnamed> = s
        .unnamed
        .iter()
        .filter(|one| s.now >= one.uploaded + m.size.window && !s.failed[one.record as usize] && !named_by_its_actor(one))
        .collect();
    lets_go.is_empty()
        || <Upload as stateright::Model>::next_state(m, s, Step::Sweep)
            .is_some_and(|after| lets_go.iter().all(|one| !after.unnamed.contains(*one)))
}

/// UR3-1 (plant round 3), S-READ-08: the sweep runs "at most once per window", read off a ghost of when each sweep ran, set in
/// `next_state` from the clock. `at_most_one_sweep_a_window` reads `swept_early`, which the sweep's step sets from the same
/// `last_sweep` its guard reads, so a sweep that keeps that time wrong (its cutoff, say) passes it and fails this.
fn no_two_sweeps_in_one_window(_: &Upload, s: &State) -> bool {
    !s.two_sweeps_in_a_window
}

fn bytes_no_commit_names_are_never_read(_: &Upload, s: &State) -> bool {
    !s.gave_unnamed_bytes
}

/// A commit whose bytes the store still has can be read, wherever they stand.
fn a_committed_upload_can_be_read(m: &Upload, s: &State) -> bool {
    s.log.iter().all(|commit| !Upload::has_bytes(s, commit.record, commit.hash) || m.read_finds(s, commit.hash))
}

/// A key's commits on one actor are one: any second try under it there is a repeat or a conflict, and neither is a commit.
fn one_key_names_one_thing(_: &Upload, s: &State) -> bool {
    s.log
        .iter()
        .enumerate()
        .all(|(i, commit)| s.log[..i].iter().all(|earlier| earlier.key != commit.key || earlier.record != commit.record))
}

/// U-3, S-COMMIT-03: "a key is scoped to that actor, so a key reused on a record of another actor is a different write there".
fn a_key_reused_on_another_actor_is_a_different_write(_: &Upload, s: &State) -> bool {
    !s.refused_for_another_actors_key
}

/// Bytes no commit names don't stay for good: at rest, past the window, the unnamed prefix holds nothing unnamed by a commit
/// that has outlasted it. The sweep is enabled at every state past its window, so a run that ends has swept. A pause still
/// running at rest is the pause with a window's, whose window past a release the size's last tick cuts off.
fn unnamed_bytes_do_not_stay_for_good(m: &Upload, s: &State) -> bool {
    let a_sweep_is_due = s.last_sweep.is_none_or(|last| s.now >= last + m.size.window);
    !m.at_rest(s) || !a_sweep_is_due || m.pauses(s) || s.unnamed.iter().all(|one| s.now < one.uploaded + m.size.window)
}

/// F-1, now that a sweep is chosen: no sweep takes the last copy of bytes a committed move names. `../upload` pins this failing
/// as `x_a_committed_uploads_bytes_are_never_swept`, which read every loss; this reads the sweep's alone (U-2).
fn a_committed_uploads_bytes_are_never_swept(_: &Upload, s: &State) -> bool {
    !s.swept_committed
}

/// U-2: no other step takes them either, a move to the name that loses its copy among them.
fn no_other_step_loses_a_committed_uploads_bytes(_: &Upload, s: &State) -> bool {
    !s.lost_otherwise
}

/// U-2, S-READ-08: "the holder moves them to their name after the naming move commits, as pending work behind a wake-up". At
/// rest, with every actor back and no hold, each committed upload stands under its name.
fn at_rest_every_committed_upload_stands_under_its_name(m: &Upload, s: &State) -> bool {
    !m.at_rest(s) || s.log.iter().all(|commit| s.named.contains(&commit.hash))
}

pub fn all() -> Vec<Property<Upload>> {
    vec![
        Property::always("a_commit_names_only_bytes_the_store_has", a_commit_names_only_bytes_the_store_has),
        Property::always("a_commit_names_the_bytes_its_upload_stored", a_commit_names_the_bytes_its_upload_stored),
        Property::always("named_bytes_stay_readable", named_bytes_stay_readable),
        Property::always("what_stands_under_a_name_has_a_commit", what_stands_under_a_name_has_a_commit),
        Property::always("at_most_one_sweep_a_window", at_most_one_sweep_a_window),
        Property::always("no_two_sweeps_in_one_window", no_two_sweeps_in_one_window),
        Property::always("a_sweep_takes_each_old_object_its_actor_lets_go", a_sweep_takes_each_old_object_its_actor_lets_go),
        Property::always("bytes_no_commit_names_are_never_read", bytes_no_commit_names_are_never_read),
        Property::always("a_committed_upload_can_be_read", a_committed_upload_can_be_read),
        Property::always("one_key_names_one_thing", one_key_names_one_thing),
        Property::always("a_key_reused_on_another_actor_is_a_different_write", a_key_reused_on_another_actor_is_a_different_write),
        Property::always("unnamed_bytes_do_not_stay_for_good", unnamed_bytes_do_not_stay_for_good),
        Property::always("a_committed_uploads_bytes_are_never_swept", a_committed_uploads_bytes_are_never_swept),
        Property::always("no_other_step_loses_a_committed_uploads_bytes", no_other_step_loses_a_committed_uploads_bytes),
        Property::always("at_rest_every_committed_upload_stands_under_its_name", at_rest_every_committed_upload_stands_under_its_name),
        Property::sometimes("a_committed_upload_reads_before_its_move", |m: &Upload, s: &State| {
            s.log.iter().any(|commit| !s.named.contains(&commit.hash) && m.read_finds(s, commit.hash))
        }),
        Property::sometimes("bytes_stand_under_their_name", |_: &Upload, s: &State| !s.named.is_empty()),
        Property::sometimes("a_sweep_takes_bytes_no_commit_named", |_: &Upload, s: &State| {
            s.last_sweep.is_some() && s.uploads > 0 && s.log.is_empty() && s.unnamed.is_empty()
        }),
        Property::sometimes("a_move_outlasts_its_deadline", |_: &Upload, s: &State| {
            s.on_its_way.iter().any(|one| s.now > one.started + 1)
        }),
        // F-1's case, met: a sweep ran past the window of bytes a committed move still waits to name, and they are there.
        Property::sometimes("a_sweep_passes_a_committed_uploads_bytes_still_unmoved", |m: &Upload, s: &State| {
            s.unnamed.iter().any(|one| {
                Upload::waits_on(s, one) && s.last_sweep.is_some_and(|last| last >= one.uploaded + m.size.window)
            })
        }),
        Property::sometimes("a_failed_actor_comes_back", |_: &Upload, s: &State| s.failures > 0 && s.failed.iter().all(|one| !one)),
    ]
}
