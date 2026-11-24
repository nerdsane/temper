//! Deliveries to the waits app's routes (S-DOOR-05), made once the run's faults have ended and its work has drained, so
//! each answer is the route's own and not a fault's: the seed still draws the cluster, its clocks and its setup.
//!
//! - `a_delivery_moves_once_per_event`: a delivery signed over its body opens a wait, and the same delivery again
//!   replays that move (its key is the route's and the event's); a shared-token route pokes it once per event, so two
//!   deliveries of one event and one of another poke it twice; a delivery signed over its time and body settles it,
//!   and one signed a second later over the same body is that event again, answered `replayed`: a route that names no
//!   event id dedupes by its body's digest, deliberately (S-DOOR-05's default), so it can't tell two deliveries of one
//!   body apart.
//! - `an_unverified_delivery_moves_nothing`: a wrong token, no token, a signature under another key, one over another
//!   body, one whose signed time is past the freshness window and a token for a route whose key was never written are
//!   each answered 401, every one of them the same answer byte for byte, so a caller learns nothing of which part
//!   failed, and nothing moves.
//! - `a_delivery_no_move_takes_is_ignored`: a signed delivery whose event no move of its route takes is answered 200
//!   `ignored`, and no wait is opened.
//!
//! check = "hooks"
//! covers = ["S-DOOR-05"]
//! route = "dst"

use temper_api::kernel_routes::VAULT_EXPECTED_HEADER;
use temper_api::{ApiAnswer, ApiRequest};
use temper_egress::secret::inbound;
use temper_ir::hash::hex_of;
use temper_ir::kinds::door::Digest;
use temper_ir::limits::HOOK_FRESHNESS;
use temper_sim::Failure;

use crate::Ending;
use crate::client::To;
use crate::lists::{Read, Waits, failure_of, moved, read_of, value_after, waits_of};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::Run;

/// The key handles of the waits app's three routes that are written to, each written by the platform before any
/// delivery. The fourth route's, `unwritten_key`, is never written.
const HANDLES: [&str; 3] = ["signing_key", "stamping_key", "token_key"];
/// How many times a write of a key is asked again before the scenario says it could not be written.
const TRIES: usize = 8;
/// How far past the freshness window a stale delivery's signed time is, in seconds.
const STALE_BY_S: u64 = 600;
/// How far a stale delivery's signed time is from the run's clock, in seconds: the window and then some.
const STALE_S: u64 = HOOK_FRESHNESS.value().0.div_ceil(1000).saturating_add(STALE_BY_S);

pub fn a_delivery_moves_once_per_event(seed: u64) -> Ending {
    judged(seed, moves_once_per_event)
}

pub fn an_unverified_delivery_moves_nothing(seed: u64) -> Ending {
    judged(seed, moves_nothing)
}

pub fn a_delivery_no_move_takes_is_ignored(seed: u64) -> Ending {
    judged(seed, is_ignored)
}

fn judged(seed: u64, judge: fn(&mut Run, &Waits, u64) -> Result<(), Failure>) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = settled(&mut run).and_then(|waits| judge(&mut run, &waits, seed));
    run.ended(judged.err())
}

/// The run's faults ended and its work drained, and the waits app's keys written.
fn settled(run: &mut Run) -> Result<Waits, Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for handle in HANDLES {
        key_written(run, &waits, handle)?;
    }
    Ok(waits)
}

/// One delivery the door must refuse: what it is, its route, its headers and its body.
type Refusal<'a> = (&'a str, &'a str, Vec<(String, String)>, &'a str);

/// The value the platform writes under a handle, which the scenario signs with as a provider does with its secret.
fn value_of(handle: &str) -> String {
    format!("the value of {handle}")
}

/// The platform's first write of this key of the waits app, at version 0, asked again until it is answered done.
fn key_written(run: &mut Run, waits: &Waits, handle: &str) -> Result<(), Failure> {
    let mut told = String::new();
    for _ in 0..TRIES {
        let platform = run.platform.clone();
        let path = format!("/tenants/{}/apps/{}/vault/{handle}", waits.made.tenant, waits.app);
        let key = handle.to_owned();
        let request_of = move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            let mut request = front::post(&path, &key, Some(&credential), &value_of(&key));
            request.headers.push((VAULT_EXPECTED_HEADER.to_owned(), "0".to_owned()));
            request
        };
        let answer = run.at_a_front(To::Any, None, Box::new(request_of))?;
        if answer.as_ref().is_some_and(front::done) {
            return Ok(());
        }
        told = said(answer.as_ref());
    }
    Err(failure_of(
        run,
        format!("the waits app's {handle} was never written: {told}"),
    ))
}

/// A delivery to one of the waits app's routes, the same bytes at every try, as a provider redelivers one.
fn delivered(
    run: &mut Run,
    waits: &Waits,
    route: &str,
    headers: Vec<(String, String)>,
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let request = ApiRequest {
        method: "POST".to_owned(),
        path: format!("/tenants/{}/apps/{}/hooks/{route}", waits.made.tenant, waits.app),
        headers,
        body: body.as_bytes().to_vec(),
    };
    run.at_a_front(To::Any, None, Box::new(move |_| request.clone()))
}

/// The headers of a delivery to `opened`, GitHub's: its event, its delivery's id and its body's signature under `key`.
fn opened_headers(event: &str, delivery: &str, body: &str, key: &str) -> Vec<(String, String)> {
    let signature = hex_of(&inbound::signed(
        Digest::Sha256,
        value_of(key).as_bytes(),
        body.as_bytes(),
    ));
    vec![
        ("x-github-event".to_owned(), event.to_owned()),
        ("x-github-delivery".to_owned(), delivery.to_owned()),
        ("x-hub-signature-256".to_owned(), format!("sha256={signature}")),
    ]
}

/// The headers of a delivery to `stamped`: its signed time, in seconds, and the signature of that time, a `.` and `signed`.
fn stamped_headers(at_s: u64, signed: &str) -> Vec<(String, String)> {
    let message = format!("{at_s}.{signed}");
    let signature = hex_of(&inbound::signed(
        Digest::Sha1,
        value_of("stamping_key").as_bytes(),
        message.as_bytes(),
    ));
    vec![
        ("x-signed-at".to_owned(), at_s.to_string()),
        ("x-stamp-signature".to_owned(), signature),
    ]
}

fn now_s(run: &Run) -> u64 {
    run.sim.world().wall_ms() / 1000
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "no answer".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// That a delivery was answered with this status and, if one is named, this word in its body.
fn answered(
    run: &Run,
    what: &str,
    answer: Option<&ApiAnswer>,
    (status, word): (u16, Option<&str>),
) -> Result<(), Failure> {
    let fits = answer.is_some_and(|answer| {
        answer.status == status && word.is_none_or(|word| String::from_utf8_lossy(&answer.body).contains(word))
    });
    if fits {
        Ok(())
    } else {
        Err(failure_of(
            run,
            format!("{what} was answered {}, not {status} {word:?}", said(answer)),
        ))
    }
}

/// A field of a wait's record as its read shows it, a text without its quotes.
fn field(fields: &str, name: &str) -> Option<String> {
    value_after(fields, name).map(|value| value.trim_matches('"').to_owned())
}

fn moves_once_per_event(run: &mut Run, waits: &Waits, seed: u64) -> Result<(), Failure> {
    let id = format!("hk-{seed}");
    let opening = format!("{{\"wait\":{{\"id\":\"{id}\"}}}}");
    let delivery = format!("d-{seed}");
    let first = delivered(
        run,
        waits,
        "opened",
        opened_headers("opened", &delivery, &opening, "signing_key"),
        &opening,
    )?;
    answered(
        run,
        "the first delivery to opened",
        first.as_ref(),
        (200, Some("recorded")),
    )?;
    let again = delivered(
        run,
        waits,
        "opened",
        opened_headers("opened", &delivery, &opening, "signing_key"),
        &opening,
    )?;
    answered(
        run,
        "the same delivery to opened again",
        again.as_ref(),
        (200, Some("replayed")),
    )?;
    for event in ["p1", "p1", "p2"] {
        let body = format!("{{\"id\":\"{id}\",\"event\":\"{event}\"}}");
        let token = vec![("x-hook-token".to_owned(), value_of("token_key"))];
        let poked = delivered(run, waits, "poked", token, &body)?;
        answered(
            run,
            &format!("a delivery of {event} to poked"),
            poked.as_ref(),
            (200, None),
        )?;
    }
    let settling = format!("{{\"id\":\"{id}\"}}");
    let at = now_s(run);
    let settled = delivered(run, waits, "stamped", stamped_headers(at, &settling), &settling)?;
    answered(run, "a delivery to stamped", settled.as_ref(), (200, Some("recorded")))?;
    let later = delivered(
        run,
        waits,
        "stamped",
        stamped_headers(at.saturating_add(1), &settling),
        &settling,
    )?;
    answered(
        run,
        "a delivery to stamped of the same body signed a second later, which its body's digest makes the same event",
        later.as_ref(),
        (200, Some("replayed")),
    )?;
    match read_of(run, waits, &id)? {
        Read::Record(seen) => {
            let (status, pokes) = (field(&seen.fields, "status"), field(&seen.fields, "pokes"));
            if status.as_deref() != Some("Settled") || pokes.as_deref() != Some("2") {
                return Err(failure_of(
                    run,
                    format!(
                        "{id} reads {}: two events poked it, so pokes is 2, and stamped settled it",
                        seen.fields
                    ),
                ));
            }
            Ok(())
        }
        Read::NoRecord => Err(failure_of(
            run,
            format!("{id} has no record after opened was delivered"),
        )),
        Read::NotNow => Err(failure_of(run, format!("{id} could not be read after its deliveries"))),
    }
}

fn moves_nothing(run: &mut Run, waits: &Waits, seed: u64) -> Result<(), Failure> {
    let id = format!("hn-{seed}");
    moved(run, waits, (&id, "open"), &format!("{id}-open"))?;
    let other = format!("hn-{seed}-never");
    let poking = format!("{{\"id\":\"{id}\",\"event\":\"p1\"}}");
    let opening = format!("{{\"wait\":{{\"id\":\"{other}\"}}}}");
    let settling = format!("{{\"id\":\"{id}\"}}");
    // The run's clock starts at the epoch, so a time that long ago may not exist yet: then the delivery is signed that
    // far ahead instead, which the window refuses the same way.
    let stale = now_s(run)
        .checked_sub(STALE_S)
        .unwrap_or_else(|| now_s(run).saturating_add(STALE_S));
    let refused: [Refusal<'_>; 6] = [
        (
            "a delivery to poked with the wrong token",
            "poked",
            vec![("x-hook-token".to_owned(), "not the value of token_key".to_owned())],
            &poking,
        ),
        ("a delivery to poked with no token", "poked", Vec::new(), &poking),
        (
            "a delivery to opened signed under another key",
            "opened",
            opened_headers("opened", &format!("dn-{seed}"), &opening, "token_key"),
            &opening,
        ),
        (
            "a delivery to opened signed over another body",
            "opened",
            opened_headers("opened", &format!("dn-{seed}"), "{}", "signing_key"),
            &opening,
        ),
        (
            "a delivery to stamped signed outside the freshness window",
            "stamped",
            stamped_headers(stale, &settling),
            &settling,
        ),
        (
            "a delivery to unkeyed, whose key was never written",
            "unkeyed",
            vec![("x-unwritten-token".to_owned(), value_of("unwritten_key"))],
            &poking,
        ),
    ];
    let mut first: Option<(String, ApiAnswer)> = None;
    for (what, route, headers, body) in refused {
        let told = delivered(run, waits, route, headers, body)?;
        answered(run, what, told.as_ref(), (401, Some("not_verified")))?;
        let Some(told) = told else { continue };
        match &first {
            None => first = Some((what.to_owned(), told)),
            Some((then, one)) if one.body != told.body || one.status != told.status => {
                return Err(failure_of(
                    run,
                    format!(
                        "{what} was answered {}, and {then} {}: a refused delivery tells which part failed",
                        said(Some(&told)),
                        said(Some(one))
                    ),
                ));
            }
            Some(_) => {}
        }
    }

    match read_of(run, waits, &id)? {
        Read::Record(seen) => {
            let (status, pokes) = (field(&seen.fields, "status"), field(&seen.fields, "pokes"));
            // Its timer may lapse it while the deliveries are made; no route lapses a wait, and none settled it.
            let waiting = matches!(status.as_deref(), Some("Waiting" | "Lapsed"));
            if !waiting || pokes.as_deref() != Some("0") {
                return Err(failure_of(
                    run,
                    format!("{id} reads {} after deliveries that were all refused", seen.fields),
                ));
            }
        }
        Read::NoRecord | Read::NotNow => {
            return Err(failure_of(
                run,
                format!("{id}, opened by its person, could not be read"),
            ));
        }
    }
    match read_of(run, waits, &other)? {
        Read::NoRecord => Ok(()),
        Read::Record(seen) => Err(failure_of(
            run,
            format!("{other} was opened by a refused delivery: {}", seen.fields),
        )),
        Read::NotNow => Err(failure_of(run, format!("{other} could not be read"))),
    }
}

fn is_ignored(run: &mut Run, waits: &Waits, seed: u64) -> Result<(), Failure> {
    let id = format!("hi-{seed}");
    let opening = format!("{{\"wait\":{{\"id\":\"{id}\"}}}}");
    let headers = opened_headers("closed", &format!("di-{seed}"), &opening, "signing_key");
    let told = delivered(run, waits, "opened", headers, &opening)?;
    answered(
        run,
        "a delivery to opened of an event no move takes",
        told.as_ref(),
        (200, Some("ignored")),
    )?;
    match read_of(run, waits, &id)? {
        Read::NoRecord => Ok(()),
        Read::Record(seen) => Err(failure_of(
            run,
            format!("{id} was opened by an event no move takes: {}", seen.fields),
        )),
        Read::NotNow => Err(failure_of(run, format!("{id} could not be read"))),
    }
}
