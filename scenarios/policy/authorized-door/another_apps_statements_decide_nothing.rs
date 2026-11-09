//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! Only the statements of the bundle an app serves decide its requests, and no statement of another app ever does
//! (v1 merged every bundle's Cedar into one tenant text, whose stale forbid kept winning). Two apps of one tenant, on
//! the same nodes, declare the same actions under different statements. One app's forbid stops nothing in the other,
//! and one app's permit lets nothing through in the other, so a merged set, a fallback set or one door serving both
//! fails here. The same holds under the seed's faults and workload, on every view of every log. That one of the two
//! deploys a new version waits on a node taking up the pointer (`RED.md`).
use std::collections::BTreeSet;

use super::notes::{PAST_ANY_LEASE_MS, app, move_body, name, stopped, under_faults};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::{self, AgentForPerson, Anonymous, Person, Platform};
use temper_kernel::commit::{CommitRecord, MoveReply, RefusedFor, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

const TENANT: u128 = 9;
const APP: u128 = 1;
const OTHER_APP: u128 = 2;
/// The node a script asks from.
const ASKS_FROM: u64 = 1;
const ACTIONS: [&str; 4] = ["NoteOpen", "NoteTouch", "NotePin", "NoteSeal"];
const KINDS: [CallerKind; 4] = [Person, AgentForPerson, Anonymous, Platform];
const NOTES: [&str; 3] = ["note-0", "note-1", "note-2"];

fn actor_of(app: u128, actor: &str) -> String {
    format!("t{TENANT:032x}-a{app:032x}-{actor}")
}

fn statement(decision: Decision, actions: &[&str]) -> Statement {
    Statement {
        decision,
        who: Who::Caller(Person),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: actions.iter().map(|one| ActionRef(name(one))).collect(),
        },
        condition: None,
    }
}

fn under(statements: Vec<Statement>) -> App {
    App {
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements,
        },
        ..app()
    }
}

/// A person may open and touch a note here, and sealing one is forbidden. Nothing here names `NotePin`, which the
/// other app permits.
fn one_app() -> App {
    under(vec![
        statement(Decision::Permit, &["NoteOpen", "NoteTouch", "NoteSeal"]),
        statement(Decision::Forbid, &["NoteSeal"]),
    ])
}

/// A person may open, pin and seal a note here, and touching one is forbidden.
fn other_app() -> App {
    under(vec![
        statement(Decision::Permit, &["NoteOpen", "NotePin", "NoteSeal", "NoteTouch"]),
        statement(Decision::Forbid, &["NoteTouch"]),
    ])
}

/// What the statements of the app this actor is in let this caller do, and nothing else's.
fn its_own_statements_say(actor: &str, action: &str, kind: CallerKind) -> bool {
    let permitted: &[&str] = if actor.starts_with(&actor_of(APP, "")) {
        &["NoteOpen", "NoteTouch"]
    } else if actor.starts_with(&actor_of(OTHER_APP, "")) {
        &["NoteOpen", "NotePin", "NoteSeal"]
    } else {
        &[]
    };
    kind == Person && permitted.contains(&action)
}

/// The rule of the run, on every view of every log and every answer: what wrote, and what was answered as applied,
/// is what its own app's statements permit.
#[derive(Debug, Default)]
struct OwnStatements {
    /// The seed's workload is on from here.
    working: bool,
    keys: u64,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}

impl OwnStatements {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    fn hold_log(node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        for (_, row) in &rows {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            let kind = commit.principal.kind();
            if !commit.written.is_empty() && !its_own_statements_say(actor, commit.action.as_str(), kind) {
                return Err(format!(
                    "{actor} on node {} at position {}: {kind:?} moving {} wrote a record, and its own app's statements do not permit it",
                    node.id(),
                    commit.position,
                    commit.action.as_str()
                ));
            }
        }
        Ok(true)
    }
}

impl Scenario for OwnStatements {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let of = if rng.choose(2) == 0 { APP } else { OTHER_APP };
        let actor = actor_of(of, NOTES[rng.choose(NOTES.len())]);
        let called = ACTIONS[rng.choose(ACTIONS.len())];
        let kind = KINDS[rng.choose(KINDS.len())];
        let key = self.key();
        let body = move_body(called, &actor, kind, &key);
        Some(Request { actor, body })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone())) && Self::hold_log(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
            }
        }
        Ok(())
    }
}

/// One move from a person, with no faults drawn and no time passing unless the work needs it, and its answer.
fn ask(
    sim: &mut Sim<ServedMachine>,
    checks: &mut OwnStatements,
    seed: u64,
    (called, actor): (&str, &str),
) -> Result<MoveReply, Failure> {
    let key = checks.key();
    let body = move_body(called, actor, Person, &key);
    checks.reply = None;
    checks.not_answered = None;
    sim.send(ASKS_FROM, actor, &body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.reply.is_none() && checks.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    if let Some(reply) = checks.reply.take() {
        return MoveReply::from_bytes(&reply).map_err(|why| {
            stopped(
                sim,
                seed,
                format!("{called} on {actor} got a reply that does not read: {why:?}"),
            )
        });
    }
    let said = checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(
        sim,
        seed,
        format!("{called} on {actor} was asked and said {said}"),
    ))
}

fn applies(
    sim: &mut Sim<ServedMachine>,
    checks: &mut OwnStatements,
    seed: u64,
    (called, actor): (&str, &str),
) -> Result<(), Failure> {
    match ask(sim, checks, seed, (called, actor))? {
        MoveReply::Applied { .. } => Ok(()),
        refused => Err(stopped(
            sim,
            seed,
            format!("{called} on {actor} is what its own app permits, and it answered {refused:?}"),
        )),
    }
}

fn refused(
    sim: &mut Sim<ServedMachine>,
    checks: &mut OwnStatements,
    seed: u64,
    (called, actor): (&str, &str),
) -> Result<(), Failure> {
    match ask(sim, checks, seed, (called, actor))? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        answered => Err(stopped(
            sim,
            seed,
            format!("{called} on {actor} is not what its own app permits, and it answered {answered:?}"),
        )),
    }
}

fn script(sim: &mut Sim<ServedMachine>, checks: &mut OwnStatements, seed: u64) -> Result<(), Failure> {
    let (one, other, sealed) = (
        actor_of(APP, "note-script"),
        actor_of(OTHER_APP, "note-script"),
        actor_of(OTHER_APP, "note-sealed"),
    );
    applies(sim, checks, seed, ("NoteOpen", &one))?;
    // The other app forbids this and permits that. Neither reaches here.
    applies(sim, checks, seed, ("NoteTouch", &one))?;
    refused(sim, checks, seed, ("NotePin", &one))?;
    refused(sim, checks, seed, ("NoteSeal", &one))?;
    applies(sim, checks, seed, ("NoteOpen", &other))?;
    // The first app permits this and forbids that. Neither reaches here.
    refused(sim, checks, seed, ("NoteTouch", &other))?;
    applies(sim, checks, seed, ("NoteOpen", &sealed))?;
    applies(sim, checks, seed, ("NoteSeal", &sealed))?;
    applies(sim, checks, seed, ("NotePin", &other))
}

fn held(app: App, bundle: &str) -> HeldBundle {
    let serving = Serving {
        bundle: bundle.to_owned(),
        control_position: 0,
    };
    HeldBundle::of(app, serving)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        apps: vec![
            (actor_of(APP, "note"), held(one_app(), "bundle-of-one")),
            (actor_of(OTHER_APP, "note"), held(other_app(), "bundle-of-the-other")),
        ],
        ..under_faults()
    };
    let mut checks = OwnStatements::default();
    let mut sim = match Sim::<ServedMachine>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| {
        checks.working = true;
        sim.run(&mut checks)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
