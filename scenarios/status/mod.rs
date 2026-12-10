//! A status wait is answered once what it reads has moved (S-WORK-04: a read of an app's status `?after=` the version it
//! was last answered is held until the status changes or its hold ends, `STATUS_WAIT_HELD`), and what it reads of an
//! app no node it asks holds is a position the app's control actor has recorded (S-CLUSTER-07). Decision 221 (task
//! 3-15's DST work), DST-FINDINGS 282: a wait held on a node that holds nothing of its app heard only that node's own
//! adoptions, and the app's deploy was adopted only where its control actor ran, so the wait ran to the end of its
//! hold though the status it read had moved within the second (the storm's seed 117 at 0bdfe60c).
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then begin (`Run::start_set_up_before_the_faults`, decision 207).
//!
//! A try: the tenant's person makes an app of their own and proposes its first bundle, the counter's text, which the
//! operator's run of admission has admitted, asked again a lease later while no try was told an end, at most `ASKS`
//! times. The deploy is answered at a position of the app's control log, as that log holds it, whether or not a node
//! has adopted it (S-WORK-04). The platform then reads the app's status at the front of a node that holds none of the
//! app's actors, the app's control actor's node excepted, and while that says it is not adopted through the deploy's
//! position, waits there on its change (`?after=`), as a caller who waits for its deploy to be served does (the
//! install path's `Install::Adopted`).
//!
//! Under the seed's faults, `UNDER` tries, each judged by every invariant at every step, and by this: no status read
//! names an `adopted_through` past its deploy's position, the latest its app's control log holds (decision 221's
//! condition (c), that the later of what the control actor's node adopted and what the asking node adopted is never a
//! position the control actor has not recorded).
//!
//! Then the faults stop (`Sim::quiet`), each app make the faults left told no end is asked again under its key, so a
//! make the log applied is carried out (S-DOOR-03, DST-FINDINGS 244), and the liveness tail. It stands outside the
//! suite, whose one quiet phase is quiet.rs's, since its tail runs after its own end of the faults, as the hotpath
//! scenario's does. With no fault, the control actor's node adopts a deploy
//! within one turn of its pointers, before any read elsewhere can find it unadopted (eight tries on each of seeds 0 to
//! 3 at 990735e4f found it adopted every time), so each try of the tail holds that node's turns from just before its
//! deploy for one ask's whole wait (`Sim::hold_pointer_turns`), as serve's one thread that keeps them is held while
//! another app's ask of its control actor goes unheard; its handlers answer on, the deploy's among them. Tries go on
//! until one's first read says its app is not adopted through its deploy, at most `TRIES`. Its wait must be answered
//! with the app adopted through the deploy, and
//! before half of `STATUS_WAIT_HELD` has passed on the run's clock from when it was asked: what moves the status is the
//! deploy's adoption, which a held wait hears within a turn of its node's pointers and one read, and a wait answered
//! only once its hold ran out heard nothing of it. Half tells the two apart whatever the nodes' clocks' skews. If no
//! try's first read found its app unadopted, the run says "nothing tested" and fails.
//!
//! Why the tail has no seeded faults (its row in checks/dst-guards/fault-free.txt names S-WORK-04): a held wait's node
//! hears the adoption only by asking the app's control actor, and with the seed's faults on, a crash, a cut or a pause
//! legitimately leaves that ask unanswered until the hold ends; the ceiling under them is judged above. The held turns
//! are the one fault the tail places.
//!
//! check = "a_status_wait_hears_its_apps_adoption"
//! covers = ["S-WORK-04", "S-CLUSTER-07"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::limits::STATUS_WAIT_HELD;
use temper_sim::{Failure, NodeView};

use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use crate::{Ending, Entry};

mod fresh_life;
mod older_life;
mod older_life_late_write;
mod slow_reads;
mod waking_apps;

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_status_wait_hears_its_apps_adoption",
        run: a_status_wait_hears_its_apps_adoption,
    },
    Entry {
        name: "a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors",
        run: fresh_life::a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors,
    },
    Entry {
        name: "a_node_adopts_a_deploy_while_it_settles_an_older_life",
        run: older_life::a_node_adopts_a_deploy_while_it_settles_an_older_life,
    },
    Entry {
        name: "a_deploy_during_the_fence_takes_a_write_before_its_answer",
        run: older_life::a_deploy_during_the_fence_takes_a_write_before_its_answer,
    },
    Entry {
        name: "a_deploy_during_the_fence_takes_a_write_within_a_second",
        run: older_life::a_deploy_during_the_fence_takes_a_write_within_a_second,
    },
    Entry {
        name: "a_new_version_takes_writes_within_a_second_while_its_store_is_slow",
        run: slow_reads::a_new_version_takes_writes_within_a_second_while_its_store_is_slow,
    },
    Entry {
        name: "an_older_lifes_late_write_lands_in_no_restore_after_the_answer",
        run: older_life_late_write::an_older_lifes_late_write_lands_in_no_restore_after_the_answer,
    },
    Entry {
        name: "no_read_after_the_answer_misses_an_older_lifes_write_a_later_one_shows",
        run: older_life_late_write::no_read_after_the_answer_misses_an_older_lifes_write_a_later_one_shows,
    },
    Entry {
        name: "an_older_lifes_upload_past_its_signing_is_refused",
        run: older_life_late_write::an_older_lifes_upload_past_its_signing_is_refused,
    },
    Entry {
        name: "an_older_lifes_upload_inside_its_signing_lands",
        run: older_life_late_write::an_older_lifes_upload_inside_its_signing_lands,
    },
    Entry {
        name: "a_write_is_answered_while_other_apps_wait_for_their_pointers",
        run: waking_apps::a_write_is_answered_while_other_apps_wait_for_their_pointers,
    },
];

/// How many tries are made under the seed's faults.
const UNDER: usize = 3;
/// How many tries the liveness tail makes, at most, to find a first read that says its app is not adopted yet.
const TRIES: usize = 8;
/// How many times a request of a try is asked under its key, a lease apart, while none was told an end.
const ASKS: usize = 8;

/// A request asked again under its key once the faults stop: who signs it, its path and key, and its body.
type Again = ((Issuer, String), (String, String), String);

/// What a try came to.
#[derive(Debug)]
enum Tried {
    /// It got as far as a wait: the deploy's position, the first read's answer, how long the wait took on the run's
    /// clock, and its answer.
    Waited {
        position: u64,
        read: ApiAnswer,
        waited_ms: u64,
        answer: Option<ApiAnswer>,
    },
    /// It went no further than this, in words.
    Stopped(String),
}

/// One seed: the run, its suite's apps installed before the seed's faults and those faults then begun; its tries under
/// them and its liveness tail once they stop; then the invariants' last look.
pub fn a_status_wait_hears_its_apps_adoption(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = waits(&mut run).err();
    run.ended(failure)
}

fn waits(run: &mut Run) -> Result<(), Failure> {
    let mut again = vec![];
    for at in 0..UNDER {
        let tried = a_try(run, &format!("waited-under-{at}"), (false, &mut again))?;
        if let Tried::Waited {
            position, read, answer, ..
        } = tried
        {
            under_its_ceiling(run, position, &read)?;
            if let Some(answer) = &answer {
                under_its_ceiling(run, position, answer)?;
            }
        }
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    // A make the log applied whose key was not yet carried out answered 503, and is carried out when asked again under
    // its key (S-DOOR-03, DST-FINDINGS 244): each the faults left unanswered is asked again now that they have stopped.
    for (person, (path, key), body) in std::mem::take(&mut again) {
        to_an_end(run, &person, (&path, &key), &body)?;
    }
    let mut why_not = vec![];
    for at in 0..TRIES {
        let id = format!("waited-{at}");
        match a_try(run, &id, (true, &mut again))? {
            Tried::Waited {
                position,
                read,
                waited_ms,
                answer,
            } => return heard_its_adoption(run, (&id, position), &read, (waited_ms, answer.as_ref())),
            Tried::Stopped(why) => why_not.push(format!("{id}: {why}")),
        }
    }
    Err(failed(
        run,
        format!(
            "nothing tested: in {TRIES} tries once the faults stopped, no first read of a deployed app's status found it \
             not adopted through its deploy ({})",
            why_not.join("; ")
        ),
    ))
}

/// A status answered names no position past its deploy's, the latest its app's control log holds.
fn under_its_ceiling(run: &Run, position: u64, answer: &ApiAnswer) -> Result<(), Failure> {
    match front::number(answer, "adopted_through") {
        Some(through) if through > position => Err(failed(
            run,
            format!(
                "a status read says its app is adopted through {through}, past {position}, the latest position its \
                 control log holds: S-CLUSTER-07 ({})",
                String::from_utf8_lossy(&answer.body)
            ),
        )),
        _ => Ok(()),
    }
}

/// The liveness tail's judgement of the try that waited: answered, adopted through the deploy, within half the hold.
fn heard_its_adoption(
    run: &Run,
    (id, position): (&str, u64),
    read: &ApiAnswer,
    (waited_ms, answer): (u64, Option<&ApiAnswer>),
) -> Result<(), Failure> {
    under_its_ceiling(run, position, read)?;
    let Some(answer) = answer else {
        return Err(failed(
            run,
            format!("{id}'s wait on its app's status was answered nothing once the faults had stopped"),
        ));
    };
    under_its_ceiling(run, position, answer)?;
    let through = front::number(answer, "adopted_through");
    let half_ms = STATUS_WAIT_HELD.value().0 / 2;
    if !front::done(answer) || through.is_none_or(|through| through < position) || waited_ms >= half_ms {
        return Err(failed(
            run,
            format!(
                "{id}'s wait on its app's status, its deploy at position {position}, was answered {} {} after {waited_ms} \
                 ms on the run's clock (adopted through {through:?}), not adopted through its deploy within {half_ms} \
                 ms: S-WORK-04, a held status read is answered once what it reads moves",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            ),
        ));
    }
    eprintln!(
        "note: seed {}: {id}'s wait was answered adopted through {position} after {waited_ms} ms",
        run.swarm.seed
    );
    Ok(())
}

/// A fresh app of the first tenant's person, its status read once, which loads its control actor, its first bundle
/// deployed, with that actor's node's pointer turns held from just before if `held`, then its status read at a node
/// that holds none of its actors but the control actor's, and while that says it is not adopted through its deploy,
/// waited on there.
fn a_try(run: &mut Run, id: &str, (held, again): (bool, &mut Vec<Again>)) -> Result<Tried, Failure> {
    let counter = apps::counter().map_err(|why| failed(run, why))?;
    let Some(made) = run.made.first().cloned() else {
        return Ok(Tried::Stopped("the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let body = format!(r#"{{"readable_name":"{id}"}}"#);
    let key = format!("{id}-app");
    let app = to_an_end(run, &person, ("/apps", &key), &body)?;
    let Some(app_id) = app
        .as_ref()
        .filter(|app| front::done(app))
        .and_then(|app| front::said(app, "app"))
    else {
        again.push((person, ("/apps".to_owned(), key), body));
        return Ok(Tried::Stopped(format!(
            "its app was told {:?}",
            app.map(|app| app.status)
        )));
    };
    let (Ok(tenant), Ok(app)) = (
        u128::from_str_radix(&made.tenant, 16),
        u128::from_str_radix(&app_id, 16),
    ) else {
        return Err(failed(
            run,
            format!("a made tenant's or app's id is no hex: {}, {app_id}", made.tenant),
        ));
    };
    let place = Place { tenant, app };
    let status = format!("/status/{app_id}");
    // A read of its status asks its control actor what its node has adopted, so a node holds that actor from here.
    let Some(control_on) = read_at(run, None, &status)?.and(holder(run, &place.control())) else {
        return Ok(Tried::Stopped(
            "its first read loaded its control actor on no node seen".to_owned(),
        ));
    };
    if held {
        run.sim.hold_pointer_turns(control_on);
    }
    // The operator's run of admission on the bundle left its record in the app's place in the storm's store.
    apps::admit(&run.front.store, &place.actor(""), &counter);
    let path = format!("/apps/{app_id}/bundles");
    let Some(deploy) = to_an_end(run, &person, (&path, &format!("{id}-deploy")), &counter.written)? else {
        return Ok(Tried::Stopped(format!("its deploy was told no end in {ASKS} asks")));
    };
    let Some(position) = front::done(&deploy)
        .then(|| front::number(&deploy, "position"))
        .flatten()
    else {
        return Ok(Tried::Stopped(format!("its deploy was told {}", deploy.status)));
    };
    run.judge.served.push((place.control(), counter.hash.clone()));
    let Some(node) = away_from(run, place) else {
        return Ok(Tried::Stopped("no node up held none of its actors".to_owned()));
    };
    let Some(read) = read_at(run, Some(node), &status)? else {
        return Ok(Tried::Stopped(format!(
            "its first read at node {node} was answered nothing"
        )));
    };
    let (Some(version), true) = (front::said(&read, "version"), front::done(&read)) else {
        return Ok(Tried::Stopped(format!(
            "its first read at node {node} was told {}",
            read.status
        )));
    };
    // The case under test: the node it reads at holds none of the app's actors, so what it reads is what the node
    // holding its control actor has adopted (`temper_kernel::status::reading_of`).
    if !String::from_utf8_lossy(&read.body).contains(r#""nodes":[]"#) {
        return Ok(Tried::Stopped(format!(
            "its first read at node {node} named a node holding its actors: {}",
            String::from_utf8_lossy(&read.body)
        )));
    }
    if front::number(&read, "adopted_through").is_some_and(|through| through >= position) {
        return Ok(Tried::Stopped(format!(
            "its first read at node {node} said it was adopted through {position} already"
        )));
    }
    let asked_ms = run.sim.world().elapsed_ms();
    let life = life_of(run, node);
    let wait = format!("{status}?after={version}");
    let answer = read_at(run, Some(node), &wait)?;
    // A wait is its node's to answer only while that node's life goes on: one that ended under it, or whose try the
    // client took to another node, is not the case under test (the lease of a node no fault touched can still run out
    // when the run's schedule leaves its timer late, seed 4 at 00278e626).
    let elsewhere = run
        .judge
        .tried
        .iter()
        .any(|one| one.request.path == wait && one.node != node);
    if elsewhere || life_of(run, node) != life {
        return Ok(Tried::Stopped(format!(
            "its wait at node {node} was asked at another node too, or its node's life ended under it"
        )));
    }
    Ok(Tried::Waited {
        position,
        read,
        waited_ms: run.sim.world().elapsed_ms().saturating_sub(asked_ms),
        answer,
    })
}

/// A node up that holds none of this app's actors but its control actor, which the deploy loaded: the first such
/// other than the control actor's node.
fn away_from(run: &Run, place: Place) -> Option<u64> {
    let control = place.control();
    let prefix = place.actor("");
    let world = run.sim.world();
    let nodes: Vec<u64> = world.nodes().iter().map(NodeView::id).collect();
    let holds = |node: u64, actor: &str| run.observed(|seen| seen.holding(node)).iter().any(|held| held == actor);
    let holds_others = |node: u64| {
        run.observed(|seen| seen.holding(node))
            .iter()
            .any(|held| held.starts_with(&prefix) && *held != control)
    };
    nodes
        .into_iter()
        .find(|node| !holds(*node, &control) && !holds_others(*node))
}

/// A GET of this status at this node's front first, or any, as the platform, by the client's tries: its answer.
fn read_at(run: &mut Run, node: Option<u64>, path: &str) -> Result<Option<ApiAnswer>, Failure> {
    let (platform, path) = (run.platform.clone(), path.to_owned());
    let signed = move |now_ms: u64| {
        let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
        front::request("GET", &path, "", Some(&credential), "")
    };
    run.at_a_front(node.map_or(To::Any, To::Prefer), None, Box::new(signed))
}

/// How many processes this node has had, as the run has it now: none while it is down.
fn life_of(run: &Run, node: u64) -> Option<u64> {
    let world = run.sim.world();
    world.nodes().iter().find(|view| view.id() == node).map(NodeView::boots)
}

/// The node seen to serve this actor, or else the one its owner record names.
fn holder(run: &Run, actor: &str) -> Option<u64> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    let serving = nodes.into_iter().find(|node| {
        run.observed(|seen| seen.holding(*node))
            .iter()
            .any(|held| held == actor)
    });
    serving.or_else(|| run.sim.world().owner(actor).and_then(|(node, _)| node))
}

/// A POST of this body at this path, signed as this person, under this key, by the client's tries, asked again a lease
/// later while no try was told an end, at most `ASKS` times: the first end it was told.
fn to_an_end(
    run: &mut Run,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let (issuer, subject) = (issuer.clone(), subject.clone());
        let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
        let signed = move |now_ms: u64| {
            let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
            front::post(&path, &key, Some(&credential), &body)
        };
        let answer = run.at_a_front(To::Any, None, Box::new(signed))?;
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

/// What a run whose every node but `kept` was to go down and stay down says when any other is up: that it tests
/// nothing, as one node is the case it was written for (a production node). `None` while `kept` is the only node up. Each such
/// run asks it at its verdict, not before: a node the schedule revived came back about 20 s after it went down, after
/// a check at the deploy (stay-down A/B, job v2-kernel-dst-burndown-20261202T122026Z-49092).
fn others_up(run: &Run, kept: u64) -> Option<String> {
    let world = run.sim.world();
    let up: Vec<u64> = world
        .nodes()
        .iter()
        .map(NodeView::id)
        .filter(|node| *node != kept)
        .collect();
    (!up.is_empty()).then(|| format!("nothing tested: nodes {up:?} are up besides node {kept}, and were to stay down"))
}
