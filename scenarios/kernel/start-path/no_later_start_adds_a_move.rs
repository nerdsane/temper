//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! Boot never mints authority and never undoes a change. v1 re-registered its issuer at every boot and undid a
//! rotation (L2-103), minted operator credentials (L2-095), sent its setup actions again and installed the app at
//! every start (L2-192), and let an image roll override what was pinned (L2-191).
//!
//! Here a tenant's issuer is bound and rotated, and then the logs go through a restart, a failover, a wake and a
//! roll, the operator's configuration still naming what it named. After each one the rotated key is what reads, and
//! every row of every log is what it was: a start stores a first snapshot, and that holds no new fact. The seed's
//! faults then run through more of all four, and the same holds. Each start reads what its log holds through the read
//! door: the cluster's log finds its issuer, and a tenant's log refuses, since it holds no such thing.
use std::collections::BTreeMap;

use super::starting::{
    Heard, IDLE_MS, NODES, PAST_ANY_LEASE_MS, Platform, keys, name, naming, on_the_seam, position_value, scripted,
};
use crate::Ending;
use temper_kernel::Row;
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, Value, field, tenant_in, tenant_value,
};
use temper_kernel::start::ReadAnswer;
use temper_sim::{Failure, Options, Step};

const ISSUER: &str = "https://operator.example/issuer";
const TENANT_ISSUER: &str = "https://acme.example/people";
const AUDIENCE: &str = "records";
/// How long a roll gives a node to hand off what it holds.
const DRAIN_MS: u64 = 30_000;

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn pair() -> Vec<(String, Value)> {
    vec![
        (field::ISSUER.to_owned(), text(TENANT_ISSUER)),
        (field::AUDIENCE.to_owned(), text(AUDIENCE)),
    ]
}

fn with_keys(version: u64) -> Vec<(String, Value)> {
    let mut input = pair();
    input.push((field::KEYS.to_owned(), keys(version)));
    input
}

fn position_of(run: &Platform, reply: &PlatformReply, what: &str) -> Result<u64, Failure> {
    match reply {
        PlatformReply::Applied { position, .. } => Ok(*position),
        other => run.fail(format!("{what} should have committed, and got {other:?}")),
    }
}

/// A tenant with an issuer bound at key 1 and rotated to key 2. It gives the tenant's log.
fn a_rotated_tenant(run: &mut Platform) -> Result<String, Failure> {
    let made = run.ask_log(CLUSTER_LOG, PlatformAction::CreateTenant, vec![])?;
    let PlatformReply::Applied { made, .. } = &made else {
        return run.fail(format!("a tenant was not made: {made:?}"));
    };
    let (Some(tenant), Some(Value::Text(log))) = (
        made.get(&name(field::TENANT)).and_then(tenant_in),
        made.get(&name(field::LOG)),
    ) else {
        return run.fail(format!("a new tenant's reply reads {made:?}"));
    };
    let log = log.clone();
    let mut claim = pair();
    claim.push((field::TENANT.to_owned(), tenant_value(tenant)));
    let claimed = run.ask_log(CLUSTER_LOG, PlatformAction::ClaimPair, claim)?;
    let at = position_of(run, &claimed, "a claim")?;
    let mut bind = with_keys(1);
    bind.push((field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)));
    bind.push((field::MANAGES_APPS.to_owned(), Value::Bool(false)));
    bind.push((field::CLAIM_POSITION.to_owned(), position_value(at)));
    let bound = run.ask_log(&log, PlatformAction::BindIssuer, bind)?;
    position_of(run, &bound, "a binding")?;
    let rotated = run.ask_log(&log, PlatformAction::RotateKeys, with_keys(2))?;
    position_of(run, &rotated, "a rotation")?;
    Ok(log)
}

/// Every row of these logs, as they stand.
fn rows_of_all(run: &mut Platform, logs: &[&str]) -> Result<BTreeMap<String, Vec<Row>>, Failure> {
    let mut all = BTreeMap::new();
    for log in logs {
        // Whatever this answers, a holder has the log loaded after it.
        run.ask_log(log, PlatformAction::ReadBinding, pair())?;
        all.insert((*log).to_owned(), run.rows_of(log)?);
    }
    Ok(all)
}

/// A start of this kind came, and it took back nothing and added nothing.
fn nothing_moved(
    run: &mut Platform,
    kind: &str,
    logs: &[&str],
    before: &BTreeMap<String, Vec<Row>>,
    restores_before: u64,
) -> Result<(), Failure> {
    eprintln!("DEBUG phase {kind} at t={} up={:?} elapsed={}", run.sim.world().transition(), run.up(), run.sim.world().elapsed_ms());
    for l in logs { eprintln!("DEBUG {l}: {:?} owner {:?}", run.statuses(l), run.sim.world().owner_epoch(l)); }
    match run.ask_log(logs[1], PlatformAction::ReadBinding, pair())? {
        PlatformReply::Found { fact, .. } if fact.get(&name(field::KEYS)) == Some(&keys(2)) => {}
        other => return run.fail(format!("after a {kind} the rotated binding reads {other:?}")),
    }
    let now = rows_of_all(run, logs)?;
    for (log, rows) in &now {
        if before.get(log) != Some(rows) {
            let was = before.get(log).map_or(0, Vec::len);
            return run.fail(format!(
                "a {kind} changed the rows of {log}, from {was} rows to {}: a start adds no move and overwrites nothing",
                rows.len()
            ));
        }
    }
    if run.heard.restores == restores_before {
        return run.fail(format!("no holder restored in a {kind}: nothing tested"));
    }
    Ok(())
}

fn the_holder_of(run: &Platform, log: &str) -> Option<u64> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let holder = nodes.iter().find(|node| node.ready(log));
    holder.map(temper_sim::NodeView::id)
}

/// Each node in turn drains through the runtime's real shutdown, stops, and comes back.
fn a_roll(run: &mut Platform) -> Result<(), Failure> {
    for node in NODES {
        run.sim.apply(Step::Shutdown(node), &mut run.heard)?;
        run.pass(DRAIN_MS)?;
        run.pass(PAST_ANY_LEASE_MS)?;
    }
    Ok(())
}

fn script(run: &mut Platform) -> Result<(), Failure> {
    run.pass(PAST_ANY_LEASE_MS)?;
    if run.stored_issuer()?.is_none() {
        return run.fail("the cluster's first start recorded no platform issuer, so no start here is a later one");
    }
    let log = a_rotated_tenant(run)?;
    let logs = [CLUSTER_LOG, log.as_str()];
    let before = rows_of_all(run, &logs)?;

    let restores = run.heard.restores;
    run.every_node_restarts()?;
    run.heard.reads_as(CLUSTER_LOG, ReadAnswer::Found);
    run.heard.reads_as(&log, ReadAnswer::Refused);
    nothing_moved(run, "restart", &logs, &before, restores)?;
    if !run.is_ready_on(CLUSTER_LOG, ReadAnswer::Found) || !run.is_ready_on(&log, ReadAnswer::Refused) {
        return run.fail(format!(
            "after a restart no node reports what a start read: the cluster's log {:?}, the tenant's {:?}",
            run.statuses(CLUSTER_LOG),
            run.statuses(&log)
        ));
    }

    let restores = run.heard.restores;
    let Some(holder) = the_holder_of(run, &log) else {
        return run.fail(format!("{log} answered and no node holds it"));
    };
    run.sim.apply(Step::Crash(holder), &mut run.heard)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    nothing_moved(run, "failover", &logs, &before, restores)?;
    run.pass(PAST_ANY_LEASE_MS)?;

    let restores = run.heard.restores;
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains(&log) {
        return run.fail(format!("{log} never unloaded: this says nothing of a wake"));
    }
    nothing_moved(run, "wake", &logs, &before, restores)?;

    let restores = run.heard.restores;
    a_roll(run)?;
    nothing_moved(run, "roll", &logs, &before, restores)?;

    let restores = run.heard.restores;
    run.under_the_seeds_faults()?;
    nothing_moved(run, "run of faults", &logs, &before, restores)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        operator: naming(ISSUER, keys(1)),
        ..on_the_seam()
    };
    scripted::<PlatformMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
