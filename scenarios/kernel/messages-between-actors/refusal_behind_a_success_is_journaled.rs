//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A v1 hook answered 200 while the reaction it caused was refused. Here a caller's move commits and is answered
//! with success, and its message is refused: by a depot that is closed, and by one that was never made. Each refusal
//! must be a commit in its receiver holding its key and nothing else. Each must be journaled in the sender too, readable
//! from the call's receipt position, with the receiver's reason, in the commit that takes the path the sender declared.
//! Beside them a message that is applied ends the same way, on its own path. Each record is asked as a node's door asks
//! it, by its type and id, and each log is read under the name the door gives its actor.
use super::parcels::{
    CLOSED_DEPOT, NO_DEPOT, NODES, Parcels, READY_DEPOT, SOON_MS, Watching, actions_of, ask, at_the_door, committed_at,
    decisions_of, move_of, moved_at_the_door, name, no_faults, outcomes_of, scripted, stopped,
};
use crate::Ending;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitKey, CommitRecord, MessageEnded, RefusedFor};
use temper_sim::{Failure, Sim};

const TO_CLOSED: &str = "o-closed";
const TO_NOWHERE: &str = "o-nowhere";
const TO_READY: &str = "o-ready";
/// What the closed depot's log holds before its message: `Stock` and `Close`.
const CLOSED_LOG: usize = 2;

/// The one outcome of the only message the commit at `sent_at` holds, in the commit that took its path to this status.
fn outcome_on_its_path<'a>(
    order: &str,
    log: &'a [CommitRecord],
    (sent_at, step): (u64, u64),
    path: &str,
) -> Result<&'a CommitRecord, String> {
    let outcomes = outcomes_of(log, sent_at, step);
    let [outcome] = outcomes[..] else {
        return Err(format!(
            "{order}'s call was answered with success at position {sent_at}, and its log holds {} outcomes of its message: {:?}",
            outcomes.len(),
            actions_of(log)
        ));
    };
    if outcome.caused_by != Some(sent_at) {
        return Err(format!(
            "{order}'s outcome can't be read from the call's receipt at {sent_at}: it says it was caused by {:?}",
            outcome.caused_by
        ));
    }
    let status = outcome.written.iter().find_map(|one| one.fields.get(&name("status")));
    let on_path = matches!(status, Some(Value::Sum { variant, .. }) if *variant == name(path));
    if outcome.action != name(path) || !on_path {
        return Err(format!(
            "{order}'s outcome took no declared path: it should have run {path}, and its commit ran {} and wrote {:?}",
            outcome.action.as_str(),
            outcome.written
        ));
    }
    Ok(outcome)
}

/// The one decision in a receiver's log of the one message it was sent, under the key the sender's commit stored for
/// it, which is a refusal holding that key alone.
fn refusal_in<'a>(
    depot: &str,
    log: &'a [CommitRecord],
    before: usize,
    key: &CommitKey,
) -> Result<&'a RefusedFor, String> {
    let decisions = decisions_of(log);
    let [decision] = decisions[..] else {
        return Err(format!(
            "{depot} was sent one message, and {} commits decide it: {:?}",
            decisions.len(),
            actions_of(log)
        ));
    };
    if log.len() != before + 1 || decision.key != *key {
        return Err(format!(
            "{depot}'s refusal holds the key {:?}, and {key:?} is its message's",
            decision.key
        ));
    }
    let Some(reason) = &decision.refused else {
        return Err(format!("{depot} should have refused its message, and it applied it"));
    };
    Ok(reason)
}

fn refused_both_ways(
    order: &str,
    depot: &str,
    (log, depot_log): (&[CommitRecord], &[CommitRecord]),
    sent_at: u64,
    before: usize,
) -> Result<RefusedFor, String> {
    let outcome = outcome_on_its_path(order, log, (sent_at, 0), "Bounced")?;
    let sent = log.iter().find(|one| one.position == sent_at);
    let Some(key) = sent.and_then(|one| one.follow_on_keys.first()) else {
        return Err(format!("{order}'s commit at {sent_at} keeps no key for its message"));
    };
    let reason = refusal_in(depot, depot_log, before, key)?;
    let ended = outcome.message_outcome.as_ref().map(|one| &one.ended);
    let same = matches!(ended, Some(MessageEnded::Refused { reason: said }) if said == reason);
    if !same {
        return Err(format!(
            "{depot} refused for {reason:?}, and {order} journaled {ended:?}"
        ));
    }
    Ok(reason.clone())
}

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let order = |id: &str| at_the_door("Order", id);
    let depot = |id: &str| at_the_door("Depot", id);
    moved_at_the_door(sim, checks, seed, (3, READY_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (3, CLOSED_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (3, CLOSED_DEPOT), "Close")?;
    for id in [TO_CLOSED, TO_NOWHERE, TO_READY] {
        moved_at_the_door(sim, checks, seed, (2, id), "Open")?;
    }
    let sent = |sim: &mut Sim<Parcels>, checks: &mut Watching, id: &str, action: &str| {
        let key = checks.next_key();
        let reply = ask(sim, checks, seed, (1, &order(id)), &move_of(action, id, &key))?;
        committed_at(sim, seed, "a call the kernel answered with success", &reply)
    };
    let to_closed = sent(sim, checks, TO_CLOSED, "ShipToClosed")?;
    let to_nowhere = sent(sim, checks, TO_NOWHERE, "ShipToNowhere")?;
    let to_ready = sent(sim, checks, TO_READY, "Ship")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let (to_closed_order, closed_depot) = (order(TO_CLOSED), depot(CLOSED_DEPOT));
    let refused = refused_both_ways(
        &to_closed_order,
        &closed_depot,
        (checks.seen(&to_closed_order), checks.seen(&closed_depot)),
        to_closed,
        CLOSED_LOG,
    );
    refused.map_err(|why| stopped(sim, seed, why))?;
    let (to_nowhere_order, no_depot) = (order(TO_NOWHERE), depot(NO_DEPOT));
    let refused = refused_both_ways(
        &to_nowhere_order,
        &no_depot,
        (checks.seen(&to_nowhere_order), checks.seen(&no_depot)),
        to_nowhere,
        0,
    );
    let reason = refused.map_err(|why| stopped(sim, seed, why))?;
    if reason != RefusedFor::NoSuchRecord {
        return Err(stopped(
            sim,
            seed,
            format!("{no_depot} holds no such record, and its refusal says {reason:?}"),
        ));
    }

    // `Ship`'s message is the last of its follow-ons.
    let (to_ready_order, ready_depot) = (order(TO_READY), depot(READY_DEPOT));
    let applied = outcome_on_its_path(&to_ready_order, checks.seen(&to_ready_order), (to_ready, 2), "Received")
        .map_err(|why| stopped(sim, seed, why))?;
    let ended = applied.message_outcome.as_ref().map(|one| &one.ended);
    let decided = decisions_of(checks.seen(&ready_depot));
    let applied_there = matches!(decided[..], [one] if one.refused.is_none() && !one.written.is_empty());
    if !matches!(ended, Some(MessageEnded::Applied)) || !applied_there {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{to_ready_order} journaled {ended:?}, and {ready_depot} holds {:?}",
                actions_of(checks.seen(&ready_depot))
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
