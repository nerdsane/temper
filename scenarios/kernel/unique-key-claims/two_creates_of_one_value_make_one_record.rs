//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! Two callers on two nodes create two records with one value of a declared unique key at once, under the order the
//! seed draws: one commit and one typed conflict, which names the record holding the value, and the loser has no
//! record. Neither actor can see the other, so only a claim from the key's registry actor can do this, and a key
//! checked in the creating record's own actor or against a snapshot makes two records. A later create is refused
//! the same way.
use super::accounts::{Checks, Going, Run, email_written, name, register, scripted};
use crate::Ending;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::{Failure, Schedule};

/// The most rounds a seed draws, each of them on a new value.
const ROUNDS: usize = 3;

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let rounds = 1 + Schedule::stream(run.seed, "rounds").choose(ROUNDS);
    for round in 0..rounds {
        one_round(run, round)?;
    }
    Ok(())
}

fn one_round(run: &mut Run, round: usize) -> Result<(), Failure> {
    let email = format!("shared{round}@a");
    let (left, right, later) = (format!("left{round}"), format!("right{round}"), format!("later{round}"));
    let (task, step) = run.start(&left, register(&left, &format!("{left}-key"), &email))?;
    let one = Going { from: 1, task, step };
    let (task, step) = run.start(&right, register(&right, &format!("{right}-key"), &email))?;
    let other = Going { from: 2, task, step };
    let ended = run.race(vec![one, other])?;
    let conflict = |reply: &Option<MoveReply>| match reply {
        Some(MoveReply::Refused {
            reason: RefusedFor::KeyHeld { key, by: Some(by) },
        }) if *key == name("email") => Some(by.as_str().to_owned()),
        _ => None,
    };
    let (winner, loser, named) = match (&ended[0], &ended[1]) {
        (Some(MoveReply::Applied { .. }), lost) => (&left, &right, conflict(lost)),
        (lost, Some(MoveReply::Applied { .. })) => (&right, &left, conflict(lost)),
        _ => return run.stop(format!("two creates of one value, and neither committed: {ended:?}")),
    };
    if named.as_ref() != Some(winner) {
        return run.stop(format!(
            "two creates of one value must be one commit and one typed conflict naming {winner}: they ended {ended:?}"
        ));
    }
    if run
        .log(loser)?
        .iter()
        .any(|commit| email_written(commit, loser).is_some())
    {
        return run.stop(format!("{loser} lost its create and has a record"));
    }
    let actors = [left.clone(), right.clone(), later.clone()];
    run.logs_hold(&actors)?;
    let reply = run.moved(&later, register(&later, &format!("{later}-key"), &email))?;
    if conflict(&Some(reply.clone())).as_ref() != Some(winner) {
        return run.stop(format!("a later create of a value {winner} holds answered {reply:?}"));
    }
    run.logs_hold(&actors)
}
