//! covers = ["S-LOG-01"]
//! route = "dst"
//!
//! A timer's fire is a move, so it was checked against its actor's state at the exact position it extends, and
//! never on anything older (L2-064, #150). On every view of every log, this folds the rows before each commit of a
//! fire or a request and runs the one step for it on exactly that, at its commit time, as the principal it holds.
//! A commit that happened must be what the step makes there, its writes and follow-ons alike, and a fire the
//! action refused must be refused there, for the same reason. A fire decided on another state is one that wrote
//! something else, or happened where the step refuses it, or the other way round.
//!
//! The script has a fire read a field the last row changed, and a fire refused only by the status the last row
//! left, and has the next holder decide on what it inherits.
use super::fires::{Firing, Heard, Hearing, app, commits, script_then_faults, stopped, until_fires};
use super::orders::{LogRule, LogView, PAST_ANY_LEASE_MS, Watching, Workload, request_of, under_faults};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::principal::Cause;
use temper_ir::schema::ServerValues;
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::commit::{CommitRecord, RefusedFor, WrittenRecord};
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const ORDER: &str = "held";
const INHERITED: &str = "inherited";
const ORDERS: [&str; 3] = ["j0", "j1", "j2"];
const ACTIONS: [&str; 7] = ["Wait", "Hold", "Release", "Touch", "Reopen", "FinishLapse", "Remind"];
/// How long before a fire the script moves the order again, so what the fire copies is that move's.
const BEFORE_IT_FIRES_MS: u64 = 500;

/// What a move left, as a commit would hold it.
fn what_it_wrote(moved: &Moved) -> Vec<WrittenRecord> {
    let each = moved.written().iter().filter_map(|(record, id)| {
        let Value::Id { id, .. } = id else {
            return None;
        };
        let fields = moved.next_records().record(record, id)?;
        Some(WrittenRecord {
            record: record.clone(),
            id: id.clone(),
            fields: fields.clone(),
        })
    });
    each.collect()
}

#[derive(Debug)]
struct FireCheckedAtItsPosition {
    table: TransitionTable,
    work: Workload,
    heard: Heard,
    /// The fires judged, by actor and position, each true if it happened.
    judged: BTreeMap<(String, u64), bool>,
}

impl FireCheckedAtItsPosition {
    fn new() -> Self {
        Self {
            table: TransitionTable::new(app()),
            work: Workload::default(),
            heard: Heard::default(),
            judged: BTreeMap::new(),
        }
    }

    /// The one step for this commit, on the records the log held before it.
    fn judge(&self, actor: &str, before: &ActorRecords, commit: &CommitRecord, cause: Cause) -> Result<(), String> {
        let Some(declared) = self.table.app().action(&commit.action) else {
            return Err("its action is not this app's".to_owned());
        };
        let server = ServerValues {
            principal: commit.principal.clone(),
            commit_time: commit.commit_time.clone(),
            stored_bytes: None,
        };
        let input = declared
            .input
            .check_request(&[], &server)
            .map_err(|why| format!("its input is refused at the position it fills: {why:?}"))?;
        let one = Move {
            action: commit.action.clone(),
            record: OpaqueId::new(actor.to_owned()),
            input,
            now: commit.commit_time.clone(),
            principal: commit.principal.clone(),
            cause,
        };
        match (step(&self.table, before, &one), &commit.refused) {
            (StepOutcome::Applied(moved), None) => {
                let wrote = what_it_wrote(&moved);
                if wrote != commit.written {
                    return Err(format!(
                        "on the state at the position it fills it writes {wrote:?}, and its commit holds {:?}",
                        commit.written
                    ));
                }
                if moved.follow_ons() != commit.follow_ons.as_slice() {
                    return Err(format!(
                        "on the state at the position it fills it plans {:?}, and its commit holds {:?}",
                        moved.follow_ons(),
                        commit.follow_ons
                    ));
                }
                Ok(())
            }
            (StepOutcome::Refused(refused), Some(reason)) => {
                let there = RefusedFor::from(refused.refusal);
                if there == *reason {
                    return Ok(());
                }
                Err(format!(
                    "the step refuses it at the position it fills for {there:?}, and its commit says {reason:?}"
                ))
            }
            (StepOutcome::Applied(moved), Some(reason)) => Err(format!(
                "the step makes it at the position it fills and writes {:?}, and its commit says refused for {reason:?}",
                what_it_wrote(&moved)
            )),
            (StepOutcome::Refused(refused), None) => Err(format!(
                "the step refuses it at the position it fills for {:?}, and its commit holds it as made",
                refused.refusal
            )),
        }
    }
}

impl Hearing for FireCheckedAtItsPosition {
    fn ears(&mut self) -> &mut Heard {
        &mut self.heard
    }
}

impl LogRule for FireCheckedAtItsPosition {
    fn heard(&mut self, event: &Event) {
        self.heard.event(event);
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        self.heard.read(view);
        let mut records = ActorRecords::new();
        for commit in &view.commits {
            if let Some(cause) = commit.cause.of_move() {
                self.judge(&view.actor, &records, commit, cause).map_err(|why| {
                    format!(
                        "{} on node {}, {} at position {}: {why}",
                        view.actor,
                        view.node,
                        commit.action.as_str(),
                        commit.position
                    )
                })?;
                if cause == Cause::TimerFire {
                    let at = (view.actor.clone(), commit.position);
                    self.judged.insert(at, commit.refused.is_none());
                }
            }
            for written in &commit.written {
                records = records.with_stored(&written.record, &written.id, written.fields.clone());
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(request_of(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

type Checks = Watching<FireCheckedAtItsPosition>;

fn script(sim: &mut Sim<Firing>, checks: &mut Checks, seed: u64) -> Result<(), Failure> {
    // The fire copies a field the row just before it changed.
    commits(sim, checks, seed, 1, ("Wait", ORDER, "held-1"))?;
    sim.pass(BEFORE_IT_FIRES_MS, &[1, 2, 3], checks)?;
    commits(sim, checks, seed, 1, ("Touch", ORDER, "held-2"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 1)?;

    // Only the row just before it refuses the next fire: the row before that still lets it through.
    commits(sim, checks, seed, 1, ("Reopen", ORDER, "held-3"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 2)?;

    // The next holder fires what the last one armed, on what it inherited.
    commits(sim, checks, seed, 1, ("Wait", INHERITED, "inherited-1"))?;
    sim.pass(BEFORE_IT_FIRES_MS, &[1, 2, 3], checks)?;
    commits(sim, checks, seed, 1, ("Touch", INHERITED, "inherited-2"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 3)?;
    sim.apply(Step::Crash(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], checks)?;
    until_fires(sim, checks, seed, &[2, 3], 4)?;

    let happened = checks.rule.judged.values().filter(|happened| **happened).count();
    if happened != 3 || checks.rule.judged.len() != 4 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "three fires should have happened and one been refused, each judged at its position: {:?}",
                checks.rule.judged
            ),
        ));
    }
    sim.apply(Step::Boot(1), checks)
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, under_faults(), FireCheckedAtItsPosition::new(), script)
}
