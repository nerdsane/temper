//! The small real app this door's scenarios run: orders with lines, under statements that say who reads what. A node
//! serves it as a node that ships does: the machine every node runs, over the app's IR as admission stores it, read
//! through the one decoder. Its door is the one that machine's host makes, and the grants it decides under are what the
//! app's control actor's log holds, which its owner gives there first, as a caller of a real node would.
use std::collections::BTreeMap;

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::action::{Action, Effect, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, UnaryOp};
use temper_ir::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, Statement, What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::commit::{MoveRequest, Serving};
use temper_kernel::control::GrantAsked;
use temper_kernel::outcome::ReadRequest;
use temper_kernel::platform::PlatformMachine;
use temper_kernel::served::HeldBundle;
use temper_sim::{Failure, Options, Scenario, Sim};

use crate::grants::{CONTROL, owner_gives};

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
pub const THE_LINE: &str = "order-1.a";
/// Reads every field of the order it owns, and no line.
pub const ANN: &str = "ann";
/// Reads only an order's title, and no line.
pub const CLERK: &str = "clerk";
/// Reads every line, and no order.
pub const AUDITOR: &str = "auditor";
/// Reads nothing.
pub const STRANGER: &str = "stranger";
/// The app's first owner, who gives its grants.
const OLGA: &str = "olga";
/// The tenant and app this app is, as the kernel writes a name.
const TENANT: u128 = 7;
const APP: u128 = 71;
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

/// What the app's owner gives on its control actor's log: each group these scenarios name, to who is in it.
fn the_grants() -> Vec<GrantAsked> {
    let grant = |holder: &str, of: &str| GrantAsked::of(id(holder), Grantable::Group(GroupRef(name(of))));
    vec![grant(CLERK, CLERKS), grant(AUDITOR, AUDITORS)]
}

/// The machine every node runs, for every platform log and every actor of every app it holds.
pub type Node = PlatformMachine;

/// The name a node holds an actor of this app under, as the kernel writes it.
pub fn actor_of(called: &str) -> String {
    format!("t{TENANT:032x}-a{APP:032x}-{called}")
}

/// The order's actor.
pub fn the_order() -> String {
    actor_of(THE_ORDER)
}

/// What every node is started with: this app's IR as admission stores it, under the bundle it serves.
fn held() -> HeldBundle {
    let depth = || DepthLeft::of(RECURSION);
    let stored = value_to_ir_bytes(&app(), depth(), depth()).expect("this app has a stored form");
    let serving = Serving {
        bundle: "bundle-of-orders-under-a-door".to_owned(),
        control_position: 1,
    };
    HeldBundle::of_stored(stored.as_slice(), serving)
}

/// A run's options with this app held on every node, over these.
pub fn serving(options: Options) -> Options {
    Options {
        apps: vec![(actor_of("any"), held())],
        ..options
    }
}

/// The app's owner gives its grants, before anything else is asked: what went wrong, if something did.
pub fn the_owner_gives_its_grants(sim: &mut Sim<Node>, scenario: &mut impl Scenario, seed: u64) -> Result<(), Failure> {
    let gave = owner_gives(sim, scenario, (&actor_of(CONTROL), &person(OLGA)), the_grants())?;
    gave.map_err(|message| Failure {
        seed,
        transition: sim.world().transition(),
        message: format!("the app's owner gave its grants, and {message}"),
        trace: sim.trace_hash(),
    })
}

pub fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

fn a_move(action: &str, who: &str, key: String, input: Vec<(String, Value)>) -> Vec<u8> {
    let asked = MoveRequest {
        set: name(ORDER),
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
