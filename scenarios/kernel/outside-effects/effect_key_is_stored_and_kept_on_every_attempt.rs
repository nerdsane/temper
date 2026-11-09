//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! The key is a digest of the sending actor, the move's key, the commit's position and the step, stored in the
//! commit and kept on every attempt, and each attempt is journaled when it starts and when it ends. A retry
//! keeps the key, so no attempt looks new to a target that honours keys (L2-060, L2-065). Two actors' effects
//! under one caller's key at one position differ, and so do two effects of one commit.
use temper_egress::effects::KEY_HEADER;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::{Answer, Turn};

use super::world::{
    FIRST, Going, KEYED, PAY_TWO, REACHES_WITHIN_MS, Run, SECOND, THIRTY_ONE_DAYS_MS, charge_target, done_answer,
    holds, pay, target_of,
};
use crate::Ending;

const CALLERS_KEY: &str = "the-callers-key";

fn busy() -> Turn {
    Turn::Answer(Answer::plain(503, ""))
}

fn script(run: &mut Run) -> Going<()> {
    run.script(
        KEYED,
        &charge_target(),
        vec![busy(), busy(), Turn::Answer(done_answer())],
    );
    run.ask_under(&pay(KEYED), "p1", CALLERS_KEY)?;
    run.until_heard(KEYED, 1, REACHES_WITHIN_MS)?;
    let fold = run.until_outcome("p1", THIRTY_ONE_DAYS_MS)?;
    let heard = run.heard(KEYED, &charge_target());
    holds(heard.len() == 3, || {
        format!("three attempts went out as {} requests", heard.len())
    })?;
    for one in &heard {
        holds(one.header(KEY_HEADER) == [fold.asked.key.as_str()], || {
            format!(
                "an attempt went out with {:?}, and its commit stored {}",
                one.header(KEY_HEADER),
                fold.asked.key
            )
        })?;
    }
    holds(
        fold.asked.key != CALLERS_KEY && !fold.asked.key.contains(CALLERS_KEY),
        || format!("the effect's key {} is not a digest of the caller's", fold.asked.key),
    )?;
    let attempts: Vec<u32> = fold.started.iter().map(|(attempt, _)| *attempt).collect();
    holds(attempts == [1, 2, 3], || {
        format!("the log started attempts {attempts:?}")
    })?;
    let wanted = [AttemptEnd::Transient, AttemptEnd::Transient, AttemptEnd::Answered];
    holds(fold.ends() == wanted, || {
        format!("the attempts ended {:?}", fold.ends())
    })?;
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("the effect came to {:?}", fold.outcome)
    })?;
    run.ask_under(&pay(KEYED), "p2", CALLERS_KEY)?;
    let other = run.until_outcome("p2", REACHES_WITHIN_MS)?;
    holds(other.asked.key != fold.asked.key, || {
        format!("two actors' effects share the key {}", other.asked.key)
    })?;
    holds(other.asked.key.len() == fold.asked.key.len(), || {
        format!("a digest changed its size: {} and {}", other.asked.key, fold.asked.key)
    })?;
    run.ask(PAY_TWO, "p3")?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || "a commit's two effects did not both go out".to_owned(),
        |run| !run.heard(KEYED, &target_of(FIRST)).is_empty() && !run.heard(KEYED, &target_of(SECOND)).is_empty(),
    )?;
    let two = run.effects("p3")?;
    holds(two.len() == 2 && two[0].asked.key != two[1].asked.key, || {
        format!("one commit's two effects stored {two:?}")
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
