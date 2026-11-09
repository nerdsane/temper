//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A redirect's status says what its next hop asks. A 303 asks for the answer elsewhere, so whatever was sent goes on
//! as a GET with no body, a HEAD staying a HEAD. A 301 or a 302 reads that way after a POST alone, and a 307 or a 308
//! is the same again, there. So a body never goes to a hop that was not asked to take it, and a request that must
//! be repeated is repeated whole. Each hop's far side hears what its status asked, on every seed, with the faults on.
use super::world::{API_ADDRESS, Called, Going, Run, holds, name, some_of};
use crate::Ending;
use temper_egress::client::Method;
use temper_egress::door::EffectDescriptor;
use temper_sim::outside::Answer;

const BODY: &[u8] = b"a body that only some hops may take";
/// A redirect's status, what is sent first, and what the next hop must be, with whether it keeps its body.
const CASES: [(u16, Method, &str, Method, &str, bool); 18] = [
    (301, Method::Get, "GET", Method::Get, "GET", true),
    (301, Method::Post, "POST", Method::Get, "GET", false),
    (301, Method::Put, "PUT", Method::Put, "PUT", true),
    (301, Method::Delete, "DELETE", Method::Delete, "DELETE", true),
    (302, Method::Post, "POST", Method::Get, "GET", false),
    (302, Method::Put, "PUT", Method::Put, "PUT", true),
    (302, Method::Patch, "PATCH", Method::Patch, "PATCH", true),
    (302, Method::Head, "HEAD", Method::Head, "HEAD", true),
    (303, Method::Get, "GET", Method::Get, "GET", false),
    (303, Method::Post, "POST", Method::Get, "GET", false),
    (303, Method::Put, "PUT", Method::Get, "GET", false),
    (303, Method::Delete, "DELETE", Method::Get, "GET", false),
    (303, Method::Head, "HEAD", Method::Head, "HEAD", true),
    (307, Method::Get, "GET", Method::Get, "GET", true),
    (307, Method::Post, "POST", Method::Post, "POST", true),
    (307, Method::Put, "PUT", Method::Put, "PUT", true),
    (308, Method::Post, "POST", Method::Post, "POST", true),
    (308, Method::Patch, "PATCH", Method::Patch, "PATCH", true),
];
/// How many hops of how many cases each seed tries, and how many cases more with a hop between.
const THROUGH_TWO: usize = 6;

fn called(run: &mut Run, method: Method) -> Going<Called> {
    let destination = name("api");
    let descriptor = EffectDescriptor {
        destination: &destination,
        method,
        path_and_query: "start",
        headers: &[],
        body: BODY,
    };
    run.call(&descriptor)
}

fn one_hop(
    run: &mut Run,
    (status, method, sent, _, next, keeps): (u16, Method, &str, Method, &str, bool),
) -> Going<()> {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(status, "/v1/end"));
    run.outside.answer(API_ADDRESS, "/v1/end", Answer::plain(200, "end"));
    let call = called(run, method)?;
    let said = format!("a {sent} redirected by a {status}");
    holds(call.status() == Some(200), || format!("{said} was {}", call.said()))?;
    holds(call.heard.len() == 2, || {
        format!("{said} was heard {} times, and not twice", call.heard.len())
    })?;
    let (first, second) = (&call.heard[0], &call.heard[1]);
    holds(first.method == sent && first.body == BODY, || {
        format!("{said} first went as {} with {} bytes", first.method, first.body.len())
    })?;
    holds(second.method == next, || {
        format!("{said} had to go on as {next}, and went on as {}", second.method)
    })?;
    let wanted: &[u8] = if keeps { BODY } else { &[] };
    holds(second.body == wanted, || {
        format!(
            "{said} went on with {} bytes, and had to with {}",
            second.body.len(),
            wanted.len()
        )
    })
}

/// What one hop changed stays changed on the next: a POST turned GET by a 302 is a GET to a 307 after it.
fn two_hops(run: &mut Run) -> Going<()> {
    run.outside
        .answer(API_ADDRESS, "/v1/start", Answer::redirect(302, "/v1/middle"));
    run.outside
        .answer(API_ADDRESS, "/v1/middle", Answer::redirect(307, "/v1/end"));
    run.outside.answer(API_ADDRESS, "/v1/end", Answer::plain(200, "end"));
    let call = called(run, Method::Post)?;
    holds(call.status() == Some(200) && call.heard.len() == 3, || {
        format!(
            "a POST through a 302 and a 307 was {} after {} hops",
            call.said(),
            call.heard.len()
        )
    })?;
    let last = &call.heard[2];
    holds(last.method == "GET" && last.body.is_empty(), || {
        format!(
            "a POST turned GET by a 302 reached the 307's far side as {} with {} bytes",
            last.method,
            last.body.len()
        )
    })
}

fn script(run: &mut Run) -> Going<()> {
    let seeded = some_of(&mut run.rng, &CASES, CASES.len());
    for case in seeded {
        one_hop(run, case)?;
    }
    for _ in 0..THROUGH_TWO {
        two_hops(run)?;
    }
    // Every run must get a refusal into a log, and this is one no hop above can give.
    let refused = run.get("nothing_declares_this", "x")?;
    holds(refused.refused().is_some(), || {
        format!("a name no bundle declares was {}", refused.said())
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
