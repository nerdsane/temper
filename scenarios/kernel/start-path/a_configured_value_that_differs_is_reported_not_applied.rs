//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A configured value that differs from the stored one is reported and never applied. v1 applied its configured
//! issuer at every boot, which undid a rotation (L2-103), and let an image roll override a pinned app (L2-191). Here
//! the log holds an issuer, and the operator's configuration then names another issuer and then the same one with
//! other keys, and last another again with the seed's faults running through the boots. Each node that boots on such a
//! configuration says so, and the log stays as it was. A node that boots on what the log holds says nothing.
use super::starting::{Heard, PAST_ANY_LEASE_MS, Platform, keys, naming, on_the_seam, scripted};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, Value, field};
use temper_kernel::start::{OperatorConfig, StartReport};
use temper_sim::Failure;

const ISSUER: &str = "https://operator.example/issuer";
const OTHER_ISSUER: &str = "https://elsewhere.example/issuer";

/// The nodes that booted on this configuration each report it, by what the log holds and what it names.
fn each_node_reports(run: &mut Platform, configured: &OperatorConfig) -> Result<(), Failure> {
    let stored = naming(ISSUER, keys(1)).platform_issuer;
    let world = run.sim.world();
    for node in world.nodes() {
        let reports = node.start_reports();
        let says = |report: &StartReport| match report {
            StartReport::PlatformIssuerDiffers {
                stored: read,
                configured: named,
            } => Some(read) == stored.as_ref() && Some(named) == configured.platform_issuer.as_ref(),
        };
        if !reports.iter().any(says) {
            let id = node.id();
            return run.fail(format!(
                "node {id} booted on a configured issuer that differs from the stored one, and reported {reports:?}"
            ));
        }
    }
    Ok(())
}

fn boots_on(run: &mut Platform, configured: &OperatorConfig, under_faults: bool) -> Result<(), Failure> {
    run.sim.configure_operator(configured.clone());
    let before = run.rows_of(CLUSTER_LOG)?;
    if under_faults {
        run.every_node_dies()?;
        run.every_node_boots_after(PAST_ANY_LEASE_MS)?;
        run.under_the_seeds_faults()?;
    } else {
        run.every_node_restarts()?;
    }
    run.pass(PAST_ANY_LEASE_MS)?;
    if run.stored_issuer()? != naming(ISSUER, keys(1)).platform_issuer {
        return run.fail(format!("a start applied a configured issuer: {configured:?}"));
    }
    let now = run.rows_of(CLUSTER_LOG)?;
    if now != before {
        return run.fail(format!(
            "a start on {configured:?} took the cluster's log from {} rows to {}",
            before.len(),
            now.len()
        ));
    }
    Ok(())
}

fn script(run: &mut Platform) -> Result<(), Failure> {
    let input = vec![
        (field::ISSUER.to_owned(), Value::Text(ISSUER.to_owned())),
        (field::KEYS.to_owned(), keys(1)),
    ];
    match run.ask_log(CLUSTER_LOG, PlatformAction::RecordPlatformIssuer, input)? {
        PlatformReply::Applied { .. } => {}
        other => return run.fail(format!("recording the issuer was told {other:?}")),
    }
    let configurations = [
        (naming(OTHER_ISSUER, keys(1)), false),
        (naming(ISSUER, keys(3)), false),
        (naming(OTHER_ISSUER, keys(3)), true),
    ];
    for (configured, under_faults) in &configurations {
        boots_on(run, configured, *under_faults)?;
        each_node_reports(run, configured)?;
    }
    let same = naming(ISSUER, keys(1));
    boots_on(run, &same, false)?;
    let world = run.sim.world();
    for node in world.nodes() {
        let reports = node.start_reports();
        if !reports.is_empty() {
            let id = node.id();
            return run.fail(format!(
                "node {id} booted on what the log holds and reported {reports:?}"
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<PlatformMachine>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
