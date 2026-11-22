//! A version the evolution step holds back goes live only on its approver's answer (S-POLICY-05, S-EVOLVE-06,
//! S-POLICY-10). The run's first tenant installs the suite's apps through the front, by the storm's own setup with the
//! seed's faults held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207).
//!
//! Its person then makes an app of their own and deploys its first version, the counter with statements that let a
//! person propose and deploy, so a second version can be proposed at all. Its second version changes a statement of
//! the first's policy, which is not additive (it removes a permit, as an Arni Ops version did, c7e6d067): the record
//! admission journals on it holds it back for the app's approver, and the API tells its proposer it waits there,
//! `held_for_approval`, naming its proposal. Each answer is then asked under the faults, and each is judged by what the
//! control actor told it:
//! - the proposer's own answer, and one by an agent acting for the proposer, are refused `own_request`: no one
//!   approves what they asked, nor does an agent acting for the same person (S-POLICY-05);
//! - another person's, who holds no approver grant, is refused `not_its_answerer`;
//! - once the platform gives that person the app's approver grant, their answer naming another bundle's hash is
//!   refused `not_that_content`, since an approval names exactly what it allows;
//! - and their answer naming the version's own hash is journaled.
//!
//! The proposer then asks again under the proposal's key, and the version goes live: its deploy is answered with the
//! bundle, and the proposal reads back admitted. A decision its proposer asks of the app twice is filed once. Every invariant judges every step, so no pointer moves to the held
//! version before its answer (`a_deploy_flips_from_its_parent` holds a flip only to a proposal whose row says admitted).
//!
//! Each request is asked under the seed's faults, under its one key, by the client's tries, and asked again a lease
//! later while no try was told an end (a 503, or one still under way), at most `ASKS` times. The held proposal's own
//! answer is under way, 202, so its first ask is taken whatever its status, and judged by its code. A seed that tells
//! one no end says "nothing tested" and fails.
//!
//! check = "a_held_version_waits_for_its_approver"
//! covers = ["S-POLICY-05"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::apps::{self, Loaded, Place};
use super::caller::{Claims, Issuer};
use super::front;
use super::storm::{AUDIENCE, Run, person_of};
use crate::Ending;
use crate::client::To;

/// How many times a request is asked under its key, a lease apart, while none was told an end.
const ASKS: usize = 8;
/// The counter's one statement, as its text writes it, which the first version keeps and the second changes.
const MOVES: &str = r#"what: MovesOf({ record: "Counter", moves: ["start", "bump", "stop"] }), when: Always },"#;
/// What the first version adds after it: a person may propose and deploy a version of the app, and read its proposals.
const PROPOSE_AND_DEPLOY: &str = "
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppPropose), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppDeploy), when: Always },
    { decide: Permit, who: CallerPerson, what: ChangesOfApp(AppReadProposals), when: Always },";
/// The second version's statement in place of the counter's: a person may no longer stop a counter.
const NO_STOP: &str = r#"what: MovesOf({ record: "Counter", moves: ["start", "bump"] }), when: Always },"#;

/// The run, its suite's apps installed before the seed's faults and those faults then begun.
pub fn run_of(seed: u64) -> Result<Run, Ending> {
    Run::start_set_up_before_the_faults(seed, vec![])
}

/// Who signs a request: the issuer, the audience, the subject and, for an agent acting for that subject, its program.
type Signer = (Issuer, String, String, Option<String>);

pub fn held(run: &mut Run) -> Result<(), Failure> {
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
    let (first, second) = versions().map_err(|why| failed(run, why))?;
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
    let given = to_an_end(run, &platform, ("POST", &grants, "held-approver"), &grant)?;
    if !given.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the platform's approver grant was not given: {}", told(given.as_ref())),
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

/// The counter's two versions: the first adds that a person may propose and deploy, and the second, over it, changes
/// its one statement of moves, held back for the app's approver.
fn versions() -> Result<(Loaded, Loaded), String> {
    let first = apps::counter_edited(
        |text| {
            text.contains(MOVES)
                .then(|| text.replacen(MOVES, &format!("{MOVES}{PROPOSE_AND_DEPLOY}"), 1))
        },
        None,
        false,
    )?;
    let second = apps::counter_edited(
        |text| {
            text.contains(MOVES)
                .then(|| text.replacen(MOVES, &format!("{NO_STOP}{PROPOSE_AND_DEPLOY}"), 1))
        },
        Some(&first.hash),
        true,
    )?;
    Ok((first, second))
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "no end".to_owned(),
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
    for at in 0..ASKS {
        if let Some(answer) = once(run, signer, ask, body, at)? {
            let running = front::said(&answer, "code").as_deref() == Some("admission_running");
            if !front::unavailable(&answer) && !running {
                return Ok(Some(answer));
            }
        }
    }
    Ok(None)
}

/// A request asked again a lease later while no try was told an end, at most `ASKS` times: the first end it was told.
fn to_an_end(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if let Some(answer) =
            once(run, signer, ask, body, at)?.filter(|answer| !front::unavailable(answer) && !front::under_way(answer))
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

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
