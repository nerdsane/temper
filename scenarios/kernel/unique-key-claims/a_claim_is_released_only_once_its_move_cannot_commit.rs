//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A claim is released once its move can no longer commit, which its claiming actor decides in its own log. A task
//! is granted a claim and dies. The value stays held, so a late commit never meets a released value. With nothing
//! asking, the claiming actor commits an abandon, and only then the registry actor releases. The dead task's late
//! commit is then refused, and another record takes the value. A repeat of the first key is a new claim, with a new
//! id, and is told who holds the value now. A claim a record carries is bound, and never released, however long it
//! waits (U-3, U-4).
use super::accounts::{
    Checks, PAST_ANY_LEASE_MS, Run, email_written, name, named_claims, register, scripted, the_registry,
};
use crate::Ending;
use temper_kernel::claims::{ClaimAnswer, ClaimFact, TaskStep};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::Failure;

const CLAIMER: &str = "claimer";
const WINNER: &str = "winner";
const THIRD: &str = "third";
const EMAIL: &str = "held@a";

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn held_by(reply: &MoveReply, holder: Option<&str>) -> bool {
    match reply {
        MoveReply::Refused {
            reason: RefusedFor::KeyHeld { key, by },
        } => *key == name("email") && holder.is_none_or(|holder| by.as_ref().is_some_and(|by| by.as_str() == holder)),
        _ => false,
    }
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let registry = the_registry();
    let everyone = [CLAIMER.to_owned(), WINNER.to_owned(), THIRD.to_owned()];
    let (mut dead, step) = run.start(CLAIMER, register(CLAIMER, "claimer-key", EMAIL))?;
    let (reply, step) = run.one_ask(1, &mut dead, step)?;
    let (_, _, named) = named_claims(run, "a create", reply.as_deref())?;
    let Some(claim) = named.first().map(|one| one.claim.clone()) else {
        return run.stop("a create that gives a value named no claim");
    };
    let (answer, step) = run.one_ask(1, &mut dead, step)?;
    if !matches!(
        answer.as_deref().map(ClaimAnswer::from_bytes),
        Some(Ok(ClaimAnswer::Granted))
    ) {
        return run.stop(format!("a claim on a free value answered {answer:?}"));
    }
    let TaskStep::Ask { body: late_commit, .. } = step else {
        return run.stop(format!("a task with its grant did {step:?}"));
    };

    let reply = run.moved(WINNER, register(WINNER, "winner-key", EMAIL))?;
    if !held_by(&reply, None) {
        return run.stop(format!(
            "a value whose claim can still commit was not held: a create answered {reply:?}"
        ));
    }
    run.logs_hold(&everyone)?;

    run.until("the dead task's claim's release", |run| {
        let is_it = |fact: &ClaimFact| matches!(fact, ClaimFact::Released { claim: it } if *it == claim);
        Ok(run.facts(&the_registry())?.iter().any(is_it))
    })?;
    let abandoned = |fact: &ClaimFact| matches!(fact, ClaimFact::Abandoned { claim: it } if *it == claim);
    if !run.facts(CLAIMER)?.iter().any(abandoned) {
        return run.stop("a claim was released, and its claiming actor's log holds no abandon");
    }
    run.logs_hold(&everyone)?;

    let reply = run.ask(1, CLAIMER, &late_commit)?;
    let wrote = run
        .log(CLAIMER)?
        .iter()
        .any(|commit| email_written(commit, CLAIMER).is_some());
    if matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) || wrote {
        return run.stop("a claim was abandoned and released, and its dead task's commit went in after it");
    }

    run.committed(
        "a create of a released value",
        WINNER,
        register(WINNER, "winner-key", EMAIL),
    )?;

    let (mut again, step) = run.start(CLAIMER, register(CLAIMER, "claimer-key", EMAIL))?;
    let (reply, step) = run.one_ask(1, &mut again, step)?;
    let (_, _, named) = named_claims(run, "a repeat whose claim ended", reply.as_deref())?;
    if named.iter().any(|one| one.claim == claim) {
        return run.stop(format!(
            "a repeat whose claim was released has that claim's id: {claim:?}"
        ));
    }
    let end = run.carry(1, &mut again, step)?;
    if !end.as_ref().is_some_and(|end| held_by(end, Some(WINNER))) {
        return run.stop(format!("a repeat of a value {WINNER} now holds ended {end:?}"));
    }

    run.until("the winner's claim's binding", |run| {
        Ok(run
            .facts(&the_registry())?
            .iter()
            .any(|fact| matches!(fact, ClaimFact::Bound { .. })))
    })?;
    run.pass(PAST_ANY_LEASE_MS)?;
    let reply = run.moved(THIRD, register(THIRD, "third-key", EMAIL))?;
    if !held_by(&reply, Some(WINNER)) {
        return run.stop(format!("a value a record carries answered a create {reply:?}"));
    }
    run.logs_hold(&everyone)?;
    run.facts(&registry).map(drop)
}
