//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! What a request may spend is worked out before Cedar reads it, from all it holds, and past that it ends as an engine
//! error whatever a permit says. So a long condition weighs more than a short one on the same request, a record's own
//! fields weigh as its input does, a read weighs each field it asks of, and no budget a host gives goes past the
//! ceiling. Beside each of these the same statement on a lighter request is decided, so what stopped it is its weight,
//! and a door that errors on everything fails too.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Target};
use temper_ir::kinds::expr::{Expr, ManyOp};
use temper_ir::kinds::policy::{Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{Count, POLICY_WORK};
use temper_ir::values::{Name, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::outcome::{FailureCode, ReadOutcome, ReadRequest};
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use super::judge::{Asked, Ends, run_moves, shuffled};
use super::ledger::alice;
use super::twins::{a_move, actor_of, caller_key, field, name, opening, record_type, request_of, statement};
use crate::Ending;
use crate::workload::folded;

const SCALE: &str = "Scale";
const OPEN: &str = "ScaleOpen";
const FILL: &str = "ScaleFill";
/// A permit with no condition.
const LIGHT: &str = "Light";
/// A permit with a long condition, which holds.
const HEAVY: &str = "Heavy";
const LOAD: &str = "load";
const ITEMS: &str = "items";
const SMALL: &str = "small";
const BIG: &str = "big";
/// How many nodes the long condition has, and more than a request of a few values may multiply.
const HEAVY_NODES: usize = 64;
/// What this app's machine may spend on one evaluation.
const BUDGET: Count = Count(512);
/// Few enough that a light statement on them fits the budget, and a heavy one does not.
const FEW: usize = 16;
/// Enough that a light statement on them fits it, and on a record that holds as many it does not.
const MANY: usize = 300;
/// Statements that each weigh on `PAST_THE_CEILING`'s one move, each with a long condition.
const LONG_STATEMENTS: usize = 64;
const PAST_THE_CEILING: &str = "PastTheCeiling";
/// With `LONG_STATEMENTS` of `HEAVY_NODES`, a request of this many values is past the ceiling.
const ITEMS_PAST_THE_CEILING: usize = 4_100;

fn long_condition() -> Expr {
    Expr::Many(
        ManyOp::And,
        vec![Expr::Literal(Value::Bool(true)); HEAVY_NODES.saturating_sub(1)],
    )
}

fn items_key() -> temper_ir::schema::InputKey {
    caller_key(ITEMS, Type::List(Box::new(Type::Text)))
}

fn items(how_many: usize) -> Vec<(String, Value)> {
    let list = vec![Value::Text("item".into()); how_many];
    vec![(ITEMS.to_owned(), Value::List(list))]
}

fn on(action: &str, condition: Option<Expr>) -> Statement {
    statement(
        Decision::Permit,
        Who::Caller(CallerKind::Person),
        SCALE,
        &[action],
        condition,
    )
}

fn app_with(extra: Vec<Statement>, extra_actions: Vec<Action>) -> App {
    let load = Type::List(Box::new(Type::Text));
    let fields: BTreeMap<Name, Type> = [(name(LOAD), load.clone())].into();
    let fill = Action {
        effects: vec![Effect::Set {
            on: Target::This,
            field: name(LOAD),
            value: Expr::Input(name(ITEMS)),
        }],
        ..a_move(FILL, SCALE, vec![items_key()])
    };
    let mut actions = vec![
        opening(OPEN, SCALE, &fields),
        fill,
        a_move(LIGHT, SCALE, vec![items_key()]),
        a_move(HEAVY, SCALE, vec![items_key()]),
    ];
    actions.extend(extra_actions);
    let mut statements = vec![
        on(OPEN, None),
        on(FILL, None),
        on(LIGHT, None),
        on(HEAVY, Some(long_condition())),
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name(SCALE)),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    statements.extend(extra);
    App {
        records: vec![record_type(SCALE, [field(LOAD, load)])],
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements,
        },
        limits: vec![],
    }
}

/// The scales' app, on a small budget.
#[derive(Debug)]
struct ScaleApp;
impl MakesMachine for ScaleApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app_with(vec![], vec![]), Authority::default(), BUDGET)
    }
}

/// The scales' app, given more than any host may spend, with a move that would spend it.
#[derive(Debug)]
struct PastTheCeilingApp;
impl MakesMachine for PastTheCeilingApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        let long = (0..LONG_STATEMENTS).map(|_| on(PAST_THE_CEILING, Some(long_condition())));
        let action = a_move(PAST_THE_CEILING, SCALE, vec![items_key()]);
        let budget = Count(POLICY_WORK.value().0.saturating_mul(4));
        machine_for(app_with(long.collect(), vec![action]), Authority::default(), budget)
    }
}

fn asked_move(record: &str, action: &str, how_many: usize, key: u64) -> Vec<u8> {
    let asked = MoveRequest {
        key: format!("ask-{key}"),
        ..request_of(record, SCALE, action, &alice(), items(how_many))
    };
    asked.to_bytes().expect("a move here has a form")
}

/// The actor a scale lives in, by the name the door gives it.
fn at_the_door(record: &str) -> String {
    actor_of((SCALE, record))
}

fn read_of(record: &str) -> Vec<u8> {
    let asked = ReadRequest {
        record: name(SCALE),
        id: temper_ir::values::OpaqueId::new(record.to_owned()),
        principal: alice(),
    };
    asked.to_bytes().expect("a read here has a form")
}

/// Every move on a small record and a big one, each with how it must end.
const MOVES: [(&str, &str, usize, Ends); 6] = [
    (SMALL, LIGHT, FEW, Ends::Applied),
    (SMALL, HEAVY, 0, Ends::Applied),
    (SMALL, HEAVY, FEW, Ends::EngineError),
    (SMALL, LIGHT, MANY, Ends::Applied),
    (BIG, LIGHT, FEW, Ends::Applied),
    (BIG, LIGHT, MANY, Ends::EngineError),
];

#[derive(Default)]
struct Weighing {
    keys: u64,
    /// What each body it sent to each actor must end as.
    must: BTreeMap<(String, Vec<u8>), Ends>,
    answered: BTreeSet<Vec<u8>>,
}

impl Weighing {
    fn ask(&mut self, record: &str, action: &str, how_many: usize, ends: Ends) -> Vec<u8> {
        self.keys += 1;
        let body = asked_move(record, action, how_many, self.keys);
        self.must.insert((at_the_door(record), body.clone()), ends);
        body
    }

    fn judge_read(asked: &ReadRequest, event: &Event) -> Result<(), String> {
        let of = asked.id.as_str();
        let outcome = event
            .read_outcome()
            .ok_or_else(|| format!("a read of {of} ended in nothing"))?;
        let fine = matches!(
            (of, &outcome),
            (SMALL, ReadOutcome::Found { .. })
                | (
                    BIG,
                    ReadOutcome::Failed {
                        code: FailureCode::PolicyEngine,
                        ..
                    },
                )
        );
        if fine {
            Ok(())
        } else {
            Err(format!("a read of {of} heard {outcome:?}"))
        }
    }
}

impl Scenario for Weighing {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if rng.choose(4) == 0 {
            let record = if rng.choose(2) == 0 { SMALL } else { BIG };
            return Some(Request {
                actor: at_the_door(record),
                body: read_of(record),
            });
        }
        let (record, action, how_many, ends) = MOVES[rng.choose(MOVES.len())];
        Some(Request {
            actor: at_the_door(record),
            body: self.ask(record, action, how_many, ends),
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let Event::Answered { actor, body, reply, .. } = event else {
            return Ok(());
        };
        self.answered.insert(body.clone());
        // The seed can aim a request at another actor, whose answer says nothing of this one's weight.
        if let Ok(asked) = ReadRequest::from_bytes(body) {
            return if at_the_door(asked.id.as_str()) == *actor {
                Self::judge_read(&asked, event)
            } else {
                Ok(())
            };
        }
        let Some(ends) = self.must.get(&(actor.clone(), body.clone())) else {
            return Ok(());
        };
        let heard = MoveReply::from_bytes(reply).map_err(|why| format!("a move's reply: {why:?}"))?;
        let fine = matches!(
            (ends, &heard),
            (Ends::Applied, MoveReply::Applied { .. } | MoveReply::Replayed { .. })
                | (
                    Ends::EngineError,
                    MoveReply::Refused {
                        reason: RefusedFor::EngineError { .. },
                    },
                )
        );
        if fine {
            Ok(())
        } else {
            Err(format!("a move that must end as {ends:?} answered {heard:?}"))
        }
    }
}

fn answered(sim: &mut Sim<ScaleApp>, weighing: &mut Weighing, actor: &str, body: &[u8]) -> Result<(), Failure> {
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let from = up.first().copied().unwrap_or(1);
    sim.send(from, actor, body, weighing)?;
    sim.drive(weighing, |_| true, |_| false)?;
    if weighing.answered.contains(body) {
        return Ok(());
    }
    Err(Failure {
        seed: 0,
        transition: sim.world().transition(),
        message: format!("{actor} did not answer with no fault drawn"),
        trace: sim.trace_hash(),
    })
}

fn opened(record: &str, key: u64) -> Vec<u8> {
    let asked = MoveRequest {
        key: format!("open-{key}"),
        ..request_of(
            record,
            SCALE,
            OPEN,
            &alice(),
            vec![(LOAD.to_owned(), Value::List(vec![]))],
        )
    };
    asked.to_bytes().expect("a move here has a form")
}

fn script(sim: &mut Sim<ScaleApp>, weighing: &mut Weighing) -> Result<(), Failure> {
    for (at, record) in [SMALL, BIG].into_iter().enumerate() {
        let body = opened(record, u64::try_from(at).unwrap_or(0));
        weighing.must.insert((at_the_door(record), body.clone()), Ends::Applied);
        answered(sim, weighing, &at_the_door(record), &body)?;
    }
    let fill = weighing.ask(BIG, FILL, MANY, Ends::Applied);
    answered(sim, weighing, &at_the_door(BIG), &fill)?;
    for (record, action, how_many, ends) in MOVES {
        let body = weighing.ask(record, action, how_many, ends);
        answered(sim, weighing, &at_the_door(record), &body)?;
    }
    for record in [SMALL, BIG] {
        answered(sim, weighing, &at_the_door(record), &read_of(record))?;
    }
    sim.run(weighing)
}

fn on_the_small_budget(seed: u64) -> Ending {
    let mut weighing = Weighing::default();
    let mut sim = match Sim::<ScaleApp>::start(seed, Options::default(), &mut weighing) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    match script(&mut sim, &mut weighing) {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn past_the_ceiling(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_request_is_weighed_before_it_is_read");
    let asked = |action: &str, how_many, ends| Asked {
        actor: at_the_door(SMALL),
        request: request_of(SMALL, SCALE, action, &alice(), items(how_many)),
        ends,
    };
    let opens = [Asked {
        actor: at_the_door(SMALL),
        request: request_of(
            SMALL,
            SCALE,
            OPEN,
            &alice(),
            vec![(LOAD.to_owned(), Value::List(vec![]))],
        ),
        ends: Ends::Applied,
    }];
    let moves = vec![
        asked(PAST_THE_CEILING, FEW, Ends::Applied),
        asked(PAST_THE_CEILING, ITEMS_PAST_THE_CEILING, Ends::EngineError),
    ];
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<PastTheCeilingApp>(seed, Options::default(), &opens, moves, &walk)
}

pub fn run(seed: u64) -> Ending {
    let first = on_the_small_budget(seed);
    if first.failed.is_some() {
        return first;
    }
    let second = past_the_ceiling(seed);
    Ending {
        trace: folded(&[first.trace, second.trace.clone()]),
        failed: second.failed,
    }
}
