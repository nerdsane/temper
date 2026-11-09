//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A node serves many apps, each under its own bundle, and what its door says of an actor with no files is that app's
//! to say: the same request can be a first move in one app and undeclared in the next. Here one app's bundle declares
//! `Open` and not `Hold`, and the other's `Hold` and not `Open`. Through the door, each first move claims and commits in
//! the app that declares it and is refused with no claim in the app that doesn't, and a read of nothing is absent with
//! no claim in both. The door says the same with the seed's faults going on around it.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, Run, actor_of, app, move_of, name, on_the_seam, read_of, scripted,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_kernel::commit::Serving;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Failure, Options, Request};

type Script = Run<ServedMachine>;

const TENANT: u128 = 3;
/// Its bundle declares `Open` and not `Hold`.
const OPENS_APP: u128 = 21;
/// Its bundle declares `Hold` and not `Open`.
const HOLDS_APP: u128 = 22;
/// How many times the door is asked of nothing with faults going on, and how long each stretch of them lasts.
const ROUNDS: usize = 5;
const STEPS_A_ROUND: usize = 300;

fn without(action: &str) -> App {
    let mut app = app();
    app.actions.retain(|one| one.name != name(action));
    app
}

fn held(app: App) -> HeldBundle {
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    };
    HeldBundle::of(app, serving)
}

/// This first move commits in the app that declares it, through the door.
fn commits(run: &mut Script, actor: &str, action: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &move_of(action, actor, &format!("{action}-{actor}")))?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!(
            "{action} is a first move of {actor}'s bundle, and through the door it was told {:?}",
            ended.write_outcome()
        ));
    }
    Ok(())
}

/// This move is one the actor's bundle does not declare, so the door refuses it with no claim.
fn is_refused(run: &mut Script, actor: &str, action: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &move_of(action, actor, &format!("{action}-{actor}")))?;
    run.left_no_trace(actor, "a move its bundle does not declare")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!(
            "{action} is not in {actor}'s bundle, and through the door it was told {:?}",
            ended.write_outcome()
        ));
    }
    Ok(())
}

fn is_absent(run: &mut Script, actor: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &read_of(actor))?;
    run.left_no_trace(actor, "a read")?;
    if !matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. })) {
        return run.fail(format!(
            "a read of {actor}, which has no files, was told {:?}",
            ended.read_outcome()
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let of_opens = |called: &str| actor_of(TENANT, OPENS_APP, called);
    let of_holds = |called: &str| actor_of(TENANT, HOLDS_APP, called);

    is_absent(run, &of_opens("nothing"))?;
    is_absent(run, &of_holds("nothing"))?;
    is_refused(run, &of_opens("refused"), "Hold")?;
    is_refused(run, &of_holds("refused"), "Open")?;
    commits(run, &of_opens("real"), "Open")?;
    commits(run, &of_holds("real"), "Hold")?;

    // The same with the seed's faults going on around the door.
    let real = of_opens("real");
    for round in 0..ROUNDS {
        run.heard.sends(Request {
            actor: real.clone(),
            body: move_of("Note", &real, &format!("work-{round}")),
        });
        run.sim.run(&mut run.heard)?;
        is_absent(run, &of_opens(&format!("nothing-{round}")))?;
        is_refused(run, &of_holds(&format!("refused-{round}")), "Open")?;
    }
    run.sim.quiet(&mut run.heard)?;
    for round in 0..ROUNDS {
        run.left_no_trace(&of_opens(&format!("nothing-{round}")), "a read under faults")?;
        run.left_no_trace(&of_holds(&format!("refused-{round}")), "a move under faults")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS_A_ROUND,
        apps: vec![
            (actor_of(TENANT, OPENS_APP, "any"), held(without("Hold"))),
            (actor_of(TENANT, HOLDS_APP, "any"), held(without("Open"))),
        ],
        ..on_the_seam()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
