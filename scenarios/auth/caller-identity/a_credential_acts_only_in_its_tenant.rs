//! covers = ["S-AUTH-02"]
//! route = "dst"
//!
//! A credential acts in its issuer's tenant and no other: a token from tenant A's issuer that names tenant B in
//! a header, its path, its body or a field is refused (L2-L12, nerdsane F-13), and nothing in B changes. One
//! header that agrees is ignored. More than one `Authorization` header, or tenant headers that disagree, are
//! refused before any work, on every route. An anonymous caller acts only in the tenant owning the route it
//! called under, and its header picks nothing (L2-172). A pair bound to one app is refused at another.
use super::world::{
    Claims, Issuer, Marks, Stop, Tenant, World, acts_in_tenant, door_of, ended, in_a_world, pair_of, presenting,
    with_faults, with_header,
};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::caller::{ActsIn, Arrival, CallerDoor, CallerRefusal, Verification, Verifying};
use temper_kernel::platform::{PlatformAction, PlatformMachine, app_value, field};

const ANN: &str = "subject-ann-aa11";

fn header_of(tenant: &Tenant) -> String {
    tenant.id.as_value_text()
}

/// That nothing was asked of any log: the door refused this on what arrived.
fn refused_before_any_work(door: &CallerDoor, arrival: &Arrival, reason: CallerRefusal, now: u64) -> Result<(), Stop> {
    match door.begin(arrival, now) {
        Verifying::Done(Verification::Refused(said)) if said == reason => Ok(()),
        other => Err(format!("this should have been refused as {reason:?} before any work, and got {other:?}").into()),
    }
}

fn script(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(), Stop> {
    let [a, b] = [world.tenant()?, world.tenant()?];
    let a_site = Issuer::drawn(seed, "https://a.example/site", 1);
    let b_site = Issuer::drawn(seed, "https://b.example/site", 1);
    world.bind(&a, &a_site, "records", Marks::PEOPLE)?;
    world.bind(&b, &b_site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let token = a_site.signed(&Claims::of("records", ANN, now));

    let plain = world.verified(door, &presenting(&token), "a's person")?;
    acts_in_tenant(&plain, &a)?;

    // One header that agrees is ignored, in either spelling.
    for header in ["X-Tenant-Id", "x-tenant-id"] {
        let agreeing = with_header(presenting(&token), header, &header_of(&a));
        acts_in_tenant(&world.verified(door, &agreeing, "a's person, naming a")?, &a)?;
    }

    // Naming the other tenant anywhere is refused, and the tenant it names is not touched.
    let before = world.log_of(&b.log)?.len();
    let naming = |arrival: Arrival, tenant: &Tenant| Arrival {
        named_tenants: vec![tenant.id],
        ..arrival
    };
    let tries = [
        (
            "a header",
            with_header(presenting(&token), "X-Tenant-Id", &header_of(&b)),
        ),
        (
            "a header, lower case",
            with_header(presenting(&token), "x-tenant-id", &header_of(&b)),
        ),
        ("its path, body or a field", naming(presenting(&token), &b)),
    ];
    for (place, arrival) in &tries {
        let who = format!("a's person naming b in {place}");
        world.refused(door, arrival, &who, CallerRefusal::NamesAnotherTenant)?;
    }
    if world.log_of(&b.log)?.len() != before {
        return Err("a request refused for naming b changed b's log".into());
    }

    // These two are refused on what arrived, whatever they present.
    let two_credentials = with_header(presenting(&token), "authorization", &format!("Bearer {token}"));
    refused_before_any_work(door, &two_credentials, CallerRefusal::TwoAuthorizations, now)?;
    let disagreeing = with_header(
        with_header(presenting(&token), "X-Tenant-Id", &header_of(&a)),
        "X-Tenant-Id",
        &header_of(&b),
    );
    refused_before_any_work(door, &disagreeing, CallerRefusal::TenantHeadersDisagree, now)?;
    let anonymously = Arrival {
        route_owner: Some(a.id),
        ..with_header(
            with_header(Arrival::default(), "X-Tenant-Id", &header_of(&a)),
            "X-Tenant-Id",
            &header_of(&b),
        )
    };
    refused_before_any_work(door, &anonymously, CallerRefusal::TenantHeadersDisagree, now)?;

    // An anonymous caller acts in the tenant that owns its route, and a header can't move it.
    let under_route = Arrival {
        route_owner: Some(a.id),
        ..Arrival::default()
    };
    let anonymous = world.verified(door, &under_route, "a caller under a's route")?;
    acts_in_tenant(&anonymous, &a)?;
    if anonymous.principal.kind() != CallerKind::Anonymous || anonymous.verified_under.is_some() {
        return Err(format!("a caller with no credential verified as {anonymous:?}").into());
    }
    let following = with_header(under_route.clone(), "X-Tenant-Id", &header_of(&b));
    world.refused(
        door,
        &following,
        "a's route naming b",
        CallerRefusal::NamesAnotherTenant,
    )?;
    world.refused(
        door,
        &Arrival::default(),
        "no route and no credential",
        CallerRefusal::NoDeclaredRoute,
    )?;
    let header_alone = with_header(Arrival::default(), "X-Tenant-Id", &header_of(&b));
    world.refused(
        door,
        &header_alone,
        "a header and nothing else",
        CallerRefusal::NoDeclaredRoute,
    )?;

    // A platform credential acts as the platform, in no tenant.
    let platform_issuer = Issuer::drawn(seed, "https://operator.example/", 1);
    world.platform_issuer(&platform_issuer)?;
    let operator = platform_issuer.signed(&Claims::of("platform", "operator", now));
    let as_platform = world.verified(door, &presenting(&operator), "the operator")?;
    if as_platform.acts_in != ActsIn::Platform || as_platform.principal.kind() != CallerKind::Platform {
        return Err(format!("the operator verified as {as_platform:?}").into());
    }

    // A pair bound to one app is refused at another, with a typed reason.
    let bound = Issuer::drawn(seed, "https://a.example/one-app", 1);
    let ours = world.app_by(&a, &plain, "ours")?;
    let theirs = world.app_by(&a, &plain, "theirs")?;
    let claim = world.claim(&a, &pair_of(&bound, "records"))?;
    let mut asked = world.bind_input(&bound, "records", Marks::PEOPLE, claim);
    asked.push((field::APP.to_owned(), app_value(ours)));
    world.platform(&a.log, PlatformAction::BindIssuer, asked)?;
    let for_one = bound.signed(&Claims::of("records", ANN, now));
    let at = |app| Arrival {
        app: Some(app),
        ..presenting(&for_one)
    };
    acts_in_tenant(&world.verified(door, &at(ours), "the one app's own caller")?, &a)?;
    world.refused(
        door,
        &at(theirs),
        "one app's caller at another",
        CallerRefusal::BoundToAnotherApp,
    )?;
    world.under_faults_with(&a, &plain)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| script(world, &door, seed));
    ended(&traces, went)
}
