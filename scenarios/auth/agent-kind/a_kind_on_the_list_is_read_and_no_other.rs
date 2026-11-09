//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! An agent's kind comes from a verified claim, and only if that kind is on the list its issuer's binding declares.
//! The door reads a listed kind into the principal, and the app's policy decides by it. A kind off the list is never
//! read, whatever it is spelled like and however near a listed one: such a caller is an agent of no known kind, who
//! gets no further than one of any kind. So is a program whose binding lists nothing, and one that claims a kind only
//! another binding lists. A credential with no program behind it, from a binding that signs people in, is a person,
//! and a person has no agent kind whatever the credential says. From a binding that signs no one in it is an agent, and
//! its listed kind is read as any agent's. Each reads the same under the seed's faults.
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::caller::{Arrival, CallerDoor};
use temper_kernel::platform::PlatformMachine;

use super::credentials::{ANN, AUDIENCE, Found, LISTED, SITE, bind_listing, found_as, program_saying, run_scenario};
use super::world::{AGENT_KIND, Decides, HELPER, PLATFORM_TOKEN, REVIEWER, SERVICE};
use crate::Ending;
use crate::auth_caller_identity::{Claims, Issuer, Marks, Stop, World, door_of, presenting};

const OTHER_SITE: &str = "https://other.example/site";
const UNLISTED_SITE: &str = "https://unlisted.example/site";
const PROGRAMS_SITE: &str = "https://programs.example/site";
/// On no list of the first site's, and on the other tenant's.
const OPERATOR: &str = "operator";

/// Spelled near a listed kind, and none of them it.
const NEAR_MISSES: [&str; 5] = ["Helper", "HELPER", " helper", "helper ", "helper_"];

fn verify(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(Found, Vec<Found>), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, SITE, 1);
    bind_listing(world, &tenant, &site, Marks::PEOPLE, &LISTED)?;
    let other_tenant = world.tenant()?;
    let other_site = Issuer::drawn(seed, OTHER_SITE, 1);
    bind_listing(world, &other_tenant, &other_site, Marks::PEOPLE, &[OPERATOR])?;
    let unlisted_site = Issuer::drawn(seed, UNLISTED_SITE, 1);
    bind_listing(world, &tenant, &unlisted_site, Marks::PEOPLE, &[])?;
    let programs_site = Issuer::drawn(seed, PROGRAMS_SITE, 1);
    bind_listing(world, &tenant, &programs_site, Marks::NONE, &LISTED)?;

    let now = world.now_ms();
    let presented = |issuer: &Issuer, claims: &Claims| -> Arrival { presenting(&issuer.signed(claims)) };
    let of_site = |kind: &str| presented(&site, &program_saying(now, "a-program", kind));

    let mut callers = Vec::new();
    for (kind, decides) in [
        (HELPER, Decides::IN_THE_CAP),
        (SERVICE, Decides::IN_THE_CAP),
        (REVIEWER, Decides::A_REVIEWER),
        (PLATFORM_TOKEN, Decides::A_PLATFORM_TOKEN),
    ] {
        let said = format!("a program claiming {kind}, which the list holds");
        let found = found_as(
            world,
            door,
            &said,
            of_site(kind),
            CallerKind::AgentForPerson,
            Some(kind),
            decides,
        )?;
        callers.push(found);
    }
    callers.push(found_as(
        world,
        door,
        "what a binding that signs no one in calls an agent, of a kind on its list",
        presented(
            &programs_site,
            &Claims::of(AUDIENCE, ANN, now).saying(AGENT_KIND, HELPER),
        ),
        CallerKind::AgentForPerson,
        Some(HELPER),
        Decides::IN_THE_CAP,
    )?);
    let mut no_kind = |world: &mut World<PlatformMachine>, said: String, arrival: Arrival| -> Result<(), Stop> {
        let kind = CallerKind::AgentForPerson;
        callers.push(found_as(world, door, &said, arrival, kind, None, Decides::STOPPED)?);
        Ok(())
    };
    no_kind(
        world,
        format!("a program claiming {OPERATOR}, on no list of its binding"),
        of_site(OPERATOR),
    )?;
    for kind in NEAR_MISSES {
        no_kind(
            world,
            format!("a program claiming {kind:?}, near a listed kind"),
            of_site(kind),
        )?;
    }
    no_kind(
        world,
        "a program claiming no kind".to_owned(),
        presented(&site, &Claims::of(AUDIENCE, ANN, now).by_program("a-program")),
    )?;
    no_kind(
        world,
        format!("a program claiming {HELPER} under a binding that lists nothing"),
        presented(&unlisted_site, &program_saying(now, "a-program", HELPER)),
    )?;

    let person_arrival = presented(&site, &Claims::of(AUDIENCE, ANN, now));
    let opener = found_as(
        world,
        door,
        "ann, in person",
        person_arrival,
        CallerKind::Person,
        None,
        Decides::A_PERSON,
    )?;
    callers.push(opener.clone());
    callers.push(found_as(
        world,
        door,
        "ann, in person, claiming a kind",
        presented(&site, &Claims::of(AUDIENCE, ANN, now).saying(AGENT_KIND, REVIEWER)),
        CallerKind::Person,
        None,
        Decides::A_PERSON,
    )?);
    Ok((opener, callers))
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    run_scenario(seed, &door, |world, door| verify(world, door, seed))
}
