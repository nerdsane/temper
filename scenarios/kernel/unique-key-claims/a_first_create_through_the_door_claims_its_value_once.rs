//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! One caller's create of a fresh value, with no one else asking, every ask of its task going in through a node's
//! door as a real node's route sends it, to an actor that has no files yet. It commits, its value claimed once and
//! carried, and nothing it claimed is abandoned. A claim's id holds the epoch and position of the actor that will
//! commit the move, so a claim named on an actor nobody holds yet is one no commit can carry.
use super::accounts::{Checks, Run, email_written, register, scripted, the_registry};
use crate::Ending;
use temper_kernel::claims::{ClaimFact, TaskStep};
use temper_kernel::commit::MoveReply;
use temper_sim::Failure;

const RECORD: &str = "first";
const EMAIL: &str = "first@e";
/// More asks than a create with nobody else asking needs, which is this scenario's own bound and no limit of the kernel's.
const LONE_CREATE_ASKS: usize = 40;

pub fn run(seed: u64) -> Ending {
    scripted(seed, Checks::default(), script)
}

/// What the door calls the actor of the account with this id.
fn actor_of(id: &str) -> String {
    format!("Account-{id}")
}

fn script(run: &mut Run) -> Result<(), Failure> {
    let actor = actor_of(RECORD);
    let (mut task, mut step) = run.start(&actor, register(RECORD, "first-key", EMAIL))?;
    let mut asks = 0;
    let ended = loop {
        match step {
            TaskStep::Answer(reply) => break Some(reply),
            TaskStep::NoAnswer => break None,
            TaskStep::Ask { actor, body, after_ms } => {
                asks += 1;
                if asks > LONE_CREATE_ASKS {
                    return run.stop(format!(
                        "a create with nobody else asking was still asking after {LONE_CREATE_ASKS} asks"
                    ));
                }
                run.pass(after_ms)?;
                let reply = run.through_the_door(1, &actor, &body)?;
                step = run.heard(&mut task, reply.as_deref())?;
            }
        }
    };
    if !matches!(ended, Some(MoveReply::Applied { .. })) {
        return run.stop(format!(
            "a create of a fresh value through the door, with nobody else asking, ended {ended:?} after {asks} asks"
        ));
    }
    let log = run.log(&actor)?;
    if !log
        .iter()
        .any(|commit| email_written(commit, RECORD).as_deref() == Some(EMAIL))
    {
        return run.stop(format!(
            "{actor} answered its create applied and holds no record with {EMAIL}"
        ));
    }
    let abandoned: Vec<ClaimFact> = run
        .facts(&actor)?
        .into_iter()
        .filter(|fact| matches!(fact, ClaimFact::Abandoned { .. }))
        .collect();
    if !abandoned.is_empty() {
        return run.stop(format!(
            "a create with nobody else asking abandoned claims of its own: {abandoned:?}, after {asks} asks"
        ));
    }
    let claimed = run
        .facts(&the_registry())?
        .into_iter()
        .filter(|fact| matches!(fact, ClaimFact::Claimed { .. }))
        .count();
    if claimed != 1 {
        return run.stop(format!(
            "one create of one fresh value, with nobody else asking, made {claimed} claims in the registry"
        ));
    }
    run.logs_hold(&[actor])
}
