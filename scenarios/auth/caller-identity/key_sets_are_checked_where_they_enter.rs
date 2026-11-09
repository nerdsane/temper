//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A binding, a key rotation and the first-start issuer record are refused with a typed reason when the key set
//! is empty or past its size bound, repeats a key id or holds a key not on its curve, or when the issuer or the
//! audience is blank, and what was refused changes nothing: what was bound still verifies.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, input, name, pair_of, presenting, text,
    the_platform, with_faults,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;
use temper_kernel::caller::CallerDoor;
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply, PlatformRequest, field,
};

/// More keys than any bound on a key set can mean to take.
const TOO_MANY_KEYS: u64 = 1_024;

fn renamed(key: &Value, kid: &str) -> Value {
    let Value::Record(parts) = key else {
        return key.clone();
    };
    let mut parts = parts.clone();
    parts.insert(name("kid"), text(kid));
    Value::Record(parts)
}

/// A key whose point is not on P-256.
fn off_the_curve(key: &Value) -> Value {
    let Value::Record(parts) = key else {
        return key.clone();
    };
    let mut parts: BTreeMap<_, _> = parts.clone();
    parts.insert(name("y"), text(&"1".repeat(64)));
    Value::Record(parts)
}

fn refused_as_bad_input(reply: PlatformReply, what: &str) -> Result<(), Stop> {
    match reply {
        PlatformReply::Refused {
            reason: PlatformRefusal::BadInput { .. },
            ..
        } => Ok(()),
        other => Err(format!("{what} should have been refused for its input, and got {other:?}").into()),
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    let good = site.key();
    let bad_sets: Vec<(&str, Value)> = vec![
        ("an empty key set", Value::List(vec![])),
        ("a repeated key id", Value::List(vec![good.clone(), good.clone()])),
        ("a key not on its curve", Value::List(vec![off_the_curve(&good)])),
        (
            "a key set past its bound",
            Value::List((0..TOO_MANY_KEYS).map(|at| renamed(&good, &format!("k{at}"))).collect()),
        ),
    ];

    // A binding.
    let pair = pair_of(&site, "records");
    let claim = world.claim(&tenant, &pair)?;
    for (what, keys) in &bad_sets {
        let mut asked = world.bind_input(&site, "records", Marks::PEOPLE, claim);
        for held in &mut asked {
            if held.0 == field::KEYS {
                held.1 = keys.clone();
            }
        }
        let key = world.key();
        let request = PlatformRequest {
            key,
            action: PlatformAction::BindIssuer,
            input: asked,
            principal: the_platform(),
            verified_under: None,
        };
        refused_as_bad_input(world.answer(&tenant.log, &request)?, &format!("a binding with {what}"))?;
    }
    for (what, issuer, audience) in [
        ("a blank issuer", " ", "records"),
        ("a blank audience", site.name.as_str(), " "),
    ] {
        let mut asked = world.bind_input(&site, "records", Marks::PEOPLE, claim);
        for held in &mut asked {
            if held.0 == field::ISSUER {
                held.1 = text(issuer);
            } else if held.0 == field::AUDIENCE {
                held.1 = text(audience);
            }
        }
        let key = world.key();
        let request = PlatformRequest {
            key,
            action: PlatformAction::BindIssuer,
            input: asked,
            principal: the_platform(),
            verified_under: None,
        };
        refused_as_bad_input(world.answer(&tenant.log, &request)?, &format!("a binding with {what}"))?;
    }

    // The good one goes in, and with neither mark sent, which is the form every other binding here takes.
    let asked = world.bind_input(&site, "records", Marks::NONE, claim);
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;

    // A rotation.
    let now = world.now_ms();
    let credential = site.signed(&Claims::of("records", "subject-ann-ee66", now));
    let ann = world.verified(door, &presenting(&credential), "ann")?;
    for (what, keys) in &bad_sets {
        let asked = input([
            (field::ISSUER, text(&site.name)),
            (field::AUDIENCE, text("records")),
            (field::KEYS, keys.clone()),
        ]);
        let key = world.key();
        let request = PlatformRequest {
            key,
            action: PlatformAction::RotateKeys,
            input: asked,
            principal: the_platform(),
            verified_under: None,
        };
        refused_as_bad_input(world.answer(&tenant.log, &request)?, &format!("a rotation to {what}"))?;
    }
    world.verified(
        door,
        &presenting(&credential),
        "ann, after rotations that were all refused",
    )?;

    // The first-start issuer record.
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    for (what, keys) in &bad_sets {
        let asked = input([(field::ISSUER, text(&operator.name)), (field::KEYS, keys.clone())]);
        let key = world.key();
        let request = PlatformRequest {
            key,
            action: PlatformAction::RecordPlatformIssuer,
            input: asked,
            principal: the_platform(),
            verified_under: None,
        };
        refused_as_bad_input(
            world.answer(CLUSTER_LOG, &request)?,
            &format!("a first-start record with {what}"),
        )?;
    }
    for blank in [" ", ""] {
        let asked = input([(field::ISSUER, text(blank)), (field::KEYS, operator.keys())]);
        let key = world.key();
        let request = PlatformRequest {
            key,
            action: PlatformAction::RecordPlatformIssuer,
            input: asked,
            principal: the_platform(),
            verified_under: None,
        };
        refused_as_bad_input(
            world.answer(CLUSTER_LOG, &request)?,
            &format!("a first-start record with the issuer {blank:?}"),
        )?;
    }
    world.platform_issuer(&operator)?;
    let person = Issuer::drawn(seed, "https://acme.example/people", 1);
    world.bind(&tenant, &person, "records", Marks::PEOPLE)?;
    let bob = world.verified(
        door,
        &presenting(&person.signed(&Claims::of("records", "subject-bob-ee67", now))),
        "bob",
    )?;
    if ann.principal.kind() != CallerKind::AgentForPerson {
        return Err(format!("a binding with no mark set verified ann as {:?}", ann.principal).into());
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
