//! covers = ["S-POLICY-02"]
//! route = "dst"
//!
//! A statement's condition decides what it says, whichever way Cedar holds it. Each form Cedar has is asked on both
//! sides of what it says, at its boundary and with a negative number where a sign could be lost, both as a permit,
//! where reading it wrong lets a caller through or stops one, and as a forbid under a permit that matches, where
//! reading it wrong does the same the other way. What the answers must be is written here by hand: no second reading of
//! a condition stands beside the door's. A time between two times is the count between them whichever comes first, as
//! the step reads it, so a forbid that says how long ago a record was made is not read as a negative number. A caller's
//! kind reads as that kind and no other, and a principal, a person, no person and a record's id each read as what they
//! are. A condition reads a record as it was before the move, and a first move's as the move would make it.
use std::collections::BTreeMap;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::{Decision, Policy, Statement, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::Stamp;
use temper_ir::limits::{Bytes as Size, POLICY_WORK};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::MoveMachine;
use temper_kernel::policy::Authority;
use temper_policy::machine_for;
use temper_sim::{Failure, NodeView, Options, Schedule, Sim};

use super::judge::{Asked, Ends, FromList, Judge, ask, shuffled};
use super::ledger::alice;
use super::twins::{
    AGENT_OF_ALICE, ALICE, NOBODY, ROOT, SERVICE, a_move, actor_of, caller, caller_key, field, name, opening,
    record_type, request_of, statement,
};
use crate::Ending;
use crate::workload::ending;

const DIAL: &str = "Dial";
const OPEN: &str = "DialOpen";
const TOUCH: &str = "DialTouch";
const INPUT: &str = "n";
const THE_BLOB: &str = "b";
const LEVEL: &str = "level";
/// Where a table's moves run.
const RECORD: &str = "d0";
/// Written once more than it was made.
const TOUCHED: &str = "d1";
/// Written only when it was made.
const UNTOUCHED: &str = "d2";
/// The name of the move that forbids what a condition says, by the name of the one that permits it.
const FORBIDDEN: &str = "Barred";
const SOME: &str = "Some";
/// A first move a condition lets through only for a record it would make with a large level.
const OPEN_IF_LARGE: &str = "OpenIfLarge";
/// A move that takes the level on from what a condition reads it to be before.
const RAISE_ONCE: &str = "RaiseOnce";
/// Where those run.
const LARGE: &str = "d3";
const NOT_LARGE: &str = "d4";
const RAISED: &str = "d5";
/// Long enough for a commit's time to differ from an earlier one's, which it need not otherwise.
const A_WHILE_MS: u64 = 2_000;

fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn lit(value: i128) -> Expr {
    Expr::Literal(number(value))
}

fn n() -> Expr {
    Expr::Input(name(INPUT))
}

fn two(op: BinaryOp, one: Expr, other: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(other))
}

fn many(op: ManyOp, items: Vec<Expr>) -> Expr {
    Expr::Many(op, items)
}

fn now() -> Expr {
    Expr::Context(Context::Now)
}

fn stamp(which: Stamp) -> Expr {
    Expr::Stamp {
        of: Box::new(Expr::This),
        which,
    }
}

fn ms(value: i128) -> Expr {
    Expr::Literal(Value::Milliseconds(Int::from_i128(value)))
}

/// A condition, what its input holds it for, and what it does not.
struct Says {
    tag: &'static str,
    condition: Expr,
    holds: &'static [i128],
    fails: &'static [i128],
}

const fn says(tag: &'static str, condition: Expr, holds: &'static [i128], fails: &'static [i128]) -> Says {
    Says {
        tag,
        condition,
        holds,
        fails,
    }
}

fn comparisons() -> Vec<Says> {
    use BinaryOp::{Equal, Greater, GreaterOrEqual, Less, LessOrEqual, NotEqual};
    vec![
        says("Less", two(Less, n(), lit(100)), &[99, -100], &[100, 101]),
        says("AtMost", two(LessOrEqual, n(), lit(100)), &[99, 100, -101], &[101]),
        says("More", two(Greater, n(), lit(100)), &[101], &[100, 99, -101]),
        says("AtLeast", two(GreaterOrEqual, n(), lit(100)), &[100, 101], &[99, -100]),
        says("Same", two(Equal, n(), lit(100)), &[100], &[99, -100]),
        says("Other", two(NotEqual, n(), lit(100)), &[99, -100], &[100]),
        says("BelowZero", two(Less, n(), lit(-10)), &[-11], &[-10, 11]),
    ]
}

fn arithmetic() -> Vec<Says> {
    use BinaryOp::{Add, Equal, Multiply, Subtract};
    vec![
        says("Plus", two(Equal, two(Add, n(), lit(1)), lit(101)), &[100], &[99, 101]),
        says("Minus", two(Equal, two(Subtract, n(), lit(1)), lit(99)), &[100], &[101]),
        says(
            "Times",
            two(Equal, two(Multiply, n(), lit(3)), lit(300)),
            &[100],
            &[97, 101],
        ),
        says(
            "Negated",
            two(Equal, Expr::Unary(UnaryOp::Negate, Box::new(n())), lit(5)),
            &[-5],
            &[5],
        ),
    ]
}

fn connectives() -> Vec<Says> {
    use BinaryOp::{Equal, Greater, Iff, Implies, Less, NotEqual};
    let positive = || two(Greater, n(), lit(0));
    let small = || two(Less, n(), lit(10));
    let is = |value| two(Equal, n(), lit(value));
    vec![
        says("Negation", Expr::Unary(UnaryOp::Not, Box::new(is(100))), &[1], &[100]),
        says("Implying", two(Implies, positive(), small()), &[5, -1], &[20]),
        says("BothOrNeither", two(Iff, positive(), small()), &[5], &[20, -1]),
        says(
            "Either",
            Expr::If {
                condition: Box::new(positive()),
                then: Box::new(small()),
                otherwise: Box::new(two(Less, n(), lit(-10))),
            },
            &[5, -20],
            &[20, -5],
        ),
        says(
            "AllThree",
            many(ManyOp::And, vec![positive(), small(), two(NotEqual, n(), lit(5))]),
            &[3],
            &[5, -1, 20],
        ),
        says(
            "AnyThree",
            many(ManyOp::Or, vec![is(1), is(2), is(3)]),
            &[1, 2, 3],
            &[4],
        ),
        says("AllOfNothing", many(ManyOp::And, vec![]), &[1], &[]),
        says("AnyOfNothing", many(ManyOp::Or, vec![]), &[], &[1]),
    ]
}

fn collections() -> Vec<Says> {
    use BinaryOp::{Contains, Equal, IsSubset};
    let the_set = || many(ManyOp::MakeSet, vec![lit(1), lit(2), lit(3)]);
    let list_of = |items: Vec<i128>| Expr::Literal(Value::List(items.into_iter().map(number).collect()));
    let some_of = |value| {
        Expr::Literal(Value::Sum {
            variant: name(SOME),
            payload: Some(Box::new(number(value))),
        })
    };
    let some_n = Expr::Variant {
        name: name(SOME),
        payload: Some(Box::new(n())),
    };
    let record_of_n = Expr::MakeRecord([(name(LEVEL), n())].into());
    let record_of_five = Expr::Literal(Value::Record([(name(LEVEL), number(5))].into()));
    vec![
        says("InTheSet", two(Contains, the_set(), n()), &[2], &[9]),
        says(
            "WithinTheSet",
            two(IsSubset, many(ManyOp::MakeSet, vec![n()]), the_set()),
            &[1],
            &[9],
        ),
        says(
            "ListInOrder",
            two(Equal, many(ManyOp::MakeList, vec![n(), lit(7)]), list_of(vec![1, 7])),
            &[1],
            &[2, 7],
        ),
        says("VariantWithPayload", two(Equal, some_n, some_of(5)), &[5], &[6]),
        says("RecordOfIt", two(Equal, record_of_n, record_of_five), &[5], &[6]),
    ]
}

fn the_table() -> Vec<Says> {
    let mut table = comparisons();
    table.extend(arithmetic());
    table.extend(connectives());
    table.extend(collections());
    table
}

fn barred(tag: &str) -> String {
    format!("{tag}{FORBIDDEN}")
}

/// Conditions on a record's own times and what the kernel says the time is. Each holds on any record but for the two
/// that say it was written since it was made.
fn about_time() -> Vec<(&'static str, Expr)> {
    use BinaryOp::{Greater, GreaterOrEqual, Less, LessOrEqual, TimeBetween, TimePlus};
    vec![
        ("NowIsAfter", two(GreaterOrEqual, now(), stamp(Stamp::Created))),
        ("PlusIsLater", two(Greater, two(TimePlus, now(), ms(1_000)), now())),
        (
            "SinceMade",
            two(GreaterOrEqual, two(TimeBetween, stamp(Stamp::Created), now()), ms(0)),
        ),
        (
            "SinceMadeTheOtherWay",
            two(GreaterOrEqual, two(TimeBetween, now(), stamp(Stamp::Created)), ms(0)),
        ),
        (
            "NoLongerAgoThanForever",
            two(LessOrEqual, two(TimeBetween, stamp(Stamp::Created), now()), ms(1 << 60)),
        ),
        (
            "NotBeforeMade",
            Expr::Unary(UnaryOp::Not, Box::new(two(Less, now(), stamp(Stamp::Created)))),
        ),
    ]
}

const WRITTEN_SINCE: &str = "WrittenSince";
const NOT_WRITTEN_SINCE: &str = "NotWrittenSince";

/// The kinds of caller, each by the id it calls with.
const KINDS: [(CallerKind, &str); 5] = [
    (CallerKind::Person, ALICE),
    (CallerKind::AgentForPerson, AGENT_OF_ALICE),
    (CallerKind::App, SERVICE),
    (CallerKind::Platform, ROOT),
    (CallerKind::Anonymous, NOBODY),
];

fn kind_tag(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "ForAPerson",
        CallerKind::AgentForPerson => "ForAnAgent",
        CallerKind::App => "ForAnApp",
        CallerKind::Platform => "ForThePlatform",
        CallerKind::Anonymous => "ForNoOne",
    }
}

/// A move any kind of caller is named for, whose condition says who of them it is for.
fn for_each_kind(action: &str, condition: &Expr) -> Vec<Statement> {
    KINDS
        .iter()
        .map(|(kind, _)| {
            statement(
                Decision::Permit,
                Who::Caller(*kind),
                DIAL,
                &[action],
                Some(condition.clone()),
            )
        })
        .collect()
}

const NOT_AN_AGENT: &str = "NotAnAgent";
const IS_THE_AGENT: &str = "IsTheAgent";
const FOR_NO_PERSON_NAMED: &str = "ForNoPersonNamed";
const THIS_RECORD: &str = "ThisRecord";
/// The person of a principal that is not the caller's, which a request does not hold.
const PERSON_OF_ANOTHER: &str = "PersonOfAnother";
const THAT_TYPE_THIS_ID: &str = "ThatTypeThisId";
const BIG_BLOB: &str = "BigBlob";
const OTHER: &str = "Other";
/// What the value meaning no person might be taken for.
const LIKE_NO_PERSON: &str = "person";

fn the_agent() -> Principal {
    caller(AGENT_OF_ALICE)
}

fn id_value(record: &str) -> Expr {
    Expr::Literal(Value::Id {
        record: name(record),
        id: OpaqueId::new(RECORD.to_owned()),
    })
}

fn who_statements() -> Vec<Statement> {
    let mut statements = Vec::new();
    for (kind, _) in KINDS {
        statements.extend(for_each_kind(kind_tag(kind), &Expr::CallerIs(kind)));
    }
    statements.extend(for_each_kind(
        NOT_AN_AGENT,
        &Expr::Unary(UnaryOp::Not, Box::new(Expr::CallerIs(CallerKind::AgentForPerson))),
    ));
    statements.extend(for_each_kind(
        IS_THE_AGENT,
        &two(
            BinaryOp::Equal,
            Expr::Context(Context::Principal),
            Expr::Literal(Value::Principal(the_agent())),
        ),
    ));
    statements.extend(for_each_kind(
        FOR_NO_PERSON_NAMED,
        &two(
            BinaryOp::Equal,
            Expr::Context(Context::ActingFor),
            Expr::Literal(Value::User(OpaqueId::new(LIKE_NO_PERSON.to_owned()))),
        ),
    ));
    statements
}

fn statements() -> Vec<Statement> {
    use Decision::{Forbid, Permit};
    let person = || Who::Caller(CallerKind::Person);
    let on = |decision, action: &str, condition| statement(decision, person(), DIAL, &[action], condition);
    let its_level = || Expr::Field {
        of: Box::new(Expr::This),
        record: name(DIAL),
        field: name(LEVEL),
    };
    let mut statements = vec![
        on(Permit, OPEN, None),
        on(Permit, TOUCH, None),
        on(
            Permit,
            OPEN_IF_LARGE,
            Some(two(BinaryOp::Greater, its_level(), lit(10))),
        ),
        on(Permit, RAISE_ONCE, Some(two(BinaryOp::Equal, its_level(), lit(1)))),
    ];
    for one in the_table() {
        statements.push(on(Permit, one.tag, Some(one.condition.clone())));
        statements.push(on(Permit, &barred(one.tag), None));
        statements.push(on(Forbid, &barred(one.tag), Some(one.condition)));
    }
    for (tag, condition) in about_time() {
        statements.push(on(Permit, tag, Some(condition.clone())));
        statements.push(on(Permit, &barred(tag), None));
        statements.push(on(Forbid, &barred(tag), Some(condition)));
    }
    let written_since = two(BinaryOp::Less, stamp(Stamp::Created), stamp(Stamp::Updated));
    let not_written_since = two(BinaryOp::Greater, stamp(Stamp::Updated), stamp(Stamp::Created));
    statements.push(on(Permit, WRITTEN_SINCE, Some(written_since)));
    statements.push(on(Permit, NOT_WRITTEN_SINCE, None));
    statements.push(on(Forbid, NOT_WRITTEN_SINCE, Some(not_written_since)));
    let person_of_another = two(
        BinaryOp::Equal,
        Expr::Unary(
            UnaryOp::PersonOf,
            Box::new(Expr::Literal(Value::Principal(caller(SERVICE)))),
        ),
        Expr::Literal(Value::User(OpaqueId::new(ALICE.to_owned()))),
    );
    statements.push(on(Permit, PERSON_OF_ANOTHER, Some(person_of_another)));
    statements.push(on(
        Permit,
        THIS_RECORD,
        Some(two(BinaryOp::Equal, Expr::This, id_value(DIAL))),
    ));
    statements.push(on(
        Permit,
        THAT_TYPE_THIS_ID,
        Some(two(BinaryOp::Equal, Expr::This, id_value(OTHER))),
    ));
    let size = Expr::Field {
        of: Box::new(Expr::Input(name(THE_BLOB))),
        record: name(DIAL),
        field: name("size"),
    };
    statements.push(on(Permit, BIG_BLOB, Some(two(BinaryOp::Greater, size, lit(10)))));
    statements.extend(who_statements());
    statements
}

fn app() -> App {
    let level: BTreeMap<Name, Type> = [(name(LEVEL), Type::Int)].into();
    let with_number = |called: &str| a_move(called, DIAL, vec![caller_key(INPUT, Type::Int)]);
    let bare = |called: &str| a_move(called, DIAL, vec![]);
    let touch = Action {
        effects: vec![Effect::Set {
            on: Target::This,
            field: name(LEVEL),
            value: lit(2),
        }],
        ..bare(TOUCH)
    };
    let raise = Action {
        name: name(RAISE_ONCE),
        ..touch.clone()
    };
    let mut actions = vec![
        opening(OPEN, DIAL, &level),
        touch,
        raise,
        opening(OPEN_IF_LARGE, DIAL, &level),
    ];
    for one in the_table() {
        actions.push(with_number(one.tag));
        actions.push(with_number(&barred(one.tag)));
    }
    for (tag, _) in about_time() {
        actions.push(bare(tag));
        actions.push(bare(&barred(tag)));
    }
    let more = [
        WRITTEN_SINCE,
        NOT_WRITTEN_SINCE,
        THIS_RECORD,
        PERSON_OF_ANOTHER,
        THAT_TYPE_THIS_ID,
        NOT_AN_AGENT,
        IS_THE_AGENT,
        FOR_NO_PERSON_NAMED,
    ];
    actions.extend(more.map(bare));
    actions.extend(KINDS.map(|(kind, _)| bare(kind_tag(kind))));
    actions.push(a_move(BIG_BLOB, DIAL, vec![caller_key(THE_BLOB, Type::Blob)]));
    App {
        records: vec![record_type(DIAL, [field(LEVEL, Type::Int)]), record_type(OTHER, [])],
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

/// The machine of the app of dials, as a host makes one.
#[derive(Debug)]
struct DialApp;
impl MakesMachine for DialApp {
    type Machine = MoveMachine;
    fn machine() -> MoveMachine {
        machine_for(app(), Authority::default(), POLICY_WORK.value())
    }
}

fn asked_on(record: &str, action: &str, who: &Principal, input: Vec<(String, Value)>, ends: Ends) -> Asked {
    Asked {
        actor: actor_of((DIAL, record)),
        request: request_of(record, DIAL, action, who, input),
        ends,
    }
}

fn with_n(action: &str, value: i128, ends: Ends) -> Asked {
    let input = vec![(INPUT.to_owned(), number(value))];
    asked_on(RECORD, action, &alice(), input, ends)
}

fn bare(record: &str, action: &str, who: &Principal, ends: Ends) -> Asked {
    asked_on(record, action, who, vec![], ends)
}

fn table_moves() -> Vec<Asked> {
    use Ends::{Applied, PolicyRefused};
    let mut moves = Vec::new();
    for one in the_table() {
        for value in one.holds {
            moves.push(with_n(one.tag, *value, Applied));
            moves.push(with_n(&barred(one.tag), *value, PolicyRefused));
        }
        for value in one.fails {
            moves.push(with_n(one.tag, *value, PolicyRefused));
            moves.push(with_n(&barred(one.tag), *value, Applied));
        }
    }
    moves
}

fn time_moves() -> Vec<Asked> {
    use Ends::{Applied, PolicyRefused};
    let mut moves = Vec::new();
    for (tag, _) in about_time() {
        moves.push(bare(RECORD, tag, &alice(), Applied));
        moves.push(bare(RECORD, &barred(tag), &alice(), PolicyRefused));
    }
    moves.push(bare(TOUCHED, WRITTEN_SINCE, &alice(), Applied));
    moves.push(bare(UNTOUCHED, WRITTEN_SINCE, &alice(), PolicyRefused));
    moves.push(bare(TOUCHED, NOT_WRITTEN_SINCE, &alice(), PolicyRefused));
    moves
}

fn who_moves() -> Vec<Asked> {
    use Ends::{Applied, PolicyRefused};
    let mut moves = Vec::new();
    for (kind, called) in KINDS {
        let who = caller(called);
        for (tagged, _) in KINDS {
            let ends = if tagged == kind { Applied } else { PolicyRefused };
            moves.push(bare(RECORD, kind_tag(tagged), &who, ends));
        }
        let not_agent = if kind == CallerKind::AgentForPerson {
            PolicyRefused
        } else {
            Applied
        };
        moves.push(bare(RECORD, NOT_AN_AGENT, &who, not_agent));
        let the_agent_itself = if kind == CallerKind::AgentForPerson {
            Applied
        } else {
            PolicyRefused
        };
        moves.push(bare(RECORD, IS_THE_AGENT, &who, the_agent_itself));
        moves.push(bare(RECORD, FOR_NO_PERSON_NAMED, &who, PolicyRefused));
    }
    moves.push(bare(RECORD, THIS_RECORD, &alice(), Applied));
    moves.push(bare(RECORD, PERSON_OF_ANOTHER, &alice(), Ends::EngineError));
    moves.push(bare(RECORD, THAT_TYPE_THIS_ID, &alice(), PolicyRefused));
    let blob = |size| {
        Value::Blob(Blob {
            hash: vec![7; 32],
            size: Size(size),
        })
    };
    let with_blob = |size, ends| {
        let input = vec![(THE_BLOB.to_owned(), blob(size))];
        asked_on(RECORD, BIG_BLOB, &alice(), input, ends)
    };
    moves.push(with_blob(11, Applied));
    moves.push(with_blob(10, PolicyRefused));
    moves
}

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "a_condition_decides_what_it_says");
    let opened = |record: &str| {
        let input = vec![(LEVEL.to_owned(), number(1))];
        asked_on(record, OPEN, &alice(), input, Ends::Applied)
    };
    let opens = [opened(RECORD), opened(TOUCHED), opened(UNTOUCHED), opened(RAISED)];
    let opening_large = |record: &str, value, ends| {
        let input = vec![(LEVEL.to_owned(), number(value))];
        asked_on(record, OPEN_IF_LARGE, &alice(), input, ends)
    };
    let by_what_a_record_held = [
        opening_large(LARGE, 20, Ends::Applied),
        opening_large(NOT_LARGE, 5, Ends::PolicyRefused),
        bare(RAISED, RAISE_ONCE, &alice(), Ends::Applied),
        bare(RAISED, RAISE_ONCE, &alice(), Ends::PolicyRefused),
    ];
    let touch = bare(TOUCHED, TOUCH, &alice(), Ends::Applied);
    let mut moves = table_moves();
    moves.extend(time_moves());
    moves.extend(who_moves());
    let walk = shuffled(moves.clone(), &mut rng);
    let mut judge = Judge::new(FromList(moves));
    let mut sim = match Sim::<DialApp>::start(seed, Options::default(), &mut judge) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let script = |sim: &mut Sim<DialApp>, judge: &mut Judge<FromList>| -> Result<(), Failure> {
        for one in &opens {
            ask(sim, judge, seed, one)?;
        }
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(A_WHILE_MS, &up, judge)?;
        ask(sim, judge, seed, &touch)?;
        for one in &by_what_a_record_held {
            ask(sim, judge, seed, one)?;
        }
        for one in &walk {
            ask(sim, judge, seed, one)?;
        }
        Ok(())
    };
    let went = script(&mut sim, &mut judge).and_then(|()| sim.run(&mut judge));
    ending(&sim, went.err(), Ok(()))
}
