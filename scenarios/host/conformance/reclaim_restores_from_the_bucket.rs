//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "A restore is a whole prefix of the actor's history: a node that claims an actor back restores what the bucket holds, never what its own replaced activation left on its disk"
//!
//! The barrier on a host that fences at the reply leans on this (`models/kernel/stateright/barrier-on-host-asks`): a
//! node replaced while a write of its own was still on its way, decided under rules a change has since replaced, must
//! not carry that write into what it serves when it claims the actor back after the change is answered.
//!
//! Node 1's handler for write 3 is open when node 2's clock creeps past node 1's lease. Node 2 claims the actor, stores
//! its first snapshot and answers write 2, while node 1 renews and serves throughout. Node 1's handler then commits write
//! 3 into its own database, its caller hears that it may have run, and its file lands in node 1's own old area. Node 2
//! dies and node 3 stalls. Time passes on node 1 alone until node 2's lease has run out on its clock. Asked again, node
//! 1, alive all along, claims the actor back at a later epoch. What its restore gives it must hold write 2 and not write 3.
//!
//! Why the script goes this way: a node stalled past its lease stops when it wakes, so that life never claims the actor
//! back, hence the creep. Node 1's write fails its ownership check, which unloads node 1's replaced activation, so its
//! next request claims afresh. Node 2 renewed while its clock was ahead, so node 1 waits that much longer, or it routes
//! the request to node 2 and gets no connection.
//!
//! The pinned runtime keeps this fact as it stands: it reuses a local file only after an eviction, at exactly the next
//! epoch, in the same process (`vendor/temperd/docs/storage.md`). So this scenario has never failed on it and has no red.
//! It lands as coverage, which counts for nothing toward S-LOG-06's row until it fails on something. It is here so that a
//! change to the runtime's reuse, or to how a replaced holder lets go, is caught.
use super::scripted::{ACTOR, held_by_node_1, lease_runs_out, node_2_creeps_past_node_1, not_on};
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id, written};
use crate::workload::ending;
use temper_sim::{Event, Failure, NodeView, Scenario, Sim, Step, World};

/// Node 1's write, its file on its way when node 2 replaces it.
const FENCED: u64 = 3;
/// Node 2's write, answered under its first snapshot.
const ANSWERED: u64 = 2;
/// Node 1's read once node 2 is gone.
const READ: u64 = 4;
/// How many longest leases pass on node 1 before it is asked again: the creep's three, its own and one to spare.
const LEASES_AFTER_THE_CREEP: u64 = 5;

#[derive(Default)]
struct Watch {
    committed_on_node_1: bool,
    node_2_epoch: Option<u64>,
    answered: Vec<u64>,
    in_doubt: Vec<u64>,
    /// The epoch node 1 claimed the actor back at, after node 2's, and the writes its restore gave it.
    back_on_node_1: Option<(u64, Vec<u64>)>,
    held_at_the_end: Vec<u64>,
    /// Every restore of the actor, as (node, epoch), and every node that stopped, for a run that tested nothing.
    restores: Vec<(u64, u64)>,
    stopped: Vec<u64>,
    unloaded: Vec<u64>,
    /// How node 1's read after node 2 died ended, and every claim node 1 began.
    read_back: Option<String>,
    claims_on_node_1: Vec<u64>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                node: 1,
                actor,
                body: Some(body),
                ..
            } if actor == ACTOR && request_id(body) == Some(FENCED) => self.committed_on_node_1 = true,
            Event::Answered { body, reply, .. } => {
                if request_id(body) == Some(READ) {
                    self.read_back = Some(format!("answered {:?}", String::from_utf8_lossy(reply)));
                }
                self.answered.extend(request_id(body));
            }
            Event::NotAnswered { body, error, .. } if request_id(body) == Some(READ) => {
                self.read_back = Some(format!("not answered: {error}"));
            }
            Event::NotAnswered {
                body,
                may_have_run: true,
                ..
            } => self.in_doubt.extend(request_id(body)),
            Event::RestoreBegan { node: 2, actor, epoch } if actor == ACTOR => self.node_2_epoch = Some(*epoch),
            Event::RestoreBegan { node: 1, actor, epoch } if actor == ACTOR => self.claims_on_node_1.push(*epoch),
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } if actor == ACTOR => {
                self.restores.push((*node, *epoch));
                if *node == 1 && self.node_2_epoch.is_some_and(|two| *epoch > two) {
                    self.back_on_node_1 = Some((*epoch, written(rows)));
                }
            }
            Event::Stopped { node, .. } => self.stopped.push(*node),
            Event::Unloaded { node, actor } if actor == ACTOR => self.unloaded.push(*node),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if node.id() == 1
            && let Some(rows) = node.rows(ACTOR, b"row/")?
        {
            self.held_at_the_end = ids(&rows);
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(1, ACTOR, &request("add", FENCED), checks)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|n| n.run_open(ACTOR));
    sim.drive(checks, |_| true, open)?;
    let hold = |step: &Step| !matches!(step, Step::Poll(1, _));
    node_2_creeps_past_node_1(&mut sim, hold, checks)?;
    sim.send(2, ACTOR, &request("add", ANSWERED), checks)?;
    sim.drive(checks, hold, |_| false)?;
    sim.apply(Step::ClockAhead(2, 0), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::Crash(2), checks)?;
    sim.apply(Step::Pause(3), checks)?;
    // Node 2 renewed while its clock was ahead, and a renewal keeps the later expiry, so its lease reads as live on
    // node 1's clock for as long as the creep put it ahead: up to three leases, and one more of its own.
    for _ in 0..LEASES_AFTER_THE_CREEP {
        lease_runs_out(&mut sim, &[1], checks)?;
    }
    sim.send(1, ACTOR, &request("read", READ), checks)?;
    sim.drive(checks, not_on(3), |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.committed_on_node_1 || checks.node_2_epoch.is_none() {
        Err("node 1 never committed a write node 2 then replaced it over: nothing tested".to_owned())
    } else if checks.answered.contains(&FENCED) {
        Err("a replaced holder's reply reached its caller".to_owned())
    } else if !checks.in_doubt.contains(&FENCED) {
        Err("the fenced write's caller never heard that it may have run: nothing tested".to_owned())
    } else if !checks.answered.contains(&ANSWERED) {
        Err("node 2 never answered write 2: nothing tested".to_owned())
    } else {
        match &checks.back_on_node_1 {
            None => Err(format!(
                "node 1 never claimed the actor back after node 2: nothing tested (restores {:?}, claims begun on node 1 {:?}, read {READ}: {}, stopped {:?}, idle unloads on {:?})",
                checks.restores,
                checks.claims_on_node_1,
                checks.read_back.as_deref().unwrap_or("never ended"),
                checks.stopped,
                checks.unloaded
            )),
            Some((epoch, rows)) if rows.contains(&FENCED) || !rows.contains(&ANSWERED) => Err(format!(
                "node 1 claimed the actor back at epoch {epoch} and its restore gave it writes {rows:?}: what its replaced activation left, not what the bucket holds"
            )),
            Some(_) if checks.held_at_the_end.contains(&FENCED) => Err(format!(
                "node 1 serves writes {:?}, its replaced activation's write among them",
                checks.held_at_the_end
            )),
            Some(_) => Ok(()),
        }
    };
    ending(&sim, None, last)
}
