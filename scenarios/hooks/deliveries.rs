//! Deliveries to the waits app's routes (S-DOOR-05), made through the fronts under the seed's faults as a provider makes
//! them, each delivery's tries the same bytes, or signed afresh at each try where its route reads a signed time; each
//! answer under the faults is judged on what it may never be, and once the faults end (`Sim::quiet`, the liveness tail)
//! each is delivered again and must be answered as its route says. The setup installs the apps before the faults
//! (`Run::start_set_up_before_the_faults`, decision 207); the waits app's keys are written under them.
//!
//! - `a_delivery_moves_once_per_event`: under the faults, each of several events signed over its body opens its own
//!   wait, each delivered twice, and is never answered but recorded, replayed or not now: never a refusal, which a
//!   redelivery of a move already made would be if a repeat were not its first receipt; once the faults end each is
//!   delivered again and answered recorded or replayed, and each wait is there. Then, on a wait opened then: a shared
//!   token's route pokes it once per event, so deliveries of three events, one of them twice, poke it three times, even
//!   where a person's own move of the wait was asked under a key the hook verifier reserves, which is no caller's to
//!   name; a delivery signed over its time and body settles it, and one signed a second later over the same
//!   body is that event again, answered `replayed`: a route that names no event id dedupes by its body's digest,
//!   deliberately (S-DOOR-05's default), so it can't tell two deliveries of one body apart.
//! - `an_unverified_delivery_moves_nothing`: a wrong token, no token, a signature under another key, one over another
//!   body, one whose signed time is past the freshness window and a token for a route whose key was never written are
//!   each answered 401 or not now under the faults, and 401 once they end, every 401 the same answer byte for byte, so a
//!   caller learns nothing of which part failed, and nothing moves.
//! - `a_delivery_no_move_takes_is_ignored`: a signed delivery whose event no move of its route takes is answered 200
//!   `ignored` or not now under the faults, and `ignored` once they end, and no wait is opened.
//!
//! A provider signs with what it shares with the platform, and is no part of a node: the scenario signs as one, with an
//! HMAC of its own over the run's outside world's bytes (ring's, as rustls's provider in the simulated world is).
//!
//! check = "a_delivery_moves_once_per_event"
//! covers = ["S-DOOR-05"]
//! route = "dst"
//!
//! check = "an_unverified_delivery_moves_nothing"
//! covers = ["S-DOOR-05"]
//! route = "dst"
//!
//! check = "a_delivery_no_move_takes_is_ignored"
//! covers = ["S-DOOR-05"]
//! route = "dst"

use ring::hmac;
use temper_api::kernel_routes::VAULT_EXPECTED_HEADER;
use temper_api::{ApiAnswer, ApiRequest};
use temper_ir::hash::{hex_of, sha256};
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
/// How many times a write of a key is asked, under its key and a lease apart, before the scenario takes it as not
/// written under the faults, or, once they have ended, says it could not be written.
const TRIES: usize = 8;
/// How many events open waits of their own under the faults, each delivered twice there.
const EVENTS: usize = 4;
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

/// A scenario's judge: the run, the waits app, the handles of its keys that were answered written under the faults,
/// and the seed.
type Judge = fn(&mut Run, &Waits, &[&'static str], u64) -> Result<(), Failure>;

fn judged(seed: u64, judge: Judge) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = keyed(&mut run).and_then(|(waits, written)| judge(&mut run, &waits, &written, seed));
    run.ended(judged.err())
}

/// The waits app, and the handles of its keys that were answered written under the seed's faults. Under the storm's
/// faults a node may restart every few seconds, so a key may still be unwritten, or written with no answer, when the
/// deliveries begin: until its own key was answered written, a delivery that key verifies may be told it does not
/// verify, and a delivery whose key was answered written never may.
fn keyed(run: &mut Run) -> Result<(Waits, Vec<&'static str>), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front".to_owned(),
        ));
    };
    let mut written = Vec::new();
    for handle in HANDLES {
        if key_written(run, &waits, handle)? {
            written.push(handle);
        }
    }
    Ok((waits, written))
}

/// The faults ended, and the work they left in flight drained, and each key not answered written under them (not in
/// `written`) asked again under its key: the liveness tail.
fn healed(run: &mut Run, waits: &Waits, written: &[&str]) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    for handle in HANDLES.into_iter().filter(|handle| !written.contains(handle)) {
        if !key_written(run, waits, handle)? {
            return Err(failure_of(
                run,
                format!("the waits app's {handle} was never written once the faults ended"),
            ));
        }
    }
    Ok(())
}

/// The value the platform writes under a handle, which the scenario signs with as a provider does with its secret.
fn value_of(handle: &str) -> String {
    format!("the value of {handle}")
}

/// The lower-case hex of an HMAC of this message under this handle's value, as a provider signs a delivery.
fn signature(algorithm: hmac::Algorithm, handle: &str, message: &[u8]) -> String {
    let key = hmac::Key::new(algorithm, value_of(handle).as_bytes());
    hex_of(hmac::sign(&key, message).as_ref())
}

/// The platform's first write of this key of the waits app, at version 0, asked again under its key, a lease apart,
/// until it is answered done: a try whose answer a fault kept is that write again. Whether it was answered done.
fn key_written(run: &mut Run, waits: &Waits, handle: &str) -> Result<bool, Failure> {
    for at in 0..TRIES {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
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
            return Ok(true);
        }
    }
    Ok(false)
}

/// One delivery as a provider makes it: its route, how each try's headers are made from the run's clock at that try,
/// and its body.
struct Delivery {
    route: &'static str,
    headers: Box<dyn Fn(u64) -> Vec<(String, String)>>,
    body: String,
}

impl Delivery {
    /// A delivery whose every try carries these headers, as one whose route reads no signed time is redelivered.
    fn same(route: &'static str, headers: Vec<(String, String)>, body: String) -> Self {
        Self {
            route,
            headers: Box::new(move |_| headers.clone()),
            body,
        }
    }
}

/// A delivery to one of the waits app's routes, its tries driven until it is over: its last try's answer, or none.
fn delivered(run: &mut Run, waits: &Waits, delivery: Delivery) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!(
        "/tenants/{}/apps/{}/hooks/{}",
        waits.made.tenant, waits.app, delivery.route
    );
    let Delivery { headers, body, .. } = delivery;
    let request = move |now_ms: u64| ApiRequest {
        method: "POST".to_owned(),
        path: path.clone(),
        headers: headers(now_ms),
        body: body.as_bytes().to_vec(),
    };
    run.at_a_front(To::Any, None, Box::new(request))
}

/// A delivery to `opened`, GitHub's: its event, its delivery's id and its body's signature under `key`.
fn opened(event: &str, delivery: &str, body: &str, key: &str) -> Delivery {
    let signed = signature(hmac::HMAC_SHA256, key, body.as_bytes());
    let headers = vec![
        ("x-github-event".to_owned(), event.to_owned()),
        ("x-github-delivery".to_owned(), delivery.to_owned()),
        ("x-hub-signature-256".to_owned(), format!("sha256={signed}")),
    ];
    Delivery::same("opened", headers, body.to_owned())
}

/// A delivery to `stamped`, signed at each try over the run's wall clock then, moved by `shift_s`, a `.` and its body.
fn stamped(run: &Run, body: &str, shift_s: i64) -> Delivery {
    // The wall clock at the run's start, so a try made at a moment of the run's clock signs that moment's wall time.
    let wall_at_start_s = wall_s(run).saturating_sub(run.sim.world().elapsed_ms() / 1000);
    let signed_over = body.to_owned();
    Delivery {
        route: "stamped",
        headers: Box::new(move |now_ms: u64| {
            let at_s = wall_at_start_s
                .saturating_add(now_ms / 1000)
                .saturating_add_signed(shift_s);
            let message = format!("{at_s}.{signed_over}");
            vec![
                ("x-signed-at".to_owned(), at_s.to_string()),
                (
                    "x-stamp-signature".to_owned(),
                    signature(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, "stamping_key", message.as_bytes()),
                ),
            ]
        }),
        body: body.to_owned(),
    }
}

/// A delivery to `poked`, carrying the token its key holds.
fn poked(id: &str, event: &str) -> Delivery {
    let body = format!("{{\"id\":\"{id}\",\"event\":\"{event}\"}}");
    let token = vec![("x-hook-token".to_owned(), value_of("token_key"))];
    Delivery::same("poked", token, body)
}

fn wall_s(run: &Run) -> u64 {
    run.sim.world().wall_ms() / 1000
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "no answer".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// What a 200 says a delivery came to: a move's `mark` (recorded or replayed), or the authorizer's `outcome` (ignored).
fn outcome(answer: &ApiAnswer) -> Option<String> {
    front::done(answer)
        .then(|| front::said(answer, "mark").or_else(|| front::said(answer, "outcome")))
        .flatten()
}

/// That a delivery was answered 200 with one of these outcomes.
fn answered(run: &Run, what: &str, answer: Option<&ApiAnswer>, outcomes: &[&str]) -> Result<(), Failure> {
    let fits = answer
        .and_then(outcome)
        .is_some_and(|said| outcomes.contains(&said.as_str()));
    if fits {
        Ok(())
    } else {
        Err(failure_of(
            run,
            format!("{what} was answered {}, not 200 with one of {outcomes:?}", said(answer)),
        ))
    }
}

/// That a delivery under the faults was answered 200 with one of these outcomes, or not at all now: told 503, or
/// told nothing, as a fault leaves a delivery its provider sends again; or, while the key that verifies it, `handle`,
/// was not answered written (is not in `written`), told it does not verify.
fn answered_or_not_now(
    run: &Run,
    what: &str,
    answer: Option<&ApiAnswer>,
    (outcomes, handle, written): (&[&str], &str, &[&str]),
) -> Result<(), Failure> {
    match answer {
        None => Ok(()),
        Some(told) if front::unavailable(told) => Ok(()),
        Some(told) if !written.contains(&handle) && told.status == 401 => Ok(()),
        Some(_) => answered(run, &format!("{what}, under the faults,"), answer, outcomes),
    }
}

/// A field of a wait's record as its read shows it, a text without its quotes.
fn field(fields: &str, name: &str) -> Option<String> {
    value_after(fields, name).map(|value| value.trim_matches('"').to_owned())
}

/// The key a hook's move for this event of this route is kept under, which no caller's request may name.
fn reserved_key(route: &str, event: &str) -> String {
    format!("hook/{route}/{}", sha256(event.as_bytes()).hex())
}

fn moves_once_per_event(run: &mut Run, waits: &Waits, written: &[&'static str], seed: u64) -> Result<(), Failure> {
    let event = |k: usize| {
        let id = format!("hk-{seed}-{k}");
        let body = format!("{{\"wait\":{{\"id\":\"{id}\"}}}}");
        (id, format!("d-{seed}-{k}"), body)
    };
    for k in 0..EVENTS {
        let (_, delivery, body) = event(k);
        for _ in 0..2 {
            let told = delivered(run, waits, opened("opened", &delivery, &body, "signing_key"))?;
            answered_or_not_now(
                run,
                &format!("a delivery of {delivery} to opened"),
                told.as_ref(),
                (&["recorded", "replayed"], "signing_key", written),
            )?;
        }
    }
    healed(run, waits, written)?;
    for k in 0..EVENTS {
        let (id, delivery, body) = event(k);
        let told = delivered(run, waits, opened("opened", &delivery, &body, "signing_key"))?;
        answered(
            run,
            &format!("{delivery} to opened, delivered again once the faults ended,"),
            told.as_ref(),
            &["recorded", "replayed"],
        )?;
        if !matches!(read_of(run, waits, &id)?, Read::Record(_)) {
            return Err(failure_of(
                run,
                format!("{id} has no record after {delivery} was delivered"),
            ));
        }
    }
    let id = format!("hk-{seed}");
    let opening = format!("{{\"wait\":{{\"id\":\"{id}\"}}}}");
    let delivery = format!("d-{seed}");
    let first = delivered(run, waits, opened("opened", &delivery, &opening, "signing_key"))?;
    answered(run, "the first delivery to opened", first.as_ref(), &["recorded"])?;
    let again = delivered(run, waits, opened("opened", &delivery, &opening, "signing_key"))?;
    answered(run, "the same delivery to opened again", again.as_ref(), &["replayed"])?;
    // A person's own move of the wait, under a key the hook verifier reserves: whatever it is told, each event's move stays
    // the hook's.
    moved(run, waits, (&id, "poke"), &reserved_key("poked", "p3"))?;
    // Asked once the faults have ended, each event's first delivery is its move, and only a redelivery replays one.
    for (event, mark) in [
        ("p1", "recorded"),
        ("p1", "replayed"),
        ("p2", "recorded"),
        ("p3", "recorded"),
    ] {
        let told = delivered(run, waits, poked(&id, event))?;
        answered(run, &format!("a delivery of {event} to poked"), told.as_ref(), &[mark])?;
    }
    let settling = format!("{{\"id\":\"{id}\"}}");
    let settled = delivered(run, waits, stamped(run, &settling, 0))?;
    answered(run, "a delivery to stamped", settled.as_ref(), &["recorded"])?;
    let later = delivered(run, waits, stamped(run, &settling, 1))?;
    answered(
        run,
        "a delivery to stamped of the same body signed a second later, which its body's digest makes the same event",
        later.as_ref(),
        &["replayed"],
    )?;
    match read_of(run, waits, &id)? {
        Read::Record(seen) => {
            let (status, pokes) = (field(&seen.fields, "status"), field(&seen.fields, "pokes"));
            if status.as_deref() != Some("Settled") || pokes.as_deref() != Some("3") {
                return Err(failure_of(
                    run,
                    format!(
                        "{id} reads {}: three events poked it, so pokes is 3, and stamped settled it",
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

/// The deliveries the authorizer must refuse, made afresh for each round: what each is, and the delivery.
fn refusals(run: &Run, id: &str, other: &str, seed: u64) -> Vec<(&'static str, Delivery)> {
    let poking = format!("{{\"id\":\"{id}\",\"event\":\"p1\"}}");
    let opening = format!("{{\"wait\":{{\"id\":\"{other}\"}}}}");
    let settling = format!("{{\"id\":\"{id}\"}}");
    let wrong = vec![("x-hook-token".to_owned(), "not the value of token_key".to_owned())];
    let unwritten = vec![("x-unwritten-token".to_owned(), value_of("unwritten_key"))];
    let mut over_another = opened("opened", &format!("dn-{seed}"), "{}", "signing_key");
    over_another.body.clone_from(&opening);
    // The run's clock starts at the epoch, so a time that long ago may not exist yet: then the delivery is signed that
    // far ahead instead, which the window refuses the same way.
    let stale_s = i64::try_from(STALE_S).unwrap_or(i64::MAX);
    let shift = if wall_s(run) >= STALE_S { -stale_s } else { stale_s };
    vec![
        (
            "a delivery to poked with the wrong token",
            Delivery::same("poked", wrong, poking.clone()),
        ),
        (
            "a delivery to poked with no token",
            Delivery::same("poked", Vec::new(), poking.clone()),
        ),
        (
            "a delivery to opened signed under another key",
            opened("opened", &format!("dn-{seed}"), &opening, "token_key"),
        ),
        ("a delivery to opened signed over another body", over_another),
        (
            "a delivery to stamped signed outside the freshness window",
            stamped(run, &settling, shift),
        ),
        (
            "a delivery to unkeyed, whose key was never written",
            Delivery::same("unkeyed", unwritten, poking),
        ),
    ]
}

fn moves_nothing(run: &mut Run, waits: &Waits, written: &[&'static str], seed: u64) -> Result<(), Failure> {
    let id = format!("hn-{seed}");
    let other = format!("hn-{seed}-never");
    let mut first: Option<(String, ApiAnswer)> = None;
    for healed_now in [false, true] {
        if healed_now {
            healed(run, waits, written)?;
        }
        moved(run, waits, (&id, "open"), &format!("{id}-open"))?;
        for (what, delivery) in refusals(run, &id, &other, seed) {
            let told = delivered(run, waits, delivery)?;
            let Some(told) = told.filter(|told| !front::unavailable(told)) else {
                if healed_now {
                    return Err(failure_of(
                        run,
                        format!("{what} was told nothing once the faults ended"),
                    ));
                }
                continue;
            };
            if told.status != 401 || !String::from_utf8_lossy(&told.body).contains("not_verified") {
                return Err(failure_of(
                    run,
                    format!("{what} was answered {}, not 401 not_verified", said(Some(&told))),
                ));
            }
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

fn is_ignored(run: &mut Run, waits: &Waits, written: &[&'static str], seed: u64) -> Result<(), Failure> {
    let id = format!("hi-{seed}");
    let opening = format!("{{\"wait\":{{\"id\":\"{id}\"}}}}");
    let delivery = format!("di-{seed}");
    let what = "a delivery to opened of an event no move takes";
    let told = delivered(run, waits, opened("closed", &delivery, &opening, "signing_key"))?;
    answered_or_not_now(run, what, told.as_ref(), (&["ignored"], "signing_key", written))?;
    healed(run, waits, written)?;
    let told = delivered(run, waits, opened("closed", &delivery, &opening, "signing_key"))?;
    answered(run, what, told.as_ref(), &["ignored"])?;
    match read_of(run, waits, &id)? {
        Read::NoRecord => Ok(()),
        Read::Record(seen) => Err(failure_of(
            run,
            format!("{id} was opened by an event no move takes: {}", seen.fields),
        )),
        Read::NotNow => Err(failure_of(run, format!("{id} could not be read"))),
    }
}
