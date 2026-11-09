//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A platform log is an actor like any other, and a start is excused its first snapshot only for an actor that exists.
//! So a read or a move that isn't a first move, on a platform log with no files, is answered through the door with its
//! code and leaves no claim, activation or snapshot: the cluster's log before its first start, and a tenant's log once
//! the tenant is made and nothing has been written to it. A listing that fails is a typed failure. A first move goes
//! through and claims as ever. The door says the same with the seed's faults going on around it.
use super::starting::{Heard, Platform, keys, on_the_seam, position_value, scripted};
use crate::Ending;
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, Value, field, tenant_in, tenant_value,
};
use temper_sim::{Event, Failure, Options};

const ISSUER: &str = "https://acme.example/people";
const AUDIENCE: &str = "records";
/// How many times the door is asked of nothing with faults going on, and how long each stretch of them lasts.
const ROUNDS: usize = 5;
const STEPS_A_ROUND: usize = 300;

fn pair() -> Vec<(String, Value)> {
    vec![
        (field::ISSUER.to_owned(), Value::Text(ISSUER.to_owned())),
        (field::AUDIENCE.to_owned(), Value::Text(AUDIENCE.to_owned())),
    ]
}

fn door_says(
    run: &mut Platform,
    log: &str,
    action: PlatformAction,
    input: Vec<(String, Value)>,
) -> Result<PlatformReply, Failure> {
    let body = run.platform_ask(action, input)?;
    let ended = run.through_the_door(log, &body)?;
    let Event::Answered { reply, .. } = &ended else {
        return run.fail(format!(
            "{} on {log} through the door ended as {ended:?}",
            action.word()
        ));
    };
    match PlatformReply::from_bytes(reply) {
        Ok(reply) => Ok(reply),
        Err(why) => run.fail(format!("a platform form did not read: {}", why.0)),
    }
}

/// Asked of a log with no files, the door says there is no such thing, and nothing of the log comes of it.
fn says_none_and_leaves_no_trace(
    run: &mut Platform,
    log: &str,
    action: PlatformAction,
    input: Vec<(String, Value)>,
) -> Result<(), Failure> {
    let told = door_says(run, log, action, input)?;
    run.left_no_trace(log, action.word())?;
    let none = PlatformRefusal::NoSuch;
    if !matches!(&told, PlatformReply::Refused { reason, .. } if *reason == none) {
        return run.fail(format!(
            "{} on {log}, which has no files, was told {told:?}",
            action.word()
        ));
    }
    Ok(())
}

fn script(run: &mut Platform) -> Result<(), Failure> {
    says_none_and_leaves_no_trace(run, CLUSTER_LOG, PlatformAction::ReadPlatformIssuer, vec![])?;

    let made = door_says(run, CLUSTER_LOG, PlatformAction::CreateTenant, vec![])?;
    let PlatformReply::Applied { made, .. } = &made else {
        return run.fail(format!("a first move on the cluster's log was told {made:?}"));
    };
    if run.sim.world().stored_files(CLUSTER_LOG).is_empty() {
        return run.fail("a first move on the cluster's log stored nothing");
    }
    let (Some(tenant), Some(Value::Text(log))) = (
        made.get(&super::starting::name(field::TENANT)).and_then(tenant_in),
        made.get(&super::starting::name(field::LOG)),
    ) else {
        return run.fail(format!("a new tenant's reply reads {made:?}"));
    };
    let log = log.clone();

    says_none_and_leaves_no_trace(run, &log, PlatformAction::ReadBinding, pair())?;
    let mut rotate = pair();
    rotate.push((field::KEYS.to_owned(), keys(2)));
    says_none_and_leaves_no_trace(run, &log, PlatformAction::RotateKeys, rotate)?;

    // A listing that fails says nothing of what is there, so nothing is said to be absent.
    run.sim.fail_listings(true);
    let body = run.platform_ask(PlatformAction::ReadBinding, pair())?;
    let ended = run.through_the_door(&log, &body)?;
    run.left_no_trace(&log, "a read whose listing failed")?;
    if !matches!(ended, Event::NotAnswered { .. }) {
        return run.fail(format!("a read of {log} whose listing failed ended as {ended:?}"));
    }
    run.sim.fail_listings(false);

    // The same with the seed's faults going on around the door.
    for _ in 0..ROUNDS {
        run.sim.run(&mut run.heard)?;
        says_none_and_leaves_no_trace(run, &log, PlatformAction::ReadBinding, pair())?;
    }
    run.sim.quiet(&mut run.heard)?;
    run.left_no_trace(&log, "a read under faults")?;

    // A first move on that log goes through, and then a read finds what it left.
    let mut claim = pair();
    claim.push((field::TENANT.to_owned(), tenant_value(tenant)));
    let at = match run.ask_log(CLUSTER_LOG, PlatformAction::ClaimPair, claim)? {
        PlatformReply::Applied { position, .. } => position,
        other => return run.fail(format!("a claim was told {other:?}")),
    };
    let mut bind = pair();
    bind.push((field::KEYS.to_owned(), keys(1)));
    bind.push((field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)));
    bind.push((field::MANAGES_APPS.to_owned(), Value::Bool(false)));
    bind.push((field::CLAIM_POSITION.to_owned(), position_value(at)));
    let bound = door_says(run, &log, PlatformAction::BindIssuer, bind)?;
    if !matches!(bound, PlatformReply::Applied { .. }) {
        return run.fail(format!("a first move on {log} through the door was told {bound:?}"));
    }
    let found = door_says(run, &log, PlatformAction::ReadBinding, pair())?;
    if !matches!(found, PlatformReply::Found { .. }) {
        return run.fail(format!(
            "a read of {log} with files through the door was told {found:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_A_ROUND,
        ..on_the_seam()
    };
    scripted::<PlatformMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
