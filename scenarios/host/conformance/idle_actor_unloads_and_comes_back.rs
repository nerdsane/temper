//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "unload"
//!
//! An actor with nothing to do unloads, and its next request finds it as it was. The pinned runtime
//! unloads on an idle timer alone, so this is all of the fact a scenario can reach.
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};

const ACTOR: &str = "a";
const IDLE_MS: u64 = 5_000;

#[derive(Default)]
struct Watch {
    unloaded: bool,
    read_back: Option<Vec<u8>>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Unloaded { actor, .. } if actor == ACTOR => self.unloaded = true,
            Event::Answered { body, reply, .. } if body.starts_with(b"read") => self.read_back = Some(reply.clone()),
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(1, ACTOR, &request("add", 1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(4 * IDLE_MS, &[1, 2, 3], checks)?;
    let still_loaded = sim
        .world()
        .nodes()
        .iter()
        .any(|n| n.actors().iter().any(|a| a == ACTOR));
    if still_loaded {
        checks.unloaded = false;
    }
    sim.send(1, ACTOR, &request("read", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.unloaded {
        Err("an idle actor never unloaded".to_owned())
    } else if checks.read_back.as_deref() != Some(b"1") {
        Err(format!(
            "after an unload the actor read {:?}, with write 1 answered before it",
            checks.read_back.map(|r| String::from_utf8_lossy(&r).into_owned())
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
