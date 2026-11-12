//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! When more than one statement fails to evaluate on one ask, the move ends as an engine error that names one of them,
//! and which one never turns on the order a bundle lists them in, or on the order Cedar hands its errors back in, which
//! its own API says to read as unordered. Two bundles hold the same statements, one in the other's order, and each is
//! served on its own run of the seed. Each is asked the same move, under which both of its forbids overflow: each ends
//! as an engine error, and both name the same statement. Beside it each decides a clean move the same way, so the door
//! decides.
use std::collections::BTreeMap;

use super::ledger::alice;
use super::twins::{a_move, actor_of, caller_key, field, name, opening, record_type, request_of, statement};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{Decision, Policy, Statement, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{MoveMachine, MoveReply, RefusedFor};
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Event, Failure, Options, Scenario, Schedule, Sim, World};

const ACCOUNT: &str = "Account";
const OPEN: &str = "AccountOpen";
const BUMP: &str = "Bump";
const INPUT: &str = "n";
const LINE: i128 = 100;
/// Amounts and inputs the evaluator's integers hold, whose sum, and so whose sum with the input again, they do not.
const OVERFLOWING: [(i128, i128); 3] = [(1 << 62, 1 << 62), ((1 << 62) + 7, (1 << 62) - 3), ((1 << 63) - 1, 1)];
const PAST_ANY_LEASE_MS: u64 = 25_000;

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn past_the_line(one: Expr) -> Expr {
    Expr::Binary(BinaryOp::Greater, Box::new(one), Box::new(Expr::Literal(number(LINE))))
}

fn plus(one: Expr, other: Expr) -> Expr {
    Expr::Binary(BinaryOp::Add, Box::new(one), Box::new(other))
}

/// A permit of both moves, and two forbids of `Bump` that each add the move's input to the account's amount, the
/// second adding it twice, so both overflow together.
fn statements() -> [Statement; 3] {
    let person = || Who::Caller(CallerKind::Person);
    let amount = || Expr::Field {
        of: Box::new(Expr::This),
        record: name(ACCOUNT),
        field: name("amount"),
    };
    let input = || Expr::Input(name(INPUT));
    [
        statement(Decision::Permit, person(), ACCOUNT, &[OPEN, BUMP], None),
        statement(
            Decision::Forbid,
            person(),
            ACCOUNT,
            &[BUMP],
            Some(past_the_line(plus(amount(), input()))),
        ),
        statement(
            Decision::Forbid,
            person(),
            ACCOUNT,
            &[BUMP],
            Some(past_the_line(plus(plus(amount(), input()), input()))),
        ),
    ]
}

/// The app, with its two forbids in the order given or the other one.
fn app(reversed: bool) -> App {
    let amount: BTreeMap<Name, Type> = [(name("amount"), Type::Int)].into();
    let [permit, one, other] = statements();
    let statements = if reversed {
        vec![permit, other, one]
    } else {
        vec![permit, one, other]
    };
    App {
        records: vec![record_type(ACCOUNT, [field("amount", Type::Int)])],
        actions: vec![
            opening(OPEN, ACCOUNT, &amount),
            a_move(BUMP, ACCOUNT, vec![caller_key(INPUT, Type::Int)]),
        ],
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

/// The forbids as the bundle lists them.
#[derive(Debug)]
struct Listed;
impl MakesMachine for Listed {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(false), Authority::default(), POLICY_WORK.value())
    }
}

/// The forbids the other way round.
#[derive(Debug)]
struct Reversed;
impl MakesMachine for Reversed {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(true), Authority::default(), POLICY_WORK.value())
    }
}

/// What the script is asking, and what it was answered.
#[derive(Debug, Default)]
struct Ear {
    awaited: Option<Vec<u8>>,
    reply: Option<Vec<u8>>,
}

impl Scenario for Ear {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event
            && self.awaited.as_deref() == Some(body.as_slice())
        {
            self.reply = Some(reply.clone());
        }
        Ok(())
    }
}

fn stopped<M: MakesMachine>(sim: &Sim<M>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// What this move on this account is answered, with no fault drawn.
fn answer<M: MakesMachine>(
    (sim, ear, seed): (&mut Sim<M>, &mut Ear, u64),
    account: &str,
    (action, key, value): (&str, &str, i128),
) -> Result<MoveReply, Failure> {
    let mut request = request_of(
        account,
        ACCOUNT,
        action,
        &alice(),
        vec![(key.to_owned(), number(value))],
    );
    request.key = format!("{action}-{account}-{value}");
    let body = request
        .to_bytes()
        .map_err(|why| stopped(sim, seed, format!("{action} has no form: {why:?}")))?;
    let from = sim.world().nodes().first().map_or(1, |node| node.id());
    ear.awaited = Some(body.clone());
    ear.reply = None;
    sim.send(from, &actor_of((ACCOUNT, account)), &body, ear)?;
    sim.drive(ear, |_| true, |_| false)?;
    if ear.reply.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(|node| node.id()).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, ear)?;
    }
    let reply = ear
        .reply
        .take()
        .ok_or_else(|| stopped(sim, seed, format!("{action} on {account} was never answered")))?;
    MoveReply::from_bytes(&reply).map_err(|why| stopped(sim, seed, format!("{action}'s answer does not read: {why:?}")))
}

/// What the engine error of the overflowing move names, under this order of the statements, and the run's trace.
fn named_under<M: MakesMachine>(
    seed: u64,
    account: &str,
    (amount, input): (i128, i128),
) -> Result<(String, String), Failure> {
    let mut ear = Ear::default();
    let mut sim = Sim::<M>::start(seed, Options::default(), &mut ear)?;
    let run = (&mut sim, &mut ear, seed);
    let opened = answer(run, account, (OPEN, "amount", 5))?;
    if !matches!(opened, MoveReply::Applied { .. }) {
        return Err(stopped(&sim, seed, format!("opening {account} answered {opened:?}")));
    }
    let clean = answer((&mut sim, &mut ear, seed), account, (BUMP, INPUT, 1))?;
    if !matches!(clean, MoveReply::Applied { .. }) {
        return Err(stopped(
            &sim,
            seed,
            format!("a Bump no forbid holds of answered {clean:?}"),
        ));
    }
    let big = format!("{account}-big");
    let opened = answer((&mut sim, &mut ear, seed), &big, (OPEN, "amount", amount))?;
    if !matches!(opened, MoveReply::Applied { .. }) {
        return Err(stopped(&sim, seed, format!("opening {big} answered {opened:?}")));
    }
    match answer((&mut sim, &mut ear, seed), &big, (BUMP, INPUT, input))? {
        MoveReply::Refused {
            reason: RefusedFor::EngineError { why },
        } => Ok((why, sim.trace_hash())),
        other => Err(stopped(
            &sim,
            seed,
            format!("a Bump under which both forbids overflow must end as an engine error, and it answered {other:?}"),
        )),
    }
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "an_engine_error_names_one_statement_in_any_order");
    let account = format!("acct-{}", rng.choose(1_000));
    let overflowing = OVERFLOWING[rng.choose(OVERFLOWING.len())];
    let (listed, listed_trace) = match named_under::<Listed>(seed, &account, overflowing) {
        Ok(named) => named,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let (reversed, reversed_trace) = match named_under::<Reversed>(seed, &account, overflowing) {
        Ok(named) => named,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let trace = format!("{listed_trace}{reversed_trace}");
    if listed != reversed {
        return Ending::failed(
            trace,
            format!(
                "two statements that both failed named one as the bundle listed them and the other the other way round: {listed:?}, then {reversed:?}"
            ),
        );
    }
    if !listed.contains("statement_") {
        return Ending::failed(trace, format!("the engine error names no statement: {listed:?}"));
    }
    Ending::passed(trace)
}
