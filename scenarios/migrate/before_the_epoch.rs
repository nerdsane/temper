//! A V1 record whose times are before the Unix epoch comes into V2 like any other, and its status timer, due before the
//! epoch too, fires at once (S-EVOLVE-05: its commit arms the timers its state declares, due as V1 would have them due,
//! and overdue work stays overdue). Review rv-8de92c4e32 found the commit aborted instead: the kernel's seam could not
//! write a deadline before the epoch.
//!
//! The storm's tenant and apps are set up through the front before the seed's faults, with the cards
//! (scenarios/suite/apps/carried.qnt) beside them; then, with the run quiet, a person of the tenant, as the importer,
//! brings in one open card whose first move, entry into Open and last move are all before 1970.
//!
//! It holds the run to:
//! - the import is answered done, and the card holds its created time from before the epoch;
//! - the card went late within half its timer of coming in: its timer counts from its entry, before the epoch, so it is
//!   due at once.
//!
//! check = "a_v1_record_from_before_the_epoch_comes_in_and_is_overdue_at_once"
//! covers = ["S-COMMIT-03"]
//! route = "dst"

use crate::Ending;
use crate::client::To;
use crate::suite::caller::{Claims, Issuer};
use crate::suite::front;
use crate::suite::storm::{self, Run};
use temper_api::ApiAnswer;
use temper_sim::Failure;

use super::answered;

/// The card's carried times, in milliseconds since the epoch: all before it.
const FIRST: i64 = -300_000;
const ENTERED: i64 = -200_000;
const LAST: i64 = -100_000;
/// The cards' timer on Open (carried.qnt's `lateness`).
const LATENESS_MS: u64 = 60_000;
const STEPS_BETWEEN_LOOKS: usize = 200;
const ID: &str = "card-before-1970";

pub fn a_v1_record_from_before_the_epoch_comes_in_and_is_overdue_at_once(seed: u64) -> Ending {
    let cards = match crate::suite::apps::carried() {
        Ok(cards) => cards,
        Err(why) => return Ending::failed(String::new(), why),
    };
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![("carried", cards)]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = overdue_at_once(&mut run, seed).err();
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

fn signer(issuer: &Issuer, subject: &str) -> Box<dyn Fn(u64) -> String> {
    let (issuer, subject) = (issuer.clone(), subject.to_owned());
    Box::new(move |now_ms| issuer.signed(&Claims::of(storm::AUDIENCE, &subject, now_ms)))
}

/// The time of the first move of `action` in a record's `$history`.
fn move_time(answer: &ApiAnswer, action: &str) -> Option<i64> {
    let body = String::from_utf8_lossy(&answer.body);
    let rest = body.split(&format!(r#""action":"{action}","time":"#)).nth(1)?;
    let end = rest
        .find(|c: char| c != '-' && !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn overdue_at_once(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(made) = run.made.first().cloned() else {
        return Err(failed(run, seed, "the storm made no tenant".to_owned()));
    };
    // The cards are the app installed last, beside the storm's own.
    let Some((_, app)) = made.apps.iter().max_by_key(|(at, _)| *at).cloned() else {
        return Err(failed(run, seed, "the storm's tenant made no app".to_owned()));
    };
    let subject = storm::person_of(0, &made.tenant);
    let record = format!("/apps/{app}/tdata/Card('{ID}')");

    run.sim.quiet(&mut run.judge)?;
    let (path, key) = (
        crate::suite::apps::move_path(&app, "Card", ID, "bring_in"),
        format!("v1i-{ID}"),
    );
    let body = format!(r#"{{"into":"open","note":"{ID}","first_at":{FIRST},"last_at":{LAST},"entered_at":{ENTERED}}}"#);
    let answer = answered(run, |run| {
        let (path, key, body, signer) = (path.clone(), key.clone(), body.clone(), signer(&made.issuer, &subject));
        run.at_a_front(
            To::Any,
            None,
            Box::new(move |now_ms| front::post(&path, &key, Some(&signer(now_ms)), &body)),
        )
    })?;
    if !answer.as_ref().is_some_and(front::done) {
        return Err(failed(
            run,
            seed,
            format!("{ID}, from before the epoch, was answered {}", shown(answer.as_ref())),
        ));
    }

    let read = |run: &mut Run, path: String| {
        answered(run, |run| {
            let (path, signer) = (path.clone(), signer(&made.issuer, &subject));
            run.at_a_front(
                To::Any,
                None,
                Box::new(move |now_ms| front::get(&path, Some(&signer(now_ms)))),
            )
        })
    };
    let held = read(run, record.clone())?;
    if !held
        .as_ref()
        .is_some_and(|answer| String::from_utf8_lossy(&answer.body).contains(&format!(r#""created":{FIRST}"#)))
    {
        return Err(failed(
            run,
            seed,
            format!(
                "{ID} came in with first move {FIRST} and holds {}",
                shown(held.as_ref())
            ),
        ));
    }

    let until = run.sim.world().elapsed_ms().saturating_add(LATENESS_MS);
    loop {
        let history = read(run, format!("{record}/$history"))?;
        let came = history.as_ref().and_then(|answer| move_time(answer, "bring_in"));
        let late = history.as_ref().and_then(|answer| move_time(answer, "late"));
        if let (Some(came), Some(late)) = (came, late) {
            // Due at once: half a timer after it came in, a timer counted from its import is not.
            if late < came + i64::try_from(LATENESS_MS / 2).unwrap_or(i64::MAX) {
                return Ok(());
            }
        }
        if run.sim.world().elapsed_ms() >= until {
            return Err(failed(
                run,
                seed,
                format!(
                    "{ID} entered Open before the epoch and so was due at once, but its history is {}",
                    shown(history.as_ref())
                ),
            ));
        }
        run.steps(STEPS_BETWEEN_LOOKS)?;
    }
}
