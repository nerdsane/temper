//! covers = ["S-DOOR-08"]
//! route = "dst"
//!
//! A TLS handshake that never finishes made no connection, as the real client says: a far side that closes after
//! the client's hello ends the call as not connected and closed, and one that never answers it ends the call as not
//! connected and timed out once the step's time has passed on the run's clock. Neither gets a reply, and the far side
//! hears no request, since nothing was sent over a connection that never was. The seed cuts some handshakes of its
//! own here, among calls to a far side with a good certificate, and each of those calls ends the same way. Over a run
//! some must come, or nothing was tested.
use super::world::{Going, Run, SECURE_ADDRESS, holds, name};
use crate::Ending;
use temper_egress::client::{ClientError, Method};
use temper_egress::door::{EffectDescriptor, Outcome};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_sim::outside::Cut;

/// The seed cuts one handshake in many, and a run goes on until it has seen this many or gives up.
const SEEDED_CUTS: u64 = 1;
const MOST_CALLS: usize = 2_000;
/// How many times a scripted cut's call is asked before the run gives up on reaching its handshake.
const MOST_TRIES: usize = 50;

/// What a network's error says of itself, as the client hands it on. The scenarios name no type of the I/O boundary's
/// own (`temper_io::net`), so it is read as it writes itself.
fn says(error: &impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

/// How a call ended, what the far side heard of it, how long it took on the run's clock, and how many handshakes were
/// cut while it ran.
struct Ended {
    outcome: Outcome,
    heard: usize,
    took: u64,
    cut: u64,
}

fn call(run: &mut Run) -> Going<Option<Ended>> {
    let destination = name("secure");
    let descriptor = EffectDescriptor {
        destination: &destination,
        method: Method::Get,
        path_and_query: "x",
        headers: &[],
        body: b"",
    };
    let (heard_before, cut_before) = (run.outside.heard().len(), run.outside.handshakes_cut());
    let began = run.sim.world().elapsed_ms();
    let task = run.door.call(&descriptor);
    let Some(outcome) = run.sim.run_task(task, &mut run.checks)? else {
        return Ok(None);
    };
    Ok(Some(Ended {
        outcome,
        heard: run.outside.heard().len() - heard_before,
        took: run.sim.world().elapsed_ms().saturating_sub(began),
        cut: run.outside.handshakes_cut() - cut_before,
    }))
}

/// A call whose handshake was cut made no connection: not connected, closed or timed out, and nothing heard.
fn no_connection(ended: &Ended, how: &str) -> Going<()> {
    holds(ended.heard == 0, || {
        format!("a call whose handshake {how} was heard {} times", ended.heard)
    })?;
    match &ended.outcome {
        Outcome::Failed(ClientError::NotConnected(error)) if matches!(says(error).as_str(), "Closed" | "TimedOut") => {
            Ok(())
        }
        other => Err(format!("a call whose handshake {how} ended {}", ending(other)).into()),
    }
}

/// How a call ended, in words, since an ending does not print itself.
fn ending(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Answered(reply) => format!("answered {}", reply.status),
        Outcome::Refused(_) => "refused by the door".to_owned(),
        Outcome::Failed(error) => format!("failed, {error:?}"),
        Outcome::Unknown(error) => format!("unknown, {error:?}"),
    }
}

fn script(run: &mut Run) -> Going<()> {
    let within = DESTINATION_DEADLINE_CEILING.value().0;
    let mut seeded = 0_u64;
    for _ in 0..MOST_CALLS {
        if seeded >= SEEDED_CUTS {
            break;
        }
        let Some(ended) = call(run)? else {
            continue;
        };
        if ended.cut > 0 {
            seeded += 1;
            no_connection(&ended, "the seed cut")?;
        }
    }
    holds(seeded >= SEEDED_CUTS, || {
        format!("over {MOST_CALLS} calls the seed cut {seeded} handshakes: nothing tested")
    })?;

    run.outside.cuts(SECURE_ADDRESS, Cut::Closes);
    let mut closed = false;
    for _ in 0..MOST_TRIES {
        let Some(ended) = call(run)? else {
            continue;
        };
        no_connection(&ended, "its far side closed")?;
        if ended.cut > 0
            && matches!(&ended.outcome, Outcome::Failed(ClientError::NotConnected(error)) if says(error) == "Closed")
        {
            closed = true;
            break;
        }
    }
    holds(closed, || {
        format!("over {MOST_TRIES} calls none reached a handshake its far side closed")
    })?;

    stalled(run, within)?;
    a_refusal_in_a_log(run)
}

/// A far side that never answers the client's hello ends the call as not connected and timed out, once the step's time
/// has passed on the run's clock.
fn stalled(run: &mut Run, within: u64) -> Going<()> {
    run.outside.cuts(SECURE_ADDRESS, Cut::Stalls);
    for _ in 0..MOST_TRIES {
        let Some(ended) = call(run)? else {
            continue;
        };
        no_connection(&ended, "its far side never answered")?;
        if ended.cut > 0
            && matches!(&ended.outcome, Outcome::Failed(ClientError::NotConnected(error)) if says(error) == "TimedOut")
        {
            return holds(ended.took >= within, || {
                format!(
                    "a handshake its far side never answered timed out after {} ms on the run's clock, of the {within} ms it was given",
                    ended.took
                )
            });
        }
    }
    Err(format!("over {MOST_TRIES} calls none reached a handshake its far side never answered").into())
}

/// Every run must get a refusal into a log, as every door scenario's does.
fn a_refusal_in_a_log(run: &mut Run) -> Going<()> {
    let refused = run.get("nothing_declares_this", "x")?;
    holds(refused.refused().is_some(), || {
        format!("a name no bundle declares was {}", refused.said())
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = Run::start(seed);
    let went = script(&mut run);
    run.finish(went)
}
