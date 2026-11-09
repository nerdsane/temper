//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! Two attempts of one key at one epoch and position share a claim id, but a taken answer is about the slot when it
//! was sent. So a claim request carries its attempt's number, the answer says it, and only that attempt takes it.
//! Here a first attempt is answered taken, and the holder's claim is then released. A later attempt hears that old
//! answer: it must not tell its caller the value is held, and goes on to commit.
use super::accounts::{Checks, Run, named_claims, register, scripted, the_registry};
use crate::Ending;
use temper_kernel::claims::{ClaimAnswer, ClaimFact, TaskStep};
use temper_kernel::commit::MoveReply;
use temper_sim::Failure;

const LOST: &str = "lost";
const LATE: &str = "late";
const EMAIL: &str = "taken@a";

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let registry = the_registry();
    let (mut lost, step) = run.start(LOST, register(LOST, "lost-key", EMAIL))?;
    let (reply, step) = run.one_ask(1, &mut lost, step)?;
    let (_, _, named) = named_claims(run, "a create", reply.as_deref())?;
    let Some(held) = named.first().map(|one| one.claim.clone()) else {
        return run.stop("a create that gives a value named no claim");
    };
    let (answer, _) = run.one_ask(1, &mut lost, step)?;
    if !matches!(
        answer.as_deref().map(ClaimAnswer::from_bytes),
        Some(Ok(ClaimAnswer::Granted))
    ) {
        return run.stop(format!("a claim on a free value answered {answer:?}"));
    }

    let request = register(LATE, "late-key", EMAIL);
    let (mut first, step) = run.start_at(LATE, request.clone(), 1)?;
    let (reply, step) = run.one_ask(1, &mut first, step)?;
    let (first_epoch, first_position, first_named) = named_claims(run, "a first attempt", reply.as_deref())?;
    let TaskStep::Ask { actor, body, .. } = step else {
        return run.stop(format!("a task with a claim to make did {step:?}"));
    };
    let taken = run.ask(1, &actor, &body)?;
    match ClaimAnswer::from_bytes(&taken) {
        Ok(ClaimAnswer::Taken { by, attempt: 1 }) if by == LOST => {}
        other => return run.stop(format!("a claim on a held value, by attempt 1, answered {other:?}")),
    }

    run.until("the lost attempt's claim's release", |run| {
        let is_it = |fact: &ClaimFact| matches!(fact, ClaimFact::Released { claim } if *claim == held);
        Ok(run.facts(&the_registry())?.iter().any(is_it))
    })?;

    let (mut second, step) = run.start_at(LATE, request, 2)?;
    let (reply, step) = run.one_ask(1, &mut second, step)?;
    let (epoch, position, named) = named_claims(run, "a later attempt", reply.as_deref())?;
    if (epoch, position) == (first_epoch, first_position) && named != first_named {
        return run.stop(format!(
            "two attempts at one epoch and position named {first_named:?} and {named:?}"
        ));
    }
    if !matches!(step, TaskStep::Ask { .. }) {
        return run.stop(format!("a task with a claim to make did {step:?}"));
    }
    let next = run.heard(&mut second, Some(&taken))?;
    if !matches!(next, TaskStep::Ask { .. }) {
        return run.stop(format!(
            "attempt 2 took attempt 1's taken answer, and the value is free: the task did {next:?}"
        ));
    }
    let end = run.carry(1, &mut second, next)?;
    if !matches!(end, Some(MoveReply::Applied { .. })) {
        return run.stop(format!("attempt 2 on a free value ended {end:?}"));
    }
    run.logs_hold(&[LOST.to_owned(), LATE.to_owned()])?;
    run.facts(&registry).map(drop)
}
