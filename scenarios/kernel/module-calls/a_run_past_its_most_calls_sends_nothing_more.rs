//! covers = ["S-MODULE-09"]
//! route = "dst"
//!
//! A run keeps to its contract's most calls, enforced at run time (S-MODULE-09). A module that asks twice, under a bundle
//! that lets it make one call, has its first call reach the destination and its second go nowhere: the run ends failed
//! with no result, the spec takes its failed path, and the first call's effect stands. The same module under a bundle that
//! lets it make both pages through them, each reaching the destination once, and the spec takes what it made of both
//! replies. On a cluster that has been through the seed's faults first.
use temper_kernel::module_call::ModuleEnded;

use super::world::{
    AGAIN_TARGET, ASK_TARGET, ASKS_TWICE, CALL_FAILED, COMES_TO_ITS_OUTCOME_WITHIN_MS, Going, PAGED, PAGES, Run,
    TOOK_ANSWER, heard_for, holds, int, order, scripted,
};
use crate::Ending;

/// What the destination heard since `before`, as the method and target of each.
fn heard_since(run: &Run, before: usize) -> Vec<(String, String)> {
    let heard = run.ledger.heard();
    let new = &heard[before.min(heard.len())..];
    new.iter().map(|one| (one.method.clone(), one.target.clone())).collect()
}

fn script(run: &mut Run) -> Going<()> {
    let one_call = order("one-call");
    let before = run.ledger.heard().len();
    run.ask(ASKS_TWICE, &one_call)?;
    let calls = run.until_outcomes(&one_call, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let ended = calls
        .first()
        .and_then(|call| call.entry.as_ref())
        .map(|entry| entry.ended.clone());
    holds(matches!(ended, Some(ModuleEnded::Failed(_))), || {
        format!("a run past its most calls came to {ended:?}, and it ends failed")
    })?;
    let outcome = calls.first().and_then(|call| call.outcome.clone());
    holds(outcome.as_deref() == Some(CALL_FAILED), || {
        format!("a run past its most calls was taken by {outcome:?}, and the spec declares {CALL_FAILED}")
    })?;
    holds(run.status_of(&one_call).as_deref() == Some("Failed"), || {
        format!(
            "a run past its most calls left its record {:?}",
            run.status_of(&one_call)
        )
    })?;
    let heard = heard_since(run, before);
    let wanted = vec![("POST".to_owned(), ASK_TARGET.to_owned())];
    holds(heard == wanted, || {
        format!("a run its bundle lets make one call reached the destination with {heard:?}")
    })?;

    let two_calls = order("two-calls");
    let before = run.ledger.heard().len();
    run.ask(PAGES, &two_calls)?;
    let calls = run.until_outcomes(&two_calls, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let ended = calls
        .first()
        .and_then(|call| call.entry.as_ref())
        .map(|entry| entry.ended.clone());
    holds(ended == Some(ModuleEnded::Answered(Some(int(PAGED)))), || {
        format!("a run of two calls came to {ended:?}, and its replies say {PAGED}")
    })?;
    let outcome = calls.first().and_then(|call| call.outcome.clone());
    holds(outcome.as_deref() == Some(TOOK_ANSWER), || {
        format!("a run of two calls was taken by {outcome:?}")
    })?;
    let heard = run.ledger.heard();
    let new = &heard[before.min(heard.len())..];
    let (asked, again) = (heard_for(new, ASK_TARGET).len(), heard_for(new, AGAIN_TARGET).len());
    holds(new.len() == 2 && asked == 1 && again == 1, || {
        format!(
            "a run of two calls reached the destination with {:?}",
            heard_since(run, before)
        )
    })?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
