//! covers = ["S-CLUSTER-07"]
//! route = "dst"
//!
//! v1's `/healthz` said 200 while every call got 401, and one bad row stopped serve for all (L2-182, L2-188). Here an app
//! whose control actor has failed reads failed, with a typed reason, and an app with one bad record reads as what the
//! rest of it is, with that actor's typed status beside. The bad record's files rot in the bucket with every node down,
//! as in the start path's own scenario. Neither moves what the platform reads of the apps beside them, and no answer
//! holds anything but a word a type says. A tenant whose log can't say what apps it has is named as that, and costs the
//! other tenants nothing.
use super::world::{App, LEASE_PASSED_MS, NODES, Status, Stop, World, get, ran, refused_as};
use crate::Ending;
use temper_sim::Step;

/// Every word a start's failure may be said in.
const REASONS: [&str; 5] = [
    "corrupt-record",
    "malformed-bundle",
    "store-cannot-write",
    "panicked",
    "recovery-failed",
];

fn rot(world: &mut World, actor: &str) -> Result<(), Stop> {
    if world.sim.rot_stored_files(actor) == 0 {
        return Err(format!("{actor} had no files in the bucket to rot, so nothing is tested").into());
    }
    Ok(())
}

/// Every node goes down and comes back, with this done while they are and past any lease they held.
fn every_node_down_while(world: &mut World, done: impl FnOnce(&mut World) -> Result<(), Stop>) -> Result<(), Stop> {
    for node in NODES {
        world.sim.apply(Step::Crash(node), &mut world.hearing)?;
    }
    done(world)?;
    world.sim.pass(LEASE_PASSED_MS, &[], &mut world.hearing)?;
    for node in NODES {
        world.sim.apply(Step::Boot(node), &mut world.hearing)?;
    }
    world.sim.drive(&mut world.hearing, |_| true, |_| false)?;
    Ok(())
}

fn reads_failed_actor(status: &Status, actor: &str, reason: &str, what: &str) -> Result<(), Stop> {
    let named = format!(r#"{{"actor":"{actor}","reason":"{reason}"}}"#);
    if status.body.contains(&named) {
        Ok(())
    } else {
        Err(format!("{what} should list {named}, and reads {}", status.body).into())
    }
}

fn fine(status: &Status, what: &str) -> Result<(), Stop> {
    if status.holds("failed_actors", "[]") {
        Ok(())
    } else {
        Err(format!("{what} has failed nothing, and reads {}", status.body).into())
    }
}

/// That every word of what this says of failure is one a type says.
fn typed(status: &Status) -> Result<(), Stop> {
    let mut rest = status.body.as_str();
    while let Some(at) = rest.find(r#""reason":""#) {
        rest = &rest[at + r#""reason":""#.len()..];
        let said = &rest[..rest.find('"').ok_or("a reason with no end")?];
        if !REASONS.contains(&said) {
            return Err(format!("a reason no type says: {said}").into());
        }
    }
    Ok(())
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    let (tenant, ann) = world.tenant_with_person(seed, "ann")?;
    let broken: App = world.app_by(&tenant, &ann, "broken-control")?;
    let bad_note: App = world.app_by(&tenant, &ann, "bad-note")?;
    let beside: App = world.app_by(&tenant, &ann, "beside")?;
    for app in [&broken, &bad_note, &beside] {
        world.deploy(app, &ann)?;
        world.write(app, &ann, "n1")?;
    }
    world.write(&bad_note, &ann, "n2")?;
    let (lost, cara) = world.tenant_with_person(seed, "cara")?;
    let unsaid: App = world.app_by(&lost, &cara, "in-a-lost-tenant")?;
    let lost_log = format!("t{lost:0>32}-platform");

    every_node_down_while(world, |world| {
        rot(world, &broken.control())?;
        rot(world, &bad_note.note_actor("n1"))
    })?;

    // Nothing has tried to start, so nothing says it has failed.
    let all = world.status()?;
    for (app, what) in [(&broken, "broken"), (&bad_note, "bad note"), (&beside, "beside")] {
        all.app(app)?.is_in_state("asleep", what)?;
    }

    // Its control actor can't start, so the app has failed, for that reason.
    world.loads(NODES[0], &broken.control())?;
    let status = world.app_status(&broken)?;
    status.is_in_state("failed", "an app whose control actor can't start")?;
    if status.says("reason").as_deref() != Some("corrupt-record") {
        return Err(format!("a control actor's rotted files read {}", status.body).into());
    }
    reads_failed_actor(&status, "control", "corrupt-record", "that app")?;

    // A record that can't start fails only itself: the rest of its app stands as it would.
    world.loads(NODES[1], &bad_note.note_actor("n1"))?;
    let status = world.app_status(&bad_note)?;
    reads_failed_actor(&status, "Note-n1", "corrupt-record", "an app with one rotted record")?;
    if status.state()? == "failed" {
        return Err(format!("one record's failure failed its app: {}", status.body).into());
    }
    world.loads(NODES[1], &bad_note.note_actor("n2"))?;
    world
        .app_status(&bad_note)?
        .is_in_state("serving", "an app beside its bad record")?;
    world.loads(NODES[2], &bad_note.control())?;
    let status = world.app_status(&bad_note)?;
    status.is_in_state("ready", "an app whose control actor is well")?;
    reads_failed_actor(&status, "Note-n1", "corrupt-record", "that app, still")?;
    typed(&status)?;

    // The app beside them serves, untouched.
    world.write(&beside, &ann, "n3")?;
    let status = world.app_status(&beside)?;
    status.is_in_state("ready", "an app beside two failures")?;
    fine(&status, "an app beside two failures")?;

    // All of that in the one list, which they do not spoil.
    let all = world.status()?;
    typed(&all)?;
    all.app(&broken)?.is_in_state("failed", "the failed app in the list")?;
    all.app(&beside)?
        .is_in_state("ready", "the app beside it in the list")?;
    if !world.hearing.seen.contains("failed") {
        return Err("nothing was ever failed here, so nothing is tested".into());
    }

    // A tenant whose log can't say what it holds is named as that. What it holds is no answer of no such app, and the
    // tenants beside it read as they did.
    every_node_down_while(world, |world| rot(world, &lost_log))?;
    let all = world.status()?;
    if !all.holds("unread_tenants", &format!(r#"["{lost}"]"#)) || all.body.contains(&unsaid.id) {
        return Err(format!("{lost}'s log can't be read, and the status reads {}", all.body).into());
    }
    all.app(&beside)?
        .is_in_state("asleep", "an app beside a tenant whose log can't say")?;
    let credential = world.platform_credential();
    let one = get(&format!("/status/{}", unsaid.id), Some(&credential));
    refused_as(
        &world.http(&one)?,
        503,
        "unavailable",
        "an app of a tenant whose log can't say",
    )?;
    world.write(&beside, &ann, "n4")?;
    fine(
        &world.app_status(&beside)?,
        "an app beside a tenant whose log can't say",
    )?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, script)
}
