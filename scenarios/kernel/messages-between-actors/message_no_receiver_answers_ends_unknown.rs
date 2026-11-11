//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A follow-on is never left pending forever, and never redelivered forever (upstream lead 25, which re-ran a failed
//! intent every second for good). A receiver that can't apply a message for the whole of its bound leaves it pending
//! until then and no longer: past the bound and twice the skew, read in commit time, the sender journals unknown and
//! takes its declared path. Before that it says nothing. After it no copy of the message leaves. Each record is asked
//! as a node's door asks it, by its type and id, and each log is read under the name the door gives its actor.
use super::parcels::{
    BROKEN_DEPOT, MINUTE_MS, NODES, PAST_ANY_LEASE_MS, Parcels, WATCHED_MS, Watching, actions_of, at_the_door,
    moved_at_the_door, no_faults, outcomes_of, pass_days, scripted, stopped, time_ms,
};
use crate::Ending;
use temper_ir::limits::{ALLOWED_CLOCK_SKEW, MESSAGE_RESEND_BOUND};
use temper_kernel::commit::MessageEnded;
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-lost";
/// How long past its bound a message is watched, for a copy still leaving.
const WATCHED_AFTER_MS: u64 = 60 * MINUTE_MS;

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let order = at_the_door("Order", ORDER);
    let depot = at_the_door("Depot", BROKEN_DEPOT);
    moved_at_the_door(sim, checks, seed, (3, BROKEN_DEPOT), "Doom")?;
    moved_at_the_door(sim, checks, seed, (2, ORDER), "Open")?;
    let position = moved_at_the_door(sim, checks, seed, (2, ORDER), "ShipToBroken")?;
    let skew = ALLOWED_CLOCK_SKEW.value().0;
    let longest_wait = MESSAGE_RESEND_BOUND.value().0 + 2 * skew;

    pass_days(sim, checks, longest_wait)?;
    sim.pass(WATCHED_MS, &NODES, checks)?;

    let elapsed = sim.world().elapsed_ms();
    let log = checks.seen(&order);
    let outcomes = outcomes_of(log, position, 0);
    let [outcome] = outcomes[..] else {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{depot} never answered {order}'s message, and {elapsed} ms in {order}'s log holds {} outcomes of it: {:?}",
                outcomes.len(),
                actions_of(log)
            ),
        ));
    };
    let ended = outcome.message_outcome.as_ref().map(|one| &one.ended);
    if !matches!(ended, Some(MessageEnded::Unknown)) || outcome.action.as_str() != "Lost" {
        return Err(stopped(
            sim,
            seed,
            format!(
                "with no answer it should have ended unknown on its path, and it ended {ended:?} in {}",
                outcome.action.as_str()
            ),
        ));
    }
    let sent = log.iter().find(|one| one.position == position);
    let waited = sent.map(|sent| time_ms(&outcome.commit_time) - time_ms(&sent.commit_time));
    if waited.is_none_or(|waited| waited < i128::from(longest_wait)) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "it ended unknown after {waited:?} ms of commit time, before its bound and twice the skew: {longest_wait} ms"
            ),
        ));
    }

    let ended_ms = elapsed;
    sim.pass(WATCHED_AFTER_MS, &NODES, checks)?;
    let settled_ms = ended_ms + PAST_ANY_LEASE_MS;
    let late = checks
        .sends
        .iter()
        .filter(|(at, from, to)| *at > settled_ms && *from == order && *to == depot)
        .count();
    if late != 0 {
        return Err(stopped(
            sim,
            seed,
            format!("{late} copies of a message that has ended left {order} in the {WATCHED_AFTER_MS} ms after it"),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
