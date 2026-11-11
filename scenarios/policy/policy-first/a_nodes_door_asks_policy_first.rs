//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! An app's actor with no files is answered at its node's door, with no claim, and what its door says is what its actor
//! would say, under the door its node's own program hands its machines. So on a node serving an app, someone with no
//! permit hears what the policy says at the door too: of a read, of a move and of a first move, with no trace left, and
//! the same again once the actor has files. Someone who may hears as ever: absent, the step's refusals, no trace, and a
//! first move that goes through claims and commits. The rest of the seed goes on under its faults.
use super::world::{
    Script, amount, anonymous, app_of_persons, carols_agent, could_not_start, id, person, read_body, reply_of, served,
    under_faults, with_faults,
};
use crate::Ending;
use temper_ir::kinds::policy::Who;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::outcome::{FailureCode, ReadOutcome, WriteOutcome};
use temper_kernel::refusal::{LetThrough, RefusedBy, WouldLetThrough};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Failure, Options, Schedule};

const TENANT: u128 = 7;
const APP: u128 = 71;
/// How many times the door is asked of nothing with faults going on, and how long each stretch of them lasts.
const ROUNDS: usize = 4;
const STEPS_A_ROUND: usize = 200;

fn actor_of(called: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{called}")
}

type Node = Script<ServedMachine>;

fn persons_pass() -> WouldLetThrough {
    WouldLetThrough::Callers {
        who: vec![LetThrough {
            who: Who::Caller(CallerKind::Person),
            on_condition: false,
        }],
    }
}

/// Nobody with no permit hears anything but the policy, with no trace left, while `actor` has no files.
fn strangers_at_the_door(run: &mut Node, actor: &str, id_of: &str, no_files: bool) -> Result<(), Failure> {
    for who in [carols_agent(), anonymous()] {
        let body = read_body(&who, id_of).or_else(|why| run.fail(why))?;
        let answered = run.at_the_door(actor, &body)?;
        if !matches!(
            answered.read_outcome(),
            Some(ReadOutcome::Failed {
                code: FailureCode::ReadRefused,
                ..
            })
        ) {
            return run.fail(format!(
                "{} holds no permit to read, and at the door heard {:?}",
                who.id().as_str(),
                answered.read_outcome()
            ));
        }
        for (action, given) in [("Hold", vec![]), ("File", amount(1)), ("File", amount(-1))] {
            let mut request = run.move_request(&who, action, id_of, &given);
            request.record = id(id_of);
            let body = request
                .to_bytes()
                .or_else(|why| run.fail(format!("no form: {why:?}")))?;
            let answered = run.at_the_door(actor, &body)?;
            let said = format!("{} moving {action} at the door", who.id().as_str());
            let (refused, position) = run.refusal_in(&answered, &said)?;
            if refused.reason != RefusedFor::PolicyRefused || position.is_some() {
                return run.fail(format!("{said} must hear the policy: {refused:?} at {position:?}"));
            }
            let says = refused
                .told
                .as_ref()
                .is_some_and(|told| told.refused_by == RefusedBy::NoStatement && told.would_pass == persons_pass());
            if !says {
                return run.fail(format!("{said} must read what the policy says: {refused:?}"));
            }
            if no_files {
                run.left_no_trace(actor, &said)?;
            }
        }
    }
    Ok(())
}

fn who_may_at_the_door(run: &mut Node, actor: &str, id_of: &str) -> Result<(), Failure> {
    let who = person("zoe");
    let body = read_body(&who, id_of).or_else(|why| run.fail(why))?;
    let answered = run.at_the_door(actor, &body)?;
    if !matches!(answered.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!("a person may read, and heard {:?}", answered.read_outcome()));
    }
    run.left_no_trace(actor, "a read by who may")?;

    let request = run.move_request(&who, "Hold", id_of, &[]);
    let body = request
        .to_bytes()
        .or_else(|why| run.fail(format!("no form: {why:?}")))?;
    let answered = run.at_the_door(actor, &body)?;
    let (refused, _) = run.refusal_in(&answered, "a person moving Hold on nothing")?;
    if refused.reason != RefusedFor::NoSuchRecord {
        return run.fail(format!("a person may Hold, and of nothing heard {refused:?}"));
    }
    run.left_no_trace(actor, "a move by who may")?;

    let request = run.move_request(&who, "File", id_of, &amount(-1));
    let body = request
        .to_bytes()
        .or_else(|why| run.fail(format!("no form: {why:?}")))?;
    let answered = run.at_the_door(actor, &body)?;
    let (refused, _) = run.refusal_in(&answered, "a person filing a debt")?;
    if !matches!(refused.reason, RefusedFor::Guard { .. }) {
        return run.fail(format!("a person may File, and of its guard heard {refused:?}"));
    }
    run.left_no_trace(actor, "a first move the step refuses")?;

    let request = run.move_request(&who, "File", id_of, &amount(1));
    let body = request
        .to_bytes()
        .or_else(|why| run.fail(format!("no form: {why:?}")))?;
    let answered = run.at_the_door(actor, &body)?;
    if !matches!(answered.write_outcome(), Some(WriteOutcome::Committed { .. }))
        || !matches!(reply_of(&answered), Some(MoveReply::Applied { .. }))
    {
        return run.fail(format!(
            "a first move a person may make heard {:?}",
            answered.write_outcome()
        ));
    }
    Ok(())
}

fn script(run: &mut Node) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_nodes_door_asks_policy_first");
    let called = format!("c{}", rng.choose(1_000));
    let actor = actor_of(&called);
    strangers_at_the_door(run, &actor, &called, true)?;
    who_may_at_the_door(run, &actor, &called)?;
    strangers_at_the_door(run, &actor, &called, false)?;
    let cases = [
        (actor_of("load-0"), "load-0".to_owned()),
        (actor_of("load-1"), "load-1".to_owned()),
    ];
    under_faults(run, &cases, &[carols_agent(), anonymous()])?;

    // The door says the same with the seed's faults going on around it.
    for round in 0..ROUNDS {
        run.sim.run_for(STEPS_A_ROUND, &mut run.ear)?;
        let called = format!("nothing-{round}");
        strangers_at_the_door(run, &actor_of(&called), &called, true)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        apps: vec![(actor_of("any"), HeldBundle::of(app_of_persons(), served()))],
        seam: true,
        ..with_faults()
    };
    let mut run = match Node::start(seed, options) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
