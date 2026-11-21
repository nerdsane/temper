//! An install from an app source names the commit it came from (decision 190): an app source outside the node pins a
//! ref to one immutable id and claims its bundle's hash, and the pinned ref rides on the proposal, beside the claim,
//! into the app's control log, where a read of the proposal finds it. The node takes no identity or power from the
//! ref and fetches nothing: it trusts only the bytes, by the claim it recomputes.
//!
//! It sits beside the lists unit for its helpers (`failure_of`, `value_after`), until it has a unit of its own.
//!
//! A run started as the storm starts one, faults on from its first step, installs the waits through the front; then
//! the tenant's first person makes an app of their own through the front, the operator runs admission on the waits'
//! bundle for it, and the person proposes that bundle as the app's first, as `temper-source` would pin it from a
//! Tensorlake Git repository. It holds the node to:
//! - a pinned ref beside a claim that is not these bytes' hash is refused `claimed_hash_differs`;
//! - a pinned ref that names a branch, not an immutable commit id, is refused `malformed_source`: no mutable ref is
//!   trusted;
//! - a pinned ref with no claimed hash beside it is refused `malformed_source`: a ref binds nothing without the hash;
//! - the pinned ref beside its own claim is deployed, and the deploy's answer names that ref and its proposal;
//! - a read of that proposal, under the faults, names the same ref: it is journaled, not held by a node.
//!
//! check = "an_install_names_the_commit_it_came_from"
//! covers = ["U-SOURCE-01"]
//! route = "dst"

use super::{failure_of, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Made, Run, person_of};
use temper_api::ApiAnswer;
use temper_sim::Failure;

/// The header a proposal names the ref its bundle was pinned from in: kind, locator, the bundle's directory and the
/// immutable id, one space between each.
const SOURCE_HEADER: &str = "x-temper-source";
/// The header a proposal claims its bytes' hash in (decision 190).
const CLAIMED_HEADER: &str = "x-temper-claimed-bundle";
/// Where `temper-source` pins the bundle from: a repository of Tensorlake Git, read by its commit's id.
const LOCATOR: &str = "https://git.tensorlake.ai/project/p/repos/sourced";
/// The commit's id, as git names it.
const COMMIT: &str = "5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f";
/// How many rounds each request may take to be answered with something other than "not now", each round after a
/// stretch of the run with its faults on.
const ROUNDS: usize = 12;
/// How many steps of the run go by between rounds.
const BETWEEN_ROUNDS: usize = 40;

pub fn an_install_names_the_commit_it_came_from(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    let judged = installed_from_its_source(&mut run, seed);
    run.ended(judged.err())
}

/// A request made by the tenant's first person, signed at each try, asked round after round until it is answered with
/// something other than 503 or 202 (admission still running): that answer, or none.
fn answered(
    run: &mut Run,
    made: &Made,
    request: impl Fn(&str) -> temper_api::ApiRequest + Clone + 'static,
) -> Result<Option<ApiAnswer>, Failure> {
    for _ in 0..ROUNDS {
        let (issuer, subject, request) = (made.issuer.clone(), person_of(0, &made.tenant), request.clone());
        let signed = Box::new(move |now_ms: u64| request(&issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms))));
        if let Some(answer) = run.at_a_front(To::Any, None, signed)?
            && answer.status != 503
            && answer.status != 202
        {
            return Ok(Some(answer));
        }
        run.steps(BETWEEN_ROUNDS)?;
    }
    Ok(None)
}

fn text_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// A proposal of these bytes to this app under this key, with these headers beside its own.
fn proposal(
    app: &str,
    key: &str,
    bytes: &str,
    headers: Vec<(String, String)>,
) -> impl Fn(&str) -> temper_api::ApiRequest + Clone + 'static {
    let (path, key, bytes) = (format!("/apps/{app}/bundles"), key.to_owned(), bytes.to_owned());
    move |credential: &str| {
        let mut request = front::post(&path, &key, Some(credential), &bytes);
        request.headers.extend(headers.iter().cloned());
        request
    }
}

fn header(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

fn installed_from_its_source(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failure_of(run, "nothing tested: the setup made no tenant".to_owned()));
    };
    let fixture = apps::waits().map_err(|why| failure_of(run, why))?;
    let key = |what: &str| format!("sourced-{seed}-{what}");
    let make_key = key("app");
    let body = r#"{"readable_name":"sourced"}"#;
    let made_app = answered(run, &made, move |credential: &str| {
        front::post("/apps", &make_key, Some(credential), body)
    })?;
    let Some(app) = made_app
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::said(answer, "app"))
    else {
        let said = made_app.map_or_else(|| "nothing".to_owned(), |answer| text_of(&answer));
        return Err(failure_of(
            run,
            format!("nothing tested: making the app was answered {said}"),
        ));
    };
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let (Some(tenant), Some(app_number)) = (hex(&made.tenant), hex(&app)) else {
        return Err(failure_of(
            run,
            format!("the made app {app} or its tenant {} is no hex id", made.tenant),
        ));
    };
    let place = Place {
        tenant,
        app: app_number,
    };
    // The operator runs admission on the bundle for this app before its person proposes it.
    apps::admit(&run.front.store, &place.actor(""), &fixture);
    let pinned = format!("git {LOCATOR} app {COMMIT}");
    let claimed = header(CLAIMED_HEADER, &fixture.hash);

    // A ref beside a claim that is not these bytes' hash.
    let other_hash = "0".repeat(fixture.hash.len());
    let tampered = proposal(
        &app,
        &key("tampered"),
        &fixture.written,
        vec![header(SOURCE_HEADER, &pinned), header(CLAIMED_HEADER, &other_hash)],
    );
    refused_as(
        run,
        &made,
        tampered,
        "claimed_hash_differs",
        "a pinned ref beside a claim of other bytes",
    )?;
    // A ref that names a branch, which can move.
    let branch = format!("git {LOCATOR} app main");
    let moving = proposal(
        &app,
        &key("branch"),
        &fixture.written,
        vec![header(SOURCE_HEADER, &branch), claimed.clone()],
    );
    refused_as(
        run,
        &made,
        moving,
        "malformed_source",
        "a pinned ref naming a branch, not a commit's id",
    )?;
    // A ref with no claim beside it.
    let unclaimed = proposal(
        &app,
        &key("unclaimed"),
        &fixture.written,
        vec![header(SOURCE_HEADER, &pinned)],
    );
    refused_as(
        run,
        &made,
        unclaimed,
        "malformed_source",
        "a pinned ref with no claimed hash beside it",
    )?;

    // The ref beside its own claim: deployed, and named.
    let sourced = proposal(
        &app,
        &key("deploy"),
        &fixture.written,
        vec![header(SOURCE_HEADER, &pinned), claimed],
    );
    let answer = answered(run, &made, sourced)?;
    let Some(deployed) = answer.clone().filter(front::done) else {
        let said = answer.map_or_else(|| "nothing".to_owned(), |answer| text_of(&answer));
        return Err(failure_of(
            run,
            format!("nothing tested: the pinned ref beside its own claim was not deployed in {ROUNDS} rounds: {said}"),
        ));
    };
    run.judge.served.push((place.control(), fixture.hash.clone()));
    let names_the_ref = |answer: &ApiAnswer| front::said(answer, "source").as_deref() == Some(pinned.as_str());
    if !names_the_ref(&deployed) {
        return Err(failure_of(
            run,
            format!(
                "the deploy of a pinned ref does not name it ({pinned}): {}",
                text_of(&deployed)
            ),
        ));
    }
    let Some(position) = front::number(&deployed, "proposal") else {
        return Err(failure_of(
            run,
            format!("the deploy of a pinned ref names no proposal: {}", text_of(&deployed)),
        ));
    };
    let path = format!("/apps/{app}/bundles/{position}");
    let read = answered(run, &made, move |credential: &str| front::get(&path, Some(credential)))?;
    match read {
        Some(read) if front::done(&read) && names_the_ref(&read) => Ok(()),
        Some(read) => Err(failure_of(
            run,
            format!(
                "a read of proposal {position} does not name its pinned ref ({pinned}): {} {}",
                read.status,
                value_after(&text_of(&read), "source").unwrap_or_else(|| text_of(&read))
            ),
        )),
        None => Err(failure_of(
            run,
            format!("nothing tested: a read of proposal {position} was not answered in {ROUNDS} rounds"),
        )),
    }
}

/// That this proposal is refused with this code, and changes nothing the scenario later reads.
fn refused_as(
    run: &mut Run,
    made: &Made,
    request: impl Fn(&str) -> temper_api::ApiRequest + Clone + 'static,
    code: &str,
    what: &str,
) -> Result<(), Failure> {
    match answered(run, made, request)? {
        Some(answer) if !front::done(&answer) && front::said(&answer, "code").as_deref() == Some(code) => Ok(()),
        Some(answer) => Err(failure_of(
            run,
            format!(
                "{what} was answered {}, not refused {code}: {}",
                answer.status,
                text_of(&answer)
            ),
        )),
        None => Err(failure_of(
            run,
            format!("nothing tested: {what} was not answered in {ROUNDS} rounds"),
        )),
    }
}
