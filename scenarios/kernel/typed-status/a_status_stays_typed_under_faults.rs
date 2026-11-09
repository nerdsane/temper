//! covers = ["S-CLUSTER-07"]
//! route = "dst"
//!
//! On every transition under the seed's faults each app's state is what its nodes say: asleep with no current holder
//! serving any of its actors, ready only with a node serving its control actor, failed only with a node saying why, and
//! each holder under its own commit. When the faults end the platform reads a typed status, a wait begun before them is
//! answered, and a second read with nothing between says the same.
use super::world::{App, Ended, LEASE_PASSED_MS, STATE_WORDS, Stop, World, get, ran};
use crate::Ending;
use temper_ir::values::Value;

/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 40;

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let (tenant, ann) = world.tenant_with_person(seed, "ann")?;
    let app: App = world.app_by(&tenant, &ann, "notes")?;
    let beside: App = world.app_by(&tenant, &ann, "beside")?;
    world.deploy(&app, &ann)?;
    world.deploy(&beside, &ann)?;
    for note in ["n1", "n2", "n3"] {
        world.write(&app, &ann, note)?;
    }
    world.write(&beside, &ann, "n4")?;
    let before = world.status()?;
    let credential = world.platform_credential();
    let wait = get(&format!("/status?after={}", before.version()?), Some(&credential));
    let Ended::Waiting(wait) = world.request(&wait)? else {
        return Err("nothing had moved, and a wait was answered".into());
    };

    let says = || vec![("says".to_owned(), Value::Text("under faults".to_owned()))];
    for at in 0..WORKLOAD {
        let (on, note) = if at % 3 == 0 {
            (&beside, "n4")
        } else {
            (&app, ["n1", "n2", "n3"][at % 3])
        };
        let request = world.move_of(on, note, "amend", says())?;
        world.hearing.work.push(request);
    }
    world.sim.run(&mut world.hearing)?;
    world.sim.quiet(&mut world.hearing)?;
    world.time_passes(LEASE_PASSED_MS)?;

    let moved = match world.wake(wait)? {
        Ended::Answered(answer) => super::world::Status::of(&answer, "a wait across the faults")?,
        Ended::Waiting(_) => return Err("every actor has moved since this wait began, and it reads as it did".into()),
    };
    for one in [&app, &beside] {
        let state = moved.app(one)?.state()?;
        if !STATE_WORDS.contains(&state.as_str()) {
            return Err(format!("a state no type says: {state}").into());
        }
    }
    world.goes_idle()?;
    let first = world.status()?;
    let again = world.status()?;
    if first.version()? != again.version()? {
        return Err(format!("two reads at rest differ: {} and {}", first.body, again.body).into());
    }
    if first.body.contains("unknown") {
        return Err(format!("a status says something is unknown: {}", first.body).into());
    }
    if world.hearing.seen.is_empty() {
        return Err("no state was ever held on a transition, so nothing is tested".into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, script)
}
