//! covers = ["S-TENANT-05", "S-VERIFY-02"]
//! route = "dst"
//!
//! A node serves an app it holds no bundle of only through that app's control actor, which is how a bundle gets
//! deployed and holds no record of the app's. Any other actor of that app fails its start with a typed failure, and no
//! call of it is answered or leaves a row, while the app the node does hold serves beside it (S-TENANT-05).
//!
//! The control actor starts there as it does anywhere. Its pointer names nothing, since nothing is served. A proposal
//! is journaled, its admission ends, and a deploy of it is refused as not compiled here and moves nothing, whatever the
//! verdict said. A caller that may not deploy is refused first. What its log holds it reads again after a restart, as
//! found, and a proposal the restart left with no end ends unknown. All of this holds under the seed's faults.
use super::deploying::{
    APP, FIRST, NEVER, NODE, OTHER_APP, PAST_ANY_LEASE_MS, Rule, Run, SECOND, a_person, anonymous, control_body,
    control_of, held, move_body, on_one_node, order, other_order, read_body, scripted_with, verdict,
};
use crate::Ending;
use temper_kernel::commit::MoveReply;
use temper_kernel::control::{AdmissionOutcome, ControlRefusal, ControlReply, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::start::{ReadAnswer, StartFailure, StartStatus};
use temper_sim::{Event, Failure, Options, Request, Schedule, Step};

const STEPS_UNDER_FAULTS: usize = 1_500;
const THERE: &str = "there";
const HERE: &str = "here";

/// What a seed asks under faults, and what it may never hear.
#[derive(Debug, Default)]
struct OnlyTheControlActor {
    keys: u64,
}

impl Rule for OnlyTheControlActor {
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        if let Event::Answered { actor, reply, .. } = event
            && *actor == other_order(THERE)
        {
            return Err(format!(
                "{actor} is of an app this node holds no bundle of, and it answered {reply:?}"
            ));
        }
        Ok(())
    }

    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.keys += 1;
        let there = other_order(THERE);
        let (actor, body) = match rng.choose(4) {
            0 => (
                there.clone(),
                move_body("Touch", &there, &format!("work-{}", self.keys)),
            ),
            1 => (there.clone(), read_body(&there)),
            2 => (control_of(OTHER_APP), control_body(&ControlRequest::Pointer)),
            _ => (
                order(HERE),
                move_body("Touch", &order(HERE), &format!("work-{}", self.keys)),
            ),
        };
        Some(Request { actor, body })
    }
}

type Script = Run<OnlyTheControlActor>;

fn status_of(run: &Script, actor: &str) -> Result<StartStatus, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    match nodes.iter().find(|view| view.id() == NODE) {
        Some(node) => Ok(node.start_status(actor)),
        None => run.fail("the one node is gone"),
    }
}

/// The actor must have failed its start for want of a bundle, and hold no log.
fn holds_nothing(run: &Script, actor: &str) -> Result<(), Failure> {
    let status = status_of(run, actor)?;
    if status
        != (StartStatus::Failed {
            why: StartFailure::RecoveryFailed,
        })
    {
        return run.fail(format!(
            "{actor} has no bundle here, and its start stands at {status:?}"
        ));
    }
    let world = run.sim.world();
    let nodes = world.nodes();
    let rows = nodes
        .iter()
        .find(|view| view.id() == NODE)
        .map(|view| view.rows(actor, LOG_PREFIX));
    if let Some(Ok(Some(rows))) = rows
        && !rows.is_empty()
    {
        return run.fail(format!("{actor} has no bundle here, and it holds {} rows", rows.len()));
    }
    Ok(())
}

/// Calls of an actor of an app this node holds no bundle of end in no answer from it.
fn calls_end_unanswered(run: &mut Script) -> Result<(), Failure> {
    let there = other_order(THERE);
    let key = run.key();
    for body in [move_body("Open", &there, &key), read_body(&there)] {
        let ended = run.call(&there, &body)?;
        if let Some(reply) = ended.map(|ended| ended.reply)
            && reply.is_ok()
        {
            return run.fail(format!("{there} has no bundle here, and a call was answered {reply:?}"));
        }
    }
    holds_nothing(run, &there)
}

fn refused(run: &mut Script, request: &ControlRequest, reason: &ControlRefusal) -> Result<(), Failure> {
    match run.control(OTHER_APP, request)? {
        ControlReply::Refused { reason: heard } if heard == *reason => Ok(()),
        other => run.fail(format!(
            "{request:?} must be refused as {reason:?}, and answered {other:?}"
        )),
    }
}

fn pointer_names_nothing(run: &mut Script) -> Result<(), Failure> {
    let pointer = run.pointer(OTHER_APP)?;
    if pointer != (String::new(), 0) {
        return run.fail(format!("a node with no bundle has a pointer naming {pointer:?}"));
    }
    Ok(())
}

fn control_is_ready(run: &Script, read: ReadAnswer) -> Result<(), Failure> {
    let control = control_of(OTHER_APP);
    let status = status_of(run, &control)?;
    if status != (StartStatus::Ready { read }) {
        return run.fail(format!(
            "{control} starts with no bundle, reading {read:?}, and its start stands at {status:?}"
        ));
    }
    Ok(())
}

/// Everything a control actor does on a node with no bundle, up to a deploy.
fn control_goes_as_far_as_it_can(run: &mut Script) -> Result<u64, Failure> {
    pointer_names_nothing(run)?;
    control_is_ready(run, ReadAnswer::Absent)?;
    let by_no_one = ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: String::new(),
        principal: anonymous(),
        key: run.key(),
    };
    refused(run, &by_no_one, &ControlRefusal::Caller)?;
    let proposal = run.propose(OTHER_APP, SECOND, "")?;
    let refused_one = run.propose(OTHER_APP, NEVER, "")?;
    let refused_end = run.end_admission(OTHER_APP, refused_one, verdict(NEVER, false))?;
    if !matches!(refused_end, AdmissionOutcome::Refused { .. }) {
        return run.fail(format!("a verdict that refuses ended an admission {refused_end:?}"));
    }
    let ended = run.end_admission(OTHER_APP, proposal, verdict(SECOND, true))?;
    if ended != AdmissionOutcome::Admitted {
        return run.fail(format!("a verdict that admits ended an admission {ended:?}"));
    }
    let deploy = run.deploy_request(proposal);
    refused(run, &deploy, &ControlRefusal::NotCompiled)?;
    let refused_deploy = run.deploy_request(refused_one);
    refused(run, &refused_deploy, &ControlRefusal::NotAdmitted)?;
    refused(
        run,
        &ControlRequest::AnswerOf { deploy: proposal },
        &ControlRefusal::NoSuchProposal,
    )?;
    pointer_names_nothing(run)?;
    run.propose(OTHER_APP, SECOND, "")
}

fn every_node_restarts(run: &mut Script) -> Result<(), Failure> {
    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.sim.apply(Step::Advance(PAST_ANY_LEASE_MS), &mut run.checks)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)
}

fn script(run: &mut Script) -> Result<(), Failure> {
    run.commits("Open", &order(HERE))?;
    calls_end_unanswered(run)?;
    let open_ended = control_goes_as_far_as_it_can(run)?;
    run.propose(APP, SECOND, FIRST)?;
    run.runs_under(&order(HERE), FIRST)?;
    let (control, moved) = (control_of(OTHER_APP), run.log(&control_of(OTHER_APP))?);
    if moved
        .iter()
        .any(|commit| commit.written.iter().any(|one| one.record.as_str() == "Pointer"))
    {
        return run.fail(format!("{control} moved its pointer with nothing compiled"));
    }

    every_node_restarts(run)?;
    let after = run.admission_of(OTHER_APP, open_ended)?;
    if after != AdmissionOutcome::Unknown {
        return run.fail(format!("a proposal a restart left with no end stands at {after:?}"));
    }
    pointer_names_nothing(run)?;
    control_is_ready(run, ReadAnswer::Found)?;
    let held_status = status_of(run, &control_of(APP))?;
    if !matches!(
        held_status,
        StartStatus::Starting
            | StartStatus::Ready {
                read: ReadAnswer::Found
            }
    ) {
        return run.fail(format!(
            "the held app's control actor holds a log, and its start stands at {held_status:?}"
        ));
    }
    calls_end_unanswered(run)?;
    run.runs_under(&order(HERE), FIRST)?;
    let held_control = run.control(APP, &ControlRequest::Pointer)?;
    let held_status = status_of(run, &control_of(APP))?;
    if held_status
        != (StartStatus::Ready {
            read: ReadAnswer::Found,
        })
    {
        return run.fail(format!(
            "the held app's control actor holds a log, and its start stands at {held_status:?}"
        ));
    }
    if !matches!(held_control, ControlReply::Pointer { ref bundle, .. } if bundle == FIRST) {
        return run.fail(format!("the held app's pointer answered {held_control:?}"));
    }

    run.sim.run(&mut run.checks)?;
    run.sim.quiet(&mut run.checks)?;
    let answered = run.ask_again(&order(HERE), &move_body("Touch", &order(HERE), "after-the-faults"))?;
    if !matches!(
        MoveReply::from_bytes(&answered),
        Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
    ) {
        return run.fail("the app this node holds did not serve once the faults had ended");
    }
    let principal = a_person();
    let last = ControlRequest::Propose {
        bundle: SECOND.to_owned(),
        parent: String::new(),
        principal,
        key: "after-the-faults".to_owned(),
    };
    if !matches!(run.control(OTHER_APP, &last)?, ControlReply::Proposed { .. }) {
        return run.fail("the control actor took no proposal once the faults had ended");
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        apps: vec![(control_of(APP), held())],
        ..on_one_node(STEPS_UNDER_FAULTS)
    };
    scripted_with(seed, options, OnlyTheControlActor::default(), script)
}
