//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "the start hook reading the app's pointer from the control actor's holder"
//!
//! An app's control actor is held on one node, and an actor of the app starts on another: its hook must read
//! the pointer from that holder, as it stands now. The pointer changes, and the next actor's hook reads the
//! new one. The control actor's holder dies, and the hook of the actor after that reads the pointer from
//! whichever node holds it by then.
use super::kit::{Condition, KitActor, is_up, run_a_while, send_from, settle, soak, start, up_nodes, verdict};
use crate::Ending;
use crate::workload::Writes;
use std::collections::BTreeMap;
use temper_sim::conformance::NodeEvent;
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, Step, World};

const CONTROL: &str = "pointed-app/control";
const BEFORE: &str = "7";
const CHANGED: &str = "8";
/// The most a seed's faults get in the way of one member.
const TRIES: usize = 8;

fn pointer(value: &str) -> Vec<u8> {
    format!("pointer {value}").into_bytes()
}

#[derive(Default)]
struct Watch {
    load: Option<Writes>,
    /// The node that restored each actor last.
    holders: BTreeMap<String, u64>,
    /// What each actor's last hook read, and the node it ran on.
    read: BTreeMap<String, (u64, Option<Vec<u8>>)>,
    answered: Vec<Vec<u8>>,
    /// Actors of the app that have answered something.
    served: Vec<String>,
}
impl Scenario for Watch {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.load.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Restored { node, actor, .. } => {
                self.holders.insert(actor.clone(), *node);
            }
            Event::Node(NodeEvent::StartHook {
                node, actor, pointer, ..
            }) => {
                self.read.insert(actor.clone(), (*node, pointer.clone()));
            }
            Event::Answered { actor, body, .. } => {
                self.answered.push(body.clone());
                self.served.push(actor.clone());
            }
            _ => {}
        }
        Ok(())
    }
}

/// Set the pointer, trying until a caller has heard it is set.
fn set_pointer(sim: &mut Sim<KitActor>, checks: &mut Watch, value: &str) -> Result<bool, Failure> {
    let body = pointer(value);
    for _ in 0..TRIES {
        let Some(asker) = up_nodes(&sim.world()).first().copied() else {
            run_a_while(sim, checks)?;
            continue;
        };
        checks.answered.retain(|answered| *answered != body);
        send_from(sim, asker, CONTROL, &body, checks)?;
        let up = up_nodes(&sim.world());
        settle(sim, &up, checks, |checks| checks.answered.contains(&body))?;
        if checks.answered.contains(&body) {
            return Ok(true);
        }
        run_a_while(sim, checks)?;
    }
    Ok(false)
}

/// A new actor of the app starts on a node that does not hold the control actor. What its hook read, if
/// it came to that.
fn member_reads(sim: &mut Sim<KitActor>, checks: &mut Watch, name: &str) -> Result<Option<Option<Vec<u8>>>, Failure> {
    let actor = format!("pointed-app/{name}");
    for attempt in 0..TRIES {
        let control = checks.holders.get(CONTROL).copied();
        let asker = up_nodes(&sim.world()).into_iter().find(|node| Some(*node) != control);
        if let Some(asker) = asker {
            let member = format!("{actor}-{attempt}");
            let body = b"add 1".to_vec();
            send_from(sim, asker, &member, &body, checks)?;
            let up = up_nodes(&sim.world());
            settle(sim, &up, checks, |checks| checks.served.contains(&member))?;
            let elsewhere = checks
                .holders
                .get(&member)
                .copied()
                .filter(|node| Some(*node) != control);
            if let (Some(node), Some((on, read))) = (elsewhere, checks.read.get(&member))
                && *on == node
            {
                return Ok(Some(read.clone()));
            }
        }
        run_a_while(sim, checks)?;
    }
    Ok(None)
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Watch) -> Result<Result<(), String>, Failure> {
    checks.load = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.load = None;
    if !set_pointer(sim, checks, BEFORE)? {
        return Ok(Err("the app's pointer was never set: nothing tested".to_owned()));
    }
    let check = |read: Option<Option<Vec<u8>>>, wanted: &str, when: &str| match read {
        None => Err(format!(
            "no actor of the app started away from its control actor {when}: nothing tested"
        )),
        Some(read) if read.as_deref() == Some(wanted.as_bytes()) => Ok(()),
        Some(read) => Err(format!(
            "{when}, the hook of an actor away from the control actor's holder read {:?} of the pointer, not {wanted}",
            read.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        )),
    };
    let read = member_reads(sim, checks, "first")?;
    if let Err(why) = check(read, BEFORE, "once it was set") {
        return Ok(Err(why));
    }
    if !set_pointer(sim, checks, CHANGED)? {
        return Ok(Err("the app's pointer never changed: nothing tested".to_owned()));
    }
    let read = member_reads(sim, checks, "second")?;
    if let Err(why) = check(read, CHANGED, "once it changed") {
        return Ok(Err(why));
    }
    let Some(control) = checks.holders.get(CONTROL).copied() else {
        return Ok(Err("no node held the control actor: nothing tested".to_owned()));
    };
    if is_up(&sim.world(), control) {
        sim.apply(Step::Crash(control), checks)?;
    }
    if !set_pointer(sim, checks, CHANGED)? {
        return Ok(Err("the control actor never came back: nothing tested".to_owned()));
    }
    let read = member_reads(sim, checks, "third")?;
    if let Err(why) = check(read, CHANGED, "once its holder had died") {
        return Ok(Err(why));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Watch::default();
    let mut sim = start::<KitActor>(seed, condition, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
