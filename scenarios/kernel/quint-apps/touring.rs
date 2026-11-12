//! What the scripts over the tours sample ask and read: a tour planned and booked as the door names it, a request that
//! brings a record's actor up and writes nothing, and what the log of a record a make made must hold.
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Int, Value};
use temper_kernel::commit::{CommitRecord, MessageEnded, RefusedFor};
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Request, Sim};

use super::held_logs::{ends_of, held_log, name, up, wrote};
use super::running::{Run, ask, committed, stopped};
use super::table_workload::scripted_on;

/// Past a lease, a scan and many resends, with nothing asking.
pub const WATCHED_MS: u64 = 5 * 60_000;
/// What a booking makes: a ticket and a pass, and its venue if missing, in that order.
pub const MAKES: u64 = 3;

pub fn text(said: &str) -> Value {
    Value::Text(said.into())
}

pub fn int(n: i128) -> Value {
    Value::Int(Int::from_i128(n))
}

/// A status or another payload-free sum.
pub fn sum(variant: &str) -> Value {
    Value::Sum {
        variant: name(variant),
        payload: None,
    }
}

/// The actor the door names for this record.
pub fn actor(record: &str, id: &str) -> String {
    format!("{record}-{id}")
}

/// A tour planned with this code, venue and number of seats, under the tour's id.
pub fn plan(tour: &str, code: &str, venue: &str, seats: i128) -> Request {
    let input = vec![
        ("code".to_owned(), text(code)),
        ("venue".to_owned(), text(venue)),
        ("seats".to_owned(), int(seats)),
    ];
    scripted_on(
        &actor("Tour", tour),
        tour,
        "Tour",
        "plan",
        input,
        &format!("script-plan-{tour}"),
    )
}

/// The booking of this tour, under its one key.
pub fn book(tour: &str) -> Request {
    scripted_on(
        &actor("Tour", tour),
        tour,
        "Tour",
        "book",
        vec![],
        &format!("script-book-{tour}"),
    )
}

/// A tour planned and booked, each answered as applied, and where the booking committed.
pub fn planned_and_booked(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    (tour, code, venue, seats): (&str, &str, &str, i128),
) -> Result<u64, Failure> {
    let reply = ask(sim, run, seed, &plan(tour, code, venue, seats))?;
    committed(sim, seed, "plan", &reply)?;
    let reply = ask(sim, run, seed, &book(tour))?;
    committed(sim, seed, "book", &reply)
}

/// A first move asked of a record that is there, which is refused and writes nothing, so the record's actor comes up.
pub fn wake(record: &str, id: &str) -> Request {
    let (action, input) = match record {
        "Ticket" => ("issue", vec![("tour", text(id)), ("seats", int(0))]),
        "Pass" => ("print_pass", vec![("tour", text(id))]),
        "Venue" => ("open_venue", vec![("by", text(id)), ("seats", int(0))]),
        _ => ("plan", vec![("code", text(id)), ("venue", text(id)), ("seats", int(0))]),
    };
    let input = input.into_iter().map(|(key, value)| (key.to_owned(), value)).collect();
    scripted_on(
        &actor(record, id),
        id,
        record,
        action,
        input,
        &format!("script-wake-{record}-{id}"),
    )
}

/// This record's log, from the node holding it now.
pub fn log_of(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    record: &str,
    id: &str,
) -> Result<Vec<CommitRecord>, Failure> {
    held_log(sim, run, seed, &actor(record, id), &wake(record, id))
}

/// What one commit is, for a failure to say: its position, its action, what it wrote and why it was refused.
pub type Shown = (u64, String, Vec<(String, String)>, Option<RefusedFor>);

/// What each commit of a log is, for a failure to say.
pub fn shown(log: &[CommitRecord]) -> Vec<Shown> {
    log.iter()
        .map(|commit| {
            let wrote = commit
                .written
                .iter()
                .map(|one| (one.record.as_str().to_owned(), one.id.as_str().to_owned()));
            (
                commit.position,
                commit.action.as_str().to_owned(),
                wrote.collect(),
                commit.refused.clone(),
            )
        })
        .collect()
}

/// Of a log, the commits that wrote a record.
pub fn writing(log: &[CommitRecord]) -> Vec<&CommitRecord> {
    log.iter().filter(|commit| !commit.written.is_empty()).collect()
}

/// Of a log, the commits of what a follow-on brought, a make's among them, and not of a request: the seed's workload may
/// move a made record later, by requests of its own.
pub fn not_requested(log: &[CommitRecord]) -> Vec<&CommitRecord> {
    log.iter()
        .filter(|commit| commit.cause.of_move() != Some(Cause::Request))
        .collect()
}

/// The commit that made this record: its log's first, of its type's first move, writing it and nothing else, holding
/// these fields, and the one commit no request made that writes anything.
pub fn made_once<'a>(
    sim: &Sim<ServedMachine>,
    seed: u64,
    log: &'a [CommitRecord],
    (record, id, action): (&str, &str, &str),
    fields: &[(&str, Value)],
) -> Result<&'a CommitRecord, Failure> {
    let by_makes = not_requested(log);
    let wrote_it: Vec<&&CommitRecord> = by_makes.iter().filter(|commit| !commit.written.is_empty()).collect();
    let first = log
        .first()
        .filter(|first| first.cause.of_move() != Some(Cause::Request));
    let Some(made) = first.filter(|_| wrote_it.len() == 1) else {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} was made by one make, and {} commits of its log no request made write it: {:?}",
                actor(record, id),
                wrote_it.len(),
                shown(log)
            ),
        ));
    };
    let alone = made.written.len() == 1 && wrote(made, record, id).is_some();
    if made.action.as_str() != action || !alone || made.refused.is_some() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{}'s first commit is {:?}, and a make lands as {action} writing that record alone",
                actor(record, id),
                shown(std::slice::from_ref(made))
            ),
        ));
    }
    let held = &made.written[0].fields;
    for (field, wanted) in fields {
        let found = held.get(&name(field));
        if found != Some(wanted) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{} was made with {field} {found:?}, and its make gave {wanted:?}",
                    actor(record, id)
                ),
            ));
        }
    }
    Ok(made)
}

/// How each make of the booking at this position ended, as the tour's log journals it: one end each, for every make the
/// booking holds.
pub fn each_make_ended_once(
    sim: &Sim<ServedMachine>,
    seed: u64,
    (tour, log): (&str, &[CommitRecord]),
    booked_at: u64,
) -> Result<Vec<MessageEnded>, Failure> {
    let Some(booking) = log.iter().find(|commit| commit.position == booked_at) else {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{}'s log holds nothing at {booked_at}, where book was answered",
                actor("Tour", tour)
            ),
        ));
    };
    if booking.action.as_str() != "book" || booking.follow_ons.len() as u64 != MAKES {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{} at {booked_at} holds {} with {} follow-ons, and a booking makes {MAKES} records",
                actor("Tour", tour),
                booking.action.as_str(),
                booking.follow_ons.len()
            ),
        ));
    }
    let ends = ends_of(log, booked_at);
    let mut each = Vec::new();
    for step in 0..MAKES {
        match ends.get(&step).map(Vec::as_slice) {
            Some([one]) => each.push(one.clone()),
            heard => {
                return Err(stopped(
                    sim,
                    seed,
                    format!(
                        "{}'s make at step {step} of its booking is journaled {heard:?}, and every message ends once in its sender's log",
                        actor("Tour", tour)
                    ),
                ));
            }
        }
    }
    Ok(each)
}

/// The seed's workload under its faults, then the clients finish and settle, the faults end, and time passes until every
/// message has ended.
pub fn faults_then_quiet(sim: &mut Sim<ServedMachine>, run: &mut Run) -> Result<(), Failure> {
    sim.run(run)?;
    run.finish();
    sim.run(run)?;
    sim.quiet(run)?;
    let nodes = up(sim);
    sim.pass(WATCHED_MS, &nodes, run)
}
