//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a give-up is recorded where the machine can read it and commit its outcome"
//!
//! A timer fails every run until its retries are spent. The machine reads the give-up in its own
//! transaction. A run that fails after reading it and journaling its outcome leaves the record as it was.
//! One that returns Ok commits the outcome and takes the record away in one commit. The holder dies, and
//! the next holder holds that outcome and no record, so no give-up is journaled twice.
use super::kit::{
    ATTEMPTS, Asks, Condition, ask_once, ask_until_answered, is_up, soak, start, verdict, wait_between_tries,
};
use super::kit_journals::{Journals, RETRIES, TIMER};
use crate::Ending;
use crate::sample::request;
use crate::workload::Writes;
use temper_sim::{Failure, NodeView, Sim, Step};

const ACTOR: &str = "journals-give-ups";
const ATTEMPTS_MADE: u32 = RETRIES + 1;
/// Far above any request of the load, so that an answer is this scenario's own.
const FIRST_ID: u64 = 1 << 50;
/// Long enough for every retry of a timer on a schedule with faults on.
const LOOKS: usize = 4 * ATTEMPTS;

struct Ids(u64);
impl Ids {
    fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// What the machine's own transaction reads now, of records and of outcomes.
fn look(sim: &mut Sim<Journals>, checks: &mut Asks, ids: &mut Ids) -> Result<Option<String>, Failure> {
    let answer = ask_until_answered(sim, checks, ACTOR, &request("look", ids.next()))?;
    Ok(answer.map(|reply| String::from_utf8_lossy(&reply).into_owned()))
}

fn script(sim: &mut Sim<Journals>, condition: Condition, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    let record = format!("{TIMER}:{ATTEMPTS_MADE} | ");
    let outcome = format!(" | {TIMER}:{ATTEMPTS_MADE}");
    let mut ids = Ids(FIRST_ID);
    checks.load = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.load = None;
    if ask_until_answered(sim, checks, ACTOR, &request("arm", ids.next()))?.is_none() {
        return Ok(Err("the timer's setting was never answered: nothing tested".to_owned()));
    }
    let mut last = None;
    for _ in 0..LOOKS {
        last = look(sim, checks, &mut ids)?;
        if last.as_deref() == Some(record.as_str()) {
            break;
        }
        wait_between_tries(sim, checks)?;
    }
    if last.as_deref() != Some(record.as_str()) {
        let world = sim.world();
        let recorded = world.nodes().iter().any(|node| {
            node.timer_give_ups(ACTOR)
                .is_ok_and(|ups| ups.iter().any(|up| up.timer == TIMER))
        });
        return Ok(Err(format!(
            "a timer out of retries: a record {} there, and the machine's transaction last read {last:?}",
            if recorded { "is" } else { "is not" }
        )));
    }
    let failing = ids.next();
    for _ in 0..ATTEMPTS {
        if let Some(asker) = sim.world().nodes().first().map(NodeView::id) {
            ask_once(sim, checks, asker, ACTOR, &request("journal-then-fail", failing))?;
        }
        if checks.ended.contains(&failing) {
            break;
        }
        wait_between_tries(sim, checks)?;
    }
    if !checks.ended.contains(&failing) {
        return Ok(Err(
            "no run that fails after journaling ended: nothing tested".to_owned()
        ));
    }
    let after_failing = look(sim, checks, &mut ids)?;
    if after_failing.as_deref() != Some(record.as_str()) {
        return Ok(Err(format!(
            "a run that failed took back nothing of a give-up it journaled: the machine reads {after_failing:?}"
        )));
    }
    if ask_until_answered(sim, checks, ACTOR, &request("journal", ids.next()))?.is_none() {
        return Ok(Err("no run that journals was answered: nothing tested".to_owned()));
    }
    let journaled = look(sim, checks, &mut ids)?;
    if journaled.as_deref() != Some(outcome.as_str()) {
        return Ok(Err(format!(
            "the machine committed a give-up's outcome and took its record away, and it reads {journaled:?}"
        )));
    }
    let Some(holder) = checks.holders.get(ACTOR).copied() else {
        return Ok(Err("no node held the actor: nothing tested".to_owned()));
    };
    if is_up(&sim.world(), holder) {
        sim.apply(Step::Crash(holder), checks)?;
    }
    let restored = look(sim, checks, &mut ids)?;
    if restored.as_deref() != Some(outcome.as_str()) {
        return Ok(Err(format!(
            "after its holder died, the machine reads {restored:?} of a give-up whose outcome it committed"
        )));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Asks::default();
    let mut sim = start::<Journals>(seed, condition, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
