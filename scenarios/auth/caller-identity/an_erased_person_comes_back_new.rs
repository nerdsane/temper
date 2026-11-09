//! covers = ["S-AUTH-01"]
//! route = "dst"
//!
//! An erased person who signs in again gets a new id, so the old one stays erased: the digest covers how many
//! times that issuer and subject have been erased, kept with the identity records and holding no subject. The
//! new id holds none of the old one's records or key, replay still reads the old id as stored, and nobody else
//! changes. No node gives out the old id once the erasure is answered, whichever holds the log, and that goes for an
//! id erased before its first write, of which there is no record to hold a count: the door passes each one it finds.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, input, keys_of, opaque, presenting, user,
    user_key_tail, with_faults,
};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::caller::{CallerDoor, VerifiedCaller};
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};

const ANN: &str = "subject-ann-ee01";
const BOB: &str = "subject-bob-ee02";
const CAT: &str = "subject-cat-ee03";

/// Erases this id, and gives the position its commit is at.
fn erase(world: &mut World<PlatformMachine>, log: &str, id: &OpaqueId) -> Result<u64, Stop> {
    let (position, _) = world.platform(log, PlatformAction::EraseUser, input([(field::USER, user(id))]))?;
    Ok(position)
}

fn same(found: &VerifiedCaller, id: &OpaqueId, who: &str) -> Result<(), Stop> {
    if found.principal.id() == id {
        Ok(())
    } else {
        Err(format!("{who} is {:?}, and was {id:?}", found.principal.id()).into())
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world
        .checks
        .secrets
        .extend([ANN.to_owned(), BOB.to_owned(), CAT.to_owned()]);
    let now = world.now_ms();
    let ann_token = site.signed(&Claims::of("records", ANN, now));
    let bob_token = site.signed(&Claims::of("records", BOB, now));

    let ann = world.verified(door, &presenting(&ann_token), "ann")?;
    let first = ann.principal.id().clone();
    let bob = world.verified(door, &presenting(&bob_token), "bob")?;
    let bob_id = bob.principal.id().clone();
    world.first_write(door, &ann)?;
    let made = world.app_by(&tenant, &ann, "hers")?;

    let held = world.log_of(&tenant.log)?;
    let erased_at = erase(world, &tenant.log, &first)?;
    let commits = world.log_of(&tenant.log)?;
    let Some(erasure) = commits.iter().find(|commit| commit.position == erased_at) else {
        return Err("the log holds no erasure at the position its answer named".into());
    };
    let (_, destroyed) = keys_of(erasure)?;
    let tail = user_key_tail(&first);
    if !destroyed.iter().any(|key| key.text().ends_with(&tail)) {
        return Err(format!("the erasure destroyed {destroyed:?}, and not the key of {first:?}").into());
    }

    // What the log holds of the old id stays as it was stored.
    for (before, now_held) in held.iter().zip(&commits) {
        if before != now_held {
            return Err(format!("erasing changed the commit at {}", before.position).into());
        }
    }

    // She comes back as someone new, on every holder, and bob does not change.
    world.holder_dies(&tenant.log)?;
    let back = world.verified(door, &presenting(&ann_token), "ann, signing in again")?;
    let second = back.principal.id().clone();
    if second == first {
        return Err(format!("ann was erased and the door gave out {first:?} again").into());
    }
    opaque(&second, &[ANN])?;
    let bob_again = world.verified(door, &presenting(&bob_token), "bob")?;
    same(&bob_again, &bob_id, "bob, after ann's erasure")?;
    let again = world.verified(door, &presenting(&ann_token), "ann, signing in once more")?;
    same(&again, &second, "ann, signing in once more")?;

    // The new id holds none of the old one's: it is no owner of what she made.
    let key = world.key();
    let asked = PlatformRequest {
        key,
        action: PlatformAction::DeleteApp,
        input: input([(field::APP, temper_kernel::platform::app_value(made))]),
        principal: back.principal.clone(),
        verified_under: back.verified_under.clone(),
    };
    if !matches!(world.answer(&tenant.log, &asked)?, PlatformReply::Refused { .. }) {
        return Err("ann's new id deleted the app her erased id made".into());
    }

    // Her first write as the new id makes a new key, and a second erasure gives a third id.
    world.first_write(door, &back)?;
    erase(world, &tenant.log, &second)?;
    let third = world.verified(door, &presenting(&ann_token), "ann, erased twice")?;
    if *third.principal.id() == first || *third.principal.id() == second {
        return Err(format!("ann was erased twice and has an old id, {:?}", third.principal.id()).into());
    }

    // Someone erased before her first write has no record for a count to be under, and still never comes back as who
    // she was, on any holder, however many times.
    let cat_token = site.signed(&Claims::of("records", CAT, now));
    let cat = world
        .verified(door, &presenting(&cat_token), "cat")?
        .principal
        .id()
        .clone();
    erase(world, &tenant.log, &cat)?;
    world.holder_dies(&tenant.log)?;
    let cat_back = world.verified(door, &presenting(&cat_token), "cat, signing in again")?;
    let cat_second = cat_back.principal.id().clone();
    if cat_second == cat {
        return Err(format!("cat was erased before her first write and the door gave out {cat:?} again").into());
    }
    let cat_again = world.verified(door, &presenting(&cat_token), "cat, signing in once more")?;
    same(&cat_again, &cat_second, "cat, signing in once more")?;
    erase(world, &tenant.log, &cat_second)?;
    let cat_third = world.verified(door, &presenting(&cat_token), "cat, erased twice with no write")?;
    if *cat_third.principal.id() == cat || *cat_third.principal.id() == cat_second {
        return Err(format!("cat was erased twice and has an old id, {:?}", cat_third.principal.id()).into());
    }
    world.under_faults_with(&tenant, &bob)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
