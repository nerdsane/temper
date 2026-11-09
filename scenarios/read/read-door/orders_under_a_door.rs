//! The small real app this door's scenarios run: orders with lines, under statements that say who reads what, made the
//! way a node makes a machine, by a table that says its door.
use std::collections::BTreeMap;

use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::POLICY_WORK;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::outcome::ReadRequest;
use temper_kernel::policy::{Authority, HeldGrant, PolicyDoor};
use temper_policy::CedarDoor;
use temper_step::TransitionTable;

pub const ORDER: &str = "Order";
pub const LINE: &str = "Line";
pub const OPEN: &str = "OrderOpen";
pub const ADD_LINE: &str = "OrderAddLine";
pub const PEEK: &str = "OrderPeek";
pub const OWNER: &str = "owner";
pub const TITLE: &str = "title";
pub const SECRET: &str = "secret";
pub const STATUS: &str = "status";
pub const PRICE: &str = "price";
pub const THE_TITLE: &str = "the title";
/// What no refusal may ever hold.
pub const THE_PRICE: &str = "line-price-canary";
/// The one order, which is its own actor.
pub const THE_ORDER: &str = "order-1";
/// What the kernel's one way of making a child's id makes of the order's id and `a`.
pub const THE_LINE: &str = "7:order-1a";
/// Reads every field of the order it owns, and no line.
pub const ANN: &str = "ann";
/// Reads only an order's title, and no line.
pub const CLERK: &str = "clerk";
/// Reads every line, and no order.
pub const AUDITOR: &str = "auditor";
/// Reads nothing.
pub const STRANGER: &str = "stranger";
const CLERKS: &str = "clerks";
const AUDITORS: &str = "auditors";
const LIVE: &str = "Live";
const WHICH_LINE: &str = "line";

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn text(value: &str) -> Expr {
    Expr::Literal(Value::Text(value.into()))
}

fn field(called: &str, ty: Type) -> Field {
    Field {
        name: name(called),
        ty,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: None,
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    }
}

fn record_type(called: &str, parent: Option<&str>, more: Vec<Field>) -> Record {
    let live: BTreeMap<Name, Option<Type>> = [(name(LIVE), None)].into();
    let mut fields = vec![field(STATUS, Type::Sum(live.into()))];
    fields.extend(more);
    Record {
        name: name(called),
        fields,
        status: name(STATUS),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn live() -> Expr {
    Expr::Variant {
        name: name(LIVE),
        payload: None,
    }
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn an_action(called: &str, sources: Sources, keys: Vec<InputKey>, guard: Vec<Require>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(ORDER),
        sources,
        input: InputSchema { keys },
        guard,
        effects,
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

/// Follows a reference its caller sets to another record of its actor, and says one thing of what it finds.
fn the_named_line_is_cheap() -> Require {
    let the_line = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(name(LINE))),
        Box::new(Expr::Input(name(WHICH_LINE))),
    );
    let price = Expr::Field {
        of: Box::new(the_line),
        record: name(LINE),
        field: name(PRICE),
    };
    Require {
        condition: Expr::Binary(BinaryOp::Equal, Box::new(price), Box::new(text("cheap"))),
        sentence: Sentence("only a cheap line can be peeked at".into()),
    }
}

fn statement(who: Who, what: What, condition: Option<Expr>) -> Statement {
    Statement {
        decision: Decision::Permit,
        who,
        what,
        condition,
    }
}

fn reads(of: &str, fields: ReadFields) -> What {
    What::Reads {
        record: RecordRef(name(of)),
        fields,
    }
}

fn group(called: &str) -> Who {
    Who::Group(GroupRef(name(called)))
}

fn owned_by_the_caller() -> Expr {
    let owner = Expr::Field {
        of: Box::new(Expr::This),
        record: name(ORDER),
        field: name(OWNER),
    };
    let person = Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal)));
    Expr::Binary(BinaryOp::Equal, Box::new(owner), Box::new(person))
}

fn app() -> App {
    let anyone = Who::Caller(CallerKind::Person);
    let owner_key = InputKey {
        name: name(OWNER),
        ty: Type::User,
        source: InputSource::Caller,
    };
    let which_line = InputKey {
        name: name(WHICH_LINE),
        ty: Type::Id(name(LINE)),
        source: InputSource::Caller,
    };
    let opened = vec![
        set(STATUS, live()),
        set(OWNER, Expr::Input(name(OWNER))),
        set(TITLE, text(THE_TITLE)),
        set(SECRET, text("the secret")),
    ];
    let the_lines_id = Expr::Binary(BinaryOp::ChildId, Box::new(Expr::This), Box::new(text("a")));
    let spawned = vec![Effect::Spawn {
        record: name(LINE),
        id: the_lines_id,
        fields: [(name(STATUS), live()), (name(PRICE), text(THE_PRICE))].into(),
    }];
    let from_live = || Sources::Statuses(vec![name(LIVE)]);
    App {
        records: vec![
            record_type(
                ORDER,
                None,
                vec![
                    field(OWNER, Type::User),
                    field(TITLE, Type::Text),
                    field(SECRET, Type::Text),
                ],
            ),
            record_type(LINE, Some(ORDER), vec![field(PRICE, Type::Text)]),
        ],
        actions: vec![
            an_action(OPEN, Sources::Absent, vec![owner_key], vec![], opened),
            an_action(ADD_LINE, from_live(), vec![], vec![], spawned),
            an_action(
                PEEK,
                from_live(),
                vec![which_line],
                vec![the_named_line_is_cheap()],
                vec![],
            ),
        ],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![name(CLERKS), name(AUDITORS)],
            roles: vec![],
            statements: vec![
                statement(
                    anyone.clone(),
                    What::Moves {
                        record: RecordRef(name(ORDER)),
                        actions: [OPEN, ADD_LINE, PEEK].iter().map(|one| ActionRef(name(one))).collect(),
                    },
                    None,
                ),
                statement(anyone, reads(ORDER, ReadFields::All), Some(owned_by_the_caller())),
                statement(group(CLERKS), reads(ORDER, ReadFields::Only(vec![name(TITLE)])), None),
                statement(group(AUDITORS), reads(LINE, ReadFields::All), None),
            ],
        },
        limits: vec![],
    }
}

fn the_grants() -> Authority {
    let grant = |holder: &str, of: &str| HeldGrant {
        holder: id(holder),
        gives: Grantable::Group(GroupRef(name(of))),
    };
    Authority::of(vec![grant(CLERK, CLERKS), grant(AUDITOR, AUDITORS)])
}

/// The app, as a node serves it.
pub struct Served;

impl MoveTable for Served {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-orders-under-a-door".to_owned(),
            control_position: 1,
        }
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        Some((Box::new(CedarDoor::new(&app(), POLICY_WORK.value())), the_grants()))
    }
}

pub type Node = MachineFrom<Served>;

pub fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn a_move(action: &str, who: &str, key: String, input: Vec<(String, Value)>) -> Vec<u8> {
    let asked = MoveRequest {
        action: name(action),
        record: id(THE_ORDER),
        input,
        principal: person(who),
        key,
        trace_context: vec![],
        platform_positions: vec![],
    };
    asked.to_bytes().expect("a move of this app has a form")
}

pub fn open_the_order() -> Vec<u8> {
    let owner = vec![(OWNER.to_owned(), Value::User(id(ANN)))];
    a_move(OPEN, ANN, "open".to_owned(), owner)
}

pub fn add_the_line() -> Vec<u8> {
    a_move(ADD_LINE, ANN, "add".to_owned(), vec![])
}

/// A look at the line by way of a guard, under a key of its own so each one is asked again.
pub fn peek(who: &str, key: u64) -> Vec<u8> {
    let line = Value::Id {
        record: name(LINE),
        id: id(THE_LINE),
    };
    a_move(PEEK, who, format!("peek-{key}"), vec![(WHICH_LINE.to_owned(), line)])
}

pub fn read(who: &str, of: &str, record: &str) -> Vec<u8> {
    let asked = ReadRequest {
        record: name(of),
        id: id(record),
        principal: person(who),
    };
    asked.to_bytes().expect("a read of this app has a form")
}
