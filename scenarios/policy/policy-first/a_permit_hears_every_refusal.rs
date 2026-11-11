//! covers = ["S-POLICY-06"]
//! route = "dst"
//!
//! Whoever may make a move hears everything that stopped it, as they always did, each at the position it was decided on:
//! that the record isn't there or already is, its status, its guard by its sentence, the rule, the key's conflict, an
//! If-Match long past. A permit that reads the record gives that on the record it holds of, and nothing elsewhere: Carol
//! hears all this of the case she owns, and of Bob's she hears only what the policy says.
use super::world::{
    Asking, BOB, CAROL, Desk, FILE_SENTENCE, GUARD_SENTENCE, RULE, Refused, Script, amount, cases_of_the_load,
    could_not_start, n, name, person, strangers, under_faults, with_faults,
};
use crate::Ending;
use temper_ir::kinds::Sentence;
use temper_ir::values::Value;
use temper_kernel::commit::RefusedFor;
use temper_kernel::refusal::{RefusedBy, WouldLetThrough};
use temper_sim::{Failure, Schedule};

/// What this move says, which must be this reason, at a position or not.
fn hears(
    run: &mut Script<Desk>,
    who: &str,
    (action, case, given): (&str, &str, &[(&str, Value)]),
    wanted: &RefusedFor,
    at_a_position: bool,
) -> Result<Refused, Failure> {
    let (refused, position) = run.refused(&person(who), action, case, given)?;
    if refused.reason != *wanted || position.is_some() != at_a_position {
        return run.fail(format!(
            "{who} may make {action}, and must hear {wanted:?}: it heard {refused:?} at {position:?}"
        ));
    }
    Ok(refused)
}

fn sentence(of: &str) -> Sentence {
    Sentence(of.into())
}

fn bob_hears_all_of_it(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    hears(run, BOB, ("Hold", case, &[]), &RefusedFor::NoSuchRecord, false)?;
    let guard = RefusedFor::Guard {
        sentence: sentence(FILE_SENTENCE),
    };
    hears(run, BOB, ("File", case, &amount(-1)), &guard, false)?;

    run.applies(&bob, "File", case, &amount(5))?;
    hears(run, BOB, ("File", case, &amount(5)), &RefusedFor::RecordExists, true)?;
    let refused = hears(run, BOB, ("Release", case, &[]), &RefusedFor::WrongStatus, true)?;
    if !matches!(
        refused.told.as_ref().map(|told| &told.would_pass),
        Some(WouldLetThrough::Statuses { .. })
    ) {
        return run.fail(format!("Bob may Release, and his refusal says no status: {refused:?}"));
    }
    let guard = RefusedFor::Guard {
        sentence: sentence(GUARD_SENTENCE),
    };
    let refused = hears(run, BOB, ("Close", case, &[]), &guard, true)?;
    if !matches!(
        refused.told.as_ref().map(|told| &told.refused_by),
        Some(RefusedBy::Guard { .. })
    ) {
        return run.fail(format!(
            "Bob may Close, and his refusal doesn't name its guard: {refused:?}"
        ));
    }
    let (refused, position) = run.refused(&bob, "Charge", case, &n(-1))?;
    let broke = matches!(&refused.reason, RefusedFor::RuleBroken { rule, .. } if *rule == name(RULE));
    if !broke || position.is_none() {
        return run.fail(format!(
            "Bob may Charge, and must hear the rule: {refused:?} at {position:?}"
        ));
    }

    // A key that named another write, and an If-Match long past.
    let key = run.applies(&bob, "Log", case, &n(1))?;
    let other = run.body_asking(&bob, "Log", case, &n(2), &Asking::Under(key))?;
    let answered = run.call(case, &other)?;
    let (refused, position) = run.refusal_in(&answered, "Bob under his own key")?;
    if refused.reason != RefusedFor::KeyConflict || position.is_none() {
        return run.fail(format!("Bob must hear the conflict: {refused:?} at {position:?}"));
    }
    let stale = run.body_asking(&bob, "Log", case, &n(3), &Asking::Stale)?;
    let answered = run.call(case, &stale)?;
    let (refused, position) = run.refusal_in(&answered, "Bob past his If-Match")?;
    if refused.reason != RefusedFor::RecordMoved || position.is_none() {
        return run.fail(format!("Bob must hear the record moved: {refused:?} at {position:?}"));
    }
    Ok(())
}

/// A forbid that reads the case names itself to who holds a permit, and the permit goes on once it doesn't hold.
fn a_forbid_says_so_to_who_holds_a_permit(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    run.applies(&bob, "Charge", case, &n(super::world::BIG + 1))?;
    let (refused, position) = run.refused(&bob, "Hold", case, &[])?;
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
            "a forbid stopped Bob's Hold, and he must read it: {refused:?} at {position:?}"
        ));
    }
    run.applies(&bob, "Settle", case, &[])?;
    run.applies(&bob, "Hold", case, &[])?;
    run.applies(&bob, "Release", case, &[])?;
    Ok(())
}

/// Carol's permit is on what she owns, which it reads off the case.
fn a_permit_holds_of_its_record(run: &mut Script<Desk>, of_bob: &str, of_carol: &str) -> Result<(), Failure> {
    let (bob, carol) = (person(BOB), person(CAROL));
    run.applies(&carol, "FileLarge", of_carol, &amount(50))?;
    run.applies(&bob, "Hold", of_carol, &[])?;
    hears(run, CAROL, ("Mine", of_carol, &n(1)), &RefusedFor::WrongStatus, true)?;
    run.applies(&bob, "Release", of_carol, &[])?;
    run.applies(&carol, "Mine", of_carol, &n(1))?;
    run.applies(&bob, "Hold", of_bob, &[])?;
    let (refused, position) = run.refused(&carol, "Mine", of_bob, &n(1))?;
    if refused.reason != RefusedFor::PolicyRefused || position.is_some() {
        return run.fail(format!(
            "Carol holds no permit on Bob's case, and heard {refused:?} at {position:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_permit_hears_every_refusal");
    let number = rng.choose(1_000);
    let case = format!("c{number}");
    bob_hears_all_of_it(run, &case)?;
    a_forbid_says_so_to_who_holds_a_permit(run, &case)?;
    a_permit_holds_of_its_record(run, &case, &format!("own-{number}"))?;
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
