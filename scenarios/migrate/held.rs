//! An app made but not yet served takes its V1 records and arms their timers, but fires none of them until it is
//! served; once served, each armed timer fires exactly once, at its due time, or at once if that is past (B5 option A,
//! K1, task t-v2-unserved-app-holds-timers: V2 serves the app only once V1 has stopped, so a timer V2 fired before then
//! would fire on both sides). The platform holds the app before the importer brings anything in, and serves it once the
//! records are in, each through production's front.
//!
//! The storm's tenant and apps are set up through the front before the seed's faults, with the cards
//! (scenarios/suite/apps/carried.qnt) beside them; then, with the faults on:
//! - the importer brings in four open cards that entered Open just more than a node's skew before now, each on
//!   whichever node takes it, so each comes due soon after the hold;
//! - the platform holds the cards app;
//! - a person of the tenant, as the importer, brings in an open card that entered Open long ago, so its timer is due at
//!   once, and one that entered Open a little before now, so its timer comes due while the app is held;
//! - the run goes on for two of the cards' timers, and every card is read;
//! - the importer brings in a third open card, due a little after now, and the platform serves the app;
//! - a node that is up crashes and boots, as a deploy restarts it;
//! - with the run quiet, it waits until each card has gone late, and then three of its timers longer.
//!
//! Every ask it judges is sent again under its same key after a 503, as a client told to come back sends it, and once
//! twenty in a row are, again once the run is quiet (`answered`).
//!
//! It holds the run to:
//! - no card goes late while its app is held, under the faults: the overdue card's timer, due at once, and the second
//!   card's, due during the hold, wait;
//! - no card armed before the hold goes late once the hold was answered, until the serve was asked: a node that holds
//!   one never needs a request to hear of the hold first;
//! - the hold and the serve are each answered done;
//! - each card goes late once served (liveness, judged once the faults are over: under them a node down may hold any
//!   wake back), the overdue one within half a timer of the run going quiet;
//! - no card goes late before its timer is due, counted from when V1 says it entered Open, nor before the serve was
//!   asked, less the skew a node's clock may have;
//! - each card goes late exactly once: its history holds one `late` three timers after, and its `lates` reads 1.
//!
//! check = "an_app_held_fires_no_timer_until_it_is_served"
//! covers = ["S-WORK-03"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{self, Run};
use temper_api::ApiAnswer;
use temper_ir::limits::ALLOWED_CLOCK_SKEW;
use temper_sim::Failure;

use super::{answered, one_node_restarted};

/// The cards' timer on Open (carried.qnt's `lateness`).
const LATENESS_MS: u64 = 60_000;
/// When the overdue card entered Open, in milliseconds since the epoch: long before any commit of the run.
const LONG_AGO: u64 = 3_000;
/// How long before now, on a clock with no skew, the other cards entered Open: more than a node's clock may be behind
/// (`ALLOWED_CLOCK_SKEW`, 30 s), so no node finds the entry after its own now, and less than their timer, so each is
/// due after it comes in.
const ENTERED_BEFORE_NOW: u64 = 40_000;
/// How long before now, on a clock with no skew, the cards armed before the hold entered Open: just more than a node's
/// clock may be behind, so each comes due as soon after the hold as it can.
const ENTERED_JUST_BEFORE_NOW: u64 = 31_000;
/// How long the app stays held with the cards in it, on the run's own clock: two of their timers.
const HELD_FOR_MS: u64 = 2 * LATENESS_MS;
/// How long, once quiet, the run waits for every card to go late.
const LATE_WITHIN_MS: u64 = 600_000;
const STEPS_BETWEEN_LOOKS: usize = 200;

const OVERDUE: &str = "card-overdue";
const DUE_WHILE_HELD: &str = "card-due-while-held";
/// Cards armed before the hold, about as many as a run has nodes (three to five), so one may fall on a node that no
/// request tells of the hold.
const ARMED_BEFORE_THE_HOLD: [&str; 4] = ["card-armed-0", "card-armed-1", "card-armed-2", "card-armed-3"];
const DUE_AFTER_SERVE: &str = "card-due-after-serve";

pub fn an_app_held_fires_no_timer_until_it_is_served(seed: u64) -> Ending {
    let cards = match crate::suite::apps::carried() {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("carried", cards)]) {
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

/// The time of each move of `action` in a record's `$history`.
fn move_times(answer: &ApiAnswer, action: &str) -> Vec<u64> {
    let body = String::from_utf8_lossy(&answer.body);
    let mut times = Vec::new();
    for rest in body.split(&format!(r#""action":"{action}","time":"#)).skip(1) {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if let Ok(time) = rest[..end].parse() {
            times.push(time);
        }
    }
    times
}

/// The time of each `late` in a record's `$history`, or none if it was not read.
fn lates(history: Option<&ApiAnswer>) -> Vec<u64> {
    history.map_or_else(Vec::new, |answer| move_times(answer, "late"))
}

/// The tenant's person, who brings the cards in and reads them, and the platform, who holds and serves their app.
struct Callers {
    tenant: String,
    app: String,
    person: Issuer,
    subject: String,
    platform: Issuer,
}

impl Callers {
    fn record(&self, id: &str) -> String {
        format!("/apps/{}/tdata/Card('{id}')", self.app)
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

    /// One open card brought in, under the key made from its identity alone, with every V1 time at `at`, and judged.
    fn bring_in(&self, run: &mut Run, seed: u64, (id, at): (&str, u64)) -> Result<(), Failure> {
        let path = crate::suite::apps::move_path(&self.app, "Card", id, "bring_in");
        let body = format!(r#"{{"into":"open","note":"{id}","first_at":{at},"last_at":{at},"entered_at":{at}}}"#);
        let answer = self.as_person(run, (&path, &format!("v1i-{id}"), &body))?;
        if answer.as_ref().is_some_and(front::done) {
            return Ok(());
        }
        Err(failed(
            run,
            seed,
            format!("{id} came in held and was answered {}", shown(answer.as_ref())),
        ))
    }

    fn history(&self, run: &mut Run, id: &str) -> Result<Option<ApiAnswer>, Failure> {
        let path = format!("{}/$history", self.record(id));
        self.as_person(run, (&path, "", ""))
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

fn until_served(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, seed, "the storm made no tenant".to_owned()));
    };
    // The cards are the app installed last, beside the storm's own.
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(run, seed, "the storm's tenant made no app".to_owned()));
    };
    let callers = Callers {
        subject: storm::person_of(0, &made.tenant),
        tenant: made.tenant.clone(),
        app,
        person: made.issuer.clone(),
        platform: run.platform.clone(),
    };

    // Cards armed before the hold, each on whichever node takes it, and each due soon after.
    let mut before = Vec::new();
    for id in ARMED_BEFORE_THE_HOLD {
        let card = (id, run.sim.world().wall_ms().saturating_sub(ENTERED_JUST_BEFORE_NOW));
        callers.bring_in(run, seed, card)?;
        before.push(card);
    }
    // Held, under the faults. Its answer is judged with the serve's, below.
    let hold = callers.platform(run, "hold", seed)?;
    // A card read with no late once the hold is answered is held from then on, as the cards brought in after it are;
    // one that went late before it is judged on its count and due time alone.
    let mut entered = Vec::new();
    for (id, at) in before {
        let unfired = hold.as_ref().is_some_and(front::done) && lates(callers.history(run, id)?.as_ref()).is_empty();
        entered.push((id, at, if unfired { 0 } else { u64::MAX }));
    }
    let reached = entered.iter().filter(|(_, _, from)| *from == 0).count();
    eprintln!(
        "held: seed {seed}: {reached} of {} cards armed before the hold had not gone late when it was answered",
        entered.len()
    );
    let due_while_held = run.sim.world().wall_ms().saturating_sub(ENTERED_BEFORE_NOW);
    for card in [(OVERDUE, LONG_AGO), (DUE_WHILE_HELD, due_while_held)] {
        callers.bring_in(run, seed, card)?;
        entered.push((card.0, card.1, 0));
    }
    // Two timers go by with the app held, under the faults, and no card goes late.
    let until = run.sim.world().elapsed_ms().saturating_add(HELD_FOR_MS);
    while run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    for (id, _, from) in &entered {
        let history = callers.history(run, id)?;
        if *from == 0 && !lates(history.as_ref()).is_empty() {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id} went late while its app was held, before it was served: {}",
                    shown(history.as_ref())
                ),
            ));
        }
    }

    // One more card, due a little after now, and the app served.
    let due_after_serve = run.sim.world().wall_ms().saturating_sub(ENTERED_BEFORE_NOW);
    entered.push((DUE_AFTER_SERVE, due_after_serve, 0));
    callers.bring_in(run, seed, (DUE_AFTER_SERVE, due_after_serve))?;
    // A late is stamped by its node's clock, which may be behind the run's by the skew.
    let serve_asked = run.sim.world().wall_ms().saturating_sub(ALLOWED_CLOCK_SKEW.value().0);
    let serve = callers.platform(run, "serve", seed)?;
    for (what, answer) in [("hold", &hold), ("serve", &serve)] {
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!("the platform's {what} was answered {}", shown(answer.as_ref())),
            ));
        }
    }
    one_node_restarted(run)?;

    // Liveness from here: each card goes late, the overdue one at once, seen on the run's own clock, which no node's
    // skew moves.
    run.sim.quiet(&mut run.judge)?;
    let quiet_at = run.sim.world().elapsed_ms();
    let until = quiet_at.saturating_add(LATE_WITHIN_MS);
    loop {
        let mut all_late = true;
        for (id, _, _) in &entered {
            let history = callers.history(run, id)?;
            let late = !lates(history.as_ref()).is_empty();
            // Overdue once served: half a timer after the run went quiet, a timer counted from the serve is not.
            let seen_at = run.sim.world().elapsed_ms();
            if *id == OVERDUE && !late && seen_at >= quiet_at.saturating_add(LATENESS_MS / 2) {
                return Err(failed(
                    run,
                    seed,
                    format!(
                        "{id} was overdue when its app was served, and had not gone late half a timer after the run \
                         went quiet: {}",
                        shown(history.as_ref())
                    ),
                ));
            }
            all_late &= late;
        }
        if all_late {
            break;
        }
        if run.sim.world().elapsed_ms() >= until {
            return Err(failed(run, seed, "a card of the served app never went late".to_owned()));
        }
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    // Three of its timers longer: each card went late once, and not before its timer was due.
    let until = run.sim.world().elapsed_ms().saturating_add(3 * LATENESS_MS);
    while run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    for (id, at, from) in &entered {
        let history = callers.history(run, id)?;
        let times = lates(history.as_ref());
        let (count, due) = (times.len(), at.saturating_add(LATENESS_MS));
        let [late] = times.as_slice() else {
            return Err(failed(
                run,
                seed,
                format!("{id} went late {count} times once served: {}", shown(history.as_ref())),
            ));
        };
        if *late < due || (*from..serve_asked).contains(late) {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id}, due at {due}, went late at {late}, the serve asked at {serve_asked} less the skew: {}",
                    shown(history.as_ref())
                ),
            ));
        }
        let read = callers.as_person(run, (&callers.record(id), "", ""))?;
        let held = read.as_ref().and_then(|answer| front::number(answer, "lates"));
        if held != Some(1) {
            return Err(failed(
                run,
                seed,
                format!("{id} went late and holds lates {held:?}: {}", shown(read.as_ref())),
            ));
        }
    }
    Ok(())
}
