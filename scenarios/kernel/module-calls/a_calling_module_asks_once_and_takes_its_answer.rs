//! covers = ["S-MODULE-11"]
//! route = "dst"
//!
//! A move asks for a calling module's run, and the run goes after that move's commit, on a node, off any handler. Its one
//! call reaches the declared destination once, through the door, with a key of its own, and the destination's reply comes
//! back to the module, which answers what it read of it. The spec takes that answer by the path it declares, so the record
//! holds what the module made of the reply (S-MODULE-06). On a cluster that has been through the seed's faults first.
use temper_kernel::module_call::ModuleEnded;

use super::world::{
    ASK_TARGET, ASKED_ONCE, ASKS_ONCE, COMES_TO_ITS_OUTCOME_WITHIN_MS, Going, Run, TOOK_ANSWER, heard_for, holds, int,
    key_of, order, scripted,
};
use crate::Ending;

fn script(run: &mut Run) -> Going<()> {
    let record = order("once");
    let before = run.ledger.heard().len();
    run.ask(ASKS_ONCE, &record)?;
    let calls = run.until_outcomes(&record, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let ended = calls
        .first()
        .and_then(|call| call.entry.as_ref())
        .map(|entry| entry.ended.clone());
    holds(ended == Some(ModuleEnded::Answered(Some(int(ASKED_ONCE)))), || {
        format!("the run of {ASKS_ONCE} came to {ended:?}, and its reply says {ASKED_ONCE}")
    })?;
    let outcome = calls.first().and_then(|call| call.outcome.clone());
    holds(outcome.as_deref() == Some(TOOK_ANSWER), || {
        format!("the run's answer was taken by {outcome:?}, and the spec declares {TOOK_ANSWER}")
    })?;
    holds(run.field_of(&record, "answer") == Some(int(ASKED_ONCE)), || {
        format!(
            "the record holds {:?}, and the module answered {ASKED_ONCE}",
            run.field_of(&record, "answer")
        )
    })?;
    holds(run.status_of(&record).as_deref() == Some("Answered"), || {
        format!("the record's status is {:?}", run.status_of(&record))
    })?;
    let heard = run.ledger.heard();
    let new = &heard[before.min(heard.len())..];
    let asked = heard_for(new, ASK_TARGET);
    holds(new.len() == 1 && asked.len() == 1, || {
        let each: Vec<String> = new.iter().map(|one| format!("{} {}", one.method, one.target)).collect();
        format!("the destination heard {each:?} for one run of one call")
    })?;
    let call = asked[0];
    holds(call.method == "POST" && call.body == b"ask", || {
        format!(
            "the call reached the destination as {} with {:?}",
            call.method,
            String::from_utf8_lossy(&call.body)
        )
    })?;
    holds(!key_of(call).is_empty(), || "the call carried no key".to_owned())?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, script)
}
