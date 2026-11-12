//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! A statement can say what Cedar has no form for, and a condition is the one thing that keeps a statement from
//! applying to every move it names. So each such condition must end the move with a typed engine error, whatever
//! stands beside it: as the only permit, where dropping it would apply the move and reading it as false would refuse
//! it; as a forbid under a permit that matches, where dropping it would refuse the move and reading it as false would
//! apply it; and as a permit beside a permit that matches, where skipping it would apply the move. Beside these the
//! same statements decide a condition Cedar does have, so the door decides, and a door that errors on everything
//! fails too.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, BindOp, CalendarPart, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::{Decision, Policy, Statement, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::MoveMachine;
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Options, Schedule};

use super::judge::{Asked, Ends, run_moves, shuffled};
use super::ledger::alice;
use super::twins::{a_move, actor_of, caller_key, field, name, opening, record_type, request_of, statement};
use crate::Ending;

const GAUGE: &str = "Gauge";
const OPEN: &str = "GaugeOpen";
/// A move with a condition Cedar has, which a number past `LINE` passes.
const CLEAN: &str = "Clean";
const INPUT: &str = "n";
const LEVEL: &str = "level";
const LINE: i128 = 100;
const RECORD: &str = "g0";
/// Which statements stand around a condition, each named as its move is.
const ONLY_PERMIT: &str = "OnlyPermit";
const UNDER_PERMIT: &str = "UnderPermit";
const BESIDE_PERMIT: &str = "BesidePermit";

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn input() -> Box<Expr> {
    Box::new(Expr::Input(name(INPUT)))
}

fn truth(value: bool) -> Box<Expr> {
    Box::new(Expr::Literal(Value::Bool(value)))
}

fn two(op: BinaryOp, one: Box<Expr>, other: Box<Expr>) -> Expr {
    Expr::Binary(op, one, other)
}

fn on_input(op: UnaryOp) -> Expr {
    Expr::Unary(op, input())
}

/// One form Cedar has none for, each of those a statement's condition can hold.
fn the_operators() -> Vec<(&'static str, Expr)> {
    let held = || name("held");
    let on_two = |op| two(op, input(), input());
    vec![
        ("Bound", Expr::Bound(held())),
        ("Table", Expr::Table(name(GAUGE))),
        ("NextTable", Expr::NextTable(name(GAUGE))),
        (
            "With",
            Expr::With {
                of: Box::new(Expr::This),
                field: name(LEVEL),
                value: input(),
            },
        ),
        ("MakeMap", Expr::MakeMap(vec![(*input(), *input())])),
        (
            "Put",
            Expr::Put {
                map: input(),
                key: input(),
                value: input(),
            },
        ),
        (
            "Match",
            Expr::Match {
                on: input(),
                arms: vec![],
            },
        ),
        (
            "Bind",
            Expr::Bind {
                op: BindOp::Exists,
                over: input(),
                bound: held(),
                body: truth(true),
            },
        ),
        (
            "Fold",
            Expr::Fold {
                over: input(),
                start: input(),
                total: held(),
                bound: name("each"),
                body: truth(true),
            },
        ),
        (
            "Format",
            Expr::Format {
                template: "at {}".into(),
                values: vec![*input()],
            },
        ),
        (
            "CronNext",
            Expr::CronNext {
                timer: held(),
                after: input(),
            },
        ),
        ("Digest", Expr::Digest(input())),
        (
            "Calendar",
            Expr::Calendar {
                part: CalendarPart::Year,
                of: input(),
            },
        ),
        ("Size", on_input(UnaryOp::Size)),
        ("Length", on_input(UnaryOp::Length)),
        ("Head", on_input(UnaryOp::Head)),
        ("Tail", on_input(UnaryOp::Tail)),
        ("Keys", on_input(UnaryOp::Keys)),
        ("PersonOfAValue", on_input(UnaryOp::PersonOf)),
        ("Divide", on_two(BinaryOp::Divide)),
        ("Remainder", on_two(BinaryOp::Remainder)),
        ("Union", on_two(BinaryOp::Union)),
        ("Intersection", on_two(BinaryOp::Intersection)),
        ("Difference", on_two(BinaryOp::Difference)),
        ("Append", on_two(BinaryOp::Append)),
        ("Concat", on_two(BinaryOp::Concat)),
        ("At", on_two(BinaryOp::At)),
        ("Get", on_two(BinaryOp::Get)),
        ("ChildId", on_two(BinaryOp::ChildId)),
        ("PastTheEvaluator", Expr::Literal(number(1 << 80))),
    ]
}

/// The same form deep in what Cedar does have, where each branch that reaches it decides the condition.
fn the_nestings(no_form: &Expr) -> Vec<(&'static str, Expr)> {
    let part = || Box::new(no_form.clone());
    vec![
        ("InNot", Expr::Unary(UnaryOp::Not, part())),
        ("InAnd", Expr::Many(ManyOp::And, vec![*truth(true), *part()])),
        ("InOr", Expr::Many(ManyOp::Or, vec![*truth(false), *part()])),
        ("InImplies", two(BinaryOp::Implies, truth(true), part())),
        ("InEqual", two(BinaryOp::Equal, input(), part())),
        (
            "InIf",
            Expr::If {
                condition: truth(true),
                then: part(),
                otherwise: truth(true),
            },
        ),
        (
            "InRecord",
            two(
                BinaryOp::Equal,
                Box::new(Expr::MakeRecord([(name(LEVEL), *part())].into())),
                input(),
            ),
        ),
        (
            "InVariant",
            two(
                BinaryOp::Equal,
                Box::new(Expr::Variant {
                    name: name("Some"),
                    payload: Some(part()),
                }),
                input(),
            ),
        ),
        (
            "InSet",
            two(
                BinaryOp::Contains,
                Box::new(Expr::Many(ManyOp::MakeSet, vec![*part()])),
                input(),
            ),
        ),
        (
            "InList",
            two(
                BinaryOp::Equal,
                Box::new(Expr::Many(ManyOp::MakeList, vec![*part()])),
                input(),
            ),
        ),
    ]
}

fn the_conditions() -> Vec<(String, Expr)> {
    let operators = the_operators();
    let nested = operators
        .first()
        .map(|(_, no_form)| the_nestings(no_form))
        .unwrap_or_default();
    let all = operators.into_iter().chain(nested);
    all.map(|(tag, condition)| (tag.to_owned(), condition)).collect()
}

fn the_move(tag: &str, around: &str) -> String {
    format!("{tag}{around}")
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let person = || Who::Caller(CallerKind::Person);
    let on = |decision, actions: &[&str], condition| statement(decision, person(), GAUGE, actions, condition);
    let past_the_line = two(BinaryOp::Greater, input(), Box::new(Expr::Literal(number(LINE))));
    let mut statements = vec![on(Permit, &[OPEN], None), on(Permit, &[CLEAN], Some(past_the_line))];
    for (tag, condition) in the_conditions() {
        let only = the_move(&tag, ONLY_PERMIT);
        let under = the_move(&tag, UNDER_PERMIT);
        let beside = the_move(&tag, BESIDE_PERMIT);
        statements.push(on(Permit, &[&only], Some(condition.clone())));
        statements.push(on(Permit, &[&under, &beside], None));
        statements.push(on(Forbid, &[&under], Some(condition.clone())));
        statements.push(on(Permit, &[&beside], Some(condition)));
    }
    statements
}

fn app() -> App {
    let level: BTreeMap<Name, Type> = [(name(LEVEL), Type::Int)].into();
    let with_number = |called: &str| a_move(called, GAUGE, vec![caller_key(INPUT, Type::Int)]);
    let mut actions = vec![opening(OPEN, GAUGE, &level), with_number(CLEAN)];
    for (tag, _) in the_conditions() {
        for around in [ONLY_PERMIT, UNDER_PERMIT, BESIDE_PERMIT] {
            actions.push(with_number(&the_move(&tag, around)));
        }
    }
    App {
        records: vec![record_type(GAUGE, [field(LEVEL, Type::Int)])],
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
            statements: statements(),
        },
        limits: vec![],
    }
}

/// The machine of the app of gauges, as a host makes one.
#[derive(Debug)]
struct GaugeApp;
impl MakesMachine for GaugeApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), Authority::default(), POLICY_WORK.value())
    }
}

fn asked(action: &str, value: i128, ends: Ends) -> Asked {
    Asked {
        actor: actor_of((GAUGE, RECORD)),
        request: request_of(RECORD, GAUGE, action, &alice(), vec![(INPUT.to_owned(), number(value))]),
        ends,
    }
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_condition_with_no_form_is_never_dropped");
    let opens = [Asked {
        actor: actor_of((GAUGE, RECORD)),
        request: request_of(RECORD, GAUGE, OPEN, &alice(), vec![(LEVEL.to_owned(), number(1))]),
        ends: Ends::Applied,
    }];
    let mut moves = vec![
        asked(CLEAN, LINE + 1, Ends::Applied),
        asked(CLEAN, LINE, Ends::PolicyRefused),
    ];
    for (tag, _) in the_conditions() {
        for around in [ONLY_PERMIT, UNDER_PERMIT, BESIDE_PERMIT] {
            moves.push(asked(&the_move(&tag, around), 1, Ends::EngineError));
        }
    }
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<GaugeApp>(seed, Options::default(), &opens, moves, &walk)
}
