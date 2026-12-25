//! `checks/49-messages-between-actors`, the program on the production machine (S-WORK-05): a move an intent ran that asks
//! another intent of its own record leaves that one to run after it, as the first did, through the one generator, the
//! one loader and the production machine, on `chain.qnt`, through a seam; and so does an intent that the path of a
//! message's unknown end asks, and an outside call that a move an intent ran asks keeps a wake-up while it waits. No app
//! the suite's storm installs asks an intent at all, so the storm reaches none of these. What this program stands in for is what a shell does: the rows behind
//! one actor's transactions, the wake-up its timers last heard, and the delivery of that wake-up when it comes due.
//!
//! The script builds this file against the crates and runs it. Exit 1 is a broken promise, and anything else that stops
//! it exits 2.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::limits::message_ends_unknown_after;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::{Planned, TransitionTable};
use with_authorizer::with_authorizer;

const CHAIN: &str = include_str!("chain.qnt");
/// The timer the machine sets to run its pending work, an intent among it.
const WAKE: &str = "kernel-wake";

/// What this could not do, which is no finding.
struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("the machine could not go on: {why:?}"))
    }
}

/// One actor's rows behind the transaction, and the wake-up its timers last heard set.
#[derive(Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    wake: Option<(u64, Vec<u8>)>,
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self
            .rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        if name == WAKE {
            self.wake = Some((deadline_ms, payload.to_vec()));
        }
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        if name == WAKE {
            self.wake = None;
        }
        Ok(())
    }
}

/// The record `c1`'s actor: the production machine serving the app, under the authorizer, and the seam it runs on.
struct Actor {
    machine: MoveMachine,
    seam: Seam,
    moves: usize,
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn loaded(text: &str) -> Result<App, Stopped> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "chain.qnt".to_string(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted =
        load(&files, &ceilings).map_err(|why| Stopped(format!("the one loader refused chain.qnt: {why:?}")))?;
    Ok(admitted.ir)
}

impl Actor {
    /// What this run wrote to the log, read as commits.
    fn commits_since(&self, before: &BTreeMap<Vec<u8>, Vec<u8>>) -> Result<Vec<CommitRecord>, Stopped> {
        let mut commits = Vec::new();
        for (key, row) in &self.seam.rows {
            if !before.contains_key(key) && key.starts_with(LOG_PREFIX) {
                commits.push(CommitRecord::from_row(row)?);
            }
        }
        Ok(commits)
    }

    /// One request of this move on `c1`, a second later, and what it committed.
    fn ask(&mut self, called: &str) -> Result<(MoveReply, Vec<CommitRecord>), Stopped> {
        self.ask_of("Chain", called, "c1", Vec::new())
    }

    /// One request of this move on this record, a second later, and what it committed.
    fn ask_of(
        &mut self,
        set: &str,
        called: &str,
        record: &str,
        input: Vec<(String, Value)>,
    ) -> Result<(MoveReply, Vec<CommitRecord>), Stopped> {
        self.seam.now_ms += 1_000;
        self.moves += 1;
        let before = self.seam.rows.clone();
        let person = OpaqueId::new("person".to_string());
        let request = MoveRequest {
            set: name(set)?,
            action: name(called)?,
            record: OpaqueId::new(record.to_string()),
            input,
            principal: Principal::verified(CallerKind::Person, person.clone(), Some(person)),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let reply = MoveReply::from_bytes(&self.machine.handle(&request.to_bytes()?, &mut self.seam)?)?;
        Ok((reply, self.commits_since(&before)?))
    }

    /// The wake-up the machine last set, delivered at its deadline as the runtime delivers one, and what it committed;
    /// none if no wake-up is set.
    fn wake(&mut self) -> Result<Option<Vec<CommitRecord>>, Stopped> {
        let Some((deadline_ms, payload)) = self.seam.wake.take() else {
            return Ok(None);
        };
        self.seam.now_ms = self.seam.now_ms.max(deadline_ms);
        let before = self.seam.rows.clone();
        let due = DueTimer {
            name: WAKE.to_string(),
            deadline_ms,
            attempt: 0,
            payload,
        };
        self.machine.on_timer(&due, &mut self.seam)?;
        Ok(Some(self.commits_since(&before)?))
    }
}

/// Whether these commits hold an applied commit of this action, and the intents it asks, by their actions.
fn applied(commits: &[CommitRecord], action: &str) -> Option<Vec<String>> {
    let commit = commits
        .iter()
        .find(|one| one.action.as_str() == action && one.refused.is_none())?;
    let intents = commit.follow_ons.iter().filter_map(|one| match one {
        Planned::Intent { action, .. } => Some(action.as_str().to_string()),
        _ => None,
    });
    Some(intents.collect())
}

/// The production machine for one actor of the app, under the authorizer, at the seam's start.
fn actor_of(app: &App) -> Actor {
    let serving = Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    };
    Actor {
        machine: with_authorizer(TransitionTable::new(app.clone()), serving),
        seam: Seam {
            now_ms: 10_000,
            ..Seam::default()
        },
        moves: 0,
    }
}

/// The intent a commit just asked runs when the wake-up comes: what that run committed of this action, or what broke.
fn runs_next(actor: &mut Actor, action: &str, asked_by: &str, broken: &mut Vec<String>) -> Result<bool, Stopped> {
    match actor.wake()? {
        Some(ran) if applied(&ran, action).is_some() => Ok(true),
        Some(ran) => {
            broken.push(format!(
                "{asked_by} asked {action}, and when the wake-up came it left {ran:?}"
            ));
            Ok(false)
        }
        // All this sees is that it did not run, not why: whether it was queued and left with no wake-up, or never queued.
        None => {
            broken.push(format!(
                "the {action}, asked by {asked_by}, stays pending or was never queued, and never runs"
            ));
            Ok(false)
        }
    }
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(CHAIN)?;
    // A chain: the start asks the step, and the step, a move an intent ran, asks the finish.
    let mut actor = actor_of(&app);
    let (_, opened) = actor.ask("open")?;
    if applied(&opened, "open").is_none() {
        return Err(Stopped(format!("the chain's open left {opened:?}")));
    }
    let (reply, started) = actor.ask("start")?;
    if applied(&started, "start") != Some(vec!["step".to_string()]) {
        return Err(Stopped(format!(
            "the chain's start answered {reply:?} and left {started:?}, not an intent of step"
        )));
    }
    if runs_next(&mut actor, "step", "the start", broken)? {
        runs_next(&mut actor, "finish", "the step, a move an intent ran", broken)?;
    }

    // A note: its message to its desk goes unanswered past its bound and ends unknown, its path lost runs, and the settle
    // lost asks runs after it.
    let mut actor = actor_of(&app);
    let desk = Value::Id {
        record: name("Desk")?,
        id: OpaqueId::new("d1".to_string()),
    };
    let (reply, written) = actor.ask_of("Note", "write", "n1", vec![("desk".to_string(), desk)])?;
    if applied(&written, "write").is_none() {
        return Err(Stopped(format!(
            "the note's write answered {reply:?} and left {written:?}"
        )));
    }
    if actor.wake()?.is_none() {
        return Err(Stopped(
            "the note's write left no wake-up to send its message".to_string(),
        ));
    }
    actor.seam.now_ms = actor
        .seam
        .now_ms
        .saturating_add(message_ends_unknown_after().0)
        .saturating_add(60_000);
    if runs_next(&mut actor, "lost", "the note's message, past its bound", broken)? {
        runs_next(
            &mut actor,
            "settle",
            "the lost path's move, run by a message's unknown end",
            broken,
        )?;
    }

    // A ring: the dial, a move an intent ran, asks an outside call, and a wake-up stands while it waits (S-WORK-01).
    let mut actor = actor_of(&app);
    actor.ask_of("Ring", "hang", "r1", Vec::new())?;
    actor.ask_of("Ring", "ring", "r1", Vec::new())?;
    if runs_next(&mut actor, "dial", "the ring", broken)? && actor.seam.wake.is_none() {
        broken.push(
            "the dial, a move an intent ran, asked an outside call, and the machine left no wake-up while it waits"
                .to_string(),
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(Stopped(why)) = check(&mut broken) {
        eprintln!("intent-chain: {why}");
        return ExitCode::from(2);
    }
    for line in &broken {
        println!("the program: intent-chain: {line}");
    }
    if broken.is_empty() {
        println!(
            "the program: intent-chain: a move an intent ran, or a message's unknown end ran, asked an intent, and that \
             one ran after it, and an outside call such a move asked kept a wake-up"
        );
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
