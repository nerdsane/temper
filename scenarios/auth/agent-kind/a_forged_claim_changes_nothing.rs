//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! A kind is believed only from a signature that verifies. A credential signed by a key its binding does not hold, and
//! a real signature over claims it was not made for, are refused, whatever kind they claim. What a request says beside
//! its credential is no claim at all: a header, or an input key named like the kind, leaves the caller exactly the
//! agent of no known kind it was, with the same decisions.
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::caller::{CallerDoor, CallerRefusal};
use temper_kernel::platform::PlatformMachine;

use super::credentials::{ANN, AUDIENCE, Found, LISTED, SITE, bind_listing, found_as, program_saying, run_scenario};
use super::world::{AGENT_KIND, Decides, HELPER};
use crate::Ending;
use crate::auth_caller_identity::{Claims, Issuer, Marks, Stop, World, door_of, presenting, with_header};

/// A signature of one credential put under the claims of another.
fn swapped(signed: &str, claims_of: &str) -> Result<String, Stop> {
    let parts: Vec<&str> = signed.split('.').collect();
    let claims: Vec<&str> = claims_of.split('.').collect();
    match (parts.as_slice(), claims.as_slice()) {
        ([header, _, signature], [_, wanted, _]) => Ok(format!("{header}.{wanted}.{signature}")),
        _ => Err("a credential here has three parts".into()),
    }
}

fn verify(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(Found, Vec<Found>), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, SITE, 1);
    bind_listing(world, &tenant, &site, Marks::PEOPLE, &LISTED)?;
    let now = world.now_ms();
    let helper = program_saying(now, "a-program", HELPER);
    let bare = Claims::of(AUDIENCE, ANN, now).by_program("a-program");

    let mut forger = Issuer::drawn(seed, "https://forger.example/", 1);
    forger.name.clone_from(&site.name);
    forger.kid.clone_from(&site.kid);
    let refused = CallerRefusal::BadSignature;
    world.refused(
        door,
        &presenting(&forger.signed(&helper)),
        "a forged signature",
        refused,
    )?;
    let swapped_in = swapped(&site.signed(&bare), &forger.signed(&helper))?;
    world.refused(door, &presenting(&swapped_in), "a signature over other claims", refused)?;

    let kind = CallerKind::AgentForPerson;
    let plain = found_as(
        world,
        door,
        "a program of no kind",
        presenting(&site.signed(&bare)),
        kind,
        None,
        Decides::STOPPED,
    )?;
    let header = with_header(presenting(&site.signed(&bare)), AGENT_KIND, HELPER);
    let by_header = found_as(
        world,
        door,
        "a program with a kind in a header",
        header,
        kind,
        None,
        Decides::STOPPED,
    )?;
    if by_header.caller.principal != plain.caller.principal {
        return Err(format!(
            "a header made {:?} of {:?}",
            by_header.caller.principal, plain.caller.principal
        )
        .into());
    }
    let opener = found_as(
        world,
        door,
        "ann, in person",
        presenting(&site.signed(&Claims::of(AUDIENCE, ANN, now))),
        CallerKind::Person,
        None,
        Decides::A_PERSON,
    )?;
    let real = found_as(
        world,
        door,
        "the program claiming a listed kind",
        presenting(&site.signed(&helper)),
        kind,
        Some(HELPER),
        Decides::IN_THE_CAP,
    )?;
    Ok((opener, vec![plain, by_header, real]))
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    run_scenario(seed, &door, |world, door| verify(world, door, seed))
}
