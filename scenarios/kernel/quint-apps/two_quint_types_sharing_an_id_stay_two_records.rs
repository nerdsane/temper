//! covers = ["S-COMMIT-01", "S-COMMIT-04"]
//! route = "dst"
//!
//! One id may name a record of each type, and they stay as many records, each in an actor of its own. Tour x, its code x
//! and its venue x, books: it makes ticket x and pass x, and venue x if missing. So four types hold the id x, and none of
//! the makes is refused for an id another type holds. The node holding the tour dies as soon as the booking is answered,
//! and the seed's workload runs under the seed's faults, all through the one loader, the real door and the real machine as
//! a node's program runs them. Once the faults end, each made record is in its own actor, the one the door names for its
//! type and id, whose log writes it and nothing of any other type; the tour's log writes only the tour; no actor is named
//! by the id alone; and the tour heard each make applied.
use temper_kernel::commit::{CommitRecord, MessageEnded};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

use super::held_logs::{any_log_under, kill_holder, last_of, variant};
use super::running::{Run, STEPS, ended, started_as_a_node_runs, stopped};
use super::texts::TOURS;
use super::touring::{
    MAKES, actor, each_make_ended_once, faults_then_quiet, int, log_of, made_once, planned_and_booked, shown, sum, text,
};
use crate::Ending;

const ID: &str = "x";
const SEATS: i128 = 3;

/// Every commit of this log writes records of this type and id alone.
fn writes_only(sim: &Sim<ServedMachine>, seed: u64, log: &[CommitRecord], record: &str) -> Result<(), Failure> {
    let other = |commit: &&CommitRecord| {
        commit
            .written
            .iter()
            .any(|one| one.record.as_str() != record || one.id.as_str() != ID)
    };
    if log.iter().any(|commit| other(&commit)) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} holds {:?}, and an actor holds only its own type's record under the id",
                actor(record, ID),
                shown(log)
            ),
        ));
    }
    Ok(())
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let booked_at = planned_and_booked(sim, run, seed, (ID, ID, ID, SEATS))?;
    kill_holder(sim, run, seed, &actor("Tour", ID))?;
    faults_then_quiet(sim, run)?;

    for (record, action, fields) in [
        (
            "Ticket",
            "issue",
            vec![("status", sum("Issued")), ("tour", text(ID)), ("seats", int(SEATS))],
        ),
        (
            "Pass",
            "print_pass",
            vec![("status", sum("Printed")), ("tour", text(ID))],
        ),
        (
            "Venue",
            "open_venue",
            vec![
                ("status", sum("Opened")),
                ("opened_by", text(ID)),
                ("seats", int(SEATS)),
            ],
        ),
    ] {
        let log = log_of(sim, run, seed, record, ID)?;
        made_once(sim, seed, &log, (record, ID, action), &fields)?;
        writes_only(sim, seed, &log, record)?;
    }
    let log = log_of(sim, run, seed, "Tour", ID)?;
    writes_only(sim, seed, &log, "Tour")?;
    let ends = each_make_ended_once(sim, seed, (ID, &log), booked_at)?;
    let said = last_of(&log, "Tour", ID).map(|fields| ["ticket", "pass", "hall"].map(|field| variant(fields, field)));
    if ends != vec![MessageEnded::Applied; MAKES as usize] || said != Some([Some("Made"); 3]) {
        return Err(stopped(
            sim,
            seed,
            format!("tour x heard {ends:?} and is at {said:?}, and no make is refused for an id another type holds"),
        ));
    }
    let bare = any_log_under(sim, ID).map_err(|why| stopped(sim, seed, why))?;
    if bare {
        return Err(stopped(
            sim,
            seed,
            format!(
                "a node holds a log under the bare id {ID}, and every record's actor is named by its type and its id"
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let (mut sim, mut run) = match started_as_a_node_runs(seed, TOURS, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), Ok(()))
}
