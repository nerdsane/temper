//! `checks/49-messages-between-actors`, the program on the production machine (S-WORK-05): a move an intent ran that asks
//! another intent of its own record leaves that one to run after it, as the first did, through the one generator, the
//! one loader and the production machine, on `chain.qnt`, through a seam. No app the suite's storm installs chains
//! intents, so the storm reaches no such move. What this program stands in for is what a shell does: the rows behind
//! one actor's transactions, the wake-up its timers last heard, and the delivery of that wake-up when it comes due.
//!
//! The script builds this file against the crates and runs it. Exit 1 is a broken promise, and anything else that stops
//! it exits 2.

#[path = "../one-door/under_the_door.rs"]
mod under_the_door;

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, OpaqueId};
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::{Planned, TransitionTable};
use under_the_door::under_the_door;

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

/// The record `c1`'s actor: the production machine serving the app, under the door, and the seam it runs on.
struct Actor {
    machine: MoveMachine,
    seam: Seam,
    moves: usize,
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn loaded(text: &str) -> Result<App, Stopped> {
    let written =
        generate_marked_part(text).map_err(|why| Stopped(format!("the generator refused chain.qnt: {why:?}")))?;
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
        self.seam.now_ms += 1_000;
        self.moves += 1;
        let before = self.seam.rows.clone();
        let person = OpaqueId::new("person".to_string());
        let request = MoveRequest {
            set: name("Chain")?,
            action: name(called)?,
            record: OpaqueId::new("c1".to_string()),
            input: Vec::new(),
            principal: Principal::verified(CallerKind::Person, person.clone(), Some(person)),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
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

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(CHAIN)?;
    let serving = Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    };
    let mut actor = Actor {
        machine: under_the_door(TransitionTable::new(app), serving),
        seam: Seam {
            now_ms: 10_000,
            ..Seam::default()
        },
        moves: 0,
    };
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
    // The start's intent runs when its wake-up comes, and the step it runs asks the finish.
    match actor.wake()? {
        Some(stepped) if applied(&stepped, "step") == Some(vec!["finish".to_string()]) => {}
        Some(stepped) => {
            return Err(Stopped(format!(
                "the start's intent left {stepped:?}, not a step asking the finish"
            )));
        }
        None => {
            broken.push("the step, asked by the start, stays pending or was never queued, and never runs".to_string());
            return Ok(());
        }
    }
    // The step's own intent is in its commit, so a wake-up comes for it and runs it. All this sees is whether the finish
    // ran, not why it didn't: whether it was queued and left with no wake-up, or never queued at all.
    match actor.wake()? {
        Some(finished) if applied(&finished, "finish").is_some() => {}
        Some(finished) => broken.push(format!(
            "the step's intent, when its wake-up came, left {finished:?}, not the finish it asks"
        )),
        None => broken.push(
            "the finish, asked by the step, a move an intent ran, stays pending or was never queued, and never runs"
                .to_string(),
        ),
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
        println!("the program: intent-chain: a move an intent ran asked another intent, and that one ran after it");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
