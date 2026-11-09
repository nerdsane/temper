//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! A storage failure is no outcome (L2-076), and a follow-on is never left pending forever or dropped. Here a commit's
//! intent fails inside the real commit on every run, as a failed disk would, until the host has spent every retry it
//! gives the actor's work timer. Nothing commits for that, and a give-up of the timer behind pending work is not the end
//! of the work: once its record can take it, the intent runs, once, under the key and the cause its commit stored.
use super::messages_land_in_their_senders_log_order::{Relay, moved, stopped};
use super::parcels::{NODES, WATCHED_MS, Watching, actions_of, no_faults};
use crate::Ending;
use temper_ir::kinds::principal::Cause;
use temper_ir::limits::TIMER_DELIVERY_RETRIES;
use temper_kernel::commit::{CommitCause, CommitRecord};
use temper_sim::{Failure, Sim};

const SINK: &str = "k-held";
/// Long past the host's retries of a run that fails, 2 s doubling to 2 minutes.
const PAST_THE_RETRIES_MS: u64 = 10 * 60_000;

fn carried(log: &[CommitRecord]) -> Vec<&CommitRecord> {
    let by_intent = |commit: &&CommitRecord| commit.cause == CommitCause::Move(Cause::IntentDelivery);
    log.iter().filter(by_intent).collect()
}

fn script(sim: &mut Sim<Relay>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, SINK, "Stick")?;
    let before = checks.runs.get(SINK).copied().unwrap_or(0);
    let held = moved(sim, checks, seed, SINK, "Hold")?;
    sim.pass(PAST_THE_RETRIES_MS, &NODES, checks)?;

    let runs = checks.runs.get(SINK).copied().unwrap_or(0).saturating_sub(before);
    if runs <= TIMER_DELIVERY_RETRIES.value().0 {
        return Err(stopped(
            sim,
            seed,
            format!("{SINK} left an intent that can't run, and in {PAST_THE_RETRIES_MS} ms {runs} runs tried it"),
        ));
    }
    if !carried(checks.seen(SINK)).is_empty() {
        return Err(stopped(
            sim,
            seed,
            format!(
                "every run of {SINK}'s intent failed and committed nothing, and its log holds {:?}",
                actions_of(checks.seen(SINK))
            ),
        ));
    }

    moved(sim, checks, seed, SINK, "Free")?;
    sim.pass(WATCHED_MS, &NODES, checks)?;
    let log = checks.seen(SINK);
    let moves = carried(log);
    let [one] = moves[..] else {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{SINK}'s record can take its intent now, and {} moves carried it: {:?}",
                moves.len(),
                actions_of(log)
            ),
        ));
    };
    let sent = log.iter().find(|commit| commit.position == held);
    let key = sent.and_then(|commit| commit.follow_on_keys.first());
    if one.caused_by != Some(held) || one.refused.is_some() || key != Some(&one.key) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{SINK}'s intent from {held} moved caused by {:?}, refused for {:?}, under the key {:?}",
                one.caused_by, one.refused, one.key
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watching::default();
    let mut sim = match Sim::<Relay>::start(seed, no_faults(), &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut checks, seed) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
