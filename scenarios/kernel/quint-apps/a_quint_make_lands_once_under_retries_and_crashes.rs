//! covers = ["S-COMMIT-01", "S-COMMIT-04", "S-WORK-05"]
//! route = "dst"
//!
//! A move makes records of other types by messages that name each type, the id the sender gives from its own fields and
//! the inputs, through the one loader, the real door and the real machine as a node's program runs them, and each made
//! record lands once. Booking a tour makes its ticket and its pass under the tour's code, and its venue if missing. The
//! node holding the tour dies as soon as the booking is answered, so the makes go from what its next holder restores, and
//! the booking is asked again under its key twice, each answered with its first receipt. The node holding the made ticket
//! then dies too, if one holds it by then, and the seed's workload runs under the seed's faults, with copies, losses and
//! more deaths. Once the faults end, each made record's log holds one commit, its type's first move with the inputs the
//! tour gave, the tour's log journals each make once and as applied, and the tour went on by each make's applied path.
use temper_kernel::commit::{MessageEnded, MoveReply};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

use super::held_logs::{holder, kill_holder, last_of, up, variant};
use super::running::{PAST_ANY_LEASE_MS, Run, STEPS, ask, ended, started_as_a_node_runs, stopped};
use super::texts::TOURS;
use super::touring::{
    MAKES, actor, book, each_make_ended_once, faults_then_quiet, int, log_of, made_once, not_requested,
    planned_and_booked, shown, sum, text,
};
use crate::Ending;

const TOUR: &str = "t1";
const VENUE: &str = "hall-1";
const SEATS: i128 = 4;

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let booked_at = planned_and_booked(sim, run, seed, (TOUR, TOUR, VENUE, SEATS))?;
    // Its holder dies as soon as the booking is answered, so the makes go from what the next holder restores.
    kill_holder(sim, run, seed, &actor("Tour", TOUR))?;
    for _ in 0..2 {
        let reply = ask(sim, run, seed, &book(TOUR))?;
        if reply != (MoveReply::Replayed { position: booked_at }) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "book was asked again under its key and answered {reply:?}, and its first receipt is at {booked_at}"
                ),
            ));
        }
    }
    let nodes = up(sim);
    sim.pass(PAST_ANY_LEASE_MS, &nodes, run)?;
    if holder(sim, &actor("Ticket", TOUR)).is_some() {
        kill_holder(sim, run, seed, &actor("Ticket", TOUR))?;
    }
    faults_then_quiet(sim, run)?;

    let made = [
        (
            "Ticket",
            TOUR,
            "issue",
            vec![("status", sum("Issued")), ("tour", text(TOUR)), ("seats", int(SEATS))],
        ),
        (
            "Pass",
            TOUR,
            "print_pass",
            vec![("status", sum("Printed")), ("tour", text(TOUR))],
        ),
        (
            "Venue",
            VENUE,
            "open_venue",
            vec![
                ("status", sum("Opened")),
                ("opened_by", text(TOUR)),
                ("seats", int(SEATS)),
            ],
        ),
    ];
    for (record, id, action, fields) in made {
        let log = log_of(sim, run, seed, record, id)?;
        made_once(sim, seed, &log, (record, id, action), &fields)?;
        // A copy of a make that landed is answered from what its first landing kept, and commits nothing more.
        if not_requested(&log).len() != 1 {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{} holds {:?}, and one make, however often its copies came, is one commit no request made",
                    actor(record, id),
                    shown(&log)
                ),
            ));
        }
    }

    let log = log_of(sim, run, seed, "Tour", TOUR)?;
    let ends = each_make_ended_once(sim, seed, (TOUR, &log), booked_at)?;
    if ends != vec![MessageEnded::Applied; MAKES as usize] {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{}'s makes are journaled {ends:?}, and each made its record once",
                actor("Tour", TOUR)
            ),
        ));
    }
    let Some(tour) = last_of(&log, "Tour", TOUR) else {
        return Err(stopped(
            sim,
            seed,
            format!("{}'s log writes no tour", actor("Tour", TOUR)),
        ));
    };
    for field in ["ticket", "pass", "hall"] {
        if variant(tour, field) != Some("Made") {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{}'s {field} is {:?}, and its make's applied path sets it Made",
                    actor("Tour", TOUR),
                    variant(tour, field)
                ),
            ));
        }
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
