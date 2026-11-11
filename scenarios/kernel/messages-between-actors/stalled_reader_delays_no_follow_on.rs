//! covers = ["S-WORK-15"]
//! route = "dst"
//!
//! In v1 post-commit work ran after a projection that could time out, and was skipped when it did (L2-051). Here a
//! reader has asked for the order and stalled with its read under way, on a node of its own. A move on that order
//! commits while it stalls, and its work must end in the same time as with no reader at all, none of it waiting on what
//! that read sees. Once the reader wakes, nothing it heard or did not hear runs anything again. Each record is asked
//! and read as a node's door asks it, by its type and id, and each log is read under the name the door gives its actor.
use super::parcels::{
    Parcels, READY_DEPOT, REMINDER_MS, SOON_MS, Watching, ask, at_the_door, committed_at, every_follow_on_ended_once,
    logs_when_asked, move_of, moved_at_the_door, name, no_faults, outcomes_are_true, scripted, stopped, the_agent,
};
use crate::Ending;
use temper_ir::values::OpaqueId;
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Failure, Sim, Step};

const ORDER: &str = "o-read";
const READER: u64 = 1;
const HOLDER: u64 = 2;
const CALLER: u64 = 3;

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let order = at_the_door("Order", ORDER);
    moved_at_the_door(sim, checks, seed, (CALLER, READY_DEPOT), "Stock")?;
    moved_at_the_door(sim, checks, seed, (HOLDER, ORDER), "Open")?;
    let read = ReadRequest {
        record: name("Order"),
        id: OpaqueId::new(ORDER.to_owned()),
        principal: the_agent(),
    };
    let read = read.to_bytes().expect("a read of this app has a form");
    sim.send(READER, &order, &read, checks)?;
    sim.apply(Step::Pause(READER), checks)?;

    let reply = ask(
        sim,
        checks,
        seed,
        (CALLER, &order),
        &move_of("Ship", ORDER, "beside-the-read"),
    )?;
    committed_at(sim, seed, "a move beside a stalled read", &reply)?;
    sim.pass(SOON_MS + REMINDER_MS, &[HOLDER, CALLER], checks)?;
    every_follow_on_ended_once(&order, checks.seen(&order)).map_err(|why| stopped(sim, seed, why))?;

    sim.apply(Step::Resume(READER), checks)?;
    let logs = logs_when_asked(sim, checks, seed, &[("Order", ORDER), ("Depot", READY_DEPOT)])?;
    let log = logs.get(&order).map_or(&[][..], Vec::as_slice);
    every_follow_on_ended_once(&order, log).map_err(|why| stopped(sim, seed, why))?;
    outcomes_are_true(&logs).map_err(|why| stopped(sim, seed, why))
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
