//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a restore being a whole prefix of the actor's history, in order, with no hole"
//!
//! The next holder claims and its listing begins. The replaced holder wakes and stores three more writes,
//! each in a file of its own and each changing a page of its own. A listing is not a point-in-time view,
//! so it shows the later two and has passed the place of the first. A restore must stop at the hole: it
//! must not hold a later commit without an earlier one, and neither must a restore after it.
use super::kit::{
    Held, KitActor, RoundResult, SPOTS_PREFIX, Stale, a_held_actor, check_from, claim_short_of_the_listing, in_rounds,
    list_leaving_out, marks, only, restore_again, settle, stall, up_nodes,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Sim, Step, node_of};

const SPOTS: u64 = 3_000;
/// The spots the three writes fill, in order, far enough apart to be on different pages.
const IN_ORDER: [u64; 3] = [10, 1_500, 2_990];

/// The spot of a later write this node's database holds with the spot of an earlier one still empty.
fn hole(sim: &Sim<KitActor>, node: u64, actor: &str) -> Result<Option<(u64, u64)>, String> {
    let world = sim.world();
    let view = world.nodes().into_iter().find(|n| n.id() == node);
    let rows = view.map(|view| view.rows(actor, SPOTS_PREFIX)).transpose()?.flatten();
    let marked = marks(&rows.unwrap_or_default());
    let missing = IN_ORDER.into_iter().find(|spot| !marked.contains_key(spot));
    let later = missing.and_then(|missing| {
        IN_ORDER
            .into_iter()
            .find(|spot| *spot > missing && marked.contains_key(spot))
    });
    Ok(later.zip(missing))
}

/// The earliest of what landed since the listing began, by its place in the actor's history.
fn earliest(landed: &[String]) -> Vec<String> {
    let number = |key: &String| {
        key.rsplit('/')
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(u64::MAX)
    };
    landed
        .iter()
        .min_by_key(|key| number(key))
        .cloned()
        .into_iter()
        .collect()
}

/// This node's writes run and their files land, with no ownership check to fence it on the way.
fn store_writes(sim: &mut Sim<KitActor>, checks: &mut Stale, held: &Held) -> Result<(), Failure> {
    let node = held.node;
    sim.apply(Step::Resume(node), checks)?;
    for spot in IN_ORDER {
        let body = format!("mark {} {spot}", checks.id()).into_bytes();
        sim.send(node, &held.actor, &body, checks)?;
        sim.drive(
            checks,
            |step| node_of(step) == Some(node) && !check_from(node, step),
            |_| false,
        )?;
    }
    Ok(())
}

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor, node, others, ..
    } = held.clone();
    let up = up_nodes(&sim.world());
    let spread = checks.id();
    sim.send(node, &actor, format!("spread {spread} {SPOTS}").as_bytes(), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&spread))?;
    if !checks.answered.contains(&spread) {
        return Ok(Ok(false));
    }
    stall(sim, checks, &held)?;
    let (next, claiming) = (others[0], checks.id());
    if !claim_short_of_the_listing(sim, checks, next, &held, &request("add", claiming))? {
        return Ok(Ok(false));
    }
    store_writes(sim, checks, &held)?;
    if !list_leaving_out(sim, checks, next, earliest)? {
        return Ok(Ok(false));
    }
    sim.drive_holding(checks, only(next))?;
    if checks.holder(&actor) != Some(next) {
        return Ok(Ok(false));
    }
    match hole(sim, next, &actor) {
        Err(why) => return Ok(Err(why)),
        Ok(Some((later, missing))) => {
            return Ok(Err(format!(
                "a restore of {actor} on node {next} holds what filled spot {later} without what filled spot {missing}, which came before it"
            )));
        }
        Ok(None) => {}
    }
    settle(sim, &[next], checks, |checks| checks.answered.contains(&claiming))?;
    if !checks.answered.contains(&claiming) {
        return Ok(Ok(false));
    }
    sim.apply(Step::Crash(node), checks)?;
    if restore_again(sim, checks, &actor, next)?.is_none() {
        return Ok(Ok(false));
    }
    let Some(holder) = checks.holder(&actor) else {
        return Ok(Ok(false));
    };
    match hole(sim, holder, &actor) {
        Err(why) => Ok(Err(why)),
        Ok(Some((later, missing))) => Ok(Err(format!(
            "a later restore of {actor} on node {holder} holds what filled spot {later} without what filled spot {missing}"
        ))),
        Ok(None) => Ok(Ok(true)),
    }
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no listing showed a hole in an actor's files", round)
}
