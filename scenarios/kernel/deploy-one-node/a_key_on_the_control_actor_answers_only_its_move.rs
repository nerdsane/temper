//! covers = ["S-EVOLVE-03", "S-COMMIT-03"]
//! route = "dst"
//!
//! A key answers the move it made, and no other. A repeat of a proposal or of a deploy, by the one who made it, answers
//! what the first did and commits nothing, however far the pointer has moved since. A deploy under the key of a
//! proposal was not made: it must not be told it committed, at the position of a move that moved no pointer. So too a
//! proposal under the key of a deploy, the same key from another caller, and the same key asking for another bundle:
//! each is a conflict, says which, and changes nothing.
use super::deploying::{APP, FIRST, NoMore, Run, SECOND, THIRD, a_person, control_of, order, scripted, verdict};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_kernel::control::{ControlRefusal, ControlReply, ControlRequest};
use temper_sim::Failure;

fn another_person() -> Principal {
    let id = OpaqueId::new("person-2".to_owned());
    Principal::verified(CallerKind::Person, id, None)
}

fn propose(key: &str, bundle: &str, parent: &str, principal: Principal) -> ControlRequest {
    ControlRequest::Propose {
        bundle: bundle.to_owned(),
        parent: parent.to_owned(),
        principal,
        key: key.to_owned(),
    }
}

fn deploy(key: &str, proposal: u64, principal: Principal) -> ControlRequest {
    ControlRequest::Deploy {
        proposal,
        principal,
        key: key.to_owned(),
    }
}

/// This must answer as a conflict of its key, and leave the log and the pointer as they were.
fn conflicts(run: &mut Run<NoMore>, request: &ControlRequest, said: &str) -> Result<(), Failure> {
    let rows = run.log(&control_of(APP))?.len();
    let before = run.pointer(APP)?;
    match run.control(APP, request)? {
        ControlReply::Refused {
            reason: ControlRefusal::KeyConflict,
        } => {}
        other => return run.fail(format!("{said} must be a conflict of its key, and answered {other:?}")),
    }
    let now = run.log(&control_of(APP))?.len();
    if now != rows {
        return run.fail(format!("{said} took the control log from {rows} rows to {now}"));
    }
    let after = run.pointer(APP)?;
    if after != before {
        return run.fail(format!("{said} moved the pointer from {before:?} to {after:?}"));
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("o0"))?;
    let proposed = propose("the-proposal", SECOND, FIRST, a_person());
    let ControlReply::Proposed { position: proposal } = run.control(APP, &proposed)? else {
        return run.fail("a first proposal was not journaled");
    };
    run.end_admission(APP, proposal, verdict(SECOND, true))?;

    // A repeat answers what the first did and commits nothing.
    let rows = run.log(&control_of(APP))?.len();
    let again = run.control(APP, &proposed)?;
    if again != (ControlReply::Proposed { position: proposal }) {
        return run.fail(format!("a repeat of a proposal at {proposal} answered {again:?}"));
    }
    if run.log(&control_of(APP))?.len() != rows {
        return run.fail("a repeat of a proposal committed");
    }

    // A proposal's key is no deploy's, whoever brings it, and it is the same caller's or it is no repeat.
    conflicts(
        run,
        &deploy("the-proposal", proposal, a_person()),
        "a deploy under a proposal's key",
    )?;
    conflicts(
        run,
        &propose("the-proposal", SECOND, FIRST, another_person()),
        "another caller's proposal under a key",
    )?;
    conflicts(
        run,
        &propose("the-proposal", THIRD, FIRST, a_person()),
        "a proposal of another bundle under a key",
    )?;
    conflicts(
        run,
        &propose("the-proposal", SECOND, THIRD, a_person()),
        "a proposal on another parent under a key",
    )?;

    let deployed = deploy("the-deploy", proposal, a_person());
    let ControlReply::Committed { position } = run.control(APP, &deployed)? else {
        return run.fail("an admitted deploy did not commit");
    };
    run.pointer_names(APP, SECOND)?;

    // A repeat of a deploy answers its commit, though what it read has moved on.
    let rows = run.log(&control_of(APP))?.len();
    let again = run.control(APP, &deployed)?;
    if again != (ControlReply::Committed { position }) {
        return run.fail(format!("a repeat of a deploy at {position} answered {again:?}"));
    }
    if run.log(&control_of(APP))?.len() != rows {
        return run.fail("a repeat of a deploy committed");
    }
    conflicts(
        run,
        &propose("the-deploy", THIRD, SECOND, a_person()),
        "a proposal under a deploy's key",
    )?;
    conflicts(
        run,
        &deploy("the-deploy", proposal, another_person()),
        "another caller's deploy under a key",
    )?;
    let other = run.admitted(APP, THIRD, SECOND)?;
    conflicts(
        run,
        &deploy("the-deploy", other, a_person()),
        "a deploy of another proposal under a key",
    )?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, NoMore, script)
}
