//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "the start hook"
//!
//! On every transition: no handler starts for a holder until the start hook has run for it, having found
//! that holder still the owner and, for a holder after the first, having stored its first snapshot. A
//! hook that finds its holder replaced serves nothing. For an actor of an app whose control actor has set
//! its pointer, the hook reads that pointer.
use super::kit::{Condition, KitActor, run_through, send_from, settle, start, up_nodes, verdict};
use crate::Ending;
use crate::workload::Writes;
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::conformance::NodeEvent;
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, World};

const CONTROL: &str = "hooked-app/control";
const MEMBER: &str = "hooked-app/x";
const POINTER: &[u8] = b"pointer 7";
const POINTER_VALUE: &[u8] = b"7";

#[derive(Default)]
struct Hooks {
    load: Option<Writes>,
    /// What each holder's hook found: still the owner, or not.
    hooked: BTreeMap<(u64, String, u64), bool>,
    /// Holders that have stored a first snapshot, by actor and epoch.
    snapshots: BTreeSet<(String, u64)>,
    pointer_set: bool,
    /// What a hook read of the pointer for `MEMBER` once it had been set.
    pointer_read: Option<Option<Vec<u8>>>,
    /// Handlers that ran on a holder after the first, the holders the first snapshot's clause is about.
    later_handlers: u64,
    member_answered: bool,
}
impl Scenario for Hooks {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.load.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Node(NodeEvent::StartHook {
                node,
                actor,
                epoch,
                snapshot_stored,
                still_owner,
                pointer,
            }) => {
                self.hooked.insert((*node, actor.clone(), *epoch), *still_owner);
                if *snapshot_stored {
                    self.snapshots.insert((actor.clone(), *epoch));
                }
                if actor == MEMBER && self.pointer_set {
                    self.pointer_read = Some(pointer.clone());
                }
            }
            Event::Started { node, actor, epoch, .. } => {
                match self.hooked.get(&(*node, actor.clone(), *epoch)) {
                    None => {
                        return Err(format!(
                            "a handler started for {actor} on node {node} at epoch {epoch}, and no start hook had run"
                        ));
                    }
                    Some(false) => {
                        return Err(format!(
                            "the start hook found node {node} no longer owns {actor} at epoch {epoch}, and a handler started"
                        ));
                    }
                    Some(true) => {}
                }
                if *epoch > 1 {
                    if !self.snapshots.contains(&(actor.clone(), *epoch)) {
                        return Err(format!(
                            "a handler started for {actor} at epoch {epoch} on node {node} with no first snapshot stored"
                        ));
                    }
                    self.later_handlers += 1;
                }
            }
            Event::Answered { actor, body, .. } => {
                self.pointer_set |= actor == CONTROL && body == POINTER;
                self.member_answered |= actor == MEMBER;
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.later_handlers > 0
    }
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Hooks) -> Result<Result<(), String>, Failure> {
    let up = up_nodes(&sim.world());
    let Some(asker) = up.first().copied() else {
        return Ok(Err("no node was up: nothing tested".to_owned()));
    };
    send_from(sim, asker, CONTROL, POINTER, checks)?;
    settle(sim, &up, checks, |checks| checks.pointer_set)?;
    if !checks.pointer_set {
        return Ok(Err("the app's pointer was never set: nothing tested".to_owned()));
    }
    send_from(sim, asker, MEMBER, b"add 1", checks)?;
    settle(sim, &up, checks, |checks| checks.member_answered)?;
    if checks
        .pointer_read
        .as_ref()
        .is_none_or(|read| read.as_deref() != Some(POINTER_VALUE))
    {
        return Ok(Err(format!(
            "the hook for an actor of the app read {:?} of the pointer its control actor holds",
            checks.pointer_read
        )));
    }
    checks.load = Some(Writes::new());
    run_through(sim, condition, checks)?;
    if checks.later_handlers == 0 {
        return Ok(Err("no holder after the first served: nothing tested".to_owned()));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Hooks::default();
    let mut sim = start::<KitActor>(seed, condition, condition.options(40_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
