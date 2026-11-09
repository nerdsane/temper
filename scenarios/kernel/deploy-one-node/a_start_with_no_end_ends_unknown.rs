//! covers = ["S-VERIFY-02"]
//! route = "dst"
//!
//! A node started with an app's bundle dies at every point of a proposal, its admission's end and its deploy, one point per run, while
//! another app's moves run beside them. A proposal whose admission began and never ended ends unknown and is
//! refused, and a deploy of it is refused. Whatever the point, the pointer names the old hash, or the new one if
//! its deploy committed, and nothing else, so a deploy is not lost at a restart; moves on both apps still commit; and
//! the app is not stuck, since a new proposal can go all the way to the log (L2-194, L2-069).
use super::deploying::{
    APP, FIRST, NODE, NoMore, PAST_ANY_LEASE_MS, Run, SECOND, THIRD, a_person, control_body, control_of, ended,
    move_body, on_one_node, order, other_order, verdict,
};
use crate::Ending;
use crate::workload::folded;
use temper_kernel::control::{AdmissionOutcome, ControlRefusal, ControlReply, ControlRequest, pointer_moves};
use temper_sim::{Failure, Step};

/// How many transitions apart the points are, and how many runs a sweep may take to come out the far side.
const STRIDE: usize = 17;
const MOST_RUNS: usize = 200;
/// How many times a holder is given past any lease to end what a dead life began.
const MOST_WAITS: usize = 10;

/// How far the flow got before the crash.
#[derive(Debug, Default)]
struct Got {
    proposal: Option<u64>,
    end_sent: bool,
    finished: bool,
}

fn reply_of(run: &Run<NoMore>, since: usize) -> Option<ControlReply> {
    let control = control_of(APP);
    let mut ended = run.checks.tally.ended.iter().skip(since);
    let mine = ended.find(|one| one.actor == control)?;
    ControlReply::from_bytes(mine.reply.as_ref().ok()?).ok()
}

/// Sends this and moves work along until nothing is left to do or the transition comes, with what it answered.
fn step(run: &mut Run<NoMore>, request: &ControlRequest, crash_at: usize) -> Result<Option<ControlReply>, Failure> {
    let since = run.checks.tally.ended.len();
    run.send(&control_of(APP), &control_body(request))?;
    run.sim
        .drive(&mut run.checks, |_| true, |world| world.transition() >= crash_at)?;
    Ok(reply_of(run, since))
}

/// The flow, until the crash comes or it ends.
fn flow(run: &mut Run<NoMore>, crash_at: usize) -> Result<Got, Failure> {
    let mut got = Got::default();
    let propose = ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: FIRST.to_owned(),
        principal: a_person(),
        key: "crashed".to_owned(),
    };
    run.send(
        &other_order("beside"),
        &move_body("Touch", &other_order("beside"), "beside-1"),
    )?;
    let Some(ControlReply::Proposed { position }) = step(run, &propose, crash_at)? else {
        return Ok(got);
    };
    got.proposal = Some(position);
    let end = ControlRequest::EndAdmission {
        proposal: position,
        verdict: verdict(SECOND, true),
    };
    run.send(
        &other_order("beside"),
        &move_body("Touch", &other_order("beside"), "beside-2"),
    )?;
    got.end_sent = true;
    let Some(ControlReply::Admission { .. }) = step(run, &end, crash_at)? else {
        return Ok(got);
    };
    let deploy = run.deploy_request(position);
    let Some(ControlReply::Committed { .. }) = step(run, &deploy, crash_at)? else {
        return Ok(got);
    };
    got.finished = run.sim.world().transition() < crash_at;
    Ok(got)
}

/// One run that dies this many transitions into the flow. Comes back with whether it died inside the flow.
fn dies_at(run: &mut Run<NoMore>, after: usize) -> Result<bool, Failure> {
    run.commits("Open", &order("kept"))?;
    run.commits("Open", &other_order("beside"))?;
    let crash_at = run.sim.world().transition() + after;
    let got = flow(run, crash_at)?;
    if got.finished {
        return Ok(false);
    }
    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.settle()?;

    // Nothing half-applied: it names the old hash, or the new one with one deploy in its log.
    let (head, _) = run.pointer(APP)?;
    let moves = pointer_moves(&run.log(&control_of(APP))?);
    match (head.as_str(), moves.len()) {
        (FIRST, 0) | (SECOND, 1) => {}
        _ => {
            return run.fail(format!(
                "after a crash the pointer names {head}, with these moves: {moves:?}"
            ));
        }
    }
    run.commits("Touch", &order("kept"))?;
    run.runs_under(&other_order("beside"), FIRST)?;

    // A start with no end ends unknown, and the proposal is refused.
    if let (Some(proposal), FIRST) = (got.proposal, head.as_str()) {
        let mut outcome = run.admission_of(APP, proposal)?;
        for _ in 0..MOST_WAITS {
            if outcome != AdmissionOutcome::Running {
                break;
            }
            run.pass(PAST_ANY_LEASE_MS)?;
            outcome = run.admission_of(APP, proposal)?;
        }
        match outcome {
            AdmissionOutcome::Unknown => {
                let deploy = ControlRequest::Deploy {
                    proposal,
                    principal: a_person(),
                    key: run.key(),
                };
                match run.control(APP, &deploy)? {
                    ControlReply::Refused {
                        reason: ControlRefusal::NotAdmitted,
                    } => {}
                    other => return run.fail(format!("a deploy of a proposal that ended unknown answered {other:?}")),
                }
            }
            AdmissionOutcome::Admitted if got.end_sent => {}
            other => {
                return run.fail(format!(
                    "a proposal whose admission's holder died stands at {other:?}, its end sent: {}",
                    got.end_sent
                ));
            }
        }
    }

    // The app is not stuck.
    let next = if head == SECOND { THIRD } else { SECOND };
    run.deployed(APP, next, &head)?;
    run.pointer_names(APP, next)?;
    Ok(true)
}

pub fn run(seed: u64) -> Ending {
    let mut traces = Vec::new();
    let first_point = usize::try_from(seed).unwrap_or_default() % STRIDE;
    for at in 0..MOST_RUNS {
        let mut one = match Run::start(seed, on_one_node(0), NoMore) {
            Ok(one) => one,
            Err(failure) => return Ending::failed(failure.trace, failure.message),
        };
        match dies_at(&mut one, first_point + at * STRIDE) {
            Ok(true) => traces.push(one.sim.trace_hash()),
            Ok(false) => {
                traces.push(one.sim.trace_hash());
                return Ending::passed(folded(&traces));
            }
            Err(failure) => return ended(&one, Some(failure)),
        }
    }
    Ending::failed(
        folded(&traces),
        format!("the flow still had not ended after {MOST_RUNS} runs"),
    )
}
