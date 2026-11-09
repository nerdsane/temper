//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! An issuer and audience pair is bound in at most one tenant, so a second tenant's binding of it is refused
//! (upstream #19), and a credential under that pair resolves to the first and only the first, whoever else tried
//! (nerdsane F-13: trusted-issuer tokens that resolved in every tenant). The same issuer under another audience
//! is a pair of its own. Two tenants binding one pair at once goes through S-COMMIT-04's claim steps, which
//! first-path adds, and is not here.
use super::world::{
    Claims, Issuer, Marks, Stop, World, acts_in_tenant, door_of, ended, in_a_world, pair_input, pair_of, presenting,
    the_platform, with_faults,
};
use crate::Ending;
use temper_kernel::caller::CallerDoor;
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest, field, tenant_value,
};

const ANN: &str = "subject-ann-ff77";

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let [first, second] = [world.tenant()?, world.tenant()?];
    let site = Issuer::drawn(seed, "https://shared.example/site", 1);
    world.bind(&first, &site, "records", Marks::PEOPLE)?;

    let now = world.now_ms();
    let token = site.signed(&Claims::of("records", ANN, now));
    let ann = world.verified(door, &presenting(&token), "ann")?;
    acts_in_tenant(&ann, &first)?;

    // The second tenant's claim is refused, and its log gains nothing.
    let before = world.log_of(&second.log)?.len();
    let mut asked = pair_input(&pair_of(&site, "records"));
    asked.push((field::TENANT.to_owned(), tenant_value(second.id)));
    let key = world.key();
    let claim = PlatformRequest {
        key,
        action: PlatformAction::ClaimPair,
        input: asked,
        principal: the_platform(),
        verified_under: None,
    };
    match world.answer(CLUSTER_LOG, &claim)? {
        PlatformReply::Refused {
            reason: PlatformRefusal::PairClaimed,
            ..
        } => {}
        other => return Err(format!("a second tenant's claim of a bound pair got {other:?}").into()),
    }
    if world.log_of(&second.log)?.len() != before {
        return Err("a refused claim changed the second tenant's log".into());
    }

    // Whoever else asked, the credential still acts in the first.
    world.holder_dies(&first.log)?;
    acts_in_tenant(
        &world.verified(door, &presenting(&token), "ann, after a refused claim")?,
        &first,
    )?;

    // The same issuer on another audience is a pair of its own, and can be the other tenant's.
    world.bind(&second, &site, "other", Marks::PEOPLE)?;
    let there = site.signed(&Claims::of("other", ANN, now));
    acts_in_tenant(
        &world.verified(door, &presenting(&there), "ann, on the other audience")?,
        &second,
    )?;
    world.under_faults_with(&first, &ann)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
