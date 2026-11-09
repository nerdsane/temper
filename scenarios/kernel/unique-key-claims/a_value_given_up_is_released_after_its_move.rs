//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A move that gives a record a new value claims it first, and a value another record holds refuses the move as a
//! typed conflict naming that record, with every record as it was. The value it gives up is released by a message
//! after its move commits, so the registry's log hears of it only from then on, and another record may then take it.
//! Its new value is held from its commit on.
use super::accounts::{Checks, Run, email_written, name, register, rename, scripted, the_registry};
use crate::Ending;
use temper_kernel::claims::ClaimFact;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::Failure;

const RENAMED: &str = "renamed";
const HOLDER: &str = "holder";
const TAKER: &str = "taker";
const LOSER: &str = "loser";
const GIVEN_UP: &str = "given-up@a";
const HELD: &str = "held@a";
const NEW: &str = "new@a";

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn held_by(reply: &MoveReply, holder: &str) -> bool {
    matches!(reply, MoveReply::Refused { reason: RefusedFor::KeyHeld { key, by: Some(by) } }
        if *key == name("email") && by.as_str() == holder)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.committed("a create", RENAMED, register(RENAMED, "renamed-key", GIVEN_UP))?;
    run.committed("a create", HOLDER, register(HOLDER, "holder-key", HELD))?;

    let (before, holder_before) = (run.log(RENAMED)?, run.log(HOLDER)?);
    let reply = run.moved(RENAMED, rename(RENAMED, "onto-held", HELD))?;
    if !held_by(&reply, HOLDER) {
        return run.stop(format!("a rename onto a value {HOLDER} holds answered {reply:?}"));
    }
    if run.log(RENAMED)? != before || run.log(HOLDER)? != holder_before {
        return run.stop("a rename refused as a conflict changed a record");
    }

    let at = run.committed("a rename onto a free value", RENAMED, rename(RENAMED, "onto-free", NEW))?;
    let log = run.log(RENAMED)?;
    let commit = log.iter().find(|commit| commit.position == at);
    if commit.and_then(|commit| email_written(commit, RENAMED)).as_deref() != Some(NEW) {
        return run.stop(format!("a rename at {at} left a log of {log:?}"));
    }
    let reply = run.moved(LOSER, register(LOSER, "loser-key", NEW))?;
    if !held_by(&reply, RENAMED) {
        return run.stop(format!("a create of the value a rename just took answered {reply:?}"));
    }

    run.until("the message that releases a given-up value", |run| {
        let is_it = |fact: &ClaimFact| matches!(fact, ClaimFact::GivenUp { by, .. } if by == RENAMED);
        Ok(run.facts(&the_registry())?.iter().any(is_it))
    })?;
    run.committed(
        "a create of a value released by its message",
        TAKER,
        register(TAKER, "taker-key", GIVEN_UP),
    )?;
    run.logs_hold(&[
        RENAMED.to_owned(),
        HOLDER.to_owned(),
        TAKER.to_owned(),
        LOSER.to_owned(),
    ])
}
