//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A fresh cluster with no platform issuer can make nothing, so a node's first start may not give up on recording the
//! one its operator named. Here every disk is full as the nodes boot on the operator's word, so the cluster's log can't
//! start and their first asks fail. A node that gave up there would leave a cluster with no issuer and no way to get
//! one, as a v1 cluster in routed mode was left. When the disks have room again the nodes ask again by themselves, with
//! no restart to help them, and the log holds the issuer the operator named, as one journaled move. It still holds that
//! and nothing more once the seed's faults have run.
use super::starting::{Heard, NODES, PAST_ANY_LEASE_MS, Platform, keys, naming, on_the_seam, scripted};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, PlatformMachine};
use temper_kernel::start::{StartFailure, StartStatus};
use temper_sim::{Failure, Step};

const ISSUER: &str = "https://operator.example/issuer";
/// A disk with no room at all.
const NO_ROOM: u64 = 0;
/// Past the longest a full disk stays full: four of the longest lease a seed can draw. A node waits less than this on
/// an ask of the cluster's log at boot.
const FULL_FOR_MS: u64 = 81_000;
/// Past the longest a node waits on an ask of the cluster's log, and the lease of any log that asked of it.
const ASKS_AGAIN_WITHIN_MS: u64 = 2 * PAST_ANY_LEASE_MS;

fn script(run: &mut Platform) -> Result<(), Failure> {
    let named = naming(ISSUER, keys(1));
    run.every_node_dies()?;
    run.sim.configure_operator(named.clone());
    for node in NODES {
        run.sim.apply(Step::FillDisk(node, Some(NO_ROOM)), &mut run.heard)?;
    }
    run.every_node_boots_after(PAST_ANY_LEASE_MS)?;
    run.pass(FULL_FOR_MS)?;
    let statuses = run.statuses(CLUSTER_LOG);
    let cannot_write = StartStatus::Failed {
        why: StartFailure::StoreCannotWrite,
    };
    if !statuses.iter().any(|(_, status)| *status == cannot_write) {
        return run.fail(format!(
            "every disk is full and the nodes were told to ask the cluster's log, and of its start they say {statuses:?}"
        ));
    }
    if !run.sim.world().stored_files(CLUSTER_LOG).is_empty() {
        return run.fail("the cluster's log stored something with every disk full: nothing tested");
    }

    for node in NODES {
        run.sim.apply(Step::FillDisk(node, None), &mut run.heard)?;
    }
    run.pass(ASKS_AGAIN_WITHIN_MS)?;
    run.holds_the_issuers_one_move(&named)?;

    run.under_the_seeds_faults()?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.holds_the_issuers_one_move(&named)
}

pub fn run(seed: u64) -> Ending {
    scripted::<PlatformMachine>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
