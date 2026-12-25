//! A restarted node answers a write to an app it serves while another app's woken actors wait for that app's pointer
//! (S-CLUSTER-03: an actor or app whose start fails or waits delays no other actor or app). On a production node, after the
//! restart at 13:33:40Z on 1 December, about 280 actors of six apps whose pointers the node had not adopted were woken
//! at 13:34:41Z. Each start took one of the places the node loads in (`loads_at_once`) and waited in its activation
//! hook for its app's pointer. That pointer comes from the node's turn at its pointers, which asks the app's control
//! actor, and that control actor's load waited behind those same starts (`take-up ...-control queued 133596ms`): only
//! the runtime's limit on a hook (30 s) freed the places. The largest app was served, but each new record's load waited 62 to
//! 131 s behind them, and no write was answered from 13:35 to 13:37; its callers gave up at 20 s.
//!
//! The run's first tenant installs the suite's apps through the front with the seed's faults held, and the faults then
//! begin; they stop (`Sim::quiet`) for this run's bounds alone. The tenant's person makes an app and starts `COUNTERS`
//! counters in it, then makes a second app, deploying each the counter's first version (held-first.qnt). Two leases
//! later every node but the first app's control actor's goes down and stays down, as a production node is one node, and that node
//! dies and boots. Two leases after that the person starts a counter of the second app at that node, asked again a
//! lease later while it is not answered, so the node has adopted the second app's pointer and holds its grants. The
//! node has no place for any actor of the first app then: it has not adopted that app's pointer.
//!
//! Then the node takes up each of the first app's counters (`Step::Load`, as a wake does), and a second later
//! (`WAKES_AHEAD_MS`, so their loads are queued before the write's own) the person starts a new counter of the second
//! app at that node's front. That write is answered 200 within `WRITE_WITHIN_MS`:
//! its own app is served, so it waits for nothing but its own actor's take-up. Then each of the first app's counters
//! ends its start ready within `READY_WITHIN_MS`, none of them failed: a start that waits only for its own app's
//! pointer, on the node its app's control actor is on, is not cut off by the runtime's limit on a hook.
//!
//! If the node loads `COUNTERS` or more at once, or had a place for an actor of the first app before the wakes, or the
//! second app's counter was not answered after the restart, the run says "nothing tested" and fails.
//!
//! Why its last phase has no seeded faults (its rows in checks/dst-guards/fault-free.txt name S-CLUSTER-03): it judges
//! an answer within 20 s and starts ended within 30 s, and a crash, a pause or a cut legitimately keeps a write from
//! its answer, or a start from its pointer, for longer. The restart and the wakes are what that phase places.
//!
//! check = "a_write_is_answered_while_other_apps_wait_for_their_pointers"
//! covers = ["S-CLUSTER-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::start::StartStatus;
use temper_sim::{Failure, Sim, Step};

use crate::Ending;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The actors a node loads at once: the `loading_limit` of the `temperd_execution::Config` the simulator's nodes run.
fn loads_at_once() -> usize {
    temperd_execution::Config::of_a_node().loading_limit
}
/// The first app's counters the node takes up after its restart: more than it loads at once (64 on 1 December), or
/// the run tests nothing.
const COUNTERS: usize = 72;
/// How long the write to the served app has to be answered, on the run's clock: what the production node's callers gave up at after
/// its restart on 1 December (Caddy's access log, 13:35 to 13:37: the writes told no status took 20.0 s at the median).
const WRITE_WITHIN_MS: u64 = 20_000;
/// How long each woken start of the first app has to end ready, on the run's clock: the runtime's limit on a hook
/// (`temperd_execution::Config`'s `hook_limit_ms`), so a start that ends only because that limit cut another off fails.
const READY_WITHIN_MS: u64 = 30_000;
/// How long the wakes are ahead of the write, so their loads are queued before its own, as the production node's were.
const WAKES_AHEAD_MS: u64 = 1_000;
/// How long passes between looks at how the first app's starts stand.
const LOOK_EVERY_MS: u64 = 1_000;
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;

pub fn a_write_is_answered_while_other_apps_wait_for_their_pointers(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = answered(&mut run).err();
    run.ended(failure)
}

/// The one node in its fresh life, serving the second app and holding nothing of the first.
struct Restarted {
    node: u64,
    person: (Issuer, String),
    /// The first app, whose pointer the node has not adopted, and its counters.
    waiting: Place,
    counters: Vec<String>,
    /// The second app's id, which the node serves.
    served: String,
}

fn answered(run: &mut Run) -> Result<(), Failure> {
    let restarted = restarted(run)?;
    let node = restarted.node;
    let waiting = restarted.waiting.app;
    let loads_at_once = loads_at_once();
    if COUNTERS <= loads_at_once {
        let said = format!(
            "nothing tested: node {node} loads {loads_at_once} actors at once, not fewer than the {COUNTERS} woken"
        );
        return Err(failed(run, said));
    }
    if has_a_place_for(run, node, restarted.waiting) {
        let said = format!("nothing tested: node {node} had a place for an actor of app {waiting:x} before the wakes");
        return Err(failed(run, said));
    }
    for actor in &restarted.counters {
        run.apply(Step::Load(node, Sim::<PlatformMachine>::runtime_actor(actor)))?;
    }
    let woken_ms = run.sim.world().elapsed_ms();
    let every = run.swarm.nodes.clone();
    run.sim.pass(WAKES_AHEAD_MS, &every, &mut run.judge)?;
    let start = apps::move_path(&restarted.served, "Counter", "after-the-wakes", "start");
    let (issuer, subject) = &restarted.person;
    let asked_ms = run.sim.world().elapsed_ms();
    let credential = issuer.signed(&Claims::of(AUDIENCE, subject, asked_ms));
    let request = front::post(
        &start,
        "after-the-wakes-start",
        Some(&credential),
        r#"{"from_count":0}"#,
    );
    let answer = run.once_at_a_front(node, request)?;
    let took_ms = run.sim.world().elapsed_ms().saturating_sub(asked_ms);
    if !answer.as_ref().is_some_and(front::done) || took_ms > WRITE_WITHIN_MS {
        let said = format!(
            "node {node}'s write to a new counter of app {}, whose pointer it had adopted, was told {} after {took_ms} \
             ms, not done within {WRITE_WITHIN_MS} ms, sent as {COUNTERS} counters of app {waiting:x} were woken there \
             before it had that app's pointer ({loads_at_once} load at once): {}: S-CLUSTER-03, an app whose pointer a \
             node has yet to adopt delays no other app",
            restarted.served,
            told(answer.as_ref()),
            how_they_stand(run, &restarted)
        );
        return Err(failed(run, said));
    }
    all_ready(run, &restarted, woken_ms)?;
    eprintln!(
        "note: seed {}: the write took {took_ms} ms beside {COUNTERS} woken starts of app {waiting:x}",
        run.swarm.seed
    );
    if let Some(said) = super::others_up(run, node) {
        return Err(failed(run, said));
    }
    Ok(())
}

/// Each of the first app's counters ends its start ready on the node within `READY_WITHIN_MS` of the wakes, and none
/// fails.
fn all_ready(run: &mut Run, restarted: &Restarted, woken_ms: u64) -> Result<(), Failure> {
    let (node, every) = (restarted.node, run.swarm.nodes.clone());
    loop {
        let starts = starts_of(run, restarted);
        let took_ms = run.sim.world().elapsed_ms().saturating_sub(woken_ms);
        let failed_one = starts
            .iter()
            .find(|(_, start)| matches!(start, Some(StartStatus::Failed { .. })));
        if let Some((actor, start)) = failed_one {
            let said = format!(
                "a woken start of {actor} on node {node} ended {start:?} after {took_ms} ms, waiting only for its own \
                 app's pointer with that app's control actor on the same node: {}: S-CLUSTER-03",
                how_they_stand(run, restarted)
            );
            return Err(failed(run, said));
        }
        if starts
            .iter()
            .all(|(_, start)| matches!(start, Some(StartStatus::Ready { .. })))
        {
            return Ok(());
        }
        if took_ms > READY_WITHIN_MS {
            let said = format!(
                "the woken starts of app {:x} on node {node} had not all ended ready {took_ms} ms after the wakes, \
                 past {READY_WITHIN_MS} ms: {}: S-CLUSTER-03",
                restarted.waiting.app,
                how_they_stand(run, restarted)
            );
            return Err(failed(run, said));
        }
        run.sim.pass(LOOK_EVERY_MS, &every, &mut run.judge)?;
    }
}

/// How each of the first app's counters' starts stands on the node, as its status says it: none for one it has no place
/// for.
fn starts_of(run: &Run, restarted: &Restarted) -> Vec<(String, Option<StartStatus>)> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let reports = nodes
        .iter()
        .find(|view| view.id() == restarted.node)
        .map(|view| view.held_reports())
        .unwrap_or_default();
    let each = restarted.counters.iter().map(|actor| {
        let start = reports.iter().find(|one| one.actor == *actor).map(|one| one.start);
        (actor.clone(), start)
    });
    each.collect()
}

/// How many of the first app's starts stand each way, and the first that failed, for a failure to say.
fn how_they_stand(run: &Run, restarted: &Restarted) -> String {
    let starts = starts_of(run, restarted);
    let count = |is: fn(&Option<StartStatus>) -> bool| starts.iter().filter(|(_, start)| is(start)).count();
    let ready = count(|start| matches!(start, Some(StartStatus::Ready { .. })));
    let starting = count(|start| matches!(start, Some(StartStatus::Starting)));
    let failed_ones = count(|start| matches!(start, Some(StartStatus::Failed { .. })));
    let none = count(Option::is_none);
    let first_failed = starts
        .iter()
        .find(|(_, start)| matches!(start, Some(StartStatus::Failed { .. })));
    format!(
        "of app {:x}'s {COUNTERS} woken starts {ready} ready, {starting} starting, {failed_ones} failed (the first \
         {:?}), {none} with no place (woken, so cut off or never taken up)",
        restarted.waiting.app, first_failed
    )
}

/// The apps made, the first app's counters started, and the one node in its fresh life, serving the second app.
fn restarted(run: &mut Run) -> Result<Restarted, Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let first = apps::held_first().map_err(|why| failed(run, why))?;
    run.judge.apps.push((first.hash.clone(), first.app.clone()));
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let (waits_id, waiting) = an_app(run, &person, &made.tenant, ("waits-for-its-pointer", &first))?;
    let every = run.swarm.nodes.clone();
    let holder = run.sim.world().owner(&waiting.control()).and_then(|(node, _)| node);
    let Some(node) = holder.or_else(|| every.first().copied()) else {
        return Err(failed(run, "nothing tested: the run has no node".to_owned()));
    };
    let mut counters = vec![];
    for at in 0..COUNTERS {
        let id = format!("woken-{at}");
        let start = apps::move_path(&waits_id, "Counter", &id, "start");
        let key = format!("woken-start-{at}");
        let started = to_an_end(run, Some(node), &person, (&start, &key), r#"{"from_count":0}"#)?;
        if !started.as_ref().is_some_and(front::done) {
            let said = format!("nothing tested: {id}'s start was told {}", told(started.as_ref()));
            return Err(failed(run, said));
        }
        counters.push(waiting.record("Counter", &id));
    }
    let (served, _) = an_app(run, &person, &made.tenant, ("served", &first))?;
    let lease_ms = run.sim.lease_ms();
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;

    for other in every.iter().copied().filter(|other| *other != node) {
        run.apply(Step::Crash(other))?;
    }
    run.apply(Step::Crash(node))?;
    run.apply(Step::Boot(node))?;
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;
    let start = apps::move_path(&served, "Counter", "before-the-wakes", "start");
    let started = to_an_end(
        run,
        Some(node),
        &person,
        (&start, "before-the-wakes-start"),
        r#"{"from_count":0}"#,
    )?;
    if !started.as_ref().is_some_and(front::done) {
        let said = format!(
            "nothing tested: app {served}'s counter after node {node}'s restart was told {}",
            told(started.as_ref())
        );
        return Err(failed(run, said));
    }
    Ok(Restarted {
        node,
        person,
        waiting,
        counters,
        served,
    })
}

/// Whether the node has a place for any of this app's actors, as its status says it.
fn has_a_place_for(run: &Run, node: u64, place: Place) -> bool {
    let prefix = place.actor("");
    let world = run.sim.world();
    let nodes = world.nodes();
    let view = nodes.iter().find(|view| view.id() == node);
    view.is_some_and(|view| view.held_reports().iter().any(|one| one.actor.starts_with(&prefix)))
}

/// An app this person makes and deploys this version to, by its id and its place.
fn an_app(
    run: &mut Run,
    person: &(Issuer, String),
    tenant: &str,
    (name, first): (&str, &Loaded),
) -> Result<(String, Place), Failure> {
    let body = format!(r#"{{"readable_name":"{name}"}}"#);
    let answer = to_an_end(run, None, person, ("/apps", &format!("{name}-app")), &body)?;
    let made = answer.as_ref().filter(|answer| front::done(answer));
    let Some(id) = made.and_then(|answer| front::said(answer, "app")) else {
        let said = format!("nothing tested: app {name} was told {}", told(answer.as_ref()));
        return Err(failed(run, said));
    };
    let (Ok(tenant), Ok(app)) = (u128::from_str_radix(tenant, 16), u128::from_str_radix(&id, 16)) else {
        let said = format!("a made tenant's or app's id is no hex: {tenant}, {id}");
        return Err(failed(run, said));
    };
    let place = Place { tenant, app };
    let bundles = format!("/apps/{id}/bundles");
    apps::admit(&run.front.store, &place.actor(""), first);
    let deployed = to_an_end(run, None, person, (&bundles, &format!("{name}-first")), &first.written)?;
    if !deployed.as_ref().is_some_and(front::done) {
        let said = format!("nothing tested: {name}'s deploy was told {}", told(deployed.as_ref()));
        return Err(failed(run, said));
    }
    run.judge.served.push((place.control(), first.hash.clone()));
    Ok((id, place))
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// A POST of this body at this path, signed as this person, under this key, asked again a lease later while no try was
/// told an end, at most `ASKS` times, once at that node's front if one is named.
fn to_an_end(
    run: &mut Run,
    node: Option<u64>,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let answer = if let Some(node) = node {
            let credential = issuer.signed(&Claims::of(AUDIENCE, subject, run.sim.world().elapsed_ms()));
            run.once_at_a_front(node, front::post(path, key, Some(&credential), body))?
        } else {
            let (issuer, subject) = (issuer.clone(), subject.clone());
            let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
            let signed = move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
                front::post(&path, &key, Some(&credential), &body)
            };
            run.at_a_front(crate::client::To::Any, None, Box::new(signed))?
        };
        if let Some(answer) = answer.filter(|answer| !front::unavailable(answer) && !front::under_way(answer)) {
            return Ok(Some(answer));
        }
    }
    Ok(None)
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
