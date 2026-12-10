//! An app evolved on a running node to a version that adds a calling module has that module answer there, with no
//! restart (S-EVOLVE-10: a move is run under the bundle its app serves, and so are the module calls it asks). On
//! a production node, 27 November 2026, every module call of TemperPaw after its evolves ended `CouldNotCall` with nothing run: a
//! node loaded an app's authorizers and modules once in its life, at the first commit of the app it heard, and never those of
//! a bundle the app served after (`OutsideWork::heard`).
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207). Its person then makes an app
//! of their own and deploys its first version, held-first.qnt's counter, with no authorizer and no module, and starts
//! `COUNTERS` counters under it: each node that runs one of their moves takes the app up under that version, as a node
//! takes up an app it finds in its store as it runs. (A deploy alone takes no node's app up: its commit is of the app's
//! control actor, which runs no move of a record.) Then the person deploys the second version over the first, the
//! suite's pager with the keeper's authorizer and the calling module pager.rs (pager.qnt, which admission admitted given the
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
//!
//! A record made on a node that adopted its app's pointer before a later deploy goes under that later deploy
//! (S-EVOLVE-03, DST findings 296). On seed 35 of the scenario above, a page's first try met a node that could not
//! answer, and its next went to a node that held only counters and had adopted the first version: nothing made that node
//! read the pointer again, as a deploy commits only the app's control actor and no log there was written under a later
//! one, so the page's first move went under the first version, which declares no page, and was refused for good (404
//! `undeclared_action`). Here that is placed: the person deploys the first version and starts a counter through a node
//! that doesn't hold the control actor, which takes the app up under it there; deploys the second, read adopted at the
//! control actor's node alone, so the other has adopted only the first; and asks a page through it. Its request is
//! built under the second, as the front read the pointer: its first try is told to ask again with its first move run
//! nowhere, its node reads the pointer, and an ask again goes under the second there. Then that node is cut off from
//! the control actor's (`Sim::cut_connections`) and another page is asked through it once: while its node can't reach
//! the control actor nothing there reads the pointer, so it is told to ask again or nothing, never an end; asked again
//! under its key once the cut heals, it is asked under the second. The seed's faults stop once the apps are set up: a
//! node's restart under them empties its board, and a new life reads the pointer at its first start, so they would take
//! the subject away; the cut is this run's fault.
//!
//! check = "a_new_record_goes_under_the_deploy_its_node_has_not_read"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_host::status::served_on_board;
use temper_kernel::commit::MoveReply;
use temper_sim::{Event, Failure, Step};

use super::{failure_of as failed, value_after};
use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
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

pub fn a_new_record_goes_under_the_deploy_its_node_has_not_read(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = behind(&mut run).err();
    run.ended(failure)
}

/// Who signs a request: the issuer, the audience and the subject.
type Signer = (Issuer, String, String);

/// Where a request's first try goes, and the actor of the caller's own move, if it asks one, whose tries all go where
/// its first went.
type Via<'a> = (To, Option<&'a str>);

/// Any node, as a caller with nothing to place asks.
const ANY: Via<'static> = (To::Any, None);

/// The person's app, with its first version deployed and adopted, and its second loaded.
struct Evolving {
    person: Signer,
    platform: Signer,
    id: String,
    place: Place,
    bundles: String,
    second: Loaded,
    /// The position of the app's control log the first version deployed at.
    first_at: u64,
}

fn evolved(run: &mut Run) -> Result<(), Failure> {
    let Evolving {
        person,
        platform,
        id,
        place,
        bundles,
        second,
        first_at: _,
    } = first_deployed(run, ANY)?;
    for counter in 0..COUNTERS {
        let start = apps::move_path(&id, "Counter", &format!("evolved-{counter}"), "start");
        let key = format!("evolved-start-{counter}");
        let started = to_an_end(run, ANY, &person, ("POST", &start, &key), r#"{"from_count":0}"#)?;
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
    adopted(run, ANY, &platform, (&id, "pager-over-held"), at)?;
    // Every page is of the second version, which the app serves from here on.
    let control = place.control();
    run.judge.served.retain(|(served, _)| *served != control);
    run.judge.served.push((control, second.hash.clone()));
    for page in 0..PAGES {
        let asking = apps::json_of(&[("path".to_owned(), apps::text(&format!("evolved-{page}")))]).unwrap_or_default();
        let ask = apps::move_path(&id, "Page", &format!("evolved-{page}"), "ask");
        let asked = to_an_end(
            run,
            ANY,
            &person,
            ("POST", &ask, &format!("evolved-ask-{page}")),
            &asking,
        )?;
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
            if let Some(answer) = once(run, ANY, &person, ("GET", &read, ""), "", round)?.filter(front::done) {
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

/// The person's app made, its two versions admitted and the first deployed and read adopted through its deploy, the
/// app's status read through `via`.
fn first_deployed(run: &mut Run, via: Via<'_>) -> Result<Evolving, Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person: Signer = (made.issuer.clone(), AUDIENCE.to_owned(), person_of(0, &made.tenant));
    let made_app = to_an_end(
        run,
        ANY,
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
    adopted(run, via, &platform, (&id, "held-first"), at)?;
    // The judge reads which app an actor's moves are of off the bundle its app's control actor serves: the counters'
    // are of the first version.
    run.judge.served.push((place.control(), first.hash.clone()));
    Ok(Evolving {
        person,
        platform,
        id,
        place,
        bundles,
        second,
        first_at: at,
    })
}

/// The second check: a page made through a node left behind on the first version is asked under the second, and one
/// made there while that node can't reach the control actor is told no end until it can.
fn behind(run: &mut Run) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    let Evolving {
        person,
        platform,
        id,
        place,
        bundles,
        second,
        first_at,
    } = first_deployed(run, ANY)?;
    let control = place.control();
    let Some(held_on) = holder(run, &control) else {
        return Err(failed(
            run,
            "no node was seen to hold the app's control actor once its first version was adopted".to_owned(),
        ));
    };
    // The node left behind: the first up but the control actor's that takes a counter, and with it the app under the
    // first version.
    let mut left_behind = None;
    for node in up(run).into_iter().filter(|node| *node != held_on) {
        let name = format!("behind-{node}");
        let counter = place.record("Counter", &name);
        let start = apps::move_path(&id, "Counter", &name, "start");
        let via = (To::Prefer(node), Some(counter.as_str()));
        let started = to_an_end(
            run,
            via,
            &person,
            ("POST", &start, &format!("{name}-start")),
            r#"{"from_count":0}"#,
        )?;
        if started.as_ref().is_some_and(front::done)
            && holder(run, &counter) == Some(node)
            && adopted_on(run, node, &place) == Some(first_at)
        {
            left_behind = Some(node);
            break;
        }
    }
    let Some(node) = left_behind else {
        return Err(failed(
            run,
            format!(
                "no node but node {held_on}, the control actor's, took a counter and the app under the first version"
            ),
        ));
    };
    let second_at = deployed(
        run,
        &person,
        (&bundles, "pager-over-held"),
        (&second.written, &second.hash),
    )?;
    // Read at the control actor's node alone, so no status wait makes the node left behind read the pointer.
    adopted(
        run,
        (To::Prefer(held_on), None),
        &platform,
        (&id, "pager-over-held"),
        second_at,
    )?;
    run.judge.served.retain(|(served, _)| *served != control);
    run.judge.served.push((control, second.hash.clone()));
    let on = adopted_on(run, node, &place);
    if on != Some(first_at) {
        return Err(failed(
            run,
            format!(
                "node {node} reads the pointer at {on:?} before any page, not the first version's position {first_at}: \
                 nothing left it behind"
            ),
        ));
    }
    let (page, ask, asking) = page_of(&place, &id, "behind");
    let via = (To::Prefer(node), Some(page.as_str()));
    // Its first try is built under the second, which its node has not read: it is told to ask again, with its first
    // move run nowhere, and its node is told to read the pointer. The client asks again by its own rule, so the request
    // may end within this ask, its move landed on a later try under the second.
    let from = run.judge.tried.len();
    let first = once(run, via, &person, ("POST", &ask, "behind-ask"), &asking, 0)?;
    let caller = run.judge.tried.get(from).map(|tried| tried.caller);
    let tries: Vec<ApiAnswer> = run.judge.tried[from..]
        .iter()
        .filter(|tried| Some(tried.caller) == caller)
        .filter_map(|tried| tried.answer.clone())
        .collect();
    // The bundle an answer names is the one its front read; a done one is the second's run too, as the first declares
    // no `ask`.
    let under_second = |answer: &ApiAnswer| {
        front::done(answer) && front::said(answer, "bundle").as_deref() == Some(second.hash.as_str())
    };
    let ended_otherwise =
        |answer: &ApiAnswer| !front::unavailable(answer) && !front::under_way(answer) && !under_second(answer);
    if !tries.first().is_some_and(front::unavailable) || tries.iter().any(ended_otherwise) {
        return Err(failed(
            run,
            format!(
                "a new page's first try through node {node}, which had adopted the first version (position {first_at}) \
                 and not the second (position {second_at}) its request was built under, was not told to ask again with \
                 its first move run nowhere, then asked under the second: {}",
                tries
                    .iter()
                    .map(|answer| told(Some(answer)))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        ));
    }
    let asked = match first.filter(|answer| under_second(answer)) {
        Some(landed) => Some(landed),
        None => to_an_end(run, via, &person, ("POST", &ask, "behind-ask"), &asking)?,
    };
    if adopted_on(run, node, &place) != Some(second_at) {
        return Err(failed(
            run,
            format!(
                "node {node} reads the pointer at {:?} once a page built under the second version (position \
                 {second_at}) was asked through it again, not at the second",
                adopted_on(run, node, &place)
            ),
        ));
    }
    if !asked.as_ref().is_some_and(front::done) || holder(run, &page) != Some(node) {
        return Err(failed(
            run,
            format!(
                "a new page through node {node}, which had adopted the first version (position {first_at}) and not the \
                 second (position {second_at}), was not asked under the second there: {}, held by {:?}",
                told(asked.as_ref()),
                holder(run, &page)
            ),
        ));
    }
    // The cut: from here on the node left behind can open no connection to the control actor's.
    run.sim.cut_connections((node, held_on), u64::MAX);
    if run.sim.linked(node, held_on) {
        run.apply(Step::NetBreak(node, held_on))?;
    }
    let (page, ask, asking) = page_of(&place, &id, "behind-cut");
    let via = (To::Prefer(node), Some(page.as_str()));
    let from = run.judge.heard.len();
    let cut = once(run, via, &person, ("POST", &ask, "behind-cut-ask"), &asking, 0)?;
    // Its first move ran nowhere while the cut held: no ask of it was answered, a refusal included.
    let ran = run.judge.heard.as_slice()[from..]
        .iter()
        .any(|heard| heard.actor == page && ran_its_move(heard.ended.as_ref()));
    if ran {
        return Err(failed(
            run,
            format!(
                "a new page through node {node}, cut off from node {held_on}, which holds the control actor, had its \
                 first move run while its node could not read the pointer: {}",
                told(cut.as_ref())
            ),
        ));
    }
    if let Some(ended) = cut
        .as_ref()
        .filter(|answer| !front::unavailable(answer) && !front::under_way(answer))
    {
        return Err(failed(
            run,
            format!(
                "a new page through node {node}, cut off from node {held_on}, which holds the control actor, was told \
                 {} {}: while its node can't reach the control actor nothing there reads the pointer, so it is told \
                 to ask again or nothing, never an end",
                ended.status,
                String::from_utf8_lossy(&ended.body)
            ),
        ));
    }
    let now_ms = run.sim.world().elapsed_ms();
    run.sim.cut_connections((node, held_on), now_ms);
    let healed = to_an_end(run, via, &person, ("POST", &ask, "behind-cut-ask"), &asking)?;
    if !healed.as_ref().is_some_and(front::done) || holder(run, &page) != Some(node) {
        return Err(failed(
            run,
            format!(
                "the page asked through node {node} while it was cut off from the control actor's was not asked under \
                 the second version there once the cut healed: {}, held by {:?}",
                told(healed.as_ref()),
                holder(run, &page)
            ),
        ));
    }
    Ok(())
}

/// Whether an ask that ended so ran its move: it was answered with anything but a stop before its key, which runs
/// nothing and is how a holder behind the deploy a write was built under answers it.
fn ran_its_move(ended: Option<&Event>) -> bool {
    matches!(ended, Some(Event::Answered { reply, .. })
        if !matches!(MoveReply::from_bytes(reply), Ok(MoveReply::BeforeItsKey { .. })))
}

/// A page of this name: its actor's runtime name, the path of its ask and the ask's body.
fn page_of(place: &Place, id: &str, name: &str) -> (String, String, String) {
    let asking = apps::json_of(&[("path".to_owned(), apps::text(name))]).unwrap_or_default();
    (
        place.record("Page", name),
        apps::move_path(id, "Page", name, "ask"),
        asking,
    )
}

/// The nodes up now, as the world lists them.
fn up(run: &Run) -> Vec<u64> {
    let world = run.sim.world();
    let nodes = world.nodes();
    nodes
        .iter()
        .filter(|node| node.admitting() && !node.stalled())
        .map(|node| node.id())
        .collect()
}

/// The node seen to serve this actor, or else the one its owner record names.
fn holder(run: &Run, actor: &str) -> Option<u64> {
    let world = run.sim.world();
    let serving = world.nodes().iter().map(|node| node.id()).find(|node| {
        run.observed(|seen| seen.holding(*node))
            .iter()
            .any(|held| held == actor)
    });
    serving.or_else(|| world.owner(actor).and_then(|(node, _)| node))
}

/// The position of the app's control log this node has adopted, as its board holds the pointer.
fn adopted_on(run: &Run, node: u64, place: &Place) -> Option<u64> {
    let prefix = place.actor("");
    let world = run.sim.world();
    let view = world.nodes().into_iter().find(|view| view.id() == node)?;
    served_on_board(&view.board())
        .into_iter()
        .find(|app| app.actors == prefix)
        .map(|app| app.serving.control_position)
}

/// This version deployed, under this key, and answered with its bundle's hash: the position of its control log it went
/// through at.
fn deployed(
    run: &mut Run,
    person: &Signer,
    (bundles, key): (&str, &str),
    (written, hash): (&str, &str),
) -> Result<u64, Failure> {
    let answer = to_an_end(run, ANY, person, ("POST", bundles, key), written)?;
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
/// times under the faults and `READS` more once quiet, each through `via`.
fn adopted(
    run: &mut Run,
    via: Via<'_>,
    platform: &Signer,
    (id, key): (&str, &str),
    position: u64,
) -> Result<(), Failure> {
    let (mut last, mut version): (Option<ApiAnswer>, Option<String>) = (None, None);
    for round in 0..2 * READS {
        if round == READS {
            run.sim.quiet(&mut run.judge)?;
        }
        let status = match &version {
            Some(version) => format!("/status/{id}?after={version}"),
            None => format!("/status/{id}"),
        };
        let answer = once(run, via, platform, ("GET", &status, ""), "", round)?;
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
/// quiet, each through `via`.
fn to_an_end(
    run: &mut Run,
    via: Via<'_>,
    signer: &Signer,
    ask: (&str, &str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..2 * ASKS {
        if at == ASKS {
            run.sim.quiet(&mut run.judge)?;
        }
        let answer = once(run, via, signer, ask, body, at)?;
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

/// One ask of this request through `via`, signed as `signer` at each try, after a lease of the run if it is not the
/// first.
fn once(
    run: &mut Run,
    (to, moves): Via<'_>,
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
    run.at_a_front(to, moves, Box::new(signed))
}
