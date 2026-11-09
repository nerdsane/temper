//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A repeat of a committed move under its key, by its own caller, still answers its first receipt, in the same bytes,
//! however far the log has gone on and even once that caller holds no permit any more. Anyone else under that key learns
//! nothing: with no permit they hear what they would under a key of their own, and the key says nothing of what it was
//! used for. Nor does a key of one's own, once the move it would ask is one the policy refuses. Whoever may make the
//! move still hears the typed conflict.
use super::world::{
    Asking, BOB, CAROL, DAVE, Desk, Refused, Script, amount, anonymous, carols_agent, cases_of_the_load,
    could_not_start, n, person, reply_of, under_faults, with_faults,
};
use crate::Ending;
use temper_kernel::commit::{MoveReply, RefusedFor};
use temper_sim::{Failure, Schedule};

/// Carol's own case, and the keys of its first moves.
fn carols_case(run: &mut Script<Desk>, case: &str) -> Result<(String, String), Failure> {
    let carol = person(CAROL);
    let filed = run.applies(&carol, "FileLarge", case, &amount(50))?;
    let mine = run.applies(&carol, "Mine", case, &n(1))?;
    Ok((filed, mine))
}

fn a_repeat_gets_its_receipt(
    run: &mut Script<Desk>,
    case: &str,
    (action, given): (&str, &[(&str, temper_ir::values::Value)]),
    key: &str,
    position: u64,
) -> Result<(), Failure> {
    let carol = person(CAROL);
    let body = run.body_asking(&carol, action, case, given, &Asking::Under(key.to_owned()))?;
    let answered = run.call(case, &body)?;
    match reply_of(&answered) {
        Some(MoveReply::Replayed { position: heard }) if heard == position => Ok(()),
        other => run.fail(format!(
            "a repeat of {action} at {position} under its own key and caller was told {other:?}"
        )),
    }
}

fn no_one_else_learns_of_the_key(run: &mut Script<Desk>, case: &str, key: &str) -> Result<(), Failure> {
    // None of these is Carol, and none owns this case, so none holds a permit on it.
    for who in [person(DAVE), carols_agent(), anonymous()] {
        for (action, given) in [("Mine", n(1)), ("Mine", n(2)), ("Hold", vec![])] {
            let fresh = run.body_asking(&who, action, case, &given, &Asking::Fresh)?;
            let fresh = run.call(case, &fresh)?;
            let under = run.body_asking(&who, action, case, &given, &Asking::Under(key.to_owned()))?;
            let under = run.call(case, &under)?;
            let said = format!("{} moving {action} under a used key", who.id().as_str());
            let (of_fresh, of_under) = (run.refusal_in(&fresh, &said)?, run.refusal_in(&under, &said)?);
            if of_fresh != of_under || of_under.0.reason != RefusedFor::PolicyRefused {
                return run.fail(format!(
                    "{said} must learn nothing: under its own it heard {of_fresh:?}, and under that one {of_under:?}"
                ));
            }
            let asked = run.body_asking(&who, action, case, &given, &Asking::RepeatOf(key.to_owned()))?;
            let asked = run.call(case, &asked)?;
            let fresh_key = format!("{key}-nothing-committed-this");
            let not = run.body_asking(&who, action, case, &given, &Asking::RepeatOf(fresh_key))?;
            let not = run.call(case, &not)?;
            if let (temper_sim::Event::Answered { reply: asked, .. }, temper_sim::Event::Answered { reply: not, .. }) =
                (&asked, &not)
                && asked != not
            {
                return run.fail(format!(
                    "{} asked whether a used key repeats and learned of it: {asked:?} and {not:?}",
                    who.id().as_str()
                ));
            }
        }
    }
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_used_key_tells_a_stranger_nothing");
    // Carol's for a while, so the ear leaves it be, and this script holds what anyone hears of it.
    let case = format!("own-{}", rng.choose(1_000));
    let bob = person(BOB);
    let (filed, mine) = carols_case(run, &case)?;

    // While she may, and once the log has gone on.
    a_repeat_gets_its_receipt(run, &case, ("FileLarge", &amount(50)), &filed, 0)?;
    a_repeat_gets_its_receipt(run, &case, ("Mine", &n(1)), &mine, 1)?;
    let moved_on = rng.choose(4);
    for at in 0..=moved_on {
        run.applies(&bob, "Log", &case, &n(i128::try_from(at).unwrap_or(0)))?;
    }
    a_repeat_gets_its_receipt(run, &case, ("Mine", &n(1)), &mine, 1)?;

    // Bob takes it, so she holds no permit, and her own key still says what it said.
    run.applies(&bob, "Take", &case, &[])?;
    a_repeat_gets_its_receipt(run, &case, ("Mine", &n(1)), &mine, 1)?;
    a_repeat_gets_its_receipt(run, &case, ("FileLarge", &amount(50)), &filed, 0)?;

    no_one_else_learns_of_the_key(run, &case, &mine)?;

    // Her own key, on a move the policy now refuses her, is no conflict she may hear of.
    let carol = person(CAROL);
    let other = run.body_asking(&carol, "Mine", &case, &n(2), &Asking::Under(mine.clone()))?;
    let answered = run.call(&case, &other)?;
    let (Refused { reason, .. }, position) =
        run.refusal_in(&answered, "Carol under her own key, with no permit now")?;
    if reason != RefusedFor::PolicyRefused || position.is_some() {
        return run.fail(format!(
            "with no permit, Carol under her own key must hear the policy and no position: {reason:?} at {position:?}"
        ));
    }

    // Bob may make the move, and that key names another write.
    let conflict = run.body_asking(&bob, "Mine", &case, &n(2), &Asking::Under(mine))?;
    let answered = run.call(&case, &conflict)?;
    let (Refused { reason, .. }, position) = run.refusal_in(&answered, "Bob under Carol's key")?;
    if reason != RefusedFor::KeyConflict || position.is_none() {
        return run.fail(format!(
            "Bob may make the move, and must hear the typed conflict at a position: {reason:?} at {position:?}"
        ));
    }
    under_faults(run, &cases_of_the_load(), &[person(DAVE), carols_agent(), anonymous()])
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Script::<Desk>::start(seed, with_faults()) {
        Ok(run) => run,
        Err(failure) => return could_not_start(failure),
    };
    let went = script(&mut run);
    run.ended(went)
}
