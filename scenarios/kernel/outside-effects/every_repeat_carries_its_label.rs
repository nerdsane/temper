//! covers = ["S-DOOR-12"]
//! route = "dst"
//!
//! An effect that may run twice says so. The holder is lost between a send and its journal write, the kernel
//! resends with the same key, and a target that ignores keys runs it twice, so that effect must carry "may repeat"
//! in its commit, as its destination declares it. An effect to a target that honours its key must not.
use temper_ir::kinds::door::Door;
use temper_kernel::effects::AttemptEnd;
use temper_sim::outside::Turn;

use super::world::{
    BARE, Going, KEYED, REACHES_WITHIN_MS, Run, THIRTY_ONE_DAYS_MS, charge_target, done_answer, doors, holds, name, pay,
};
use crate::Ending;

const ANSWERS_AFTER_MS: u64 = 100_000;

fn runs_twice(run: &mut Run, destination: &'static str, record: &str) -> Going<bool> {
    run.script(
        destination,
        &charge_target(),
        vec![
            Turn::AnswerAfter(ANSWERS_AFTER_MS, done_answer()),
            Turn::Answer(done_answer()),
        ],
    );
    run.ask(&pay(destination), record)?;
    run.until_heard(destination, 1, REACHES_WITHIN_MS)?;
    run.lose_holder(record)?;
    let fold = run.until_outcome(record, THIRTY_ONE_DAYS_MS)?;
    holds(fold.ends() == [AttemptEnd::Unknown, AttemptEnd::Answered], || {
        format!(
            "{destination}: the holder was lost after a send, and the attempts ended {:?}",
            fold.ends()
        )
    })?;
    let heard = run.heard(destination, &charge_target()).len();
    holds(heard == 2, || {
        format!("{destination}: the far side heard {heard} requests")
    })?;
    Ok(fold.asked.may_repeat)
}

fn script(run: &mut Run) -> Going<()> {
    let bare_door = doors().into_iter().find_map(|door| match door {
        Door::Destination(destination) if destination.name == name(BARE) => Some(destination),
        _ => None,
    });
    holds(bare_door.is_some_and(|door| door.may_repeat()), || {
        "a destination that does not honour keys has no label in the IR".to_owned()
    })?;
    let labelled = runs_twice(run, BARE, "bare")?;
    holds(labelled, || {
        "an effect to a target that ignores keys ran twice and carries no may repeat label".to_owned()
    })?;
    let labelled = runs_twice(run, KEYED, "keyed")?;
    holds(!labelled, || {
        "an effect to a target that honours its key carries the may repeat label".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
