//! A node settles what an older life of it left by loading each actor that life named once, and answers once each is
//! stored in its own life (S-EVOLVE-03: a deploy's answer waits on the older life, and no longer than that). On
//! a production node, 30 November, every Arni Ops request timed out from 03:35Z: the node's look at the older life listed the
//! app's 14,506 stored actors and loaded each one `temper_host::pointers::Standing::Older`, and an actor left the look's
//! set only once it read `Stored` or `Clean`. `temperd_execution::facts::standing` read `Older` for any actor the node
//! did not hold in memory at that moment, though an actor put out idle or to make room keeps its owner record naming
//! the node's own life. A pass over the set took about 20 minutes, longer than the 5 minutes an idle actor is kept, so
//! each actor was put out before the look came back to it, read `Older` again and was loaded again, about 700 loads a
//! minute that filled the node's load queue, and the set never emptied, so the deploy's answer never came.
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then stop (`Sim::quiet`). The tenant's person makes an app and deploys its first version, and
//! starts `RECORDS` counters, each at the front of the node holding the app's control actor alone, asked again there
//! under its key until it is told an end (`to_an_end` at that node), so every counter is that node's, as on a production node
//! every actor is its one node's: a node's look at its older life settles only actors its own older life names, and a
//! counter of another node is no older life of it. The nodes die and boot under a file table of `OPEN_FILES`
//! (`Sim::restart_holding_open_files`), which holds `LOADED` actors at once. Each counter's owner record then names
//! that node's older life at the epoch `before` it reads. Two leases later the person deploys a second
//! version, and its answer leaves the node asked to settle the older life. Time then passes and the run is judged at
//! every transition (`Settling`) on the store, as the node itself reads it:
//!
//! - No counter is claimed again once its own life has stored it: a snapshot under an epoch past `before` and below the
//!   one its owner record names now is a second load after the first was stored.
//! - When the node's barrier row passes the deploy, each counter's owner record names that node, at an epoch past
//!   `before` (the older life's records were each loaded: an older or another life's claim never reads stored), and a
//!   snapshot is listed under that very epoch (a snapshot under an older epoch, or none yet, is not stored).
//! - The barrier passes the deploy within `ANSWER_WITHIN_MS`, and the deploy asked again then says
//!   `nodes_confirmed: true`.
//!
//! One written step, for a claim of this life whose first snapshot is not stored yet: the first counter's uploads of a
//! snapshot stay on their way (its puts under its bucket prefix, as `Sim::pending_store_ops` lists them, held back as
//! schedules.rs holds an upload) until every other counter is stored in the node's life and `HOLD_PAST_MS` more has
//! passed. Meanwhile time passes a tick at a time with the store's work held, and the store's work is done between
//! ticks a step at a time with that counter's upload held. The older life's snapshot of it, under an older epoch, is
//! no snapshot of this life's claim, so the barrier must not pass while the upload is held.
//!
//! Why it has no seeded faults (its rows in checks/dst-guards/fault-free.txt name S-EVOLVE-03): the restart under a
//! small file table is the fault it places, as the older life's scenario places it, and under the seed's faults a crash
//! starts yet another life, whose loads are a new life's and no second load of this one.
//!
//! check = "a_node_loads_each_actor_of_its_older_life_once"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use std::collections::BTreeMap;

use temper_api::ApiAnswer;
use temper_host::pointers::board_key;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::NodeRow;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::scope::mint_running;
use temper_sim::{Event, Failure, IoId, NodeView, Scenario, Schedule, Sim, Step, StoreKind, World};

use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Judge, Run, person_of};

/// The first version's text, which the second edits by a comment alone, so it serves the same IR under a new bundle.
const HELD_FIRST: &str = include_str!("../suite/apps/held-first.qnt");
const FIRST_LINE: &str = "// The first version of a person's own app";
const SECOND_LINE: &str = "// The second version of a person's own app, over the first";
/// The files each node may hold open after the restart: `LOADED` actors' at 8 files each
/// (`temperd_storage::FILES_PER_LOADED_ACTOR`).
const OPEN_FILES: u64 = 128;
/// The actors a node keeps loaded under `OPEN_FILES` (`temperd_execution::Config::of_a_node_holding`).
const LOADED: usize = 16;
/// Six times what a node keeps loaded, as a production node's app held about twice what it kept: each actor the look loads is put
/// out to make room before the look comes back to it.
const RECORDS: usize = 96;
/// How long the barrier has to pass the deploy once its answer was asked, on the run's clock: a caller asks a deploy's
/// answer for about this long (the older life's scenario's window is 40 s for the swap alone); loading 96 actors 16 at
/// a time once each takes a few seconds of it.
const ANSWER_WITHIN_MS: u64 = 120_000;
/// How long time passes between looks at whether the barrier passed.
const LOOK_EVERY_MS: u64 = 2_000;
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;
/// How long the held upload stays held once every other counter is stored: five looks at the older life, each a
/// `POINTER_ASK_AGAIN` (1 s) after the last ended, so a look that took the held counter for stored has answered.
const HOLD_PAST_MS: u64 = 5_000;
/// How much time a tick of the held phase passes, with the store's work held: the simulator's own tick.
const HELD_TICK_MS: u64 = 1_000;

pub fn a_node_loads_each_actor_of_its_older_life_once(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = settled(&mut run).err();
    run.ended(failure)
}

fn settled(run: &mut Run) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let (first, second) = versions().map_err(|why| failed(run, why))?;
    for version in [&first, &second] {
        run.judge.apps.push((version.hash.clone(), version.app.clone()));
    }
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let app = to_an_end(
        run,
        None,
        &person,
        ("/apps", "older-once-app"),
        r#"{"readable_name":"older-once"}"#,
    )?;
    let Some(app_id) = app
        .as_ref()
        .filter(|app| front::done(app))
        .and_then(|app| front::said(app, "app"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: its app was told {}", told(app.as_ref())),
        ));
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
    let bundles = format!("/apps/{app_id}/bundles");
    apps::admit(&run.front.store, &place.actor(""), &first);
    let deployed = to_an_end(run, None, &person, (&bundles, "older-once-first"), &first.written)?;
    if !deployed.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("nothing tested: its first deploy was told {}", told(deployed.as_ref())),
        ));
    }
    run.judge.served.push((place.control(), first.hash.clone()));
    let every = run.swarm.nodes.clone();
    let holder = run.sim.world().owner(&place.control()).and_then(|(node, _)| node);
    let Some(kept) = holder.or_else(|| every.first().copied()) else {
        return Err(failed(run, "nothing tested: the run has no node".to_owned()));
    };
    let mut records = Vec::new();
    for at in 0..RECORDS {
        let path = apps::move_path(&app_id, "Counter", &format!("once-{at}"), "start");
        let started = to_an_end(
            run,
            Some(kept),
            &person,
            (&path, &format!("once-start-{at}")),
            r#"{"from_count":0}"#,
        )?;
        if started.as_ref().is_some_and(front::done) {
            records.push(place.record("Counter", &format!("once-{at}")));
        }
    }
    if records.len() <= LOADED {
        let said = format!(
            "nothing tested: {} counters started, no more than the {LOADED} kept",
            records.len()
        );
        return Err(failed(run, said));
    }

    run.sim.restart_holding_open_files(OPEN_FILES, &mut run.judge)?;
    let lease_ms = run.sim.lease_ms();
    let owners: Vec<(String, Option<(Option<u64>, u64)>)> = {
        let world = run.sim.world();
        records
            .iter()
            .map(|record| (record.clone(), world.owner(record)))
            .collect()
    };
    if let Some((record, owner)) = owners
        .iter()
        .find(|(_, owner)| owner.is_none_or(|(node, _)| node != Some(kept)))
    {
        let said = format!("nothing tested: {record}'s owner record names {owner:?}, not the one node {kept}");
        return Err(failed(run, said));
    }
    let before: BTreeMap<String, u64> = owners
        .into_iter()
        .filter_map(|(record, owner)| Some((record, owner?.1)))
        .collect();
    let Some(held) = records.first().cloned() else {
        return Err(failed(run, "nothing tested: no counter started".to_owned()));
    };
    let held_prefix = Sim::<PlatformMachine>::bucket_prefix(&held);
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;

    apps::admit(&run.front.store, &place.actor(""), &second);
    let key = "older-once-second";
    let answer = to_an_end(run, None, &person, (&bundles, key), &second.written)?;
    let Some(position) = answer
        .as_ref()
        .filter(|answer| front::done(answer))
        .and_then(|a| front::number(a, "position"))
    else {
        return Err(failed(
            run,
            format!("nothing tested: its second deploy was told {}", told(answer.as_ref())),
        ));
    };
    run.judge.served.push((place.control(), second.hash.clone()));
    let barrier = mint_running(&place.control())
        .ok()
        .and_then(|running| board_key(&running, NodeRow::Barrier));
    let Some(barrier) = barrier else {
        return Err(failed(
            run,
            "the app's control actor has no barrier row's key".to_owned(),
        ));
    };
    let asked_ms = run.sim.world().elapsed_ms();
    let mut settling = Settling {
        judge: &mut run.judge,
        node: kept,
        barrier,
        position,
        before,
        passed: None,
    };
    if let Err(why) = settling.judged(&run.sim.world()) {
        return Err(failed(run, why));
    }
    let mut rest_stored_ms: Option<u64> = None;
    while settling.passed.is_none() {
        let now_ms = run.sim.world().elapsed_ms();
        let waited_ms = now_ms.saturating_sub(asked_ms);
        if waited_ms >= ANSWER_WITHIN_MS {
            let said = format!(
                "the node's barrier did not pass its deploy at {position} within {ANSWER_WITHIN_MS} ms of its answer \
                 being asked; {}. S-EVOLVE-03: the deploy's answer waits on the older life, and no longer",
                settling.left(&run.sim.world())
            );
            return Err(failed(run, said));
        }
        if rest_stored_ms.is_some_and(|at| now_ms >= at.saturating_add(HOLD_PAST_MS)) {
            run.sim.pass(LOOK_EVERY_MS, &every, &mut settling)?;
            continue;
        }
        // The store's work, a step at a time with no time passing, all but the held counter's snapshot uploads.
        loop {
            let uploads: Vec<IoId> = run
                .sim
                .pending_store_ops()
                .into_iter()
                .filter(|op| {
                    op.kind == StoreKind::Put && op.key.starts_with(&held_prefix) && op.key.ends_with(".snapshot")
                })
                .map(|op| op.id)
                .collect();
            let at = run.sim.world().transition();
            let allowed = |step: &Step| !matches!(step, Step::Apply(id) if uploads.contains(id));
            if !run.sim.drive(&mut settling, allowed, |world| world.transition() > at)? {
                break;
            }
        }
        run.sim.pass_where(
            HELD_TICK_MS,
            |step| !matches!(step, Step::Apply(_)),
            &every,
            &mut settling,
        )?;
        if rest_stored_ms.is_none() && settling.stored_but(&run.sim.world(), &held) {
            rest_stored_ms = Some(run.sim.world().elapsed_ms());
        }
    }
    let again = to_an_end(run, None, &person, (&bundles, key), &second.written)?;
    if !again
        .as_ref()
        .is_some_and(|again| told(Some(again)).contains(r#""nodes_confirmed":true"#))
    {
        let said = format!(
            "the barrier passed, and its deploy asked again was told {}",
            told(again.as_ref())
        );
        return Err(failed(run, said));
    }
    Ok(())
}

/// The suite's judge, and at every transition what this scenario holds the node's settling to (its head).
struct Settling<'a> {
    judge: &'a mut Judge,
    node: u64,
    barrier: Vec<u8>,
    position: u64,
    /// Each counter, and the epoch its owner record named when the older life ended.
    before: BTreeMap<String, u64>,
    /// The transition at which the barrier was first seen past the deploy.
    passed: Option<usize>,
}

impl Settling<'_> {
    fn judged(&mut self, world: &World<'_>) -> Result<(), String> {
        for (record, before) in &self.before {
            let now = world.owner(record).map_or(0, |(_, epoch)| epoch);
            let files = world.stored_files(record);
            if let Some(file) = files
                .iter()
                .find(|file| file.snapshot && file.epoch > *before && file.epoch < now)
            {
                return Err(format!(
                    "{record} was claimed again at epoch {now}, after its own life stored it at epoch {} (the older \
                     life's was {before}): the look loaded an actor it had already settled",
                    file.epoch
                ));
            }
        }
        if self.passed.is_some() || !self.barrier_passed(world) {
            return Ok(());
        }
        self.passed = Some(world.transition());
        for (record, before) in &self.before {
            let owner = world.owner(record);
            let stored = owner.is_some_and(|(holder, epoch)| {
                holder == Some(self.node)
                    && epoch > *before
                    && world
                        .stored_files(record)
                        .iter()
                        .any(|file| file.snapshot && file.epoch == epoch)
            });
            if !stored {
                return Err(format!(
                    "the node's barrier passed its deploy at {} while {record} was not stored in its life: its owner \
                     record names {owner:?} (the older life's epoch was {before}), and its snapshots are at epochs {:?}",
                    self.position,
                    world
                        .stored_files(record)
                        .iter()
                        .filter(|file| file.snapshot)
                        .map(|file| file.epoch)
                        .collect::<Vec<_>>()
                ));
            }
        }
        Ok(())
    }

    fn barrier_passed(&self, world: &World<'_>) -> bool {
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .filter(|view| view.id() == self.node)
            .flat_map(NodeView::board);
        rows.filter(|(key, _)| *key == self.barrier).any(|(_, value)| {
            <[u8; 8]>::try_from(value.as_slice()).is_ok_and(|at| u64::from_be_bytes(at) >= self.position)
        })
    }

    /// Whether every counter but this one is stored in the node's life, by the store.
    fn stored_but(&self, world: &World<'_>, held: &str) -> bool {
        self.before
            .iter()
            .filter(|(record, _)| *record != held)
            .all(|(record, before)| {
                world.owner(record).is_some_and(|(holder, epoch)| {
                    holder == Some(self.node)
                        && epoch > *before
                        && world
                            .stored_files(record)
                            .iter()
                            .any(|file| file.snapshot && file.epoch == epoch)
                })
            })
    }

    /// The counters not yet stored in the node's life, by the store, for a failure to say.
    fn left(&self, world: &World<'_>) -> String {
        let left = self.before.iter().filter(|(record, before)| {
            let Some((_, epoch)) = world.owner(record) else {
                return true;
            };
            epoch <= **before
                || !world
                    .stored_files(record)
                    .iter()
                    .any(|file| file.snapshot && file.epoch == epoch)
        });
        let left: Vec<String> = left
            .map(|(record, before)| {
                let serving: Vec<(String, u64)> = world
                    .nodes()
                    .iter()
                    .flat_map(|view| view.serving())
                    .filter(|(actor, _)| actor == record)
                    .collect();
                format!(
                    "{record}: before {before}, owner {:?}, files {:?}, serving {serving:?}",
                    world.owner(record),
                    world.stored_files(record)
                )
            })
            .collect();
        format!(
            "{} of {} counters not stored in its life: {}",
            left.len(),
            self.before.len(),
            left.join("; ")
        )
    }
}

impl Scenario for Settling<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<temper_sim::Request> {
        self.judge.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.judge.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.judge.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.judge.across_nodes(world)?;
        self.judged(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.judge.done(world)
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<temper_sim::Request> {
        self.judge.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.judge.installing(world)
    }
}

/// The first version, and the second over it, edited by a comment, its verdict compared with the first's.
fn versions() -> Result<(Loaded, Loaded), String> {
    let first = apps::held_first()?;
    let mut second = apps::edited(("held-first.qnt", HELD_FIRST, &first), |text| {
        text.contains(FIRST_LINE)
            .then(|| text.replacen(FIRST_LINE, SECOND_LINE, 1))
    })?;
    let mut record = VerdictRecord::read(&second.journaled.1).ok_or("the second version's verdict is no record")?;
    record.compared_with = Some(first.hash.clone());
    let text = record
        .text()
        .map_err(|why| format!("the second version's verdict has no text: {why:?}"))?;
    second.journaled = (record.key.file_name(), text);
    Ok((first, second))
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// A POST of this body at this path, signed as this person, under this key, asked again a lease later while no try was
/// told an end, at most `ASKS` times: the first end it was told. With a node, every try is once at that node's front,
/// so a counter started there is that node's and no try that went round lands it on another.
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
            run.at_a_front(To::Any, None, Box::new(signed))?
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
