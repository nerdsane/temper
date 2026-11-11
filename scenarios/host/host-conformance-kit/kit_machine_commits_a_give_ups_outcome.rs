//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a give-up is recorded where the machine can read it and commit its outcome"
//!
//! A timer fails every run until its retries are spent. The host then runs the machine on the give-up, and
//! the machine reads the record in that run's transaction and journals its outcome. While the give-up is
//! held back, each such run fails after journaling, and must leave the record as it was and no outcome. Once
//! it is let go, the next run journals the outcome and says so, and the host takes the record away in that
//! same commit. The holder dies, and the next holder holds that outcome and no record, so no give-up is
//! journaled twice.
use super::kit::{ATTEMPTS, Asks, Condition, ask_until_answered, is_up, soak, start, verdict, wait_between_tries};
use super::kit_journals::{Journals, RETRIES, TIMER};
use crate::Ending;
use crate::sample::request;
use crate::workload::Writes;
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, Step, World};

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

/// The kit's checks, and how many runs of the timer the host began. Once it has given up, a run of it is a
/// run on the give-up.
#[derive(Default)]
struct Heard {
    asks: Asks,
    timer_runs: u64,
}
impl Scenario for Heard {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.asks.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::TimerStarted { actor, timer, .. } if actor == ACTOR && timer == TIMER => self.timer_runs += 1,
            _ => {}
        }
        self.asks.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.asks.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.asks.across_nodes(world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.asks.done(world)
    }
}

/// What the machine's own transaction reads now, of records and of outcomes.
fn look(sim: &mut Sim<Journals>, checks: &mut Asks, ids: &mut Ids) -> Result<Option<String>, Failure> {
    let answer = ask_until_answered(sim, checks, ACTOR, &request("look", ids.next()))?;
    Ok(answer.map(|reply| String::from_utf8_lossy(&reply).into_owned()))
}

fn script(sim: &mut Sim<Journals>, condition: Condition, checks: &mut Heard) -> Result<Result<(), String>, Failure> {
    let record = format!("{TIMER}:{ATTEMPTS_MADE} | ");
    let outcome = format!(" | {TIMER}:{ATTEMPTS_MADE}");
    let mut ids = Ids(FIRST_ID);
    checks.asks.load = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.asks.load = None;
    if ask_until_answered(sim, &mut checks.asks, ACTOR, &request("arm", ids.next()))?.is_none() {
        return Ok(Err("the timer's setting was never answered: nothing tested".to_owned()));
    }
    // Held back: the runs of the timer the host began by the time the record was first read.
    let mut runs_at_record = None;
    let mut last = None;
    for _ in 0..LOOKS {
        last = look(sim, &mut checks.asks, &mut ids)?;
        match last.as_deref() {
            Some(read) if read == record => {
                let at_record = *runs_at_record.get_or_insert(checks.timer_runs);
                if checks.timer_runs > at_record {
                    break;
                }
            }
            Some(read) if runs_at_record.is_some() => {
                return Ok(Err(format!(
                    "a run on a give-up held back failed after journaling its outcome, and the machine reads {read:?}"
                )));
            }
            _ => {}
        }
        wait_between_tries(sim, checks)?;
    }
    let Some(at_record) = runs_at_record else {
        let world = sim.world();
        let recorded = world.nodes().iter().any(|node| {
            node.timer_give_ups(ACTOR)
                .is_ok_and(|ups| ups.iter().any(|up| up.timer == TIMER))
        });
        return Ok(Err(format!(
            "a timer out of retries: a record {} there, and the machine's transaction last read {last:?}",
            if recorded { "is" } else { "is not" }
        )));
    };
    if checks.timer_runs <= at_record || last.as_deref() != Some(record.as_str()) {
        return Ok(Err(
            "no run on a give-up held back began after its record was read: nothing tested".to_owned(),
        ));
    }
    if ask_until_answered(sim, &mut checks.asks, ACTOR, &request("release", ids.next()))?.is_none() {
        return Ok(Err("the give-up was never let go: nothing tested".to_owned()));
    }
    // Let go: the next run journals the outcome, and the record goes in that commit.
    let mut journaled = None;
    for _ in 0..LOOKS {
        journaled = look(sim, &mut checks.asks, &mut ids)?;
        match journaled.as_deref() {
            Some(read) if read == outcome => break,
            Some(read) if read == record => {}
            Some(read) => {
                return Ok(Err(format!(
                    "the machine journaled a give-up's outcome in the host's run on it, and reads {read:?}"
                )));
            }
            None => {}
        }
        wait_between_tries(sim, checks)?;
    }
    if journaled.as_deref() != Some(outcome.as_str()) {
        return Ok(Err(format!(
            "the machine journaled a give-up's outcome, for the host to take its record away, and reads {journaled:?}"
        )));
    }
    let Some(holder) = checks.asks.holders.get(ACTOR).copied() else {
        return Ok(Err("no node held the actor: nothing tested".to_owned()));
    };
    if is_up(&sim.world(), holder) {
        sim.apply(Step::Crash(holder), checks)?;
    }
    let restored = look(sim, &mut checks.asks, &mut ids)?;
    if restored.as_deref() != Some(outcome.as_str()) {
        return Ok(Err(format!(
            "after its holder died, the machine reads {restored:?} of a give-up whose outcome it committed"
        )));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Heard::default();
    let mut sim = start::<Journals>(seed, condition, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
