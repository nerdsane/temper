//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A `Host` a descriptor supplies is dropped, in any case and whatever it holds, on every hop, and the far
//! end hears only the destination's own, with the descriptor's other headers beside it. The call goes on:
//! dropped is not refused. A header that could smuggle a `Host` in another's value is refused and heard by
//! nobody.
use super::world::{API_ADDRESS, API_HOST, Called, Going, Run, SECURE_HOST, get, holds, name, some_of};
use crate::Ending;
use temper_egress::door::RefusedFor;
use temper_sim::outside::Answer;

const SUPPLIED: [&[(&str, &str)]; 7] = [
    &[("Host", "evil.example"), ("x-note", "kept")],
    &[("HOST", "evil.example"), ("x-note", "kept")],
    &[("host", "127.0.0.1"), ("x-note", "kept")],
    &[("hOsT", "api.declared.example:8080"), ("x-note", "kept")],
    &[("Host", "a"), ("x-note", "kept"), ("host", "b")],
    &[("x-note", "kept"), ("Host", "a\r\nx-smuggled: 1")],
    &[("x-note", "kept"), ("x-host", "also kept")],
];
const SMUGGLING: [&[(&str, &str)]; 3] = [
    &[("x-note", "a\r\nhost: evil.example")],
    &[("x-note", "a\nhost: evil.example")],
    &[("x-note\r\nhost", "evil.example")],
];

fn holds_only_its_own_host(called: &Called, host: &str, headers: &[(&str, &str)]) -> Going<()> {
    holds(called.status() == Some(200), || {
        format!(
            "a call with headers {headers:?} had to be answered, and was {}",
            called.said()
        )
    })?;
    holds(!called.heard.is_empty(), || {
        format!("a call with headers {headers:?} was heard by nobody")
    })?;
    for heard in &called.heard {
        holds(heard.header("host") == [host], || {
            format!(
                "with headers {headers:?} the far end heard the host {:?}",
                heard.header("host")
            )
        })?;
        holds(heard.header("x-smuggled").is_empty(), || {
            format!("with headers {headers:?} the far end heard a header smuggled in a dropped Host")
        })?;
    }
    let first = &called.heard[0];
    for (header, value) in headers
        .iter()
        .filter(|(header, _)| !header.eq_ignore_ascii_case("host"))
    {
        holds(first.header(header) == [*value], || {
            format!(
                "with headers {headers:?} the far end heard {header} as {:?}",
                first.header(header)
            )
        })?;
    }
    Ok(())
}

fn scripted(run: &mut Run) -> Going<()> {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(302, "/v1/end"));
    let (api, secure) = (name("api"), name("secure"));
    for headers in some_of(&mut run.rng, &SUPPLIED, 4) {
        let called = run.call(&get(&api, "x", headers))?;
        holds_only_its_own_host(&called, API_HOST, headers)?;
    }
    for headers in some_of(&mut run.rng, &SUPPLIED, 2) {
        let called = run.call(&get(&secure, "x", headers))?;
        holds_only_its_own_host(&called, SECURE_HOST, headers)?;
    }
    // A redirect the door follows gets no second chance at the header.
    for headers in some_of(&mut run.rng, &SUPPLIED, 2) {
        let called = run.call(&get(&api, "start", headers))?;
        holds_only_its_own_host(&called, API_HOST, headers)?;
        holds(called.heard.len() == 2, || {
            format!("a call that redirects once was heard {} times", called.heard.len())
        })?;
    }
    for headers in some_of(&mut run.rng, &SMUGGLING, 2) {
        let called = run.call(&get(&api, "x", headers))?;
        let refused = called
            .refused()
            .is_some_and(|r| r.cause == RefusedFor::Header && r.hop == 0);
        holds(refused, || {
            format!("headers {headers:?} had to be refused, and were {}", called.said())
        })?;
        holds(called.heard.is_empty(), || {
            format!("headers {headers:?} were refused and heard all the same")
        })?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = scripted(&mut run);
    run.finish(went)
}
