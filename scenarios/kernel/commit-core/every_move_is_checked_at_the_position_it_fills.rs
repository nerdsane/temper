//! covers = ["S-LOG-01"]
//! route = "dst"
//!
//! Every appended move was checked against its actor's state at the exact position it extends, and never on
//! anything older or held in memory (L2-064). On every view of every log, this folds the rows before each
//! commit of a request, runs the one step for that request on exactly that, and the step must apply and
//! leave what the commit wrote and planned. A move decided on another state is one the step refuses there,
//! or one that wrote something else. A log has one row per position from its first, so nothing was merged.
//! A record a new holder inherits in a restore stands as the log holds it, which this reads the same way.
//! The script moves a record's status on one holder and has the next holder decide on it.
//!
//! This is the production half of S-LOG-01's check: `checks/49-log-checked-at-its-position` runs it beside
//! the proof.
use super::orders::{
    LogRule, LogView, Orders, PAST_ANY_LEASE_MS, Watching, Workload, app, applied, ask, body_of, move_of, request_of,
    script_then_faults, stopped, under_faults,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_ir::kinds::principal::Cause;
use temper_ir::schema::ServerValues;
use temper_ir::values::Value;
use temper_kernel::commit::{CommitKey, CommitRecord, MoveReply, MoveRequest, WrittenRecord};
use temper_sim::{Event, Failure, Request, Schedule, Sim, Step};
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const ORDERS: [&str; 3] = ["q0", "q1", "q2"];
const ACTIONS: [&str; 10] = [
    "Open",
    "Wait",
    "Hold",
    "Release",
    "Touch",
    "Checked",
    "AddLines",
    "AddOverLine",
    "FinishLine",
    "Remind",
];
const ORDER: &str = "held";

#[derive(Debug)]
struct CheckedAtItsPosition {
    table: TransitionTable,
    work: Workload,
    /// Each request that began, by its key.
    began: BTreeMap<String, MoveRequest>,
    /// How many commits this has run the step for.
    judged: u64,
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

impl CheckedAtItsPosition {
    /// The one step for this commit's request, on the records the log held before it.
    fn judge(&mut self, before: &ActorRecords, commit: &CommitRecord) -> Result<(), String> {
        let CommitKey::Caller(key) = &commit.key else {
            return Err(format!("its request's commit keeps the key {:?}", commit.key));
        };
        let Some(request) = self.began.get(key) else {
            return Err(format!("its commit keeps the key {key:?}, and no such request began"));
        };
        let Some(declared) = self.table.app().action(&request.set, &commit.action) else {
            return Err("its action is not this app's".to_owned());
        };
        let server = ServerValues {
            principal: commit.principal.clone(),
            commit_time: commit.commit_time.clone(),
            stored_bytes: None,
        };
        let input = declared
            .input
            .check_request(&request.input, &server)
            .map_err(|why| format!("its input is refused at the position it fills: {why:?}"))?;
        let one = Move {
            set: declared.record.clone(),
            action: commit.action.clone(),
            record: request.record.clone(),
            input,
            now: commit.commit_time.clone(),
            principal: commit.principal.clone(),
            cause: Cause::Request,
        };
        let moved = match step(&self.table, before, &one) {
            StepOutcome::Applied(moved) => moved,
            StepOutcome::Refused(refused) => {
                return Err(format!(
                    "the step refuses it at the position it fills: {:?}",
                    refused.refusal
                ));
            }
        };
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
        self.judged += 1;
        Ok(())
    }
}

impl LogRule for CheckedAtItsPosition {
    fn heard(&mut self, event: &Event) {
        if let Event::Started { body, .. } = event
            && let Ok(request) = MoveRequest::from_bytes(body)
        {
            self.began.insert(request.key.clone(), request);
        }
    }
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        let mut records = ActorRecords::new();
        for (at, commit) in view.commits.iter().enumerate() {
            let here = || {
                format!(
                    "{} on node {}, {} at position {}",
                    view.actor,
                    view.node,
                    commit.action.as_str(),
                    commit.position
                )
            };
            if u64::try_from(at).ok() != Some(commit.position) {
                return Err(format!("{}: it is row {at} of the log", here()));
            }
            if commit.cause.of_move() == Some(Cause::Request) {
                self.judge(&records, commit)
                    .map_err(|why| format!("{}: {why}", here()))?;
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

fn script(sim: &mut Sim<Orders>, checks: &mut Watching<CheckedAtItsPosition>, seed: u64) -> Result<(), Failure> {
    let asked = |sim: &mut Sim<Orders>, checks: &mut Watching<CheckedAtItsPosition>, node, action, key| {
        let body = body_of(&move_of(action, ORDER, key));
        ask(sim, checks, seed, (node, ORDER), &body)
    };
    let refused = |sim: &Sim<Orders>, what: &str, reply: &[u8]| match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Refused { .. }) => Ok(()),
        other => Err(stopped(sim, seed, format!("{what} answered {other:?}"))),
    };
    let reply = asked(sim, checks, 1, "Open", "held-1")?;
    applied(sim, seed, "a first move", &reply)?;
    let reply = asked(sim, checks, 1, "Hold", "held-2")?;
    applied(sim, seed, "a move into the status its own move left", &reply)?;
    let reply = asked(sim, checks, 1, "Hold", "held-3")?;
    refused(sim, "a move from a status the last commit left behind", &reply)?;

    sim.apply(Step::Crash(1), &mut *checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[2, 3], &mut *checks)?;
    let reply = asked(sim, checks, 2, "Open", "held-4")?;
    refused(sim, "a first move on a record the last holder made", &reply)?;
    let reply = asked(sim, checks, 2, "Hold", "held-5")?;
    refused(sim, "a move from a status the last holder left behind", &reply)?;
    let reply = asked(sim, checks, 2, "Release", "held-6")?;
    applied(sim, seed, "a move from the status the last holder left", &reply)?;
    sim.apply(Step::Boot(1), &mut *checks)?;
    if checks.rule.judged == 0 {
        return Err(stopped(sim, seed, "no commit was judged at its position".to_owned()));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let rule = CheckedAtItsPosition {
        table: TransitionTable::new(app()),
        work: Workload::default(),
        began: BTreeMap::new(),
        judged: 0,
    };
    script_then_faults(seed, under_faults(), rule, script)
}
