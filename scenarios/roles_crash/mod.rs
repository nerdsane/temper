//! A role's give survives its record's node dying between the move's commit and the grant's delivery (S-WORK-09, the
//! lead's condition (a), a Forum post): the follow-on is delivered from the log, keyed by the follow-on, so
//! the record's next holder sends it again and the control actor applies it once.
//!
//! The run installs the founders (`apps::founders`) with the seed's faults held, which then begin; the platform gives the
//! tenant's person the role `owner`. The owner's add of a Founder record naming another person of the tenant is begun
//! and left in flight, and the run is driven a turn of the fronts at a time. At the first turn after which the shell has
//! heard the add committed while the control actor's current holder's log (the one the bucket's owner record names)
//! reads at no higher position than before the add, the record's current holder crashes and boots again: the add
//! committed and its grant had not committed at the control actor. A copy of the grant sent before the crash may still
//! arrive, and the boot may give the record back to the same node, so a pass shows the give applied once across the
//! crash, not that another node sent it again. Under the seed's faults a try may not place this (the control actor
//! moved first, or the add ended with no commit heard); up to `TRIES` records are tried, each a fresh one.
//!
//! Whether a copy sent before that crash still arrives is the seed's luck, so a second crash is placed where a copy
//! sent again always meets a grant already applied (the B6 review's finding 4, a Forum post): fresh records
//! are tried, with the run drained before each, until the control actor's log stands one higher than before the add (its
//! grant committed) while the record's own log still reads its add alone (the answer not yet heard), and the bucket's
//! files hold the grant (its run released, so no crash undoes it, wherever the control actor is held: F4, Forum
//! a Forum post); then the record's current holder crashes and boots again. The record's next holder sends its
//! grant again, and the control actor must
//! answer it from the commit it holds under the copy's key. A seed that places either crash on none of its tries fails
//! as nothing tested. It holds the run to:
//! - each record whose add committed comes to stand `Holding` at position 1: its add and one outcome, the give applied;
//! - the control actor's log stands one position higher per committed add than before them: each grant applied once;
//! - each crashed record's person then reads the owner's paper, which only a founder or owner reads.
//!
//! Each read is sent again while it is told 503 or nothing, under the faults while they are on, and after them if
//! nothing came (`super::until`'s shape, kept here as this scenario's own).
//!
//! check = "a_give_survives_a_crash_before_its_delivery"
//! covers = ["S-WORK-09"]
//! route = "dst"

use temper_api::ApiAnswer;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::GRANTS_ASK_AGAIN;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::WriteOutcome;
use temper_sim::{Failure, Step, WIDEST_SKEW_MS};

use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::invariant::decoded_row;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use crate::{Ending, Entry};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_give_survives_a_crash_before_its_delivery",
    run: a_give_survives_a_crash_before_its_delivery,
}];

/// How many fresh records are tried for one whose node dies between its commit and its delivery.
const TRIES: usize = 12;
/// How many steps one try drives, at most, waiting for the add's commit.
const STEPS: usize = 20_000;
/// How many times a read is sent while it is not what it should come to: under the faults, and again once they stop.
const ATTEMPTS: usize = 8;
const PAPER: &str = "plan";
const WORDS: &str = "only founders read this";

pub fn a_give_survives_a_crash_before_its_delivery(seed: u64) -> Ending {
    let mut run = match apps::founders()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|founders| Run::start_set_up_before_the_faults(seed, vec![("founders", founders)]))
    {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = survived(&mut run);
    run.ended(judged.err())
}

fn survived(run: &mut Run) -> Result<(), Failure> {
    let Some(place) = run.more.first().copied().flatten() else {
        return Err(failed(run, "nothing tested: the founders are not installed".to_owned()));
    };
    let hex = |id: &str| u128::from_str_radix(id, 16).ok();
    let Some((app, made)) = run
        .made
        .iter()
        .find(|made| hex(&made.tenant) == Some(place.tenant))
        .and_then(|made| {
            let app = made.apps.iter().find(|(_, id)| hex(id) == Some(place.app))?;
            Some((app.1.clone(), made.clone()))
        })
    else {
        return Err(failed(
            run,
            "nothing tested: the founders' tenant made no such app".to_owned(),
        ));
    };
    let seed = run.swarm.seed;
    let mut quiet = false;
    let platform = run.platform.clone();
    let issuer = made.issuer.clone();
    let owner_subject = person_of(0, &made.tenant);

    let grants = format!("/tenants/{}/apps/{app}/grants", made.tenant);
    let body = format!(
        r#"{{"issuer":"{}","subject":"{owner_subject}","role":"owner"}}"#,
        issuer.name
    );
    let by_platform = move |now_ms: u64| platform.signed(&Claims::of("platform", "operator", now_ms));
    let given = until(
        run,
        &mut quiet,
        (&by_platform, &grants, &format!("owner-{seed}"), &body),
        answered,
    )?;
    if !given.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the platform's give of owner was told {}", said(given.as_ref())),
        ));
    }
    wait_out_the_window(run)?;
    let as_owner = {
        let (issuer, subject) = (issuer.clone(), owner_subject.clone());
        move |now_ms: u64| issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms))
    };
    let write = apps::move_path(&app, "Paper", PAPER, "write");
    let words = format!(r#"{{"words":"{WORDS}"}}"#);
    let wrote = until(
        run,
        &mut quiet,
        (&as_owner, &write, &format!("paper-{seed}"), &words),
        answered,
    )?;
    if !wrote.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            format!("the owner's paper was told {}", said(wrote.as_ref())),
        ));
    }

    let ask = format!(r#"{{"app":"{app}","moves":[]}}"#);
    let control = place.control();
    run.drain()?;
    let (first, first_steps) = most_commits_once_read(run, &control)?;
    let Some(first) = first else {
        return Err(failed(
            run,
            "nothing tested: no node's log of the control actor reads".to_owned(),
        ));
    };
    let mut placed = vec![];
    let mut missed = vec![];
    let mut begun = vec![];
    let mut tried = 0..;
    for window in [Window::BeforeTheGrant, Window::AfterTheGrant] {
        let mut this = None;
        for at in tried.by_ref().take(TRIES) {
            let id = format!("crash-{at}");
            let actor = place.record("Founder", &id);
            // Each try names a person of its own, as a record per founder does: a second give of a role its person
            // holds is no fresh give. The id they go by, as the front tells a person signing in: a move begun at the
            // front carries the holder by id, as the record keeps it.
            let as_holder = {
                let (issuer, subject) = (issuer.clone(), person_of(at + 1, &made.tenant));
                move |now_ms: u64| issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms))
            };
            let told = until(
                run,
                &mut quiet,
                (&as_holder, "/api/authorize", &format!("who-{seed}-{at}"), &ask),
                answered,
            )?;
            let Some(holder) = told
                .as_ref()
                .filter(|told| front::done(told))
                .and_then(|told| front::said(told, "caller"))
            else {
                missed.push(format!(
                    "{window:?} try {at}: its person asking who they are was told {}",
                    said(told.as_ref())
                ));
                continue;
            };
            // A crash after the grant waits for the control actor's log to stand one higher, so nothing else is left in
            // flight to move it first.
            if window == Window::AfterTheGrant {
                run.drain()?;
            }
            // A log a handler has open reads as none: then the highest position seen before this try.
            let before = most_commits(run, &control)?.map_or(first, |now| now.max(first));
            let request = apps::a_move(
                place,
                ("Founder", &id),
                ("add", vec![("holder".to_owned(), apps::text(&holder))]),
                apps::caller(place.tenant, CallerKind::Person),
                &format!("crash-add-{seed}-{at}"),
            )
            .map_err(|why| failed(run, why))?;
            run.begin(To::Any, &request)?;
            begun.push(id.clone());
            match crash_after_its_commit(run, (&actor, &control), before, window)? {
                Ok(node) => {
                    this = Some(Placed {
                        window,
                        id,
                        node,
                        as_holder,
                    });
                    break;
                }
                Err(why) => missed.push(format!("{window:?} try {at}: {why}")),
            }
        }
        let Some(crash) = this else {
            return Err(failed(
                run,
                format!(
                    "nothing tested: no try placed a crash after an add committed {} ({})",
                    window.when(),
                    missed.join("; ")
                ),
            ));
        };
        placed.push(crash);
    }
    let crashes = placed.iter().map(Placed::says).collect::<Vec<_>>().join(", and ");

    // Every record begun that exists comes to hold, each by its add and one outcome; the crashed ones, whose commits the
    // shell heard, are the ones this run is for. An add the faults ended uncommitted made no record and gives nothing;
    // one they ended unknown may have committed, so what counts is the record.
    run.drain()?;
    let mut committed = 0_u64;
    let crashed = |one: &String| placed.iter().any(|crash| crash.id == *one);
    // The crashed records first, so a failure names the ones this run is for before any other try's.
    let crashed_first = begun
        .iter()
        .filter(|one| crashed(one))
        .chain(begun.iter().filter(|one| !crashed(one)));
    for one in crashed_first {
        let founder = format!("/apps/{app}/tdata/Founder('{one}')");
        let holding = |answer: &ApiAnswer| {
            front::done(answer) && String::from_utf8_lossy(&answer.body).contains(r#""phase":"Holding""#)
        };
        let missing = |answer: &ApiAnswer| {
            answer.status == 404 && String::from_utf8_lossy(&answer.body).contains("no_such_record")
        };
        let stood = until(run, &mut quiet, (&as_owner, &founder, "", ""), |answer| {
            holding(answer) || missing(answer) || String::from_utf8_lossy(&answer.body).contains(r#""phase":"Turned""#)
        })?;
        if !crashed(one) && stood.as_ref().is_some_and(missing) {
            continue;
        }
        committed = committed.saturating_add(1);
        let once = stood.as_ref().is_some_and(|answer| {
            holding(answer) && String::from_utf8_lossy(&answer.body).contains(r#""position":1,"#)
        });
        if !once {
            return Err(failed(
                run,
                format!(
                    "{crashes}, and Founder {one} was read as {}, where it should stand Holding at position 1 (its add \
                     and one outcome)",
                    said(stood.as_ref())
                ),
            ));
        }
    }
    run.drain()?;
    let after = held_commits(run, (&control, &app), &by_platform)?;
    let gives = committed;
    // Every add counted was begun after the first read, whichever step it was read at.
    eprintln!(
        "note: the control actor's log read at position {first} after {first_steps} steps, before any add was begun, \
         and at {after:?} once they were over, for {gives} gives begun after the first read"
    );
    if after != first.checked_add(gives) {
        return Err(failed(
            run,
            format!(
                "{crashes}, and the control actor's log went from position {first} to {after:?} for {gives} gives, \
                 where each grant should be applied exactly once (its holder now: {:?})",
                holder_of(run, &control)
            ),
        ));
    }
    let paper = format!("/apps/{app}/tdata/Paper('{PAPER}')");
    let shows = |answer: &ApiAnswer| front::done(answer) && String::from_utf8_lossy(&answer.body).contains(WORDS);
    for crash in &placed {
        let read = until(run, &mut quiet, (&crash.as_holder, &paper, "", ""), shows)?;
        if !read.as_ref().is_some_and(shows) {
            return Err(failed(
                run,
                format!(
                    "{crashes}, and its holder's read of the paper, once Founder {} held, was told {}, where it should \
                     show its words",
                    crash.id,
                    said(read.as_ref())
                ),
            ));
        }
    }
    Ok(())
}

/// Where a try's crash falls, both after the add committed and before the record heard its grant's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    /// Before the grant committed at the control actor: a copy sent before the crash may still arrive.
    BeforeTheGrant,
    /// After the grant committed at the control actor under the add's follow-on key: the record's next holder's copy
    /// meets that key held.
    AfterTheGrant,
}

impl Window {
    fn when(self) -> &'static str {
        match self {
            Self::BeforeTheGrant => "and before its grant reached the control actor",
            Self::AfterTheGrant => {
                "and its grant committed at the control actor under the add's follow-on key, before the record heard \
                 the answer"
            }
        }
    }
}

/// A crash a try placed: where, on which record, the node that held it, and how that record's person signs.
struct Placed<F> {
    window: Window,
    id: String,
    node: u64,
    as_holder: F,
}

impl<F> Placed<F> {
    fn says(&self) -> String {
        format!(
            "node {} died after the add of Founder {} committed {}",
            self.node,
            self.id,
            self.window.when()
        )
    }
}

/// The highest position the control actor's current holder's log holds once the run is quiet. An idle actor unloads, and
/// its holder then serves no log of it, so while none reads, the platform reads the app's status, which its control actor
/// decides (`ControlRequest::MayRead`) and so loads, up to `ATTEMPTS` times: `None` only if none read after them.
fn held_commits(
    run: &mut Run,
    (control, app): (&str, &str),
    by_platform: &(impl Fn(u64) -> String + Clone + 'static),
) -> Result<Option<u64>, Failure> {
    for _ in 0..ATTEMPTS {
        if let Some(now) = most_commits(run, control)? {
            return Ok(Some(now));
        }
        let (sign, path) = (by_platform.clone(), format!("/status/{app}"));
        let request = Box::new(move |now_ms: u64| front::get(&path, Some(&sign(now_ms))));
        run.at_a_front(To::Any, None, request)?;
    }
    most_commits(run, control)
}

/// Drive the run a turn of the fronts at a time (`Run::a_turn`, which carries the begun add) until the shell hears the
/// add committed: then, once the control actor's log reads, if it stands where `window` says (before the grant: at no
/// higher position than `before`; after it: one higher, holding the add's grant, while the record's own log reads its add
/// alone), the node that holds this record crashes and boots again, and it is named. Otherwise why this try placed
/// nothing.
fn crash_after_its_commit(
    run: &mut Run,
    (actor, control): (&str, &str),
    before: u64,
    window: Window,
) -> Result<Result<u64, String>, Failure> {
    let mut heard = false;
    for _ in 0..STEPS {
        // A turn of the fronts takes a step of the run only while a request is in flight, so once the add's commit is
        // heard a crash after the grant waits on the run's own steps (`Run::steps`) for the grant to come.
        if heard && window == Window::AfterTheGrant {
            run.steps(1)?;
        } else if run.a_turn()? == 0 && !heard_committed(run, actor) {
            return Ok(Err(format!(
                "the add ended with no commit heard ({})",
                heard_of(run, actor)
            )));
        }
        if !heard_committed(run, actor) {
            continue;
        }
        heard = true;
        // A log a handler has open reads as none: the next turn reads it again.
        let Some(now) = most_commits(run, control)? else {
            continue;
        };
        match window {
            Window::BeforeTheGrant if now != before => {
                return Ok(Err(format!(
                    "the control actor's log moved ({before} to {now}) by the add's commit"
                )));
            }
            Window::BeforeTheGrant => {}
            Window::AfterTheGrant if now == before => continue,
            Window::AfterTheGrant if Some(now) != before.checked_add(1) => {
                return Ok(Err(format!(
                    "the control actor's log moved from {before} to {now}, past the add's grant alone"
                )));
            }
            Window::AfterTheGrant => match applied_unheard(run, (actor, control))? {
                None => continue,
                Some(Err(why)) => return Ok(Err(why)),
                Some(Ok(())) => {}
            },
        }
        let Some(node) = holder_of(run, actor) else {
            return Ok(Err("no node held the record once its commit was heard".to_owned()));
        };
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
        return Ok(Ok(node));
    }
    Ok(Err(format!(
        "the add had not committed, or its grant not been applied unheard, after {STEPS} steps"
    )))
}

/// For a crash after the grant: that the record's own log reads its add alone, at position 0 (its answer not heard), and
/// the control actor's current holder's log holds one commit under that add's follow-on key, each log read on the node
/// the bucket's owner record names; and the control actor's files in the bucket hold
/// that commit too (the grant applied and released). `None` while either log does not read (one a handler has open reads
/// as none) or the files do not hold the grant yet, so the next step reads them again.
fn applied_unheard(run: &Run, (actor, control): (&str, &str)) -> Result<Option<Result<(), String>>, Failure> {
    let (Some(at_record), Some(at_control)) = (holder_of(run, actor), holder_of(run, control)) else {
        return Ok(None);
    };
    let served = run.observed(|seen| {
        let (Some(record), Some(log)) = (
            seen.served_log(at_record, actor)?,
            seen.served_log(at_control, control)?,
        ) else {
            return Ok::<_, String>(None);
        };
        let positions: Vec<u64> = record.iter().map(|(_, commit)| commit.position).collect();
        if positions != [0] {
            return Ok(Some(Err(format!(
                "the record's log read at positions {positions:?} once its grant was applied, its answer heard before \
                 a crash could fall between"
            ))));
        }
        let add = record.iter().find(|(_, commit)| commit.action.as_str() == "add");
        let Some(key) = add.and_then(|(_, commit)| commit.follow_on_keys.first().cloned()) else {
            return Ok(Some(Err(
                "the record's log holds no add with a follow-on's key".to_owned()
            )));
        };
        let held = log.iter().filter(|(_, commit)| commit.key == key).count();
        Ok(Some(if held == 1 {
            Ok(key)
        } else {
            Err(format!(
                "the control actor's log stood one higher and held {held} commits under the add's follow-on key"
            ))
        }))
    });
    let key = match served.map_err(|why| failed(run, format!("the logs read as {why}")))? {
        Some(Ok(key)) => key,
        Some(Err(why)) => return Ok(Some(Err(why))),
        None => return Ok(None),
    };
    // A served row may be one its run has not released yet, which a crash undoes, as seed 1's did (F4): the grant counts
    // as applied only once the bucket's files hold it, as temperd's own replay rebuilds them, and its answer leaves only
    // after that release.
    let rebuilt = run
        .sim
        .world()
        .rebuilt_rows(control)
        .map_err(|why| failed(run, format!("the control actor's files did not rebuild: {why}")))?
        .unwrap_or_default();
    let mut durable = 0_usize;
    for (_, row) in rebuilt.iter().filter(|(row_key, _)| row_key.starts_with(LOG_PREFIX)) {
        let commit = decoded_row(at_control, control, row).map_err(|why| failed(run, why))?;
        if commit.key == key {
            durable = durable.saturating_add(1);
        }
    }
    Ok(match durable {
        0 => None,
        1 => Some(Ok(())),
        more => Some(Err(format!(
            "the control actor's files held {more} commits under the add's follow-on key"
        ))),
    })
}

/// The node the bucket's owner record names as this actor's holder now (`World::owner`), if it names one: never a
/// replaced holder whose copy is still on its disk.
fn holder_of(run: &Run, actor: &str) -> Option<u64> {
    run.sim.world().owner(actor).and_then(|(node, _)| node)
}

/// [`most_commits`] once a log of the control actor reads. The judge's reads come after `run.drain`, with no request in
/// flight, and a holder may still have a handler run open on the actor, whose log reads as none (DST job
/// v2-kernel-dst-burndown-20261201T084236Z-93546: seeds 2, 12 and 18 at 483495a1a8, the holder named by the owner record
/// with `run_open`): the run takes a step and reads again, up to `STEPS` steps, as one try waits for its commit. `None`
/// only if none read in all of them, which the judge fails. With the steps taken before it read.
fn most_commits_once_read(run: &mut Run, control: &str) -> Result<(Option<u64>, usize), Failure> {
    for taken in 0..STEPS {
        if let Some(most) = most_commits(run, control)? {
            return Ok((Some(most), taken));
        }
        run.steps(1)?;
    }
    Ok((most_commits(run, control)?, STEPS))
}

/// The highest position the control actor's current holder's log holds, a position because compaction takes rows out
/// and never a position; `None` while no node holds it or its holder's log does not read (one a handler has open reads
/// as none). A replaced holder's older copy is never read, so its position is never taken for the actor's.
fn most_commits(run: &Run, control: &str) -> Result<Option<u64>, Failure> {
    let Some(holder) = holder_of(run, control) else {
        return Ok(None);
    };
    let read = run.observed(|seen| {
        let log = seen.served_log(holder, control)?;
        Ok::<_, String>(log.and_then(|log| log.iter().map(|(_, commit)| commit.position).max()))
    });
    read.map_err(|why| failed(run, format!("the control actor's log read as {why}")))
}

/// What the shell heard of asks to this actor, and of the last few asks to any, for a try that placed nothing.
fn heard_of(run: &Run, actor: &str) -> String {
    let said = |heard: &crate::suite::invariant::Heard| {
        let outcome = heard.ended.as_ref().and_then(|ended| ended.write_outcome());
        format!("{} {:?} {outcome:?}", heard.actor, heard.is)
    };
    let own: Vec<String> = run
        .judge
        .heard
        .iter()
        .filter(|heard| heard.actor == actor)
        .map(said)
        .collect();
    let last: Vec<String> = run.judge.heard.iter().rev().take(3).map(said).collect();
    format!("asked {actor}: {own:?}; last asks: {last:?}")
}

/// Whether the shell heard a write to this actor end committed (S-COMMIT-02): the caller was told so.
fn heard_committed(run: &Run, actor: &str) -> bool {
    run.judge.heard.iter().any(|heard| {
        heard.actor == actor
            && heard
                .ended
                .as_ref()
                .and_then(|ended| ended.write_outcome())
                .is_some_and(|outcome| matches!(outcome, WriteOutcome::Committed { .. }))
    })
}

/// A request signed at each try, sent until `came` holds of its answer: up to `ATTEMPTS` times under the faults, a
/// window apart, and as many once they stop if none came. An empty body is a read.
fn until(
    run: &mut Run,
    quiet: &mut bool,
    (sign, path, key, body): (&(impl Fn(u64) -> String + Clone + 'static), &str, &str, &str),
    came: impl Fn(&ApiAnswer) -> bool,
) -> Result<Option<ApiAnswer>, Failure> {
    let mut last = None;
    for _ in 0..2 {
        for _ in 0..ATTEMPTS {
            let (sign, path, key, body) = (sign.clone(), path.to_owned(), key.to_owned(), body.to_owned());
            let request = Box::new(move |now_ms: u64| {
                let credential = sign(now_ms);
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
        if *quiet {
            break;
        }
        run.sim.quiet(&mut run.judge)?;
        run.drain()?;
        *quiet = true;
    }
    Ok(last)
}

fn answered(answer: &ApiAnswer) -> bool {
    !front::unavailable(answer)
}

/// The window a node's door may decide under the grants it last heard, let pass with every node taking steps.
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
