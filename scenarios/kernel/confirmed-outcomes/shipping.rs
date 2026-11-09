//! The shipping app these scenarios run, and the real machine serving it, as a host makes one.
use std::collections::BTreeMap;
use std::slice;
use std::sync::atomic::{AtomicBool, Ordering};

use temper_ir::kinds::action::{Action, Effect, FollowOn, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_step::TransitionTable;

/// The hash of the bundle an actor serves until it is deployed to the second.
pub const FIRST_BUNDLE: &str = "shipping-first";
/// The hash of the second.
pub const SECOND_BUNDLE: &str = "shipping-second";
/// What an order starts with in its `total`.
pub const TOTAL: i128 = 10;
/// What the second bundle declares an order's `priority` starts as.
pub const PRIORITY: i128 = 7;
/// How long after the move that arms it `soon` comes due.
pub const SOON_MS: i128 = 2_000;
/// What `Postpone`'s pause divides into, for how long `far` waits: past all a seam's deadline can hold.
pub const FAR_REACH_MS: i128 = 1 << 64;

/// Which bundle the app's pointer names, standing in for that pointer, which nothing here has yet. A host reads
/// it when it makes a machine, so a holder keeps the bundle it started on and a new holder takes this one.
static SECOND_IS_DEPLOYED: AtomicBool = AtomicBool::new(false);

/// A run starts on the first bundle, whatever a run before it in this process deployed.
pub fn start_on_the_first_bundle() {
    SECOND_IS_DEPLOYED.store(false, Ordering::Relaxed);
}

/// From now on, a machine a host makes serves the second bundle.
pub fn deploy_the_second_bundle() {
    SECOND_IS_DEPLOYED.store(true, Ordering::Relaxed);
}

/// The value a field reads as when no commit stored it, for the fields only the second bundle declares.
pub fn declared_by_the_second_alone(field: &Name) -> Option<i128> {
    match field.as_str() {
        "priority" => Some(PRIORITY),
        "copied" => Some(0),
        _ => None,
    }
}

pub fn name_of(text: &str) -> Name {
    Name::parse(text).expect("a name in the shipping app is a name")
}

fn int_value(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name_of(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn status_of(statuses: &[&str]) -> Field {
    let sum = Type::Sum(statuses.iter().map(|status| (name_of(status), None)).collect());
    field("status", sum, None)
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name_of(variant),
        payload: None,
    }
}

fn own(called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name_of("Order"),
        field: name_of(called),
    }
}

fn input(key: &str) -> Expr {
    Expr::Input(name_of(key))
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name_of(called),
        value,
    }
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn spawn_label(part: &str) -> Effect {
    Effect::Spawn {
        record: name_of("Label"),
        id: binary(
            BinaryOp::ChildId,
            Expr::This,
            Expr::Literal(Value::Text(part.to_owned())),
        ),
        fields: [(name_of("status"), status("Fresh"))].into(),
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name_of(status)).collect())
}

fn action(called: &str, sources: Sources, keys: &[(&str, Type)], effects: Vec<Effect>) -> Action {
    Action {
        name: name_of(called),
        record: name_of("Order"),
        sources,
        input: InputSchema {
            keys: keys
                .iter()
                .map(|(key, ty)| InputKey {
                    name: name_of(key),
                    ty: ty.clone(),
                    source: InputSource::Caller,
                })
                .collect(),
        },
        guard: vec![],
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn guarded(action: Action, condition: Expr, sentence: &str) -> Action {
    Action {
        guard: vec![Require {
            condition,
            sentence: Sentence(sentence.to_owned()),
        }],
        ..action
    }
}

/// Whoever these scenarios run as may make every move and read everything.
fn everyone_moves(actions: &[Action]) -> Policy {
    let permit = |who, what| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what,
        condition: None,
    };
    let moves = || What::Moves {
        record: RecordRef(name_of("Order")),
        actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
    };
    let reads = |record| What::Reads {
        record: RecordRef(name_of(record)),
        fields: ReadFields::All,
    };
    let mut statements = vec![];
    for who in [CallerKind::Person, CallerKind::AgentForPerson] {
        statements.extend([
            permit(who, moves()),
            permit(who, reads("Order")),
            permit(who, reads("Label")),
        ]);
    }
    Policy {
        groups: vec![],
        roles: vec![],
        statements,
    }
}

/// The shipping app, in its first version or its second. An order is an actor of its own, with the labels
/// it owns. Every move a workload makes writes the number it came with into `last`, so a log says whose it
/// is. A divisor or a pause of zero stops an effect of each kind a move can declare: `Tally`'s set of a field,
/// `SpawnScaled`'s spawn, `ArmScaled`'s argument to a timer and `Postpone`'s wait, and a pause of one puts `far`
/// past what a seam can hold. The second version changes what the first did: `Ship` no longer ends in `Shipped`
/// and makes another label, a `Note` of a number at or above zero is refused, `Expired` takes an order out of
/// `Closed`, no order may be `Shipped`, and an order has a `priority`, with a declared initial value, that none
/// stored under the first version holds.
pub fn shipping_app(second: bool) -> App {
    let value = ("value", Type::Int);
    const OPEN: &[&str] = &["Planned", "Shipped"];
    const ANY: &[&str] = &["Planned", "Shipped", "Closed"];
    let mut note = action(
        "Note",
        from(OPEN),
        &[value.clone(), ("text", Type::Text)],
        vec![set("last", input("value")), set("note", input("text"))],
    );
    let mut ship = action(
        "Ship",
        from(&["Planned"]),
        slice::from_ref(&value),
        vec![
            set("last", input("value")),
            set("status", status("Shipped")),
            spawn_label("first"),
        ],
    );
    let mut expired = action(
        "Expired",
        from(OPEN),
        &[("mark", Type::Int)],
        vec![set("mark", input("mark"))],
    );
    let mut arm = action(
        "Arm",
        from(OPEN),
        slice::from_ref(&value),
        vec![set("last", input("value"))],
    );
    arm.follow_ons = vec![FollowOn::ArmTimer {
        timer: name_of("soon"),
        input: [(name_of("mark"), own("last"))].into(),
    }];
    let mut arm_scaled = action(
        "ArmScaled",
        from(OPEN),
        &[value.clone(), ("divisor", Type::Int)],
        vec![set("last", input("value"))],
    );
    arm_scaled.follow_ons = vec![FollowOn::ArmTimer {
        timer: name_of("soon"),
        input: [(
            name_of("mark"),
            binary(BinaryOp::Divide, own("total"), input("divisor")),
        )]
        .into(),
    }];
    let mut postpone = action(
        "Postpone",
        from(OPEN),
        &[value.clone(), ("pause", Type::Milliseconds)],
        vec![set("last", input("value")), set("pause", input("pause"))],
    );
    postpone.follow_ons = vec![FollowOn::ArmTimer {
        timer: name_of("far"),
        input: [(name_of("mark"), own("last"))].into(),
    }];
    let mut order_fields = vec![
        status_of(ANY),
        field("last", Type::Int, Some(int_value(0))),
        field("count", Type::Int, Some(int_value(0))),
        field("total", Type::Int, Some(int_value(TOTAL))),
        field("ratio", Type::Int, Some(int_value(0))),
        field("mark", Type::Int, Some(int_value(0))),
        field("note", Type::Text, Some(Value::Text(String::new()))),
        field(
            "pause",
            Type::Milliseconds,
            Some(Value::Milliseconds(Int::from_i128(0))),
        ),
    ];
    let mut rules = vec![];
    let mut more = vec![];
    if second {
        note = guarded(
            note,
            binary(BinaryOp::Less, input("value"), Expr::Literal(int_value(0))),
            "a note's number is below zero",
        );
        ship.effects = vec![
            set("last", input("value")),
            set("status", status("Planned")),
            spawn_label("second"),
        ];
        expired.sources = from(ANY);
        expired.effects = vec![set("mark", input("mark")), set("status", status("Planned"))];
        order_fields.extend([
            field("priority", Type::Int, Some(int_value(PRIORITY))),
            field("copied", Type::Int, Some(int_value(0))),
        ]);
        rules.push(Rule {
            name: name_of("nothing_ships"),
            sentence: Sentence("no order is shipped".to_owned()),
            form: RuleForm::SingleRecord {
                record: name_of("Order"),
                holds: binary(BinaryOp::NotEqual, own("status"), status("Shipped")),
            },
            helper_facts: vec![],
            proof_steps: vec![],
            leads_to_outline: vec![],
        });
        more.push(guarded(
            action(
                "UsePriority",
                from(ANY),
                slice::from_ref(&value),
                vec![set("last", input("value")), set("copied", own("priority"))],
            ),
            binary(BinaryOp::Equal, own("priority"), Expr::Literal(int_value(PRIORITY))),
            "the order has the priority it starts with",
        ));
    }
    let mut actions = vec![
        action(
            "Open",
            Sources::Absent,
            slice::from_ref(&value),
            vec![set("last", input("value")), set("status", status("Planned"))],
        ),
        note,
        ship,
        action(
            "Close",
            from(OPEN),
            slice::from_ref(&value),
            vec![set("last", input("value")), set("status", status("Closed"))],
        ),
        action(
            "Tally",
            from(OPEN),
            &[value.clone(), ("divisor", Type::Int)],
            vec![
                set("last", input("value")),
                set(
                    "count",
                    binary(BinaryOp::Add, own("count"), Expr::Literal(int_value(1))),
                ),
                set("ratio", binary(BinaryOp::Divide, own("total"), input("divisor"))),
            ],
        ),
        action(
            "SpawnScaled",
            from(OPEN),
            &[value, ("divisor", Type::Int)],
            vec![
                set("last", input("value")),
                Effect::Spawn {
                    record: name_of("Label"),
                    id: binary(
                        BinaryOp::ChildId,
                        Expr::This,
                        Expr::Literal(Value::Text("scaled".to_owned())),
                    ),
                    fields: [
                        (name_of("status"), status("Fresh")),
                        (
                            name_of("scale"),
                            binary(BinaryOp::Divide, own("total"), input("divisor")),
                        ),
                    ]
                    .into(),
                },
            ],
        ),
        arm,
        arm_scaled,
        postpone,
        guarded(
            expired,
            Expr::CausedBy(Cause::TimerFire),
            "only the timer's own fire expires an order",
        ),
    ];
    actions.append(&mut more);
    App {
        records: vec![
            Record {
                name: name_of("Order"),
                fields: order_fields,
                status: name_of("status"),
                status_sentences: BTreeMap::new(),
                superstates: vec![],
                alternate_ids: vec![],
                parent: None,
            },
            Record {
                name: name_of("Label"),
                fields: vec![status_of(&["Fresh"]), field("scale", Type::Int, Some(int_value(0)))],
                status: name_of("status"),
                status_sentences: BTreeMap::new(),
                superstates: vec![],
                alternate_ids: vec![],
                parent: Some(name_of("Order")),
            },
        ],
        policy: everyone_moves(&actions),
        actions,
        rules,
        timers: vec![
            Timer {
                name: name_of("soon"),
                record: name_of("Order"),
                when: TimerWhen::Wait {
                    after: Expr::Literal(Value::Milliseconds(Int::from_i128(SOON_MS))),
                },
                fires: name_of("Expired"),
            },
            Timer {
                name: name_of("far"),
                record: name_of("Order"),
                when: TimerWhen::Wait {
                    after: binary(
                        BinaryOp::Divide,
                        Expr::Literal(Value::Milliseconds(Int::from_i128(FAR_REACH_MS))),
                        own("pause"),
                    ),
                },
                fires: name_of("Expired"),
            },
        ],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What these orders' actors serve: the bundle the app's pointer names as a host makes their machine.
#[derive(Debug)]
pub struct ShippingApp;

impl MoveTable for ShippingApp {
    fn table() -> TransitionTable {
        TransitionTable::new(shipping_app(SECOND_IS_DEPLOYED.load(Ordering::Relaxed)))
    }
    fn serving() -> Serving {
        let (bundle, control_position) = if SECOND_IS_DEPLOYED.load(Ordering::Relaxed) {
            (SECOND_BUNDLE, 2)
        } else {
            (FIRST_BUNDLE, 1)
        };
        Serving {
            bundle: bundle.to_owned(),
            control_position,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Shipping = MachineFrom<ShippingApp>;
