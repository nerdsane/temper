//! A client's wait through the read authorizer (S-WORK-04): a read that names a position its record's log has not reached
//! (the `x-temper-min-position` header, S-LOG-03) is held until a commit of that record's actor reaches it, and is then
//! answered from that commit, with nothing polling in between.
//!
//! A run that installs the waits through the front with the seed's faults held (`Run::start_set_up_before_the_faults`,
//! decision 207), then turns them on, opens a wait of its own and reads it once. It then asks for that wait past the
//! position the read reflected and, for a stretch of the run's clock, moves nothing: in that stretch the wait may be
//! over only with a move no caller asked for (its timer's lapse), and its tries may not be answered that the position is
//! not reached faster than the wait is held, which a read that answers at once, and a caller that asks again and again,
//! breaks. Once the faults have ended (`Sim::quiet`, the run's liveness tail) it does the same with a wait opened then,
//! and pokes it: within `ANSWER_TURNS` turns of the fronts, the held read's first and only try must be answered with
//! the position the poke reached, or a later one, and the poke's fields, more pokes than the first read found, so a
//! lapse by the wait's timer, which moves its log too, is not taken for the poke, and no try after the poke, which is
//! answered at once, hides a wait its node dropped. A wait its timer lapses before the poke lands, which no move takes
//! out of Lapsed, is judged on the answer that found it lapsed: its poke must find no move left, and a read of it once
//! caught up must find it where that answer did; a read behind that answer is behind, and is asked again.
//!
//! Why the poke's answer is asked only after the faults: what SPEC promises will come in the end can be seen to come in
//! bounded time only once faults stop. Under the storm's faults a node may restart every few seconds (seed 4: nodes 1
//! and 2 on their 41st and 47th lives 5 minutes in; seed 5: one node's 16 lives in 82 s; DST-FINDINGS 240), and then
//! neither the held read nor the poke is answered within a caller's 60 s.
//!
//! check = "a_wait_answers_the_move_it_waits_for"
//! covers = ["S-WORK-04"]
//! route = "dst"

use super::{failure_of, moved, read_one, status_of, value_after, waits_of};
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
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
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
    // Under the faults: a wait held while nothing moves it, judged on what a held read must never do.
    let under = format!("ww-{seed}");
    match held_while_nothing_moves(run, &waits, &under)? {
        // Its held read goes on to its end, whatever the faults make of it, before they stop.
        Some(held) if held.answer.is_none() => ended(run, held.caller)?,
        Some(_) => {}
        None => eprintln!("note: seed {seed}: {under} was never read under the faults, so none was held there"),
    }
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    // Once they have ended: a wait of its own held the same way, and then the move it waits for.
    let id = format!("ww-{seed}-quiet");
    let Some(Held {
        caller,
        first,
        least,
        mut answer,
    }) = held_while_nothing_moves(run, &waits, &id)?
    else {
        return Err(failure_of(
            run,
            format!("nothing tested: {id} was never read after its open, once the faults had ended"),
        ));
    };
    if answer.is_some() {
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} past {} was over with nothing moving it, once the faults had ended",
                first.position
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
    let mut poked = None;
    for _ in 0..ANSWER_TURNS {
        if answer.is_some() && poked.is_some() {
            break;
        }
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        for one in driven.over {
            if one.caller == caller {
                answer = Some(one.answer);
            } else if one.caller == poker {
                poked = Some(one.answer);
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
                "the wait on {id} past {} was never answered after the poke, in {ANSWER_TURNS} turns of the fronts",
                first.position
            ),
        ));
    };
    // With no faults left, the one try the held read made is the one the poke must answer: a second try would be the
    // client hiding a wait its node dropped or never woke, since a try after the poke is answered at once.
    let tries = run.judge.tried.iter().filter(|tried| tried.caller == caller).count();
    if tries != 1 {
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} past {} took {tries} tries once the faults had ended, where its first try must be \
                 the one the poke answers",
                first.position
            ),
        ));
    }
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
    let pokes = |fields: &str| value_after(fields, "pokes").and_then(|pokes| pokes.parse::<u64>().ok());
    let (before, after) = (pokes(&first.fields), pokes(&fields));
    if before.is_some() && after == before && matches!(status_of(&fields).as_str(), "Lapsed" | "Closed") {
        return finished_before_its_poke(run, (&waits, &id), (position.unwrap_or(0), &fields), poked);
    }
    if !matches!((before, after), (Some(before), Some(after)) if after > before) {
        return Err(failure_of(
            run,
            format!(
                "the wait on {id} was answered without its poke: {before:?} pokes at the first read, {after:?} in the \
                 answer, {}: {text}",
                status_of(&fields)
            ),
        ));
    }
    Ok(())
}

/// A wait the held read's answer found lapsed or closed before its poke, which nothing moves on, judged on that answer:
/// its poke must have found no move left, and a read of it once caught up must find it at that answer's position with
/// its fields; a read behind that position is behind, and is asked again.
fn finished_before_its_poke(
    run: &mut Run,
    (waits, id): (&super::Waits, &str),
    (at, fields): (u64, &str),
    poked: Option<Option<temper_api::ApiAnswer>>,
) -> Result<(), Failure> {
    if let Some(Some(poke)) = &poked
        && front::done(poke)
    {
        return Err(failure_of(
            run,
            format!(
                "the poke of {id} was done where its held read was answered {} at {at} with no poke: {}",
                status_of(fields),
                String::from_utf8_lossy(&poke.body)
            ),
        ));
    }
    let mut behind = None;
    for _ in 0..FIRST_READS {
        let Some(seen) = read_one(run, waits, id)? else {
            continue;
        };
        if seen.position < at {
            behind = Some(seen.position);
            continue;
        }
        if seen.position > at || seen.fields != fields {
            return Err(failure_of(
                run,
                format!(
                    "{id} moved on from {at} with no move left: {} at {}, after {fields}",
                    seen.fields, seen.position
                ),
            ));
        }
        return Ok(());
    }
    Err(failure_of(
        run,
        format!(
            "in {FIRST_READS} reads {id} was never read at {at}, where its held read was answered: {behind:?} behind"
        ),
    ))
}

/// A wait held past the position its first read found: its caller, that read, the least position it waits for, and its
/// answer if it was over within the stretch.
struct Held {
    caller: u64,
    first: super::Seen,
    least: u64,
    answer: Option<Option<temper_api::ApiAnswer>>,
}

/// Opens this wait, reads it once, and holds a read past that position for `HELD_MS` of the run's clock, moving
/// nothing: none if it was never read. In that stretch the held read may be over only with a move of its record that
/// no caller asked for, its timer's lapse, and it may be told the position is not reached at most once a
/// `TOLD_AT_MOST_EVERY_MS`.
fn held_while_nothing_moves(run: &mut Run, waits: &super::Waits, id: &str) -> Result<Option<Held>, Failure> {
    moved(run, waits, (id, "open"), &format!("{id}-open"))?;
    let mut first = None;
    for _ in 0..FIRST_READS {
        first = read_one(run, waits, id)?;
        if first.is_some() {
            break;
        }
        moved(run, waits, (id, "open"), &format!("{id}-open"))?;
    }
    let Some(first) = first else {
        return Ok(None);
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
    let stretch_ends_ms = began_ms.saturating_add(HELD_MS);
    let mut answer = None;
    while answer.is_none() && run.sim.world().elapsed_ms() < stretch_ends_ms {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        answer = over(&driven.over, caller, run)?;
    }
    // Only a caller over within the stretch says what the held read did while nothing moved it: one drive can take the
    // run's clock past the stretch's end, and what the caller was told after it is not the stretch's. The loop ends as
    // the caller is over, so the clock now is when it was.
    let over_ms = run.sim.world().elapsed_ms();
    if let Some(early) = answer.as_ref().filter(|_| over_ms <= stretch_ends_ms) {
        let said = early
            .as_ref()
            .map_or_else(String::new, |answer| String::from_utf8_lossy(&answer.body).into_owned());
        let lapsed = early.as_ref().is_some_and(|answer| {
            front::done(answer)
                && front::number(answer, "position").is_some_and(|position| position >= least)
                && status_of(&value_after(&said, "fields").unwrap_or_default()) == "Lapsed"
        });
        if !lapsed {
            return Err(failure_of(
                run,
                format!(
                    "the wait on {id} past {} was over before anything moved it: {said}",
                    first.position
                ),
            ));
        }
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
    Ok(Some(Held {
        caller,
        first,
        least,
        answer,
    }))
}

/// The fronts driven until this caller is over, as the run's faults make it: any other caller over is one the scenario
/// began and did not wait on.
fn ended(run: &mut Run, caller: u64) -> Result<(), Failure> {
    while run.front.in_flight() > 0 {
        let driven = run.front.drive((&mut run.sim, &mut run.judge))?;
        if over(&driven.over, caller, run)?.is_some() {
            return Ok(());
        }
    }
    Ok(())
}

/// The held wait's caller, if it is among these that are over: its answer, or none if it had none. Any other caller over
/// is one the scenario began and did not wait on.
fn over(over: &[front::Over], caller: u64, run: &Run) -> Result<Option<Option<temper_api::ApiAnswer>>, Failure> {
    if let Some(stray) = over.iter().find(|one| one.caller != caller) {
        return Err(failure_of(
            run,
            format!("the front's caller {} is over with no one waiting on it", stray.caller),
        ));
    }
    Ok(over.first().map(|one| one.answer.clone()))
}
