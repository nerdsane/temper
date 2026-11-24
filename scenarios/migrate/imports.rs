//! A V1 record comes into V2 once, through its app's import action, with the times V1 kept of it (S-EVOLVE-05: "an
//! import action alone may set a record's first and last move times from the export", and its commit arms the timers
//! its state declares, due as V1 would have them due). The importer outside the kernel sends each record's import under
//! a key made from the record's identity alone, so running it again, whole or from where it was cut off, changes
//! nothing it already brought in (S-COMMIT-03).
//!
//! The storm's tenant and apps are set up through the front before the seed's faults, with the cards (scenarios/suite/apps/carried.qnt)
//! beside them; then, with the faults on, a person of the tenant, as the importer, through production's front:
//! - brings in half of `CARDS` cards, open and done, each with its own first move, entry and last move times long past,
//!   and then a node that is up crashes and boots, so the run is cut off;
//! - asks five imports the kernel must refuse, as their times cannot be V1's: a first move after now, an entry before
//!   its first move, an entry after its last move, a last move after now, and a first move after its last;
//! - runs the whole import again, as a cut-off importer resumes;
//! - with the run quiet, brings in one more open card, which entered Open long ago;
//! - waits until each open card has gone late by its timer, and then three of its timers longer;
//! - reads every card, runs the whole import a third time, and reads every card again.
//!
//! Every ask it judges is sent again under its same key after a 503, as a client told to come back sends it, and once
//! twenty in a row are, again once the run is quiet (`answered`).
//!
//! It holds the run to:
//! - each card's created time is the first move time it came with, and a done card's updated time its last move time;
//! - the card brought in with the run quiet went late within half its timer of coming in: its timer counts from when V1
//!   says it entered Open, long past, so it is due at once (overdue work stays overdue), not a minute after its import.
//!   That is a time, so liveness, judged once the faults are over (t-v2-dst-liveness); under them a node down may hold
//!   any wake back;
//! - each open card went late exactly once: its overdue timer fired on its first wake and never again, so its history
//!   holds one `late` and its `lates` reads 1, and no done card went late (the shadow import counts these per app from
//!   each record's `$history`);
//! - the five bad imports are refused at the kernel's boundary with a reason, and none of their cards exists;
//! - every import of the third run is answered as a repeat of its first receipt, and each card reads byte for byte the
//!   same after it as before.
//!
//! check = "a_v1_record_comes_in_once_with_its_own_times"
//! covers = ["S-COMMIT-03"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{self, Run};
use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::{answered, one_node_restarted};

/// How many cards come in: the first run stops halfway.
const CARDS: u64 = 12;
/// A card's carried times, in milliseconds since the epoch: long before any commit of the run, each card's its own.
const FIRST_AT: u64 = 1_000;
const ENTERED_AFTER_FIRST: u64 = 2_000;
const LAST_AFTER_FIRST: u64 = 4_000;
/// One card's times from the next's.
const APART: u64 = 10_000;
/// The cards' timer on Open (carried.qnt's `lateness`).
const LATENESS_MS: u64 = 60_000;
/// A first move time after any commit of the run can be: 1 January 2100.
const AFTER_NOW: u64 = 4_102_444_800_000;
/// How long the run waits, on its own clock, for every open card to go late, and how many of the seed's steps it takes
/// between looks.
const LATE_WITHIN_MS: u64 = 600_000;
const STEPS_BETWEEN_LOOKS: usize = 200;

pub fn a_v1_record_comes_in_once_with_its_own_times(seed: u64) -> Ending {
    let cards = match crate::suite::apps::carried() {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("carried", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = once_with_its_times(&mut run, seed).err();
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

/// A card's id and its carried times: first move, entry into its status, last move.
fn card(n: u64) -> (String, u64, u64, u64) {
    let first = FIRST_AT + n * APART;
    (
        format!("card-{n}"),
        first,
        first + ENTERED_AFTER_FIRST,
        first + LAST_AFTER_FIRST,
    )
}

/// Even cards come in open, odd ones done.
const fn open(n: u64) -> bool {
    n.is_multiple_of(2)
}

fn import_body(into: &str, note: &str, (first, entered, last): (u64, u64, u64)) -> String {
    format!(r#"{{"into":"{into}","note":"{note}","first_at":{first},"last_at":{last},"entered_at":{entered}}}"#)
}

struct Importer {
    app: String,
    issuer: Issuer,
    subject: String,
}

impl Importer {
    fn signer(&self) -> Box<dyn Fn(u64) -> String> {
        let (issuer, subject) = (self.issuer.clone(), self.subject.clone());
        Box::new(move |now_ms| issuer.signed(&Claims::of(storm::AUDIENCE, &subject, now_ms)))
    }

    fn record(&self, id: &str) -> String {
        format!("/apps/{}/tdata/Card('{id}')", self.app)
    }

    /// One import, under the key made from the card's identity alone, its tries by the client's rule.
    /// Sent again under the same key after a 503 (`answered`).
    fn bring_in(&self, run: &mut Run, id: &str, body: &str) -> Result<Option<ApiAnswer>, Failure> {
        let (path, key) = (
            crate::suite::apps::move_path(&self.app, "Card", id, "bring_in"),
            format!("v1i-{id}"),
        );
        answered(run, |run| {
            let (path, key, body, signer) = (path.clone(), key.clone(), body.to_owned(), self.signer());
            run.at_a_front(
                To::Any,
                None,
                Box::new(move |now_ms| front::post(&path, &key, Some(&signer(now_ms)), &body)),
            )
        })
    }

    fn read(&self, run: &mut Run, path: String) -> Result<Option<ApiAnswer>, Failure> {
        answered(run, |run| {
            let (path, signer) = (path.clone(), self.signer());
            run.at_a_front(
                To::Any,
                None,
                Box::new(move |now_ms| front::get(&path, Some(&signer(now_ms)))),
            )
        })
    }

    /// Every card, as it comes in.
    fn every_card(&self, run: &mut Run) -> Result<Vec<Option<ApiAnswer>>, Failure> {
        let mut answers = Vec::new();
        for n in 0..CARDS {
            let (id, first, entered, last) = card(n);
            let into = if open(n) { "open" } else { "done" };
            answers.push(self.bring_in(run, &id, &import_body(into, &id, (first, entered, last)))?);
        }
        Ok(answers)
    }

    /// Every card as the front reads it now.
    fn every_read(&self, run: &mut Run) -> Result<Vec<Option<ApiAnswer>>, Failure> {
        (0..CARDS).map(|n| self.read(run, self.record(&card(n).0))).collect()
    }
}

fn shown(answer: Option<&ApiAnswer>) -> String {
    answer.map_or_else(
        || "nothing".to_owned(),
        |answer| format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body)),
    )
}

/// Each move of a record's history, its action and its time, as `$history` lists them.
fn moves_of(answer: &ApiAnswer) -> Vec<(String, u64)> {
    let body = String::from_utf8_lossy(&answer.body);
    let mut moves = Vec::new();
    for part in body.split(r#""action":""#).skip(1) {
        let Some((action, rest)) = part.split_once('"') else {
            continue;
        };
        let Some(time) = rest.strip_prefix(r#","time":"#) else {
            continue;
        };
        let digits = time.find(|c: char| !c.is_ascii_digit()).unwrap_or(time.len());
        if let Ok(time) = time[..digits].parse() {
            moves.push((action.to_owned(), time));
        }
    }
    moves
}

fn once_with_its_times(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, seed, "the storm made no tenant".to_owned()));
    };
    // The cards are the app installed last, beside the storm's own.
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(run, seed, "the storm's tenant made no app".to_owned()));
    };
    let importer = Importer {
        app,
        issuer: made.issuer.clone(),
        subject: storm::person_of(0, &made.tenant),
    };

    // The first run, cut off halfway: the importer dies with the node it ran beside.
    for n in 0..CARDS / 2 {
        let (id, first, entered, last) = card(n);
        let into = if open(n) { "open" } else { "done" };
        importer.bring_in(run, &id, &import_body(into, &id, (first, entered, last)))?;
    }
    one_node_restarted(run)?;

    // Five imports the kernel must refuse: (first, entered, last) that no V1 record has.
    let bad = [
        (
            "card-ahead",
            (AFTER_NOW, AFTER_NOW, AFTER_NOW),
            "a first move after now",
        ),
        (
            "card-backwards",
            (FIRST_AT + APART, FIRST_AT, FIRST_AT + 2 * APART),
            "an entry before its first move",
        ),
        (
            "card-entered-late",
            (FIRST_AT, FIRST_AT + 2 * APART, FIRST_AT + APART),
            "an entry after its last move",
        ),
        (
            "card-last-ahead",
            (FIRST_AT, FIRST_AT, AFTER_NOW),
            "a last move after now",
        ),
        (
            "card-reversed",
            (FIRST_AT + 2 * APART, FIRST_AT + 2 * APART, FIRST_AT),
            "a first move after its last",
        ),
    ];
    for (id, times, what) in bad {
        let answer = importer.bring_in(run, id, &import_body("open", id, times))?;
        // Refused before the step, as the kernel refuses any input its schema does not take (S-EVOLVE-05), naming the
        // time that does not fit.
        let refused = |answer: &ApiAnswer| {
            answer.status == 400
                && front::said(answer, "code").as_deref() == Some("bad_input")
                && String::from_utf8_lossy(&answer.body).contains("OutOfOrder")
        };
        if !answer.as_ref().is_some_and(refused) {
            return Err(failed(
                run,
                seed,
                format!("an import with {what} was answered {}", shown(answer.as_ref())),
            ));
        }
        let read = importer.read(run, importer.record(id))?;
        if !read.as_ref().is_some_and(|answer| answer.status == 404) {
            return Err(failed(
                run,
                seed,
                format!("a refused import with {what} left {}", shown(read.as_ref())),
            ));
        }
    }

    // The importer resumes: the whole run again.
    for (n, answer) in importer.every_card(run)?.iter().enumerate() {
        if !answer.as_ref().is_some_and(front::done) {
            return Err(failed(
                run,
                seed,
                format!("card-{n} resumed and was answered {}", shown(answer.as_ref())),
            ));
        }
    }

    // Liveness from here: the run quiet, one more open card comes in, entered Open long ago, so due at once.
    run.sim.quiet(&mut run.judge)?;
    let (overdue, entered) = ("card-overdue".to_owned(), FIRST_AT + ENTERED_AFTER_FIRST);
    let (first, last) = (FIRST_AT, FIRST_AT + LAST_AFTER_FIRST);
    let answer = importer.bring_in(run, &overdue, &import_body("open", &overdue, (first, entered, last)))?;
    if !answer.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("{overdue}, with the run quiet, was answered {}", shown(answer.as_ref())),
        ));
    }
    let until = run.sim.world().elapsed_ms().saturating_add(LATENESS_MS);
    let mut history;
    loop {
        history = importer.read(run, format!("{}/$history", importer.record(&overdue)))?;
        let moves = history.as_ref().map(moves_of).unwrap_or_default();
        let came = moves
            .iter()
            .find(|(action, _)| action == "bring_in")
            .map(|(_, time)| *time);
        let late = moves.iter().find(|(action, _)| action == "late").map(|(_, time)| *time);
        if let (Some(came), Some(late)) = (came, late) {
            // Due when V1 says, or at once if that is past: half a timer after, a timer counted from now is not.
            if late < came.max(entered + LATENESS_MS) + LATENESS_MS / 2 {
                break;
            }
        }
        if run.sim.world().elapsed_ms() >= until {
            return Err(failed(
                run,
                seed,
                format!(
                    "{overdue} entered Open long ago and so was due at once, but its history is {}",
                    shown(history.as_ref())
                ),
            ));
        }
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }

    // Each open card goes late by its timer.
    let until = run.sim.world().elapsed_ms().saturating_add(LATE_WITHIN_MS);
    let mut histories: Vec<Option<ApiAnswer>>;
    loop {
        histories = (0..CARDS)
            .map(|n| importer.read(run, format!("{}/$history", importer.record(&card(n).0))))
            .collect::<Result<_, _>>()?;
        let all_late = (0..CARDS).filter(|n| open(*n)).all(|n| {
            histories[n as usize]
                .as_ref()
                .is_some_and(|answer| moves_of(answer).iter().any(|(action, _)| action == "late"))
        });
        if all_late || run.sim.world().elapsed_ms() >= until {
            break;
        }
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    // Three of its timers longer, under the faults: an overdue timer fired once, and its card left Open with it.
    let until = run.sim.world().elapsed_ms().saturating_add(3 * LATENESS_MS);
    while run.sim.world().elapsed_ms() < until {
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
    let histories: Vec<Option<ApiAnswer>> = (0..CARDS)
        .map(|n| importer.read(run, format!("{}/$history", importer.record(&card(n).0))))
        .collect::<Result<_, _>>()?;
    for n in 0..CARDS {
        let history = histories[n as usize].as_ref();
        let lates = history
            .map(moves_of)
            .unwrap_or_default()
            .iter()
            .filter(|(action, _)| action == "late")
            .count();
        if lates != usize::from(open(n)) {
            return Err(failed(
                run,
                seed,
                format!("card-{n} went late {lates} times, open {}: {}", open(n), shown(history)),
            ));
        }
    }
    // What each card holds, then the whole run a third time, then what each holds again.
    let before = importer.every_read(run)?;
    for n in 0..CARDS {
        let (id, first, _, last) = card(n);
        let held = before[n as usize].as_ref();
        let created = held.and_then(|answer| front::number(answer, "created"));
        let updated = held.and_then(|answer| front::number(answer, "updated"));
        let lates = held.and_then(|answer| front::number(answer, "lates"));
        let times_hold =
            created == Some(first) && (open(n) || updated == Some(last)) && lates == Some(u64::from(open(n)));
        if !times_hold {
            return Err(failed(
                run,
                seed,
                format!(
                    "{id} came in with first move {first} and last move {last}, and holds created {created:?}, \
                     updated {updated:?}, lates {lates:?}: {}",
                    shown(held)
                ),
            ));
        }
    }
    for (n, answer) in importer.every_card(run)?.iter().enumerate() {
        let replayed = answer
            .as_ref()
            .is_some_and(|answer| front::done(answer) && front::said(answer, "mark").as_deref() == Some("replayed"));
        if !replayed {
            return Err(failed(
                run,
                seed,
                format!(
                    "card-{n}'s third import was answered {}, not its first receipt again",
                    shown(answer.as_ref())
                ),
            ));
        }
    }
    let after = importer.every_read(run)?;
    for n in 0..CARDS {
        let (was, is) = (before[n as usize].as_ref(), after[n as usize].as_ref());
        if was.map(|answer| &answer.body) != is.map(|answer| &answer.body) {
            return Err(failed(
                run,
                seed,
                format!(
                    "card-{n} read {} before the third run and {} after it",
                    shown(was),
                    shown(is)
                ),
            ));
        }
    }
    Ok(())
}
