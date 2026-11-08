//! covers = ["C-09"]
//! route = "dst"
//! fact = "a replaced holder's work never becomes visible"
//!
//! A holder stalls and another claims the actor. The stalled holder wakes and commits a write, which
//! must never be seen, even when the new holder dies before it has stored anything and a third
//! restores what the bucket has.
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, IoId, Options, Scenario, Sim, Step, World};

const ACTOR: &str = "a";

#[derive(Default)]
struct Watch {
    /// Writes a holder committed after the bucket already named a newer epoch.
    late: BTreeSet<u64>,
    /// Restores checked after there was late work to look for.
    checked: u64,
    answered: BTreeSet<u64>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Committed {
                actor,
                epoch,
                body: Some(body),
                ..
            } => {
                if world.owner_epoch(actor).is_some_and(|owner| owner > *epoch) {
                    self.late.extend(request_id(body));
                }
            }
            Event::Answered { body, .. } => {
                self.answered.extend(request_id(body));
            }
            Event::Restored { node, actor, epoch } => {
                let Some(view) = world.nodes().into_iter().find(|n| n.id() == *node) else {
                    return Ok(());
                };
                if let Some(rows) = view.rows(actor, b"row/")? {
                    for id in ids(&rows) {
                        if self.late.contains(&id) {
                            return Err(format!(
                                "{actor} restored at epoch {epoch} on node {node} shows write {id}, committed by a holder already replaced"
                            ));
                        }
                    }
                    self.checked += u64::from(!self.late.is_empty());
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn node_of(step: &Step) -> Option<u64> {
    match step {
        Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) | Step::Drop(id) => Some(id.process().node),
        Step::Poll(n, _) | Step::Wake(n, _) | Step::Work(n, _) | Step::Report(n, _) | Step::Timer(n) => Some(*n),
        Step::NetOpen(n, _) | Step::NetBreak(n, _) => Some(*n),
        _ => None,
    }
}

/// A file on its way to the bucket from this node.
fn file_upload(step: &Step, node: u64) -> bool {
    matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == node)
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, temper_sim::Failure> {
    let options = Options {
        faults: vec![],
        revive: false,
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options)?;
    // Node 1 holds the actor, and its first write is answered.
    sim.send(1, ACTOR, &request("add", 1))?;
    sim.drive(checks, |_| true, |_| false)?;
    // Node 1 stalls. Node 2's lease goes on, and it claims the actor.
    sim.apply(Step::Pause(1), checks)?;
    sim.pass(15_000, &[2, 3], checks)?;
    sim.send(2, ACTOR, &request("add", 2))?;
    let not_node_1 = |step: &Step| node_of(step) != Some(1) && !file_upload(step, 2);
    sim.drive(checks, not_node_1, |w| w.owner_epoch(ACTOR).is_some_and(|e| e > 1))?;
    // It wakes before node 2 has stored anything, and takes a write it may no longer answer.
    sim.apply(Step::Resume(1), checks)?;
    sim.send(1, ACTOR, &request("add", 3))?;
    let only_node_1 = |step: &Step| node_of(step) == Some(1);
    sim.drive(checks, only_node_1, |_| false)?;
    // Node 2 dies with nothing stored, and node 3 restores what the bucket has.
    sim.apply(Step::Crash(2), checks)?;
    sim.send(3, ACTOR, &request("read", 4))?;
    sim.drive(checks, |step| node_of(step) != Some(1), |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = scripted(seed, &mut checks);
    let sim = match sim {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if checks.late.is_empty() {
        Err("the stalled holder committed nothing after it was replaced: nothing tested".to_owned())
    } else if checks.checked == 0 {
        Err("no restore came after the replaced holder's commit: nothing tested".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
