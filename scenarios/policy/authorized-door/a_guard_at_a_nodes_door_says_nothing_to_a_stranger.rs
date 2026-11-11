//! covers = ["S-POLICY-06", "S-CLUSTER-02"]
//! route = "dst"
//!
//! A refusal carries only what its caller may read, and a first move refused at a node's door is no exception. A caller
//! no statement permits hears that it may not, as it does when the same first move reaches the actor, and not which
//! guard stopped it or how that guard reads. A caller a statement permits hears the guard. Then the seed's faults run on.
use super::notes::{PAST_ANY_LEASE_MS, app, move_body, name};
use crate::Ending;
use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind::{self, AgentForPerson, Person};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::InputSchema;
use temper_ir::values::Value;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::refusal::RefusedBy;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, World};
use temper_step::TransitionTable;

const SENTENCE: &str = "the gate is shut";
const ASKS_FROM: u64 = 1;
/// How many times a caller asks a door whose listing keeps failing, under faults that end.
const DOOR_ASKS: usize = 16;

/// A person may ask for `NoteGated`, a first move whose guard never holds.
fn gated() -> App {
    let mut app = app();
    app.actions.push(Action {
        name: name("NoteGated"),
        record: name("Note"),
        sources: Sources::Absent,
        input: InputSchema { keys: vec![] },
        guard: vec![Require {
            condition: Expr::Literal(Value::Bool(false)),
            sentence: Sentence(SENTENCE.into()),
        }],
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Variant {
                name: name("Open"),
                payload: None,
            },
        }],
        follow_ons: vec![],
        published: false,
        sentence: None,
    });
    app.policy.statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(Person),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: vec![ActionRef(name("NoteGated"))],
        },
        condition: None,
    });
    app
}

#[derive(Debug)]
struct Gated;
impl MoveTable for Gated {
    fn table() -> TransitionTable {
        TransitionTable::new(gated())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-gates".to_owned(),
            control_position: 0,
        }
    }
}
type Node = MachineFrom<Gated>;

#[derive(Debug, Default)]
struct Heard {
    ended: Option<Event>,
}
impl Scenario for Heard {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if matches!(event, Event::Answered { .. } | Event::NotAnswered { .. }) {
            self.ended = Some(event.clone());
        }
        Ok(())
    }
}

fn told(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    actor: &str,
    kind: CallerKind,
    key: &str,
    door: bool,
) -> Result<Option<RefusedBy>, Failure> {
    let body = move_body("NoteGated", actor, kind, key);
    // A caller told there was no connection at a node's door, by a fault the seed drew on its listing or a node that died
    // with it out, asks again as any caller may: nothing ran.
    for asked in 1..=DOOR_ASKS {
        heard.ended = None;
        if door {
            sim.call(ASKS_FROM, actor, &body, heard)?;
        } else {
            sim.send(ASKS_FROM, actor, &body, heard)?;
        }
        sim.drive(heard, |_| true, |_| false)?;
        if heard.ended.is_none() {
            let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
            sim.pass(PAST_ANY_LEASE_MS, &up, heard)?;
        }
        let no_connection = heard.ended.as_ref().is_some_and(Event::found_no_connection);
        if !door || asked == DOOR_ASKS || sim.listings_fail() || !no_connection {
            break;
        }
    }
    Ok(heard
        .ended
        .take()
        .and_then(|event| event.refusal())
        .map(|told| told.refused_by))
}

fn failed(sim: &Sim<Node>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

fn script(sim: &mut Sim<Node>, heard: &mut Heard, seed: u64) -> Result<(), Failure> {
    let at_the_actor = told(sim, heard, "note-at-the-actor", AgentForPerson, "key-1", false)?;
    if !matches!(at_the_actor, Some(RefusedBy::NoStatement)) {
        return Err(failed(
            sim,
            seed,
            format!("at its actor, a stranger heard {at_the_actor:?}"),
        ));
    }
    let at_the_door = told(sim, heard, "note-at-the-door", AgentForPerson, "key-2", true)?;
    if !matches!(at_the_door, Some(RefusedBy::NoStatement)) {
        return Err(failed(
            sim,
            seed,
            format!("at a node's door, a stranger heard {at_the_door:?}"),
        ));
    }
    let of_a_person = told(sim, heard, "note-of-a-person", Person, "key-3", true)?;
    if !matches!(of_a_person, Some(RefusedBy::Guard { .. })) {
        return Err(failed(
            sim,
            seed,
            format!("at a node's door, one a statement permits heard {of_a_person:?}"),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut heard = Heard::default();
    let mut sim = match Sim::<Node>::start(seed, Options::default(), &mut heard) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut heard, seed).and_then(|()| sim.run(&mut heard)) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
