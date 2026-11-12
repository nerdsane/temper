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
//!
//! The script and the workload ask each order as a node's door asks it, by its type and id, and each log is read under
//! the name the door gives its actor. So a log's moves are on the record whose type and id the door named it for.
use super::fires::{Firing, Heard, Hearing, app, ask, script_then_faults, stopped, until_fires};
use super::orders::{
    LogRule, LogView, PAST_ANY_LEASE_MS, SHIPMENT, Watching, Workload, body_of, move_of, name, under_faults,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::Cause;
use temper_ir::schema::ServerValues;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, RefusedFor, WrittenRecord};
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const ORDER: &str = "held";
const INHERITED: &str = "inherited";
const ORDERS: [&str; 3] = ["j0", "j1", "j2"];
const ACTIONS: [&str; 7] = ["Wait", "Hold", "Release", "Touch", "Reopen", "FinishLapse", "Remind"];
/// How long before a fire the script moves the order again, so what the fire copies is that move's.
const BEFORE_IT_FIRES_MS: u64 = 500;

/// The actor a node's door names for the record of this type and id, `<Set>-<id>`: the one it asks, and the one every
/// message to that record reaches.
fn at_the_door(record: &str, id: &str) -> String {
    name_at_the_door(&name(record), id)
}

/// An order's request as a node's door asks it, of the actor the door names for that order.
fn asked_at_the_door(request: &MoveRequest) -> Request {
    Request {
        actor: at_the_door("Order", request.record.as_str()),
        body: body_of(request),
    }
}

/// The record each actor this run asks or tells is the door's name for: every order the script and the workload move,
/// and the shipment a fire tells.
fn records_at_the_door() -> BTreeMap<String, OpaqueId> {
    let orders = [ORDER, INHERITED].into_iter().chain(ORDERS).map(|id| ("Order", id));
    let every = orders.chain([("Shipment", SHIPMENT)]);
    every
        .map(|(record, id)| (at_the_door(record, id), OpaqueId::new(id.to_owned())))
        .collect()
}

/// This move of a script on this order commits, asked on this node of the actor the door names for it, and its
/// position comes back.
fn commits_at_the_door(
    sim: &mut Sim<Firing>,
    checks: &mut Checks,
    seed: u64,
    node: u64,
    (action, order, key): (&str, &str, &str),
) -> Result<u64, Failure> {
    let actor = at_the_door("Order", order);
    let reply = ask(
        sim,
        checks,
        seed,
        (node, &actor),
        &body_of(&move_of(action, order, key)),
    )?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { position }) => Ok(position),
        other => Err(stopped(
            sim,
            seed,
            format!("{action} on {actor} did not commit: it answered {other:?}"),
        )),
    }
}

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

/// The record type of this app's one action of this name, as a commit names its action by its name alone.
fn set_of(app: &App, action: &Name) -> Option<Name> {
    app.actions
        .iter()
        .find(|one| one.name == *action)
        .map(|one| one.record.clone())
}

#[derive(Debug)]
struct FireCheckedAtItsPosition {
    table: TransitionTable,
    work: Workload,
    heard: Heard,
    /// The fires judged, by actor and position, each true if it happened.
    judged: BTreeMap<(String, u64), bool>,
    /// The record each actor here is named for at the door.
    records: BTreeMap<String, OpaqueId>,
}

impl FireCheckedAtItsPosition {
    fn new() -> Self {
        Self {
            table: TransitionTable::new(app()),
            work: Workload::default(),
            heard: Heard::default(),
            judged: BTreeMap::new(),
            records: records_at_the_door(),
        }
    }

    /// The one step for this commit, on the records the log held before it.
    fn judge(&self, actor: &str, before: &ActorRecords, commit: &CommitRecord, cause: Cause) -> Result<(), String> {
        let set = set_of(self.table.app(), &commit.action);
        let Some(declared) = set.and_then(|set| self.table.app().action(&set, &commit.action)) else {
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
        let Some(record) = self.records.get(actor) else {
            return Err(format!("no record this run asks or tells is named {actor} at the door"));
        };
        let one = Move {
            set: declared.record.clone(),
            action: commit.action.clone(),
            record: record.clone(),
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
        Some(asked_at_the_door(&self.work.draw(rng, &ACTIONS, &ORDERS)))
    }
}

type Checks = Watching<FireCheckedAtItsPosition>;

fn script(sim: &mut Sim<Firing>, checks: &mut Checks, seed: u64) -> Result<(), Failure> {
    // The fire copies a field the row just before it changed.
    commits_at_the_door(sim, checks, seed, 1, ("Wait", ORDER, "held-1"))?;
    sim.pass(BEFORE_IT_FIRES_MS, &[1, 2, 3], checks)?;
    commits_at_the_door(sim, checks, seed, 1, ("Touch", ORDER, "held-2"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 1)?;

    // Only the row just before it refuses the next fire: the row before that still lets it through.
    commits_at_the_door(sim, checks, seed, 1, ("Reopen", ORDER, "held-3"))?;
    until_fires(sim, checks, seed, &[1, 2, 3], 2)?;

    // The next holder fires what the last one armed, on what it inherited.
    commits_at_the_door(sim, checks, seed, 1, ("Wait", INHERITED, "inherited-1"))?;
    sim.pass(BEFORE_IT_FIRES_MS, &[1, 2, 3], checks)?;
    commits_at_the_door(sim, checks, seed, 1, ("Touch", INHERITED, "inherited-2"))?;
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
