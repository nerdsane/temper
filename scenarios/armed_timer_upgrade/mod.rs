//! A timer armed on the build before fires once on the build after (S-WORK-03: "every live arming ... fires once T
//! has passed ... through restarts, deploys, version rolls"): a cluster stopped with a status timer armed and not yet
//! due, started again under this build from what its bucket held, fires that timer once it is due, and once only.
//!
//! `6/clock.freeze` is the armed-timer case of the upgrade proof's schema-6 freeze (task t-v2-b6-roles-from-records:
//! `upgrade_standing/6/standing.freeze`, left by a run of seed 1 on main at 2c2e6de7bc, the last build of log
//! schema 6, by the scratch generator scratch/standing-freeze-6 at 54cb586878, which never lands), with that freeze's
//! two other cases taken out: their records' objects (each one's log, owner record and wake entries) and their case
//! lines. What is left is every other object the bucket held, among them a Clock of the standing app
//! (`../upgrade_standing/standing.qnt`, which the suite's policy judge knows by its table `STANDING`) wound by the
//! tenant's owner, whose status timer `due`, ten minutes after the wind, is armed and stored as a wake entry; the
//! files that build's admission journaled; and what its setup made. Nothing here writes them. The verdicts among those
//! files are stored at IR 20, as IR 20's release rewrote a node's stored verdicts from the IR 19 that build wrote, by
//! that release's own `temper-stores` (`restored_text`, at 43f872781), so that this build, which reads IR 21 and 20
//! (623560bf5), reads them; every other byte is the run's.
//!
//! The run of any seed starts on that cluster (`Run::start_upgraded`, which preloads the bucket before any node
//! boots), under this build, with the seed's faults on once its nodes boot. Time passes on every node until the timer
//! is due on each node's clock; then the owner reads the Clock a window apart, under the faults and after them if it
//! did not come, until it stands `Holding` or `Turned`: its fire's give ended either way, and the fire is what this
//! judges, not the give. Then, the run drained, the Clock's log as its current holder serves it holds one `fire`.
//!
//! The simulator's timers audit judges throughout that each timer a node restores is covered by a wake entry the
//! bucket stores; an entry preloaded before any node booted is one it stores. It learns what a node would restore only
//! from a file of the actor put while the run runs, so at the end the run fails as `nothing tested` unless it did learn
//! the Clock's, and says on stderr what it learned.
//!
//! check = "an_armed_timer_survives_an_upgrade"
//! covers = ["S-WORK-03"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_sim::{Failure, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::Place;
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, MadeBefore, Run, Upgraded, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "an_armed_timer_survives_an_upgrade",
    run: an_armed_timer_survives_an_upgrade,
}];

/// The freeze: what the schema-6 build's run left, with only its armed timer.
const FREEZE: &str = include_str!("6/clock.freeze");
/// The seed whose run left the freeze, which names its cluster.
const FROZEN_SEED: u64 = 1;
/// How long after its wind a Clock's status timer is due, as `standing.qnt` says (`after: minutes(10)`).
const DUE_AFTER_MS: u64 = 600_000;
/// How many times a request is sent while it is not what it should come to, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// How many steps the judge takes, at most, while the Clock's log does not read on its holder once the run is drained.
const READ_STEPS: usize = 20_000;

/// What the freeze holds, read: the cluster, the standing app's id, the Clock's id and the wall time it was wound.
struct Frozen {
    upgraded: Upgraded,
    app: String,
    clock: String,
    wound: u64,
}

fn an_armed_timer_survives_an_upgrade(seed: u64) -> Ending {
    let Frozen {
        upgraded,
        app,
        clock,
        wound,
    } = match read_the_freeze(FREEZE) {
        Ok(frozen) => frozen,
        Err(why) => return Ending::failed(String::new(), format!("the freeze does not read: {why}")),
    };
    let mut run = match Run::start_upgraded(seed, upgraded) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = fired(&mut run, &app, &clock, wound);
    run.ended(judged.err())
}

fn fired(run: &mut Run, app: &str, clock: &str, wound: u64) -> Result<(), Failure> {
    let Some((place, issuer, tenant)) = place_of(run, app) else {
        let why = format!("nothing tested: no tenant the freeze made holds the app {app}");
        return Err(failed(run, why));
    };
    let due = wound.saturating_add(DUE_AFTER_MS).saturating_add(WIDEST_SKEW_MS);
    let wait = due.saturating_sub(run.sim.world().wall_ms());
    if wait > 0 {
        let every = run.swarm.nodes.clone();
        run.sim.pass(wait, &every, &mut run.judge)?;
    }
    let owner = (issuer, person_of(0, &tenant));
    let path = format!("/apps/{app}/tdata/Clock('{clock}')");
    let stood = until(run, (&owner, &path), ended)?;
    if !stood.as_ref().is_some_and(moved_on) {
        let (now, read) = (run.sim.world().wall_ms(), said(stood.as_ref()));
        let why = format!(
            "the Clock {clock}, wound before the upgrade with its timer due at {due} ms, was read at {now} ms as \
             {read}, where its timer should have fired"
        );
        return Err(failed(run, why));
    }
    run.drain()?;
    fired_once(run, place, clock)?;
    the_audit_judged_it(run, place, clock)
}

/// That the simulator's timers audit learned what a restore of the Clock would return from a file of it put in the
/// run, which it rebuilds only when such a file is put. A preloaded bucket is no put, so a run in which no node put a
/// file of the Clock learned nothing of it, as temperd-dst's own cluster restarted on a preloaded bucket learned
/// nothing (diagnostics 210925Z-64280 and 231535Z-27365). It does not say the armed row was judged: the audit checks a
/// restore's coverage only when its image has rows, and under faults the first image it learns can already be past
/// the fire ('0 rows, 1 fired'); that claim needs a count of images judged with rows, which the audit does not give.
/// What the audit holds is said on stderr, as `note: seed <n> restorable: ...`.
///
/// It guards against a pass that tested nothing, and it is judged here, after the reads: it does not stand for "the
/// timer was restored by its wake", since the owner's reads load the Clock themselves. On seed 0 the Clock's first
/// file landed during the reads, its wake's load cut by the faults, and on seeds 1 and 2 its wake put it before them;
/// at the end the audit had 63, 30 and 21 changes, the Clock held each time (at
/// main 2874785a27).
fn the_audit_judged_it(run: &Run, place: Place, clock: &str) -> Result<(), Failure> {
    let (actor, world) = (place.record("Clock", clock), run.sim.world());
    let (changes, image) = (world.restorable_changes(), world.restorable_timers(&actor));
    let (rows, fired) = image.map_or((0, 0), |image| (image.rows.len(), image.fired.len()));
    let held = if image.is_some() { "held" } else { "none" };
    let said = format!("{changes} changes; the Clock's {held}, {rows} rows, {fired} fired");
    eprintln!("note: seed {} restorable: {said}", run.swarm.seed);
    // Held implies at least one change, so this alone fails a run in which nothing changed.
    if image.is_none() {
        let why = format!("nothing tested: the timers audit holds no restorable state of the Clock {clock} ({said})");
        return Err(failed(run, why));
    }
    Ok(())
}

/// That a read says the Clock has left `Ticking`, the status its timer fires from.
fn moved_on(answer: &ApiAnswer) -> bool {
    ["Giving", "Holding", "Turned"].iter().any(|one| phase(answer, one))
}

/// That the Clock's log, as its current holder serves it, holds exactly one `fire`. The judge reads after
/// `run.drain`, with no request in flight, and a holder may still have a handler run open on the Clock, whose log reads
/// as none (as roles_crash's judge found, DST job v2-kernel-dst-burndown-20261201T084236Z-93546): the run takes a step
/// and reads again, up to `READ_STEPS` steps, and a log that never reads fails the run.
fn fired_once(run: &mut Run, place: Place, clock: &str) -> Result<(), Failure> {
    let actor = place.record("Clock", clock);
    let mut read = Ok(None);
    for _ in 0..READ_STEPS {
        read = moves_of(run, &actor);
        if !matches!(read, Ok(None)) {
            break;
        }
        run.steps(1)?;
    }
    let moves = match read {
        Ok(Some(moves)) => moves,
        Ok(None) => {
            let why = format!("the Clock {clock}'s log did not read on its holder in {READ_STEPS} steps");
            return Err(failed(run, why));
        }
        Err(why) => {
            let why = format!("the Clock {clock}'s log read as {why}");
            return Err(failed(run, why));
        }
    };
    let fires = moves.iter().filter(|action| *action == "fire").count();
    if fires == 1 {
        return Ok(());
    }
    let why = format!("the Clock {clock}'s log holds {fires} fires, where its timer should fire once: {moves:?}");
    Err(failed(run, why))
}

/// The moves of this actor's log, as the node the bucket's owner record names as its holder serves it; `None` while no
/// node holds it or its log does not read there.
fn moves_of(run: &Run, actor: &str) -> Result<Option<Vec<String>>, String> {
    let Some(holder) = run.sim.world().owner(actor).and_then(|(node, _)| node) else {
        return Ok(None);
    };
    run.observed(|seen| {
        let Some(log) = seen.served_log(holder, actor)? else {
            return Ok(None);
        };
        let mut moves = vec![];
        for (_, commit) in log.iter() {
            moves.push(commit.action.as_str().to_owned());
        }
        Ok(Some(moves))
    })
}

/// The made tenant that holds this app: its place, its issuer, and its id.
fn place_of(run: &Run, app: &str) -> Option<(Place, Issuer, String)> {
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let made = run.made.iter().find(|made| made.apps.iter().any(|(_, id)| id == app))?;
    let place = Place {
        tenant: hex(&made.tenant)?,
        app: hex(app)?,
    };
    Some((place, made.issuer.clone(), made.tenant.clone()))
}

/// The freeze's lines, read: `object`, `journal`, `app`, `case`, `wound`, `frozen`, `place` and `made`, as the upgrade
/// proof's freezes are written. It holds one case, a Clock, and was made before that Clock's timer was due, so the
/// timer was armed, not yet fired, when the cluster stopped.
fn read_the_freeze(text: &str) -> Result<Frozen, String> {
    let (mut objects, mut journaled, mut made) = (vec![], vec![], vec![]);
    let (mut app, mut clock, mut wound, mut frozen) = (None, None, None, None);
    for (at, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split(' ').collect();
        let read = match words.as_slice() {
            ["object", key, value] => hex_text(key).zip(hex(value)).map(|one| objects.push(one)),
            ["journal", _, place, bundle, name, file] => hex_text(place)
                .zip(hex_text(name))
                .zip(hex_text(file))
                .map(|((place, name), file)| journaled.push((place, (*bundle).to_owned(), name, file))),
            ["app", id] => {
                app = Some((*id).to_owned());
                Some(())
            }
            ["case", "Clock", id, _, "wind"] => {
                clock = Some((*id).to_owned());
                Some(())
            }
            ["wound", ms] => ms.parse::<u64>().ok().map(|ms| wound = Some(ms)),
            ["frozen", ms] => ms.parse::<u64>().ok().map(|ms| frozen = Some(ms)),
            ["place", ..] => Some(()),
            ["made", ..] => made_of(line).map(|one| made.push(one)),
            _ => None,
        };
        if read.is_none() {
            return Err(format!("its line {} is no line it holds", at + 1));
        }
    }
    let (Some(app), Some(clock), Some(wound), Some(frozen)) = (app, clock, wound, frozen) else {
        return Err("it names no app, no Clock, no wind or no freeze time".to_owned());
    };
    let due = wound.saturating_add(DUE_AFTER_MS);
    if frozen >= due {
        let why = format!("it was made at {frozen} ms, once the Clock's timer was due at {due} ms: nothing was armed");
        return Err(why);
    }
    Ok(Frozen {
        upgraded: Upgraded {
            identity: FROZEN_SEED,
            objects,
            journaled,
            made,
        },
        app,
        clock,
        wound,
    })
}

/// A `made` line: the tenant's id, its apps by their places, as `[(0, "<id>"), ...]`, and its person, as
/// `Some("<id>")` or `None`.
fn made_of(line: &str) -> Option<MadeBefore> {
    let (tenant, rest) = line.strip_prefix("made ")?.split_once(' ')?;
    let (listed, person) = rest.strip_prefix('[')?.split_once("] ")?;
    let mut apps = vec![];
    for one in listed.split("), (") {
        let (at, id) = one.trim_start_matches('(').trim_end_matches(')').split_once(", ")?;
        apps.push((at.parse().ok()?, id.strip_prefix('"')?.strip_suffix('"')?.to_owned()));
    }
    let person = match person {
        "None" => None,
        some => Some(some.strip_prefix("Some(\"")?.strip_suffix("\")")?.to_owned()),
    };
    Some((tenant.to_owned(), apps, person))
}

fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

fn hex_text(text: &str) -> Option<String> {
    String::from_utf8(hex(text)?).ok()
}

/// A read signed by this person at each try, at whichever front its tries reach, sent until `came` holds of its answer:
/// up to `ATTEMPTS` times under the faults, a window apart, and, if none came, `ATTEMPTS` times more once the faults
/// stop. Its last answer.
fn until(
    run: &mut Run,
    (by, path): (&(Issuer, String), &str),
    came: impl Fn(&ApiAnswer) -> bool,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for quiet in [false, true] {
        if quiet {
            run.sim.quiet(&mut run.judge)?;
            run.drain()?;
        }
        for _ in 0..ATTEMPTS {
            let (path, (issuer, subject)) = (path.to_owned(), by.clone());
            let request = Box::new(move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
                front::get(&path, Some(&credential))
            });
            last = run.at_a_front(To::Any, None, request)?;
            if last.as_ref().is_some_and(&came) {
                return Ok(last);
            }
            wait_out_the_window(run)?;
        }
    }
    Ok(last)
}

/// That a read says its record stands in this phase.
fn phase(answer: &ApiAnswer, phase: &str) -> bool {
    front::done(answer) && String::from_utf8_lossy(&answer.body).contains(&format!(r#""phase":"{phase}""#))
}

/// That a read says the Clock's fire's give has ended, either way.
fn ended(answer: &ApiAnswer) -> bool {
    phase(answer, "Turned") || phase(answer, "Holding")
}

/// The window a node's authorizer may decide under the grants it last heard: `GRANTS_ASK_AGAIN` and twice the widest skew,
/// let pass on the run's clock with every node taking steps.
fn wait_out_the_window(run: &mut Run) -> Result<(), Failure> {
    let window = GRANTS_ASK_AGAIN
        .value()
        .0
        .saturating_add(WIDEST_SKEW_MS)
        .saturating_add(WIDEST_SKEW_MS);
    let every = run.swarm.nodes.clone();
    run.sim.pass(window, &every, &mut run.judge)
}

fn said(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

fn failed(run: &Run, message: String) -> Failure {
    Failure {
        seed: run.swarm.seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}
