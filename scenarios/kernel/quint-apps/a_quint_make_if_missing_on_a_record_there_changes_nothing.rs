//! covers = ["S-COMMIT-04", "S-WORK-05"]
//! route = "dst"
//!
//! A make if missing, on a record that is there, changes nothing of it and says so: its sender hears that the record is
//! there already, which is neither applied nor unknown, and goes on by its applied path, since what it asked for stands.
//! A plain make onto an id its type already holds is refused, as a create onto an existing id is, and changes nothing
//! either. Tour a books first and makes the venue. The venue is then closed. Tour b books at the same venue, and the node
//! holding the venue dies just after; tour c books at it too, under tour a's code, so its ticket and pass are made onto
//! ids held already. All of it through the one loader, the real door and the real machine as a node's program runs them,
//! then the seed's workload under the seed's faults. Once the faults end, the venue is as tour a made it and then closed,
//! with no write of b's or c's, and tour a's ticket and pass are as tour a made them.
use temper_kernel::commit::{CommitRecord, MessageEnded, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Sim};

use super::held_logs::{holder, kill_holder, last_of, name, up, variant};
use super::running::{Run, STEPS, ask, committed, ended, started_as_a_node_runs, stopped};
use super::table_workload::scripted_on;
use super::texts::TOURS;
use super::touring::{
    WATCHED_MS, actor, each_make_ended_once, faults_then_quiet, int, log_of, made_once, not_requested,
    planned_and_booked, shown, sum, text, writing,
};
use crate::Ending;

const VENUE: &str = "hall";

/// The tour's fields, as its last commit left them, each make's field naming how that make came back.
fn heard<'a>(
    sim: &Sim<ServedMachine>,
    seed: u64,
    tour: &str,
    log: &'a [CommitRecord],
) -> Result<[&'a str; 3], Failure> {
    let Some(fields) = last_of(log, "Tour", tour) else {
        return Err(stopped(
            sim,
            seed,
            format!("{}'s log writes no tour", actor("Tour", tour)),
        ));
    };
    Ok(["ticket", "pass", "hall"].map(|field| variant(fields, field).unwrap_or("nothing")))
}

/// The end a make if missing heard from a record that was there: it says so, so it is not applied, and it is no unknown.
fn says_it_was_there(ended: &MessageEnded) -> bool {
    !matches!(ended, MessageEnded::Applied | MessageEnded::Unknown)
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let a_booked = planned_and_booked(sim, run, seed, ("a", "a", VENUE, 2))?;
    let nodes = up(sim);
    sim.pass(WATCHED_MS, &nodes, run)?;
    let close = scripted_on(
        &actor("Venue", VENUE),
        VENUE,
        "Venue",
        "close_venue",
        vec![],
        "script-close-hall",
    );
    let reply = ask(sim, run, seed, &close)?;
    committed(sim, seed, "close_venue", &reply)?;
    let b_booked = planned_and_booked(sim, run, seed, ("b", "b", VENUE, 9))?;
    if holder(sim, &actor("Venue", VENUE)).is_some() {
        kill_holder(sim, run, seed, &actor("Venue", VENUE))?;
    }
    let c_booked = planned_and_booked(sim, run, seed, ("c", "a", VENUE, 5))?;
    faults_then_quiet(sim, run)?;

    // The venue: made by a, closed, and nothing of b's or c's written, though each of their makes reached it.
    let log = log_of(sim, run, seed, "Venue", VENUE)?;
    let fields = [("status", sum("Opened")), ("opened_by", text("a")), ("seats", int(2))];
    made_once(sim, seed, &log, ("Venue", VENUE, "open_venue"), &fields)?;
    let wrote: Vec<&str> = writing(&log).iter().map(|commit| commit.action.as_str()).collect();
    let closed = last_of(&log, "Venue", VENUE).and_then(|fields| variant(fields, "status"));
    let made_or_answered = not_requested(&log).len();
    if wrote != ["open_venue", "close_venue"] || closed != Some("Closed") || made_or_answered > 3 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} holds {:?}, and a make if missing on a venue that is there writes nothing of it",
                actor("Venue", VENUE),
                shown(&log)
            ),
        ));
    }
    let Some(last) = last_of(&log, "Venue", VENUE) else {
        return Err(stopped(sim, seed, format!("{} writes no venue", actor("Venue", VENUE))));
    };
    if last.get(&name("opened_by")) != Some(&text("a")) || last.get(&name("seats")) != Some(&int(2)) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} ends as {last:?}, and only tour a's make wrote it",
                actor("Venue", VENUE)
            ),
        ));
    }

    // Tour a's ticket and pass, which tour c's plain makes reached and could not change.
    for (record, action, fields) in [
        (
            "Ticket",
            "issue",
            vec![("status", sum("Issued")), ("tour", text("a")), ("seats", int(2))],
        ),
        (
            "Pass",
            "print_pass",
            vec![("status", sum("Printed")), ("tour", text("a"))],
        ),
    ] {
        let log = log_of(sim, run, seed, record, "a")?;
        made_once(sim, seed, &log, (record, "a", action), &fields)?;
    }
    for (record, action, fields) in [
        ("Ticket", "issue", vec![("tour", text("b")), ("seats", int(9))]),
        ("Pass", "print_pass", vec![("tour", text("b"))]),
    ] {
        let log = log_of(sim, run, seed, record, "b")?;
        made_once(sim, seed, &log, (record, "b", action), &fields)?;
    }

    // What each tour heard, and the path each went on by.
    let log = log_of(sim, run, seed, "Tour", "a")?;
    let ends = each_make_ended_once(sim, seed, ("a", &log), a_booked)?;
    let said = heard(sim, seed, "a", &log)?;
    if ends != vec![MessageEnded::Applied; 3] || said != ["Made", "Made", "Made"] {
        return Err(stopped(
            sim,
            seed,
            format!("tour a, the first, heard {ends:?} and is at {said:?}"),
        ));
    }
    let log = log_of(sim, run, seed, "Tour", "b")?;
    let ends = each_make_ended_once(sim, seed, ("b", &log), b_booked)?;
    let said = heard(sim, seed, "b", &log)?;
    let as_wanted = ends[..2] == [MessageEnded::Applied, MessageEnded::Applied] && says_it_was_there(&ends[2]);
    if !as_wanted || said != ["Made", "Made", "Made"] {
        return Err(stopped(
            sim,
            seed,
            format!(
                "tour b heard {ends:?} and is at {said:?}: its ticket and pass are made, and its venue was there, which it hears said and goes on from by its applied path"
            ),
        ));
    }
    let log = log_of(sim, run, seed, "Tour", "c")?;
    let ends = each_make_ended_once(sim, seed, ("c", &log), c_booked)?;
    let said = heard(sim, seed, "c", &log)?;
    let taken = MessageEnded::Refused {
        reason: RefusedFor::RecordExists,
    };
    let as_wanted = ends[..2] == [taken.clone(), taken] && says_it_was_there(&ends[2]);
    if !as_wanted || said != ["Turned", "Turned", "Made"] {
        return Err(stopped(
            sim,
            seed,
            format!(
                "tour c heard {ends:?} and is at {said:?}: its plain makes reached ids its types hold already, so each is refused as held, and its venue was there"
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
