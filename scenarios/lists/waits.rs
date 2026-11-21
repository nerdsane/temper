//! A client's wait through the read door (S-WORK-04): a read that names a position its record's log has not reached
//! (the `x-temper-min-position` header, S-LOG-03) is held until a commit of that record's actor reaches it, and is then
//! answered from that commit, with nothing polling in between.
//!
//! A run started as the storm starts one, faults on from its first step, installs the waits through the front, opens a
//! wait of its own and reads it once. It then asks for that wait past the position the read reflected and, for a
//! stretch of the run's clock, moves nothing: in that stretch the wait's tries may not be answered that the position is
//! not reached faster than the wait is held, which a read that answers at once, and a caller that asks again and again,
//! breaks. Then it pokes the wait, and the held read must be answered with the position the poke reached, or a later
//! one, and the poke's fields.
//!
//! check = "a_wait_answers_the_move_it_waits_for"
//! covers = ["S-WORK-04"]
//! route = "dst"

use super::{failure_of, moved, read_one, value_after, waits_of};
use crate::Ending;
use crate::client::To;
use crate::suite::apps;
use crate::suite::caller::Claims;
use crate::suite::front;
use crate::suite::storm::{AUDIENCE, Run, person_of};
use temper_sim::Failure;

/// The header a read names the least position of its record's log it may be answered at (S-LOG-03).
const MIN_POSITION_HEADER: &str = "x-temper-min-position";
/// How long the run's clock goes on, with nothing moving the wait, while its read is held.
const HELD_MS: u64 = 20_000;
/// How often at most, while nothing moves, a held wait may be told its position is not reached: once a stretch this
/// long, as a wait held that long is answered and asked again.
const TOLD_AT_MOST_EVERY_MS: u64 = 10_000;
/// How many turns of the fronts the poke's answer to the held wait may take.
const ANSWER_TURNS: usize = 4_000;
/// How many rounds the first read of the wait may take.
const FIRST_READS: usize = 12;

pub fn a_wait_answers_the_move_it_waits_for(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    if let Err(failure) = run.set_up_the_waits() {
        return run.ended(Some(failure));
    }
    let judged = held_until_the_move(&mut run, seed);
    run.ended(judged.err())
}

fn held_until_the_move(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to wait on".to_owned(),
        ));
    };
    let id = format!("ww-{seed}");
    moved(run, &waits, (&id, "open"), &format!("{id}-open"))?;
    let mut first = None;
    for _ in 0..FIRST_READS {
        first = read_one(run, &waits, &id)?;
        if first.is_some() {
            break;
        }
        moved(run, &waits, (&id, "open"), &format!("{id}-open"))?;
    }
    let Some(first) = first else {
        return Err(failure_of(
            run,
            format!("nothing tested: {id} was never read after its open"),
        ));
    };
    let least = first.position.saturating_add(1);
    let path = format!("/apps/{}/tdata/Wait('{id}')", waits.app);
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let request = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        let mut asked = front::get(&path, Some(&credential));
        asked.headers.push((MIN_POSITION_HEADER.to_owned(), least.to_string()));
        asked
    });
    let began_ms = run.sim.world().elapsed_ms();
    let caller = run.front.begin_tries(To::Any, None, request, (began_ms, None));
    // The stretch with nothing moving it.
    let mut answer = None;
    while answer.is_none() && run.sim.world().elapsed_ms() < began_ms.saturating_add(HELD_MS) {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        answer = over(&driven.over, caller, run)?;
    }
    if let Some(early) = answer {
        let said =
            String::from_utf8_lossy(&early.as_ref().map_or_else(Vec::new, |answer| answer.body.clone())).into_owned();
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} past {} was over before anything moved it: {said}",
                first.position
            ),
        ));
    }
    let held_for = run.sim.world().elapsed_ms().saturating_sub(began_ms);
    let told_not_reached = run
        .judge
        .tried
        .iter()
        .filter(|tried| tried.caller == caller)
        .filter(|tried| {
            tried
                .answer
                .as_ref()
                .is_some_and(|answer| front::said(answer, "code").as_deref() == Some("position_not_reached"))
        })
        .count();
    let most = held_for
        .checked_div(TOLD_AT_MOST_EVERY_MS)
        .unwrap_or(0)
        .saturating_add(1);
    if u64::try_from(told_not_reached).unwrap_or(u64::MAX) > most {
        return Err(failure_of(
            run,
            format!(
                "while nothing moved {id}, its wait was told {told_not_reached} times in {held_for} ms that position {least} \
                 is not reached, more than {most}: a wait that polls"
            ),
        ));
    }
    // The move it waits for, at the fronts beside the held wait, so both are driven together.
    let poke = format!("{id}-poke");
    let (issuer, subject) = (waits.made.issuer.clone(), person_of(0, &waits.made.tenant));
    let route = apps::move_path(&waits.app, "Wait", &id, "poke");
    let body = apps::json_of(&[]).unwrap_or_default();
    let poking = Box::new(move |now_ms: u64| {
        let credential = issuer.signed(&Claims::of(AUDIENCE, &subject, now_ms));
        front::post(&route, &poke, Some(&credential), &body)
    });
    let actor = waits.place.record("Wait", &id);
    let now_ms = run.sim.world().elapsed_ms();
    let poker = run.front.begin_tries(To::Any, Some(&actor), poking, (now_ms, None));
    let mut poked = false;
    for _ in 0..ANSWER_TURNS {
        if answer.is_some() && poked {
            break;
        }
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        for one in driven.over {
            if one.caller == caller {
                answer = Some(one.answer);
            } else if one.caller == poker {
                poked = true;
            } else {
                return Err(failure_of(
                    run,
                    format!("the front's caller {} is over with no one waiting on it", one.caller),
                ));
            }
        }
    }
    let Some(Some(answered)) = answer else {
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} past {} was never answered after the poke",
                first.position
            ),
        ));
    };
    let text = String::from_utf8_lossy(&answered.body).into_owned();
    let position = front::number(&answered, "position");
    let fields = value_after(&text, "fields").unwrap_or_default();
    if !front::done(&answered) || position.is_none_or(|position| position < least) || !fields.contains("\"pokes\":") {
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} past {} was answered {} after the poke: {text}",
                first.position, answered.status
            ),
        ));
    }
    if fields.contains("\"pokes\":0") && fields.contains("\"status\":\"Waiting\"") {
        return Err(failure_of(
            run,
            format!("the wait on {id} was answered without its poke: {text}"),
        ));
    }
    Ok(())
}

/// The held wait's caller, if it is among these that are over: its answer, or none if it had none. Any other caller over
/// is one the scenario began and did not wait on.
fn over(over: &[front::Over], caller: u64, run: &Run) -> Result<Option<Option<temper_api::ApiAnswer>>, Failure> {
    for one in over {
        if one.caller != caller {
            return Err(failure_of(
                run,
                format!("the front's caller {} is over with no one waiting on it", one.caller),
            ));
        }
        return Ok(Some(one.answer.clone()));
    }
    Ok(None)
}
