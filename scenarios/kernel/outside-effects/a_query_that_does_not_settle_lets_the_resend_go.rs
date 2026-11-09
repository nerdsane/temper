//! covers = ["S-DOOR-12", "S-WORK-07"]
//! route = "dst"
//!
//! Any answer but done, or a query that fails, leaves the outcome unknown and the resend goes ahead with the same
//! key. A done answer that comes only after the query failed, with the resend gone ahead, settles nothing: the
//! effect's outcome is what the resend came to.
use temper_egress::effects::KEY_HEADER;
use temper_ir::values::Value;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::{Answer, Turn};

use super::world::{
    DEADLINE_MS, Fold, Going, QUERIED, REACHES_WITHIN_MS, Run, THIRTY_ONE_DAYS_MS, charge_target, done_answer, holds,
    name, pay, status_target,
};
use crate::Ending;

fn resent_with_its_key(run: &Run, record: &str, fold: &Fold, before: usize) -> Going<()> {
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("{record}: the effect came to {:?}", fold.outcome)
    })?;
    holds(fold.ends() == [AttemptEnd::Unknown, AttemptEnd::Answered], || {
        format!("{record}: the attempts ended {:?}", fold.ends())
    })?;
    let key = [fold.asked.key.as_str()];
    let heard = run.heard(QUERIED, &charge_target());
    let sent = heard
        .iter()
        .skip(before)
        .filter(|one| one.header(KEY_HEADER) == key)
        .count();
    holds(sent == 2, || {
        format!("{record}: the effect went out {sent} times under its key")
    })
}

fn after_not_done(run: &mut Run, record: &str, query: Turn) -> Going<()> {
    let before = run.heard(QUERIED, &charge_target()).len();
    run.script(
        QUERIED,
        &charge_target(),
        vec![Turn::Break, Turn::Answer(done_answer())],
    );
    run.script(QUERIED, &status_target(), vec![query]);
    run.ask(&pay(QUERIED), record)?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || format!("{record}: the effect and its query were never heard"),
        |run| !run.heard(QUERIED, &status_target()).is_empty(),
    )?;
    let fold = run.until_outcome(record, THIRTY_ONE_DAYS_MS)?;
    holds(fold.queried.first().is_some_and(|(_, done)| !*done), || {
        format!("{record}: the log holds the queries {:?}", fold.queried)
    })?;
    resent_with_its_key(run, record, &fold, before)
}

fn script(run: &mut Run) -> Going<()> {
    after_not_done(run, "answered_otherwise", Turn::Answer(Answer::plain(404, "")))?;
    after_not_done(run, "query_failed", Turn::Answer(Answer::plain(500, "")))?;
    after_not_done(run, "query_broke", Turn::Break)?;

    let before = run.heard(QUERIED, &charge_target()).len();
    run.script(
        QUERIED,
        &charge_target(),
        vec![Turn::Break, Turn::Answer(Answer::plain(404, ""))],
    );
    let late = Turn::AnswerAfter(2 * DEADLINE_MS, done_answer());
    run.script(QUERIED, &status_target(), vec![late]);
    run.ask(&pay(QUERIED), "late_done")?;
    let fold = run.until_outcome("late_done", THIRTY_ONE_DAYS_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Failed), || {
        format!(
            "a done answer after the resend had gone ahead settled it, and it came to {:?}",
            fold.outcome
        )
    })?;
    let sent = run.heard(QUERIED, &charge_target()).len() - before;
    holds(sent == 2, || format!("late_done: the effect went out {sent} times"))?;
    let last = run
        .ledger
        .log("late_done")
        .last()
        .and_then(|commit| commit.written.first().cloned());
    let status = last.and_then(|written| written.fields.get(&name("status")).cloned());
    let failed = Value::Sum {
        variant: name("Failed"),
        payload: None,
    };
    holds(status == Some(failed), || {
        format!("late_done: the record ended {status:?}")
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
