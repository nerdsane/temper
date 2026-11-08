//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a lost node's actors with pending work are taken over with nothing else asking"
//!
//! Node 1 holds an actor with a timer due soon, and dies for good before it comes due. No message
//! ever asks for that actor again. Another node must claim it and run the timer.
use crate::Ending;
use crate::sample::Sample;
use temper_sim::{Event, FaultKind, NodeView, Options, Scenario, Sim, Step, World};

const ACTOR: &str = "pending";

#[derive(Default)]
struct TakenOver {
    answered: bool,
    fired_on: Option<u64>,
}
impl Scenario for TakenOver {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.answered |= matches!(event, Event::Answered { .. });
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if node.rows(ACTOR, b"fired/t")?.is_some_and(|rows| !rows.is_empty()) {
            self.fired_on = Some(node.id());
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.fired_on.is_some()
    }
}

fn scripted(seed: u64, checks: &mut TakenOver) -> Result<Sim<Sample>, temper_sim::Failure> {
    let faults = vec![FaultKind::StoreReplyLost, FaultKind::MessageLost, FaultKind::ClockSkew];
    let options = Options {
        faults,
        stay_dead: vec![1],
        steps: 60_000,
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(1, ACTOR, b"timer t 30000 8 0", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::Crash(1), checks)?;
    sim.run(checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = TakenOver::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let trace = sim.trace_hash();
    if !checks.answered {
        return Ending::failed(trace, "the timer's setting was never answered: nothing tested");
    }
    match checks.fired_on {
        Some(1) => Ending::failed(trace, "the timer ran on the node that died"),
        Some(_) => Ending::passed(trace),
        None => Ending::failed(
            trace,
            format!(
                "node 1 died and in {} ms nothing took its actor over",
                sim.world().elapsed_ms()
            ),
        ),
    }
}
