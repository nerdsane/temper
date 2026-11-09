//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! The door names a record's actor by its set and its id, `Account-<id>`, so an actor's name is not its record's id.
//! Under such names a move that gives a value claims it and commits as it does anywhere: two creates of one value are
//! one commit and one typed conflict, which names the record holding the value by the id a caller reads it by, and the
//! loser has no record. A rename gives the old value up by its message, the registry takes that from the actor holding
//! it so another record may then have it, and the message's end comes back to the actor that sent it.
use super::accounts::{Checks, Going, Run, email_written, name, register, rename, scripted, the_registry};
use crate::Ending;
use temper_kernel::claims::ClaimFact;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::Failure;

const LEFT: &str = "left";
const RIGHT: &str = "right";
const LATER: &str = "later";
const SHARED: &str = "shared@d";
const NEW: &str = "new@d";

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

/// What the door calls the actor of the account with this id.
fn actor_of(id: &str) -> String {
    format!("Account-{id}")
}

/// The record a conflict names, if this answer is one on the email.
fn conflict(reply: &Option<MoveReply>) -> Option<String> {
    match reply {
        Some(MoveReply::Refused {
            reason: RefusedFor::KeyHeld { key, by: Some(by) },
        }) if *key == name("email") => Some(by.as_str().to_owned()),
        _ => None,
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let (task, step) = run.start(&actor_of(LEFT), register(LEFT, "left-key", SHARED))?;
    let one = Going { from: 1, task, step };
    let (task, step) = run.start(&actor_of(RIGHT), register(RIGHT, "right-key", SHARED))?;
    let other = Going { from: 2, task, step };
    let ended = run.race(vec![one, other])?;
    let (winner, loser, named) = match (&ended[0], &ended[1]) {
        (Some(MoveReply::Applied { .. }), lost) => (LEFT, RIGHT, conflict(lost)),
        (lost, Some(MoveReply::Applied { .. })) => (RIGHT, LEFT, conflict(lost)),
        _ => return run.stop(format!("two creates of one value, and neither committed: {ended:?}")),
    };
    if named.as_deref() != Some(winner) {
        return run.stop(format!(
            "two creates of one value must be one commit and one typed conflict naming {winner}: they ended {ended:?}"
        ));
    }
    let losers_log = run.log(&actor_of(loser))?;
    if losers_log
        .iter()
        .any(|commit| email_written(commit, loser).is_some())
    {
        return run.stop(format!("{loser} lost its create and has a record"));
    }
    let actors = [actor_of(LEFT), actor_of(RIGHT), actor_of(LATER)];
    run.logs_hold(&actors)?;
    let reply = run.moved(&actor_of(LATER), register(LATER, "later-key", SHARED))?;
    if conflict(&Some(reply.clone())).as_deref() != Some(winner) {
        return run.stop(format!("a later create of a value {winner} holds answered {reply:?}"));
    }

    run.committed("a rename", &actor_of(winner), rename(winner, "rename-key", NEW))?;
    let renamed = actor_of(winner);
    run.until("the message that releases a given-up value", |run| {
        let is_it = |fact: &ClaimFact| matches!(fact, ClaimFact::GivenUp { by, .. } if *by == renamed);
        Ok(run.facts(&the_registry())?.iter().any(is_it))
    })?;
    run.committed(
        "a create of a value released by its message",
        &actor_of(LATER),
        register(LATER, "later-again", SHARED),
    )?;
    run.until("the end of that message, back in its sender's log", |run| {
        Ok(run.log(&renamed)?.iter().any(|commit| commit.message_outcome.is_some()))
    })?;
    run.logs_hold(&actors)
}
