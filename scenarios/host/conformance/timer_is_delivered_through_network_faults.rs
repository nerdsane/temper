//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A wake crosses the network, so the network's faults reach it: frames lost, late, repeated and out of
//! order, a split, and a live holder replaced. Each node sets a timer on an actor of its own, each actor
//! unloads, nothing else asks for it, and every timer must run, with a wake crossing the network, or this
//! says nothing. It runs this seed and the next, and holds each to all of that.
use super::wake_scripted::{JobsDueIn, RAN, committed, runs_of, setting};
use crate::Ending;
use crate::workload::folded;
use std::collections::BTreeSet;
use temper_kernel::commit::MachineFrom;
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Scenario, Sim, World};

const ACTORS: [(u64, &str); 3] = [(1, "t1"), (2, "t2"), (3, "t3")];
const IDLE_MS: u64 = 5_000;
const DUE_IN_MS: u64 = 90_000;

/// The real machine serving the jobs' app, with their timers due soon enough for the faults to meet.
type Jobs = MachineFrom<JobsDueIn<DUE_IN_MS>>;

#[derive(Default)]
struct Delivered {
    set: BTreeSet<String>,
    unloaded: BTreeSet<String>,
    fired: BTreeSet<String>,
    wakes: u64,
}
impl Scenario for Delivered {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, reply, .. } if committed(body, reply) => {
                self.set.insert(actor.clone());
            }
            Event::Unloaded { actor, .. } => {
                self.unloaded.insert(actor.clone());
            }
            Event::WakeSent { .. } => self.wakes += 1,
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if runs_of(node, &actor, RAN)? > 0 {
                self.fired.insert(actor);
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.set.len() == ACTORS.len() && self.set.iter().all(|actor| self.fired.contains(actor))
    }
}

fn scripted(seed: u64, checks: &mut Delivered) -> Result<Sim<Jobs>, Failure> {
    let options = Options {
        faults: vec![
            FaultKind::MessageLost,
            FaultKind::MessageDelayed,
            FaultKind::MessageDuplicated,
            FaultKind::MessageReordered,
            FaultKind::Partition,
            FaultKind::Takeover,
        ],
        steps: 60_000,
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<Jobs>::start(seed, options, checks)?;
    for (node, actor) in ACTORS {
        sim.send(node, actor, &setting(actor), checks)?;
    }
    sim.drive(checks, |_| true, |_| false)?;
    sim.run(checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    for seed in [seed, seed + 1] {
        let mut checks = Delivered::default();
        let sim = match scripted(seed, &mut checks) {
            Ok(sim) => sim,
            Err(failure) => {
                hashes.push(failure.trace);
                return Ending::failed(folded(&hashes), failure.message);
            }
        };
        hashes.push(sim.trace_hash());
        let never: Vec<&String> = checks
            .set
            .iter()
            .filter(|actor| !checks.fired.contains(*actor))
            .collect();
        if checks.set.len() < ACTORS.len() {
            let set = &checks.set;
            let message = format!("only {set:?} had a timer's setting answered: nothing tested");
            return Ending::failed(folded(&hashes), message);
        }
        if !never.is_empty() {
            let ms = sim.world().elapsed_ms();
            let message = format!("timers set and answered that never ran: {never:?}, in {ms} ms");
            return Ending::failed(folded(&hashes), message);
        }
        if checks.unloaded.is_empty() {
            return Ending::failed(folded(&hashes), "no actor unloaded before its timer: nothing tested");
        }
        if checks.wakes == 0 {
            return Ending::failed(
                folded(&hashes),
                format!("no wake crossed the network on seed {seed}: nothing tested"),
            );
        }
    }
    Ending::passed(folded(&hashes))
}
