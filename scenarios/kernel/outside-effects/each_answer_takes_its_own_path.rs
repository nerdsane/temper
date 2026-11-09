//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! A 429 or a 503 is a typed transient failure, a timeout, a broken connection or another 5xx is unknown, any
//! other answer that is not a 2xx is a typed failure, and a response that does not decode is a typed failure,
//! so no uncertain result is collapsed into another (L2-006, L2-076). The transient and the unknown are sent
//! again, and the failures are not. A response decodes before anything reads it, a refusal goes down its
//! own path with its cause, and a declared length over the bound is refused before any of it is read.
use temper_ir::limits::REPLY_THROUGH_THE_DOOR;
use temper_ir::values::Value;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::{Answer, Turn};

use super::world::{
    CASES, DEADLINE_MS, Going, INNER, KEYED, REACHES_WITHIN_MS, REFUSED_FOR_ITS_ADDRESS, Run, THIRTY_ONE_DAYS_MS, case,
    case_target, done_answer, holds, name, pay,
};
use crate::Ending;

/// One case: what the far side does first, and how the attempts and the effect must end.
fn case_of(word: &str) -> (Vec<Turn>, Vec<AttemptEnd>, EffectOutcome) {
    let then_done = |first: Turn| vec![first, Turn::Answer(done_answer())];
    let status = |code: u16| Turn::Answer(Answer::plain(code, ""));
    let (transient, unknown) = (
        vec![AttemptEnd::Transient, AttemptEnd::Answered],
        vec![AttemptEnd::Unknown, AttemptEnd::Answered],
    );
    let failed = vec![AttemptEnd::Failed];
    match word {
        "toomany" => (then_done(status(429)), transient, EffectOutcome::Answered),
        "busy" => (then_done(status(503)), transient, EffectOutcome::Answered),
        "broke" => (then_done(status(500)), unknown, EffectOutcome::Answered),
        "badgateway" => (then_done(status(502)), unknown, EffectOutcome::Answered),
        "dropped" => (then_done(Turn::Break), unknown, EffectOutcome::Answered),
        "timedout" => (
            then_done(Turn::AnswerAfter(2 * DEADLINE_MS, done_answer())),
            unknown,
            EffectOutcome::Answered,
        ),
        "missing" => (vec![status(404)], failed, EffectOutcome::Failed),
        "badrequest" => (vec![status(400)], failed, EffectOutcome::Failed),
        "garbled" => (
            vec![Turn::Answer(Answer::plain(200, "not json at all"))],
            failed,
            EffectOutcome::Failed,
        ),
        "wrongtype" => (
            vec![Turn::Answer(Answer::plain(200, r#"{"receipt":7}"#))],
            failed,
            EffectOutcome::Failed,
        ),
        "toolong" => {
            let over = REPLY_THROUGH_THE_DOOR.value().0.saturating_add(1);
            (
                vec![Turn::Answer(Answer::declaring(200, over))],
                failed,
                EffectOutcome::Failed,
            )
        }
        other => panic!("no case {other}"),
    }
}

fn script(run: &mut Run) -> Going<()> {
    for word in CASES {
        let (turns, _, _) = case_of(word);
        run.script(KEYED, &case_target(word), turns);
        run.ask(&case(word), word)?;
    }
    run.until_heard(KEYED, CASES.len(), 2 * DEADLINE_MS + REACHES_WITHIN_MS)?;
    for word in CASES {
        let (_, ends, outcome) = case_of(word);
        let fold = run.until_outcome(word, THIRTY_ONE_DAYS_MS)?;
        holds(fold.ends() == ends, || {
            format!("{word}: the attempts ended {:?} and had to end {ends:?}", fold.ends())
        })?;
        holds(fold.outcome == Some(outcome), || {
            format!(
                "{word}: the effect came to {:?} and had to come to {outcome:?}",
                fold.outcome
            )
        })?;
        let heard = run.heard(KEYED, &case_target(word)).len();
        holds(heard == ends.len(), || {
            format!("{word}: {} attempts went out as {heard} requests", ends.len())
        })?;
    }
    run.ask(&pay(INNER), "inner")?;
    let fold = run.until_outcome("inner", REACHES_WITHIN_MS)?;
    holds(fold.outcome == Some(EffectOutcome::Refused), || {
        format!("a call the door refuses came to {:?}", fold.outcome)
    })?;
    holds(fold.ends() == [AttemptEnd::Refused], || {
        format!("a call the door refuses ended {:?}", fold.ends())
    })?;
    let last = run
        .ledger
        .log("inner")
        .last()
        .and_then(|commit| commit.written.first().cloned());
    let cause = last.and_then(|written| written.fields.get(&name("cause")).cloned());
    holds(cause == Some(Value::Text(REFUSED_FOR_ITS_ADDRESS.to_owned())), || {
        format!("the refused path's move holds the cause {cause:?}")
    })?;
    let answered = run
        .ledger
        .log("busy")
        .last()
        .and_then(|commit| commit.written.first().cloned());
    let receipt = answered.and_then(|written| written.fields.get(&name("receipt")).cloned());
    holds(receipt == Some(Value::Text("r-1".to_owned())), || {
        format!("the applied path's move holds the receipt {receipt:?}, decoded from its answer")
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
