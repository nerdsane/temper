//! covers = ["S-POLICY-01", "S-AUTH-11"]
//! route = "dst"
//!
//! Two statements that say the same thing are one to Cedar, and each still weighs what it would, so what a bundle says
//! over and over can't carry a request past its budget for nothing. The same permit said once is decided on a budget that
//! the same permit said many times is past, and that ends as an engine error, never as a permit, on every answer under
//! the seed's faults and workload.
use std::collections::BTreeSet;

use super::notes::{Way, app, move_body, name, reply_to, stopped, under_faults};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::Person;
use temper_ir::limits::Count;
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, MoveMachine, MoveReply, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, World};

/// What these machines may spend on one evaluation, which a permit said once fits.
const BUDGET: Count = Count(64);
/// How many times the heavy bundle says it, past what the budget has for statements alone.
const SAID: usize = 100;
const ASKS_FROM: u64 = 1;
const NOTES: [&str; 3] = ["note-0", "note-1", "note-2"];

fn saying(times: usize) -> App {
    let permit = Statement {
        decision: Decision::Permit,
        who: Who::Caller(Person),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: vec![ActionRef(name("NoteOpen")), ActionRef(name("NoteTouch"))],
        },
        condition: None,
    };
    App {
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![permit; times],
        },
        ..app()
    }
}

#[derive(Debug)]
struct SaidOnce;
impl MakesMachine for SaidOnce {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(saying(1), Authority::default(), BUDGET)
    }
}

#[derive(Debug)]
struct SaidOverAndOver;
impl MakesMachine for SaidOverAndOver {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(saying(SAID), Authority::default(), BUDGET)
    }
}

/// On every answer and every view of every log: nothing past its budget moved.
#[derive(Debug, Default)]
struct Heard {
    /// A move may apply here.
    within_budget: bool,
    working: bool,
    keys: u64,
    unread: BTreeSet<(u64, String)>,
}

impl Heard {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_log(&self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row does not read: {why:?}", node.id()))?;
            if !self.within_budget && !commit.written.is_empty() {
                return Err(format!(
                    "{actor} on node {}: {} wrote a record past its budget",
                    node.id(),
                    commit.action.as_str()
                ));
            }
        }
        Ok(true)
    }
}

impl Scenario for Heard {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let actor = NOTES[rng.choose(NOTES.len())];
        let called = if rng.choose(2) == 0 { "NoteOpen" } else { "NoteTouch" };
        let key = self.key();
        Some(Request {
            actor: actor.to_owned(),
            body: move_body(called, actor, Person, &key),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { actor, reply, .. }
                if !self.within_budget && matches!(MoveReply::from_bytes(reply), Ok(MoveReply::Applied { .. })) =>
            {
                return Err(format!("{actor} applied a move past its budget"));
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && self.hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

/// The script's one move, past the door as a node's shell sends it, from the node a script asks from, by the scenarios'
/// one client ([`reply_to`]), and the reply its last try got.
fn first_move<M: MakesMachine>(sim: &mut Sim<M>, heard: &mut Heard, seed: u64) -> Result<Vec<u8>, Failure> {
    let key = heard.key();
    let body = move_body("NoteOpen", "note-script", Person, &key);
    reply_to(sim, heard, (Way::Shell, ASKS_FROM), "note-script", &body)?
        .map_err(|said| stopped(sim, seed, format!("a first move said {said}")))
}

fn a_run<M: MakesMachine>(seed: u64, within_budget: bool) -> Ending {
    let mut heard = Heard {
        within_budget,
        ..Heard::default()
    };
    let mut sim = match Sim::<M>::start(seed, under_faults(), &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = first_move(&mut sim, &mut heard, seed).and_then(|reply| {
        let said = MoveReply::from_bytes(&reply);
        let as_it_must = if within_budget {
            matches!(said, Ok(MoveReply::Applied { .. }))
        } else {
            matches!(
                said,
                Ok(MoveReply::Refused {
                    reason: RefusedFor::EngineError { .. }
                })
            )
        };
        if !as_it_must {
            return Err(stopped(
                &sim,
                seed,
                format!("a permit on a budget it is within: {within_budget}, and it answered {said:?}"),
            ));
        }
        heard.working = true;
        sim.run(&mut heard)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

pub fn run(seed: u64) -> Ending {
    let within = a_run::<SaidOnce>(seed, true);
    if within.failed.is_some() {
        return within;
    }
    a_run::<SaidOverAndOver>(seed, false)
}
