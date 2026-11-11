//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! Of a record that isn't there a forbid that reads it stops no one, which is safe only because of what comes after it.
//! Whoever a permit lets through goes on to the step, and the step still refuses a move that isn't a first move, so Bob,
//! whom a forbid would stop on a big case, hears that nothing is there and nothing is written, at the door and on an actor
//! alike. A first move goes on to the door too, on what it would make, so a forbid of that still stops it, and nothing is
//! written then either. Under the seed's faults, the world's ear holds that nothing commits on a case no first move was
//! sent for.
use super::world::{
    BIG, BOB, Desk, Script, amount, cases_of_the_load, could_not_start, n, person, read_body, strangers, under_faults,
    with_faults,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{ReadOutcome, Reflects};
use temper_kernel::refusal::{RefusedBy, WouldLetThrough};
use temper_sim::{Failure, Schedule};

/// Bob may read, so he can say whether anything came of it.
fn nothing_came_of_it(run: &mut Script<Desk>, case: &str, what: &str) -> Result<(), Failure> {
    let body = read_body(&person(BOB), case).or_else(|why| run.fail(why))?;
    let answered = run.call(case, &body)?;
    if !matches!(
        answered.read_outcome(),
        Some(ReadOutcome::Absent {
            reflects: Reflects { position: None, .. }
        })
    ) {
        return run.fail(format!(
            "{what} wrote something: a read now hears {:?}",
            answered.read_outcome()
        ));
    }
    Ok(())
}

fn the_step_refuses_it(
    run: &mut Script<Desk>,
    case: &str,
    action: &str,
    given: &[(&str, Value)],
) -> Result<(), Failure> {
    let bob = person(BOB);
    let what = format!("{action} on nothing, by who may");
    let request = run.move_request(&bob, action, case, given);
    let body = request
        .to_bytes()
        .or_else(|why| run.fail(format!("no form: {why:?}")))?;
    let at_the_door = run.at_the_door(case, &body)?;
    let (refused, position) = run.refusal_in(&at_the_door, &what)?;
    if refused.reason != RefusedFor::NoSuchRecord || position.is_some() {
        return run.fail(format!(
            "{what} must hear that nothing is there: {refused:?} at {position:?}"
        ));
    }
    run.left_no_trace(case, &what)?;
    let (refused, position) = run.refused(&bob, action, case, given)?;
    if refused.reason != RefusedFor::NoSuchRecord || position.is_some() {
        return run.fail(format!(
            "{what} must hear that nothing is there: {refused:?} at {position:?}"
        ));
    }
    nothing_came_of_it(run, case, &what)
}

fn a_first_move_still_meets_it(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let (refused, position) = run.refused(&bob, "File", case, &amount(BIG + 1))?;
    let named = matches!(
        refused.told.as_ref().map(|told| &told.refused_by),
        Some(RefusedBy::Statement { .. })
    );
    let may_stop = matches!(
        refused.told.as_ref().map(|told| &told.would_pass),
        Some(WouldLetThrough::ForbidNoLongerHolding)
    );
    if refused.reason != RefusedFor::PolicyRefused || !named || !may_stop || position.is_some() {
        return run.fail(format!(
            "a forbid stops Bob filing what it would make, and he must read it: {refused:?} at {position:?}"
        ));
    }
    nothing_came_of_it(run, case, "a forbidden first move")?;
    run.applies(&bob, "File", case, &amount(BIG))?;
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_forbid_of_nothing_lets_nothing_through");
    let number = rng.choose(1_000);
    let moves = [("Hold", vec![]), ("Close", vec![]), ("Log", n(1))];
    for (at, (action, given)) in moves.into_iter().enumerate() {
        the_step_refuses_it(run, &format!("nothing-{number}-{at}"), action, &given)?;
    }
    a_first_move_still_meets_it(run, &format!("filed-{number}"))?;
    under_faults(run, &cases_of_the_load(), &strangers())
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Desk>::start(seed, with_faults()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
