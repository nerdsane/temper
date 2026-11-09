//! covers = ["S-AUTH-03", "S-AUTH-08"]
//! route = "dst"
//!
//! A policy can reserve an action for a person and refuse an agent acting for that person, since the kind is
//! carried with every request: the notes' `Approve` has a statement for the person kind alone, so Ann may press
//! it and her own agent may not (the Factory's approve and go-live moves). No kind holds a built-in permit, the
//! platform included: the notes' policy has no statement for the platform, so a verified platform credential
//! moves no record of a tenant's (upstream lead 14), and a commit keeps the kind as the door found it.
use super::world::{
    Claims, Issuer, Marks, Notes, Stop, World, asked_move, door_of, ended, in_a_world, input, notes, presenting, text,
    with_faults,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::caller::{Arrival, CallerDoor, CallerRefusal, VerifiedCaller};
use temper_kernel::platform::PlatformMachine;

const NOTE: &str = "reserved-note";
const ANN: &str = "subject-ann-5678";

struct Three {
    ann: (VerifiedCaller, Arrival),
    agent: (VerifiedCaller, Arrival),
    platform: (VerifiedCaller, Arrival),
}

fn verify(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Three, Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&operator)?;
    let now = world.now_ms();
    let ann = presenting(&site.signed(&Claims::of("records", ANN, now)));
    let agent = presenting(&site.signed(&Claims::of("records", ANN, now).by_program("helper")));
    let platform = presenting(&operator.signed(&Claims::of("platform", "operator", now)));
    Ok(Three {
        ann: (world.verified(door, &ann, "ann")?, ann),
        agent: (world.verified(door, &agent, "ann's agent")?, agent),
        platform: (world.verified(door, &platform, "the operator")?, platform),
    })
}

fn act(world: &mut World<Notes>, door: &CallerDoor, three: &Three) -> Result<(), Stop> {
    let policy = notes().policy;
    let (ann, as_ann) = &three.ann;
    let (agent, as_agent) = &three.agent;
    let (platform, as_platform) = &three.platform;
    let fields = || input([("acting_for", text("no one")), ("note", text("n"))]);
    world.committed(door, ann, as_ann, asked_move("Write", NOTE, "made", fields()))?;

    // Her agent may write as she may, and may not press what is reserved for a person.
    world.committed(door, agent, as_agent, asked_move("Edit", NOTE, "edited", fields()))?;
    let reserved = |key: &str| asked_move("Approve", NOTE, key, vec![]);
    match door.move_from(agent, as_agent, reserved("by-agent"), &policy) {
        Err(CallerRefusal::NoPermitForKind) => {}
        other => return Err(format!("an agent pressed what a policy reserves for a person: {other:?}").into()),
    }
    let approved = world.committed(door, ann, as_ann, reserved("by-ann"))?;

    // The platform has no statement here, and so no way in, and that goes for its every move.
    for (action, key, given) in [
        ("Edit", "by-platform", fields()),
        ("Approve", "approved-by-platform", vec![]),
        ("Write", "made-by-platform", fields()),
    ] {
        let target = if action == "Write" { "platform-note" } else { NOTE };
        match door.move_from(platform, as_platform, asked_move(action, target, key, given), &policy) {
            Err(CallerRefusal::NoPermitForKind) => {}
            other => return Err(format!("{action} by a platform credential got {other:?}").into()),
        }
    }

    // What the log holds says who each was, as the door found.
    let commits = world.note_log(NOTE)?;
    let Some(commit) = commits.iter().find(|commit| commit.position == approved) else {
        return Err("the approval is not at the position its answer named".into());
    };
    if commit.principal.kind() != CallerKind::Person {
        return Err(format!("an approval by a person committed as {:?}", commit.principal).into());
    }
    if commits
        .iter()
        .any(|commit| commit.principal.kind() == CallerKind::Platform)
    {
        return Err("a platform credential's move is in a tenant's log".into());
    }
    let callers = [three.ann.clone(), three.agent.clone()];
    world.queue_work(door, &callers, &[NOTE])?;
    world.under_faults()?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| verify(world, &door, seed))
        .and_then(|three| in_a_world::<Notes, _>(seed, with_faults(), &mut traces, |world| act(world, &door, &three)));
    ended(&traces, went)
}
