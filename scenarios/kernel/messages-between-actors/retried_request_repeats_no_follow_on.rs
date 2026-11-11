//! covers = ["S-WORK-15"]
//! route = "dst"
//!
//! In v1 a same-key retry and a cached reply re-ran effects (L2-060, L2-065). A caller here retries its one write while
//! its follow-ons are still under way, once they have all ended, and once its holder has died, so that a new holder
//! restores the log. Each retry hears the first receipt, and the move's timer, intent and message are still carried
//! out once each, and no more. Each record is asked as a node's door asks it, by its type and id, and each log is read
//! under the name the door gives its actor.
use super::parcels::{
    NODES, Parcels, READY_DEPOT, REMINDER_MS, SOON_MS, Watching, actions_of, ask, ask_again, at_the_door, committed_at,
    decisions_of, every_follow_on_ended_once, logs_when_asked, move_of, moved_at_the_door, no_faults,
    outcomes_are_true, scripted, stopped,
};
use crate::Ending;
use temper_kernel::commit::MoveReply;
use temper_sim::{Failure, Sim, Step};

const ORDER: &str = "o-retried";
const HOLDER: u64 = 2;
const OTHER: u64 = 3;
const THE_KEY: &str = "the-one-write";

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let (order, depot) = (at_the_door("Order", ORDER), at_the_door("Depot", READY_DEPOT));
    moved_at_the_door(sim, checks, seed, (OTHER, READY_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (HOLDER, ORDER), "Open")?;
    let body = move_of("Ship", ORDER, THE_KEY);
    let first = ask(sim, checks, seed, (HOLDER, &order), &body)?;
    let position = committed_at(sim, seed, "the write", &first)?;

    let first_receipt = |sim: &Sim<Parcels>, reply: &[u8], when: &str| {
        let heard = MoveReply::from_bytes(reply);
        if !matches!(heard, Ok(MoveReply::Replayed { position: again }) if again == position) {
            return Err(stopped(
                sim,
                seed,
                format!("{when}, a retry heard {heard:?}, and the first receipt was at {position}"),
            ));
        }
        Ok(())
    };
    let under_way = ask(sim, checks, seed, (HOLDER, &order), &body)?;
    first_receipt(sim, &under_way, "with its follow-ons under way")?;
    sim.pass(SOON_MS + REMINDER_MS, &NODES, checks)?;
    every_follow_on_ended_once(&order, checks.seen(&order)).map_err(|why| stopped(sim, seed, why))?;

    let ended = ask(sim, checks, seed, (OTHER, &order), &body)?;
    first_receipt(sim, &ended, "once they had ended")?;
    sim.apply(Step::Crash(HOLDER), checks)?;
    // The first request over the connection that broke hears that it broke, which says nothing of the write, so a
    // caller sends it again. That brings the node back, and whichever holder answers restored the log.
    let restored = ask_again(sim, checks, seed, &order, &body)?;
    first_receipt(sim, &restored, "once its holder had died")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let logs = logs_when_asked(sim, checks, seed, &[("Order", ORDER), ("Depot", READY_DEPOT)])?;
    let log = logs.get(&order).map_or(&[][..], Vec::as_slice);
    let moves = log.iter().filter(|commit| commit.action.as_str() == "Ship").count();
    if moves != 1 {
        return Err(stopped(
            sim,
            seed,
            format!("one write retried three times is {moves} moves: {:?}", actions_of(log)),
        ));
    }
    every_follow_on_ended_once(&order, log).map_err(|why| stopped(sim, seed, why))?;
    let depot_log = logs.get(&depot).map_or(&[][..], Vec::as_slice);
    let decided = decisions_of(depot_log).len();
    if decided != 1 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "one write retried three times sent {depot} {decided} messages: {:?}",
                actions_of(depot_log)
            ),
        ));
    }
    outcomes_are_true(&logs).map_err(|why| stopped(sim, seed, why))
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
