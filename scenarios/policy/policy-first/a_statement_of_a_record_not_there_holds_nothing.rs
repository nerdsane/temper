//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! A statement reads the record as it stood, so it can be asked before the step. Of a record that isn't there, a
//! statement that reads it holds nothing, and fails closed: a permit lets no one through, a forbid stops no one, the
//! caller hears what the policy says and never an engine error, and what it hears is what it would hear of a record the
//! statement doesn't hold of. A first move's statement reads what the move would make, worked out as if nothing were
//! there, so it says the same whether something is. What `refused_by` and `would_pass` say is the policy's: a forbid
//! that reads the record is named only to who holds a permit it stopped, since to anyone else it would say what the
//! record holds.
use super::world::{
    BIG, BOB, CAROL, Desk, LARGE, Script, amount, carols_agent, cases_of_the_load, could_not_start, id, n, name,
    passes_on_staff, person, read_body, strangers, under_faults, with_faults,
};
use crate::Ending;
use temper_ir::kinds::policy::Who;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::RefusedFor;
use temper_kernel::outcome::{FailureCode, ReadOutcome, Reflects};
use temper_kernel::refusal::{Asked, HowToAsk, LetThrough, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

fn on_its_condition() -> LetThrough {
    LetThrough {
        who: Who::Caller(CallerKind::Person),
        on_condition: true,
    }
}

/// What Carol reads of a move or a read she holds no permit for, on a case with this id.
fn what_the_policy_says(asked: Asked, case: &str, on_condition: bool) -> TypedRefusal {
    let mut who = vec![passes_on_staff()];
    if on_condition {
        who.push(on_its_condition());
    }
    TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass: WouldLetThrough::Callers { who },
        how_to_ask: HowToAsk::FileDecision {
            asked,
            record: id(case),
        },
    }
}

/// Carol is refused this by the policy, and reads this, at no position.
fn carol_reads(
    run: &mut Script<Desk>,
    action: &str,
    case: &str,
    given: &[(&str, temper_ir::values::Value)],
    on_condition: bool,
) -> Result<(), Failure> {
    let (refused, position) = run.refused(&person(CAROL), action, case, given)?;
    let moved = Asked::Move { action: name(action) };
    let wanted = what_the_policy_says(moved, case, on_condition);
    if refused.reason != RefusedFor::PolicyRefused || refused.told.as_ref() != Some(&wanted) || position.is_some() {
        return run.fail(format!(
            "of {action} on {case} Carol must read {wanted:?} and no position: she heard {refused:?} at {position:?}"
        ));
    }
    Ok(())
}

fn a_permit_on_nothing(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let (bob, carol) = (person(BOB), person(CAROL));

    // `Mine` reads who owns the case, and nothing does. It fails closed, as it does on a case that's Bob's.
    carol_reads(run, "Mine", case, &n(1), true)?;
    let read = read_body(&carol, case).or_else(|why| run.fail(why))?;
    let on_nothing = run.call(case, &read)?;
    let wanted = what_the_policy_says(
        Asked::Read {
            record: name(super::world::CASE),
        },
        case,
        true,
    );
    let refused_read = |event: &temper_sim::Event| {
        matches!(
            event.read_outcome(),
            Some(ReadOutcome::Failed {
                code: FailureCode::ReadRefused,
                reflects: Reflects { position: None, .. },
            })
        ) && event.refusal().as_ref() == Some(&wanted)
    };
    if !refused_read(&on_nothing) {
        return run.fail(format!(
            "a read statement that reads the case holds nothing of no case, and Carol heard {:?}, {:?}",
            on_nothing.read_outcome(),
            on_nothing.refusal()
        ));
    }

    run.applies(&bob, "File", case, &amount(0))?;
    carol_reads(run, "Mine", case, &n(1), true)?;
    let on_bobs = run.call(case, &read)?;
    if !refused_read(&on_bobs) {
        return run.fail(format!(
            "Carol doesn't own Bob's case, and of a read she heard {:?}, {:?}",
            on_bobs.read_outcome(),
            on_bobs.refusal()
        ));
    }
    Ok(())
}

/// `Hold` of a big case is forbidden to any person. Carol can't `Hold` at all, so that forbid is nothing to her.
fn a_forbid_says_nothing_of_the_case(run: &mut Script<Desk>, nothing: &str, case: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    carol_reads(run, "Hold", nothing, &[], false)?;
    carol_reads(run, "Hold", case, &[], false)?;
    run.applies(&bob, "Charge", case, &n(BIG + 1))?;
    carol_reads(run, "Hold", case, &[], false)?;

    // And of nothing, where a forbid stops no one, Bob hears the record isn't there.
    let (refused, position) = run.refused(&bob, "Hold", nothing, &[])?;
    if refused.reason != RefusedFor::NoSuchRecord || position.is_some() {
        return run.fail(format!(
            "Bob may Hold, and of nothing he must hear that: {refused:?} at {position:?}"
        ));
    }

    // An agent's read is forbidden only of a big case, and it holds no permit either way.
    let agent = carols_agent();
    let read = read_body(&agent, case).or_else(|why| run.fail(why))?;
    let of_big = run.call(case, &read)?;
    run.applies(&bob, "Settle", case, &[])?;
    let of_small = run.call(case, &read)?;
    if of_big.refusal() != of_small.refusal() || of_big.refusal().is_none() {
        return run.fail(format!(
            "what an agent with no permit reads says what a case holds: {:?} of a big one, {:?} of a small one",
            of_big.refusal(),
            of_small.refusal()
        ));
    }
    Ok(())
}

/// A first move's statement reads what it would make, whether or not something is there.
fn a_first_move_reads_what_it_would_make(run: &mut Script<Desk>, fresh: &str, taken: &str) -> Result<(), Failure> {
    let carol = person(CAROL);
    carol_reads(run, "FileLarge", fresh, &amount(LARGE), true)?;
    carol_reads(run, "FileLarge", taken, &amount(LARGE), true)?;
    // Past the line she holds a permit, on what it would make, and it makes it or it says why not.
    run.applies(&carol, "FileLarge", fresh, &amount(LARGE + 1))?;
    let (refused, position) = run.refused(&carol, "FileLarge", taken, &amount(LARGE + 1))?;
    if refused.reason != RefusedFor::RecordExists || position.is_none() {
        return run.fail(format!(
            "Carol holds a permit on what this would make, and must hear why not: {refused:?} at {position:?}"
        ));
    }
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_statement_of_a_record_not_there_holds_nothing");
    let number = rng.choose(1_000);
    let (case, nothing, fresh) = (format!("c{number}"), format!("n{number}"), format!("own-{number}"));
    a_permit_on_nothing(run, &case)?;
    a_forbid_says_nothing_of_the_case(run, &nothing, &case)?;
    a_first_move_reads_what_it_would_make(run, &fresh, &case)?;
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
