//! An app evolved on a running node to a version that adds a calling module has that module answer there, with no
//! restart (S-EVOLVE-10: a move is run under the bundle its app serves, and so are the module calls it asks). On
//! a production node, 27 November 2026, every module call of TemperPaw after its evolves ended `CouldNotCall` with nothing run: a
//! node loaded an app's doors and modules once in its life, at the first commit of the app it heard, and never those of
//! a bundle the app served after (`OutsideWork::heard`).
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207). Its person then makes an app
//! of their own, deploys its first version, a pager with no door and no module (scenarios/suite/apps/paged-first.qnt),
//! and asks a page under it, so the node holding that page hears a commit of the app before its second version exists.
//! Then the person deploys the second version over the first, pager.qnt's page with the keeper's door and the calling
//! module pager.rs (evolved-pager.qnt, which admission admitted given the first's files, as its verdict says), and asks
//! the same page again: its ask_again runs the module on that page's own actor.
//!
//! It holds the run to: each version deploys; and the page asked again ends `Answered`, the module's own answer, never
//! `Failed`, which is where a module call that found no module loaded (`CouldNotCall`) ends. Each request is asked
//! under its one key, a lease apart while no try was told an end, `ASKS` times under the faults and `ASKS` more once
//! quiet; the page is read a lease apart until it leaves `Asked`, `READS` times under the faults and `READS` more once
//! quiet, since a module's answer under the faults may wait for liveness (t-v2-dst-liveness).
//!
//! check = "an_evolved_apps_module_answers_on_a_running_node"
//! covers = ["S-EVOLVE-10"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::{failure_of as failed, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// How many times a request is asked under its key, a lease apart, while none was told an end: so many under the
/// faults, and so many again once the run is quiet.
const ASKS: usize = 8;
/// How many times the page is read, a lease apart, while it waits for the module's answer: so many under the faults,
/// and so many again once the run is quiet.
const READS: usize = 16;
/// The page asked under both versions.
const PAGE: &str = "evolved-page";

pub fn an_evolved_apps_module_answers_on_a_running_node(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = evolved(&mut run).err();
    run.ended(failure)
}

/// Who signs a request: the issuer, the audience and the subject.
type Signer = (Issuer, String, String);

fn evolved(run: &mut Run) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person: Signer = (made.issuer.clone(), AUDIENCE.to_owned(), person_of(0, &made.tenant));
    let made_app = to_an_end(
        run,
        &person,
        ("POST", "/apps", "evolved-app"),
        r#"{"readable_name":"evolved"}"#,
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
    let (first, second) = apps::evolved_pager_versions().map_err(|why| failed(run, why))?;
    let place = Place { tenant, app }.actor("");
    // The operator's runs of admission on both left their records in the app's place in the storm's store.
    apps::admit(&run.front.store, &place, &first);
    apps::admit(&run.front.store, &place, &second);
    let bundles = format!("/apps/{id}/bundles");
    deployed(run, &person, (&bundles, "paged-first"), (&first.written, &first.hash))?;
    let asking = apps::json_of(&[("path".to_owned(), apps::text("evolved"))]).unwrap_or_default();
    let ask = apps::move_path(&id, "Page", PAGE, "ask");
    let asked = to_an_end(run, &person, ("POST", &ask, "evolved-ask"), &asking)?;
    if !asked.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "the page was not asked under the first version: {}",
                told(asked.as_ref())
            ),
        ));
    }
    deployed(
        run,
        &person,
        (&bundles, "evolved-pager"),
        (&second.written, &second.hash),
    )?;
    let again = apps::move_path(&id, "Page", PAGE, "ask_again");
    let none = apps::json_of(&[]).unwrap_or_default();
    let asked_again = to_an_end(run, &person, ("POST", &again, "evolved-ask-again"), &none)?;
    if !asked_again.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "the page was not asked again under the second version: {}",
                told(asked_again.as_ref())
            ),
        ));
    }
    let read = format!("/apps/{id}/tdata/Page('{PAGE}')");
    let mut phase = String::new();
    for at in 0..2 * READS {
        if at == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        if let Some(answer) = once(run, &person, ("GET", &read, ""), "", at)?.filter(|answer| front::done(answer)) {
            let text = String::from_utf8_lossy(&answer.body).into_owned();
            phase = value_after(&text, "fields")
                .and_then(|fields| value_after(&fields, "phase"))
                .map(|phase| phase.trim_matches('"').to_owned())
                .unwrap_or_default();
            if phase != "Asked" && !phase.is_empty() {
                break;
            }
        }
    }
    if phase != "Answered" {
        return Err(failed(
            run,
            format!(
                "the module the second version added did not answer on the node that took the app up under the first: \
                 the page reads {phase:?} after its ask_again, where the module's answer moves it to Answered and a \
                 call that found no module loaded (CouldNotCall) to Failed"
            ),
        ));
    }
    Ok(())
}

/// This version deployed, under this key, and answered with its bundle's hash.
fn deployed(
    run: &mut Run,
    person: &Signer,
    (bundles, key): (&str, &str),
    (written, hash): (&str, &str),
) -> Result<(), Failure> {
    let answer = to_an_end(run, person, ("POST", bundles, key), written)?;
    let its = |answer: &&ApiAnswer| front::done(answer) && front::said(answer, "bundle").as_deref() == Some(hash);
    if answer.as_ref().filter(its).is_none() {
        return Err(failed(
            run,
            format!("the version {key} was not deployed: {}", told(answer.as_ref())),
        ));
    }
    Ok(())
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || format!("told no end at any front, asked {ASKS} times under the faults and {ASKS} once quiet"),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// The first answer that is no 503 and is not under way, asked `ASKS` times under the faults and `ASKS` more once
/// quiet.
fn to_an_end(
    run: &mut Run,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        let answer = once(run, signer, ask, body, at)?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One ask of this request, signed as `signer` at each try, after a lease of the run if it is not the first.
fn once(
    run: &mut Run,
    (issuer, audience, subject): &Signer,
    (method, path, key): (&str, &str, &str),
    body: &str,
    at: usize,
) -> Result<Option<ApiAnswer>, Failure> {
    if at > 0 {
        let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
        run.sim.pass(lease_ms, &every, &mut run.judge)?;
    }
    let (issuer, audience, subject) = (issuer.clone(), audience.clone(), subject.clone());
    let (method, path, key, body) = (method.to_owned(), path.to_owned(), key.to_owned(), body.to_owned());
    let signed = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(&audience, &subject, now_ms));
        if method == "GET" {
            front::get(&path, Some(&credential))
        } else {
            front::post(&path, &key, Some(&credential), &body)
        }
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}
