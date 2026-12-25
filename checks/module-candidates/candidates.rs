//! `checks/49-module-candidates` (S-MODULE-06's reading on the kernel machine, decision 191 (g)): each outcome of a
//! module call names an ordered list of candidate moves, and the first whose guard holds over the result is taken.
//!
//! The fixture's app goes through the one generator and the one loader, and runs on the kernel machine under the one
//! Cedar authorizer, one machine per actor. Each record's first move asks the module; the module's answer is handed to its
//! actor as the node-local task that ran it hands it (`EffectAsk::ModuleEnded`), and what that answer came to is read
//! from the commit it left:
//! - a Job's answer that worked takes `done`, and one that did not takes `failed`, the second candidate, whose guard
//!   holds where the first's does not;
//! - a Probe's first candidate, `forbidden`, has a guard that holds, and no statement permits it: the outcome is refused
//!   and nothing moves, and its second candidate, `fallback`, is not taken in its place;
//! - a Picky's two candidates each want another answer: no guard holds, so the outcome is journaled refused and nothing
//!   moves;
//! - a Single names one move, as a one-move list reads: a failure its guard refuses moves nothing;
//! - a Late is cancelled before its answer comes: its first candidate, from the status that asked, does not hold, and its
//!   second, from Cancelled, is taken, the late outcome decided against the current state;
//! - a Shaped's first candidate takes a count the answer does not hold, so its second, which takes what it says, is taken.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Count, Milliseconds, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{AskedOfASet, CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::effects::EffectAsk;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::module_call::ModuleEnded;
use temper_kernel::policy::Authority;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
const MODULE: &str = "worker";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixed name is a name")
}

/// One actor's rows, and the clock's one reading: all of the seam a machine needs for this, and no behaviour.
#[derive(Default)]
struct Rows(BTreeMap<Vec<u8>, Vec<u8>>);

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.0.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.0.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.0.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.0.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

impl Rows {
    /// Every commit of this actor's log, in order.
    fn commits(&self) -> Result<Vec<CommitRecord>, String> {
        let rows = self.0.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
        rows.map(|(_, row)| CommitRecord::from_row(row).map_err(|why| format!("a row does not read: {why:?}")))
            .collect()
    }
}

/// What a record's call came to: every commit of its log after its first move's, each as its action and whether it was
/// refused, and the record's status as its log's last write left it.
#[derive(Debug)]
struct Came {
    after: Vec<(String, Option<RefusedFor>)>,
    status: String,
}

/// One move of one record, by ann, on the kernel machine under the one authorizer: where it was applied.
fn move_by_ann(
    (machine, rows): (&mut MoveMachine, &mut Rows),
    (set, id, action): (&str, &str, &str),
    input: Vec<(String, Value)>,
) -> Result<u64, String> {
    let request = MoveRequest {
        set: name(set),
        action: name(action),
        record: OpaqueId::new(id.to_string()),
        input,
        principal: Principal::verified(CallerKind::Person, OpaqueId::new("ann".to_string()), None),
        key: format!("candidates-{set}-{id}-{action}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    let asked = request.to_bytes().map_err(|why| format!("{set} {id}: {why:?}"))?;
    let body = AskedOfASet { set: name(set), asked }
        .to_bytes()
        .map_err(|why| format!("{set} {id}: {why:?}"))?;
    let reply = machine
        .handle(&body, rows)
        .map_err(|why| format!("{set} {id}'s {action}: the machine failed: {why:?}"))?;
    match MoveReply::from_bytes(&reply).map_err(|why| format!("{set} {id}: {why:?}"))? {
        MoveReply::Applied { position } => Ok(position),
        other => Err(format!("{set} {id}'s {action} was not applied: {other:?}")),
    }
}

/// One record's first move, by ann, on the kernel machine under the one authorizer, then each of these moves of ann's; then
/// the module's answer, as the task that ran it hands it to the actor.
fn ask_and_answer(app: &App, (set, id): (&str, &str), then: &[&str], answer: Value) -> Result<Came, String> {
    let serving = Serving {
        bundle: "candidates".to_string(),
        control_position: 1,
    };
    let authorizer = CedarAuthorizer::new(app, POLICY_WORK.value());
    let mut machine =
        MoveMachine::new(TransitionTable::new(app.clone()), serving).under_policy(Box::new(authorizer), Authority::default());
    let mut rows = Rows::default();
    let seven = vec![("n".to_string(), Value::Int(Int::from_i128(7)))];
    let position = move_by_ann((&mut machine, &mut rows), (set, id, "ask"), seven)?;
    let mut last = position;
    for action in then {
        last = move_by_ann((&mut machine, &mut rows), (set, id, action), Vec::new())?;
    }
    let row = rows
        .get(&log_key(position))
        .map_err(|why| format!("{why:?}"))?
        .ok_or_else(|| format!("{set} {id}'s ask applied at {position}, and no row is there"))?;
    let commit = CommitRecord::from_row(&row).map_err(|why| format!("{why:?}"))?;
    let Some(call) = commit.asked_modules.first() else {
        return Err(format!("{set} {id}'s ask asked no module"));
    };
    let ended = EffectAsk::ModuleEnded {
        key: call.key.clone(),
        module: name(MODULE),
        ended: ModuleEnded::Answered(Some(answer)),
        instructions: Count(1),
    };
    let bytes = ended.to_bytes().map_err(|why| format!("{why:?}"))?;
    machine
        .handle(&bytes, &mut rows)
        .map_err(|why| format!("{set} {id}'s answer: the machine failed: {why:?}"))?;
    let commits = rows.commits()?;
    let mut status = String::from("none");
    for one in &commits {
        for written in &one.written {
            if let Some(Value::Sum { variant, .. }) = written.fields.get(&name("phase")) {
                status = variant.as_str().to_string();
            }
        }
    }
    let after = commits
        .iter()
        .filter(|one| one.position > last)
        .map(|one| (one.action.as_str().to_string(), one.refused.clone()))
        .collect();
    Ok(Came { after, status })
}

fn result(ok: bool, said: &str) -> Value {
    let fields: BTreeMap<Name, Value> = [(name("ok"), Value::Bool(ok)), (name("said"), Value::Text(said.into()))].into();
    Value::Record(fields.into())
}

/// The answer took this one move, applied, and left the record in this status.
fn took(came: &Result<Came, String>, what: &str, action: &str, status: &str, broken: &mut Vec<String>) {
    match came {
        Ok(Came { after, status: left }) if after.as_slice() == [(action.to_string(), None)] && left == status => {}
        other => broken.push(format!("{what} should take {action} and leave {status}, and came to {other:?}")),
    }
}

/// The answer moved nothing: its one commit is a refusal of this move, for a reason `is_why` accepts, and the record is
/// still in this status.
fn moved_nothing(
    came: &Result<Came, String>,
    (what, action, status): (&str, &str, &str),
    is_why: impl Fn(&RefusedFor) -> bool,
    broken: &mut Vec<String>,
) {
    match came {
        Ok(Came { after, status: left })
            if left == status
                && matches!(after.as_slice(), [(taken, Some(why))] if taken == action && is_why(why)) => {}
        other => broken.push(format!("{what} should move nothing, its outcome refused as {action}, and came to {other:?}")),
    }
}

fn loaded(text: &str, worker: &str) -> Result<App, String> {
    let written = text.to_string();
    let files = [
        BundleFile {
            path: "candidates.qnt".to_string(),
            text: written,
        },
        BundleFile {
            path: "worker.rs".to_string(),
            text: worker.to_string(),
        },
    ];
    load(&files, &CEILINGS)
        .map(|admitted| admitted.ir)
        .map_err(|refusal| format!("{refusal:?}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(dir) = args.get(1) else {
        eprintln!("module-candidates: needs the fixture's directory");
        return ExitCode::from(2);
    };
    let (Ok(spec), Ok(worker)) = (
        fs::read_to_string(Path::new(dir).join("candidates.qnt")),
        fs::read_to_string(Path::new(dir).join("worker.rs")),
    ) else {
        eprintln!("module-candidates: the fixture is not there");
        return ExitCode::from(2);
    };
    let app = match loaded(&spec, &worker) {
        Ok(app) => app,
        Err(why) => {
            println!("module-candidates: the one loader refused the fixture, whose module call names a list of candidates: {why}");
            return ExitCode::FAILURE;
        }
    };
    let mut broken = Vec::new();
    let guard = |why: &RefusedFor| matches!(why, RefusedFor::Guard { .. });

    let worked = ask_and_answer(&app, ("Job", "worked"), &[], result(true, "fine"));
    took(&worked, "a Job's result that worked", "done", "Done", &mut broken);
    let did_not = ask_and_answer(&app, ("Job", "did-not"), &[], result(false, "it broke"));
    took(&did_not, "a Job's result that did not work", "failed", "Failed", &mut broken);
    let late = ask_and_answer(&app, ("Late", "cancelled"), &["cancel"], result(true, "late"));
    took(&late, "a Late's answer after it was cancelled", "finish_late", "FinishedLate", &mut broken);
    let shaped = ask_and_answer(&app, ("Shaped", "said"), &[], result(true, "words"));
    took(&shaped, "a Shaped's answer, which holds no count", "said_it", "Said", &mut broken);
    let probe = ask_and_answer(&app, ("Probe", "first"), &[], result(true, "any"));
    let policy = |why: &RefusedFor| matches!(why, RefusedFor::PolicyRefused);
    moved_nothing(&probe, ("a Probe's result, whose first candidate no statement permits", "forbidden", "Asked"), policy, &mut broken);
    let picky = ask_and_answer(&app, ("Picky", "neither"), &[], result(true, "c"));
    moved_nothing(&picky, ("a Picky's result that no candidate's guard takes", "take_b", "Asked"), guard, &mut broken);
    let single = ask_and_answer(&app, ("Single", "one"), &[], result(false, "it broke"));
    moved_nothing(&single, ("a Single's failure, under its one move", "done_only", "Asked"), guard, &mut broken);

    if broken.is_empty() {
        println!(
            "module-candidates: each outcome's first candidate whose guard holds is taken, a refused one is not passed over, and a result no guard takes moves nothing"
        );
        ExitCode::SUCCESS
    } else {
        for line in &broken {
            println!("module-candidates: {line}");
        }
        ExitCode::FAILURE
    }
}
