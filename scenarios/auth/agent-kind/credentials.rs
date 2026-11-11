//! What the credential scenarios here share: a tenant whose issuer's binding lists the kinds the app reads, callers
//! verified by the real door against the real platform log, and their moves through the real machine under its door.
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Value};
use temper_kernel::MakesMachine;
use temper_kernel::caller::{Arrival, AskedMove, CallerDoor, CallerRefusal, Verification, VerifiedCaller};
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_kernel::platform::{PlatformAction, PlatformMachine, field};
use temper_kernel::served::ServedMachine;
use temper_sim::Request;

use super::world::{
    AGENT_KIND, CAPPED, Decides, Ends, HELPER, OPEN, PLATFORM_TOKEN, POLICED, REVIEWER, SERVICE, TOLD_ITS_KIND,
    actor_of, policed_app, serving, settle,
};
use crate::Ending;
use crate::auth_caller_identity::{
    Claims, Issuer, Marks, Stop, Tenant, World, asked_move, ended, in_a_world, input, name, note_touch, pair_of, text,
    with_faults,
};

pub const AUDIENCE: &str = "records";
pub const ANN: &str = "subject-ann-5678";
pub const SITE: &str = "https://acme.example/site";
const NOTE_ID: &str = "the-note";
/// How many moves a seed queues for its faults.
const QUEUED: usize = 32;
/// How many times a script asks, once the faults have ended.
const LOOKS: usize = 5;

/// Binds this issuer in this tenant, under these marks, with this list of kinds.
pub fn bind_listing(
    world: &mut World<PlatformMachine>,
    tenant: &Tenant,
    issuer: &Issuer,
    marks: Marks,
    kinds: &[&str],
) -> Result<(), Stop> {
    let claim = world.claim(tenant, &pair_of(issuer, AUDIENCE))?;
    let mut asked = world.bind_input(issuer, AUDIENCE, marks, claim);
    let listed = kinds.iter().map(|kind| text(kind)).collect();
    asked.push((field::AGENT_KINDS.to_owned(), Value::List(listed)));
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
    Ok(())
}

/// The kinds a site lists.
pub const LISTED: [&str; 4] = [HELPER, SERVICE, REVIEWER, PLATFORM_TOKEN];

/// A program of this issuer, acting for Ann, saying this of its kind.
pub fn program_saying(now_ms: u64, program: &str, kind: &str) -> Claims {
    Claims::of(AUDIENCE, ANN, now_ms)
        .by_program(program)
        .saying(AGENT_KIND, kind)
}

/// One caller as the door found it, what it presented, and how the app's policy must decide for it.
#[derive(Clone, Debug)]
pub struct Found {
    pub said: String,
    pub caller: VerifiedCaller,
    pub arrival: Arrival,
    pub decides: Decides,
}

/// The door found what it must of this caller's kind, and the principal holds it.
pub fn found_as(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    said: &str,
    arrival: Arrival,
    kind: CallerKind,
    agent_kind: Option<&str>,
    decides: Decides,
) -> Result<Found, Stop> {
    let caller = world.verified(door, &arrival, said)?;
    let meant: Option<Name> = agent_kind.map(name);
    if caller.principal.kind() != kind {
        return Err(format!("{said} verified as {:?}", caller.principal).into());
    }
    if caller.principal.agent_kind() != meant.as_ref() || caller.agent_kind != meant {
        return Err(format!(
            "{said} must have the agent kind {meant:?}, and verified as {:?}",
            caller.principal
        )
        .into());
    }
    Ok(Found {
        said: said.to_owned(),
        caller,
        arrival,
        decides,
    })
}

fn opening() -> Vec<(String, Value)> {
    input([(AGENT_KIND, text(HELPER))])
}

/// How this caller's move ended, whichever door stopped it. No permit for its kind is a refusal as Policy's is.
fn ended_as(
    world: &mut World<ServedMachine>,
    door: &CallerDoor,
    found: &Found,
    asked: AskedMove,
) -> Result<Ends, Stop> {
    let Ok(served) = policed_app() else {
        return Err("the app did not load".into());
    };
    let key = asked.key.clone();
    let actor = actor_of(asked.record.as_str());
    let request = match door.move_from(&found.caller, &found.arrival, asked, &served.policy) {
        Ok(request) => request,
        Err(CallerRefusal::NoPermitForKind) => return Ok(Ends::PolicyRefused),
        Err(other) => return Err(format!("{} was stopped at the door by {other:?}", found.said).into()),
    };
    world.checks.asked_as.insert(key, found.caller.principal.clone());
    let Some(reply) = world.ask(&actor, &request.to_bytes()?)? else {
        return Err(format!("{actor} never answered {}", found.said).into());
    };
    Ok(match MoveReply::from_bytes(&reply)? {
        MoveReply::Applied { .. } | MoveReply::Replayed { .. } => Ends::Applied,
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ends::PolicyRefused,
        other => return Err(format!("{} heard {other:?}", found.said).into()),
    })
}

/// What a script asks once the faults have ended. A node that stopped since may turn it away, so it goes again, from
/// another, with stopped nodes brought back.
fn answered_once_settled<M: MakesMachine>(world: &mut World<M>, actor: &str, body: &[u8]) -> Result<(), Stop> {
    for _ in 0..LOOKS {
        world.sim.quiet(&mut world.checks)?;
        if world.ask_now(actor, body)?.is_some() {
            return Ok(());
        }
    }
    Err(format!("{actor} did not answer in {LOOKS} tries once the faults had ended").into())
}

/// Each caller's every move must end as its table says with no fault drawn, and then, under the seed's faults, what
/// the note's log holds must still be only what its caller may make. `opener` makes the note first.
pub fn act(
    world: &mut World<ServedMachine>,
    world_seed: u64,
    door: &CallerDoor,
    opener: &Found,
    callers: &[Found],
) -> Result<(), Stop> {
    let opened = asked_move(OPEN, NOTE_ID, "opened", opening());
    let started = ended_as(world, door, opener, opened)?;
    if started != Ends::Applied {
        return Err(format!("{} could not open the note: {started:?}", opener.said).into());
    }
    let mut allowed = vec![(OPEN.to_owned(), opener.caller.principal.clone())];
    for (at, found) in callers.iter().enumerate() {
        for (action, ends) in found.decides.moves() {
            let asked = asked_move(action, NOTE_ID, &format!("move-{at}-{action}"), vec![]);
            let heard = ended_as(world, door, found, asked)?;
            if heard != ends {
                return Err(format!(
                    "{} moving {action} must end as {ends:?}, and ended as {heard:?}",
                    found.said
                )
                .into());
            }
            if ends == Ends::Applied {
                allowed.push((action.to_owned(), found.caller.principal.clone()));
            }
        }
        // Saying a kind in its input gets a caller no further than the cap would have.
        let told = asked_move(TOLD_ITS_KIND, NOTE_ID, &format!("told-{at}"), opening());
        let heard = ended_as(world, door, found, told)?;
        if heard != found.decides.capped {
            let must = found.decides.capped;
            return Err(format!(
                "{} saying a kind must end as {must:?}, and ended as {heard:?}",
                found.said
            )
            .into());
        }
        if heard == Ends::Applied {
            allowed.push((TOLD_ITS_KIND.to_owned(), found.caller.principal.clone()));
        }
    }
    let Ok(served) = policed_app() else {
        return Err("the app did not load".into());
    };
    for at in 0..QUEUED {
        let Some(found) = callers.get(at % callers.len().max(1)) else {
            continue;
        };
        let key = format!("work-{at}");
        let asked = asked_move(CAPPED, NOTE_ID, &key, vec![]);
        if let Ok(request) = door.move_from(&found.caller, &found.arrival, asked, &served.policy) {
            world.checks.asked_as.insert(key, found.caller.principal.clone());
            world.checks.work.push(Request {
                actor: actor_of(NOTE_ID),
                body: request.to_bytes()?,
            });
            if found.decides.capped == Ends::Applied {
                allowed.push((CAPPED.to_owned(), found.caller.principal.clone()));
            }
        }
    }
    world.under_faults()?;
    settle(&mut world.sim, &mut world.checks, world_seed)?;
    let touch = note_touch(NOTE_ID);
    let note = actor_of(NOTE_ID);
    answered_once_settled(world, &note, &touch)?;
    for commit in world.commits(&note, &touch)? {
        let made = (commit.action.as_str().to_owned(), commit.principal.clone());
        if commit.refused.is_none() && !allowed.contains(&made) {
            return Err(format!("the note's log holds a move no caller may make: {made:?}").into());
        }
    }
    Ok(())
}

/// Each caller verifies as it did, under the seed's faults and after them: what its binding's list holds is read from
/// the log as it stands, whoever holds it now.
fn verified_the_same_under_faults(
    world: &mut World<PlatformMachine>,
    seed: u64,
    door: &CallerDoor,
    callers: &[Found],
) -> Result<(), Stop> {
    world.under_faults()?;
    settle(&mut world.sim, &mut world.checks, seed)?;
    for found in callers {
        let mut answer = Verification::Unavailable;
        for _ in 0..LOOKS {
            world.sim.quiet(&mut world.checks)?;
            answer = world.verify(door, &found.arrival)?;
            if answer != Verification::Unavailable {
                break;
            }
        }
        match answer {
            Verification::Verified(caller) if caller.principal == found.caller.principal => {}
            other => return Err(format!("{} verified as {other:?} under faults", found.said).into()),
        }
    }
    Ok(())
}

/// A credentials scenario's ending: a world that verifies, and a world that moves.
pub fn run_scenario(
    seed: u64,
    door: &CallerDoor,
    verify: impl FnOnce(&mut World<PlatformMachine>, &CallerDoor) -> Result<(Found, Vec<Found>), Stop>,
) -> Ending {
    if let Err(why) = policed_app() {
        return Ending::failed(String::new(), why);
    }
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| {
        let (opener, callers) = verify(world, door)?;
        verified_the_same_under_faults(world, seed, door, &callers)?;
        Ok((opener, callers))
    })
    .and_then(|(opener, callers)| {
        // The moves go to nodes that hold the app as a node holds it, through the one real machine (inventory E-W67).
        let options = serving(POLICED, with_faults()).map_err(|why| Ending::failed(String::new(), why))?;
        in_a_world::<ServedMachine, _>(seed, options, &mut traces, |world| {
            act(world, seed, door, &opener, &callers)
        })
    });
    ended(&traces, went)
}
