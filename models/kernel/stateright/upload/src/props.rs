//! What S-READ-08 promises of bytes and the moves that name them, read off the store and the log.

use crate::model::*;
use stateright::Property;

fn a_commit_names_only_bytes_the_store_has(_: &Upload, s: &State) -> bool {
    !s.named_nothing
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

fn bytes_no_commit_names_are_never_read(_: &Upload, s: &State) -> bool {
    !s.gave_unnamed_bytes
}

/// A commit whose bytes the store still has can be read, wherever they stand.
fn a_committed_upload_can_be_read(m: &Upload, s: &State) -> bool {
    s.log.iter().all(|commit| !Upload::store_has(s, commit.hash) || m.read_finds(s, commit.hash))
}

/// A key's commits are one: any second try under it is a repeat or a conflict, and neither is a commit.
fn one_key_names_one_thing(_: &Upload, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, commit)| s.log[..i].iter().all(|earlier| earlier.key != commit.key))
}

/// Bytes no commit names don't stay for good: at rest, past the window, the unnamed prefix holds nothing unnamed by a commit
/// that has outlasted it. The sweep is enabled at every state past its window, so a run that ends has swept.
fn unnamed_bytes_do_not_stay_for_good(m: &Upload, s: &State) -> bool {
    let a_sweep_is_due = s.last_sweep.is_none_or(|last| s.now >= last + m.size.window);
    !m.at_rest(s) || !a_sweep_is_due || s.unnamed.iter().all(|one| s.now < one.uploaded + m.size.window)
}

/// X: every commit's bytes outlast the sweep, whatever the holder does. It fails, since the sweep can't tell: finding F-1.
fn x_a_committed_uploads_bytes_are_never_swept(_: &Upload, s: &State) -> bool {
    s.log.iter().all(|commit| Upload::store_has(s, commit.hash))
}

pub fn all() -> Vec<Property<Upload>> {
    vec![
        Property::always("a_commit_names_only_bytes_the_store_has", a_commit_names_only_bytes_the_store_has),
        Property::always("named_bytes_stay_readable", named_bytes_stay_readable),
        Property::always("what_stands_under_a_name_has_a_commit", what_stands_under_a_name_has_a_commit),
        Property::always("at_most_one_sweep_a_window", at_most_one_sweep_a_window),
        Property::always("bytes_no_commit_names_are_never_read", bytes_no_commit_names_are_never_read),
        Property::always("a_committed_upload_can_be_read", a_committed_upload_can_be_read),
        Property::always("one_key_names_one_thing", one_key_names_one_thing),
        Property::always("unnamed_bytes_do_not_stay_for_good", unnamed_bytes_do_not_stay_for_good),
        Property::always("x_a_committed_uploads_bytes_are_never_swept", x_a_committed_uploads_bytes_are_never_swept),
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
    ]
}
