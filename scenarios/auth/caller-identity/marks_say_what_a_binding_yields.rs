//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A binding's two marks are each off unless set, and they sit in the binding, never in the token. With no mark
//! that it signs people in, a credential verified against it yields only an agent, whatever it claims, so a
//! program's key can't mint a person, and S-POLICY-05 rests every approval on the person kind. With that mark, a
//! subject with no client id is a person, and one with a client id an agent acting for that person. A rotation
//! keeps the marks.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, input, pair_input, pair_of, presenting, text,
    the_platform, with_faults,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, Value};
use temper_kernel::caller::{CallerDoor, VerifiedCaller};
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};

const ANN: &str = "subject-ann-cc44";

fn agent_for_ann(caller: &VerifiedCaller, what: &str) -> Result<(), Stop> {
    if caller.principal.kind() == CallerKind::AgentForPerson && caller.principal.acting_for().is_some() {
        Ok(())
    } else {
        Err(format!(
            "{what} verified as {:?}, and only an agent for a person may",
            caller.principal
        )
        .into())
    }
}

fn is_off(fact: &std::collections::BTreeMap<Name, Value>, word: &str) -> bool {
    let name = super::world::name(word);
    !matches!(fact.get(&name), Some(Value::Bool(true)))
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    // Bound with neither mark sent at all.
    let program = Issuer::drawn(seed, "https://acme.example/ci", 1);
    world.bind(&tenant, &program, "records", Marks::NONE)?;

    let key = world.key();
    let read = PlatformRequest {
        key,
        action: PlatformAction::ReadBinding,
        input: pair_input(&pair_of(&program, "records")),
        principal: the_platform(),
        verified_under: None,
    };
    let PlatformReply::Found { fact, .. } = world.answer(&tenant.log, &read)? else {
        return Err("a binding just made reads as nothing".into());
    };
    if !is_off(&fact, field::SIGNS_PEOPLE_IN) || !is_off(&fact, field::MANAGES_APPS) {
        return Err(format!("a binding with no mark set reads {fact:?}").into());
    }

    let now = world.now_ms();

    // Under a binding that signs people in: no client id is a person, a client id an agent for that person.
    let person = world.verified(door, &presenting(&site.signed(&Claims::of("records", ANN, now))), "ann")?;
    if person.principal.kind() != CallerKind::Person || person.principal.acting_for().is_some() {
        return Err(format!(
            "ann, under a binding that signs people in, verified as {:?}",
            person.principal
        )
        .into());
    }
    let her_program = site.signed(&Claims::of("records", ANN, now).by_program("helper"));
    let agent = world.verified(door, &presenting(&her_program), "ann's program")?;
    agent_for_ann(&agent, "a client id under a binding that signs people in")?;
    if agent.principal.acting_for() != Some(person.principal.id()) {
        return Err(format!(
            "ann's program acts for {:?}, and ann is {:?}",
            agent.principal.acting_for(),
            person.principal.id()
        )
        .into());
    }

    // Under a binding with no mark, nothing a token says makes a person: not the lack of a client id, and not
    // any claim that it may.
    let unmarked = [
        ("no client id", Claims::of("records", ANN, now)),
        ("a client id", Claims::of("records", ANN, now).by_program("ci")),
        (
            "a claim that it signs people in",
            Claims::of("records", ANN, now).saying(field::SIGNS_PEOPLE_IN, "true"),
        ),
        (
            "a claim that it is a person",
            Claims::of("records", ANN, now).saying("kind", "person"),
        ),
        ("an amr claim", Claims::of("records", ANN, now).saying("amr", "pwd")),
    ];
    for (what, claims) in &unmarked {
        let caller = world.verified(door, &presenting(&program.signed(claims)), what)?;
        agent_for_ann(&caller, &format!("a token with {what}, from a binding with no mark,"))?;
    }

    // A rotation keeps the marks as they were.
    let rotated = Issuer::drawn(seed, &site.name, 2);
    let asked = input([
        (field::ISSUER, text(&site.name)),
        (field::AUDIENCE, text("records")),
        (field::KEYS, rotated.keys()),
    ]);
    world.platform(&tenant.log, PlatformAction::RotateKeys, asked)?;
    world.holder_dies(&tenant.log)?;
    let after = world.verified(
        door,
        &presenting(&rotated.signed(&Claims::of("records", ANN, now))),
        "ann, after a rotation",
    )?;
    if after.principal.kind() != CallerKind::Person {
        return Err(format!("a rotation took the mark away: ann verified as {:?}", after.principal).into());
    }
    world.under_faults_with(&tenant, &after)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
