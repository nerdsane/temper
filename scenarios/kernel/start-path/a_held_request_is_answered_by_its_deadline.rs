//! covers = ["S-CLUSTER-03"]
//! route = "dst"
//!
//! Requests that arrive before their node is ready wait for its answer (S-CLUSTER-03), and none waits for good: a
//! listener whose node is not ready answers a whole request it has held once the time it gives a whole request
//! (`REQUEST_READ_WITHIN`) has passed, with what a call that never ran hears, a 503 `unavailable` that a caller may ask
//! again under its key (DST-FINDINGS 169). Nothing is handed on to be answered while the node is not ready, and nothing
//! is said to a caller before its deadline. Once the node is ready, a request held then is handed on and answered, and
//! so is one that comes after.
//!
//! This runs the listener a node runs, `temper_io::listen::take_connections`, on the simulator's connections and clock.
//! What a caller sends is read by the API's own framing, in pieces of the sizes the seed picks, and the callers come at
//! times the seed picks.
use std::sync::Arc;

use crate::Ending;
use temper_api::http::{Framing, busy, frame, framed, not_ready};
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::hash::sha256;
use temper_ir::limits::REQUEST_READ_WITHIN;
use temper_sim::Schedule;
use temper_sim::doorway::{Doorway, Reading};

/// How far the listener's clock moves at each of its turns.
const TURN_MS: u64 = 1_000;
const CALLERS: usize = 4;
/// The latest turn a caller comes at.
const LATEST_TURN: usize = 20;
/// How many turns the last request is held, well inside its deadline, before its node is ready.
const HELD_TURNS: usize = 5;

/// The listener's reading of a request, by the API's framing, as a node's program reads one.
fn reading(held: &[u8]) -> Reading<ApiRequest> {
    match frame(held) {
        Framing::More => Reading::More,
        Framing::Whole(request) => Reading::Whole(request),
        Framing::Refused(answer) => Reading::Answer(framed(&answer)),
    }
}

/// A read of one app's status, which is all a caller here asks.
fn read_of(at: usize) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: format!("/status/a{at}"),
        headers: Vec::new(),
        body: Vec::new(),
    }
}

/// What a request is on the wire, as a caller writes it.
fn on_the_wire(request: &ApiRequest) -> Vec<u8> {
    let mut bytes = format!(
        "{} {} HTTP/1.1\r\ncontent-length: 0\r\n\r\n",
        request.method, request.path
    )
    .into_bytes();
    bytes.extend_from_slice(&request.body);
    bytes
}

fn shown(heard: &[u8]) -> String {
    String::from_utf8_lossy(heard).into_owned()
}

fn script(seed: u64, said: &mut Vec<u8>) -> Result<(), String> {
    let (mut door, ready) = Doorway::before_ready(seed, busy(), not_ready(), Arc::new(reading));
    let within = REQUEST_READ_WITHIN.value().0;
    let mut when = Schedule::stream(seed, "callers come");
    let comes: Vec<u64> = (0..CALLERS)
        .map(|_| {
            u64::try_from(when.choose(LATEST_TURN))
                .unwrap_or(0)
                .saturating_mul(TURN_MS)
        })
        .collect();
    let last_ms = comes
        .iter()
        .max()
        .copied()
        .unwrap_or(0)
        .saturating_add(within)
        .saturating_add(2 * TURN_MS);

    // The node is not ready. Each caller waits, hears nothing before its deadline, and by then hears it never ran.
    let mut callers: Vec<(u64, u64)> = Vec::new();
    let mut now = 0;
    while now <= last_ms {
        for (at, came) in comes.iter().enumerate() {
            if *came == now {
                let caller = door.connect();
                door.send(caller, &on_the_wire(&read_of(at)));
                callers.push((caller, now));
            }
        }
        door.turn(now);
        if !door.asked().is_empty() {
            return Err(format!(
                "at {now} ms a request was handed on to be answered, and its node was not ready"
            ));
        }
        for (caller, came) in &callers {
            let (heard, _) = door.heard(*caller);
            let deadline = came.saturating_add(within);
            if now < deadline && !heard.is_empty() {
                return Err(format!(
                    "a caller that came at {came} ms heard {:?} at {now} ms, before its node was ready or its \
                     deadline at {deadline} ms",
                    shown(&heard)
                ));
            }
            if now >= deadline.saturating_add(TURN_MS) && heard.is_empty() {
                return Err(format!(
                    "a caller that came at {came} ms to a node not ready had heard nothing at {now} ms, past its \
                     deadline at {deadline} ms"
                ));
            }
        }
        now = now.saturating_add(TURN_MS);
    }
    for (caller, came) in &callers {
        let (heard, closed) = door.heard(*caller);
        if heard != not_ready() || !closed {
            return Err(format!(
                "a caller that came at {came} ms and was held past its deadline should hear what a call that never \
                 ran hears, a 503 unavailable, and be closed, and heard {:?}, its connection {}",
                shown(&heard),
                if closed { "closed" } else { "open" }
            ));
        }
        said.extend_from_slice(&heard);
    }

    // The node is ready: a request held while it gets ready is handed on and answered, and so is one that comes after.
    let held = door.connect();
    door.send(held, &on_the_wire(&read_of(CALLERS)));
    for _ in 0..HELD_TURNS {
        door.turn(now);
        if !door.asked().is_empty() || !door.heard(held).0.is_empty() {
            return Err(format!(
                "at {now} ms a request was handed on or answered before its node was ready, within its deadline"
            ));
        }
        now = now.saturating_add(TURN_MS);
    }
    ready.open();
    let after = door.connect();
    door.send(after, &on_the_wire(&read_of(CALLERS.saturating_add(1))));
    door.turn(now);
    let asked = door.asked();
    if asked.len() != 2 {
        return Err(format!(
            "once its node was ready the listener should hand on the request it held and the one after, and handed on {}",
            asked.len()
        ));
    }
    for (ticket, request) in asked {
        let answer = ApiAnswer {
            status: 200,
            headers: Vec::new(),
            body: request.path.into_bytes(),
        };
        door.answer(ticket, framed(&answer));
    }
    door.turn(now);
    for (caller, what) in [
        (held, "the request held as its node got ready"),
        (after, "a request once it was"),
    ] {
        let (heard, _) = door.heard(caller);
        if !heard.starts_with(b"HTTP/1.1 200") {
            return Err(format!(
                "{what} should have been answered, and heard {:?}",
                shown(&heard)
            ));
        }
        said.extend_from_slice(&heard);
    }
    if let Some(stopped) = door.stopped {
        return Err(format!("the listener stopped taking connections: {stopped:?}"));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut said = seed.to_be_bytes().to_vec();
    let went = script(seed, &mut said);
    let trace = sha256(&said).hex();
    match went {
        Ok(()) => Ending::passed(trace),
        Err(message) => Ending::failed(trace, message),
    }
}
