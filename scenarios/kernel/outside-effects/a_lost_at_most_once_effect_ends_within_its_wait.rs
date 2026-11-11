//! Known failing, so it declares no covers line: held for Sesh, as S-WORK-07 names no time for it.
//! fact = "a holder lost with an at-most-once attempt started leaves it journaled unknown within ANSWERS_AFTER_MS"
//!
//! What at_most_once_is_never_sent_twice held before dbabbdd29 (history row 70), on today's code: once the holder of an
//! at-most-once effect whose attempt has started is lost, the effect comes to its outcome, unknown and final, within
//! ANSWERS_AFTER_MS (100 s), not ten times that. The rest is that scenario's, as it stands.
//!
//! A destination that declares at most once, which wins over the status query it also declares, is never sent
//! an effect twice and is never asked the query. A transient failure there ends the effect failed. An unknown is
//! final, from a broken connection or a holder lost with no end, and goes down its declared path, where a new
//! attempt is a new declared move and a new effect with its own key.
use temper_egress::effects::KEY_HEADER;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::{Answer, Turn};

use super::world::{
    Fold, Going, ONCE, REACHES_WITHIN_MS, Run, charge_target, done_answer, holds, more, pay, status_target,
};
use crate::Ending;

const ANSWERS_AFTER_MS: u64 = 100_000;

fn sent_once(run: &Run, fold: &Fold) -> Going<()> {
    let heard = run.heard(ONCE, &charge_target());
    let times = heard
        .iter()
        .filter(|one| one.header(KEY_HEADER) == [fold.asked.key.as_str()])
        .count();
    holds(times == 1, || {
        format!("{} went to an at-most-once destination {times} times", fold.asked.key)
    })?;
    holds(run.heard(ONCE, &status_target()).is_empty(), || {
        "an at-most-once destination was asked its status query".to_owned()
    })
}

fn script(run: &mut Run) -> Going<()> {
    run.script(ONCE, &charge_target(), vec![Turn::Answer(Answer::plain(503, ""))]);
    run.ask(&pay(ONCE), "transient")?;
    let fold = run.until_outcome("transient", REACHES_WITHIN_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Failed), || {
        format!("a transient failure at most once came to {:?}", fold.outcome)
    })?;
    sent_once(run, &fold)?;

    run.script(ONCE, &charge_target(), vec![Turn::Break]);
    run.ask(&pay(ONCE), "broken")?;
    let fold = run.until_outcome("broken", REACHES_WITHIN_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Unknown), || {
        format!("an unknown at most once came to {:?}", fold.outcome)
    })?;
    sent_once(run, &fold)?;

    run.script(ONCE, &charge_target(), vec![Turn::Answer(done_answer())]);
    run.ask(&more(ONCE), "broken")?;
    let effects = run.effects("broken")?;
    holds(effects.len() == 2, || format!("a new declared move asked {effects:?}"))?;
    holds(effects[0].asked.key != effects[1].asked.key, || {
        "a new attempt by a new declared move kept the old effect's key".to_owned()
    })?;

    run.script(
        ONCE,
        &charge_target(),
        vec![Turn::AnswerAfter(ANSWERS_AFTER_MS, done_answer())],
    );
    run.ask(&pay(ONCE), "lost")?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || "the last effect did not go out".to_owned(),
        |run| run.effect("lost").is_some_and(|fold| !fold.started.is_empty()),
    )?;
    run.pass(REACHES_WITHIN_MS / 2)?;
    run.lose_holder("lost")?;
    let fold = run.until_outcome("lost", ANSWERS_AFTER_MS)?;
    holds(fold.ends() == [AttemptEnd::Unknown], || {
        format!("a holder lost at most once left {:?}", fold.ends())
    })?;
    holds(fold.outcome == Some(EffectOutcome::Unknown), || {
        format!("a holder lost at most once came to {:?}", fold.outcome)
    })?;
    sent_once(run, &fold)
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
