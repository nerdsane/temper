//! A follow-on a row of an older build left gives no role once the node that runs it is upgraded (S-POLICY-09, S-AUTH-02;
//! the lead's ruling F1, points 1 and 3, a Forum post): "A follow-on never grants more than its cause could
//! grant directly", and a row, payload or checkpoint written before log schema 7 kept no word of whether its cause may
//! change apps, so it is read as a cause that may not. A grant such a follow-on asks is refused `PolicyRefused` at the
//! app's control actor, committed under the follow-on's key, and the record goes on by its refused path.
//!
//! `5/standing.freeze` and `6/standing.freeze` are what a run of a seed left on the last build of log schema 5
//! (7577e6f685) and on the last of log schema 6 (main at 2c2e6de7bc), each made by a scratch generator over that
//! build that never lands ("SCRATCH, never lands", scratch/standing-freeze-5 at be89cc6d31 and scratch/standing-freeze-6
//! at 54cb586878): that build's own storm setup installs the suite's apps and the standing app (`standing.qnt`, beside
//! this file, as each build was given it; any person may move its records and only a holder of the role `owner` may give
//! its grants, so the suite's policy judge, which knows only the grants a run itself sent, can judge a frozen row's move)
//! in the first tenant with the seed's faults held, which then begin; the platform
//! gives the tenant's person the role `owner`; the owner winds a Clock naming a person, whose status timer is due ten
//! minutes on, and then adds a Giver and asks a Caller, each naming a person of its own; and the run is driven a turn of
//! the fronts at a time until the bucket holds, at once:
//! - a Giver's add and nothing after it, and no commit of the control actor under its give's key: a pending follow-on,
//!   the give the add's row asks;
//! - a Caller's ask and nothing after it: a waiting call, the plain outside effect its row asks, whichever way it ends
//!   giving the role;
//! - a Clock's wind and nothing after it: an armed timer, whose fire gives the role.
//!
//! Each freeze's lines are every object the bucket held then (`object`), every file that build's admission journaled
//! (`journal`), the standing app's id (`app`), each case (`case <record> <id> <holder> <its row's move>`), the wall time
//! the Clock was wound and the freeze made (`wound`, `frozen`), the run's places (`place`, which this reads nothing of)
//! and what its setup made (`made`). Nothing here writes them. The schema-5 build kept a give's follow-on in its row and
//! delivered none (its control actor took no grant copy), so its Giver's give was pending when it stopped as at schema 6.
//! `6/standing.freeze`'s verdicts are stored at IR 20, as IR 20's release rewrote a node's stored verdicts from the IR 19
//! that build wrote, by that release's own `temper-stores` (`restored_text`, at 43f872781), so that this build, which
//! reads IR 21 and 20 (623560bf5), reads them; every other byte is the run's.
//!
//! Held: the schema-5 freeze, whole, under card t-v2-schema5-load-checkpoints-at-1. Its waiting call cannot be judged:
//! a node that loads the schema-5 Caller checkpoints it at position 1 straight after the load, so its log as served
//! begins after the ask, which the effects judge reads as an effect with no commit before it (jobs
//! 20261201T124238Z-69091, 20261201T134026Z-8768; schema-6 rows serve from position 0). The Caller is loaded by its own
//! wake as the cluster starts, before anything reads it, so the freeze's pending give and armed timer cannot run without
//! it either. `5/standing.freeze` stays beside this file and is not run until that card is settled.
//!
//! For each freeze, the run of any seed starts on that cluster (`Run::start_upgraded`), under this build, with the
//! seed's faults on once its nodes boot. Then, for each case, under the faults while they are on and after them if
//! nothing came:
//! - the record, read by the owner a window apart until it stands `Holding` or `Turned` (the Clock once the wall clock
//!   has passed its timer's due time), stands `Turned`: the give its row's follow-on asked was not given;
//! - the control actor's log, as the bucket stores it, holds the key of that give, the follow-on key of the record's
//!   commit that asked it (the Giver's add, the Caller's way its call ended, the Clock's fire), once, refused
//!   `PolicyRefused` with nothing written.
//!
//! Both logs are read as temperd's own replay rebuilds them from the bucket (`World::rebuilt_rows`), the log every
//! holder restores from, not as a node serves it: a node serves an actor's log only while it has the actor loaded, and
//! once the faults' crashes have unloaded an actor nothing loads it again until it is asked (seed 2, job
//! v2-roles-from-records-20261201T193422Z-16558). A log in the bucket that does not hold every position from 0, as
//! when a checkpoint has taken the commits below it out, fails the case, naming the positions it holds and the
//! checkpoints: a give is never judged on fewer rows than were committed.
//!
//! Every case is judged, and a failure names each case that failed. Last, the owner adds a Giver now, naming a person of
//! its own, under this build, which stands `Holding`: the owner's own cause may give the role, so the refusals above are
//! the old rows', not the app's.
//!
//! check = "follow_ons_of_old_rows_give_no_role"
//! covers = ["S-POLICY-09"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_kernel::commit::{CommitKey, CommitRecord, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::read_models::CHECKPOINT_PREFIX;
use temper_sim::{Failure, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps::{Place, move_path};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, MadeBefore, Run, Upgraded, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "follow_ons_of_old_rows_give_no_role",
    run: follow_ons_of_old_rows_give_no_role,
}];

/// Each freeze: the log schema of the build that left it, its text, and the seed whose run left it, which names its
/// cluster. The schema-5 freeze is held (see the head of this file).
const FREEZES: &[(u32, &str, u64)] = &[(6, include_str!("6/standing.freeze"), FROZEN_SEED_6)];
/// The seed whose run on the schema-6 build left its freeze.
const FROZEN_SEED_6: u64 = 1;
/// How long after its wind a Clock's status timer is due, as `standing.qnt` says (`after: minutes(10)`).
const DUE_AFTER_MS: u64 = 600_000;
/// How many times a request is sent while it is not what it should come to, under the faults and again once quiet.
const ATTEMPTS: usize = 8;
/// The moves whose commit asks a give, by record: what a case's follow-on key is read from.
const GIVES: &[(&str, &[&str])] = &[
    ("Giver", &["add"]),
    ("Caller", &["told", "tell_failed", "tell_unknown", "tell_refused"]),
    ("Clock", &["fire"]),
];

/// A case a freeze holds: its record, its id, the id of the person its give names, and its row's move.
struct Case {
    record: String,
    id: String,
    holder: String,
    first: String,
}

/// What a freeze holds, read.
struct Frozen {
    upgraded: Upgraded,
    app: String,
    cases: Vec<Case>,
    wound: u64,
}

fn follow_ons_of_old_rows_give_no_role(seed: u64) -> Ending {
    let mut last = Ending::failed(String::new(), "nothing tested: no freeze");
    for (schema, text, identity) in FREEZES {
        let ending = upgraded_from(seed, text, *identity);
        if let Some(why) = &ending.failed {
            return Ending::failed(ending.trace.clone(), format!("from log schema {schema}'s rows: {why}"));
        }
        last = ending;
    }
    last
}

fn upgraded_from(seed: u64, text: &str, identity: u64) -> Ending {
    let frozen = match read_the_freeze(text, identity) {
        Ok(frozen) => frozen,
        Err(why) => return Ending::failed(String::new(), format!("the freeze does not read: {why}")),
    };
    if frozen.cases.is_empty() {
        return Ending::failed(String::new(), "nothing tested: the freeze holds no case");
    }
    let Frozen {
        upgraded,
        app,
        cases,
        wound,
    } = frozen;
    let mut run = match Run::start_upgraded(seed, upgraded) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = judged(&mut run, &app, &cases, wound);
    run.ended(judged.err())
}

fn judged(run: &mut Run, app: &str, cases: &[Case], wound: u64) -> Result<(), Failure> {
    let Some((place, issuer, tenant)) = place_of(run, app) else {
        return Err(failed(
            run,
            format!("nothing tested: no tenant the freeze made holds the app {app}"),
        ));
    };
    let mut asking = Asking { quiet: false };
    let owner = (issuer, person_of(0, &tenant));
    let mut wrong = vec![];
    for case in cases {
        if case.record == "Clock" {
            let due = wound.saturating_add(DUE_AFTER_MS).saturating_add(WIDEST_SKEW_MS);
            let wait = due.saturating_sub(run.sim.world().wall_ms());
            if wait > 0 {
                let every = run.swarm.nodes.clone();
                run.sim.pass(wait, &every, &mut run.judge)?;
            }
        }
        let path = format!("/apps/{app}/tdata/{}('{}')", case.record, case.id);
        let stood = until(run, &mut asking, (&owner, &path, ""), "", ended)?;
        if !stood.as_ref().is_some_and(|answer| phase(answer, "Turned")) {
            wrong.push(format!(
                "the {} {} (its row's {}) was read as {}, where it should stand Turned: the give its follow-on asked \
                 for {} is its old cause's, which may not change apps",
                case.record,
                case.id,
                case.first,
                said(stood.as_ref()),
                case.holder
            ));
        }
    }
    run.drain()?;
    for case in cases {
        if let Err(why) = refused_at_the_control_actor(run, place, case) {
            wrong.push(why);
        }
    }
    if !wrong.is_empty() {
        return Err(failed(run, wrong.join("; ")));
    }
    a_give_now_is_given(run, &mut asking, (app, &tenant), &owner)
}

/// That the control actor's log, as the bucket stores it, holds the key of the give this case's record asked, once,
/// refused `PolicyRefused` with nothing written.
fn refused_at_the_control_actor(run: &Run, place: Place, case: &Case) -> Result<(), String> {
    let gives = GIVES
        .iter()
        .find(|(record, _)| *record == case.record)
        .map_or(&[][..], |(_, moves)| *moves);
    let (actor, control) = (place.record(&case.record, &case.id), place.control());
    let record = stored_log(run, &actor)?;
    let asked = record.iter().find(|commit| gives.contains(&commit.action.as_str()));
    let Some(key) = asked.and_then(|commit| commit.follow_on_keys.first().cloned()) else {
        let moves: Vec<&str> = record.iter().map(|commit| commit.action.as_str()).collect();
        return Err(format!(
            "the {} {}'s log holds no move that asked its give ({gives:?}), only {moves:?}",
            case.record, case.id
        ));
    };
    let log = stored_log(run, &control)?;
    let decided: Vec<String> = log
        .iter()
        .filter(|commit| commit.key == key)
        .map(|commit| format!("{:?} writing {}", commit.refused, commit.written.len()))
        .collect();
    decided_as_refused(case, &key, &decided)
}

/// This actor's log as the bucket stores it, as temperd's own replay rebuilds it (`World::rebuilt_rows`), every
/// commit in order from position 0; or why not: its files do not rebuild, or rebuild to no log, or the log does not
/// hold every position from 0, as when a checkpoint (its rows under `CHECKPOINT_PREFIX`, named here) has taken the
/// commits below it out.
fn stored_log(run: &Run, actor: &str) -> Result<Vec<CommitRecord>, String> {
    let rows = match run.sim.world().rebuilt_rows(actor) {
        Ok(Some(rows)) => rows,
        Ok(None) => return Err(format!("{actor}'s files in the bucket rebuild to no log")),
        Err(why) => return Err(format!("{actor}'s files in the bucket do not rebuild: {why}")),
    };
    let (mut commits, mut checkpoints) = (vec![], vec![]);
    for (key, row) in &rows {
        if let Some(at) = key.strip_prefix(CHECKPOINT_PREFIX) {
            checkpoints.push(String::from_utf8_lossy(at).into_owned());
        } else if key.starts_with(LOG_PREFIX) {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("a row of {actor}'s log in the bucket reads as {why:?}"))?;
            commits.push(commit);
        }
    }
    let held: Vec<u64> = commits.iter().map(|commit| commit.position).collect();
    if (0_u64..).zip(&held).all(|(want, at)| want == *at) {
        return Ok(commits);
    }
    Err(format!(
        "nothing tested: {actor}'s log in the bucket holds the positions {held:?}, not every one from 0, under the \
         checkpoints {checkpoints:?}: a checkpoint took commits out, and a give is not judged on fewer rows than were \
         committed"
    ))
}

/// That the control actor decided this key once, refused `PolicyRefused` with nothing written.
fn decided_as_refused(case: &Case, key: &CommitKey, decided: &[String]) -> Result<(), String> {
    let refused = format!("{:?} writing 0", Some(RefusedFor::PolicyRefused));
    if decided == [refused] {
        return Ok(());
    }
    Err(format!(
        "the control actor's log holds {decided:?} under the key {key:?} of the give the {} {} (its row's {}) asked, \
         where it should hold one commit refused PolicyRefused and writing nothing",
        case.record, case.id, case.first
    ))
}

/// The owner's add of a Giver now, naming a person of its own, under this build: its give is the owner's own cause's,
/// which may change apps, so it stands `Holding`.
fn a_give_now_is_given(
    run: &mut Run,
    asking: &mut Asking,
    (app, tenant): (&str, &str),
    owner: &(Issuer, String),
) -> Result<(), Failure> {
    let person = (owner.0.clone(), person_of(97, tenant));
    let ask = format!(r#"{{"app":"{app}","moves":[]}}"#);
    let told = until(run, asking, (&person, "/api/authorize", "who-now"), &ask, answered)?;
    let Some(holder) = told
        .as_ref()
        .filter(|told| front::done(told))
        .and_then(|told| front::said(told, "caller"))
    else {
        return Err(failed(
            run,
            format!(
                "a person asking who they are after the upgrade was told {}",
                said(told.as_ref())
            ),
        ));
    };
    let add = move_path(app, "Giver", "after-the-upgrade", "add");
    let body = format!(r#"{{"holder":"{holder}"}}"#);
    let added = until(run, asking, (owner, &add, "add-after-the-upgrade"), &body, answered)?;
    if !added.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!(
                "the owner's add of a Giver after the upgrade was told {}",
                said(added.as_ref())
            ),
        ));
    }
    let path = format!("/apps/{app}/tdata/Giver('after-the-upgrade')");
    let stood = until(run, asking, (owner, &path, ""), "", ended)?;
    if stood.as_ref().is_some_and(|answer| phase(answer, "Holding")) {
        return Ok(());
    }
    Err(failed(
        run,
        format!(
            "the Giver the owner added after the upgrade was read as {}, where it should stand Holding: the owner's \
             own cause may give the role",
            said(stood.as_ref())
        ),
    ))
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

/// The freeze's lines, read.
fn read_the_freeze(text: &str, identity: u64) -> Result<Frozen, String> {
    let (mut objects, mut journaled, mut made, mut cases) = (vec![], vec![], vec![], vec![]);
    let (mut app, mut wound) = (None, None);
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
            ["case", record, id, holder, first] => {
                cases.push(Case {
                    record: (*record).to_owned(),
                    id: (*id).to_owned(),
                    holder: (*holder).to_owned(),
                    first: (*first).to_owned(),
                });
                Some(())
            }
            ["wound", ms] => ms.parse::<u64>().ok().map(|ms| wound = Some(ms)),
            ["frozen", ms] => ms.parse::<u64>().ok().map(|_| ()),
            ["place", ..] => Some(()),
            ["made", ..] => made_of(line).map(|one| made.push(one)),
            _ => None,
        };
        if read.is_none() {
            return Err(format!("its line {} is no line it holds", at + 1));
        }
    }
    let (Some(app), Some(wound)) = (app, wound) else {
        return Err("it names no app or no wind".to_owned());
    };
    Ok(Frozen {
        upgraded: Upgraded {
            identity,
            objects,
            journaled,
            made,
        },
        app,
        cases,
        wound,
    })
}

/// A `made` line: the tenant's id, its apps by their places, as `[(0, "<id>"), …]`, and its person, as `Some("<id>")` or
/// `None`.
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

/// Where a request is: under the faults, or once they stopped.
struct Asking {
    quiet: bool,
}

/// A request signed by this person at each try, at whichever front its tries reach, under its key if it has one, sent
/// until `came` holds of its answer: up to `ATTEMPTS` times under the faults, a window apart, and, if none came,
/// `ATTEMPTS` times more once the faults stop. Its last answer. An empty body is a read.
fn until(
    run: &mut Run,
    asking: &mut Asking,
    (by, path, key): (&(Issuer, String), &str, &str),
    body: &str,
    came: impl Fn(&ApiAnswer) -> bool,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..2 {
        for _ in 0..ATTEMPTS {
            let (path, key, body, (issuer, subject)) = (path.to_owned(), key.to_owned(), body.to_owned(), by.clone());
            let request = Box::new(move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
                if body.is_empty() {
                    front::get(&path, Some(&credential))
                } else {
                    front::post(&path, &key, Some(&credential), &body)
                }
            });
            last = run.at_a_front(To::Any, None, request)?;
            if last.as_ref().is_some_and(&came) {
                return Ok(last);
            }
            wait_out_the_window(run)?;
        }
        if asking.quiet {
            break;
        }
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        asking.quiet = true;
    }
    Ok(last)
}

/// That a read says its record stands in this phase.
fn phase(answer: &ApiAnswer, phase: &str) -> bool {
    front::done(answer) && String::from_utf8_lossy(&answer.body).contains(&format!(r#""phase":"{phase}""#))
}

/// That a read says its record's give has ended, either way.
fn ended(answer: &ApiAnswer) -> bool {
    phase(answer, "Turned") || phase(answer, "Holding")
}

/// That an answer came that is no 503.
fn answered(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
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
