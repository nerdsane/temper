//! covers = ["S-AUTH-01"]
//! route = "dst"
//!
//! A principal id is one word of lower-case letters and digits, a keyed digest of issuer and subject. So it
//! holds neither, stays the same however often and wherever it is worked out, is the same under two audiences
//! of one issuer, and differs with the issuer or the subject. The link to the person is an identity record,
//! made with a user key at the first write, and no row of any log holds the subject in the clear.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, input, keys_of, opaque, platform_touch, presenting,
    user, user_key_tail, with_faults,
};
use crate::Ending;
use temper_kernel::caller::{CallerDoor, Verification};
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformReply, field};

const ANN: &str = "subject-ann-c0d3";
const BOB: &str = "subject-bob-4a1f";

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site_name = "https://acme.example/site";
    let site = Issuer::drawn(seed, site_name, 1);
    let shop_name = "https://shop.example/site";
    let shop = Issuer::drawn(seed, shop_name, 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    world.bind(&tenant, &site, "apps", Marks::APPS)?;
    world.bind(&tenant, &shop, "records", Marks::PEOPLE)?;
    world.checks.secrets.extend([ANN.to_owned(), BOB.to_owned()]);

    let now = world.now_ms();
    let ann_token = site.signed(&Claims::of("records", ANN, now));
    let ann = world.verified(door, &presenting(&ann_token), "ann")?;
    let ann_id = ann.principal.id().clone();
    opaque(&ann_id, &[ANN, site_name, "acme"])?;

    // The same however often and whoever holds the log.
    world.holder_dies(&tenant.log)?;
    let again = world.verified(door, &presenting(&ann_token), "ann, after her log's holder died")?;
    if *again.principal.id() != ann_id {
        return Err(format!(
            "ann's id went from {ann_id:?} to {:?} on another holder",
            again.principal.id()
        )
        .into());
    }

    // Under another audience of the one issuer, the same person.
    let program = site.signed(&Claims::of("apps", ANN, now).by_program("control"));
    let agent = world.verified(door, &presenting(&program), "an agent for ann")?;
    if agent.principal.acting_for() != Some(&ann_id) {
        return Err(format!(
            "an agent for ann acts for {:?}, and ann is {ann_id:?}",
            agent.principal.acting_for()
        )
        .into());
    }
    if *agent.principal.id() == ann_id {
        return Err("an agent for ann has ann's own id".into());
    }
    opaque(agent.principal.id(), &[ANN, "control", site_name])?;

    // Another subject, and the same subject under another issuer, each someone else.
    let bob = world.verified(door, &presenting(&site.signed(&Claims::of("records", BOB, now))), "bob")?;
    let elsewhere = world.verified(
        door,
        &presenting(&shop.signed(&Claims::of("records", ANN, now))),
        "ann at the shop",
    )?;
    if *bob.principal.id() == ann_id || *elsewhere.principal.id() == ann_id {
        return Err(format!(
            "ann is {ann_id:?}, bob {:?} and ann under another issuer {:?}",
            bob.principal.id(),
            elsewhere.principal.id()
        )
        .into());
    }

    // The first write makes the record and the key, and holds the subject only sealed.
    let before = world.log_of(&tenant.log)?.len();
    world.first_write(door, &ann)?;
    let after = world.log_of(&tenant.log)?;
    let Some(made) = after.get(before) else {
        return Err("a first write added no commit to the tenant's log".into());
    };
    let (keys, _) = keys_of(made)?;
    let tail = user_key_tail(&ann_id);
    if !keys.iter().any(|key| key.text().ends_with(&tail)) {
        return Err(format!("the identity's commit made {keys:?}, and no key for {ann_id:?}").into());
    }
    let asked = input([(field::USER, user(&ann_id))]);
    let key = world.key();
    let platform = super::world::the_platform();
    let read = temper_kernel::platform::PlatformRequest {
        key,
        action: PlatformAction::ReadIdentity,
        input: asked,
        principal: platform,
        verified_under: None,
    };
    let PlatformReply::Found { fact, .. } = world.answer(&tenant.log, &read)? else {
        return Err("no identity record after a first write".into());
    };
    if format!("{fact:?}").contains(ANN) {
        return Err(format!("the identity record reads {fact:?}, with the subject in the clear").into());
    }
    if world.ask_now(&tenant.log, &platform_touch())?.is_none() {
        return Err("the log stopped answering".into());
    }

    let verifying = world.verify(door, &presenting(&ann_token))?;
    if !matches!(&verifying, Verification::Verified(found) if *found.principal.id() == ann_id) {
        return Err(format!("a first write changed who ann is: {verifying:?}").into());
    }
    world.under_faults_with(&tenant, &ann)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
