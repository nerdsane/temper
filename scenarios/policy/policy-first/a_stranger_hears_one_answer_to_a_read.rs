//! covers = ["S-READ-01"]
//! route = "dst"
//!
//! An absent read used to tell anyone how far a log had come, and that a record was not there. Someone with no permit to
//! read hears one answer of a read and of a page of history, in the same bytes, whether the case is there or not,
//! whatever its status, whatever a forbid would say of it and however far its log has come, with no position, at the door
//! of an actor with no files too, and asking there leaves no trace. What they read is what the policy says. Someone who
//! may read still hears absent, with the position of the log it is absent from.
use super::world::{
    BOB, CAROL, Desk, Script, amount, cases_of_the_load, could_not_start, history_body, id, its_whole_life, n, name,
    passes_on_staff, person, read_body, strangers, under_faults, with_faults,
};
use crate::Ending;
use temper_ir::kinds::policy::Who;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::history::HistoryOutcome;
use temper_kernel::outcome::{FailureCode, ReadOutcome, Reflects};
use temper_kernel::refusal::{Asked, HowToAsk, LetThrough, RefusedBy, TypedRefusal, WouldLetThrough};
use temper_sim::{Failure, Schedule};

fn reads_it(run: &mut Script<Desk>, case: &str, _: Option<&str>, at_the_door: bool) -> Result<(), Failure> {
    for who in strangers() {
        for body in [read_body(&who, case), history_body(&who, case)] {
            let body = body.or_else(|why| run.fail(why))?;
            if at_the_door {
                run.at_the_door(case, &body)?;
            } else {
                run.call(case, &body)?;
            }
        }
    }
    Ok(())
}

/// A read of what isn't there, on a log that has gone on.
fn a_long_log_says_nothing(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let (bob, carol) = (person(BOB), person(CAROL));
    let elsewhere = format!("{case}-elsewhere");

    let body = read_body(&bob, &elsewhere).or_else(|why| run.fail(why))?;
    let answered = run.call(case, &body)?;
    let Some(ReadOutcome::Absent { reflects }) = answered.read_outcome() else {
        return run.fail(format!(
            "Bob may read, and heard {:?} of what isn't there",
            answered.read_outcome()
        ));
    };
    if reflects.position.is_none() {
        return run.fail("Bob may read, and an absent read of a log with moves names no position");
    }

    let body = read_body(&carol, &elsewhere).or_else(|why| run.fail(why))?;
    let answered = run.call(case, &body)?;
    let wanted = TypedRefusal {
        refused_by: RefusedBy::NoStatement,
        would_pass: WouldLetThrough::Callers {
            who: vec![
                passes_on_staff(),
                LetThrough {
                    who: Who::Caller(CallerKind::Person),
                    on_condition: true,
                },
            ],
        },
        how_to_ask: HowToAsk::FileDecision {
            asked: Asked::Read {
                record: name(super::world::CASE),
            },
            record: id(&elsewhere),
        },
    };
    let refused = matches!(
        answered.read_outcome(),
        Some(ReadOutcome::Failed {
            code: FailureCode::ReadRefused,
            reflects: Reflects { position: None, .. },
        })
    );
    if !refused || answered.refusal().as_ref() != Some(&wanted) {
        return run.fail(format!(
            "with no permit, Carol must hear what the policy says of a read and no position: {:?}, {:?}",
            answered.read_outcome(),
            answered.refusal()
        ));
    }

    let body = history_body(&carol, &elsewhere).or_else(|why| run.fail(why))?;
    let answered = run.call(case, &body)?;
    if !matches!(
        answered.history_outcome(),
        Some(HistoryOutcome::Refused {
            reflects: Reflects { position: None, .. }
        })
    ) {
        return run.fail(format!(
            "with no permit, Carol read of history {:?}",
            answered.history_outcome()
        ));
    }
    let body = history_body(&bob, &elsewhere).or_else(|why| run.fail(why))?;
    let answered = run.call(case, &body)?;
    if !matches!(
        answered.history_outcome(),
        Some(HistoryOutcome::Absent {
            reflects: Reflects { position: Some(_), .. }
        })
    ) {
        return run.fail(format!(
            "Bob may read, and heard of history {:?}",
            answered.history_outcome()
        ));
    }
    Ok(())
}

fn who_may_read_hears_as_ever(run: &mut Script<Desk>, case: &str) -> Result<(), Failure> {
    let bob = person(BOB);
    let body = read_body(&bob, case).or_else(|why| run.fail(why))?;
    let answered = run.at_the_door(case, &body)?;
    if !matches!(
        answered.read_outcome(),
        Some(ReadOutcome::Absent {
            reflects: Reflects { position: None, .. }
        })
    ) {
        return run.fail(format!(
            "Bob may read, and at the door of nothing he heard {:?}",
            answered.read_outcome()
        ));
    }
    run.left_no_trace(case, "a read of nothing by who may read")?;
    run.applies(&bob, "File", case, &amount(1))?;
    run.applies(&bob, "Log", case, &n(1))?;
    let answered = run.call(case, &body)?;
    if !matches!(
        answered.read_outcome(),
        Some(ReadOutcome::Found {
            reflects: Reflects { position: Some(1), .. },
            ..
        })
    ) {
        return run.fail(format!("Bob may read, and he heard {:?}", answered.read_outcome()));
    }
    Ok(())
}

fn script(run: &mut Script<Desk>) -> Result<(), Failure> {
    let mut rng = Schedule::stream(run.seed, "a_stranger_hears_one_answer_to_a_read");
    let case = format!("c{}", rng.choose(1_000));
    its_whole_life(run, &case, reads_it)?;
    a_long_log_says_nothing(run, &case)?;
    who_may_read_hears_as_ever(run, &format!("c{}-b", rng.choose(1_000)))?;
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
