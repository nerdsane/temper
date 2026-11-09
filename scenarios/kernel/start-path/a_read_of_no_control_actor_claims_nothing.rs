//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A start is excused its first snapshot only for an actor that exists, and an app's control actor is an actor like any
//! other. So a read on a control actor with no files, of its pointer, an admission or an answer, is answered through
//! the door and leaves no claim, activation or snapshot, whether or not its node holds a bundle of its app. Those same
//! bytes are nothing to an ordinary actor with no files, and they claim that one no more. A first move, a proposal,
//! goes through and claims as ever, and the pointer of a control actor with files is read from its log. The door says
//! the same with the seed's faults going on around it.
use super::starting::{
    CONTROL_POSITION, Heard, Run, actor_of, app, app_prefix, move_of, on_the_seam, scripted, the_agent,
};
use crate::Ending;
use temper_kernel::commit::Serving;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, Options, Request};

type Script = Run<ServedMachine>;

/// The hash of the bundle these actors run under, and of a later one proposed on it: a proposal names bundles by
/// their hashes (S-DOOR-09).
const SERVED: &str = "5e4f0f0c5a0d8b7e9c1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f";
const LATER: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

const TENANT: u128 = 3;
const APP: u128 = 41;
/// An app no node holds a bundle of.
const NO_BUNDLE_APP: u128 = 42;
/// The first of the apps asked of with faults going on.
const FIRST_UNDER_FAULTS: u128 = 50;
/// How many times the door is asked of nothing with faults going on, and how long each stretch of them lasts.
const ROUNDS: u128 = 5;
const STEPS_A_ROUND: usize = 300;

fn body_of(request: &ControlRequest) -> Vec<u8> {
    request.to_bytes().expect("a control actor's request has a form")
}

/// What a control actor is asked that only reads.
fn reads() -> [(&'static str, Vec<u8>); 3] {
    [
        ("a read of its pointer", body_of(&ControlRequest::Pointer)),
        (
            "a read of an admission",
            body_of(&ControlRequest::AdmissionOf { proposal: 1 }),
        ),
        ("a read of an answer", body_of(&ControlRequest::AnswerOf { deploy: 1 })),
    ]
}

fn control_of(app: u128) -> String {
    format!("{}{CONTROL_ACTOR}", app_prefix(TENANT, app))
}

/// How this control actor's door answered, in its own form.
fn door_answers(run: &mut Script, control: &str, asked: &str, body: &[u8]) -> Result<ControlReply, Failure> {
    let ended = run.through_the_door(control, body)?;
    let Event::Answered { reply, .. } = &ended else {
        return run.fail(format!("{asked} on {control}, through the door, ended as {ended:?}"));
    };
    match ControlReply::from_bytes(reply) {
        Ok(reply) => Ok(reply),
        Err(why) => run.fail(format!(
            "{asked} on {control}, through the door, was answered in no control actor's form: {why:?}"
        )),
    }
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let control = control_of(APP);
    for (asked, body) in reads() {
        door_answers(run, &control, asked, &body)?;
        run.left_no_trace(&control, asked)?;
    }

    // An app no node holds a bundle of says what it can, and nothing it is asked is any reason to claim.
    let no_bundle = control_of(NO_BUNDLE_APP);
    for (asked, body) in reads() {
        run.through_the_door(&no_bundle, &body)?;
        run.left_no_trace(&no_bundle, asked)?;
    }

    // What reads as a control actor's request is no reason to send an ordinary actor anywhere.
    let order = actor_of(TENANT, APP, "nothing");
    for (asked, body) in reads() {
        run.through_the_door(&order, &body)?;
        run.left_no_trace(&order, asked)?;
    }

    // A first move goes through as ever, and then the pointer is the log's to say.
    let proposal = ControlRequest::Propose {
        bundle: LATER.to_owned(),
        parent: SERVED.to_owned(),
        principal: the_agent(),
        key: "a-proposal".to_owned(),
    };
    let told = door_answers(run, &control, "a proposal", &body_of(&proposal))?;
    if !matches!(told, ControlReply::Proposed { .. }) {
        return run.fail(format!("a first move of {control} was told {told:?}"));
    }
    let told = door_answers(
        run,
        &control,
        "a read of its pointer",
        &body_of(&ControlRequest::Pointer),
    )?;
    if !matches!(&told, ControlReply::Pointer { bundle, .. } if bundle == SERVED) {
        return run.fail(format!("the pointer of {control} reads {told:?}"));
    }

    // The same with the seed's faults going on around the door.
    let real = actor_of(TENANT, APP, "real");
    for round in 0..ROUNDS {
        run.heard.sends(Request {
            actor: real.clone(),
            body: move_of("Open", &real, &format!("work-{round}")),
        });
        run.sim.run(&mut run.heard)?;
        let nothing = control_of(FIRST_UNDER_FAULTS + round);
        run.through_the_door(&nothing, &body_of(&ControlRequest::Pointer))?;
        run.left_no_trace(&nothing, "a read under faults")?;
    }
    run.sim.quiet(&mut run.heard)?;
    for round in 0..ROUNDS {
        run.left_no_trace(&control_of(FIRST_UNDER_FAULTS + round), "a read under faults")?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let serving = Serving {
        bundle: SERVED.to_owned(),
        control_position: CONTROL_POSITION,
    };
    let options = Options {
        steps: STEPS_A_ROUND,
        apps: vec![(actor_of(TENANT, APP, "any"), HeldBundle::of(app(), serving))],
        ..on_the_seam()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
