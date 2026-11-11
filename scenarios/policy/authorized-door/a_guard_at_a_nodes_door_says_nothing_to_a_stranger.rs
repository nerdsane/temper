//! covers = ["S-POLICY-06", "S-CLUSTER-02"]
//! route = "dst"
//!
//! A refusal carries only what its caller may read, and a first move refused at a node's door is no exception. A caller
//! no statement permits hears that it may not, as it does when the same first move reaches the actor, and not which
//! guard stopped it or how that guard reads. A caller a statement permits hears the guard. Then the seed's faults run on.
use super::notes::{Way, app, ended_of, move_body, name};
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
use temper_sim::{Failure, Options, Scenario, Sim};
use temper_step::TransitionTable;

const SENTENCE: &str = "the gate is shut";
const ASKS_FROM: u64 = 1;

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

/// The run's checks are the simulator's own: what a caller hears, the client hands back.
#[derive(Debug)]
struct Heard;
impl Scenario for Heard {}

/// What this caller is told of a refusal of its first move, through a node's door or past it, by the scenarios' one
/// client ([`ended_of`]): a caller told there was no connection at a door, by a fault the seed drew on its listing or a
/// node that died with it out, is asked again as production lets a caller, since nothing ran.
fn told(
    sim: &mut Sim<Node>,
    heard: &mut Heard,
    actor: &str,
    kind: CallerKind,
    key: &str,
    door: bool,
) -> Result<Option<RefusedBy>, Failure> {
    let body = move_body("NoteGated", actor, kind, key);
    let way = if door { Way::Door } else { Way::Shell };
    let ended = ended_of(sim, heard, (way, ASKS_FROM), actor, &body)?;
    Ok(ended.and_then(|event| event.refusal()).map(|told| told.refused_by))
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
    let mut heard = Heard;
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
