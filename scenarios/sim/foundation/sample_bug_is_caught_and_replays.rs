//! covers = ["C-09"]
//! route = "dst"
//!
//! A small actor counts writes in memory, as if memory lasted. The checks catch it, and its seed
//! replays to the same failure and the same trace.
use crate::Ending;
use crate::workload::{Writes, run_seed};
use std::collections::BTreeMap;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Options, Request, Scenario, Schedule, World};

/// The bug: a count kept only in memory.
#[derive(Debug, Default)]
struct Forgetful {
    count: u64,
}
impl ActorMachine for Forgetful {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.count += 1;
        txn.put(request, b"1")?;
        Ok(self.count.to_string().into_bytes())
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

/// A count may not go backwards from one answer to the next.
struct CountsNeverFall {
    writes: Writes,
    highest: BTreeMap<String, u64>,
}
impl Scenario for CountsNeverFall {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { actor, reply, .. } = event {
            let count: u64 = String::from_utf8_lossy(reply)
                .parse()
                .map_err(|_| "a count is a number")?;
            let highest = self.highest.entry(actor.clone()).or_default();
            if count < *highest {
                return Err(format!("{actor} answered count {count} after answering {highest}"));
            }
            *highest = count;
        }
        Ok(())
    }
}

fn attempt(seed: u64) -> (String, Option<String>) {
    let mut checks = CountsNeverFall {
        writes: Writes::mixed("add", 2),
        highest: BTreeMap::new(),
    };
    let (sim, failure) = run_seed::<Forgetful>(seed, Options::default(), &mut checks);
    (sim.trace_hash(), failure.map(|f| f.message))
}

const SEEDS: u64 = 24;

pub fn run(seed: u64) -> Ending {
    let caught = (seed..seed.saturating_add(SEEDS)).find_map(|s| {
        let (trace, failure) = attempt(s);
        failure.map(|message| (s, trace, message))
    });
    let Some((at, trace, message)) = caught else {
        let (trace, _) = attempt(seed);
        return Ending::failed(trace, format!("the bug went uncaught over {SEEDS} seeds from {seed}"));
    };
    let (again, replayed) = attempt(at);
    if again != trace || replayed.as_deref() != Some(message.as_str()) {
        return Ending::failed(
            trace,
            format!("seed {at} did not replay: {again} and {replayed:?}, after {message}"),
        );
    }
    Ending::passed(trace)
}
