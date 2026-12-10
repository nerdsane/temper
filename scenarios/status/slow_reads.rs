//! A new version of an app is live and taking writes within `WRITE_WITHIN_MS` (1 s) of its deploy's Committed, while the
//! node's store is slow and a restarted node's fence for its older life still stands (S-EVOLVE-03: a node serves
//! a deploy once it has read the pointer, and only the deploy's answer waits on the older life; Rita's bar, Steerflow cue
//! a Forum post: "taking minutes or hours to update Arni Ops when it should be less than 1s"). On a production node, 1
//! December 2026, Arni Ops' deploy at 03:06:50Z was answered 200 and never served: writes built under it got 503 "this
//! node serves an older deploy" until the node was rolled back at 03:18:55Z, and on the kernel it went back to, Axia's
//! and Arni Ops' deploys waited the same way (t-v2-deploy-accepted-never-served). One R2 request there takes about
//! 120 ms (83 to 257 ms), but a node's read of its store waits behind its loads, and a turn at the node's pointers read
//! up to 32 actors' standings for the look, two requests each, before it handed out any ask or swap: one turn took 152
//! s, and a deploy waits on three turns (the ask, its reply, the swap).
//!
//! The run's first tenant installs the suite's apps and a person's own (held-first.qnt's counter, its first version)
//! through the front, by the storm's own setup with the seed's faults held (decision 207). Then the schedule's own setup,
//! its faults still held and only its written moves (`Run::start_set_up_with_its_own_before_the_faults`, focus's ruling
//! on 207): every store request a node makes is made slow (`Sim::slow_store_requests`: a drawn trip of 83 to 257 ms
//! each, and one more for each request its node already has out, which it waits behind), and the person starts
//! `RECORDS` counters and a warm one, within `SET_UP_WITHIN_MS` or the setup failed. The faults begin. The nodes restart
//! under a file table of `OPEN_FILES` (`Sim::restart_holding_open_files`), far fewer than the `RECORDS` counters, and two
//! leases pass, so no older life's lease still stands; each node's fence for its older life
//! (`temper_ir::limits::older_life_uploads_land_within_ms`, 240 s from its life's start) still does. No node looks at
//! any actor an older life held (Rita's cue a Forum post, t-v2-evolve-never-scans-actors), so no load to read
//! fills its places.
//!
//! Then `DEPLOYS` versions, each over the one before, each under the seed's faults. Before each, a counter the run keeps
//! warm is bumped to an end, so the write after it measures the deploy and not that actor's own load. Each deploy is
//! asked under its key until it is answered at a position (Committed), and from then the warm counter is bumped, each try
//! under a key of its own, a `TRY_EVERY_MS` apart, until a bump is done: a move the front builds under the deploy it read,
//! which a node that has not adopted that deploy refuses with 503 (`BEHIND_ITS_REQUEST`). Committed to that bump's end is
//! the deploy's time to serve, on the run's clock. It holds each deploy to `WRITE_WITHIN_MS` unless, between its
//! Committed and its write's end, a node restarted or the seed crashed, lost or cut off a node (`EXCLUDED`): those
//! keep a request from its end for longer than a second, so such a deploy is held only to being
//! served within `SERVED_WITHIN_MS`. Then the faults stop (`Sim::quiet`) and one more version is deployed and held to
//! `WRITE_WITHIN_MS` the same way, so every seed measures at least one deploy, and each seed says on stderr how many it
//! measured and excluded and each one's time (`note:`), with what each node's pointer turns did meanwhile, so an
//! exclusion can't hide a red. If a deploy is not answered at a position, the warm counter's bump before it is not
//! done, or at version 1's Committed no node's fence for its older life stands or no slow trip was taken, it says "nothing
//! tested", naming what is missing, and fails.
//!
//! Why its last deploy has no seeded faults (its rows in checks/dst-guards/fault-free.txt name S-EVOLVE-03): the deploys
//! before it are held under the seed's faults, and one deploy after them with none means no seed's faults can exclude
//! every deploy it makes.
//!
//! check = "a_new_version_takes_writes_within_a_second_while_its_store_is_slow"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_api::ApiAnswer;
use temper_ir::verdict_record::VerdictRecord;
use temper_sim::{Failure, FaultKind};

use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The first version's text, which each later one edits by a comment alone, so each serves the same IR under a bundle
/// of its own.
const HELD_FIRST: &str = include_str!("../suite/apps/held-first.qnt");
/// The line of the first version's text each later version changes.
const FIRST_LINE: &str = "// The first version of a person's own app";
/// The files each node's process may hold open after the restart: 16 actors' at the 8 files each the vendored storage
/// holds at most (`temperd_storage::FILES_PER_LOADED_ACTOR`).
const OPEN_FILES: u64 = 128;
/// The counters the person starts before the restart: six times the 16 a node keeps loaded under `OPEN_FILES`.
const RECORDS: usize = 96;
/// The name the storm installs the person's app under.
const APP_NAME: &str = "slow-store";
/// The counter the run keeps warm, whose bumps measure each deploy.
const WARM: &str = "warm";
/// How long the held setup may take on the run's clock: 97 starts, each a few store requests of at most 257 ms one
/// after another, take about 2 minutes at the slowest; past 10 the setup is stuck, and fails as a setup.
const SET_UP_WITHIN_MS: u64 = 600_000;
/// The versions deployed under the seed's faults, each over the one before.
const DEPLOYS: usize = 3;
/// How long after a deploy's Committed a write built under it is to be done: Rita's bar.
const WRITE_WITHIN_MS: u64 = 1_000;
/// How long after its Committed a deploy whose window a node's restart or a cut excluded is still to be served.
const SERVED_WITHIN_MS: u64 = 40_000;
/// How long the run waits between two tries of the write, on the run's clock.
const TRY_EVERY_MS: u64 = 10;
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;
/// The kinds of fault that can keep any request from its end for longer than a second, which exclude a deploy whose
/// window they landed in from `WRITE_WITHIN_MS`, as a node's restart does.
///
/// Only a node's crash or its cut from the others is here, as its restart is (`excluded_by`): a crashed process is gone
/// until it boots again, and a lost or cut-off node is reached again only once its cut ends. Every other fault, a lost
/// answer, a stall, a takeover or a slow trip, is part of the time a deploy takes to serve, and a deploy that took over a
/// second under it fails.
const EXCLUDED: [FaultKind; 5] = [
    FaultKind::CrashRestart,
    FaultKind::CrashInCommit,
    FaultKind::CrashBetweenWrites,
    FaultKind::NodeLost,
    FaultKind::Partition,
];

pub fn a_new_version_takes_writes_within_a_second_while_its_store_is_slow(seed: u64) -> Ending {
    let mut versions = match versions(DEPLOYS.saturating_add(2)) {
        Ok(versions) => versions,
        Err(why) => return Ending::failed(String::new(), why),
    };
    // The first version is installed by the storm's own setup, as a written schedule's apps are (decision 207).
    let first = versions.remove(0);
    let started = Run::start_set_up_with_its_own_before_the_faults(seed, vec![(APP_NAME, first)], set_up);
    let (mut run, owned) = match started {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let failure = served(&mut run, &owned, &versions).err();
    run.ended(failure)
}

/// A person and their app: who signs, the app's id and place, its bundles' path.
struct Owned {
    person: (Issuer, String),
    app_id: String,
    place: Place,
    bundles: String,
}

/// How one deploy went: its version, how long from Committed to its write's end, and what excluded it.
struct Served {
    version: usize,
    took_ms: u64,
    excluded: Vec<String>,
    /// Each try before the one done: when it ended after Committed, and what it was told.
    tries: Vec<String>,
}

/// The schedule's own setup, with the faults held and the store already slow (focus's ruling on decision 207): the
/// `RECORDS` counters and the warm one started in the app the storm installed, each by one held move
/// (`Run::a_held_setup_move`), within `SET_UP_WITHIN_MS` of the run's clock, or the setup failed.
fn set_up(run: &mut Run) -> Result<Owned, Failure> {
    run.sim.slow_store_requests();
    let owned = owned(run)?;
    let from_ms = run.sim.world().elapsed_ms();
    let mut told_else: BTreeMap<String, usize> = BTreeMap::new();
    let ids = (0..RECORDS).map(|at| format!("older-{at}")).chain([WARM.to_owned()]);
    for id in ids {
        let path = apps::move_path(&owned.app_id, "Counter", &id, "start");
        let answer = run.a_held_setup_move(&owned.person, (&path, &format!("{id}-start")), r#"{"from_count":0}"#)?;
        if !answer.as_ref().is_some_and(front::done) {
            let said = answer
                .as_ref()
                .map_or_else(|| "nothing".to_owned(), |answer| answer.status.to_string());
            let count = told_else.entry(format!("{id}: {said}")).or_default();
            *count = count.saturating_add(1);
        }
        let took_ms = run.sim.world().elapsed_ms().saturating_sub(from_ms);
        if took_ms > SET_UP_WITHIN_MS {
            return Err(failed(
                run,
                format!(
                    "the setup failed, with the faults held: its counters took {took_ms} ms, past {SET_UP_WITHIN_MS}"
                ),
            ));
        }
    }
    if !told_else.is_empty() {
        return Err(failed(
            run,
            format!(
                "the setup failed, with the faults held: counters not started: {told_else:?}; {}",
                seen(run)
            ),
        ));
    }
    Ok(owned)
}

fn served(run: &mut Run, owned: &Owned, versions: &[Loaded]) -> Result<(), Failure> {
    run.sim.restart_holding_open_files(OPEN_FILES, &mut run.judge)?;
    run.sim.log_pointer_turns();
    let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;
    eprintln!("note: before the deploys: {}", seen(run));

    let mut each: Vec<Served> = Vec::new();
    for (at, version) in (1..).zip(versions) {
        let quiet = at == versions.len();
        if quiet {
            run.sim.quiet(&mut run.judge)?;
        }
        let one = deploy_and_write(run, owned, (at, version))?;
        let late = one.took_ms >= WRITE_WITHIN_MS && (quiet || one.excluded.is_empty());
        each.push(one);
        if late {
            return Err(failed(
                run,
                format!(
                    "a new version did not take a write within {WRITE_WITHIN_MS} ms of its deploy's Committed: {}; {}. \
                     S-EVOLVE-03 and Rita's bar: nothing between a deploy's Committed and its serving waits on a read of \
                     the store or the older life",
                    said_of(&each),
                    seen(run)
                ),
            ));
        }
    }
    eprintln!("note: seed {}: {}", run.swarm.seed, said_of(&each));
    Ok(())
}

/// What each deploy took, and how many were measured and excluded.
fn said_of(each: &[Served]) -> String {
    let excluded = each.iter().filter(|one| !one.excluded.is_empty()).count();
    let times: Vec<String> = each
        .iter()
        .map(|one| {
            let why = if one.excluded.is_empty() {
                String::new()
            } else {
                format!(" (excluded: {})", one.excluded.join(","))
            };
            let tries = one.tries.join(" ");
            format!(
                "version {} served {} ms after Committed{why}, after [{tries}]",
                one.version, one.took_ms
            )
        })
        .collect();
    format!(
        "{} deploys measured, {excluded} excluded: {}",
        each.len().saturating_sub(excluded),
        times.join("; ")
    )
}

/// The person's app, as the storm's setup installed it in the first tenant it made: its first person, its id and place.
fn owned(run: &mut Run) -> Result<Owned, Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(
            run,
            "the setup failed: the storm installed no slow-store app".to_owned(),
        ));
    };
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run
        .made
        .iter()
        .find(|made| hex(&made.tenant) == Some(place.tenant))
        .cloned();
    let app_id = made
        .as_ref()
        .and_then(|made| made.apps.iter().find(|(_, id)| hex(id) == Some(place.app)))
        .map(|(_, id)| id.clone());
    let (Some(made), Some(app_id)) = (made, app_id) else {
        return Err(failed(
            run,
            "the setup failed: no made tenant holds the slow-store app".to_owned(),
        ));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let bundles = format!("/apps/{app_id}/bundles");
    Ok(Owned {
        person,
        app_id,
        place,
        bundles,
    })
}

/// This version deployed through the front and answered at a position: that position.
fn deployed(run: &mut Run, owned: &Owned, version: &Loaded, at: usize) -> Result<u64, Failure> {
    // The invariants judge each commit by the table of the bundle it was decided under, as the storm's loaded apps.
    run.judge.apps.push((version.hash.clone(), version.app.clone()));
    apps::admit(&run.front.store, &owned.place.actor(""), version);
    let key = format!("slow-store-version-{at}");
    let answer = to_an_end(run, &owned.person, (&owned.bundles, &key), &version.written)?;
    let position = answer
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|answer| front::number(answer, "position"));
    let Some(position) = position else {
        return Err(failed(
            run,
            format!(
                "nothing tested: version {at}'s deploy was told {}",
                told(answer.as_ref())
            ),
        ));
    };
    run.judge.served.retain(|(served, _)| *served != owned.place.control());
    run.judge.served.push((owned.place.control(), version.hash.clone()));
    Ok(position)
}

/// The warm counter bumped to an end, then this version deployed, then the warm counter bumped a `TRY_EVERY_MS` apart
/// until a bump is done: how long that took from the deploy's Committed, and what in that window excludes it.
fn deploy_and_write(run: &mut Run, owned: &Owned, (at, version): (usize, &Loaded)) -> Result<Served, Failure> {
    let path = apps::move_path(&owned.app_id, "Counter", "warm", "bump");
    let before = to_an_end(
        run,
        &owned.person,
        (&path, &format!("warm-before-{at}")),
        r#"{"amount":1}"#,
    )?;
    if !before.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "nothing tested: the warm counter's bump before version {at} was told {}",
                told(before.as_ref())
            ),
        ));
    }
    let _before = run.sim.pointer_turns_said();
    let position = deployed(run, owned, version, at)?;
    // The first deploy finds what it is to be tested under: a node's fence for its older life standing, and the store's
    // slow trips taken.
    let fences = run.sim.older_lives_on_each_node();
    let fenced = fences
        .iter()
        .any(|(_, apps)| apps.iter().any(|(_, life)| life.left_ms > 0));
    let trips = run.sim.slow_store_trips();
    if at == 1 && (!fenced || trips == 0) {
        return Err(failed(
            run,
            format!(
                "nothing tested: version 1's deploy found no node's fence for its older life standing ({fences:?}) or \
                 no slow trip to the store taken ({trips})"
            ),
        ));
    }
    let (from_ms, boots, fired) = (run.sim.world().elapsed_ms(), boots(run), run.sim.fired());
    eprintln!(
        "note: version {at} Committed at {position}, {from_ms} ms into the run: {}",
        seen(run)
    );
    let every = run.swarm.nodes.clone();
    let mut last: Option<ApiAnswer> = None;
    let mut tries: Vec<String> = Vec::new();
    let mut tried: u64 = 0;
    loop {
        let key = format!("warm-after-{at}-{tried}");
        let answer = once(run, &owned.person, (&path, &key), r#"{"amount":1}"#)?;
        let took_ms = run.sim.world().elapsed_ms().saturating_sub(from_ms);
        if answer.as_ref().is_some_and(front::done) {
            let excluded = excluded_by(run, &boots, &fired);
            for line in run.sim.pointer_turns_said() {
                eprintln!("note: version {at}: {line}");
            }
            return Ok(Served {
                version: at,
                took_ms,
                excluded,
                tries,
            });
        }
        let status = answer
            .as_ref()
            .map_or_else(|| "none".to_owned(), |answer| answer.status.to_string());
        tries.push(format!("{took_ms}:{status}"));
        last = answer.or(last);
        if took_ms >= SERVED_WITHIN_MS {
            return Err(failed(
                run,
                format!(
                    "version {at}, Committed at {position}, took no write within {SERVED_WITHIN_MS} ms ({tried} tries, \
                     the last told {}); {}",
                    told(last.as_ref()),
                    seen(run)
                ),
            ));
        }
        run.sim.pass(TRY_EVERY_MS, &every, &mut run.judge)?;
        tried = tried.saturating_add(1);
    }
}

/// Each node's processes so far.
fn boots(run: &Run) -> BTreeMap<u64, u64> {
    run.sim
        .world()
        .nodes()
        .iter()
        .map(|view| (view.id(), view.boots()))
        .collect()
}

/// What, since these boots and these faults, keeps a request from its end for more than a second: a node restarted, or
/// an `EXCLUDED` fault landed.
fn excluded_by(run: &Run, boots_then: &BTreeMap<u64, u64>, fired_then: &BTreeMap<FaultKind, u64>) -> Vec<String> {
    let mut why: Vec<String> = boots(run)
        .into_iter()
        .filter(|(node, boots)| boots_then.get(node).is_none_or(|then| then < boots))
        .map(|(node, _)| format!("node {node} restarted"))
        .collect();
    for (kind, count) in run.sim.fired() {
        if EXCLUDED.contains(&kind) && fired_then.get(&kind).copied().unwrap_or(0) < count {
            why.push(format!("{kind:?}"));
        }
    }
    why
}

/// `count` versions: the first, and each after it the first's text edited by a comment of its own, its verdict the
/// first's own on its new bundle, compared with the version before it as admission compares a version with the one it
/// replaces.
fn versions(count: usize) -> Result<Vec<Loaded>, String> {
    let first = apps::held_first()?;
    let mut all = vec![apps::held_first()?];
    for at in 1..count {
        let line = format!("// Version {at} of a person's own app, over the one before");
        let mut next = apps::edited(("held-first.qnt", HELD_FIRST, &first), |text| {
            text.contains(FIRST_LINE).then(|| text.replacen(FIRST_LINE, &line, 1))
        })?;
        let mut record = VerdictRecord::read(&next.journaled.1).ok_or("a version's verdict is no record")?;
        record.compared_with = all.last().map(|before| before.hash.clone());
        let text = record
            .text()
            .map_err(|why| format!("a version's verdict has no text: {why:?}"))?;
        next.journaled = (record.key.file_name(), text);
        all.push(next);
    }
    Ok(all)
}

/// What a reader of the run sees of each node: how many actors it holds loaded, and its board's kinds of rows.
fn seen(run: &Run) -> String {
    let loaded = run.sim.loaded_on_each_node();
    let world = run.sim.world();
    let each: Vec<String> = world
        .nodes()
        .iter()
        .map(|view| {
            let rows: Vec<String> = view
                .board()
                .into_iter()
                .map(|(key, _)| String::from_utf8_lossy(&key).chars().take(7).collect())
                .collect();
            let held = loaded.iter().find(|(on, _)| *on == view.id()).map(|(_, held)| *held);
            format!(
                "node {} (boot {}): loaded {held:?}, board {rows:?}",
                view.id(),
                view.boots()
            )
        })
        .collect();
    each.join("; ")
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// A POST of this body at this path, signed as this person, under this key, once, by the client's tries: its answer.
fn once(
    run: &mut Run,
    (issuer, subject): &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    let (issuer, subject) = (issuer.clone(), subject.clone());
    let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
    let signed = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::post(&path, &key, Some(&credential), &body)
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}

/// A POST asked again a lease later while no try was told an end, at most `ASKS` times: the first end it was told.
fn to_an_end(
    run: &mut Run,
    person: &(Issuer, String),
    (path, key): (&str, &str),
    body: &str,
) -> Result<Option<ApiAnswer>, Failure> {
    for at in 0..ASKS {
        if at > 0 {
            let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let answer = once(run, person, (path, key), body)?;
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
