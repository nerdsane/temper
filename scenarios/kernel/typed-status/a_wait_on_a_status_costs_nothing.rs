//! covers = ["S-CLUSTER-07"]
//! route = "dst"
//!
//! v1's platform and agents polled: 68,000 of the Factory's 93,679 events were polling. Here the platform asks for a
//! status other than the version it has seen. While nothing moves, two simulated hours cost no handler, no commit and no
//! restore, on any actor, and a shell hears nothing that would wake it. When something does move it, it is answered
//! with what it moved to. A wait goes on under no decision made before it began: who asks is verified again each time
//! it reads.
use super::world::{App, Cost, Ended, NODES, Status, Stop, World, get, ran, refused_as};
use crate::Ending;

/// Longer than anything here that comes round: a lease's renewal, the scan of what is due, a read's idle time.
const A_LONG_WAIT_MS: u64 = 2 * 60 * 60 * 1_000;
/// How long the credential of a wait that outlives it stays good, in seconds.
const SHORT_LIVED_S: u64 = 60;

/// Asks for what this path says other than this version: it waits, since nothing has moved it.
fn waits(world: &mut World, path: &str, version: &str) -> Result<u64, Stop> {
    let credential = world.platform_credential();
    match world.request(&get(&format!("{path}?after={version}"), Some(&credential)))? {
        Ended::Waiting(wait) => Ok(wait),
        Ended::Answered(answer) => Err(format!(
            "nothing has moved {path} from {version}, and a wait was answered {} {}",
            answer.status,
            String::from_utf8_lossy(&answer.body),
        )
        .into()),
    }
}

/// A shell's hearing that something moved, and what the wait makes of it.
fn woken(world: &mut World, wait: u64, path: &str) -> Result<Status, Stop> {
    if !world.hearing.woken(wait) {
        return Err(format!("{path} moved, and a shell heard nothing that could have").into());
    }
    match world.wake(wait)? {
        Ended::Answered(answer) => Status::of(&answer, path),
        Ended::Waiting(_) => Err(format!("{path} moved, and its wait read it as it was").into()),
    }
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let (tenant, ann) = world.tenant_with_person(seed, "ann")?;
    let app: App = world.app_by(&tenant, &ann, "notes")?;
    let beside: App = world.app_by(&tenant, &ann, "beside")?;
    world.deploy(&app, &ann)?;
    world.write(&app, &ann, "n1")?;
    world.goes_idle()?;
    let path = format!("/status/{}", app.id);

    // A version no answer holds any more is answered at once, as is one no answer ever wrote.
    let now = world.app_status(&app)?;
    now.is_in_state("asleep", "an app past its idle time")?;
    let version = now.version()?;
    let credential = world.platform_credential();
    let at_once = get(&format!("{path}?after=0123456789abcdef"), Some(&credential));
    Status::of(&world.http(&at_once)?, "a wait on a version no answer wrote")?;

    // Only the platform waits.
    let bad = get(&format!("{path}?after={version}"), Some(&ann));
    refused_as(&world.http(&bad)?, 403, "not_allowed", "a wait a person asks for")?;

    // A wait on what nothing moves. What is loaded from reading it goes idle first, since that is a read's own cost,
    // and a platform log's unloading wakes no wait.
    let wait = waits(world, &path, &version)?;
    world.goes_idle()?;
    world.hearing.cost = Cost::default();
    world.time_passes(A_LONG_WAIT_MS)?;
    if world.hearing.cost != Cost::default() {
        return Err(format!("a long wait on what nothing moved cost {:?}", world.hearing.cost).into());
    }
    if world.hearing.woken(wait) {
        return Err("nothing moved in a long wait, and a shell heard it may have".into());
    }

    // Another app's work moves nothing of this one, and reading the list wakes it no more than a read of it would.
    world.deploy(&beside, &ann)?;
    world.status()?;
    if world.hearing.woken(wait) {
        return Err("another app's deploy woke a wait on this one".into());
    }

    // A record's actor loads, with nobody asking: a shell hears it, and the wait is answered with what it moved to.
    world.loads(NODES[0], &app.note_actor("n1"))?;
    let moved = woken(world, wait, &path)?;
    moved.is_in_state("serving", "a wait answered by a record's actor loading")?;
    let serving = moved.version()?;
    if serving == version {
        return Err("what it moved to has the version it moved from".into());
    }

    // Waiting for ready, with no polling: it asks, is told when the state moves, and asks again.
    let wait = waits(world, &path, &serving)?;
    world.loads(NODES[1], &app.control())?;
    let ready = woken(world, wait, &path)?;
    ready.is_in_state("ready", "a wait answered by its control actor loading")?;

    // The whole list waits the same way. Making an app is a move of its control actor, which takes its maker as its
    // first owner (S-POLICY-09), so the new app is ready in the list the wait is answered with.
    let list = world.status()?;
    let wait = waits(world, "/status", &list.version()?)?;
    let fresh: App = world.app_by(&tenant, &ann, "fresh")?;
    let moved = woken(world, wait, "/status")?;
    moved.app(&fresh)?.is_in_state(
        "ready",
        "a new app, whose control actor took its first owner, in the list a wait was answered with",
    )?;

    // A credential that runs out while it waits is refused when the wait next reads, as it would be anywhere else.
    let list = world.status()?;
    let short = world.platform_credential_for(SHORT_LIVED_S);
    let wait = get(&format!("/status?after={}", list.version()?), Some(&short));
    let Ended::Waiting(wait) = world.request(&wait)? else {
        return Err("nothing had moved, and a wait under a short credential was answered".into());
    };
    world.time_passes((SHORT_LIVED_S + 1) * 1_000)?;
    world.loads(NODES[0], &fresh.note_actor("n2"))?;
    match world.wake(wait)? {
        Ended::Answered(answer) => refused_as(&answer, 401, "expired", "a wait that outlived its credential"),
        Ended::Waiting(_) => Err("a wait read on under a credential that had run out".into()),
    }
}

pub fn run(seed: u64) -> Ending {
    ran(seed, script)
}
