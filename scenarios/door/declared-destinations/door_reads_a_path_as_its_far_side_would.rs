//! covers = ["S-DOOR-07"]
//! route = "dst"
//!
//! A destination fixes a scheme, a host, a port and a prefix, and each is its own check, on the first hop and on every
//! redirect. A path is read however its far side may read it, an escape decoded as often as anyone might decode it,
//! so no writing of a dot or a separator leaves the prefix, while what stays under it goes through. A redirect that
//! changes the scheme alone, on the same port, leaves its destination. This cluster's own API is refused as what it
//! is, whichever hop names it and in whatever case the operator wrote it. A destination is only what the bundle
//! declares it as: a connection service's has no endpoint here, and any other door's name reaches nothing.
use super::world::{API_ADDRESS, Going, Run, holds, name, some_of};
use crate::Ending;
use temper_egress::client::Client;
use temper_egress::door::{EffectDescriptor, EgressDoor, Outcome, RefusedFor};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme};
use temper_ir::limits::Milliseconds;
use temper_sim::outside::Answer;

/// What decodes, once or many times, to a path out of the prefix.
const LEAVE_THE_PREFIX: [&str; 12] = [
    "/v1/..%2fadmin",
    "/v1/..%2Fadmin",
    "/v1/%2e%2e%2fadmin",
    "/v1/%2E%2E%2Fadmin",
    "/v1/..%5cadmin",
    "/v1/%252e%252e/admin",
    "/v1/%252E%252E/admin",
    "/v1/..%252fadmin",
    "/v1/%252e%252e%252fadmin",
    "/v1/%25252e%25252e/admin",
    "/v1/..%25252fadmin",
    "/v1/x/%2e%2e%2f%2e%2e/admin",
];
/// What stays under it however it is read.
const STAY_UNDER: [&str; 4] = ["/v1/a%20b", "/v1/x%2fy", "/v1/x/%2e%2e/y", "/v1/%2e/y"];
/// Each changes one thing a destination fixes, the rest being its own.
const LEAVE_THE_DESTINATION: [&str; 4] = [
    "https://api.declared.example:80/v1/x",
    "http://api.declared.example:443/v1/x",
    "http://evil.example:80/v1/x",
    "//evil.example:80/v1/x",
];
/// This cluster's own API, as a redirect may write it.
const OWN_API: [&str; 3] = [
    "http://api.cluster.example/v1/x",
    "http://API.CLUSTER.EXAMPLE/v1/x",
    "//api.cluster.example/v1/x",
];
const OWN_HOST: &str = "api.cluster.example";

fn refused_at(run: &mut Run, supplied: &str, hop: u32, why: impl Fn(&RefusedFor) -> bool) -> Going<()> {
    let call = run.get("api", supplied)?;
    let right = call
        .refused()
        .is_some_and(|refused| refused.hop == hop && why(&refused.cause));
    holds(right, || format!("{supplied} at hop {hop} was {}", call.said()))
}

fn a_redirect_to(run: &mut Run, location: &str) {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(307, location));
}

fn paths(run: &mut Run) -> Going<()> {
    let leaving = some_of(&mut run.rng, &LEAVE_THE_PREFIX, LEAVE_THE_PREFIX.len());
    for location in leaving {
        // As what a caller supplies under the prefix: the same text less the prefix.
        let supplied = location.strip_prefix("/v1/").unwrap_or(location);
        refused_at(run, supplied, 0, |cause| *cause == RefusedFor::LeavesPrefix)?;
        a_redirect_to(run, location);
        refused_at(run, "start", 1, |cause| *cause == RefusedFor::LeavesPrefix)?;
    }
    for location in STAY_UNDER {
        a_redirect_to(run, location);
        let call = run.get("api", "start")?;
        holds(call.status() == Some(200), || {
            format!(
                "a redirect to {location}, which stays under the prefix, was {}",
                call.said()
            )
        })?;
        holds(call.heard.len() == 2, || {
            format!("a redirect to {location} was not followed")
        })?;
    }
    Ok(())
}

fn destinations(run: &mut Run) -> Going<()> {
    for location in LEAVE_THE_DESTINATION {
        a_redirect_to(run, location);
        refused_at(run, "start", 1, |cause| *cause == RefusedFor::LeavesDestination)?;
    }
    for location in OWN_API {
        a_redirect_to(run, location);
        refused_at(run, "start", 1, |cause| *cause == RefusedFor::ClusterApi)?;
    }
    Ok(())
}

fn endpoint(called: &str, host: &str) -> Door {
    Door::Destination(Destination {
        name: name(called),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: host.to_owned(),
            port: 80,
            path_prefix: "/v1/".to_owned(),
            streamed: None,
        }),
    })
}

/// The door of a bundle that names this cluster, written as the operator wrote it, and a connection service.
fn door_of_another_bundle(run: &Run) -> EgressDoor {
    let service = Door::Destination(Destination {
        name: name("through_a_service"),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::ConnectionService {
            service: name("a_service"),
            tool: name("a_tool"),
        },
    });
    let doors = [endpoint("ourselves", OWN_HOST), service];
    EgressDoor::new(
        Client::over(Box::new(run.outside.clone())),
        &doors,
        &["API.Cluster.Example"],
    )
}

fn refused_by_that_door(run: &mut Run, door: &EgressDoor, called: &str, wanted: &RefusedFor) -> Going<()> {
    let destination = name(called);
    let descriptor = EffectDescriptor {
        destination: &destination,
        method: temper_egress::client::Method::Get,
        path_and_query: "x",
        headers: &[],
        body: &[],
    };
    let task = door.call(&descriptor);
    let Some(outcome) = run.sim.run_task(task, &mut run.checks)? else {
        return Ok(());
    };
    let right = matches!(&outcome, Outcome::Refused(refused) if refused.hop == 0 && refused.cause == *wanted);
    holds(right, || format!("{called} had to be refused for {wanted:?}"))
}

fn what_a_bundle_declares(run: &mut Run) -> Going<()> {
    let door = door_of_another_bundle(run);
    refused_by_that_door(run, &door, "ourselves", &RefusedFor::ClusterApi)?;
    refused_by_that_door(run, &door, "through_a_service", &RefusedFor::NoConnectionService)?;
    refused_by_that_door(run, &door, "nothing_declares_this", &RefusedFor::NotDeclared)
}

fn script(run: &mut Run) -> Going<()> {
    paths(run)?;
    destinations(run)?;
    what_a_bundle_declares(run)
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
