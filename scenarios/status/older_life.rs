//! A node adopts a deploy while it still settles what an older life of it left (S-EVOLVE-03: a node serves a deploy
//! once it has read the pointer; the barrier's answer, not the swap, waits on the older life). On a production node, a deploy of
//! app 3eb1cf23 was committed by its control actor at control position 40, and the node never adopted it: its pointer
//! row stayed at 35 and the deploy's answer said `nodes_confirmed: false`, with nothing logged. The node had crashed and
//! booted about 27 minutes before. The app had about 24,000 stored actors, and the node keeps at most 7,936 loaded.
//!
//! The hypothesis, from the code and not yet seen: after a restart, every actor not touched since is the older life's
//! (`temper_host::pointers::Standing::Older`). A deploy's answer (`ControlRequest::AnswerOf`) that finds the barrier not
//! passed leaves a `counts:` row, and the node's one pointer thread then lists every stored actor of the app and loads
//! each the older life names (`Pointers::settle_older_life`), all ahead of that turn's ask for the pointer, since its
//! work runs in order and `counts:` sorts before `wants:`. More loads than the node keeps loaded put out and load again,
//! the control actor among them, so the ask for the pointer waits behind them or runs out (`Node::ask`'s
//! `ASK_WITHIN_MS`), and each later answer asked starts the settling again while it is unsettled. The module's own
//! promise is that the swap never waits on the older life; only the answer does.
//!
//! The run's first tenant installs the suite's apps through the front, by the storm's own setup with the seed's faults
//! held, and the faults then stop at once (`Sim::quiet`): what is under test is a node's own work after its restart,
//! with no fault but the restart. The tenant's person makes an app of their own, deploys its first version (the
//! counter whose people may propose and deploy, held-first.qnt), and starts `RECORDS` counters through the front. Every
//! node then dies and boots under a file table of `OPEN_FILES` (`Sim::restart_holding_open_files`), which holds
//! `LOADED` actors loaded at once, far fewer than the app's records, as a production node held a third of its app's, and every
//! node but the one holding the app's control actor goes down and stays down, so the run is one node, as a production node is
//! (the suite's swarm draws three to five, and on five the control actor moved to a node with no older life and was
//! adopted there). Two leases later, so no older life's lease still stands, the person deploys a second version over the first through the front,
//! and asks the deploy again under its key every `ASK_EVERY_MS`, as a caller waiting for `nodes_confirmed` does, which
//! asks the control actor for the deploy's answer each time.
//!
//! It holds the run to what its caller sees: within `ADOPT_WITHIN_MS` of the deploy's first answer, the app's status
//! (`GET /status/<app>`, as the platform reads it at any front) says it is adopted through the deploy's position.
//! `adopted_through` is the least of what each node holding any of the app's actors has adopted (its pointer row,
//! temper_kernel::status), so a node whose settling loads the app's records and never swaps holds it behind. With no
//! older life a node adopts within one turn of its pointers (a_status_wait_hears_its_apps_adoption's tail), so the bound
//! is the window a caller keeps asking the deploy's answer in, 40 s, which is eight hundred of those turns and forty
//! `POINTER_ASK_AGAIN`s: a swap that waited on no older life has had all of it. It judges the swap alone, whatever of the
//! settling is still left: the deploy's answer may still say `nodes_confirmed: false`. If the deploy is not answered at
//! a position, or the run never held more records than a node keeps loaded, it says "nothing tested" and fails. What
//! each node holds is said on stderr at each look (`note:`), and in the failure.
//!
//! Why it has no seeded faults (its row in checks/dst-guards/fault-free.txt names S-EVOLVE-03): the restart under a
//! small file table is the fault it places, as a_node_holds_more_records_than_its_open_files places it, and under the
//! seed's faults a crash or a cut legitimately keeps the control actor's reply from the node for longer than the bound.
//!
//! check = "a_node_adopts_a_deploy_while_it_settles_an_older_life"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! The fence a restarted node waits out before its first deploy answer (`temper_ir::limits::
//! older_life_uploads_land_within_ms`, 240 s from its life's start) holds that answer alone. Rita's bar (cue
//! a Forum post): a new version is live and taking writes within 1 s of its commit, and two of Arni Ops' outages
//! on 30 November were adoption waiting on the older life. Two checks share one run. Each sets up the same app and one
//! counter, kills every node and boots the control actor's alone, and two leases later,
//! well inside the fence, deploys the second version. The deploy's answer must say `nodes_confirmed: false`, so the
//! fence still stands; then, at once, one bump of the counter, an actor of the older life, is sent at a front. The bump
//! must be answered done under the deployed version's bundle, the app's status must say it is adopted through the
//! deploy's position, and the deploy asked again after both must still say `nodes_confirmed: false`: all of it came
//! while the fence stood. Past the fence, or a deploy not answered at a position, says "nothing tested" and fails.
//!
//! - `a_deploy_during_the_fence_takes_a_write_before_its_answer`: the bump within `ADOPT_WITHIN_MS` of the deploy's
//!   answer, the window the check above gives a swap, a sixth of the fence. A swap that waited on the fence fails it.
//! - `a_deploy_during_the_fence_takes_a_write_within_a_second`: Rita's bar, `LIVE_WITHIN_MS`. It is red at f40d61572d
//!   on most seeds and is so with no fence at all (scenarios/status/RED.md): a write sent as a deploy is answered takes
//!   up to about 5 s on any node, restarted or not, which is no wait on the older life.
//!
//! check = "a_deploy_during_the_fence_takes_a_write_before_its_answer"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"
//!
//! check = "a_deploy_during_the_fence_takes_a_write_within_a_second"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_host::pointers::board_key;
use temper_ir::limits::older_life_uploads_land_within_ms;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::NodeRow;
use temper_kernel::control::ControlReply;
use temper_kernel::scope::mint_running;
use temper_sim::{Failure, NodeView, Step};

use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The first version's text, which the second edits by a comment alone, so it serves the same IR under a new bundle.
const HELD_FIRST: &str = include_str!("../suite/apps/held-first.qnt");
/// The line of the first version's text the second changes.
const FIRST_LINE: &str = "// The first version of a person's own app";
/// What the second version says there instead.
const SECOND_LINE: &str = "// The second version of a person's own app, over the first";
/// The files each node's process may hold open after the restart: `LOADED` actors' at the 8 files each the vendored
/// storage holds at most (`temperd_storage::FILES_PER_LOADED_ACTOR`).
const OPEN_FILES: u64 = 128;
/// The actors a node keeps loaded under `OPEN_FILES` (`temperd_execution::Config::of_a_node_holding`).
const LOADED: usize = 16;
/// The counters the person starts before the restart: six times what a node keeps loaded, where a production node's app held
/// three times what it kept, so the settling's loads put out and load again over and over.
const RECORDS: usize = 96;
/// How often the caller asks its deploy again under its key, on the run's clock.
const ASK_EVERY_MS: u64 = 2_000;
/// How long after the deploy's first answer its node has to adopt it, on the run's clock: the window a caller keeps
/// asking the deploy's answer in.
const ADOPT_WITHIN_MS: u64 = 40_000;
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;
/// How long after a deploy's answer a write under it must be answered done, on the run's clock: Rita's bar (cue
/// a Forum post), a new version live and taking writes within 1 s of its commit.
const LIVE_WITHIN_MS: u64 = 1_000;
/// The counter the fence's scenario bumps.
const FENCE_COUNTER: &str = "fence-0";

pub fn a_node_adopts_a_deploy_while_it_settles_an_older_life(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = adopted(&mut run).err();
    run.ended(failure)
}

/// What the person's app is once its first version is deployed: who they are, its id, where it lives, its bundles' path,
/// and its two versions.
struct AtFirst {
    person: (Issuer, String),
    app_id: String,
    place: Place,
    bundles: String,
    second: Loaded,
}

/// With the seed's faults stopped, the run's first tenant's person makes an app of their own and deploys its first
/// version, its second admitted to deploy later.
fn at_its_first_version(run: &mut Run, (name, readable): (&str, &str)) -> Result<AtFirst, Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let (first, second) = versions().map_err(|why| failed(run, why))?;
    // The invariants judge each commit by the table of the bundle it was decided under, as the storm's loaded apps.
    for version in [&first, &second] {
        run.judge.apps.push((version.hash.clone(), version.app.clone()));
    }
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let body = format!(r#"{{"readable_name":"{readable}"}}"#);
    let app = to_an_end(run, &person, ("/apps", name), &body)?;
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
    let deployed = to_an_end(run, &person, (&bundles, &format!("{name}-first")), &first.written)?;
    if !deployed.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "nothing tested: its first version's deploy was told {}",
                told(deployed.as_ref())
            ),
        ));
    }
    run.judge.served.push((place.control(), first.hash.clone()));
    Ok(AtFirst {
        person,
        app_id,
        place,
        bundles,
        second,
    })
}

fn adopted(run: &mut Run) -> Result<(), Failure> {
    let AtFirst {
        person,
        app_id,
        place,
        bundles,
        second,
    } = at_its_first_version(run, ("older-life-app", "older-life"))?;
    let mut started: usize = 0;
    for at in 0..RECORDS {
        let path = apps::move_path(&app_id, "Counter", &format!("older-{at}"), "start");
        let answer = to_an_end(
            run,
            &person,
            (&path, &format!("older-start-{at}")),
            r#"{"from_count":0}"#,
        )?;
        if answer.as_ref().is_some_and(front::done) {
            started = started.saturating_add(1);
        }
    }
    if started <= LOADED {
        return Err(failed(
            run,
            format!(
                "nothing tested: only {started} of {RECORDS} counters started, no more than the {LOADED} a node keeps loaded"
            ),
        ));
    }

    run.sim.restart_holding_open_files(OPEN_FILES, &mut run.judge)?;
    let (every, lease_ms) = (run.swarm.nodes.clone(), run.sim.lease_ms());
    // One node, as a production node is: every other node stays down, so the app's control actor and its records have nowhere else
    // to go, as on five nodes the control actor went to a node with no older life and adopted there (seed 0).
    let kept = holder(run, &place.control()).or_else(|| every.first().copied());
    for node in every.iter().copied().filter(|node| Some(*node) != kept) {
        run.apply(Step::Crash(node))?;
    }
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;
    eprintln!("note: before the deploy: {}", seen(run, place));

    apps::admit(&run.front.store, &place.actor(""), &second);
    let key = "older-life-second";
    let Some(answer) = to_an_end(run, &person, (&bundles, key), &second.written)? else {
        return Err(failed(
            run,
            format!("nothing tested: its second version's deploy was told no end in {ASKS} asks"),
        ));
    };
    let Some(position) = front::done(&answer)
        .then(|| front::number(&answer, "position"))
        .flatten()
    else {
        return Err(failed(
            run,
            format!(
                "nothing tested: its second version's deploy was told {}",
                told(Some(&answer))
            ),
        ));
    };
    run.judge.served.push((place.control(), second.hash.clone()));
    let deployed_ms = run.sim.world().elapsed_ms();
    eprintln!("note: deploy {position} answered: {}", seen(run, place));
    let mut answers = vec![confirmed(&answer)];
    let status = format!("/status/{app_id}");
    loop {
        let read = read_status(run, &status)?;
        let through = read
            .as_ref()
            .filter(|read| front::done(read))
            .and_then(|read| front::number(read, "adopted_through"));
        let waited_ms = run.sim.world().elapsed_ms().saturating_sub(deployed_ms);
        if through.is_some_and(|at| at >= position) {
            eprintln!(
                "note: seed {}: adopted through deploy {position} {waited_ms} ms after its answer; answers {}; {}",
                run.swarm.seed,
                answers.join(","),
                seen(run, place)
            );
            if let Some(said) = kept.and_then(|kept| super::others_up(run, kept)) {
                return Err(failed(run, said));
            }
            return Ok(());
        }
        if waited_ms >= ADOPT_WITHIN_MS {
            return Err(failed(
                run,
                format!(
                    "the app's status did not say it was adopted through its deploy at position {position} within \
                     {ADOPT_WITHIN_MS} ms of the deploy's answer: after {waited_ms} ms /status said adopted_through \
                     {through:?} ({}); the deploy was asked {} times, nodes_confirmed {}; {}. S-EVOLVE-03: a node's \
                     swap waits on no older life, only the deploy's answer does",
                    told(read.as_ref()),
                    answers.len(),
                    answers.join(","),
                    seen(run, place),
                ),
            ));
        }
        eprintln!(
            "note: {waited_ms} ms after: adopted_through {through:?}; {}",
            seen(run, place)
        );
        run.sim.pass(ASK_EVERY_MS, &every, &mut run.judge)?;
        let again = to_an_end(run, &person, (&bundles, key), &second.written)?;
        answers.push(again.as_ref().map_or_else(|| "none".to_owned(), confirmed));
    }
}

pub fn a_deploy_during_the_fence_takes_a_write_before_its_answer(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = during_the_fence(&mut run, ADOPT_WITHIN_MS).err();
    run.ended(failure)
}

pub fn a_deploy_during_the_fence_takes_a_write_within_a_second(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = during_the_fence(&mut run, LIVE_WITHIN_MS).err();
    run.ended(failure)
}

/// A deploy while a restarted node's fence stands, and a bump sent as its answer comes: done under the deployed
/// version within `within_ms` of the answer, the app's status adopted through it within twice that, and the deploy's
/// answer, asked again after both, still waiting on the fence.
fn during_the_fence(run: &mut Run, within_ms: u64) -> Result<(), Failure> {
    let AtFirst {
        person,
        app_id,
        place,
        bundles,
        second,
    } = at_its_first_version(run, ("fence-app", "fence"))?;
    let start = apps::move_path(&app_id, "Counter", FENCE_COUNTER, "start");
    let started = to_an_end(run, &person, (&start, "fence-start"), r#"{"from_count":0}"#)?;
    if !started.as_ref().is_some_and(front::done) {
        let said = format!(
            "nothing tested: its counter's start was told {}",
            told(started.as_ref())
        );
        return Err(failed(run, said));
    }

    // Every node dies; the control actor's node boots alone, so the app and its counter are an older life's.
    let every = run.swarm.nodes.clone();
    let Some(kept) = holder(run, &place.control()).or_else(|| every.first().copied()) else {
        return Err(failed(run, "nothing tested: the run has no node".to_owned()));
    };
    for node in every.iter().copied().filter(|node| *node != kept) {
        run.apply(Step::Crash(node))?;
    }
    run.apply(Step::Crash(kept))?;
    run.apply(Step::Boot(kept))?;
    let booted_ms = run.sim.world().elapsed_ms();
    let lease_ms = run.sim.lease_ms();
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;

    apps::admit(&run.front.store, &place.actor(""), &second);
    let Some(answer) = to_an_end(run, &person, (&bundles, "fence-second"), &second.written)? else {
        let said = format!("nothing tested: its second version's deploy was told no end in {ASKS} asks");
        return Err(failed(run, said));
    };
    let Some(position) = front::done(&answer)
        .then(|| front::number(&answer, "position"))
        .flatten()
    else {
        let said = format!(
            "nothing tested: its second version's deploy was told {}",
            told(Some(&answer))
        );
        return Err(failed(run, said));
    };
    run.judge.served.push((place.control(), second.hash.clone()));
    let deployed_ms = run.sim.world().elapsed_ms();
    let fence_ms = older_life_uploads_land_within_ms();
    if confirmed(&answer) != "false" || deployed_ms.saturating_sub(booted_ms) >= fence_ms {
        let said = format!(
            "nothing tested: the deploy was answered {} ms after node {kept} booted, nodes_confirmed {}, so the \
             {fence_ms} ms fence was not standing",
            deployed_ms.saturating_sub(booted_ms),
            confirmed(&answer)
        );
        return Err(failed(run, said));
    }

    let bump = apps::move_path(&app_id, "Counter", FENCE_COUNTER, "bump");
    let (issuer, subject) = person.clone();
    let signed = move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::post(&bump, "fence-bump", Some(&credential), r#"{"amount":1}"#)
    };
    let wrote = run.at_a_front(To::Any, None, Box::new(signed))?;
    let wrote_ms = run.sim.world().elapsed_ms().saturating_sub(deployed_ms);
    let under = wrote.as_ref().and_then(|wrote| front::said(wrote, "bundle"));
    let read = read_status(run, &format!("/status/{app_id}"))?;
    let read_ms = run.sim.world().elapsed_ms().saturating_sub(deployed_ms);
    let through = read
        .as_ref()
        .filter(|read| front::done(read))
        .and_then(|read| front::number(read, "adopted_through"));
    eprintln!(
        "note: seed {}: deploy {position} answered {} ms into node {kept}'s life; its bump answered {wrote_ms} ms \
         after, run under bundle {under:?} (the deploy's is {}); /status {read_ms} ms after said adopted_through \
         {through:?}",
        run.swarm.seed,
        deployed_ms.saturating_sub(booted_ms),
        second.hash
    );
    let done = wrote.as_ref().is_some_and(front::done);
    if !done || wrote_ms > within_ms || under.as_deref() != Some(second.hash.as_str()) {
        let said = format!(
            "a write under deploy {position}, sent as its answer came while node {kept}'s {fence_ms} ms fence stood, \
             was told {} {wrote_ms} ms after the answer, run under bundle {under:?}: not live and taking writes within \
             {within_ms} ms of its commit. S-EVOLVE-03: only the deploy's answer waits on the older life; {}",
            told(wrote.as_ref()),
            seen(run, place)
        );
        return Err(failed(run, said));
    }
    // Twice Rita's 1 s (cue a Forum post), not a limit of its own: the bump comes within 1 s of the deploy's answer and
    // the status read, a second request after it, gets its own 1 s.
    if through.is_none_or(|at| at < position) || read_ms > within_ms.saturating_mul(2) {
        let said = format!(
            "the app's status, read {read_ms} ms after deploy {position} was answered while node {kept}'s fence stood, \
             said adopted_through {through:?} ({}). S-EVOLVE-03: only the deploy's answer waits on the older life",
            told(read.as_ref())
        );
        return Err(failed(run, said));
    }
    // The fence still stands: what came above came without it.
    let again = to_an_end(run, &person, (&bundles, "fence-second"), &second.written)?;
    let still = again.as_ref().map_or_else(|| "none".to_owned(), confirmed);
    if still != "false" {
        let said = format!(
            "nothing tested: deploy {position}, asked again {} ms after its answer, said nodes_confirmed {still}, so \
             the fence may have passed before the write",
            run.sim.world().elapsed_ms().saturating_sub(deployed_ms)
        );
        return Err(failed(run, said));
    }
    if let Some(said) = super::others_up(run, kept) {
        return Err(failed(run, said));
    }
    Ok(())
}

/// A GET of the app's status at any front, as the platform, by the client's tries: its answer.
fn read_status(run: &mut Run, path: &str) -> Result<Option<ApiAnswer>, Failure> {
    let (platform, path) = (run.platform.clone(), path.to_owned());
    let signed = move |now_ms: u64| {
        let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
        front::request("GET", &path, "", Some(&credential), "")
    };
    run.at_a_front(To::Any, None, Box::new(signed))
}

/// The first version, and the second over it: the first's text edited by a comment, its verdict the first's own on the
/// new bundle, compared with the first as admission compares a version with the one it replaces.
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

/// The position the pointer row on this node's board names for this app, if it has one.
fn pointer_on(run: &Run, node: u64, place: Place) -> Option<u64> {
    let running = mint_running(&place.control()).ok()?;
    let key = board_key(&running, NodeRow::Pointer)?;
    let world = run.sim.world();
    let view = world.nodes().into_iter().find(|view| view.id() == node)?;
    let (_, row) = view.board().into_iter().find(|(at, _)| *at == key)?;
    let Ok(ControlReply::Pointer { position, .. }) = ControlReply::from_bytes(&row) else {
        return None;
    };
    Some(position)
}

/// What a reader of the run sees of each node up: the pointer row it holds for the app, the kinds of rows on its board,
/// how many of the app's records name it their holder, and how many actors it holds loaded; which node holds the app's
/// control actor; and whether a node put an idle actor out to make room.
fn seen(run: &Run, place: Place) -> String {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(NodeView::id).collect();
    let loaded = run.sim.loaded_on_each_node();
    let each: Vec<String> = nodes
        .into_iter()
        .map(|node| {
            let world = run.sim.world();
            let rows: Vec<String> = world
                .nodes()
                .into_iter()
                .filter(|view| view.id() == node)
                .flat_map(|view| view.board())
                .map(|(key, _)| String::from_utf8_lossy(&key).chars().take(7).collect())
                .collect();
            let held = loaded.iter().find(|(on, _)| *on == node).map(|(_, held)| *held);
            format!(
                "node {node}: pointer {:?}, board {rows:?}, holder of {} records, loaded {held:?}",
                pointer_on(run, node, place),
                held_by(run, Some(node), place),
            )
        })
        .collect();
    format!(
        "control actor on {:?}; {}; a node put an idle actor out to make room: {}",
        holder(run, &place.control()),
        each.join("; "),
        run.sim.closed_an_idle_actor_to_make_room(),
    )
}

/// How many of the app's records name this node as their holder now.
fn held_by(run: &Run, node: Option<u64>, place: Place) -> usize {
    let world = run.sim.world();
    (0..RECORDS)
        .filter(|at| {
            let owner = world.owner(&place.record("Counter", &format!("older-{at}")));
            node.is_some() && owner.and_then(|(holder, _)| holder) == node
        })
        .count()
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

/// What a deploy's answer said of its nodes: `true`, `false`, or its status where it said nothing of them.
fn confirmed(answer: &ApiAnswer) -> String {
    front::number(answer, "position")
        .and_then(|_| {
            let body = String::from_utf8_lossy(&answer.body);
            ["true", "false"]
                .into_iter()
                .find(|said| body.contains(&format!(r#""nodes_confirmed":{said}"#)))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| answer.status.to_string())
}

fn told(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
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
