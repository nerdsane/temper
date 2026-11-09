//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A follow-on on the move's own actor can be refused too. `Doubt` commits and is answered with success, leaving an
//! intent and a timer whose action only an order that has bounced can take. Each must end in its own commit: under its
//! own cause, naming the commit that caused it, saying why, writing nothing, and leaving the order as it was.
use super::parcels::{NODES, Parcels, REMINDER_MS, SOON_MS, Watching, actions_of, moved, no_faults, scripted, stopped};
use crate::Ending;
use temper_ir::kinds::principal::Cause;
use temper_kernel::commit::{CommitCause, CommitRecord, RefusedFor};
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-doubt";

/// The one commit of this cause that names the commit at `caused_by`, which is a refusal that wrote nothing.
fn refused_once(log: &[CommitRecord], cause: Cause, caused_by: u64) -> Result<(), String> {
    let by_it =
        |commit: &&CommitRecord| commit.cause == CommitCause::Move(cause) && commit.caused_by == Some(caused_by);
    let ended: Vec<&CommitRecord> = log.iter().filter(by_it).collect();
    let [commit] = ended[..] else {
        return Err(format!(
            "{ORDER}'s commit at {caused_by} left a {cause:?}, and {} commits end it: {:?}",
            ended.len(),
            actions_of(log)
        ));
    };
    if commit.refused != Some(RefusedFor::WrongStatus) || !commit.written.is_empty() {
        return Err(format!(
            "{ORDER}'s {cause:?} can't apply from its status, and its commit says {:?} and wrote {:?}",
            commit.refused, commit.written
        ));
    }
    Ok(())
}

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (2, ORDER), "Open")?;
    let position = moved(sim, checks, seed, (2, ORDER), "Doubt")?;
    sim.pass(SOON_MS + REMINDER_MS, &NODES, checks)?;
    let log = checks.seen(ORDER);
    for cause in [Cause::IntentDelivery, Cause::TimerFire] {
        refused_once(log, cause, position).map_err(|why| stopped(sim, seed, why))?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
