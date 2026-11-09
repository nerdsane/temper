//! covers = ["S-VERIFY-02"]
//! route = "dst"
//!
//! On what a node is started with, admission that refuses leaves nothing half-applied (L2-194): a proposal whose verdict refuses it, one whose
//! verdict is for another bundle and one whose verdict can't be read each end in a typed outcome. The pointer does
//! not move, a deploy of any of them is refused and commits nothing, this app's logs and records are as they were
//! apart from the moves asked of them, every one under the old hash, and all the while another app's moves commit
//! (L2-153, L2-187, L2-188). The proposal is answered before its verdict comes, so no proof runs inside the request
//! (L2-163).
use super::deploying::{
    APP, FIRST, NEVER, NoMore, OTHER_APP, Run, SECOND, control_of, name, order, other_order, scripted, verdict,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::control::{AdmissionOutcome, ControlRefusal, ControlReply, ControlRequest};
use temper_sim::Failure;

/// A position of the control actor's log no proposal is at.
const NEVER_MADE: u64 = 1_000_000;

/// A proposal that must end refused, by this text of a verdict, with nothing changed and a deploy of it refused.
fn ends_refused(run: &mut Run<NoMore>, verdict: String) -> Result<(), Failure> {
    let actor = order("kept");
    let other = other_order("elsewhere");
    let log_before = run.log(&actor)?;
    let fields_before = run.read(&actor)?;
    let control_rows = run.log(&control_of(APP)).map_or(0, |log| log.len());

    let proposal = run.propose(APP, NEVER, FIRST)?;
    match run.admission_of(APP, proposal)? {
        AdmissionOutcome::Running => {}
        other => return run.fail(format!("before its verdict came, an admission stood at {other:?}")),
    }
    // While it runs, this app serves its old hash and the other app is not stopped.
    run.runs_under(&other, FIRST)?;
    let during = run.read(&actor)?;
    if during != fields_before {
        return run.fail(format!(
            "a record reads {during:?} while admission runs, and read {fields_before:?}"
        ));
    }

    match run.end_admission(APP, proposal, verdict)? {
        AdmissionOutcome::Refused { .. } => {}
        other => {
            return run.fail(format!(
                "a verdict that does not admit {NEVER} ended its admission {other:?}"
            ));
        }
    }
    let request = run.deploy_request(proposal);
    match run.control(APP, &request)? {
        ControlReply::Refused {
            reason: ControlRefusal::NotAdmitted,
        } => {}
        other => return run.fail(format!("a deploy of a refused proposal answered {other:?}")),
    }
    run.pointer_names(APP, FIRST)?;
    let log_after = run.log(&actor)?;
    if log_after != log_before {
        return run.fail(format!(
            "{actor} held {} rows, and {} after an admission that refused",
            log_before.len(),
            log_after.len()
        ));
    }
    let fields_after = run.read(&actor)?;
    if fields_after != fields_before {
        return run.fail(format!(
            "a record read {fields_before:?}, and {fields_after:?} after a refusal"
        ));
    }
    if run.log(&control_of(APP))?.len() <= control_rows {
        return run.fail("a proposal and its end left no row in the control actor's log");
    }
    run.runs_under(&other, FIRST)?;
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    let actor = order("kept");
    run.commits("Open", &actor)?;
    run.commits("Open", &other_order("elsewhere"))?;

    ends_refused(run, verdict(NEVER, false))?;
    ends_refused(run, verdict(SECOND, true))?;
    ends_refused(run, "this is no verdict".to_owned())?;

    // A proposal nobody journaled is refused too, with a position past the log's end.
    let request = run.deploy_request(NEVER_MADE);
    match run.control(APP, &request)? {
        ControlReply::Refused {
            reason: ControlRefusal::NoSuchProposal,
        } => {}
        other => return run.fail(format!("a deploy of a proposal never made answered {other:?}")),
    }

    // The other app's pointer is its own: deploying here moves nothing there, and refusals there move nothing here.
    run.deployed(APP, SECOND, FIRST)?;
    run.pointer_names(APP, SECOND)?;
    run.pointer_names(OTHER_APP, FIRST)?;
    run.runs_under(&other_order("elsewhere"), FIRST)?;
    let fields = run.read(&other_order("elsewhere"))?;
    if fields.get(&name("served_by")) != Some(&Value::Text(FIRST.to_owned())) {
        return run.fail(format!("the other app's record reads {fields:?} after a deploy here"));
    }
    let answer = run.control(OTHER_APP, &ControlRequest::Pointer)?;
    if !matches!(answer, ControlReply::Pointer { .. }) {
        return run.fail(format!("the other app's control actor answered {answer:?}"));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, NoMore, script)
}
