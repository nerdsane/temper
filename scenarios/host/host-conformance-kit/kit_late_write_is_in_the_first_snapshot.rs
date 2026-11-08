//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a late write that lands after the claim and before the new holder's listing is in that holder's first snapshot, with no failure and with the next holder failing first"
//!
//! A replaced holder's write lands after the next claim and before that holder lists. Its caller hears a
//! typed unknown. With no failure at all, and again with the next holder failing first, the holder that
//! lists it holds it, shows it, and keeps it: its first snapshot has it, so a restore after that holder dies
//! has it too. The machine is built to cope with this window, so it must stay true and be seen.
use super::kit::{
    KitActor, LateWrite, Next, RoundResult, Stale, a_late_write, in_both_cases, in_rounds, restore_again,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::Sim;

fn case(sim: &mut Sim<KitActor>, checks: &mut Stale, next: Next) -> RoundResult {
    let Some(write) = a_late_write(sim, checks, next, |id, _| request("add", id))? else {
        return Ok(Ok(false));
    };
    let LateWrite {
        actor,
        late,
        serving,
        answered,
    } = write;
    if checks.answered.contains(&late) {
        return Ok(Err(format!("{next:?}: the late write {late}'s caller was answered")));
    }
    let held = checks.restored_rows.get(&actor).cloned().unwrap_or_default();
    if !held.contains(&late) {
        return Ok(Err(format!(
            "{next:?}: write {late} landed before node {serving} listed {actor}, and its restore holds {held:?}"
        )));
    }
    let saw = checks.shown_to_caller(answered).unwrap_or_default();
    if !saw.contains(&late) {
        return Ok(Err(format!(
            "{next:?}: node {serving} restored write {late}, and write {answered} after it saw {saw:?}"
        )));
    }
    let Some(again) = restore_again(sim, checks, &actor, serving)? else {
        return Ok(Ok(false));
    };
    if !again.contains(&late) {
        return Ok(Err(format!(
            "{next:?}: write {late} was not in node {serving}'s first snapshot: a restore after it holds {again:?}"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no late write came back in both cases", |sim, checks| {
        in_both_cases(sim, checks, case)
    })
}
