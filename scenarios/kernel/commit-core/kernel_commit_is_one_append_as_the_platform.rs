//! covers = ["S-COMMIT-01"]
//! route = "dst"
//!
//! A commit the kernel makes on its own is one append too, to the one log it writes, acting as the platform
//! principal with its cause: here a kernel bookkeeping commit, whose cause is the causing move or the
//! period. The script asks an actor with records and an actor with none. On every view of every log, each
//! such commit runs as the platform and for no person, keeps a key no caller can send, writes no record of
//! the app and is in the log no more times than runs of it began.
use super::orders::{
    LogRule, LogView, Orders, PAST_ANY_LEASE_MS, Watching, Workload, applied, ask, body_of, log_on, move_of,
    request_of, script_then_faults, stopped, under_faults, written_names,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::{CommitCause, CommitKey, KernelCause, KernelMove};
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};

const ORDERS: [&str; 2] = ["k0", "k1"];
const ACTIONS: [&str; 2] = ["Open", "Touch"];
const ORDER: &str = "booked";
/// An actor with no records of the app, such as a control actor between its deploys.
const BOOKKEEPER: &str = "bookkeeper";

#[derive(Debug, Default)]
struct OneAppendAsThePlatform {
    work: Workload,
    next_period: u64,
    /// How many runs of each kernel move have begun, by its cause.
    runs: BTreeMap<KernelCause, u64>,
    /// How many kernel commits have been read, whole.
    read: u64,
}

impl LogRule for OneAppendAsThePlatform {
    fn heard(&mut self, event: &Event) {
        if let Event::Started { body, .. } = event
            && let Ok(asked) = KernelMove::from_bytes(body)
        {
            *self.runs.entry(asked.cause).or_default() += 1;
        }
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut per_cause: BTreeMap<KernelCause, u64> = BTreeMap::new();
        for commit in &view.commits {
            let CommitCause::Kernel(cause) = commit.cause else {
                continue;
            };
            let here = format!(
                "{} on node {}, the kernel's commit at position {}",
                view.actor, view.node, commit.position
            );
            let count = per_cause.entry(cause).or_default();
            *count += 1;
            let runs = self.runs.get(&cause).copied().unwrap_or(0);
            if *count > runs {
                return Err(format!(
                    "{here}: its cause {cause:?} is in {count} commits, and {runs} runs began"
                ));
            }
            if commit.principal.kind() != CallerKind::Platform || commit.principal.acting_for().is_some() {
                return Err(format!(
                    "{here}: it ran as {:?}, and not as the platform",
                    commit.principal
                ));
            }
            if !matches!(&commit.key, CommitKey::Kernel(digest) if !digest.is_empty()) {
                return Err(format!(
                    "{here}: it keeps the key {:?}, and not a digest of its cause",
                    commit.key
                ));
            }
            if !commit.written.is_empty() {
                return Err(format!(
                    "{here}: a bookkeeping commit wrote records of the app: {:?}",
                    written_names(commit)
                ));
            }
            self.read += 1;
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if rng.choose(3) == 0 {
            self.next_period += 1;
            let asked = KernelMove {
                cause: KernelCause::Period {
                    period: self.next_period,
                },
            };
            let actor = [ORDER, BOOKKEEPER, ORDERS[0], ORDERS[1]][rng.choose(4)];
            return Some(Request {
                actor: actor.to_owned(),
                body: asked.to_bytes(),
            });
        }
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

/// A kernel move commits at the position next in this actor's log, on this node, and nowhere else.
fn books(
    sim: &mut Sim<Orders>,
    checks: &mut Watching<OneAppendAsThePlatform>,
    seed: u64,
    (node, actor): (u64, &str),
    cause: KernelCause,
) -> Result<(), Failure> {
    let others = [ORDER, BOOKKEEPER].map(|other| (other, log_on(sim, seed, node, other).map(|log| log.len()).ok()));
    let read_before = checks.rule.read;
    let reply = ask(sim, checks, seed, (node, actor), &KernelMove { cause }.to_bytes())?;
    let position = applied(sim, seed, "a commit the kernel makes on its own", &reply)?;
    let log = log_on(sim, seed, node, actor)?;
    let last = log.last().map(|commit| (commit.position, commit.cause));
    if last != Some((position, CommitCause::Kernel(cause))) {
        return Err(stopped(
            sim,
            seed,
            format!("the kernel's commit answered position {position} and {actor}'s log ends at {last:?}"),
        ));
    }
    if checks.rule.read == read_before {
        return Err(stopped(
            sim,
            seed,
            "no view of the log read the kernel's commit".to_owned(),
        ));
    }
    for (other, before) in others.into_iter().filter(|(other, _)| *other != actor) {
        let after = log_on(sim, seed, node, other).map(|log| log.len()).ok();
        if after != before {
            return Err(stopped(
                sim,
                seed,
                format!("the kernel's commit on {actor} took {other}'s log from {before:?} to {after:?} commits"),
            ));
        }
    }
    Ok(())
}

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<OneAppendAsThePlatform>, seed: u64) -> Result<(), Failure> {
    let reply = ask(
        sim,
        checks,
        seed,
        (1, ORDER),
        &body_of(&move_of("Open", ORDER, "booked-1")),
    )?;
    let opened = applied(sim, seed, "a first move", &reply)?;
    books(sim, checks, seed, (1, ORDER), KernelCause::Move { position: opened })?;
    books(
        sim,
        checks,
        seed,
        (1, BOOKKEEPER),
        KernelCause::Period { period: 1_000 },
    )?;
    books(sim, checks, seed, (1, ORDER), KernelCause::Period { period: 1_001 })?;
    let reply = ask(
        sim,
        checks,
        seed,
        (1, ORDER),
        &body_of(&move_of("Touch", ORDER, "booked-2")),
    )?;
    applied(sim, seed, "a move after the kernel's commits", &reply)?;

    sim.apply(Step::Crash(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    books(sim, checks, seed, (2, ORDER), KernelCause::Period { period: 1_002 })?;
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), OneAppendAsThePlatform::default(), script)
}
