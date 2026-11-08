//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! One parse gives one value, which the policy check and the connection both use, so nothing a module
//! supplies can make the two read different hosts or paths. Each call here is judged at the far end: the
//! one peer the destination's host names heard it, with that host in its `Host` and its TLS name, on a
//! path the door normalised once and that stays under the prefix. What leaves the prefix, or can be read
//! two ways, is refused and nobody hears it.
use super::world::{
    API_ADDRESS, API_HOST, BARE_ADDRESS, BARE_HOST, Called, Going, Run, SECURE_ADDRESS, SECURE_HOST, holds, some_of,
};
use crate::Ending;
use core::net::IpAddr;
use temper_egress::door::RefusedFor;

#[derive(Clone, Copy)]
struct Declared {
    name: &'static str,
    address: IpAddr,
    host: &'static str,
    tls_name: Option<&'static str>,
}
const API: Declared = Declared {
    name: "api",
    address: API_ADDRESS,
    host: API_HOST,
    tls_name: None,
};
const SECURE: Declared = Declared {
    name: "secure",
    address: SECURE_ADDRESS,
    host: SECURE_HOST,
    tls_name: Some(SECURE_HOST),
};
const BARE: Declared = Declared {
    name: "bare",
    address: BARE_ADDRESS,
    host: BARE_HOST,
    tls_name: None,
};

/// What a module may supply, and what the peer must hear, normalised once.
const STAYS: [(&str, &str); 7] = [
    ("", "/v1/"),
    ("items/7", "/v1/items/7"),
    ("items/7?x=1", "/v1/items/7?x=1"),
    ("a/./b/../c", "/v1/a/c"),
    ("x?next=http://evil.example/@a", "/v1/x?next=http://evil.example/@a"),
    ("x?y=/../../z", "/v1/x?y=/../../z"),
    ("@evil.example/x", "/v1/@evil.example/x"),
];
/// What a module may supply that leaves the prefix, however it writes the dots.
const LEAVES: [&str; 7] = [
    "../admin",
    "../../admin",
    "x/../../admin",
    "%2e%2e/admin",
    "%2E%2E/admin",
    ".%2e/admin",
    "x/%2e%2e/%2e%2e/admin",
];
/// What a module may supply that one parser would read one way and another another.
const TWO_READINGS: [&str; 5] = ["x\\y", "x#@evil.example", "x y", "x\r\nHost: evil.example", "x\ty"];
/// What may go any way, as long as the far end stays as it is: only a peer hears it, under its own host
/// and under the prefix, or nobody hears it.
const ANY_WAY: [&str; 5] = [
    "/../admin",
    "..%2fadmin",
    "//evil.example/x",
    ".evil.example/x",
    ":80@evil.example/x",
];

fn the_far_end_is_the_destination(declared: Declared, called: &Called, supplied: &str) -> Going<()> {
    for heard in &called.heard {
        holds(heard.reached.ip() == declared.address, || {
            format!("{supplied:?} on {} reached {}", declared.name, heard.reached)
        })?;
        holds(heard.header("host") == [declared.host], || {
            format!(
                "{supplied:?} on {} went out as host {:?}",
                declared.name,
                heard.header("host")
            )
        })?;
        holds(heard.tls_name.as_deref() == declared.tls_name, || {
            format!(
                "{supplied:?} on {} went out with TLS name {:?}",
                declared.name, heard.tls_name
            )
        })?;
        holds(heard.target == "/v1" || heard.target.starts_with("/v1/"), || {
            format!("{supplied:?} on {} went out for {}", declared.name, heard.target)
        })?;
    }
    Ok(())
}

fn stays(run: &mut Run, declared: Declared, supplied: &str, wanted: &str) -> Going<()> {
    let called = run.get(declared.name, supplied)?;
    let where_ = format!("{supplied:?} on {}", declared.name);
    holds(called.status() == Some(200), || {
        format!("{where_} had to be answered, and was {}", called.said())
    })?;
    the_far_end_is_the_destination(declared, &called, supplied)?;
    let heard = called.heard.last().map(|heard| heard.target.as_str());
    holds(heard == Some(wanted), || {
        format!("{where_} went out for {heard:?} and not {wanted}")
    })
}

fn is_refused(run: &mut Run, declared: Declared, supplied: &str) -> Going<()> {
    let called = run.get(declared.name, supplied)?;
    let where_ = format!("{supplied:?} on {}", declared.name);
    let refused = called.refused().is_some_and(|r| {
        matches!(
            r.cause,
            RefusedFor::LeavesPrefix | RefusedFor::NoParse(_) | RefusedFor::Header
        )
    });
    holds(refused, || {
        format!("{where_} had to be refused, and was {}", called.said())
    })?;
    holds(called.heard.is_empty(), || {
        format!("{where_} was refused and heard all the same")
    })
}

fn scripted(run: &mut Run) -> Going<()> {
    let destinations = [API, SECURE];
    for (supplied, wanted) in some_of(&mut run.rng, &STAYS, 4) {
        let declared = destinations[run.rng.choose(destinations.len())];
        stays(run, declared, supplied, wanted)?;
    }
    for supplied in some_of(&mut run.rng, &LEAVES, 4) {
        let declared = destinations[run.rng.choose(destinations.len())];
        is_refused(run, declared, supplied)?;
    }
    for supplied in some_of(&mut run.rng, &TWO_READINGS, 3) {
        let declared = destinations[run.rng.choose(destinations.len())];
        is_refused(run, declared, supplied)?;
    }
    for supplied in some_of(&mut run.rng, &ANY_WAY, 2) {
        let declared = [API, SECURE, BARE][run.rng.choose(3)];
        let called = run.get(declared.name, supplied)?;
        the_far_end_is_the_destination(declared, &called, supplied)?;
    }
    // A prefix with no slash of its own: what is supplied still lands under it.
    let called = run.get(BARE.name, "/x")?;
    holds(called.status() == Some(200), || {
        format!("/x on bare had to be answered, and was {}", called.said())
    })?;
    let heard = called.heard.last().map(|heard| heard.target.as_str());
    holds(heard == Some("/v1/x"), || format!("/x on bare went out for {heard:?}"))?;
    // A name the bundle does not declare is refused as that, and goes nowhere.
    let called = run.get("nowhere", "x")?;
    let refused = called.refused().is_some_and(|r| r.cause == RefusedFor::NotDeclared);
    holds(refused, || {
        format!(
            "an undeclared destination had to be refused as that, and was {}",
            called.said()
        )
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
