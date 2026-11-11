//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A fresh cluster has no platform issuer, so nothing could make a first tenant, and a v1 cluster in routed mode
//! never provisioned its boot tenant, so every call got 401. The cluster's very first start records the issuer its
//! operator's configuration names, as one journaled move in the cluster's platform log, however many nodes boot at
//! once. Here that start runs under the seed's faults from its first ask on: its nodes came up naming nothing, so they
//! asked nothing, and they boot again on the operator's word. No start after it adds that move or any other. The
//! kernel makes no key here: what the log holds is what the operator named.
use super::starting::{Heard, NODES, PAST_ANY_LEASE_MS, Platform, keys, naming, on_the_seam, scripted};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, PlatformMachine};
use temper_sim::Failure;

const ISSUER: &str = "https://operator.example/issuer";

fn script(run: &mut Platform) -> Result<(), Failure> {
    let named = naming(ISSUER, keys(1));
    run.every_node_dies()?;
    run.sim.configure_operator(named.clone());
    run.every_node_boots_after(PAST_ANY_LEASE_MS)?;
    if !run.sim.world().stored_files(CLUSTER_LOG).is_empty() {
        return run.fail("the cluster's log has files before its first start: nothing tested");
    }
    // The seed's faults, with starts of every kind among them.
    run.under_the_seeds_faults()?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.holds_the_issuers_one_move(&named)?;

    let restores_before = run.heard.restores;
    run.every_node_restarts()?;
    run.holds_the_issuers_one_move(&named)?;
    if run.heard.restores == restores_before {
        return run.fail("the cluster's log was not restored after every node restarted: nothing tested");
    }
    // And once more, so that however few starts the seed's faults made, the run restores as often as it has nodes.
    run.every_node_restarts()?;
    run.holds_the_issuers_one_move(&named)?;
    if run.heard.restores < NODES.len() as u64 {
        return run.fail(format!(
            "{} restores in the whole run: nothing tested",
            run.heard.restores
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<PlatformMachine>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
