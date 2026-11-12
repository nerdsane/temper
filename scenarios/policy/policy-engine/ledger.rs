//! The app engine errors' scenarios share (S-AUTH-11): accounts, whose statements read a number a move brings
//! or an account holds, and moves that bring a value too large, too deep or too much.
//!
//! The evaluator's integers stop where the IR's do not, so a statement fed a number past them errors though it
//! is well typed, and adding two that fit can overflow. Each move here has a clean case beside each erroring
//! one, so a door that errors on everything, and one that decides nothing, both fail.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{Decision, Policy, Statement, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Count, POLICY_REQUEST_DEPTH, POLICY_WORK, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{MoveMachine, MoveRequest};
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::Schedule;

use super::judge::{Asked, Ends, armings, names_of};
use super::twins::{a_move, actor_of, caller_key, field, name, opening, record_type, request_of, statement};

const ACCOUNT: &str = "Account";
pub const OPEN: &str = "AccountOpen";
/// A statement of `Spend` forbids it when its input is past `LINE`, under a permit.
pub const SPEND: &str = "Spend";
/// A statement of `Bump` forbids it when the account's amount and its input add up past `LINE`, under a permit.
pub const BUMP: &str = "Bump";
/// `Deny` is forbidden outright, and a second forbid reads its input.
pub const DENY: &str = "Deny";
/// `Claim` has one statement, a permit that reads its input.
pub const CLAIM: &str = "Claim";
/// `Peek` is permitted, and reads nothing.
pub const PEEK: &str = "Peek";
/// `Nobody` has no statement, so a look at it writes nothing.
pub const NOBODY: &str = "Nobody";
/// Permitted moves with a list, nested or not, that no statement reads.
pub const LOAD: &str = "Load";
pub const INGEST_SHALLOW: &str = "IngestShallow";
pub const INGEST_OVER: &str = "IngestOver";
pub const INGEST_DEEPEST: &str = "IngestDeepest";
/// Those again, each forbidden outright.
pub const LOAD_BANNED: &str = "LoadBanned";
pub const BANNED_SHALLOW: &str = "BannedShallow";
pub const BANNED_OVER: &str = "BannedOver";

pub const INPUT: &str = "n";
pub const LINE: i128 = 100;
pub const UNDER_THE_LINE: i128 = 5;
pub const PAST_THE_LINE: i128 = 500;
/// An amount the evaluator's integers hold, and whose double they do not.
pub const HALF_OF_WHAT_OVERFLOWS: i128 = 1 << 62;
/// Numbers the IR holds and the evaluator's integers do not.
const PAST_THE_EVALUATOR: [i128; 5] = [1 << 63, 1 << 64, 1 << 80, -(1 << 63) - 1, -(1 << 80)];

/// A nested value's levels, its leaf among them.
const SHALLOW_MARGIN: u64 = 8;
pub const ALICE: &str = "alice";
pub const SMALL: &str = "small";
pub const LARGE: &str = "large";

fn levels_shallow() -> u64 {
    POLICY_REQUEST_DEPTH.value().0 - SHALLOW_MARGIN
}
fn levels_over() -> u64 {
    POLICY_REQUEST_DEPTH.value().0 + SHALLOW_MARGIN
}
/// As deep as a request's form can go, with its own levels above.
fn levels_deepest() -> u64 {
    RECURSION.value().0 - 4
}

fn nested_type(levels: u64) -> Type {
    (1..levels).fold(Type::Text, |inner, _| Type::List(Box::new(inner)))
}

fn nested_value(levels: u64) -> Value {
    (1..levels).fold(Value::Text("deep".into()), |inner, _| Value::List(vec![inner]))
}

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

/// A number no evaluator of 64 bits holds, this seed's.
pub fn past_the_evaluator(rng: &mut Schedule) -> i128 {
    PAST_THE_EVALUATOR[rng.choose(PAST_THE_EVALUATOR.len())]
}

fn past_the_line(one: Expr) -> Expr {
    let line = Expr::Literal(number(LINE));
    Expr::Binary(BinaryOp::Greater, Box::new(one), Box::new(line))
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let person = || Who::Caller(CallerKind::Person);
    let input = || Expr::Input(name(INPUT));
    let amount_and_input = Expr::Binary(
        BinaryOp::Add,
        Box::new(Expr::Field {
            of: Box::new(Expr::This),
            record: name(ACCOUNT),
            field: name("amount"),
        }),
        Box::new(input()),
    );
    let on = |decision, actions: &[&str], condition| statement(decision, person(), ACCOUNT, actions, condition);
    vec![
        on(
            Permit,
            &[
                OPEN,
                PEEK,
                SPEND,
                BUMP,
                INGEST_SHALLOW,
                INGEST_OVER,
                INGEST_DEEPEST,
                LOAD,
            ],
            None,
        ),
        on(Forbid, &[SPEND], Some(past_the_line(input()))),
        on(Forbid, &[BUMP], Some(past_the_line(amount_and_input))),
        on(Forbid, &[DENY], None),
        on(Forbid, &[DENY], Some(past_the_line(input()))),
        on(Permit, &[CLAIM], Some(past_the_line(input()))),
        on(Permit, &[LOAD_BANNED, BANNED_SHALLOW, BANNED_OVER], None),
        on(Forbid, &[LOAD_BANNED, BANNED_SHALLOW, BANNED_OVER], None),
    ]
}

/// The app.
fn app() -> App {
    let amount: BTreeMap<Name, Type> = [(name("amount"), Type::Int)].into();
    let with_number = |called: &str| a_move(called, ACCOUNT, vec![caller_key(INPUT, Type::Int)]);
    let with_payload =
        |called: &str, levels: u64| a_move(called, ACCOUNT, vec![caller_key(INPUT, nested_type(levels))]);
    let with_list = |called: &str| {
        a_move(
            called,
            ACCOUNT,
            vec![caller_key(INPUT, Type::List(Box::new(Type::Text)))],
        )
    };
    let (arming, timers) = armings(&with_number(SPEND));
    let mut statements = statements();
    let person = Who::Caller(CallerKind::Person);
    statements.push(statement(Decision::Permit, person, ACCOUNT, &names_of(&arming), None));
    let mut actions = arming;
    actions.extend([
        opening(OPEN, ACCOUNT, &amount),
        with_number(SPEND),
        with_number(BUMP),
        with_number(DENY),
        with_number(CLAIM),
        a_move(PEEK, ACCOUNT, vec![]),
        a_move(NOBODY, ACCOUNT, vec![]),
        with_list(LOAD),
        with_list(LOAD_BANNED),
        with_payload(INGEST_SHALLOW, levels_shallow()),
        with_payload(INGEST_OVER, levels_over()),
        with_payload(INGEST_DEEPEST, levels_deepest()),
        with_payload(BANNED_SHALLOW, levels_shallow()),
        with_payload(BANNED_OVER, levels_over()),
    ]);
    App {
        records: vec![record_type(ACCOUNT, [field("amount", Type::Int)])],
        actions,
        rules: vec![],
        timers,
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

/// The accounts' app, with what a host gives it at most for one evaluation.
#[derive(Debug)]
pub struct LedgerApp;
impl MakesMachine for LedgerApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), Authority::default(), POLICY_WORK.value())
    }
}

/// More than a small request costs under these statements, and less than a list of `ITEMS_PAST_TIGHT` does.
const TIGHT: Count = Count(1_024);
pub const ITEMS_PAST_TIGHT: usize = 4_096;
pub const ITEMS_SMALL: usize = 4;

/// The accounts' app, on a tight budget.
#[derive(Debug)]
pub struct TightApp;
impl MakesMachine for TightApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), Authority::default(), TIGHT)
    }
}

pub fn alice() -> Principal {
    let alice = OpaqueId::new(ALICE.to_owned());
    Principal::verified(CallerKind::Person, alice.clone(), Some(alice))
}

fn request(action: &str, account: &str, input: Vec<(String, Value)>) -> MoveRequest {
    request_of(account, ACCOUNT, action, &alice(), input)
}

/// The first move of an account with this amount.
pub fn open(account: &str, amount: i128) -> Asked {
    let input = vec![("amount".to_owned(), number(amount))];
    Asked {
        actor: actor_of((ACCOUNT, account)),
        request: request(OPEN, account, input),
        ends: Ends::Applied,
    }
}

/// A move of an account that brings this number.
pub fn with_number(action: &str, account: &str, value: i128, ends: Ends) -> Asked {
    Asked {
        actor: actor_of((ACCOUNT, account)),
        request: request(action, account, vec![(INPUT.to_owned(), number(value))]),
        ends,
    }
}

/// A move of an account that brings a list of this many items.
pub fn with_items(action: &str, account: &str, items: usize, ends: Ends) -> Asked {
    let list = (0..items).map(|_| Value::Text("item".into())).collect();
    Asked {
        actor: actor_of((ACCOUNT, account)),
        request: request(action, account, vec![(INPUT.to_owned(), Value::List(list))]),
        ends,
    }
}

/// A move of an account that brings the nesting its action declares.
pub fn with_nesting(action: &str, account: &str, ends: Ends) -> Asked {
    let levels = match action {
        INGEST_SHALLOW | BANNED_SHALLOW => levels_shallow(),
        INGEST_OVER | BANNED_OVER => levels_over(),
        _ => levels_deepest(),
    };
    Asked {
        actor: actor_of((ACCOUNT, account)),
        request: request(action, account, vec![(INPUT.to_owned(), nested_value(levels))]),
        ends,
    }
}

/// A move of an account that brings nothing.
pub fn plain(action: &str, account: &str, ends: Ends) -> Asked {
    Asked {
        actor: actor_of((ACCOUNT, account)),
        request: request(action, account, vec![]),
        ends,
    }
}

/// A look at an account: a move nothing lets through, which writes nothing.
pub fn look(account: &str) -> Asked {
    plain(NOBODY, account, Ends::PolicyRefused)
}
