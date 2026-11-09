//! covers = ["S-POLICY-01", "S-POLICY-06"]
//! route = "dst"
//!
//! A statement's stable name is scoped to the tenant and app serving it, on the door a node hands its actors. So the same
//! forbid in two apps answers two names. In one app it keeps its name wherever it sits in the bundle, and two statements
//! that say the same thing are one, while changed words answer a new name. A move no statement permits names none.
//! Under the seed's faults and workload every refusal a forbid decided names its own app's statement on every answer.
use std::collections::BTreeMap;

use super::notes::{PAST_ANY_LEASE_MS, app, move_body, name, under_faults};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::Person;
use temper_ir::values::Value;
use temper_kernel::commit::{MoveReply, Serving};
use temper_kernel::refusal::RefusedBy;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

const TENANT: u128 = 9;
const APP: u128 = 1;
const OTHER_APP: u128 = 2;
/// The node a script asks from.
const ASKS_FROM: u64 = 1;
const NOTES: [&str; 3] = ["note-0", "note-1", "note-2"];

fn actor_of(app: u128, actor: &str) -> String {
    format!("t{TENANT:032x}-a{app:032x}-{actor}")
}

fn statement(decision: Decision, action: &str, condition: Option<Expr>) -> Statement {
    Statement {
        decision,
        who: Who::Caller(Person),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: vec![ActionRef(name(action))],
        },
        condition,
    }
}

/// A person may open and seal a note, and sealing one is forbidden.
fn the_statements() -> Vec<Statement> {
    vec![
        statement(Decision::Permit, "NoteOpen", None),
        statement(Decision::Permit, "NoteSeal", None),
        statement(Decision::Forbid, "NoteSeal", None),
    ]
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

fn held(statements: Vec<Statement>) -> HeldBundle {
    let serving = Serving {
        bundle: "bundle-of-notes".to_owned(),
        control_position: 0,
    };
    HeldBundle::of(under(statements), serving)
}

/// What every refusal must name, by the app it is in, as far as the run has heard, and what the last call came to.
#[derive(Debug, Default)]
struct Names {
    working: bool,
    keys: u64,
    of_app: BTreeMap<u128, String>,
    ended: Option<Event>,
}

impl Names {
    fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }
}

/// The name of the forbid this refusal says decided it, if one did.
fn forbid_named(event: &Event) -> Option<String> {
    match event.refusal()?.refused_by {
        RefusedBy::Statement { name } => Some(name),
        _ => None,
    }
}

impl Scenario for Names {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        let of = if rng.choose(2) == 0 { APP } else { OTHER_APP };
        let actor = actor_of(of, NOTES[rng.choose(NOTES.len())]);
        let called = if rng.choose(2) == 0 { "NoteOpen" } else { "NoteSeal" };
        let key = self.key();
        let body = move_body(called, &actor, Person, &key);
        Some(Request { actor, body })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let (Event::Answered { actor, .. }, Some(said)) = (event, forbid_named(event)) {
            let of = [APP, OTHER_APP]
                .into_iter()
                .find(|one| actor.starts_with(&actor_of(*one, "")));
            let wanted = of.and_then(|one| self.of_app.get(&one));
            if wanted.is_some_and(|wanted| *wanted != said) {
                return Err(format!("a forbid on {actor} names {said}, which is not its app's"));
            }
        }
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
}

fn failed(sim: &Sim<ServedMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// One move from a person, with no faults drawn and no time passing unless the work needs it, and how it ended.
fn ask(
    sim: &mut Sim<ServedMachine>,
    names: &mut Names,
    seed: u64,
    (called, actor): (&str, &str),
) -> Result<Event, Failure> {
    let key = names.key();
    let body = move_body(called, actor, Person, &key);
    names.ended = None;
    sim.send(ASKS_FROM, actor, &body, names)?;
    sim.drive(names, |_| true, |_| false)?;
    if names.ended.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, names)?;
    }
    match names.ended.take() {
        Some(event @ Event::Answered { .. }) => Ok(event),
        other => Err(failed(sim, seed, format!("{called} on {actor} ended in {other:?}"))),
    }
}

/// What this app's forbid of sealing a note answers.
fn name_in(sim: &mut Sim<ServedMachine>, names: &mut Names, seed: u64, of: u128) -> Result<String, Failure> {
    let actor = actor_of(of, "note-script");
    let opened = ask(sim, names, seed, ("NoteOpen", &actor))?;
    let Event::Answered { reply, .. } = &opened else {
        return Err(failed(sim, seed, format!("opening {actor} ended in {opened:?}")));
    };
    if !matches!(MoveReply::from_bytes(reply), Ok(MoveReply::Applied { .. })) {
        return Err(failed(sim, seed, format!("opening {actor} answered {opened:?}")));
    }
    let sealed = ask(sim, names, seed, ("NoteSeal", &actor))?;
    match forbid_named(&sealed) {
        Some(named) => Ok(named),
        None => Err(failed(
            sim,
            seed,
            format!("a forbid decided this, and its refusal names none: {sealed:?}"),
        )),
    }
}

fn started(seed: u64, options: Options, names: &mut Names) -> Result<Sim<ServedMachine>, Ending> {
    Sim::<ServedMachine>::start(seed, options, names).map_err(|failure| Ending::failed(failure.trace, failure.message))
}

/// What the forbid answers in an app of this tenant holding these statements, on a run of its own.
fn name_under(seed: u64, statements: Vec<Statement>) -> Result<String, Ending> {
    let options = Options {
        nodes: vec![ASKS_FROM],
        apps: vec![(actor_of(APP, "note"), held(statements))],
        ..Options::default()
    };
    let mut names = Names::default();
    let mut sim = started(seed, options, &mut names)?;
    name_in(&mut sim, &mut names, seed, APP).map_err(|failure| {
        Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        )
    })
}

fn differs(sim: &Sim<ServedMachine>, seed: u64, what: &str, wanted: &str, said: &str) -> Result<(), Failure> {
    if wanted == said {
        Ok(())
    } else {
        Err(failed(
            sim,
            seed,
            format!("{what} must keep its name {wanted}, and answered {said}"),
        ))
    }
}

fn script(
    sim: &mut Sim<ServedMachine>,
    names: &mut Names,
    seed: u64,
    (moved, repeated, changed): (&str, &str, &str),
) -> Result<(), Failure> {
    let one = name_in(sim, names, seed, APP)?;
    let other = name_in(sim, names, seed, OTHER_APP)?;
    if one == other {
        return Err(failed(
            sim,
            seed,
            format!("the same words in two apps are two statements, and both answered {one}"),
        ));
    }
    differs(sim, seed, "a forbid moved within its bundle", &one, moved)?;
    differs(sim, seed, "a forbid said twice", &one, repeated)?;
    if changed == one {
        return Err(failed(
            sim,
            seed,
            format!("a forbid whose words changed kept its name {one}"),
        ));
    }
    // A move no statement permits has no statement to name.
    let actor = actor_of(APP, "note-script");
    let pinned = ask(sim, names, seed, ("NotePin", &actor))?;
    if !matches!(
        pinned.refusal().map(|told| told.refused_by),
        Some(RefusedBy::NoStatement)
    ) {
        return Err(failed(
            sim,
            seed,
            format!("no statement permits this, and it answered {pinned:?}"),
        ));
    }
    names.of_app = [(APP, one), (OTHER_APP, other)].into();
    names.working = true;
    sim.run(names)
}

fn each_name(seed: u64) -> Result<(String, String, String), Ending> {
    let mut moved = the_statements();
    moved.reverse();
    let mut repeated = the_statements();
    repeated.extend(the_statements());
    let holds = Expr::Binary(
        BinaryOp::Equal,
        Box::new(Expr::Literal(Value::Bool(true))),
        Box::new(Expr::Literal(Value::Bool(true))),
    );
    let mut changed = the_statements();
    changed.pop();
    changed.push(statement(Decision::Forbid, "NoteSeal", Some(holds)));
    Ok((
        name_under(seed, moved)?,
        name_under(seed, repeated)?,
        name_under(seed, changed)?,
    ))
}

pub fn run(seed: u64) -> Ending {
    let others = match each_name(seed) {
        Ok(others) => others,
        Err(ending) => return ending,
    };
    let options = Options {
        apps: vec![
            (actor_of(APP, "note"), held(the_statements())),
            (actor_of(OTHER_APP, "note"), held(the_statements())),
        ],
        ..under_faults()
    };
    let mut names = Names::default();
    let mut sim = match started(seed, options, &mut names) {
        Ok(sim) => sim,
        Err(ending) => return ending,
    };
    let (moved, repeated, changed) = (others.0.as_str(), others.1.as_str(), others.2.as_str());
    match script(&mut sim, &mut names, seed, (moved, repeated, changed)) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
