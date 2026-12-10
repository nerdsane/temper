//! A proposal's pinned ref (decision 190): an app source outside the node pins a ref to one immutable id and claims its
//! bundle's hash, and the pinned ref rides on the proposal beside the claim. The node takes no identity or power from
//! the ref and fetches nothing; it trusts only the bytes, by the claim it recomputes. So what the node decides of a ref,
//! before any actor is asked or any caller verified, is whether it is one to journal at all.
//!
//! It sits beside the lists unit for its helper (`failure_of`), until it has a unit of its own.
//!
//! A run that installs the storm's apps through the front with the seed's faults held
//! (`Run::start_set_up_before_the_faults`, decision 207: its subject is not installing), then turns them on and proposes
//! the waits' bundle at the fronts, with a stretch of the run between proposals, and holds every node, whichever
//! answers, to:
//! - a pinned ref beside a claim that is not these bytes' hash is refused `claimed_hash_differs`;
//! - a pinned ref that names a branch, or an id cut short, and not a whole commit id, is refused `malformed_source`: no
//!   mutable or ambiguous ref is trusted;
//! - a pinned ref with no claimed hash beside it is refused `malformed_source`: a ref binds nothing without the hash;
//! - a whole pinned ref beside its own claim is not refused for its ref: it goes on to the authorizer, which, with no
//!   credential, does not let it in.
//!
//! Its setup has gone through before the faults begin, a deploy's ask of whether the barrier answered it among it, so
//! the run's own invariants, which hold every run to that ask, have one to judge on every seed, and every write of the
//! install path the end look judges (a vault key's seal, an app's key in the table) went through to its caller. It
//! asked the install path under the faults until 21 November, and ended with some of it never gone through, so the end
//! look judged a person's vault write applied whose caller had not yet asked again under its key (DST-FINDINGS 244).
//!
//! Last, the run's first tenant's person makes an app of their own, an operator's run of admission leaves the waits'
//! record in its place in the storm's store (as verdict_end.rs does), and the person proposes the waits' bundle, signed,
//! with a whole pinned ref beside its own claim. The ref is journaled with the proposal: the deploy's answer names it,
//! and so does the proposal read back by its position, the same text, whichever node answers each.
//!
//! check = "a_pinned_ref_names_one_commit"
//! covers = ["U-SOURCE-01"]
//! route = "dst"

use super::failure_of;
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_api::{ApiAnswer, ApiRequest};
use temper_sim::Failure;

/// The header a proposal names the ref its bundle was pinned from in: kind, locator, the bundle's directory and the
/// immutable id, one space between each.
const SOURCE_HEADER: &str = "x-temper-source";
/// The header a proposal claims its bytes' hash in (decision 190).
const CLAIMED_HEADER: &str = "x-temper-claimed-bundle";
/// Where `temper-source` pins the bundle from: a repository of Tensorlake Git, read by its commit's id.
const LOCATOR: &str = "https://git.tensorlake.ai/project_p/sourced";
/// The commit's id, as git names it.
const COMMIT: &str = "5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c2b4d6e8f";
/// The app the proposals name: one no tenant made, since a ref is judged before anything is asked of an app.
const APP: &str = "5e1f0c9a3b7d2e4f6a8c0b1d3e5f7a9c";
/// How many steps of the run go by before each proposal, faults on, so nodes crash, restart and lose messages between.
const BETWEEN: usize = 40;
/// How many times a proposal is asked before the run is held not live: each ask is a whole caller's tries, a stretch of
/// the run apart.
const ASKS: usize = 20;

pub fn a_pinned_ref_names_one_commit(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = refs_judged(&mut run, seed).and_then(|()| journaled(&mut run, seed));
    run.ended(judged.err())
}

fn text_of(answer: &ApiAnswer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// A request made by `request` for each try, signed as this person when one is given, asked at the fronts until one ends
/// it: the first answer that is neither a 503 nor a proposal still under way. Its first such answer is judged at once,
/// faults or not; an unavailable answer says nothing of the ref, so it waits for liveness, which is held only after the
/// faults (t-v2-dst-liveness, Sesh and Rita, hub chat, 21 November 2026: safety is judged under the faults, liveness after
/// them, within the quiet phase's bound). A caller's tries can all land while the nodes are down, so it asks again after
/// another stretch of the run, under the same key, `ASKS` times under the faults and `ASKS` times more once the run is
/// quiet; a run whose fronts end none of those is not live, a failure of its own. Seed 5 at 27cc54d1: the journaled
/// deploy was told 503 or nothing on every ask under the faults, and deployed on the first once quiet. Seed 180
/// (DST-FINDINGS 261): a ref cut short was told the front's `temper_api::http::not_ready` (a node's listener held the
/// request to its deadline while its start had not ended, `scenarios/suite/front.rs`), so `Api::begin`, which refuses
/// it at once, never ran.
fn asked(
    run: &mut Run,
    person: Option<&(Issuer, String)>,
    request: impl Fn(Option<&str>) -> ApiRequest + Clone + 'static,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        run.steps(BETWEEN)?;
        let (person, request) = (person.cloned(), request.clone());
        let signed = Box::new(move |now_ms: u64| {
            let credential = person
                .as_ref()
                .map(|(issuer, subject)| issuer.signed(&Claims::of(AUDIENCE, subject, now_ms)));
            request(credential.as_deref())
        });
        if let Some(answer) = run.at_a_front(To::Any, None, signed)?
            && !front::unavailable(&answer)
            && !front::under_way(&answer)
        {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// A proposal of these bytes for this app under this key, with these headers, signed as this person when one is given
/// (the journaled case), and asked to an end.
fn proposed(
    run: &mut Run,
    (app, person): (&str, Option<&(Issuer, String)>),
    (key, bytes): (&str, &str),
    headers: &[(&str, &str)],
) -> Result<Option<ApiAnswer>, Failure> {
    let path = format!("/apps/{app}/bundles");
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let (key, bytes) = (key.to_owned(), bytes.to_owned());
    asked(run, person, move |credential| {
        let mut request = front::post(&path, &key, credential, &bytes);
        request.headers.extend(headers.iter().cloned());
        request
    })
}

/// A pinned ref a proposal is refused for: what it is, the headers it is sent with, and the code it is refused with.
type Refused<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str);

fn refs_judged(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let fixture = apps::waits().map_err(|why| failure_of(run, why))?;
    let bytes = fixture.written.as_str();
    let key = |what: &str| format!("pinned-{seed}-{what}");
    let pinned = format!("git {LOCATOR} app {COMMIT}");
    let other_hash = "0".repeat(fixture.hash.len());
    let branch = format!("git {LOCATOR} app main");
    let short = format!("git {LOCATOR} app {}", &COMMIT[..12]);
    let refused: [Refused<'_>; 4] = [
        (
            "a pinned ref beside a claim of other bytes",
            vec![(SOURCE_HEADER, &pinned), (CLAIMED_HEADER, &other_hash)],
            "claimed_hash_differs",
        ),
        (
            "a pinned ref naming a branch, not a commit's id",
            vec![(SOURCE_HEADER, &branch), (CLAIMED_HEADER, &fixture.hash)],
            "malformed_source",
        ),
        (
            "a pinned ref naming a commit's id cut short",
            vec![(SOURCE_HEADER, &short), (CLAIMED_HEADER, &fixture.hash)],
            "malformed_source",
        ),
        (
            "a pinned ref with no claimed hash beside it",
            vec![(SOURCE_HEADER, &pinned)],
            "malformed_source",
        ),
    ];
    for (at, (what, headers, code)) in refused.iter().enumerate() {
        match proposed(run, (APP, None), (&key(&at.to_string()), bytes), headers)? {
            Some(answer) if !front::done(&answer) && front::said(&answer, "code").as_deref() == Some(*code) => {}
            Some(answer) => {
                let said = format!(
                    "{what} was answered {}, not refused {code}: {}",
                    answer.status,
                    text_of(&answer)
                );
                return Err(failure_of(run, said));
            }
            None => {
                return Err(failure_of(
                    run,
                    format!(
                        "{what} was told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"
                    ),
                ));
            }
        }
    }
    let whole = [
        (SOURCE_HEADER, pinned.as_str()),
        (CLAIMED_HEADER, fixture.hash.as_str()),
    ];
    match proposed(run, (APP, None), (&key("whole"), bytes), &whole)? {
        Some(answer) if front::said(&answer, "code").is_some_and(|code| code.ends_with("_source")) => {
            let said = format!(
                "a whole pinned ref beside its own claim was refused for its ref: {}",
                text_of(&answer)
            );
            Err(failure_of(run, said))
        }
        Some(_) => Ok(()),
        None => Err(failure_of(
            run,
            format!(
                "a whole pinned ref beside its own claim was told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"
            ),
        )),
    }
}

/// The waits app's statement that its person reads waits, and what the journaled case adds after it: its person may read
/// the app's proposals, and propose again once the app serves a bundle, which nothing permits in the waits app itself
/// (S-POLICY-02, S-POLICY-09).
const READS_WAITS: &str = r#"what: ReadsOf({ record: "Wait", fields: AllFields }), when: Always },"#;
const READS_PROPOSALS: &str = "
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppReadProposals), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },";

/// A whole pinned ref beside its own claim, proposed signed by the person of an app the run made, its bundle's record
/// in the app's place: the deploy's answer names the ref, and so does the proposal read back by its position, which the
/// app's version permits its person.
fn journaled(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let fixture = apps::waits_edited(|text| {
        text.contains(READS_WAITS)
            .then(|| text.replacen(READS_WAITS, &format!("{READS_WAITS}{READS_PROPOSALS}"), 1))
    })
    .map_err(|why| failure_of(run, why))?;
    let Some(made) = run.made.first().cloned() else {
        return Err(failure_of(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let key = format!("pinned-{seed}-app");
    let body = r#"{"readable_name":"sourced"}"#;
    let made_app = asked(run, Some(&person), move |credential| {
        front::post("/apps", &key, credential, body)
    })?;
    let Some(id) = made_app
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::said(answer, "app"))
    else {
        let said = made_app.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
        return Err(failure_of(run, format!("the person's app was not made: {said}")));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&id, 16)) else {
        return Err(failure_of(
            run,
            format!("a made tenant's or app's id is no hex: {}, {id}", made.tenant),
        ));
    };
    // The operator's run of admission on the bundle left its record in the app's place in the storm's store.
    apps::admit(&run.front.store, &Place { tenant, app }.actor(""), &fixture);
    let pinned = format!("git {LOCATOR} app {COMMIT}");
    let whole = [
        (SOURCE_HEADER, pinned.as_str()),
        (CLAIMED_HEADER, fixture.hash.as_str()),
    ];
    let deployed = proposed(
        run,
        (&id, Some(&person)),
        (&format!("pinned-{seed}-journaled"), &fixture.written),
        &whole,
    )?;
    let Some(proposal) = deployed
        .as_ref()
        .filter(|answer| front::done(answer) && front::said(answer, "source").as_deref() == Some(pinned.as_str()))
        .and_then(|answer| front::number(answer, "proposal"))
    else {
        let said = deployed.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
        return Err(failure_of(
            run,
            format!("a whole pinned ref's deploy was not told its proposal and its ref {pinned}: {said}"),
        ));
    };
    let path = format!("/apps/{id}/bundles/{proposal}");
    let read = asked(run, Some(&person), move |credential| front::get(&path, credential))?;
    match read {
        Some(answer) if front::done(&answer) && front::said(&answer, "source").as_deref() == Some(pinned.as_str()) => {}
        read => {
            let said = read.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
            return Err(failure_of(
                run,
                format!("proposal {proposal} read back did not name its ref {pinned}: {said}"),
            ));
        }
    }
    // The same request again, under its own key, as a caller whose answer was lost sends it: it hears its first try's
    // answer, the same proposal and ref, though the pointer already names its bundle (DST-FINDINGS 277).
    let retried = proposed(
        run,
        (&id, Some(&person)),
        (&format!("pinned-{seed}-journaled"), &fixture.written),
        &whole,
    )?;
    match retried {
        Some(answer)
            if front::done(&answer)
                && front::number(&answer, "proposal") == Some(proposal)
                && front::said(&answer, "source").as_deref() == Some(pinned.as_str()) => {}
        retried => {
            let said = retried.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
            return Err(failure_of(
                run,
                format!(
                    "a whole pinned ref's deploy asked again under its key was not told proposal {proposal} and its ref {pinned}: {said}"
                ),
            ));
        }
    }
    // Another person of the tenant, whom the version lets propose, sends a request under the same key: the proposal
    // that key made is the first person's, so this one hears decision 190's answer, never another's proposal (277).
    let other = (made.issuer.clone(), person_of(1, &made.tenant));
    let borrowed = proposed(
        run,
        (&id, Some(&other)),
        (&format!("pinned-{seed}-journaled"), &fixture.written),
        &whole,
    )?;
    match borrowed {
        Some(answer) if front::number(&answer, "proposal").is_none() && front::said(&answer, "source").is_none() => {}
        borrowed => {
            let said = borrowed.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
            return Err(failure_of(
                run,
                format!("another person's request under the first's key was told the first's proposal: {said}"),
            ));
        }
    }
    // Another request of the same bundle, under its own key, finds it deployed and journaled nothing of its own, so its
    // answer names no proposal and no ref (decision 190): only a request's own retry hears its first try's (277).
    let again = proposed(
        run,
        (&id, Some(&person)),
        (&format!("pinned-{seed}-again"), &fixture.written),
        &whole,
    )?;
    match again {
        Some(answer)
            if front::done(&answer)
                && front::number(&answer, "proposal").is_none()
                && front::said(&answer, "source").is_none() =>
        {
            Ok(())
        }
        again => {
            let said = again.map_or_else(|| "no end".to_owned(), |answer| text_of(&answer));
            Err(failure_of(
                run,
                format!("another request of a deployed bundle was not told decision 190's answer: {said}"),
            ))
        }
    }
}
