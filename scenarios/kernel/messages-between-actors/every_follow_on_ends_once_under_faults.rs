//! covers = ["S-WORK-09", "S-WORK-15"]
//! route = "dst"
//!
//! The seed's workload under the seed's faults: moves that leave timers, intents and messages, callers who die with
//! their nodes and hear nothing, callers who ask again under the same key, replies and messages lost, delayed and
//! repeated, holders replaced, actors asleep between their follow-ons. Then the faults end, and with time to do it every
//! follow-on of every commit the logs hold has ended, once, and what each sender says of its messages is what each
//! receiver's log holds.
//!
//! The ready depot never closes and nothing here can refuse a message to it, so a refusal there is a failure taken
//! for a refusal (L2-076). A timer's delivery fails nowhere here, so no give-up is expected, though one would end it.
//!
//! The script and the workload ask each record as a node's door asks it, by its type and id, and each log is read under
//! the name the door gives its actor.
use super::parcels::{
    CLOSED_DEPOT, IDLE_MS, NO_DEPOT, Parcels, READY_DEPOT, WATCHED_MS, Watching, Work, at_the_door, decisions_of,
    every_follow_on_ended_once, faults_here, logs_when_asked, moved_at_the_door, outcomes_are_true, scripted, settle,
    stopped, watch,
};
use crate::Ending;
use temper_kernel::commit::MessageEnded;
use temper_sim::{Failure, Options, Sim};

const ORDERS: [&str; 3] = ["f0", "f1", "f2"];
const ACTIONS: [&str; 5] = ["Ship", "Ship", "ShipToClosed", "ShipToNowhere", "Doubt"];
const MOVES: u64 = 40;
const STEPS: usize = 3_000;

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved_at_the_door(sim, checks, seed, (3, READY_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (3, CLOSED_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (3, CLOSED_DEPOT), "Close")?;
    for order in ORDERS {
        moved_at_the_door(sim, checks, seed, (1, order), "Open")?;
    }
    moved_at_the_door(sim, checks, seed, (1, ORDERS[0]), "Ship")?;

    sim.run(checks)?;
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;

    let mut records: Vec<(&str, &str)> = ORDERS.iter().map(|order| ("Order", *order)).collect();
    records.extend([READY_DEPOT, CLOSED_DEPOT, NO_DEPOT].map(|depot| ("Depot", depot)));
    let logs = logs_when_asked(sim, checks, seed, &records)?;
    let ready_depot = at_the_door("Depot", READY_DEPOT);
    for order in ORDERS.map(|order| at_the_door("Order", order)) {
        let log = logs.get(&order).map_or(&[][..], Vec::as_slice);
        every_follow_on_ended_once(&order, log).map_err(|why| stopped(sim, seed, why))?;
        let refused_a_ready_depot = log.iter().any(|commit| {
            let ended = commit.message_outcome.as_ref();
            let sent = ended.and_then(|one| log.iter().find(|sent| sent.position == one.sent_at));
            let told_the_ready_depot = sent.is_some_and(|sent| sent.action.as_str() == "Ship");
            told_the_ready_depot && matches!(ended.map(|one| &one.ended), Some(MessageEnded::Refused { .. }))
        });
        if refused_a_ready_depot {
            return Err(stopped(
                sim,
                seed,
                format!("{order} journaled a refusal from {ready_depot}, which nothing here can refuse"),
            ));
        }
    }
    let ready = logs.get(&ready_depot).map_or(&[][..], Vec::as_slice);
    if decisions_of(ready).iter().any(|commit| commit.refused.is_some()) {
        return Err(stopped(
            sim,
            seed,
            format!("{ready_depot} holds a refusal, and nothing here can refuse a message to it"),
        ));
    }
    outcomes_are_true(&logs).map_err(|why| stopped(sim, seed, why))
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        faults: faults_here(),
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let checks = Watching::with_work(Work {
        of: "Order",
        orders: &ORDERS,
        actions: &ACTIONS,
        left: MOVES,
        asked: vec![],
    });
    scripted(seed, options, checks, script)
}
