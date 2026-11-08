//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "the start hook rechecking ownership before an actor serves"
//!
//! A node claims an actor and stalls before it has read anything. Another node takes the actor and answers.
//! The first wakes, and goes on with its restore. Its start hook must find the owner record has moved on, as
//! the bucket says it has, and no handler may start for that holder.
use super::kit::{
    Held, KitActor, LEASE_PASSED_MS, RoundResult, Stale, a_held_actor, claim_short_of_the_listing, in_rounds, only,
    settle, stall,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::conformance::NodeEvent;
use temper_sim::{Event, Scenario, Sim, Step, World};

/// A node waking from its stall, watched for what its hook says and whether a handler starts.
struct Waking<'a> {
    stale: &'a mut Stale,
    actor: String,
    node: u64,
    /// What its hook said against what the bucket's owner record said then.
    hook_said: Option<(bool, bool)>,
    started: bool,
}
impl Scenario for Waking<'_> {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Node(NodeEvent::StartHook {
                node,
                actor,
                epoch,
                still_owner,
                ..
            }) if *node == self.node && *actor == self.actor => {
                let replaced = world.owner_epoch(actor).is_some_and(|owner| owner > *epoch);
                self.hook_said = Some((*still_owner, replaced));
            }
            Event::Started { node, actor, .. } if *node == self.node && *actor == self.actor => self.started = true,
            _ => {}
        }
        self.stale.heard(event, world)
    }
}

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 2)? else {
        return Ok(Ok(false));
    };
    let Held { actor, others, .. } = held.clone();
    let (claimant, later) = (others[0], others[1]);
    stall(sim, checks, &held)?;
    let asked = checks.id();
    if !claim_short_of_the_listing(sim, checks, claimant, &held, &request("read", asked))? {
        return Ok(Ok(false));
    }
    sim.apply(Step::Pause(claimant), checks)?;
    sim.pass(LEASE_PASSED_MS, &[later], checks)?;
    let answered = checks.id();
    sim.send(later, &actor, &request("add", answered), checks)?;
    settle(sim, &[later], checks, |checks| checks.answered.contains(&answered))?;
    if !checks.answered.contains(&answered) {
        return Ok(Ok(false));
    }
    let mut waking = Waking {
        stale: checks,
        actor: actor.clone(),
        node: claimant,
        hook_said: None,
        started: false,
    };
    sim.apply(Step::Resume(claimant), &mut waking)?;
    sim.drive_holding(&mut waking, only(claimant))?;
    match (waking.hook_said, waking.started) {
        (Some((true, true)), _) => Ok(Err(format!(
            "node {claimant}'s start hook found it still owns {actor}, with the owner record moved on"
        ))),
        (Some((false, _)) | None, true) => Ok(Err(format!(
            "a handler started for {actor} on node {claimant}, whose start hook did not find it the owner"
        ))),
        (Some((false, true)), false) => Ok(Ok(true)),
        _ => Ok(Ok(false)),
    }
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no start hook ran for a holder already replaced", round)
}
