//! A node in a fresh life answers `GET /status` while it takes up its actors (S-CLUSTER-03: an actor or app whose start
//! fails or whose store can't write delays no other actor or app). On a production node, after the deploy at 02:48:24Z on 1
//! December, no read of the list was answered for about two minutes, where the life before answered one in about a
//! second or less. The list asked the control actor of each app no node held what its node had adopted
//! (`ControlRequest::Adopted`), one after another, and each ask took up that actor, so a read waited for a take-up of
//! every such app. In a fresh life that is nearly every app.
//!
//! The run's first tenant installs the suite's apps through the front with the seed's faults held, and the faults then
//! begin. Under them the platform reads the list at one node after another, of those that take work then, and waits
//! there on the version it was told (`?after=`). A wait told a new version is begun again on that one, and a wait told
//! no status (a 503) on the one it was on, as a client begins it, until one is held. Once one is held, and its node has
//! asked for a mark it left if it left one, that node dies and boots, which ends it. Then it reads and waits on one of
//! the suite's apps the same way (`/status/{app}`). This goes on, a lease apart, until `WAITS` waits on the list were
//! held on a version that named that app, and the app's reads and waits have shown each count below, or `ROUNDS` times.
//! A list read while its tenant's log can't be names none of its apps, so a wait on it has none to ask of. The simulator
//! counts what each request led to as it happens (`Sim::led_to`), so nothing is missed between two looks: the asks of a
//! control actor its shell sent (`ControlRequest::Adopted`), the marks its waits left for their node to ask one
//! (`wanted_by_a_wait`), the asks that node sent for them (`ControlRequest::Pointer`), and the take-ups that began while
//! one of those asks was out. Every count of the list's reads is 0, and so is every count of its waits, and none asked
//! any app's actor: a list takes up no actor, whatever the faults. The app's shell asks, node asks and take-ups are each
//! above 0, which shows that they count. If one is not, or no read of the list was answered or no such wait on it was
//! held, the run says "nothing tested" and what each was told, and fails.
//!
//! The faults then stop (`Sim::quiet`), for the read's bound alone. The tenant's person makes an app and `OTHER_APPS`
//! more, deploys each its first version (held-first.qnt's counter), and starts `COUNTERS` counters in the first. Two
//! leases later every node but one goes down and stays down, as a production node is one node, and that node dies and boots. Two
//! leases after that the platform reads the first app's own status there, which loads the platform's logs, so what is
//! under test is the list's read and not their load. Then the node takes up the control actor of one of the other apps
//! and each counter (`Step::Load`, as a wake does), their uploads of their first snapshots held on their way
//! (`Sim::hold_uploads`). A start waits for its first snapshot, so that app is still loading, and each take-up keeps
//! its place among those the node loads at once (`LOADS_AT_ONCE`) while the rest wait for one: any other actor the node
//! is asked for waits behind them. While it is so, the platform's `GET /status` at that node's front is answered 200
//! within `ANSWER_WITHIN_MS`. It says the app being loaded is starting, and each other app the node holds nothing of is
//! asleep. The node has no place for any actor of those asleep after it: the read took up nothing.
//!
//! If fewer take-ups than the node loads at once had their first snapshot on its way, or all of them had, or the
//! control actor of the app to be loading was not one that had, or no other app was asleep, or one of these apps was
//! said to serve a bundle, as one this life had adopted, the run says "nothing tested" and fails.
//!
//! Why its last phase has no seeded faults (its rows in checks/dst-guards/fault-free.txt name S-CLUSTER-03): it judges
//! an answer within 25 s, and a crash, a pause or a cut legitimately keeps a read from its answer for longer. The crash
//! and the held uploads are what that phase places.
//!
//! check = "a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors"
//! covers = ["S-CLUSTER-03"]
//! route = "dst"

use std::collections::{BTreeMap, BTreeSet};

use temper_api::{ApiAnswer, ApiRequest};
use temper_kernel::control::ControlReply;
use temper_kernel::platform::{PlatformMachine, PlatformReply};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::{Event, Failure, LedTo, NodeView, Sim, Step, StoreKind};

use crate::Ending;
use crate::suite::apps::{self, Loaded, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::invariant::Heard;
use crate::suite::storm::{AUDIENCE, Run, person_of};

/// The actors a node loads at once (`temperd_execution::Config`'s `loading_limit`, which the simulator's nodes run).
const LOADS_AT_ONCE: usize = 64;
/// The counters the node takes up: more than it loads at once, so some wait for a place.
const COUNTERS: usize = 72;
/// The apps no one asks anything of once the node has restarted, each with a bundle deployed.
const OTHER_APPS: usize = 4;
/// How long a read of the list has to be answered, on the run's clock: the shortest read the production node's clients gave up at.
const ANSWER_WITHIN_MS: u64 = 25_000;
/// How many waits on the list are held under the seed's faults, and how many times it is read for them at most. Two
/// reads are a lease apart, as what a dead node held is taken over no sooner, and this many steps are taken between
/// looks at whether it has passed.
const WAITS: usize = 4;
const ROUNDS: usize = 128;
const BETWEEN_LOOKS: usize = 60;
/// How many waits are begun for one read at most, each on the last version told: what a status says may move while it
/// is read, and a wait on a version that has moved is answered at once and leaves no mark. Faults may move it, or keep
/// it from being read, without end, so this ends one round and the next begins at another node.
const WAITS_FOR_A_READ: usize = 16;
/// How many steps the run may take before one of its nodes takes work, as in wake_once/told_once.rs, or it is taken for
/// stuck.
const TAKES_WORK_WITHIN: usize = 20_000;
/// How long a wait is in flight with no ask of its own going on, on the run's clock, once one has ended: a shell that
/// has heard its asks goes on in the same turn, so one that does not for so long is held.
const HELD_FOR_MS: u64 = 1_000;
/// How long passes between looks at how many take-ups are held, and how many looks there are.
const LOOK_EVERY_MS: u64 = 1_000;
const LOOKS: usize = 30;
/// How a snapshot's key ends in the bucket.
const SNAPSHOT: &str = ".snapshot";
/// How many times a request is asked again a lease later while no try was told an end.
const ASKS: usize = 8;

pub fn a_status_list_is_answered_while_a_fresh_life_takes_up_its_actors(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = answered(&mut run).err();
    run.ended(failure)
}

/// The one node, in a fresh life, with the platform's logs loaded.
struct Restarted {
    node: u64,
    /// The actors it is to take up: the control actor of the app it is to be loading, then the counters.
    take_ups: Vec<String>,
    /// The app it is to be loading.
    loading: Place,
    /// The other apps the node holds nothing of.
    asleep: Vec<Place>,
}

/// The reads of one status and the waits on it under the seed's faults.
#[derive(Default)]
struct Asked {
    /// Each begun, by its caller's number at the fronts.
    reads: BTreeSet<u64>,
    waits: BTreeSet<u64>,
    /// How many of each were told each status, or nothing, of the waits only those over before they were held.
    reads_told: BTreeMap<Option<u16>, usize>,
    waits_told: BTreeMap<Option<u16>, usize>,
    /// How many waits were held on a status that named the one app: a list read while its tenant's log can't be names
    /// none of its apps, and a wait on it has none to ask of.
    held: usize,
    /// Those of them begun at a node whose start had not ended, whose front holds each until it has, and the waits that
    /// were held, whose node then died by this schedule's own step: what a run that says "nothing tested" says of each.
    starting: BTreeSet<u64>,
    ended_here: BTreeSet<u64>,
}

impl Asked {
    /// What the reads led to, and what the waits led to.
    fn led_to(&self, run: &Run) -> (LedTo, LedTo) {
        let all = |callers: &BTreeSet<u64>| {
            let each = callers.iter().map(|caller| run.sim.led_to(*caller));
            each.fold(LedTo::default(), LedTo::and)
        };
        (all(&self.reads), all(&self.waits))
    }

    /// Whether one of these made this ask.
    fn made(&self, ask: &Heard) -> bool {
        let is_its = |caller: &u64| ask.front_request == Some(*caller);
        self.reads.iter().any(is_its) || self.waits.iter().any(is_its)
    }

    /// Whether these have shown every count: asks by a shell and by a wait's node, and a take-up for one.
    fn shows_each_count(&self, run: &Run) -> bool {
        let (reads, waits) = self.led_to(run);
        reads.shell_asks > 0 && waits.node_asks > 0 && reads.and(waits).take_ups > 0
    }
}

fn answered(run: &mut Run) -> Result<(), Failure> {
    listed_under_the_faults(run)?;
    let mut restarted = restarted(run)?;
    let node = restarted.node;
    taken_up(run, &restarted)?;
    restarted.asleep.retain(|place| !has_a_place_for(run, node, *place));
    if restarted.asleep.is_empty() {
        let said = format!("nothing tested: node {node} had a place for an actor of each other app before the read");
        return Err(failed(run, said));
    }

    let asked_ms = run.sim.world().elapsed_ms();
    let request = status(run, "/status");
    let answer = run.once_at_a_front(node, request)?;
    let took_ms = run.sim.world().elapsed_ms().saturating_sub(asked_ms);
    let (held, of) = (held_take_ups(run, &restarted).len(), restarted.take_ups.len());
    let answer = match answer {
        Some(answer) if front::done(&answer) && took_ms <= ANSWER_WITHIN_MS => answer,
        other => {
            let said = format!(
                "node {node}'s GET /status was told {} after {took_ms} ms, not its status within {ANSWER_WITHIN_MS} \
                 ms, with {held} of {of} take-ups held: S-CLUSTER-03, a start that can't store its first snapshot \
                 delays nothing else",
                told(other.as_ref())
            );
            return Err(failed(run, said));
        }
    };
    said_as_they_are(run, &restarted, &told(Some(&answer)))?;
    if let Some(place) = taken_up_since(run, &restarted) {
        let app = place.app;
        let said = format!("node {node}'s GET /status took up an actor of app {app:x}, which no one asked for");
        return Err(failed(run, said));
    }
    if held < LOADS_AT_ONCE {
        let said = format!("nothing tested: {held} take-ups were held to the end, fewer than {LOADS_AT_ONCE}");
        return Err(failed(run, said));
    }
    eprintln!(
        "note: seed {}: GET /status took {took_ms} ms with {held} of {of} take-ups held and {} apps asleep",
        run.swarm.seed,
        restarted.asleep.len()
    );
    if let Some(said) = super::others_up(run, node) {
        return Err(failed(run, said));
    }
    Ok(())
}

/// The list says the app being loaded is starting and each app the node holds nothing of is asleep, none of them
/// serving a bundle yet, as this life has adopted none of theirs.
fn said_as_they_are(run: &Run, restarted: &Restarted, body: &str) -> Result<(), Failure> {
    let asleep = restarted.asleep.iter().map(|place| (place, "asleep"));
    for (place, state) in [(&restarted.loading, "starting")].into_iter().chain(asleep) {
        let app = place.app;
        // What the list says of one app goes from its id to the next app's.
        let Some((_, rest)) = body.split_once(&format!(r#""app":"{app:x}""#)) else {
            let said = format!("the status list leaves out app {app:x}: {body}");
            return Err(failed(run, said));
        };
        let of_it = rest.split_once(r#""app":""#).map_or(rest, |(of_it, _)| of_it);
        if !of_it.contains(&format!(r#""state":"{state}""#)) {
            let said = format!("the status list does not say app {app:x} is {state}: {of_it}");
            return Err(failed(run, said));
        }
        if !of_it.contains(r#""bundle":null"#) {
            let said = format!("nothing tested: this life had adopted app {app:x}'s bundle: {of_it}");
            return Err(failed(run, said));
        }
    }
    Ok(())
}

/// The list read and waited on at one node after another under the seed's faults, and one app's status beside it, then
/// what those led to.
fn listed_under_the_faults(run: &mut Run) -> Result<(), Failure> {
    let made = run.made.first().and_then(|made| made.apps.first());
    let Some((_, app)) = made.cloned() else {
        return Err(failed(run, "nothing tested: the run made no app".to_owned()));
    };
    let of_the_app = format!("/status/{app}");
    let (mut list, mut one) = (Asked::default(), Asked::default());
    let began_ms = run.sim.world().elapsed_ms();
    for round in 0..ROUNDS {
        if list.held < WAITS {
            waited_at(run, round, ("/status", &app), &mut list)?;
        }
        if !one.shows_each_count(run) {
            waited_at(run, round, (&of_the_app, &app), &mut one)?;
        }
        if list.held >= WAITS && one.shows_each_count(run) {
            break;
        }
        let over_ms = run.sim.world().elapsed_ms().saturating_add(run.sim.lease_ms());
        while run.sim.world().elapsed_ms() < over_ms {
            run.steps(BETWEEN_LOOKS)?;
        }
    }
    let took_ms = run.sim.world().elapsed_ms().saturating_sub(began_ms);
    took_up_nothing(run, (&app, took_ms), &list, &one)
}

/// The first of the run's nodes, from this round's on, that takes work, once one does, as a client's request goes to a
/// node that does.
fn a_node_that_takes_work(run: &mut Run, round: usize) -> Result<u64, Failure> {
    let every = run.swarm.nodes.clone();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for _ in 0..TAKES_WORK_WITHIN {
        let taking = taking_work(run);
        let mut from = every.iter().cycle().skip(round).take(every.len());
        if let Some(node) = from.find(|node| taking.contains(node)) {
            return Ok(*node);
        }
        for node in how_each_is(run) {
            let looks = seen.entry(node).or_default();
            *looks = looks.saturating_add(1);
        }
        run.steps(1)?;
    }
    for (node, looks) in &seen {
        eprintln!(
            "node: seed {}: {looks} of {TAKES_WORK_WITHIN} looks: {node}",
            run.swarm.seed
        );
    }
    say_each_stop(run);
    let said = format!("nothing tested: no node took work in {TAKES_WORK_WITHIN} steps");
    Err(failed(run, said))
}

/// Each node that is up, and what decides whether it takes work: one that is down has none.
fn how_each_is(run: &Run) -> Vec<String> {
    let world = run.sim.world();
    let up = world.nodes();
    let each = up.iter().map(|view| {
        let (begun, started) = (view.life().is_some(), view.hears_its_commits());
        let (admitting, stalled) = (view.admitting(), view.stalled());
        let node = view.id();
        format!("{node} begun={begun} started={started} admitting={admitting} stalled={stalled}")
    });
    each.collect()
}

/// The nodes that take work now, as a caller can tell, and whose program has begun: a request to one that has no
/// program yet waits for its start, which the seed's faults aim at.
fn taking_work(run: &Run) -> Vec<u64> {
    let world = run.sim.world();
    let up = world.nodes();
    let taking = up
        .iter()
        .filter(|view| view.admitting() && !view.stalled() && view.life().is_some());
    taking.map(NodeView::id).collect()
}

/// Whether this node is down or its program's start has not ended.
fn starting(run: &Run, node: u64) -> bool {
    let world = run.sim.world();
    let up = world.nodes();
    !up.iter().any(|view| view.id() == node && view.hears_its_commits())
}

/// The version a status told 200 names.
fn version_of(run: &Run, path: &str, answer: &ApiAnswer) -> Result<String, Failure> {
    front::said(answer, "version").ok_or_else(|| {
        let said = format!("{path} names no version: {}", told(Some(answer)));
        failed(run, said)
    })
}

/// A read of this status at the front of a node that takes work and, if it was told a version, waits there on the last
/// version told until one is held, which counts if that version's status names this app. If one is, it ends with its
/// node's life, so nothing is in flight after this.
fn waited_at(run: &mut Run, round: usize, (path, app): (&str, &str), asked: &mut Asked) -> Result<(), Failure> {
    let node = a_node_that_takes_work(run, round)?;
    let read = status(run, path);
    let read = run.front.once_at(node, None, read);
    asked.reads.insert(read);
    if starting(run, node) {
        asked.starting.insert(read);
    }
    let answer = loop {
        if let Some(over) = a_turn(run, read)? {
            break over.answer;
        }
    };
    count(&mut asked.reads_told, answer.as_ref());
    let Some(mut last) = answer.filter(front::done) else {
        return Ok(());
    };
    for _ in 0..WAITS_FOR_A_READ {
        let version = version_of(run, path, &last)?;
        let wait = status(run, &format!("{path}?after={version}"));
        let wait = run.front.once_at(node, None, wait);
        asked.waits.insert(wait);
        if starting(run, node) {
            asked.starting.insert(wait);
        }
        let Some(over) = over_before_it_is_held(run, wait)? else {
            let names_it = told(Some(&last)).contains(&format!(r#""app":"{app}""#));
            asked.held = asked.held.saturating_add(usize::from(names_it));
            asked.ended_here.insert(wait);
            // A node already down took the wait with it.
            let up = run.sim.world().nodes().iter().any(|view| view.id() == node);
            if up {
                run.apply(Step::Crash(node))?;
                run.apply(Step::Boot(node))?;
            }
            while a_turn(run, wait)?.is_none() {}
            return Ok(());
        };
        count(&mut asked.waits_told, over.answer.as_ref());
        match over.answer {
            Some(answer) if front::done(&answer) => last = answer,
            Some(_) => run.steps(BETWEEN_LOOKS)?,
            // Its node died, and what it had to say with it.
            None => return Ok(()),
        }
    }
    Ok(())
}

fn count(told: &mut BTreeMap<Option<u16>, usize>, answer: Option<&ApiAnswer>) {
    let times = told.entry(answer.map(|answer| answer.status)).or_default();
    *times = times.saturating_add(1);
}

/// This wait driven until it is over, or held, with its node having asked for the mark it left if it left one: its end,
/// or none once it is held.
fn over_before_it_is_held(run: &mut Run, wait: u64) -> Result<Option<front::Over>, Failure> {
    let its = |ask: &Heard| ask.front_request == Some(wait);
    let mut idle_since_ms: Option<u64> = None;
    loop {
        if let Some(over) = a_turn(run, wait)? {
            return Ok(Some(over));
        }
        if run.judge.asking.iter().any(its) {
            idle_since_ms = None;
            continue;
        }
        let now_ms = run.sim.world().elapsed_ms();
        let since_ms = *idle_since_ms.get_or_insert(now_ms);
        let led_to = run.sim.led_to(wait);
        let to_ask = led_to.marks > 0 && led_to.node_asks == 0;
        if now_ms.saturating_sub(since_ms) >= HELD_FOR_MS && !to_ask && run.judge.heard.iter().any(its) {
            return Ok(None);
        }
    }
}

/// One turn of the fronts under the seed's faults: this caller's end, if it is over.
fn a_turn(run: &mut Run, caller: u64) -> Result<Option<front::Over>, Failure> {
    let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
    Ok(driven.over.into_iter().find(|one| one.caller == caller))
}

/// No read of the list and no wait on it asked an app's actor or led to any of what is counted, and the one app's reads
/// and waits led to each.
fn took_up_nothing(run: &Run, (app, took_ms): (&str, u64), list: &Asked, one: &Asked) -> Result<(), Failure> {
    let asks = run.judge.heard.iter().chain(&run.judge.asking);
    let asks = asks.filter(|ask| list.made(ask));
    let of_an_app = |actor: &&str| matches!(mint_running(actor), Ok(RunningScope::Actor(_)));
    let asked: BTreeSet<&str> = asks.map(|ask| ask.actor.as_str()).filter(of_an_app).collect();
    let ((reads, waits), (its_reads, its_waits)) = (list.led_to(run), one.led_to(run));
    let counted = format!(
        "under the seed's faults, in {took_ms} ms, reads of the status list were told {:?}, waits on it {:?}, and {} \
         more, on one that named app {app}, were held: its reads led to {reads:?}, its waits to {waits:?}, and both \
         asked {} apps' actors (the first {:?}); reads of that app's status were told {:?}, waits on it {:?}, and {} \
         more were held: its reads led to {its_reads:?}, and its waits to {its_waits:?}",
        list.reads_told,
        list.waits_told,
        list.held,
        asked.len(),
        asked.first(),
        one.reads_told,
        one.waits_told,
        one.held
    );
    if !asked.is_empty() || reads != LedTo::default() || waits != LedTo::default() {
        let said = format!("{counted}: S-CLUSTER-03, a status list takes up no actor");
        return Err(failed(run, said));
    }
    if !list.reads_told.contains_key(&Some(200)) || list.held == 0 || !one.shows_each_count(run) {
        say_each_try(run, &[("the list", list), ("that app", one)]);
        say_each_stop(run);
        return Err(failed(run, format!("nothing tested: {counted}")));
    }
    eprintln!("note: seed {}: {counted}", run.swarm.seed);
    Ok(())
}

/// Each read and wait as its caller saw it, with each ask its shell made and how that ended, then each partition, on
/// the run's clock. The steps that ended a node's life are for the binary's `--steps`, and which of them the seed drew
/// for its `--faults`.
fn say_each_try(run: &Run, all: &[(&str, &Asked)]) {
    let seed = run.swarm.seed;
    for (of, asked) in all {
        for each in &run.judge.tried {
            let kind = match (asked.reads.contains(&each.caller), asked.waits.contains(&each.caller)) {
                (true, _) => "read",
                (false, true) => "wait",
                (false, false) => continue,
            };
            let starting = asked.starting.contains(&each.caller);
            let ended_here = asked.ended_here.contains(&each.caller);
            let (node, life, began_ms, ended_ms) = (each.node, each.life, each.began_ms, each.ended_ms);
            let said: String = told(each.answer.as_ref()).chars().take(200).collect();
            eprintln!(
                "try: seed {seed}: {kind} of {of}: node={node} life={life:?} starting={starting} \
                 ended_here={ended_here} began={began_ms} ended={ended_ms:?} told={said}"
            );
            let asks = run.judge.heard.iter().chain(&run.judge.asking);
            for ask in asks.filter(|ask| ask.front_try == Some(each.try_of)) {
                eprintln!("  ask: {} {}", ask.actor, how_it_ended(ask));
            }
        }
    }
    for cut in &run.sim.watch().cuts {
        let (shape, began_ms, healed_ms) = (cut.shape, cut.began_ms, cut.healed_ms);
        eprintln!("cut: seed {seed}: {shape:?} began={began_ms} healed={healed_ms:?}");
    }
}

/// Each node whose runtime stopped itself, and why: what else ended a node's life is in the binary's `--steps`.
fn say_each_stop(run: &Run) {
    let seed = run.swarm.seed;
    for (transition, node, reason) in &run.judge.stopped {
        eprintln!("stop: seed {seed}: transition={transition} node={node} {reason}");
    }
}

/// How this ask ended, as its shell heard it: what a reply is, an app's actor's as a control actor's and any other as a
/// platform log's, or what its caller was told with none.
fn how_it_ended(ask: &Heard) -> String {
    let said = match &ask.ended {
        None => "with nothing heard".to_owned(),
        Some(Event::Answered { reply, .. }) if matches!(mint_running(&ask.actor), Ok(RunningScope::Actor(_))) => {
            format!("{:?}", ControlReply::from_bytes(reply))
        }
        Some(Event::Answered { reply, .. }) => match PlatformReply::from_bytes(reply) {
            Ok(PlatformReply::Found { .. }) => "found".to_owned(),
            other => format!("{other:?}"),
        },
        Some(Event::NotAnswered { told, .. }) => format!("{told:?}"),
        Some(_) => "with another event".to_owned(),
    };
    said.chars().take(200).collect()
}

/// The apps made and the counters started, and the one node in its fresh life, the platform's logs loaded.
fn restarted(run: &mut Run) -> Result<Restarted, Failure> {
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let first = apps::held_first().map_err(|why| failed(run, why))?;
    run.judge.apps.push((first.hash.clone(), first.app.clone()));
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, "nothing tested: the run made no tenant".to_owned()));
    };
    let person = (made.issuer.clone(), person_of(0, &made.tenant));
    let (busy, place) = an_app(run, &person, &made.tenant, ("taken-up", &first))?;
    let every = run.swarm.nodes.clone();
    let holder = run.sim.world().owner(&place.control()).and_then(|(node, _)| node);
    let Some(node) = holder.or_else(|| every.first().copied()) else {
        return Err(failed(run, "nothing tested: the run has no node".to_owned()));
    };
    let mut counters = vec![];
    for at in 0..COUNTERS {
        let id = format!("taken-up-{at}");
        let start = apps::move_path(&busy, "Counter", &id, "start");
        let key = format!("taken-up-start-{at}");
        let started = to_an_end(run, Some(node), &person, (&start, &key), r#"{"from_count":0}"#)?;
        if !started.as_ref().is_some_and(front::done) {
            let said = format!("nothing tested: {id}'s start was told {}", told(started.as_ref()));
            return Err(failed(run, said));
        }
        counters.push(place.record("Counter", &id));
    }
    let mut others = vec![];
    for at in 0..OTHER_APPS {
        let (_, other) = an_app(run, &person, &made.tenant, (&format!("other-{at}"), &first))?;
        others.push(other);
    }
    let lease_ms = run.sim.lease_ms();
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;

    for other in every.iter().copied().filter(|other| *other != node) {
        run.apply(Step::Crash(other))?;
    }
    run.apply(Step::Crash(node))?;
    run.apply(Step::Boot(node))?;
    run.sim.pass(lease_ms.saturating_mul(2), &every, &mut run.judge)?;
    let mut read = None;
    for at in 0..ASKS {
        if at > 0 {
            run.sim.pass(lease_ms, &every, &mut run.judge)?;
        }
        let request = status(run, &format!("/status/{busy}"));
        read = run.once_at_a_front(node, request)?;
        if read.as_ref().is_some_and(front::done) {
            let held_by_none = |place: &Place| !has_a_place_for(run, node, *place);
            let mut asleep: Vec<Place> = others.into_iter().filter(held_by_none).collect();
            let Some(loading) = asleep.pop() else {
                let said = format!("nothing tested: node {node} had a place for an actor of each other app");
                return Err(failed(run, said));
            };
            let mut take_ups = vec![loading.control()];
            take_ups.append(&mut counters);
            return Ok(Restarted {
                node,
                take_ups,
                loading,
                asleep,
            });
        }
    }
    let said = format!(
        "nothing tested: the app's own status was told {} in {ASKS} asks",
        told(read.as_ref())
    );
    Err(failed(run, said))
}

/// Each actor taken up at the node with its first snapshot held on its way, until as many are as the node loads at
/// once, which leaves the rest waiting for a place. The control actor of the app to be loading is first, and the rest
/// are loaded once its is held. Each is loaded again at each look, which does nothing to one already being taken up: a
/// load answers no one, so one the node refused ends with nothing said.
fn taken_up(run: &mut Run, restarted: &Restarted) -> Result<(), Failure> {
    let (node, every) = (restarted.node, run.swarm.nodes.clone());
    for actor in &restarted.take_ups {
        let prefix = Sim::<PlatformMachine>::bucket_prefix(actor);
        if run.sim.hold_uploads(node, (&prefix, SNAPSHOT)).is_none() {
            let said = format!("nothing tested: node {node} is not up to hold its uploads");
            return Err(failed(run, said));
        }
    }
    let control = restarted.loading.control();
    let mut held = vec![];
    for _ in 0..LOOKS {
        let control_is_held = held.contains(&control);
        for actor in &restarted.take_ups {
            if control_is_held || *actor == control {
                run.apply(Step::Load(node, Sim::<PlatformMachine>::runtime_actor(actor)))?;
            }
        }
        run.sim.pass(LOOK_EVERY_MS, &every, &mut run.judge)?;
        held = held_take_ups(run, restarted);
        if held.len() >= LOADS_AT_ONCE {
            break;
        }
    }
    let (filled, of) = (held.len(), restarted.take_ups.len());
    if !(LOADS_AT_ONCE..of).contains(&filled) || !held.contains(&control) {
        let world = run.sim.world();
        let up: Vec<u64> = world.nodes().iter().map(temper_sim::NodeView::id).collect();
        let said = format!(
            "nothing tested: {filled} of {of} take-ups had their first snapshot on its way, where a node loads \
             {LOADS_AT_ONCE} at once and the rest wait, and they must hold the control actor of app {:x}: its owner \
             and epoch are {:?}, node {node} has a place for one of that app's: {}, and the nodes up are {up:?}",
            restarted.loading.app,
            world.owner(&control),
            has_a_place_for(run, node, restarted.loading)
        );
        return Err(failed(run, said));
    }
    Ok(())
}

/// Which of the actors the node takes up have a first snapshot on its way.
fn held_take_ups(run: &Run, restarted: &Restarted) -> Vec<String> {
    let pending = run.sim.pending_store_ops().into_iter();
    let ours = pending.filter(|op| op.node == restarted.node && op.kind == StoreKind::Put);
    let snapshots = ours.filter(|op| op.key.ends_with(SNAPSHOT));
    let keys: Vec<String> = snapshots.map(|op| op.key).collect();
    let held = |actor: &&String| {
        let prefix = Sim::<PlatformMachine>::bucket_prefix(actor);
        keys.iter().any(|key| key.starts_with(&prefix))
    };
    restarted.take_ups.iter().filter(held).cloned().collect()
}

/// The first app that was asleep the node now has a place for an actor of, if there is one.
fn taken_up_since(run: &Run, restarted: &Restarted) -> Option<Place> {
    let mut asleep = restarted.asleep.iter().copied();
    asleep.find(|place| has_a_place_for(run, restarted.node, *place))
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

/// A GET of this status, signed as the platform now.
fn status(run: &Run, path: &str) -> ApiRequest {
    let now_ms = run.sim.world().elapsed_ms();
    let credential = run.platform.signed(&Claims::of("platform", "operator", now_ms));
    front::request("GET", path, "", Some(&credential), "")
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
