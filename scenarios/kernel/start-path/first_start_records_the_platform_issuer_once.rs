//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A fresh cluster has no platform issuer, so nothing could make a first tenant, and a v1 cluster in routed mode
//! never provisioned its boot tenant, so every call got 401. The cluster's very first start records the issuer its
//! operator's configuration names, as one journaled move in the cluster's platform log, however many nodes boot at
//! once. No start after it adds that move or any other, under every fault a seed draws. The kernel makes no key here:
//! what the log holds is what the operator named.
use super::starting::{Heard, PAST_ANY_LEASE_MS, Platform, commits_in, keys, name, naming, scripted};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine};
use temper_sim::{Failure, Options};

const ISSUER: &str = "https://operator.example/issuer";

fn holds_one_move(run: &mut Platform) -> Result<(), Failure> {
    let Some(stored) = run.stored_issuer()? else {
        return run.fail("the operator's configuration names a platform issuer, and the cluster's log holds none");
    };
    let named = naming(ISSUER, keys(1)).platform_issuer;
    if Some(&stored) != named.as_ref() {
        return run.fail(format!(
            "the cluster's log holds {stored:?}, and the operator named {named:?}"
        ));
    }
    let rows = run.rows_of(CLUSTER_LOG)?;
    let commits = commits_in(&rows).or_else(|why| run.fail(why))?;
    let word = name(PlatformAction::RecordPlatformIssuer.word());
    let names: Vec<&str> = commits.iter().map(|commit| commit.action.as_str()).collect();
    if commits.len() != 1 || commits[0].action != word {
        return run.fail(format!(
            "the cluster's log holds {names:?}, one journaled move of the issuer being all a start adds"
        ));
    }
    Ok(())
}

fn script(run: &mut Platform) -> Result<(), Failure> {
    run.pass(PAST_ANY_LEASE_MS)?;
    holds_one_move(run)?;
    let restores_before = run.heard.restores;
    run.every_node_restarts()?;
    holds_one_move(run)?;
    if run.heard.restores == restores_before {
        return run.fail("the cluster's log was not restored after every node restarted: nothing tested");
    }
    // The seed's faults, with starts of every kind among them.
    run.sim.run(&mut run.heard)?;
    run.sim.quiet(&mut run.heard)?;
    holds_one_move(run)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        operator: naming(ISSUER, keys(1)),
        ..Options::default()
    };
    scripted::<PlatformMachine>(seed, options, Heard::default(), script)
}
