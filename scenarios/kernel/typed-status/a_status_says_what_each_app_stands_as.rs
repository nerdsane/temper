//! covers = ["S-CLUSTER-07"]
//! route = "dst"
//!
//! v1's platform tailed an install's log line to learn an app was served, matched a restore's status by string, and
//! reported its commit as unknown (L2-197). Here the platform, and no one else, reads through the kernel's API the list
//! of apps and one typed status for each: its id and readable name, whether it is asleep, starting, serving or ready,
//! the bundle it serves, its next due time and the commit of each node holding its actors, with the nodes and whether
//! the cluster is durable. Reading it wakes no app, and nothing else answers for an app's health. Making an app is a
//! move of its control actor, which takes its maker as its first owner (S-POLICY-09), so a new app reads ready until
//! its idle time has passed, and asleep from then on.
use super::world::{App, IDLE_MS, NODES, REMINDER_MS, ROLLED, Stop, World, commit_of, get, ran, refused_as};
use crate::Ending;
use temper_kernel::start::StartStatus;

/// That this app's status names exactly these nodes, each under its own commit.
fn held_by(status: &super::world::Status, nodes: &[u64], what: &str) -> Result<(), Stop> {
    let named: Vec<String> = nodes
        .iter()
        .map(|node| format!(r#"{{"node":{node},"kernel_commit":"{}"}}"#, commit_of(*node).as_str()))
        .collect();
    let wanted = format!("[{}]", named.join(","));
    if status.holds("nodes", &wanted) {
        Ok(())
    } else {
        Err(format!("{what} should be held by {wanted}, and reads {}", status.body).into())
    }
}

/// The nodes that hold any actor of this app, as each says itself.
fn holders(world: &World, app: &App) -> Vec<u64> {
    let view = world.sim.world();
    let nodes = view.nodes();
    let holds = |node: &&temper_sim::NodeView<'_>| {
        node.actors()
            .iter()
            .any(|actor| actor.starts_with(&app.prefix) && !matches!(node.start_status(actor), StartStatus::Starting))
    };
    nodes.iter().filter(holds).map(temper_sim::NodeView::id).collect()
}

/// Just made: its control actor has taken its maker as its first owner (S-POLICY-09), so it is ready, under no bundle
/// and no timer, held where its control actor is, and its maker is its one owner, so her taking her own ownership is
/// refused as the last owner's.
fn just_made(world: &mut World, app: &App, readable: &str, maker: &str, credential: &str) -> Result<(), Stop> {
    let status = world.app_status(app)?;
    status.is_in_state(
        "ready",
        &format!("{readable}, just made, whose control actor took its first owner"),
    )?;
    if status.says("readable_name").as_deref() != Some(readable)
        || !status.holds("bundle", "null")
        || !status.holds("next_due_ms", "null")
        || !status.holds("failed_actors", "[]")
    {
        return Err(format!("{readable} is new, and reads {}", status.body).into());
    }
    held_by(&status, &holders(world, app), readable)?;
    let body = format!(r#"{{"subject":"subject-{maker}","ownership":true}}"#);
    let take = world.post(&format!("/apps/{}/grants/take", app.id), Some(credential), &body);
    refused_as(
        &world.http(&take)?,
        422,
        "last_owner",
        &format!("{maker} taking her own ownership of {readable}, which she made"),
    )
}

fn script(world: &mut World, seed: u64) -> Result<(), Stop> {
    // Before anything exists the platform reads an empty list, with every node and the cluster's label.
    let empty = world.status()?;
    if !empty.holds("apps", "[]") {
        return Err(format!("no app has been made, and the status reads {}", empty.body).into());
    }

    let (ann_tenant, ann) = world.tenant_with_person(seed, "ann")?;
    let (bea_tenant, bea) = world.tenant_with_person(seed, "bea")?;

    // Only the platform reads it, and nothing else answers for an app's health.
    let path = "/status";
    refused_as(
        &world.http(&get(path, None))?,
        401,
        "no_credential",
        "a status with no credential",
    )?;
    refused_as(
        &world.http(&get(path, Some(&ann)))?,
        403,
        "not_allowed",
        "a status a person asks for",
    )?;
    let platform = world.platform_credential();
    for path in [
        "/healthz",
        "/health",
        "/status/nothing-of-the-kind",
        "/status/apps/list",
    ] {
        refused_as(
            &world.http(&get(path, Some(&platform)))?,
            404,
            "undeclared_route",
            &format!("{path}, which is no health answer"),
        )?;
    }
    let no_app = get("/status/0123456789abcdef", Some(&platform));
    refused_as(
        &world.http(&no_app)?,
        404,
        "no_such",
        "the status of an app that is not there",
    )?;

    let notes = world.app_by(&ann_tenant, &ann, "notes")?;
    just_made(world, &notes, "notes", "ann", &ann)?;
    let quiet = world.app_by(&ann_tenant, &ann, "quiet")?;
    just_made(world, &quiet, "quiet", "ann", &ann)?;
    let other = world.app_by(&bea_tenant, &bea, "elsewhere")?;
    just_made(world, &other, "elsewhere", "bea", &bea)?;

    // Made and nothing else, past its idle time: each listed, asleep, serving nothing.
    world.goes_idle()?;
    let all = world.status()?;
    for (app, readable) in [(&notes, "notes"), (&quiet, "quiet"), (&other, "elsewhere")] {
        let status = all.app(app)?;
        status.is_in_state("asleep", readable)?;
        if status.says("readable_name").as_deref() != Some(readable)
            || !status.holds("bundle", "null")
            || !status.holds("next_due_ms", "null")
            || !status.holds("failed_actors", "[]")
        {
            return Err(format!("{readable} is new, and reads {}", status.body).into());
        }
        held_by(&status, &[], readable)?;
    }
    if all.says("tenant").is_none() || !all.holds("durable", "false") || !all.holds("unread_tenants", "[]") {
        return Err(format!(
            "a bucket on one machine is not durable, and the status reads {}",
            all.body
        )
        .into());
    }
    for node in NODES {
        let named = format!(r#"{{"node":{node},"kernel_commit":"{}"}}"#, commit_of(node).as_str());
        if !all.body.contains(&named) {
            return Err(format!("node {node} should read {named}, and the status reads {}", all.body).into());
        }
    }
    if all.body.contains("unknown") {
        return Err(format!("a status says something is unknown: {}", all.body).into());
    }

    // Deployed, it reads ready, under the hash its deploy answered, and the apps beside it have not stirred.
    let hash = world.deploy(&notes, &ann)?;
    let status = world.app_status(&notes)?;
    status.is_in_state("ready", "an app whose control actor just served a deploy")?;
    if status.says("bundle").as_deref() != Some(hash.as_str()) {
        return Err(format!("the deploy answered {hash}, and the status reads {}", status.body).into());
    }
    let holding = holders(world, &notes);
    held_by(&status, &holding, "an app its deploy just woke")?;
    world
        .app_status(&quiet)?
        .is_in_state("asleep", "an app beside a deploy")?;
    world
        .app_status(&other)?
        .is_in_state("asleep", "another tenant's app beside a deploy")?;

    // A move wakes what it runs on, and a timer it arms comes due.
    let moved_at = world.now_ms();
    world.write(&notes, &ann, "n1")?;
    world.remind(&notes, &ann, "n1")?;
    let status = world.app_status(&notes)?;
    status.is_in_state("ready", "an app taking moves")?;
    let due = status
        .says_number("next_due_ms")
        .ok_or_else(|| format!("a note's reminder is armed, and the status reads {}", status.body))?;
    let wall = world.sim.world().wall_ms();
    let since = world.now_ms() - moved_at;
    if due < wall - since || due > wall + REMINDER_MS + since {
        return Err(format!("a reminder an hour off reads due at {due}, on a clock at {wall}").into());
    }

    // Reading it again changes nothing it says.
    let first = world.app_status(&notes)?.version()?;
    if world.app_status(&notes)?.version()? != first {
        return Err("two reads with nothing between them read two versions".into());
    }

    // Idle, it unloads, and reading what it says does not wake it.
    world.goes_idle()?;
    world
        .app_status(&notes)?
        .is_in_state("asleep", "an app past its idle time")?;
    world.time_passes(IDLE_MS)?;
    world
        .app_status(&notes)?
        .is_in_state("asleep", "an app read while asleep")?;

    // A record's actor loads with no caller, as a timer's wake does: it is serving, and its control actor is not.
    let on = world.loads(NODES[0], &notes.note_actor("n1"))?;
    let status = world.app_status(&notes)?;
    status.is_in_state("serving", "an app with a record loaded and its control actor not")?;
    held_by(&status, &[on], "an app with one record's actor loaded")?;
    if status.says_number("next_due_ms").is_none() {
        return Err(format!("a loaded note with a reminder reads {}", status.body).into());
    }

    // Its control actor loads, and an actor nothing has ever held loads on the node that runs the other release, so
    // each of the commits under it reads.
    let control_on = world.loads(NODES[0], &notes.control())?;
    let rolled_on = world.loads(ROLLED, &notes.note_actor("on-the-rolled-node"))?;
    let status = world.app_status(&notes)?;
    status.is_in_state("ready", "an app whose control actor has loaded")?;
    let mut holding = vec![on, control_on, rolled_on];
    holding.sort_unstable();
    holding.dedup();
    held_by(&status, &holding, "an app on several nodes")?;
    if rolled_on != ROLLED {
        return Err(format!("an actor nothing held was asked of node {ROLLED}, and loaded on {rolled_on}").into());
    }

    // Every state but failed, which has a scenario of its own, was seen of it, each as it came and went.
    for word in ["asleep", "starting", "serving", "ready"] {
        if !world.hearing.seen.contains(word) {
            return Err(format!("nothing was ever {word} here, so nothing is tested").into());
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran(seed, script)
}
