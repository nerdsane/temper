//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A claim's id names its slot. A task asks the actor, which names the claim the move needs, writing nothing, with
//! its epoch and position. A resend of that claim is the same claim, granted again with one claim in the registry's
//! log. A client's retry of the same key with another value, at the same epoch and position, needs another claim,
//! so the grant for the first value is never taken for a move on the second: that value would be on a record with
//! no one holding it, and another record could take it too.
use super::accounts::{Checks, Run, email_written, named_claims, register, scripted, the_registry};
use crate::Ending;
use temper_kernel::claims::{ClaimAnswer, ClaimFact, ClaimRequest, GrantedMove, TaskStep};
use temper_kernel::commit::MoveReply;
use temper_sim::Failure;

const CLAIMER: &str = "claimer";
const KEY: &str = "claimer-key";
const FIRST: &str = "first@a";
const SECOND: &str = "second@a";

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let registry = the_registry();
    let (mut task, step) = run.start(CLAIMER, register(CLAIMER, KEY, FIRST))?;
    let (reply, step) = run.one_ask(1, &mut task, step)?;
    let (epoch, position, named) = named_claims(run, "a create", reply.as_deref())?;
    let [claim] = named.as_slice() else {
        return run.stop(format!("a create that gives one value named {named:?}"));
    };
    if claim.holder != registry || !run.log(CLAIMER)?.is_empty() {
        return run.stop(format!(
            "naming its claims wrote to its log, or named another holder than {registry}: {claim:?}"
        ));
    }
    let TaskStep::Ask { actor, body, .. } = &step else {
        return run.stop(format!("a task with a claim to make did {step:?}"));
    };
    let asked = ClaimRequest::from_bytes(body).or_else(|why| run.stop(format!("a claim's ask: {why:?}")))?;
    if *actor != registry || asked.claim != claim.claim || asked.slot != claim.slot || asked.claiming != CLAIMER {
        return run.stop(format!("a task asked {actor} for {asked:?}, having named {claim:?}"));
    }
    let resend = body.clone();
    let (answer, step) = run.one_ask(1, &mut task, step)?;
    let granted = |bytes: Option<&[u8]>| bytes.map(ClaimAnswer::from_bytes);
    if !matches!(granted(answer.as_deref()), Some(Ok(ClaimAnswer::Granted))) {
        return run.stop(format!("a claim on a free value answered {answer:?}"));
    }
    let again = run.ask(1, &registry, &resend)?;
    let claimed = |facts: &[ClaimFact]| {
        facts
            .iter()
            .filter(|fact| matches!(fact, ClaimFact::Claimed { .. }))
            .count()
    };
    if !matches!(ClaimAnswer::from_bytes(&again), Ok(ClaimAnswer::Granted)) || claimed(&run.facts(&registry)?) != 1 {
        return run.stop("a resend of a claim is not the same claim");
    }

    let other = register(CLAIMER, KEY, SECOND);
    let bytes = other
        .to_bytes()
        .or_else(|why| run.stop(format!("a request's form: {why:?}")))?;
    let reply = run.ask(1, CLAIMER, &bytes)?;
    let (other_epoch, other_position, other_named) = named_claims(run, "a retry with another value", Some(&reply))?;
    let [other_claim] = other_named.as_slice() else {
        return run.stop(format!("a retry with one other value named {other_named:?}"));
    };
    if (other_epoch, other_position) != (epoch, position) {
        return run.stop("with nothing moving, a retry was named another epoch or position");
    }
    if other_claim.claim == claim.claim || other_claim.slot == claim.slot {
        return run.stop(format!(
            "two values got one claim or one slot: {claim:?} and {other_claim:?}"
        ));
    }

    let TaskStep::Ask { body, .. } = &step else {
        return run.stop(format!("a task with its grant did {step:?}"));
    };
    let mut taken = GrantedMove::from_bytes(body).or_else(|why| run.stop(format!("a commit's ask: {why:?}")))?;
    if taken.grants != [claim.claim.clone()] {
        return run.stop(format!("a task with one grant asked with {:?}", taken.grants));
    }
    taken.request = other;
    let bytes = taken
        .to_bytes()
        .or_else(|why| run.stop(format!("a commit's form: {why:?}")))?;
    let reply = run.ask(1, CLAIMER, &bytes)?;
    let log = run.log(CLAIMER)?;
    if matches!(MoveReply::from_bytes(&reply), Ok(MoveReply::Applied { .. })) || !log.is_empty() {
        return run.stop(format!(
            "a grant for {FIRST} was taken for a move on {SECOND}: its log holds {log:?}"
        ));
    }

    let (_, end) = run.one_ask(1, &mut task, step)?;
    if !matches!(end, TaskStep::Answer(MoveReply::Applied { .. })) {
        return run.stop(format!("a move with its own grant did {end:?}"));
    }
    let log = run.log(CLAIMER)?;
    if log.iter().find_map(|commit| email_written(commit, CLAIMER)).as_deref() != Some(FIRST) {
        return run.stop(format!("a move with its own grant left {log:?}"));
    }
    run.committed(
        "a create of the value no grant was for",
        "other",
        register("other", "other-key", SECOND),
    )?;
    run.logs_hold(&[CLAIMER.to_owned(), "other".to_owned()])
}
