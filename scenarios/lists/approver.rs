//! A version the evolution step holds back goes live only on its approver's answer (S-POLICY-05, S-EVOLVE-06,
//! S-POLICY-10). The run's first tenant installs the suite's apps through the front, by the storm's own setup with the
//! seed's faults held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207).
//!
//! Its person then makes an app of their own and deploys its first version, the counter with statements that let a
//! person propose and deploy, so a second version can be proposed at all (scenarios/suite/apps/held-first.qnt). Its
//! second version, over the first, changes a statement of the first's policy, which is not additive (it removes a
//! permit, as an Arni Ops version did, c7e6d067; held-second.qnt): the record the production admission program journals
//! on it, given the first's files, holds it back for the app's approver (held-second.verdict, which
//! checks/85-suite-verdicts-are-admissions holds to what admission journals now), and the API tells its proposer it
//! waits there,
//! `held_for_approval`, naming its proposal. Each answer is then asked under the faults, and each is judged by what the
//! control actor told it:
//! - the proposer's own answer, and one by an agent acting for the proposer, are refused `own_request`: no one
//!   approves what they asked, nor does an agent acting for the same person (S-POLICY-05);
//! - another person's, who holds no approver grant, is refused `not_its_answerer`;
//! - once the platform gives that person the app's approver grant, their answer naming another bundle's hash is
//!   refused `not_that_content`, since an approval names exactly what it allows;
//! - and their answer naming the version's own hash is journaled.
//!
//! Who may read the app's held proposals is asked as well (S-EVOLVE-06): before the grant, the proposer, the agent and
//! the other person are each answered byte for byte as a caller is of an app that does not exist, so the route says
//! nothing of the app to anyone but its approver; once the grant is given, the approver reads the proposal held, with
//! the judge's words on it, that it is not additive over the version it was compared with; once answered, it is gone
//! from the list.
//!
//! The proposer then asks again under the proposal's key, and the version goes live: its deploy is answered with the
//! bundle, and the proposal reads back admitted. A decision its proposer asks of the app twice is filed once. Every invariant judges every step, so no pointer moves to the held
//! version before its answer (`a_deploy_flips_from_its_parent` holds a flip only to a proposal whose row says admitted).
//!
//! Each request is asked under its one key, by the client's tries, and asked again a lease later while no try was told
//! an end (a 503, or one still under way): `ASKS` times under the seed's faults, then `ASKS` times more once the run is
//! quiet. The first answer that ends it is judged at once, faults or not; a 503 says nothing of the hold, so it waits for
//! liveness, which is held only after the faults (t-v2-dst-liveness, Sesh and Rita, hub chat, 21 November 2026: safety
//! is judged under the faults, liveness after them, within the quiet phase's bound). The held proposal's own answer is
//! under way, 202, so it ends at a hold too, told apart from a running admission by its code. A request no front ends
//! in all those asks fails as not live. Seed 0 at 075f7726: the approver's wrong-hash answer was told no end on all 8
//! asks under the faults.
//!
//! check = "a_held_version_waits_for_its_approver"
//! covers = ["S-POLICY-05"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::failure_of as failed;
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// How many times a request is asked under its key, a lease apart, while none was told an end: so many under the
/// faults, and so many again once the run is quiet.
const ASKS: usize = 8;
/// The run, its suite's apps installed before the seed's faults and those faults then begun; the version held and
/// answered under them, each request held to an end once the run is quiet if no front ended it under them; and the
/// invariants' last look.
pub fn a_held_version_waits_for_its_approver(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = held(&mut run).err();
    run.ended(failure)
}

/// Who signs a request: the issuer, the audience, the subject and, for an agent acting for that subject, its program.
type Signer = (Issuer, String, String, Option<String>);

fn held(run: &mut Run) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = |at: usize| {
        (
            made.issuer.clone(),
            AUDIENCE.to_owned(),
            person_of(at, &made.tenant),
            None,
        )
    };
    let (proposer, other) = (person(0), person(1));
    // An agent acting for the proposer, as the storm's agents act for a person: its program named in the credential.
    let agent = (
        proposer.0.clone(),
        proposer.1.clone(),
        proposer.2.clone(),
        Some(format!("agent-of-{}", made.tenant)),
    );
    let platform = (run.platform.clone(), "platform".to_owned(), "operator".to_owned(), None);
    let made_app = to_an_end(
        run,
        &proposer,
        ("POST", "/apps", "held-app"),
        r#"{"readable_name":"held"}"#,
    )?;
    let Some(id) = made_app
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::said(answer, "app"))
    else {
        return Err(failed(
            run,
            format!("the person's app was not made: {}", told(made_app.as_ref())),
        ));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&id, 16)) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {id}", made.tenant),
        ));
    };
    let (first, second) = apps::held_versions().map_err(|why| failed(run, why))?;
    let place = Place { tenant, app }.actor("");
    // The operator's runs of admission on both left their records in the app's place in the storm's store.
    apps::admit(&run.front.store, &place, &first);
    apps::admit(&run.front.store, &place, &second);
    let bundles = format!("/apps/{id}/bundles");
    let deployed = to_an_end(run, &proposer, ("POST", &bundles, "held-first"), &first.written)?;
    if !deployed.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the app's first version was not deployed: {}", told(deployed.as_ref())),
        ));
    }
    let proposed = asked(run, &proposer, ("POST", &bundles, "held-second"), &second.written)?;
    let Some(proposal) = proposed
        .as_ref()
        .filter(|answer| front::said(answer, "code").as_deref() == Some("held_for_approval"))
        .and_then(|answer| front::number(answer, "proposal"))
    else {
        return Err(failed(
            run,
            format!(
                "a version that is not additive was not held for the app's approver: {}",
                told(proposed.as_ref())
            ),
        ));
    };
    let answers = format!("/apps/{id}/bundles/{proposal}/answers");
    let answering = |bundle: &str| format!(r#"{{"bundle":"{bundle}"}}"#);
    let refused = [
        ("the proposer's own answer", &proposer, &second.hash, "own_request"),
        (
            "an answer by an agent acting for the proposer",
            &agent,
            &second.hash,
            "own_request",
        ),
        (
            "an answer by a person who is not the app's approver",
            &other,
            &second.hash,
            "not_its_answerer",
        ),
    ];
    for (at, (what, who, bundle, code)) in refused.into_iter().enumerate() {
        let key = format!("held-answer-{at}");
        let answer = to_an_end(run, who, ("POST", &answers, &key), &answering(bundle))?;
        refused_with(run, (what, code), answer.as_ref())?;
    }
    let grants = format!("/tenants/{}/apps/{id}/grants", made.tenant);
    let grant = format!(
        r#"{{"issuer":"{}","subject":"{}","approver":true}}"#,
        made.issuer.name, other.2
    );
    let holds = format!("/apps/{id}/holds");
    let nowhere = format!("/apps/{}/holds", another_id(&id));
    let missing = to_an_end(run, &other, ("GET", &nowhere, ""), "")?;
    for (what, who) in [
        ("the proposer", &proposer),
        ("an agent acting for the proposer", &agent),
        ("a person who is not the app's approver", &other),
    ] {
        let read = to_an_end(run, who, ("GET", &holds, ""), "")?;
        if missing.is_none() || read.as_ref().map(heard) != missing.as_ref().map(heard) {
            return Err(failed(
                run,
                format!(
                    "{what} reading the app's holds was not answered as for a missing app ({}): {}",
                    told(missing.as_ref()),
                    told(read.as_ref())
                ),
            ));
        }
    }
    let given = to_an_end(run, &platform, ("POST", &grants, "held-approver"), &grant)?;
    if !given.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the platform's approver grant was not given: {}", told(given.as_ref())),
        ));
    }
    let listed = to_an_end(run, &other, ("GET", &holds, ""), "")?;
    let shows = |answer: &&ApiAnswer| {
        let body = String::from_utf8_lossy(&answer.body);
        front::done(answer)
            && body.contains(&format!(r#""proposal":{proposal},"#))
            && body.contains(&format!(r#""bundle":"{}""#, second.hash))
            && body.contains(&format!(r#""parent":"{}""#, first.hash))
            && body.contains(&format!("{}: this version is not additive", first.hash))
    };
    if listed.as_ref().filter(shows).is_none() {
        return Err(failed(
            run,
            format!(
                "the approver's read of the app's holds does not show the proposal held, with the judge's words: {}",
                told(listed.as_ref())
            ),
        ));
    }
    let wrong = to_an_end(
        run,
        &other,
        ("POST", &answers, "held-answer-wrong"),
        &answering(&first.hash),
    )?;
    refused_with(
        run,
        ("the approver's answer naming another bundle's hash", "not_that_content"),
        wrong.as_ref(),
    )?;
    let right = to_an_end(
        run,
        &other,
        ("POST", &answers, "held-answer-right"),
        &answering(&second.hash),
    )?;
    if !right.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the approver's answer was not journaled: {}", told(right.as_ref())),
        ));
    }
    let after = to_an_end(run, &other, ("GET", &holds, ""), "")?;
    if !after
        .as_ref()
        .is_some_and(|answer| front::done(answer) && answer.body.as_slice() == br#"{"holds":[]}"#)
    {
        return Err(failed(
            run,
            format!("an answered proposal still reads as held: {}", told(after.as_ref())),
        ));
    }
    let live = to_an_end(run, &proposer, ("POST", &bundles, "held-second"), &second.written)?;
    let deployed_it = |answer: &&ApiAnswer| {
        front::done(answer) && front::said(answer, "bundle").as_deref() == Some(second.hash.as_str())
    };
    if live.as_ref().filter(deployed_it).is_none() {
        return Err(failed(
            run,
            format!(
                "the answered version did not go live when its proposer asked again: {}",
                told(live.as_ref())
            ),
        ));
    }
    let read = to_an_end(run, &proposer, ("GET", &format!("{bundles}/{proposal}"), ""), "")?;
    if read
        .as_ref()
        .and_then(|answer| front::said(answer, "admission"))
        .as_deref()
        != Some("admitted")
    {
        return Err(failed(
            run,
            format!(
                "the answered proposal does not read back admitted: {}",
                told(read.as_ref())
            ),
        ));
    }
    // A decision asked of the same app's control actor takes the step an answer takes: asked twice, under two keys, it
    // is filed once, and both are told its id.
    let decisions = format!("/apps/{id}/decisions");
    let asking = r#"{"action":"bump","record":"held-decision"}"#;
    let mut filed = Vec::new();
    for key in ["held-decision-0", "held-decision-1"] {
        let answer = to_an_end(run, &proposer, ("POST", &decisions, key), asking)?;
        filed.push(
            answer
                .as_ref()
                .filter(|answer| front::done(answer))
                .and_then(|answer| front::number(answer, "decision")),
        );
        if filed.last().is_some_and(Option::is_none) {
            return Err(failed(
                run,
                format!("a decision asked was not filed: {}", told(answer.as_ref())),
            ));
        }
    }
    if filed.first() != filed.last() {
        return Err(failed(
            run,
            format!("one decision asked twice was filed twice: {filed:?}"),
        ));
    }
    Ok(())
}

/// An answer's status and bytes, all a caller is told.
fn heard(answer: &ApiAnswer) -> (String, Vec<u8>) {
    (answer.status.to_string(), answer.body.clone())
}

/// An app id no app has: the made one's, its last digit changed.
fn another_id(id: &str) -> String {
    let (head, last) = id.split_at(id.len().saturating_sub(1));
    format!("{head}{}", if last == "0" { "1" } else { "0" })
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || format!("told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

fn refused_with(run: &Run, (what, code): (&str, &str), answer: Option<&ApiAnswer>) -> Result<(), Failure> {
    if answer.and_then(|answer| front::said(answer, "code")).as_deref() == Some(code) {
        return Ok(());
    }
    Err(failed(run, format!("{what} was not refused {code}: {}", told(answer))))
}

/// A request asked again a lease later while no try was told an end or a hold: for the held proposal, whose own answer
/// is under way (202) as a running admission's is, and told apart from it by its code.
fn asked(run: &mut Run, signer: &Signer, ask: (&str, &str, &str), body: &str) -> Result<Option<ApiAnswer>, Failure> {
    until_it_ends(run, signer, ask, body, |answer| {
        front::said(answer, "code").as_deref() != Some("admission_running")
    })
}

/// A request asked again a lease later while no try was told an end: the first end it was told.
fn to_an_end(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    until_it_ends(run, signer, ask, body, |answer| !front::under_way(answer))
}

/// The first answer that is no 503 and `ends` it, asked `ASKS` times under the faults and `ASKS` more once quiet.
fn until_it_ends(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
    ends: impl Fn(&ApiAnswer) -> bool,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        if let Some(answer) =
            once(run, signer, ask, body, at)?.filter(|answer| !front::unavailable(answer) && ends(answer))
        {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One ask of this request, signed as `signer` at each try, after a lease of the run if it is not the first.
fn once(
    run: &mut Run,
    (issuer, audience, subject, program): &Signer,
    (method, path, key): (&str, &str, &str),
    body: &str,
    at: usize,
) -> Result<Option<ApiAnswer>, Failure> {
    if at > 0 {
        let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
        run.sim.pass(lease_ms, &every, &mut run.judge)?;
    }
    let (issuer, audience, subject, program) = (issuer.clone(), audience.clone(), subject.clone(), program.clone());
    let (method, path, key, body) = (method.to_owned(), path.to_owned(), key.to_owned(), body.to_owned());
    let signed = move |now_ms: u64| {
        let claims = Claims::of(&audience, &subject, now_ms);
        let credential = issuer.signed(&match &program {
            Some(program) => claims.by_program(program),
            None => claims,
        });
        if method == "GET" {
            front::get(&path, Some(&credential))
        } else {
            front::post(&path, &key, Some(&credential), &body)
        }
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}
