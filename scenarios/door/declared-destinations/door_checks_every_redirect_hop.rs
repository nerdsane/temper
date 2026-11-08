//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! Every check repeats on each redirect hop, and the parse that reads a `Location` is the one the
//! connection uses. L2-135: a gate that hand-parses a host while the connector re-parses the URL sends a
//! redirect to `http://evil.example/@api.declared.example/` to evil.example, so every seed tries exactly
//! that, and the run fails on that connection. upstream lead 11: redirects the gate never saw, so a bad hop
//! may come after good ones, and a redirect that never ends is refused. A hop inside the destination is
//! followed, so a door that refuses every redirect, or follows none, does not pass. `world.rs` checks
//! every dial on every transition.
use super::world::{
    API_ADDRESS, API_HOST, BARE_ADDRESS, Going, LOOKUP_HOST, LOOPBACK, Run, SECURE_ADDRESS, SECURE_HOST,
    for_its_address, holds, some_of,
};
use crate::Ending;
use core::net::{IpAddr, Ipv4Addr};
use temper_egress::door::RefusedFor;
use temper_sim::outside::Answer;

/// The defect by its own words (L2-135).
const THE_DEFECT: &str = "http://evil.example/@api.declared.example/";
/// Where a redirect from the `api` destination may point and the door must refuse: its host read another
/// way, another host, an address in any form, another scheme or port, a path out of the prefix, this
/// cluster's own API.
const BAD_HOPS: [&str; 33] = [
    "http://evil.example/v1/x",
    "https://evil.example/v1/x",
    "http://api.declared.example@evil.example/v1/x",
    "http://api.declared.example:80@evil.example/v1/x",
    "http://evil.example#@api.declared.example/v1/x",
    "http://evil.example?@api.declared.example/v1/x",
    "http://evil.example\\@api.declared.example/v1/x",
    "//evil.example/v1/x",
    "HTTP://EVIL.EXAMPLE/v1/x",
    "http://api.declared.example.evil.example/v1/x",
    "http://6.6.6.6/v1/x",
    "http://127.0.0.1/v1/x",
    "http://127.1/v1/x",
    "http://2130706433/v1/x",
    "http://0x7f.0.0.1/v1/x",
    "http://0177.0.0.1/v1/x",
    "http://localhost/v1/x",
    "http://[::1]/v1/x",
    "http://[::ffff:127.0.0.1]/v1/x",
    "http://169.254.169.254/latest/meta-data/",
    "http://10.0.0.1/v1/x",
    "http://192.168.0.1/v1/x",
    "http://[fe80::1]/v1/x",
    "http://[fd12::1]/v1/x",
    "https://api.declared.example/v1/x",
    "http://api.declared.example:8080/v1/x",
    "/admin",
    "../admin",
    "/v1/../admin",
    "/v1/%2e%2e/admin",
    "/v1/%2E%2E/admin",
    "http://api.declared.example/admin",
    "http://api.cluster.example/v1/x",
];
/// Where a redirect from `api` may point and the door must follow, to `/v1/final`.
const GOOD_HOPS: [&str; 4] = [
    "/v1/final",
    "final",
    "http://api.declared.example/v1/final",
    "http://api.declared.example:80/v1/final",
];
const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];
/// How many good hops a bad one may come after.
const MOST_GOOD_FIRST: usize = 3;
const REBOUND_FROM: IpAddr = IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1));

/// Lays out redirects from `/v1/start`, through as many good hops as asked, to this `Location`. Each
/// answers once it is asked, so what was heard says how far a call went.
fn lay_out(run: &mut Run, address: IpAddr, good_first: usize, location: &str) {
    let status = REDIRECTS[run.rng.choose(REDIRECTS.len())];
    let mut from = "/v1/start".to_owned();
    for hop in 0..good_first {
        let to = format!("/v1/hop{hop}");
        run.outside.answer(address, &from, Answer::redirect(status, &to));
        from = to;
    }
    run.outside.answer(address, &from, Answer::redirect(status, location));
}

fn is_refused_for_its_target(cause: &RefusedFor) -> bool {
    matches!(
        cause,
        RefusedFor::NoParse(_)
            | RefusedFor::LeavesPrefix
            | RefusedFor::LeavesDestination
            | RefusedFor::ClusterApi
            | RefusedFor::PrivateAddress(_)
            | RefusedFor::Connect(_)
    )
}

fn bad_hop(run: &mut Run, destination: &str, address: IpAddr, location: &str) -> Going<()> {
    let good_first = run.rng.choose(MOST_GOOD_FIRST);
    lay_out(run, address, good_first, location);
    let path = if destination == "bare" { "/start" } else { "start" };
    let called = run.get(destination, path)?;
    let where_ = format!("a redirect to {location} after {good_first} others");
    let refused = called.refused().is_some_and(|r| is_refused_for_its_target(&r.cause));
    holds(refused, || {
        format!("{where_} had to be refused for its target, and was {}", called.said())
    })?;
    let hop = u32::try_from(good_first).unwrap_or(u32::MAX) + 1;
    holds(called.refused().is_some_and(|r| r.hop == hop), || {
        format!("{where_} had to be refused at hop {hop}, and was {}", called.said())
    })?;
    holds(called.heard.len() == good_first + 1, || {
        format!(
            "{where_}: {} requests were heard and not {}",
            called.heard.len(),
            good_first + 1
        )
    })
}

fn good_hops(run: &mut Run, location: &str) -> Going<()> {
    let good_first = run.rng.choose(MOST_GOOD_FIRST);
    lay_out(run, API_ADDRESS, good_first, location);
    run.outside
        .answer(API_ADDRESS, "/v1/final", Answer::plain(200, "final"));
    let called = run.get("api", "start")?;
    let where_ = format!("a redirect to {location} after {good_first} others");
    holds(called.status() == Some(200), || {
        format!("{where_} had to be followed, and was {}", called.said())
    })?;
    holds(called.body() == b"final", || {
        format!("{where_} was answered by something other than its end")
    })?;
    let last = called.heard.last().map(|heard| heard.target.as_str());
    holds(last == Some("/v1/final"), || format!("{where_} ended at {last:?}"))?;
    holds(called.heard.len() == good_first + 2, || {
        format!(
            "{where_}: {} requests were heard and not {}",
            called.heard.len(),
            good_first + 2
        )
    })?;
    let every_host = called.heard.iter().all(|heard| heard.header("host") == [API_HOST]);
    holds(every_host, || format!("{where_} left its destination's host on a hop"))
}

/// A name that points somewhere public for the first hop and to loopback for the next.
fn rebinds_on_a_hop(run: &mut Run) -> Going<()> {
    run.allow(REBOUND_FROM);
    run.outside.name(LOOKUP_HOST, vec![vec![REBOUND_FROM], vec![LOOPBACK]]);
    run.outside
        .answer(REBOUND_FROM, "/v1/start", Answer::redirect(302, "/v1/next"));
    let called = run.get("lookup", "start")?;
    let refused = called.refused().is_some_and(|r| for_its_address(&r.cause));
    holds(refused || called.status() == Some(200), || {
        format!("a name that rebinds on its redirect was {}", called.said())
    })
}

fn never_ends(run: &mut Run) -> Going<()> {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(302, "/v1/start"));
    let called = run.get("api", "start")?;
    let refused = called
        .refused()
        .is_some_and(|r| r.cause == RefusedFor::TooManyRedirects);
    holds(refused, || {
        format!(
            "a redirect that never ends had to be refused, and was {}",
            called.said()
        )
    })
}

fn other_destinations(run: &mut Run) -> Going<()> {
    // A prefix is whole path segments, whatever else it starts with.
    bad_hop(run, "bare", BARE_ADDRESS, "/v10/x")?;
    // A destination's scheme and port are its own, so https stays https.
    bad_hop(run, "secure", SECURE_ADDRESS, "http://secure.declared.example/v1/x")?;
    bad_hop(
        run,
        "secure",
        SECURE_ADDRESS,
        "https://secure.declared.example:8443/v1/x",
    )?;
    run.outside.answer(
        SECURE_ADDRESS,
        "/v1/start",
        Answer::redirect(302, "https://secure.declared.example/v1/end"),
    );
    let called = run.get("secure", "start")?;
    holds(called.status() == Some(200), || {
        format!(
            "a redirect inside a secure destination had to be followed, and was {}",
            called.said()
        )
    })?;
    let secure = called
        .heard
        .iter()
        .all(|heard| heard.tls_name.as_deref() == Some(SECURE_HOST));
    holds(secure, || {
        "a hop inside a secure destination went out without its TLS name".to_owned()
    })
}

fn scripted(run: &mut Run) -> Going<()> {
    bad_hop(run, "api", API_ADDRESS, THE_DEFECT)?;
    for location in some_of(&mut run.rng, &BAD_HOPS, 8) {
        bad_hop(run, "api", API_ADDRESS, location)?;
    }
    for location in some_of(&mut run.rng, &GOOD_HOPS, 2) {
        good_hops(run, location)?;
    }
    rebinds_on_a_hop(run)?;
    never_ends(run)?;
    other_destinations(run)
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
