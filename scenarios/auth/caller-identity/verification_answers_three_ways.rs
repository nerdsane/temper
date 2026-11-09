//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! Verification answers verified, refused with a typed reason (bad signature, expired, revoked, unknown issuer)
//! or unavailable, and a store outage never reads as a good or a bad credential (L2-092). A forged credential
//! is refused on its signature, whatever it claims, before anything it says counts (upstream's pre-signature
//! replay). A key rotated out verifies nothing, and the new one does, on every holder.
use super::world::{
    Claims, Issuer, LEASE_PASSED_MS, Marks, Stop, World, door_of, ended, in_a_world, input, presenting, text, user,
    with_faults,
};
use crate::Ending;
use temper_kernel::caller::{Arrival, CallerDoor, CallerRefusal, Verification, Verifying};
use temper_kernel::platform::{PlatformAction, PlatformMachine, field};
use temper_sim::{Failure, NodeView, Step};

const ANN: &str = "subject-ann-bb22";

/// A credential with its signature's first character changed.
fn tampered(credential: &str) -> String {
    let (signed, signature) = credential.rsplit_once('.').unwrap_or((credential, ""));
    let mut letters = signature.chars();
    let first = letters.next().unwrap_or('A');
    let other = if first == 'A' { 'B' } else { 'A' };
    format!("{signed}.{other}{}", letters.as_str())
}

/// Nothing answers: every node is down and stays down for now.
fn outage(world: &mut World<PlatformMachine>) -> Result<Vec<u64>, Failure> {
    let nodes: Vec<u64> = world.sim.world().nodes().iter().map(NodeView::id).collect();
    for node in &nodes {
        world.sim.apply(Step::Crash(*node), &mut world.checks)?;
    }
    Ok(nodes)
}

fn unavailable(
    world: &mut World<PlatformMachine>,
    door: &CallerDoor,
    arrival: &Arrival,
    when: &str,
) -> Result<(), Stop> {
    match world.verify(door, arrival)? {
        Verification::Unavailable => Ok(()),
        other => Err(format!("{when}, a credential should be unavailable, and got {other:?}").into()),
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let claims = Claims::of("records", ANN, now);
    let good = site.signed(&claims);
    let ann = world.verified(door, &presenting(&good), "ann")?;

    // A signature that does not verify, whatever says it does.
    let mut stranger = Issuer::drawn(seed, "https://stranger.example/", 1);
    stranger.name.clone_from(&site.name);
    let forged = [
        (
            "signed by another key under this issuer's name",
            stranger.signed(&claims),
        ),
        ("with one signature byte changed", tampered(&good)),
        (
            "that says it needs no signature",
            format!(
                "{}.",
                stranger
                    .signed_with_header(r#"{"alg":"none","kid":"k1"}"#, &claims)
                    .rsplit_once('.')
                    .map_or("", |(signed, _)| signed)
            ),
        ),
        (
            "that says it is signed some other way",
            stranger.signed_with_header(r#"{"alg":"HS256","kid":"k1"}"#, &claims),
        ),
    ];
    for (what, credential) in &forged {
        let who = format!("a credential {what}");
        world.refused(door, &presenting(credential), &who, CallerRefusal::BadSignature)?;
    }

    // Past its time. A credential good for now goes bad once time passes it.
    let short = Claims {
        expires: now / 1_000 + LEASE_PASSED_MS / 1_000,
        ..claims.clone()
    };
    let shortly = site.signed(&short);
    world.verified(door, &presenting(&shortly), "a credential still in its time")?;
    let long_ago = Claims {
        expires: 0,
        ..claims.clone()
    };
    world.refused(
        door,
        &presenting(&site.signed(&long_ago)),
        "a credential long past",
        CallerRefusal::Expired,
    )?;
    let up: Vec<u64> = world.sim.world().nodes().iter().map(NodeView::id).collect();
    world.sim.pass(2 * LEASE_PASSED_MS, &up, &mut world.checks)?;
    world.refused(
        door,
        &presenting(&shortly),
        "a credential past its time",
        CallerRefusal::Expired,
    )?;

    // An issuer nobody bound, and an audience no one bound of an issuer someone did.
    let unknown = Issuer::drawn(seed, "https://unknown.example/", 1);
    let now = world.now_ms();
    let claims = Claims::of("records", ANN, now);
    world.refused(
        door,
        &presenting(&unknown.signed(&claims)),
        "an unknown issuer",
        CallerRefusal::UnknownIssuer,
    )?;
    let elsewhere = site.signed(&Claims::of("nothing-here", ANN, now));
    world.refused(
        door,
        &presenting(&elsewhere),
        "an unbound audience",
        CallerRefusal::UnknownIssuer,
    )?;

    // A rotation: the old key verifies nothing, the new one does, on every holder.
    let good = site.signed(&claims);
    let rotated = Issuer::drawn(seed, "https://acme.example/site", 2);
    let asked = input([
        (field::ISSUER, text(&site.name)),
        (field::AUDIENCE, text("records")),
        (field::KEYS, rotated.keys()),
    ]);
    world.platform(&tenant.log, PlatformAction::RotateKeys, asked)?;
    world.holder_dies(&tenant.log)?;
    match world.verify(door, &presenting(&good))? {
        Verification::Refused(CallerRefusal::BadSignature | CallerRefusal::Revoked) => {}
        other => return Err(format!("a credential under a key rotated out got {other:?}").into()),
    }
    let fresh = rotated.signed(&claims);
    let same = world.verified(door, &presenting(&fresh), "a credential under the new key")?;
    if same.principal != ann.principal {
        return Err(format!(
            "a rotation changed who ann is: {:?} and {:?}",
            ann.principal, same.principal
        )
        .into());
    }

    // A revoked identity is refused as that, and nothing else says so.
    world.first_write(door, &same)?;
    let revoke = input([(field::USER, user(same.principal.id()))]);
    world.platform(&tenant.log, PlatformAction::RevokeIdentity, revoke)?;
    world.refused(door, &presenting(&fresh), "a revoked identity", CallerRefusal::Revoked)?;
    let bob = rotated.signed(&Claims::of("records", "subject-bob-bb33", now));
    world.verified(door, &presenting(&bob), "someone else, after ann's revocation")?;

    // A reply that never comes, at each step the door takes, is unavailable and never a refusal.
    let mut steps = 0;
    let mut at = door.begin(&presenting(&bob), now);
    while let Verifying::Ask(asked) = at {
        let lost = door.heard(asked.clone(), None);
        if lost != Verifying::Done(Verification::Unavailable) {
            return Err(format!("no answer to ask {steps} of a verification read as {lost:?}").into());
        }
        let reply = world.ask_now(&asked.log, &asked.body)?;
        at = door.heard(asked, reply.as_deref());
        steps += 1;
    }
    if steps == 0 {
        return Err("a credential was verified with nothing read from any log".into());
    }

    // The whole store out: neither good nor bad, for a good credential and a forged one alike.
    let nodes = outage(world)?;
    unavailable(world, door, &presenting(&bob), "with nothing answering")?;
    unavailable(
        world,
        door,
        &presenting(&tampered(&bob)),
        "with nothing answering, for a forged one too,",
    )?;
    unavailable(
        world,
        door,
        &presenting(&unknown.signed(&claims)),
        "with nothing answering, for an unknown one too,",
    )?;
    world.sim.pass(LEASE_PASSED_MS, &[], &mut world.checks)?;
    for node in nodes {
        world.sim.apply(Step::Boot(node), &mut world.checks)?;
    }
    world.sim.drive(&mut world.checks, |_| true, |_| false)?;

    // When it is back, the same credential is good, and no one remembers the outage.
    let back = world.verified(door, &presenting(&bob), "a credential once the store was back")?;
    world.under_faults_with(&tenant, &back)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
