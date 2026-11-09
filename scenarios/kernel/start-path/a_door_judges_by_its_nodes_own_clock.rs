//! covers = ["S-CLUSTER-02"]
//! route = "dst"
//!
//! A node's door answers a first move on an actor with no files by what that actor's own step would say, so it reads the
//! clock that step would: its node's own. Here each node's clock runs ahead of the cluster's by as much as a skew may,
//! and a first move holds only before a deadline its caller names, which the cluster's clock has not reached and every
//! node's clock has passed. The step refuses it on any node, so the door must too, and claim nothing, as S-CLUSTER-02
//! has it. A door that read another clock would let it through, and the actor it started would refuse it on its node's
//! clock, having claimed the actor for nothing. The seed's faults run before each ask. A door that has not yet read its
//! app's pointer sends what it is asked on to the actor, as a real node's does, and says nothing of any clock, so each ask
//! waits until a read of a record nobody made is answered at the door with no claim.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, Run, app, id_held_by, on_the_seam, read_of, scripted, the_agent,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, Time, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Failure, Step};
use temper_step::TransitionTable;

/// How far a node's clock may run from the cluster's on the seam, in parts of a lease: the harness clamps a skew to that.
const SKEWS_IN_A_LEASE: u64 = 6;
/// How many steps of the seed's faults run before the first ask, and between the asks.
const STEPS_OF_FAULTS: usize = 400;
/// How many records are asked of.
const ASKS: usize = 4;
/// How many times a door is asked whether it answers itself yet, and how long goes by between two of them.
const PROBES: usize = 8;
const PROBE_WAIT_MS: u64 = 2_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// start-path's app, with one more first move, `Early`, which holds only before the deadline its caller names.
fn early_app() -> App {
    let mut app = app();
    let before_the_deadline = Expr::Binary(
        BinaryOp::Less,
        Box::new(Expr::Context(Context::Now)),
        Box::new(Expr::Input(name("deadline"))),
    );
    app.actions.push(Action {
        name: name("Early"),
        record: name("Order"),
        sources: Sources::Absent,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("deadline"),
                ty: Type::Time,
                source: InputSource::Caller,
            }],
        },
        guard: vec![Require {
            condition: before_the_deadline,
            sentence: Sentence("this first move holds only before its deadline".into()),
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
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: vec![ActionRef(name("Early"))],
        },
        condition: None,
    });
    app
}

/// What the actors of this run serve: that app, under start-path's bundle and control position.
#[derive(Debug)]
struct EarlyApp;
impl MoveTable for EarlyApp {
    fn table() -> TransitionTable {
        TransitionTable::new(early_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
}

type Early = MachineFrom<EarlyApp>;
type Script = Run<Early>;

/// A first move of `Early` on this record before this deadline.
fn early(record: &str, key: &str, deadline_ms: u64) -> Vec<u8> {
    let request = MoveRequest {
        action: name("Early"),
        record: id_held_by(record),
        input: vec![(
            "deadline".to_owned(),
            Value::Time(Time(Int::from_i128(i128::from(deadline_ms)))),
        )],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// A first move of `Early` on this record, which no node's clock lets through, is refused and leaves no trace.
fn refused_with_no_trace(run: &mut Script, record: &str, key: &str, deadline_ms: u64) -> Result<(), Failure> {
    let ended = run.through_the_door(record, &early(record, key, deadline_ms))?;
    run.left_no_trace(record, "a first move past its deadline on its node's clock")?;
    if !matches!(ended.write_outcome(), Some(WriteOutcome::Refused { .. })) {
        return run.fail(format!(
            "a first move past its deadline on every node's clock was told {:?}",
            ended.write_outcome()
        ));
    }
    Ok(())
}

/// The door callers ask has read its app's pointer: a read of a record nobody made is answered absent with no claim.
fn door_answers_itself(run: &mut Script, at: usize) -> Result<(), Failure> {
    for attempt in 0..PROBES {
        let probe = format!("probe-{at}-{attempt}");
        let ended = run.through_the_door(&probe, &read_of(&probe))?;
        let absent = matches!(ended.read_outcome(), Some(ReadOutcome::Absent { .. }));
        if absent && run.left_no_trace(&probe, "a read at the door").is_ok() {
            return Ok(());
        }
        run.pass(PROBE_WAIT_MS)?;
    }
    run.fail(format!(
        "the door never answered a read of nothing itself in {PROBES} tries"
    ))
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let ahead_ms = run.sim.lease_ms() / SKEWS_IN_A_LEASE;
    for at in 0..ASKS {
        run.sim.run_for(STEPS_OF_FAULTS, &mut run.heard)?;
        run.sim.quiet(&mut run.heard)?;
        door_answers_itself(run, at)?;
        // Every node up runs ahead of the cluster by as much as a skew may. The harness holds a skew to that, so one asked
        // for twice as far lands there whatever a node's clock was before.
        for node in run.up() {
            run.sim
                .apply(Step::SkewWall(node, (2 * ahead_ms).cast_signed()), &mut run.heard)?;
        }
        // Short of the nodes' clocks, and ahead of the cluster's by more than a listing takes.
        let deadline_ms = run.sim.world().elapsed_ms() + ahead_ms * 9 / 10;
        refused_with_no_trace(run, &format!("early-{at}"), &format!("early-key-{at}"), deadline_ms)?;
        run.sim.clocks_agree(&mut run.heard)?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<Early>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
