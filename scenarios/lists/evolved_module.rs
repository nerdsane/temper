//! An app evolved on a running node to a version that adds a calling module has that module answer there, with no
//! restart (S-EVOLVE-10: a move is run under the bundle its app serves, and so are the module calls it asks). On
//! a production node, 27 November 2026, every module call of TemperPaw after its evolves ended `CouldNotCall` with nothing run: a
//! node loaded an app's doors and modules once in its life, at the first commit of the app it heard, and never those of
//! a bundle the app served after (`OutsideWork::heard`).
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207). Its person then makes an app
//! of their own and deploys its first version, held-first.qnt's counter, with no door and no module, and starts
//! `COUNTERS` counters under it: each node that runs one of their moves takes the app up under that version, as a node
//! takes up an app it finds in its store as it runs. (A deploy alone takes no node's app up: its commit is of the app's
//! control actor, which runs no move of a record.) Then the person deploys the second version over the first, the
//! suite's pager with the keeper's door and the calling module pager.rs (pager.qnt, which admission admitted given the
//! first's files, as pager-over-held.verdict says), and asks `PAGES` pages under it, each running the module, so some
//! land on the node that took the app up under the first.
//!
//! It holds the run to: each version deploys and is adopted through its deploy, as the app's status says, before the
//! person uses it, as the storm's install path waits (`Install::Adopted`); and every page ends `Answered`, the module's
//! own answer, never `Failed`, which is where a module call that found no module loaded (`CouldNotCall`) ends. Each
//! request is asked under its one key, a lease apart while no try was told an end, `ASKS` times under the faults and
//! `ASKS` more once quiet; the pages are read a lease apart until none is `Asked`, `READS` rounds under the faults and
//! `READS` more once quiet, since a module's answer under the faults may wait for liveness (t-v2-dst-liveness).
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
/// How many pages are asked under the second version: so many that some land on the node holding the app's control
/// actor, whatever the seed places where.
const PAGES: usize = 16;
/// How many counters are started under the first version: so many that the nodes their moves run on are most of the
/// run's, whatever the seed places where.
const COUNTERS: usize = 16;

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
    let place = Place { tenant, app };
    // The operator's runs of admission on both left their records in the app's place in the storm's store.
    apps::admit(&run.front.store, &place.actor(""), &first);
    apps::admit(&run.front.store, &place.actor(""), &second);
    // The judge holds every commit to the app its bundle is, as the storm loaded it: these two are this run's too.
    run.judge.apps.push((first.hash.clone(), first.app.clone()));
    run.judge.apps.push((second.hash.clone(), second.app.clone()));
    let bundles = format!("/apps/{id}/bundles");
    let platform: Signer = (run.platform.clone(), "platform".to_owned(), "operator".to_owned());
    let at = deployed(run, &person, (&bundles, "held-first"), (&first.written, &first.hash))?;
    adopted(run, &platform, (&id, "held-first"), at)?;
    // The judge reads which app an actor's moves are of off the bundle its app's control actor serves: the counters'
    // are of the first version.
    run.judge.served.push((place.control(), first.hash.clone()));
    for counter in 0..COUNTERS {
        let start = apps::move_path(&id, "Counter", &format!("evolved-{counter}"), "start");
        let key = format!("evolved-start-{counter}");
        let started = to_an_end(run, &person, ("POST", &start, &key), r#"{"from_count":0}"#)?;
        if !started.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "counter {counter} was not started under the first version: {}",
                    told(started.as_ref())
                ),
            ));
        }
    }
    let at = deployed(
        run,
        &person,
        (&bundles, "pager-over-held"),
        (&second.written, &second.hash),
    )?;
    adopted(run, &platform, (&id, "pager-over-held"), at)?;
    // Every page is of the second version, which the app serves from here on.
    let control = place.control();
    run.judge.served.retain(|(served, _)| *served != control);
    run.judge.served.push((control, second.hash.clone()));
    for page in 0..PAGES {
        let asking = apps::json_of(&[("path".to_owned(), apps::text(&format!("evolved-{page}")))]).unwrap_or_default();
        let ask = apps::move_path(&id, "Page", &format!("evolved-{page}"), "ask");
        let asked = to_an_end(run, &person, ("POST", &ask, &format!("evolved-ask-{page}")), &asking)?;
        if !asked.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                format!(
                    "page {page} was not asked under the second version: {}",
                    told(asked.as_ref())
                ),
            ));
        }
    }
    let mut phases: Vec<String> = vec![String::new(); PAGES];
    for round in 0..2 * READS {
        if round == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        for (page, phase) in phases.iter_mut().enumerate() {
            if phase != "Asked" && !phase.is_empty() {
                continue;
            }
            let read = format!("/apps/{id}/tdata/Page('evolved-{page}')");
            if let Some(answer) =
                once(run, &person, ("GET", &read, ""), "", round)?.filter(|answer| front::done(answer))
            {
                let text = String::from_utf8_lossy(&answer.body).into_owned();
                *phase = value_after(&text, "fields")
                    .and_then(|fields| value_after(&fields, "phase"))
                    .map(|phase| phase.trim_matches('"').to_owned())
                    .unwrap_or_default();
            }
        }
        if phases.iter().all(|phase| phase != "Asked" && !phase.is_empty()) {
            break;
        }
    }
    if let Some((page, phase)) = phases.iter().enumerate().find(|(_, phase)| *phase != "Answered") {
        return Err(failed(
            run,
            format!(
                "the module the second version added did not answer on a node that took the app up under the first: \
                 page {page} reads {phase:?}, where the module's answer moves it to Answered and a call that found no \
                 module loaded (CouldNotCall) to Failed; the pages read {phases:?}"
            ),
        ));
    }
    Ok(())
}

/// This version deployed, under this key, and answered with its bundle's hash: the position of its control log it went
/// through at.
fn deployed(
    run: &mut Run,
    person: &Signer,
    (bundles, key): (&str, &str),
    (written, hash): (&str, &str),
) -> Result<u64, Failure> {
    let answer = to_an_end(run, person, ("POST", bundles, key), written)?;
    let its = |answer: &&ApiAnswer| front::done(answer) && front::said(answer, "bundle").as_deref() == Some(hash);
    match answer
        .as_ref()
        .filter(its)
        .map(|answer| front::number(answer, "position"))
    {
        Some(Some(position)) => Ok(position),
        Some(None) => Err(failed(run, format!("the version {key}'s deploy names no position"))),
        None => Err(failed(
            run,
            format!("the version {key} was not deployed: {}", told(answer.as_ref())),
        )),
    }
}

/// The app's status, read by the platform a lease apart, says it is adopted through this deploy's position
/// (`adopted_through`, S-CLUSTER-07), as the storm's install path waits for a deploy to be served before its people use
/// it (`Install::Adopted`): a deploy answers as its control log holds it, whether or not a node has adopted it
/// (S-WORK-04). The first read is of the status as it is; each after it waits on the status's change from the version
/// last read (`?after=`, S-WORK-04), and a node a status wait is held on adopts for it (decision 221), as a node
/// holding only the counters, which nothing asks after they start, adopts the second version no other way. Read `READS`
/// times under the faults and `READS` more once quiet.
fn adopted(run: &mut Run, platform: &Signer, (id, key): (&str, &str), position: u64) -> Result<(), Failure> {
    let (mut last, mut version): (Option<ApiAnswer>, Option<String>) = (None, None);
    for round in 0..2 * READS {
        if round == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        let status = match &version {
            Some(version) => format!("/status/{id}?after={version}"),
            None => format!("/status/{id}"),
        };
        let answer = once(run, platform, ("GET", &status, ""), "", round)?;
        if answer
            .as_ref()
            .filter(|answer| front::done(answer))
            .and_then(|answer| front::number(answer, "adopted_through"))
            .is_some_and(|through| through >= position)
        {
            return Ok(());
        }
        if let Some(read) = answer.as_ref().filter(|answer| front::done(answer)) {
            version = front::said(read, "version").or(version);
        }
        last = answer.or(last);
    }
    Err(failed(
        run,
        format!(
            "the app's status never said the version {key} adopted through its deploy's position {position}, read \
             {READS} times under the faults and {READS} once quiet: {}",
            told(last.as_ref())
        ),
    ))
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
