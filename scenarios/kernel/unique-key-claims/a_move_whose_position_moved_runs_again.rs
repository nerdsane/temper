//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A task's claims name its epoch and position. If the position moved, the step runs again as a new attempt, under
//! the request's key and caller, and the move still commits once. A move whose position keeps moving has a stated
//! bound on attempts, past which its caller is told a typed retryable outcome, a 503, with nothing of the move
//! committed. Every claim its attempts made ends, and the value is free again.
use super::accounts::{
    Checks, PAST_ANY_LEASE_MS, Run, body_of, email_written, move_of, named_claims, register, rename, scripted,
    the_registry,
};
use crate::Ending;
use temper_ir::limits::MOVE_ATTEMPTS;
use temper_kernel::claims::{ClaimAnswer, ClaimFact, GrantedMove, TaskStep};
use temper_kernel::commit::{CommitKey, MoveReply, RefusedFor};
use temper_sim::Failure;

const BUSY: &str = "busy";
const OTHER: &str = "other";
const FIRST: &str = "first@a";
const SECOND: &str = "second@a";
const NEVER: &str = "never@a";
/// How many times a caller told to try again does.
const CALLER_RETRIES: usize = 4;

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.committed("a create", BUSY, register(BUSY, "busy-key", FIRST))?;
    moved_once(run)?;
    keeps_moving(run)
}

fn with_key(run: &Run, key: &str) -> Result<usize, Failure> {
    let keeps_it = |commit: &&temper_kernel::commit::CommitRecord| matches!(&commit.key, CommitKey::Caller(kept) if kept == key);
    Ok(run.log(BUSY)?.iter().filter(keeps_it).count())
}

fn moved_once(run: &mut Run) -> Result<(), Failure> {
    let request = rename(BUSY, "rename-once", SECOND);
    let (mut task, step) = run.start(BUSY, request.clone())?;
    let (reply, step) = run.one_ask(1, &mut task, step)?;
    let (_, position, named) = named_claims(run, "a rename", reply.as_deref())?;
    let (answer, step) = run.one_ask(1, &mut task, step)?;
    if !matches!(answer.as_deref().map(ClaimAnswer::from_bytes), Some(Ok(ClaimAnswer::Granted))) {
        return run.stop(format!("a claim on a free value answered {answer:?}"));
    }
    run.committed("a move in between", BUSY, move_of("Touch", BUSY, "in-between", None))?;
    let mut end = run.carry(1, &mut task, step)?;
    for _ in 0..CALLER_RETRIES {
        if matches!(end, Some(MoveReply::Applied { .. })) {
            break;
        }
        run.pass(PAST_ANY_LEASE_MS)?;
        end = Some(run.moved(BUSY, request.clone())?);
    }
    let Some(MoveReply::Applied { position: filled }) = end else {
        return run.stop(format!("a move whose position moved once ended {end:?}"));
    };
    if filled <= position {
        return run.stop(format!("named at {position}, a move's position moved, and it filled {filled}"));
    }
    if with_key(run, "rename-once")? != 1 {
        return run.stop("a move that ran again is not one commit under its request's key");
    }
    let log = run.log(BUSY)?;
    let Some(commit) = log.iter().find(|commit| commit.position == filled) else {
        return run.stop(format!("a reply says {filled}, and the log does not hold it"));
    };
    if commit.principal != request.principal || email_written(commit, BUSY).as_deref() != Some(SECOND) {
        return run.stop(format!("a move that ran again left {commit:?}"));
    }
    let stale = |fact: &ClaimFact| matches!(fact, ClaimFact::Carried { claim } if named.iter().any(|one| one.claim == *claim));
    if temper_kernel::claims::claims_in(commit).iter().any(stale) {
        return run.stop("a move carried the claim of an attempt its position had moved past");
    }
    run.logs_hold(&[BUSY.to_owned()])
}

fn keeps_moving(run: &mut Run) -> Result<(), Failure> {
    let (mut task, mut step) = run.start(BUSY, rename(BUSY, "rename-never", NEVER))?;
    let most = MOVE_ATTEMPTS.value().0;
    let mut commits_asked = 0_u64;
    let mut asks = 0_u64;
    let transient = loop {
        asks += 1;
        if asks > 40 * most {
            return run.stop(format!("a task was still asking after {asks} asks"));
        }
        match step {
            TaskStep::Answer(MoveReply::Refused {
                reason: RefusedFor::DispatchTransient,
            }) => break true,
            TaskStep::Answer(_) | TaskStep::NoAnswer => break false,
            TaskStep::Ask { ref body, .. } => {
                if body.first() == Some(&GrantedMove::TAG) {
                    commits_asked += 1;
                    if commits_asked > most {
                        return run.stop(format!("{commits_asked} attempts to commit, past the bound of {most}"));
                    }
                    let key = format!("in-between-{commits_asked}");
                    run.committed("a move in between", BUSY, move_of("Touch", BUSY, &key, None))?;
                }
                step = run.one_ask(1, &mut task, step)?.1;
            }
        }
    };
    if !transient {
        return run.stop(format!("a move whose position kept moving ended {step:?}, and must be told to try again"));
    }
    if with_key(run, "rename-never")? != 0 {
        return run.stop("a move told to try again committed");
    }
    run.until("the end of every claim of a move told to try again", |run| {
        let facts = run.facts(&the_registry())?;
        let claimed = facts.iter().filter(|fact| matches!(fact, ClaimFact::Claimed { .. })).count();
        let ended = facts
            .iter()
            .filter(|fact| matches!(fact, ClaimFact::Bound { .. } | ClaimFact::Released { .. }))
            .count();
        Ok(claimed == ended)
    })?;
    let bytes = body_of(&move_of("Touch", BUSY, "after-all", None));
    run.ask(1, BUSY, &bytes)?;
    run.committed("a create of a value whose claims ended", OTHER, register(OTHER, "other-key", NEVER))?;
    run.logs_hold(&[BUSY.to_owned(), OTHER.to_owned()])
}
