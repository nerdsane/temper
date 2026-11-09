//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! The app serves its old hash with no gap while admission runs and across the flip (L2-183, and the 11 s of 503s
//! of a control install). The proposal is answered with its admission still running. While it runs, and once it
//! has admitted, reads find and moves commit under the old hash, since admitting is not deploying. Reads and moves
//! go out with the deploy, and each is answered, with no actor reloaded or unloaded and no call failing. After the
//! answer, a new move runs under the new hash, with its record just as it was.
use super::deploying::{
    APP, FIRST, NoMore, Run, SECOND, Tally, control_body, control_of, move_body, name, order, read_body, scripted,
    verdict,
};
use crate::Ending;
use temper_kernel::commit::MoveReply;
use temper_kernel::control::{AdmissionOutcome, ControlReply};
use temper_kernel::outcome::{CallEnded, ReadOutcome, read_outcome};
use temper_sim::Failure;

const ORDERS: [&str; 3] = ["o0", "o1", "o2"];
/// How long calls that went out together may take, past what the work alone needs, in seconds.
const MOST_SECONDS: usize = 30;
const A_SECOND_MS: u64 = 1_000;

/// Every order reads, and takes a move, under this bundle.
fn serves(run: &mut Run<NoMore>, bundle: &str) -> Result<(), Failure> {
    for one in ORDERS {
        run.read(&order(one))?;
        run.runs_under(&order(one), bundle)?;
    }
    Ok(())
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    for one in ORDERS {
        run.commits("Open", &order(one))?;
    }
    let proposal = run.propose(APP, SECOND, FIRST)?;
    if run.admission_of(APP, proposal)? != AdmissionOutcome::Running {
        return run.fail("a proposal's answer came with its admission no longer running");
    }
    serves(run, FIRST)?;
    let outcome = run.end_admission(APP, proposal, verdict(SECOND, true))?;
    if outcome != AdmissionOutcome::Admitted {
        return run.fail(format!("an admitting verdict ended its admission {outcome:?}"));
    }
    run.pointer_names(APP, FIRST)?;
    serves(run, FIRST)?;

    // The flip, with reads and moves going out beside it.
    run.checks.tally = Tally::default();
    let deploy = run.deploy_request(proposal);
    let burst: Vec<(String, Vec<u8>)> = ORDERS
        .iter()
        .flat_map(|one| {
            let actor = order(one);
            let reads = (actor.clone(), read_body(&actor));
            let moves = (actor.clone(), move_body("Touch", &actor, &format!("flip-{one}")));
            [reads, moves]
        })
        .collect();
    run.send(&control_of(APP), &control_body(&deploy))?;
    for (actor, body) in &burst {
        run.send(actor, body)?;
    }
    run.settle()?;
    for _ in 0..MOST_SECONDS {
        if run.checks.tally.ended.len() > burst.len() {
            break;
        }
        run.pass(A_SECOND_MS)?;
    }

    let tally = &run.checks.tally;
    let mut position = None;
    let mut failed = Vec::new();
    for ended in &tally.ended {
        match &ended.reply {
            Err(said) => failed.push(format!("{} said {said}", ended.actor)),
            Ok(reply) if ended.actor == control_of(APP) => match ControlReply::from_bytes(reply) {
                Ok(ControlReply::Committed { position: at }) => position = Some(at),
                other => failed.push(format!("the deploy answered {other:?}")),
            },
            Ok(reply) => {
                let moved = matches!(MoveReply::from_bytes(reply), Ok(MoveReply::Applied { .. }));
                let read = read_outcome(&ended.actor, CallEnded::Replied(reply));
                let found = matches!(read, ReadOutcome::Found { .. });
                if !moved && !found {
                    failed.push(format!(
                        "a call on {} across the flip was answered {reply:?}",
                        ended.actor
                    ));
                }
            }
        }
    }
    if !failed.is_empty() {
        return run.fail(format!("across the flip: {failed:?}"));
    }
    let ended_count = tally.ended.len();
    if ended_count != burst.len() + 1 {
        return run.fail(format!(
            "{} calls went out across the flip, and {ended_count} ended",
            burst.len() + 1
        ));
    }
    if !tally.restores.is_empty() || !tally.unloads.is_empty() {
        return run.fail(format!(
            "a deploy reloaded {:?} and unloaded {:?}",
            tally.restores, tally.unloads
        ));
    }
    let Some(position) = position else {
        return run.fail("a deploy across the flip was never answered with its position");
    };

    let answered = run.answered(APP, position)?;
    if answered != SECOND {
        return run.fail(format!("a deploy of {SECOND} was answered as one of {answered}"));
    }
    if !run.checks.tally.restores.is_empty() {
        return run.fail(format!("a deploy reloaded {:?}", run.checks.tally.restores));
    }
    for one in ORDERS {
        let fields = run.read(&order(one))?;
        if !fields.contains_key(&name("served_by")) {
            return run.fail(format!("{one} lost what it held across the flip: {fields:?}"));
        }
    }
    serves(run, SECOND)
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, NoMore, script)
}
