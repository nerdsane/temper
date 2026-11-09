//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a point-in-time read of an actor's stored files, with an actor created from a given database image"
//!
//! Writes are answered and stored, time passes, and more writes are answered. The stored files read as of
//! the time between give a database with the first writes and none of the later ones, and an actor
//! created from that image serves exactly those. The actor it came from is untouched, and what the copy
//! writes stays its own.
use super::kit::{Asks, Condition, KitActor, ask_until_answered, is_up, soak, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::request;
use crate::workload::Writes;
use temper_sim::{Failure, FaultKind, Sim};

const ACTOR: &str = "restored-from";
const COPY: &str = "restored-to";
/// Far above any request of the load, which may still be in flight, so that an answer is this scenario's own.
const FIRST_ID: u64 = 1 << 50;
const BEFORE: [u64; 3] = [FIRST_ID + 1, FIRST_ID + 2, FIRST_ID + 3];
const AFTER: [u64; 2] = [FIRST_ID + 4, FIRST_ID + 5];
const COPY_READ: u64 = FIRST_ID + 6;
const COPY_WRITE: u64 = FIRST_ID + 7;
const SOURCE_READ: u64 = FIRST_ID + 8;
const COPY_READ_AGAIN: u64 = FIRST_ID + 9;
/// Long enough on either side of the time asked for that no commit is in doubt.
const MARGIN_MS: u64 = 10_000;

fn shows(reply: Option<&Vec<u8>>, wanted: &[u64]) -> bool {
    let wanted: Vec<String> = wanted.iter().map(u64::to_string).collect();
    reply.is_some_and(|reply| String::from_utf8_lossy(reply) == wanted.join(" "))
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    checks.load = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.load = None;
    for id in BEFORE {
        if ask_until_answered(sim, checks, ACTOR, &request("add", id))?.is_none() {
            return Ok(Err(format!("write {id} was never answered: nothing tested")));
        }
    }
    let up = up_nodes(&sim.world());
    sim.pass(MARGIN_MS, &up, checks)?;
    let at_ms = sim.world().elapsed_ms();
    sim.pass(MARGIN_MS, &up, checks)?;
    for id in AFTER {
        if ask_until_answered(sim, checks, ACTOR, &request("add", id))?.is_none() {
            return Ok(Err(format!("write {id} was never answered: nothing tested")));
        }
    }
    let up = up_nodes(&sim.world());
    sim.pass(MARGIN_MS, &up, checks)?;
    let image = match sim.read_stored_files_at(ACTOR, at_ms) {
        Ok(Some(image)) => image,
        Ok(None) => return Ok(Err(format!("the stored files gave no database as of {at_ms} ms"))),
        Err(why) => return Ok(Err(format!("a point-in-time read failed: {why}"))),
    };
    let Some(node) = up_nodes(&sim.world())
        .into_iter()
        .find(|node| is_up(&sim.world(), *node))
    else {
        return Ok(Err("no node was up: nothing tested".to_owned()));
    };
    sim.create_actor_from_image(node, COPY, &image, checks)?;
    let shown = ask_until_answered(sim, checks, COPY, &request("read", COPY_READ))?;
    if !shows(shown.as_ref(), &BEFORE) {
        return Ok(Err(format!(
            "the actor created from the image shows {:?}, not {BEFORE:?}",
            shown.as_deref().map(String::from_utf8_lossy)
        )));
    }
    if ask_until_answered(sim, checks, COPY, &request("add", COPY_WRITE))?.is_none() {
        return Ok(Err("the actor created from the image took no write".to_owned()));
    }
    let source = ask_until_answered(sim, checks, ACTOR, &request("read", SOURCE_READ))?;
    if !shows(source.as_ref(), &[BEFORE.as_slice(), &AFTER].concat()) {
        return Ok(Err(format!(
            "the actor the image came from now shows {:?}",
            source.as_deref().map(String::from_utf8_lossy)
        )));
    }
    let copy = ask_until_answered(sim, checks, COPY, &request("read", COPY_READ_AGAIN))?;
    if !shows(copy.as_ref(), &[BEFORE.as_slice(), &[COPY_WRITE]].concat()) {
        return Ok(Err(format!(
            "the copy does not keep its own write: {:?}",
            copy.as_deref().map(String::from_utf8_lossy)
        )));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut options = condition.options(6_000);
    // The time asked for is on the run's clock, and a skewed node would store another.
    options.faults.retain(|kind| *kind != FaultKind::ClockSkew);
    let mut checks = Asks::default();
    let mut sim = start::<KitActor>(seed, condition, options);
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
