//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! An admission ends once, by its first end and by what that verdict says for this release: one from a release this
//! node is older than refuses, and an end that comes after an end changes nothing, either way, and adds no row. An end
//! is journaled as the answer it is, under a key of its own proposal's.
//!
//! Only a person or an agent proposes and deploys: not an app, not the platform and not an anonymous caller. Each move
//! of the control log runs under what the pointer named before it, so a commit after a deploy names that deploy's
//! bundle and position. What a node serves is compiled there, so the pointer can come back to it. A commit's time never
//! goes back across a clock that steps back, on this log as on any. And an actor is the control actor only by its whole
//! name, so one called nearly that serves as any other. A control log that does not read is a failure of its own, and
//! no log that holds nothing.
use super::deploying::{
    APP, FIRST, NoMore, OTHER_APP, PAST_ANY_LEASE_MS, Run, SECOND, anonymous, control_body, control_of, order,
    scripted_with, verdict,
};
use super::nearly::{on_one_node_with_nearly, opens_and_runs_under};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{CommitCause, CommitRecord};
use temper_kernel::control::{AdmissionOutcome, ControlRefusal, ControlReply, ControlRequest};
use temper_kernel::start::{StartFailure, StartStatus};
use temper_sim::{Failure, Step};

/// A later release than this one's.
const NEWER_KERNEL: &str = "kernel 99\n";
const THIS_KERNEL: &str = "kernel 1\n";
const NODE: u64 = 1;
const STEP_BACK_MS: i64 = 2_000;
const STEP_BACK_U64: u64 = 2_000;

fn an_app() -> Principal {
    Principal::verified(CallerKind::App, OpaqueId::new("an-app".to_owned()), None)
}

fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("the-platform".to_owned()), None)
}

fn rows_of(run: &Run<NoMore>) -> Result<Vec<CommitRecord>, Failure> {
    run.log(&control_of(APP))
}

/// A second end of a proposal: it answers what the first made of it, whatever it says, and writes nothing.
fn ends_again(run: &mut Run<NoMore>, proposal: u64, text: String, first: &AdmissionOutcome) -> Result<(), Failure> {
    let rows = rows_of(run)?.len();
    let again = run.end_admission(APP, proposal, text)?;
    if again != *first {
        return run.fail(format!("an admission that ended {first:?} ended again as {again:?}"));
    }
    if rows_of(run)?.len() != rows {
        return run.fail("an admission's second end wrote a row");
    }
    let held = run.admission_of(APP, proposal)?;
    if held != *first {
        return run.fail(format!("an admission that ended {first:?} now stands at {held:?}"));
    }
    Ok(())
}

fn no_one_but_a_person_or_an_agent(run: &mut Run<NoMore>, proposal: u64) -> Result<(), Failure> {
    for who in [an_app(), the_platform(), anonymous()] {
        let proposes = ControlRequest::Propose {
            bundle: SECOND.to_owned(),
            parent: FIRST.to_owned(),
            principal: who.clone(),
            key: run.key(),
        };
        let deploys = ControlRequest::Deploy {
            proposal,
            principal: who.clone(),
            key: run.key(),
        };
        for request in [proposes, deploys] {
            let reply = run.control(APP, &request)?;
            let refused = ControlReply::Refused {
                reason: ControlRefusal::Caller,
            };
            if reply != refused {
                return run.fail(format!("{who:?} asked {request:?}, and it answered {reply:?}"));
            }
        }
    }
    Ok(())
}

/// A row must be this commit, and run under this.
fn ran_under(run: &Run<NoMore>, commit: &CommitRecord, bundle: &str, position: u64) -> Result<(), Failure> {
    if commit.bundle != bundle || commit.control_position != position {
        return run.fail(format!(
            "a commit at {} runs under {} at {}, and the pointer named {bundle} at {position}",
            commit.position, commit.bundle, commit.control_position
        ));
    }
    Ok(())
}

fn times_never_go_back(run: &Run<NoMore>, log: &[CommitRecord]) -> Result<(), Failure> {
    let back = log.windows(2).find(|two| match two {
        [one, other] => other.commit_time < one.commit_time,
        _ => false,
    });
    if let Some(back) = back {
        return run.fail(format!(
            "the control log's times go back, from {:?} to {:?}",
            back.first().map(|one| &one.commit_time),
            back.last().map(|one| &one.commit_time)
        ));
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.commits("Open", &order("o0"))?;
    // Only the whole name is the control actor's: an actor whose own name begins with it, as the door names one of a
    // record so named, serves as any other.
    opens_and_runs_under(run, "o0", FIRST)?;

    // A verdict of a release this node is older than refuses.
    let newer = run.propose(APP, SECOND, FIRST)?;
    let from_a_newer_release = verdict(SECOND, true).replace(THIS_KERNEL, NEWER_KERNEL);
    let ended = run.end_admission(APP, newer, from_a_newer_release)?;
    if !matches!(ended, AdmissionOutcome::Refused { .. }) {
        return run.fail(format!("a verdict of a newer release ended an admission {ended:?}"));
    }
    ends_again(run, newer, verdict(SECOND, true), &ended)?;

    // An end after an end changes nothing, whichever way the first went.
    let proposal = run.admitted(APP, SECOND, FIRST)?;
    ends_again(run, proposal, verdict(SECOND, false), &AdmissionOutcome::Admitted)?;
    let log = rows_of(run)?;
    let of_a_proposal = |commit: &&CommitRecord| commit.action.as_str() == "EndAdmission";
    let ends: Vec<&CommitRecord> = log.iter().filter(of_a_proposal).collect();
    if ends.len() != 2 {
        return run.fail(format!("two admissions ended, and {} rows say so", ends.len()));
    }
    if let [one, other] = ends.as_slice()
        && one.key == other.key
    {
        return run.fail(format!("two admissions ended under one key: {:?}", one.key));
    }
    for end in &ends {
        if end.cause != CommitCause::Move(Cause::EffectAnswer) {
            return run.fail(format!("an admission's end says it was caused by {:?}", end.cause));
        }
        ran_under(run, end, FIRST, 0)?;
    }

    no_one_but_a_person_or_an_agent(run, proposal)?;

    // A commit after a deploy runs under that deploy, and a clock that steps back moves no commit's time back.
    let deployed = run.deploy(APP, proposal)?;
    let after = run.propose(APP, FIRST, SECOND)?;
    let log = rows_of(run)?;
    let Some(next) = log.iter().find(|commit| commit.position == after) else {
        return run.fail("a proposal it answered is not in its log");
    };
    ran_under(run, next, SECOND, deployed)?;
    run.pass(3 * STEP_BACK_U64)?;
    let moved_on = run.propose(APP, FIRST, SECOND)?;
    run.sim.apply(Step::SkewWall(NODE, -STEP_BACK_MS), &mut run.checks)?;
    run.end_admission(APP, moved_on, verdict(FIRST, false))?;
    let outcome = run.end_admission(APP, after, verdict(FIRST, true))?;
    if outcome != AdmissionOutcome::Admitted {
        return run.fail(format!("a verdict that admits what a node serves ended {outcome:?}"));
    }
    run.sim.apply(Step::SkewWall(NODE, -STEP_BACK_MS), &mut run.checks)?;

    // What a node serves is compiled there, so the pointer comes back to it.
    run.deploy(APP, after)?;
    run.pointer_names(APP, FIRST)?;
    times_never_go_back(run, &rows_of(run)?)?;

    // A control log that does not read is a failure of its own, and no log that holds nothing.
    let other = control_of(OTHER_APP);
    run.propose(OTHER_APP, SECOND, FIRST)?;
    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    if run.sim.rot_stored_files(&other) == 0 {
        return run.fail(format!(
            "{other} had no files in the bucket to rot, so nothing is tested"
        ));
    }
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.call(&other, &control_body(&ControlRequest::Pointer))?;
    let world = run.sim.world();
    let nodes = world.nodes();
    let status = nodes
        .iter()
        .find(|view| view.id() == NODE)
        .map(|view| view.start_status(&other));
    let failed = status
        == Some(StartStatus::Failed {
            why: StartFailure::CorruptRecord,
        });
    if !failed {
        return run.fail(format!("a control log that does not read left its start at {status:?}"));
    }
    run.runs_under(&order("o0"), FIRST)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted_with(seed, on_one_node_with_nearly(), NoMore, script)
}
