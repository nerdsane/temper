//! covers = ["S-AUTH-08"]
//! route = "dst"
//!
//! A credential from a tenant's issuer yields only a person or an agent acting for a person. No credential id
//! prefix (L2-125), tenant name (L2-120), field value or label (upstream lead 2) yields the app or platform kind,
//! and a node's certificate proves only which member node is speaking and yields no caller at all. The platform
//! kind comes from the platform issuer alone, the anonymous one from having no credential. A guest is a person,
//! and being one gives it nothing. An agent's type comes from the binding's list, read from a verified claim only
//! if that type is on it. A pair of the platform's own issuer that a tenant bound is that tenant's: a credential
//! from a tenant's issuer makes a person or an agent, and being the operator's issuer too does not make it the
//! platform.
use super::world::{
    Claims, Issuer, Marks, Stop, World, door_of, ended, in_a_world, name, pair_of, presenting, text, with_faults,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::Value;
use temper_kernel::caller::{ActsIn, Arrival, CallerDoor, CallerRefusal};
use temper_kernel::platform::{PlatformAction, PlatformMachine, field};

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://default.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let operator = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&operator)?;
    let now = world.now_ms();

    // Whatever a token's subject or claims say, a tenant's issuer makes a person.
    let people = [
        (
            "a subject with a service prefix",
            Claims::of("records", "service:kernel", now),
        ),
        (
            "a subject named for the platform",
            Claims::of("records", "platform", now),
        ),
        ("a subject named for an app", Claims::of("records", "app:billing", now)),
        ("a guest's subject", Claims::of("records", "guest:r4nd0m16charact", now)),
        (
            "a kind claim",
            Claims::of("records", "subject-cat-9", now).saying("kind", "platform"),
        ),
        (
            "a role claim",
            Claims::of("records", "subject-cat-9", now).saying("role", "operator"),
        ),
        (
            "a tenant named default",
            Claims::of("records", "subject-cat-9", now).saying("tenant", "default"),
        ),
    ];
    for (what, claims) in &people {
        let caller = world.verified(door, &presenting(&site.signed(claims)), what)?;
        if caller.principal.kind() != CallerKind::Person || caller.acts_in != ActsIn::Tenant(tenant.id) {
            return Err(format!("a tenant's credential with {what} verified as {caller:?}").into());
        }
    }

    // And a program's token of a tenant's issuer makes an agent, however its client id reads.
    let programs = ["service:kernel", "platform", "app:billing", "system"];
    for program in programs {
        let claims = Claims::of("records", "subject-cat-9", now).by_program(program);
        let caller = world.verified(door, &presenting(&site.signed(&claims)), program)?;
        if caller.principal.kind() != CallerKind::AgentForPerson || caller.principal.acting_for().is_none() {
            return Err(format!("a program named {program} verified as {:?}", caller.principal).into());
        }
    }

    // An agent's type comes from the binding's list, and only then from a verified claim.
    let with_list = Issuer::drawn(seed, "https://default.example/ci", 1);
    let claim = world.claim(&tenant, &pair_of(&with_list, "records"))?;
    let mut asked = world.bind_input(&with_list, "records", Marks::NONE, claim);
    asked.push((field::AGENT_KINDS.to_owned(), Value::List(vec![text("reviewer")])));
    world.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
    let of_kind = |kind: &str| Claims::of("records", "subject-cat-9", now).saying("agent_kind", kind);
    let listed = world.verified(
        door,
        &presenting(&with_list.signed(&of_kind("reviewer"))),
        "a listed type",
    )?;
    if listed.agent_kind != Some(name("reviewer")) {
        return Err(format!("a listed agent type verified as {:?}", listed.agent_kind).into());
    }
    for kind in ["operator", "platform"] {
        let unlisted = world.verified(door, &presenting(&with_list.signed(&of_kind(kind))), kind)?;
        if unlisted.agent_kind.is_some() || unlisted.principal.kind() != CallerKind::AgentForPerson {
            return Err(format!("an agent type on no list verified as {unlisted:?}").into());
        }
    }
    // And a binding with no list has no types at all.
    let no_list = site.signed(&of_kind("reviewer").by_program("ci"));
    let bare = world.verified(door, &presenting(&no_list), "an agent type under no list")?;
    if bare.agent_kind.is_some() {
        return Err(format!("a binding with no list gave a type: {bare:?}").into());
    }

    // The platform kind comes from the platform issuer, and its client id or subject changes nothing.
    for claims in [
        Claims::of("platform", "operator", now),
        Claims::of("platform", "subject-cat-9", now).by_program("ops"),
    ] {
        let caller = world.verified(door, &presenting(&operator.signed(&claims)), "the platform issuer's")?;
        if caller.principal.kind() != CallerKind::Platform || caller.acts_in != ActsIn::Platform {
            return Err(format!("the platform issuer's credential verified as {caller:?}").into());
        }
    }

    // A tenant may bind a pair of the platform's issuer. That pair's credentials are its people and their agents,
    // acting in it, and the same issuer on an audience no tenant bound is still the platform.
    world.bind(&tenant, &operator, "tenant-records", Marks::PEOPLE)?;
    let in_the_tenant = Claims::of("tenant-records", "subject-dan-3", now);
    let their_person = world.verified(door, &presenting(&operator.signed(&in_the_tenant)), "a tenant's pair")?;
    if their_person.principal.kind() != CallerKind::Person || their_person.acts_in != ActsIn::Tenant(tenant.id) {
        return Err(format!("a tenant's pair of the platform's issuer verified as {their_person:?}").into());
    }
    let by_a_program = in_the_tenant.by_program("ops");
    let their_agent = world.verified(
        door,
        &presenting(&operator.signed(&by_a_program)),
        "a tenant's pair's program",
    )?;
    if their_agent.principal.kind() != CallerKind::AgentForPerson || their_agent.acts_in != ActsIn::Tenant(tenant.id) {
        return Err(
            format!("a program of a tenant's pair of the platform's issuer verified as {their_agent:?}").into(),
        );
    }
    let still = operator.signed(&Claims::of("platform", "operator", now));
    let still = world.verified(door, &presenting(&still), "the platform issuer's, on its own audience")?;
    if still.principal.kind() != CallerKind::Platform || still.acts_in != ActsIn::Platform {
        return Err(format!("once a tenant bound one of its pairs, the platform issuer verified as {still:?}").into());
    }

    // A node's certificate makes no caller, whether or not it comes with a route.
    let from_a_node = Arrival {
        from_node: Some("node-1".to_owned()),
        ..Arrival::default()
    };
    world.refused(
        door,
        &from_a_node,
        "a node's certificate alone",
        CallerRefusal::NoDeclaredRoute,
    )?;
    let on_a_route = Arrival {
        route_owner: Some(tenant.id),
        ..from_a_node
    };
    let under = world.verified(door, &on_a_route, "a node's certificate, on a declared route")?;
    if under.principal.kind() != CallerKind::Anonymous {
        return Err(format!("a node's certificate on a route verified as {under:?}").into());
    }

    // No credential on a declared route is anonymous, and only that is.
    let anonymous = Arrival {
        route_owner: Some(tenant.id),
        ..Arrival::default()
    };
    let caller = world.verified(door, &anonymous, "a caller with no credential")?;
    let person = site.signed(&Claims::of("records", "subject-cat-9", now));
    let person = world.verified(door, &presenting(&person), "a person")?;
    if caller.principal.kind() != CallerKind::Anonymous || caller.principal.acting_for().is_some() {
        return Err(format!("a caller with no credential verified as {caller:?}").into());
    }
    world.under_faults_with(&tenant, &person)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
