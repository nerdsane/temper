//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! A deploy commits only if the pointer still names the parent its bundle was admitted against. Two proposals built
//! on one served hash are both admitted, and the second to deploy gets a typed conflict that names the head and the
//! parent, commits no row and moves nothing, however often it asks; it needs admission against the new head, and
//! with that it goes through. So the second can't silently drop the first. A deploy is also refused for a proposal
//! not yet admitted, a bundle a node was not started with compiled and an anonymous caller, each typed, none moving the
//! pointer. Asked for its answer, a deploy no node has adopted is not answered.
use super::deploying::{
    APP, FIRST, NoMore, Run, SECOND, THIRD, UNCOMPILED, anonymous, control_of, order, scripted, verdict,
};
use crate::Ending;
use temper_kernel::control::{AdmissionOutcome, ControlRefusal, ControlReply, ControlRequest};
use temper_sim::Failure;

/// A position of the control actor's log no deploy is at.
const NEVER_MADE: u64 = 1_000_000;

/// A deploy of this proposal must be refused for this reason, and leave the log and the pointer as they were.
fn refused(run: &mut Run<NoMore>, request: &ControlRequest, reason: &ControlRefusal) -> Result<(), Failure> {
    let (head, _) = run.pointer(APP)?;
    let rows = run.log(&control_of(APP))?.len();
    let answer = run.control(APP, request)?;
    if !matches!(&answer, ControlReply::Refused { reason: said } if said == reason) {
        return run.fail(format!(
            "{request:?} answered {answer:?}, and must be refused: {reason:?}"
        ));
    }
    let now = run.log(&control_of(APP))?.len();
    if now != rows {
        return run.fail(format!(
            "{request:?} was refused and took the control log from {rows} rows to {now}"
        ));
    }
    run.pointer_names(APP, &head)
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("o0"))?;

    // Not yet admitted, and not this caller.
    let running = run.propose(APP, SECOND, FIRST)?;
    let request = run.deploy_request(running);
    refused(run, &request, &ControlRefusal::NotAdmitted)?;
    let outcome = run.end_admission(APP, running, verdict(SECOND, true))?;
    if outcome != AdmissionOutcome::Admitted {
        return run.fail(format!("an admitting verdict ended its admission {outcome:?}"));
    }
    let by_nobody = ControlRequest::Deploy {
        proposal: running,
        principal: anonymous(),
        key: run.key(),
    };
    refused(run, &by_nobody, &ControlRefusal::Caller)?;

    // Admitted, and its modules not compiled on this host.
    let uncompiled = run.admitted(APP, UNCOMPILED, FIRST)?;
    let request = run.deploy_request(uncompiled);
    refused(run, &request, &ControlRefusal::NotCompiled)?;

    // Two proposals from one base.
    let second = running;
    let third = run.admitted(APP, THIRD, FIRST)?;
    let position = run.deploy(APP, second)?;
    run.pointer_names(APP, SECOND)?;
    for _ in 0..2 {
        let rows = run.log(&control_of(APP))?.len();
        let request = run.deploy_request(third);
        match run.control(APP, &request)? {
            ControlReply::Conflict { head, parent } if head == SECOND && parent == FIRST => {}
            other => {
                return run.fail(format!(
                    "a proposal on {FIRST} was deployed with the pointer at {SECOND}, and answered {other:?}"
                ));
            }
        }
        let now = run.log(&control_of(APP))?.len();
        if now != rows {
            return run.fail(format!("a conflict took the control log from {rows} rows to {now}"));
        }
        run.pointer_names(APP, SECOND)?;
    }

    // A deploy's answer comes once its node has it, and no answer is asked of a position no deploy is at.
    run.answered(APP, position)?;
    let asked = run.control(APP, &ControlRequest::AnswerOf { deploy: NEVER_MADE })?;
    if !matches!(
        asked,
        ControlReply::Refused {
            reason: ControlRefusal::NoSuchProposal
        }
    ) {
        return run.fail(format!("the answer of a deploy never made was asked for: {asked:?}"));
    }

    // Admitted against the new head, it goes through.
    run.deployed(APP, THIRD, SECOND)?;
    run.pointer_names(APP, THIRD)
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, NoMore, script)
}
