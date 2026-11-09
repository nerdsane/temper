//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A platform log is an actor's log under the same commit rules as any other, so its commit time is the later of
//! its holder's clock and its log's last commit time, and never goes back: not when the holder's clock steps back, and
//! not when a node whose clock is behind takes the log over. A new id's bits come from the one place in the one log
//! it is drawn at, so two holders of one position never draw one id for two moves.
use super::load::{LOOK_STEPS, Shown};
use super::script::{NODES, Script, Stop, get, input, scripted_then_under_faults, text, the_platform};
use crate::Ending;
use temper_kernel::commit::CommitRecord;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, field};
use temper_sim::{Options, Step};

const RUN_IN_MS: u64 = 5_000;
const STEP_BACK_MS: i64 = 2_000;

fn times_never_go_back(log: &str, commits: &[CommitRecord]) -> Result<(), Stop> {
    for pair in commits.windows(2) {
        if pair[1].commit_time < pair[0].commit_time {
            return Err(Stop::Said(format!(
                "{log}'s commit at {} is timed before the one at {}",
                pair[1].position, pair[0].position
            )));
        }
    }
    Ok(())
}

fn join(script: &mut Script, called: &str) -> Result<(), Stop> {
    let keys = input([(field::NODE, text(called)), (field::CERTIFICATE, text("a certificate"))]);
    script.applied(CLUSTER_LOG, &the_platform(), PlatformAction::JoinNode, keys)?;
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    script.sim.pass(RUN_IN_MS, &NODES, &mut script.heard)?;
    join(script, "first")?;
    // Every clock steps back, so whichever holds it, and whoever takes it, runs behind the last commit.
    for node in NODES {
        script
            .sim
            .apply(Step::SkewWall(node, -STEP_BACK_MS), &mut script.heard)?;
    }
    join(script, "second")?;
    let commits = script.commits(CLUSTER_LOG)?;
    times_never_go_back(CLUSTER_LOG, &commits)?;
    script.holder_dies(CLUSTER_LOG)?;
    join(script, "third")?;
    let commits = script.commits(CLUSTER_LOG)?;
    times_never_go_back(CLUSTER_LOG, &commits)?;
    // A log that makes ids keeps to it too, and each create's id is its own.
    let tenant = script.tenant("acme")?;
    let made = script.ask(CLUSTER_LOG, &the_platform(), PlatformAction::CreateTenant, vec![])?;
    let PlatformReply::Applied { made, .. } = made else {
        return Err(Stop::Said(format!("a create of a tenant answered {made:?}")));
    };
    if get(&made, field::LOG)? == &text(&tenant.log) {
        return Err(Stop::Said("two tenants drew one log".to_owned()));
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_made == 0 {
        Err("no tenant's create was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
