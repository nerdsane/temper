//! A held app originates nothing but its importer's own import moves until it is served (task
//! t-v2-held-app-originates-nothing, S-EVOLVE-15 as focus ruled it): while the platform holds an app, every caller's
//! move other than the importer's import moves is refused, typed as held, and commits nothing; no module run starts or
//! makes its next call; no outside call leaves; reads still answer. Once served, the same move commits, and its run and
//! its outside call each happen once. Today only an app's timers wait while it is held (served.rs `waits_while_held`).
//!
//! The storm's tenant and apps are set up through the front before the seed's faults, with the pager
//! (scenarios/suite/apps/pager.qnt) beside them, whose one move `ask` runs a calling module that calls one destination,
//! keeper.declared.example, in the run's one outside world; then, with the faults on:
//! - a person of the tenant asks a page, and the run goes on until its module's answer has ended it;
//! - the platform holds the pager;
//! - the person asks a new page, and asks the first page again, each under its own key;
//! - the run goes on for as long as any wait on it may take (`wait_bound_ms`), hearing every event, and the first page
//!   is read;
//! - the platform serves the pager, and the run is made quiet;
//! - the person asks the new page, and the first page again, under new keys, and the run goes on until each has ended.
//!
//! Every ask it judges is sent again under its same key after a 503, as a client told to come back sends it, and once
//! twenty in a row are, again once the run is quiet (`answered`).
//!
//! It holds the run to:
//! - while held, each of the two asks is answered with a refusal, not done, and typed held: its code `app_held`
//!   (`HELD_CODE`), so a refusal of any other kind, or a 503, is not taken for it (the plant this catches: a held app's
//!   move answered with the policy's refusal instead);
//! - no move of either page commits, and no timer of either starts, from the hold's answer until the serve is asked;
//! - the destination hears no request of either page in that time;
//! - the first page is read while held;
//! - the hold and the serve are each answered done;
//! - once served, each ask is done, each page's module run ends it once (one more end in its history), and the
//!   destination hears that run's first call of each page at most once, and once if the page was answered.
//!
//! It says nothing was tested when the hold was never answered. The first page is judged only once its run ended before
//! the hold; one still running then is left out, and said so (a write in flight at the hold is
//! t-v2-hold-stops-all-work's case). Sends to another app are not covered: the pager sends none.
//!
//! check = "a_held_app_originates_nothing_until_served"
//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A held app's work already under way pauses, and goes on once it is served (S-EVOLVE-15's PAUSE): with the pager set
//! up, its ingress's deadline 30 s, the run quiet and each node booted again so its life finds the pager, the destination
//! is set to answer a page's first call 12 s late, well past the hold's answer and inside that deadline, and its second
//! at once. A person asks the page; once the destination hears its first call, the platform holds the pager, and the
//! run goes on for a wait bound; then the platform serves it, and the run goes on until the page's run ends. It holds
//! the run to: the first call heard before the hold is answered (else nothing was tested), no second call heard while
//! held and the page still Asked, and once served exactly one second call heard, one first call in all, one end of the
//! page's run, and the page Answered once. The plant it catches: `egress_call` skips the held check.
//!
//! check = "a_held_apps_run_under_way_waits_until_served"
//! covers = ["S-WORK-03"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{self, Run};
use temper_api::ApiAnswer;
use temper_sim::outside::Heard;
use temper_sim::outside::{Answer, Turn};
use temper_sim::{Event, Failure};

use super::answered;

const STEPS_BETWEEN_LOOKS: usize = 200;
/// The page asked before the hold, and the one first asked while it is held.
const BEFORE: &str = "page-before";
const NEW: &str = "page-new";
/// The code a caller's move refused for its app held carries in the front's answer (`RefusedFor::AppHeld`): a refusal
/// of any other code, or a 503, is not the held one.
const HELD_CODE: &str = "app_held";
/// The moves only the module's answer makes, one of which ends each run (pager.qnt's `pager_paths`).
const ENDS: [&str; 3] = ["took", "call_failed", "call_refused"];

pub fn a_held_app_originates_nothing_until_served(seed: u64) -> Ending {
    let pager = match apps::pager() {
        Ok(pager) => pager,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("pages", pager)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = until_served(&mut run, seed).err();
    run.ended(failure)
}

fn failed(run: &Run, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: run.sim.world().transition(),
        message,
        trace: run.sim.trace_hash(),
    }
}

fn shown(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// How many moves of `action` a record's `$history` holds.
fn moves_of(answer: &ApiAnswer, action: &str) -> usize {
    String::from_utf8_lossy(&answer.body)
        .matches(&format!(r#""action":"{action}","time":"#))
        .count()
}

/// The path a page's module calls at the destination, its own.
fn called(id: &str) -> String {
    format!("held-{id}")
}

/// The requests the destination heard since the first `from`, of these pages, by method and target.
fn heard_of(run: &Run, from: usize, ids: &[&str]) -> Vec<(String, String)> {
    let of = |heard: &Heard| ids.iter().any(|id| heard.target.contains(&called(id)));
    let heard = run.sim.world().outside_heard_since(from);
    heard
        .iter()
        .filter(|heard| of(heard))
        .map(|heard| (heard.method.clone(), heard.target.clone()))
        .collect()
}

fn heard_so_far(run: &Run) -> usize {
    run.sim.world().outside_heard_since(0).len()
}

/// How many runs have ended this page, as its `$history` says, or none if it was not read.
fn ends(history: Option<&ApiAnswer>) -> usize {
    history.map_or(0, |answer| ENDS.iter().map(|end| moves_of(answer, end)).sum())
}

/// That the front answered a move refused as held, by its code.
fn typed_held(answer: Option<&ApiAnswer>) -> bool {
    answer.and_then(|answer| front::said(answer, "code")).as_deref() == Some(HELD_CODE)
}

fn status(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(|| "nothing".to_owned(), |answer| answer.status.to_string())
}

/// The tenant's person, who asks and reads the pages, and the platform, who holds and serves their app.
struct Callers {
    tenant: String,
    app: String,
    place: Place,
    person: Issuer,
    subject: String,
    platform: Issuer,
}

impl Callers {
    fn record(&self, id: &str) -> String {
        format!("/apps/{}/tdata/Page('{id}')", self.app)
    }

    /// A read when `body` is empty, else a write under `key`, by the tenant's person.
    fn as_person(&self, run: &mut Run, (path, key, body): (&str, &str, &str)) -> Result<Option<ApiAnswer>, Failure> {
        answered(run, |run| {
            let (issuer, subject) = (self.person.clone(), self.subject.clone());
            let (path, key, body) = (path.to_owned(), key.to_owned(), body.to_owned());
            let request = Box::new(move |now_ms: u64| {
                let credential = issuer.signed(&Claims::of(storm::AUDIENCE, &subject, now_ms));
                if body.is_empty() {
                    front::get(&path, Some(&credential))
                } else {
                    front::post(&path, &key, Some(&credential), &body)
                }
            });
            run.at_a_front(To::Any, None, request)
        })
    }

    /// The person's `ask` of a page, or its `ask_again` once it has one, under this key.
    fn ask(&self, run: &mut Run, (id, again, key): (&str, bool, &str)) -> Result<Option<ApiAnswer>, Failure> {
        let (action, body) = if again {
            ("ask_again", "{}".to_owned())
        } else {
            ("ask", format!(r#"{{"path":"{}"}}"#, called(id)))
        };
        let path = apps::move_path(&self.app, "Page", id, action);
        self.as_person(run, (&path, key, &body))
    }

    fn phase(&self, run: &mut Run, id: &str) -> Result<Option<String>, Failure> {
        let read = self.as_person(run, (&self.record(id), "", ""))?;
        Ok(read
            .as_ref()
            .filter(|answer| front::done(answer))
            .and_then(|answer| front::said(answer, "phase")))
    }

    fn history(&self, run: &mut Run, id: &str) -> Result<Option<ApiAnswer>, Failure> {
        let path = format!("{}/$history", self.record(id));
        self.as_person(run, (&path, "", ""))
    }

    /// Whether each of these pages' runs ended, its page no longer Asked, within this long on the run's clock.
    fn until_ended(&self, run: &mut Run, ids: &[&str], within_ms: u64) -> Result<bool, Failure> {
        let until = run.sim.world().elapsed_ms().saturating_add(within_ms);
        loop {
            let mut all = true;
            for id in ids {
                all &= self.phase(run, id)?.is_some_and(|phase| phase != "Asked");
            }
            if all {
                return Ok(true);
            }
            if run.sim.world().elapsed_ms() >= until {
                return Ok(false);
            }
            run.steps(STEPS_BETWEEN_LOOKS)?;
        }
    }

    /// The platform's ask of the app's hold or serve, under its own key.
    fn platform(&self, run: &mut Run, what: &str, seed: u64) -> Result<Option<ApiAnswer>, Failure> {
        let path = format!("/tenants/{}/apps/{}/{what}", self.tenant, self.app);
        let key = format!("{what}-{seed}");
        answered(run, |run| {
            let (platform, path, key) = (self.platform.clone(), path.clone(), key.clone());
            let request = Box::new(move |now_ms: u64| {
                let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
                front::post(&path, &key, Some(&credential), "{}")
            });
            run.at_a_front(To::Any, None, request)
        })
    }
}

fn callers_of(run: &Run, seed: u64) -> Result<Callers, Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, seed, "the storm made no tenant".to_owned()));
    };
    // The pager is the app installed last, beside the storm's own.
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(run, seed, "the storm's tenant made no app".to_owned()));
    };
    let (Ok(tenant), Ok(id)) = (u128::from_str_radix(&made.tenant, 16), u128::from_str_radix(&app, 16)) else {
        return Err(failed(run, seed, "the pager's tenant or app has no hex id".to_owned()));
    };
    Ok(Callers {
        subject: storm::person_of(0, &made.tenant),
        tenant: made.tenant.clone(),
        app,
        place: Place { tenant, app: id },
        person: made.issuer.clone(),
        platform: run.platform.clone(),
    })
}

/// What the run did of the pages while their app was held: from the hold's answer until the serve was asked.
struct WhileHeld {
    answered_ms: u64,
    serve_asked_ms: u64,
    /// Each commit of a page that wrote a row, by its time, node and actor.
    commits: Vec<(u64, u64, String)>,
    /// Each timer of a page that started, by its time, node and name.
    timers: Vec<(u64, u64, String)>,
    /// Each request of a page the destination heard, by method and target.
    heard: Vec<(String, String)>,
}

fn while_held(
    run: &mut Run,
    judged: &[String],
    (answered_ms, serve_asked_ms): (u64, u64),
    outside: Vec<(String, String)>,
) -> WhileHeld {
    let heard = run.judge.listened.take().unwrap_or_default();
    let within = |ms: u64| answered_ms < ms && ms <= serve_asked_ms;
    // A commit is one that wrote a row of the page's: a run that wrote none, a read, or an ask refused as held, is
    // reported `Committed` with nothing `made`, and moved nothing.
    let commits = heard
        .iter()
        .filter_map(|(_, ms, event)| match event {
            Event::Committed { node, actor, made, .. } if within(*ms) && judged.contains(actor) && !made.is_empty() => {
                Some((*ms, *node, actor.clone()))
            }
            _ => None,
        })
        .collect();
    let timers = heard
        .iter()
        .filter_map(|(_, ms, event)| match event {
            Event::TimerStarted { node, actor, timer, .. } if within(*ms) && judged.contains(actor) => {
                Some((*ms, *node, timer.clone()))
            }
            _ => None,
        })
        .collect();
    WhileHeld {
        answered_ms,
        serve_asked_ms,
        commits,
        timers,
        heard: outside,
    }
}

fn until_served(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let callers = callers_of(run, seed)?;
    let bound = storm::wait_bound_ms(run);

    // A page asked before the hold, under the faults, and its run let end, so nothing of it is in flight at the hold.
    let first = callers.ask(run, (BEFORE, false, "ask-before"))?;
    if !first.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("{BEFORE}'s ask before the hold was answered {}", shown(first.as_ref())),
        ));
    }
    let before_ended = callers.until_ended(run, &[BEFORE], bound)?;
    let pages: Vec<&str> = if before_ended { vec![NEW, BEFORE] } else { vec![NEW] };
    let judged: Vec<String> = pages.iter().map(|id| callers.place.record("Page", id)).collect();

    // Held, under the faults.
    let hold = callers.platform(run, "hold", seed)?;
    let answered_ms = run.sim.world().elapsed_ms();
    let Some(hold) = hold else {
        return Err(failed(
            run,
            seed,
            "nothing tested: the platform's hold was never answered".to_owned(),
        ));
    };
    if !front::done(&hold) {
        return Err(failed(
            run,
            seed,
            format!("the platform's hold was answered {}", shown(Some(&hold))),
        ));
    }
    let heard_at_hold = heard_so_far(run);
    run.judge.listened = Some(vec![]);
    let new_held = callers.ask(run, (NEW, false, "ask-new-held"))?;
    let again_held = if before_ended {
        Some(callers.ask(run, (BEFORE, true, "again-before-held"))?)
    } else {
        None
    };
    // The run goes on with the app held for as long as any wait on it may take, so a run its asks started would call.
    let until = run.sim.world().elapsed_ms().saturating_add(bound);
    while run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    let read = callers.as_person(run, (&callers.record(BEFORE), "", ""))?;
    let serve_asked_ms = run.sim.world().elapsed_ms();
    let outside = heard_of(run, heard_at_hold, &pages);
    let held = while_held(run, &judged, (answered_ms, serve_asked_ms), outside);
    let serve = callers.platform(run, "serve", seed)?;
    eprintln!(
        "held: seed {seed}: {BEFORE}'s run ended before the hold: {before_ended}; the hold answered at {answered_ms} \
         ms, the serve asked at {serve_asked_ms} ms; while held {NEW}'s ask was answered {}, {BEFORE}'s ask again {}, \
         its read {}; {} commits and {} timer starts of the pages, {} requests of theirs heard at the destination; the \
         serve answered {}",
        status(new_held.as_ref()),
        again_held
            .as_ref()
            .map_or_else(|| "not asked".to_owned(), |again| status(again.as_ref())),
        status(read.as_ref()),
        held.commits.len(),
        held.timers.len(),
        held.heard.len(),
        status(serve.as_ref()),
    );
    let again_held = again_held.as_ref().map(Option::as_ref);
    judge_while_held(run, seed, &held, (new_held.as_ref(), again_held, read.as_ref()))?;
    if !serve.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("the platform's serve was answered {}", shown(serve.as_ref())),
        ));
    }
    once_served(run, seed, &callers, &pages)
}

/// While held: each ask refused, nothing of the pages committed or started, nothing of theirs heard outside, and the
/// first page read.
fn judge_while_held(
    run: &Run,
    seed: u64,
    held: &WhileHeld,
    (new_held, again_held, read): (Option<&ApiAnswer>, Option<Option<&ApiAnswer>>, Option<&ApiAnswer>),
) -> Result<(), Failure> {
    let (answered_ms, serve_asked_ms) = (held.answered_ms, held.serve_asked_ms);
    let mut broken = Vec::new();
    if new_held.is_some_and(front::done) {
        broken.push(format!(
            "a member's ask of {NEW}, sent once its app's hold was answered at {answered_ms} ms, was answered {}, not \
             refused as held",
            shown(new_held)
        ));
    } else if !typed_held(new_held) {
        broken.push(format!(
            "a member's ask of {NEW}, sent once its app's hold was answered at {answered_ms} ms, was answered {}, not \
             typed held ({HELD_CODE})",
            shown(new_held)
        ));
    }
    if let Some(again) = again_held
        && again.is_some_and(front::done)
    {
        broken.push(format!(
            "a member's ask again of {BEFORE}, sent while its app was held, was answered {}, not refused as held",
            shown(again)
        ));
    } else if let Some(again) = again_held
        && !typed_held(again)
    {
        broken.push(format!(
            "a member's ask again of {BEFORE}, sent while its app was held, was answered {}, not typed held \
             ({HELD_CODE})",
            shown(again)
        ));
    }
    if let Some((ms, node, actor)) = held.commits.first() {
        broken.push(format!(
            "{} commits of the pages after the hold's answer at {answered_ms} ms and before the serve was asked at \
             {serve_asked_ms} ms, the first of {actor} on node {node} at {ms} ms",
            held.commits.len()
        ));
    }
    if let Some((ms, node, timer)) = held.timers.first() {
        broken.push(format!(
            "{} timer starts of the pages while held, the first {timer} on node {node} at {ms} ms",
            held.timers.len()
        ));
    }
    if !held.heard.is_empty() {
        broken.push(format!(
            "the destination heard {} requests of the pages while their app was held: {:?}",
            held.heard.len(),
            held.heard.iter().take(4).collect::<Vec<_>>()
        ));
    }
    if !read.is_some_and(front::done) {
        broken.push(format!("a read of {BEFORE} while held was answered {}", shown(read)));
    }
    if broken.is_empty() {
        return Ok(());
    }
    Err(failed(
        run,
        seed,
        format!("a held app originated work: {}", broken.join("; ")),
    ))
}

/// Once served and quiet: each page's ask is done, its run ends it once more, and the destination hears its first call
/// at most once, and once if it was answered.
fn once_served(run: &mut Run, seed: u64, callers: &Callers, pages: &[&str]) -> Result<(), Failure> {
    run.sim.quiet(&mut run.judge)?;
    let mut ended_before = Vec::new();
    for id in pages {
        ended_before.push(ends(callers.history(run, id)?.as_ref()));
    }
    let heard_at_serve = heard_so_far(run);
    for id in pages {
        let again = *id == BEFORE;
        let answer = callers.ask(run, (*id, again, &format!("served-{id}")))?;
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id}'s ask once its app was served was answered {}",
                    shown(answer.as_ref())
                ),
            ));
        }
    }
    let bound = storm::wait_bound_ms(run);
    if !callers.until_ended(run, pages, bound)? {
        return Err(failed(
            run,
            seed,
            format!("a page's run never ended within {bound} ms of the run going quiet, once its app was served"),
        ));
    }
    for (id, before) in pages.iter().zip(ended_before) {
        let history = callers.history(run, id)?;
        let runs = ends(history.as_ref()).saturating_sub(before);
        if runs != 1 {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id}'s module run ended it {runs} times once served: {}",
                    shown(history.as_ref())
                ),
            ));
        }
        let posts = heard_of(run, heard_at_serve, &[*id])
            .into_iter()
            .filter(|(method, _)| method == "POST")
            .count();
        let was_answered = callers.phase(run, id)?.is_some_and(|phase| phase == "Answered");
        if posts > 1 || (was_answered && posts != 1) {
            return Err(failed(
                run,
                seed,
                format!(
                    "the destination heard {id}'s first call {posts} times once served, the page answered: \
                     {was_answered}"
                ),
            ));
        }
    }
    Ok(())
}

/// The page whose run is under way when its app is held.
const PAUSED: &str = "page-paused";
/// How late the destination answers the page's first call: well past the hold's slowest answer, so each seed's hold is
/// answered while the first call is still open, and well inside the pause case's 30 s deadline.
const FIRST_ANSWERED_AFTER_MS: u64 = 12_000;
/// How often the run looks for the page's first call heard, small so the hold is asked soon after it.
const STEPS_BETWEEN_HEARINGS: usize = 10;

pub fn a_held_apps_run_under_way_waits_until_served(seed: u64) -> Ending {
    let pager = match apps::pager_waiting_longer() {
        Ok(pager) => pager,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("pages", pager)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = paused_until_served(&mut run, seed).err();
    run.ended(failure)
}

/// The platform's hold of the pager, asked under one key, and asked again every few steps while the front says it can't
/// answer yet (a hold is answered once its pass has reached each actor of the app), for at most this long: its answer,
/// and how many tries it took. `Callers::platform`'s tries are 200 steps apart, too far for the hold to be heard
/// answered between the page's two calls.
fn held_soon(
    run: &mut Run,
    callers: &Callers,
    seed: u64,
    within_ms: u64,
) -> Result<(Option<ApiAnswer>, usize), Failure> {
    let path = format!("/tenants/{}/apps/{}/hold", callers.tenant, callers.app);
    let key = format!("hold-{seed}");
    let until = run.sim.world().elapsed_ms().saturating_add(within_ms);
    let mut tries: usize = 0;
    loop {
        tries = tries.saturating_add(1);
        let (platform, path, key) = (callers.platform.clone(), path.clone(), key.clone());
        let request = Box::new(move |now_ms: u64| {
            let credential = platform.signed(&Claims::of("platform", "operator", now_ms));
            front::post(&path, &key, Some(&credential), "{}")
        });
        let answer = run.at_a_front(To::Any, None, request)?;
        let waits = answer.as_ref().is_none_or(front::unavailable);
        if !waits || run.sim.world().elapsed_ms() >= until {
            return Ok((answer, tries));
        }
        run.steps(STEPS_BETWEEN_HEARINGS)?;
    }
}

/// The methods the destination heard of the page since `from`, how many POSTs (its first call) and how many GETs.
fn calls_of(run: &Run, from: usize) -> (usize, usize) {
    let heard = heard_of(run, from, &[PAUSED]);
    let of = |method: &str| heard.iter().filter(|(heard, _)| heard == method).count();
    (of("POST"), of("GET"))
}

/// Liveness of a held run's resumption, judged once the faults stop: the pause is judged only when the hold lands
/// between the run's two calls, and under the faults a node down, or an outside fault, can push the hold's answer past
/// the first call's late reply, or break that call. That a held app originates nothing under the faults is
/// `a_held_app_originates_nothing_until_served`'s.
fn paused_until_served(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let callers = callers_of(run, seed)?;
    run.sim.quiet(&mut run.judge)?;
    // Each node's first life began its outside work as it booted, before the storm said where a found app's modules are
    // read (`Sim::reading_modules_in`), so that life finds no app installed after it booted, and the pager's module
    // would never run on it: under the faults a crash boots it again, but once quiet nothing does. Each node is stopped
    // and booted again, as a deploy restarts them and as one_trace's `chained` does, so the life that takes the page's
    // ask finds the pager.
    run.drain()?;
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in nodes {
        run.apply(temper_sim::Step::Crash(node))?;
        run.apply(temper_sim::Step::Boot(node))?;
    }
    run.drain()?;
    let bound = storm::wait_bound_ms(run);
    run.keeper_does(
        &called(PAUSED),
        vec![
            Turn::AnswerAfter(FIRST_ANSWERED_AFTER_MS, Answer::plain(200, "first")),
            Turn::Answer(Answer::plain(200, "second")),
        ],
    );
    let from = heard_so_far(run);
    let asked = callers.ask(run, (PAUSED, false, "ask-paused"))?;
    if !asked.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("{PAUSED}'s ask was answered {}", shown(asked.as_ref())),
        ));
    }
    let until = run.sim.world().elapsed_ms().saturating_add(bound);
    while calls_of(run, from).0 == 0 && run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_HEARINGS)?;
    }
    if calls_of(run, from).0 == 0 {
        let heard = run.sim.world().outside_heard_since(from);
        let targets: Vec<String> = heard
            .iter()
            .take(6)
            .map(|heard| format!("{} {} at {}", heard.method, heard.target, heard.reached))
            .collect();
        let phase = callers.phase(run, PAUSED)?;
        let history = callers.history(run, PAUSED)?;
        return Err(failed(
            run,
            seed,
            format!(
                "nothing tested: {PAUSED}'s run made no first call within {bound} ms; the destinations heard {} \
                 requests since its ask, {targets:?}; it is {phase:?}: {}",
                heard.len(),
                shown(history.as_ref())
            ),
        ));
    }

    let first_heard_ms = run.sim.world().elapsed_ms();
    let (hold, tries) = held_soon(run, &callers, seed, bound)?;
    let hold_answered_ms = run.sim.world().elapsed_ms();
    if !hold.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("the platform's hold was answered {}", shown(hold.as_ref())),
        ));
    }
    let heard_at_hold = heard_so_far(run);
    if calls_of(run, from).1 > 0 {
        return Err(failed(
            run,
            seed,
            format!(
                "nothing tested: {PAUSED}'s second call was heard before the hold was answered: its first was seen \
                 heard by {first_heard_ms} ms, and the hold answered at {hold_answered_ms} ms, after {tries} tries"
            ),
        ));
    }
    let until = run.sim.world().elapsed_ms().saturating_add(bound);
    while run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    let held_calls = heard_of(run, heard_at_hold, &[PAUSED]);
    let held_phase = callers.phase(run, PAUSED)?;
    let serve = callers.platform(run, "serve", seed)?;
    eprintln!(
        "paused: seed {seed}: the hold answered with {PAUSED}'s first call heard; while held for {bound} ms the \
         destination heard {:?} of it and it was {held_phase:?}; the serve answered {}",
        held_calls,
        status(serve.as_ref()),
    );
    if !held_calls.is_empty() || held_phase.as_deref() != Some("Asked") {
        return Err(failed(
            run,
            seed,
            format!(
                "a held app's run under way went on: the destination heard {held_calls:?} of {PAUSED} while held, \
                 and it was {held_phase:?}, not Asked"
            ),
        ));
    }
    if !serve.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("the platform's serve was answered {}", shown(serve.as_ref())),
        ));
    }
    if !callers.until_ended(run, &[PAUSED], bound)? {
        return Err(failed(
            run,
            seed,
            format!("{PAUSED}'s run never ended within {bound} ms once its app was served"),
        ));
    }
    let (posts, gets) = calls_of(run, from);
    let history = callers.history(run, PAUSED)?;
    let (runs, took) = (
        ends(history.as_ref()),
        history.as_ref().map_or(0, |h| moves_of(h, "took")),
    );
    let phase = callers.phase(run, PAUSED)?;
    let record = callers.as_person(run, (&callers.record(PAUSED), "", ""))?;
    let first_answered = record
        .as_ref()
        .is_some_and(|record| String::from_utf8_lossy(&record.body).contains(r#""status":200"#));
    if gets == 0 && !first_answered {
        return Err(failed(
            run,
            seed,
            format!(
                "nothing tested: {PAUSED}'s first call ended unanswered, so its run had no second to pause: its first \
                 was seen heard by {first_heard_ms} ms, and the hold answered at {hold_answered_ms} ms: {}",
                shown(record.as_ref())
            ),
        ));
    }
    if posts != 1 || gets != 1 || runs != 1 || took != 1 || phase.as_deref() != Some("Answered") {
        return Err(failed(
            run,
            seed,
            format!(
                "once served, {PAUSED}'s run did not resume once: the destination heard its first call {posts} and \
                 its second {gets} times, its run ended it {runs} times, {took} of them answered, and it is \
                 {phase:?}: {}",
                shown(history.as_ref())
            ),
        ));
    }
    Ok(())
}
