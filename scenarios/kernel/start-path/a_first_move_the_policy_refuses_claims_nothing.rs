//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A caller the app's policy doesn't let make a first move is answered at the door, with no claim, activation or
//! snapshot, as a first move the step refuses is: otherwise anyone may make a node claim an actor, by name, for each
//! request it refuses. This runs as a node's program configures one, through the door a real node asks at, with the
//! door's policy made of the bundle the node holds of that app. The refused name is left free, so a move this caller may
//! make still commits on it, and the door says the same with the seed's faults going on around it.
use super::starting::{BUNDLE, CONTROL_POSITION, Heard, Run, actor_of, app, move_of, name, scripted};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::What;
use temper_kernel::commit::{RefusedFor, Serving};
use temper_kernel::outcome::WriteOutcome;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Failure, Options, Request};

type Script = Run<ServedMachine>;

const TENANT: u128 = 3;
const APP: u128 = 23;
/// How many times the door is asked with faults going on, and how long each stretch of them lasts.
const ROUNDS: usize = 5;
const STEPS_A_ROUND: usize = 300;
/// What this caller's agent may move. `Hold` is a first move it may not make.
const PERMITTED: [&str; 2] = ["Open", "Note"];

/// The orders' app, where this caller may do only what's permitted here.
fn refusing_app() -> App {
    let mut app = app();
    for statement in &mut app.policy.statements {
        if let What::Moves { actions, .. } = &mut statement.what {
            actions.retain(|one| PERMITTED.iter().any(|kept| one.0 == name(kept)));
        }
    }
    app
}

fn is_the_policys(told: Option<&WriteOutcome>) -> bool {
    matches!(
        told,
        Some(WriteOutcome::Refused {
            reason: RefusedFor::PolicyRefused,
            ..
        })
    )
}

fn is_refused(run: &mut Script, actor: &str, action: &str, key: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &move_of(action, actor, key))?;
    run.left_no_trace(actor, "a first move the policy refuses")?;
    let told = ended.write_outcome();
    if !is_the_policys(told.as_ref()) {
        return run.fail(format!(
            "{action} on {actor}, which the policy refuses, was told {told:?}"
        ));
    }
    Ok(())
}

fn commits(run: &mut Script, actor: &str, action: &str, key: &str) -> Result<(), Failure> {
    let ended = run.through_the_door(actor, &move_of(action, actor, key))?;
    let told = ended.write_outcome();
    if !matches!(told, Some(WriteOutcome::Committed { .. })) {
        return run.fail(format!(
            "{action} on {actor} is a first move this caller may make, and through the door it was told {told:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let of_app = |called: &str| actor_of(TENANT, APP, called);

    is_refused(run, &of_app("refused"), "Hold", "hold-refused")?;
    // Nothing of a refusal stands in the way of what this caller may do on that name.
    commits(run, &of_app("refused"), "Open", "open-refused")?;

    // The same with the seed's faults going on around the door.
    let real = of_app("refused");
    for round in 0..ROUNDS {
        run.heard.sends(Request {
            actor: real.clone(),
            body: move_of("Note", &real, &format!("work-{round}")),
        });
        run.sim.run(&mut run.heard)?;
        is_refused(
            run,
            &of_app(&format!("refused-{round}")),
            "Hold",
            &format!("hold-{round}"),
        )?;
    }
    run.sim.quiet(&mut run.heard)?;
    for round in 0..ROUNDS {
        run.left_no_trace(
            &of_app(&format!("refused-{round}")),
            "a first move refused under faults",
        )?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    };
    let options = Options {
        steps: STEPS_A_ROUND,
        apps: vec![(actor_of(TENANT, APP, "any"), HeldBundle::of(refusing_app(), serving))],
        ..Options::as_a_node_runs()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
