//! `checks/49-lean-meaning` (decision 51, C-12): sampled moves through Lean's meaning and the Rust step.
//!
//! From a seed this makes small apps in the part of the IR Lean models, and steps to run on them. It builds
//! each app in two forms from one description, as the IR, which the one loader must admit, and as Lean
//! source. It runs the steps through `temper_step::step` itself and prints what happens, and writes a Lean
//! file that prints the same through `Meaning`. The script compares the two.
//!
//! The Rust step runs one move. Of the follow-ons, only a timer's fire reaches a Rust move so far, so `deliver`
//! and `give_up` here stand in for the kernel: which move a row's end leads to is this file's reading of
//! S-WORK-05, S-WORK-07 and S-WORK-09, written once more to match `Meaning`, and the comparison says nothing
//! about whether the kernel will do that. What a row holds comes from the one step, and so does each move it
//! leads to.
//!
//! The commit's rows are the step's too, and two things about them are read from the kernel and written once more
//! here, since `temper-kernel` is not linked: a record holds one arming per timer, so a timer armed again replaces
//! its row (`follow_timers`, S-WORK-02), and a call's row holds the request the step evaluated.
//!
//! A message's outcome carries no values, and the production input check has no lenient mode (S-IR-06). So what a
//! message's paths name is an action with no input keys, the `heard` moves. A path whose action needs keys is
//! outside this sample: the loader admits one, the production check refuses its move as `Missing`, and Lean's model
//! has no input schema to say so with. `Translation.lean` lists that.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process::ExitCode;

use temper_check::loader_checks::{Ceilings, check_app};
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::integration::{Destination, Integration, Endpoint, Reach, Scheme};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_step::interpret::{Planned, Refusal};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

const TYPES: [&str; 2] = ["A", "B"];
const RECEIVER: &str = "B";
const STATUSES: [&str; 3] = ["S0", "S1", "S2"];
const IDS: usize = 3;
/// Each record field, in the order both sides print: name, the Lean abbreviation, and its Lean type.
const FIELDS: [(&str, &str, &str); 8] = [
    ("at", "fAt", ".int"),
    ("flag", "fFlag", ".bool"),
    ("m", "fM", ".int"),
    ("n", "fN", ".int"),
    ("note", "fNote", ".text"),
    ("peer", "fPeer", ".recordId"),
    ("status", "statusField", ".status"),
    ("wait", "fWait", ".int"),
];
const INPUTS: [(&str, &str, &str); 4] = [
    ("b", "iB", ".bool"),
    ("i", "iI", ".int"),
    ("ms", "iMs", ".int"),
    ("who", "iWho", ".recordId"),
];

fn name(text: &str) -> Name {
    Name::parse(text).expect("a sample's name is a name")
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn millis(value: i128) -> Value {
    Value::Milliseconds(Int::from_i128(value))
}

fn time(value: i128) -> Time {
    Time(Int::from_i128(value))
}

fn status(text: &str) -> Value {
    Value::Sum {
        variant: name(text),
        payload: None,
    }
}

fn id_of(id: usize) -> Value {
    Value::Id {
        record: name(RECEIVER),
        id: OpaqueId::new(id.to_string()),
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }

    fn small(&mut self) -> i128 {
        self.below(12) as i128 - 3
    }

    fn natural(&mut self) -> i128 {
        self.below(30) as i128
    }

    fn moment(&mut self) -> i128 {
        self.below(60) as i128
    }
}

// ---- one expression, in both forms ----

#[derive(Clone, Debug)]
enum E {
    Int(i128),
    Millis(i128),
    Moment(i128),
    Bool(bool),
    Text(&'static str),
    Status(&'static str),
    Id(usize),
    Field(&'static str),
    Input(&'static str),
    Now,
    Plus(Box<E>, Box<E>),
    Minus(Box<E>, Box<E>),
    /// One count of milliseconds less another, which can stop the move.
    MinusCount(Box<E>, Box<E>),
    Equal(Box<E>, Box<E>),
    Less(Box<E>, Box<E>),
    AtMost(Box<E>, Box<E>),
    And(Box<E>, Box<E>),
    Or(Box<E>, Box<E>),
    Not(Box<E>),
    If(Box<E>, Box<E>, Box<E>),
}

fn lean_of(table: &[(&str, &str, &str)], key: &str) -> String {
    let found = table.iter().find(|entry| entry.0 == key).expect("a declared key");
    found.1.to_string()
}

impl E {
    fn ir(&self, record: &str) -> Expr {
        let two = |op, one: &E, other: &E| {
            Expr::Binary(op, Box::new(one.ir(record)), Box::new(other.ir(record)))
        };
        let many = |op, one: &E, other: &E| Expr::Many(op, vec![one.ir(record), other.ir(record)]);
        match self {
            E::Int(value) => Expr::Literal(int(*value)),
            E::Millis(value) => Expr::Literal(millis(*value)),
            E::Moment(value) => Expr::Literal(Value::Time(time(*value))),
            E::Bool(value) => Expr::Literal(Value::Bool(*value)),
            E::Text(value) => Expr::Literal(Value::Text((*value).to_string().into())),
            E::Status(value) => Expr::Literal(status(value)),
            E::Id(value) => Expr::Literal(id_of(*value)),
            E::Field(field) => Expr::Field {
                of: Box::new(Expr::This),
                record: name(record),
                field: name(field),
            },
            E::Input(key) => Expr::Input(name(key)),
            E::Now => Expr::Context(Context::Now),
            E::Plus(one, other) => two(BinaryOp::Add, one, other),
            E::Minus(one, other) | E::MinusCount(one, other) => two(BinaryOp::Subtract, one, other),
            E::Equal(one, other) => two(BinaryOp::Equal, one, other),
            E::Less(one, other) => two(BinaryOp::Less, one, other),
            E::AtMost(one, other) => two(BinaryOp::LessOrEqual, one, other),
            E::And(one, other) => many(ManyOp::And, one, other),
            E::Or(one, other) => many(ManyOp::Or, one, other),
            E::Not(one) => Expr::Unary(UnaryOp::Not, Box::new(one.ir(record))),
            E::If(condition, then, otherwise) => Expr::If {
                condition: Box::new(condition.ir(record)),
                then: Box::new(then.ir(record)),
                otherwise: Box::new(otherwise.ir(record)),
            },
        }
    }

    fn lean(&self) -> String {
        match self {
            E::Int(value) | E::Millis(value) | E::Moment(value) => format!("(.literal (t := .int) ({value} : Int))"),
            E::Bool(value) => format!("(.literal (t := .bool) {value})"),
            E::Text(value) => format!("(.literal (t := .text) \"{value}\")"),
            E::Status(value) => format!("(.literal (t := .status) \"{value}\")"),
            E::Id(value) => format!("(.literal (t := .recordId) ({value} : Nat))"),
            E::Field(field) => format!("(.read .record {})", lean_of(&FIELDS, field)),
            E::Input(key) => format!("(.read .input {})", lean_of(&INPUTS, key)),
            E::Now => "(.read .context nowField)".to_string(),
            E::Plus(one, other) => format!("(.plus {} {})", one.lean(), other.lean()),
            E::Minus(one, other) => format!("(.minus {} {})", one.lean(), other.lean()),
            E::MinusCount(one, other) => format!("(.minusCount {} {})", one.lean(), other.lean()),
            E::Equal(one, other) => format!("(.equal {} {})", one.lean(), other.lean()),
            E::Less(one, other) => format!("(.lessThan {} {})", one.lean(), other.lean()),
            E::AtMost(one, other) => format!("(.atMost {} {})", one.lean(), other.lean()),
            E::And(one, other) => format!("(.and {} {})", one.lean(), other.lean()),
            E::Or(one, other) => format!("(.or {} {})", one.lean(), other.lean()),
            E::Not(one) => format!("(.not {})", one.lean()),
            E::If(condition, then, otherwise) => {
                format!("(.ifThenElse {} {} {})", condition.lean(), then.lean(), otherwise.lean())
            }
        }
    }
}

fn boxed(expr: E) -> Box<E> {
    Box::new(expr)
}

/// A move's expressions may read the record unless it is a first move.
#[derive(Clone, Copy)]
struct Reads {
    record: bool,
    /// A timer's wait reads no input, as the loader says.
    input: bool,
}

fn int_expr(rng: &mut Rng, depth: usize, reads: Reads) -> E {
    let choice = if depth == 0 { rng.below(3) } else { rng.below(6) };
    match choice {
        0 => E::Int(rng.small()),
        1 if reads.record => E::Field(rng.pick(&["n", "m"])),
        2 if reads.input => E::Input("i"),
        3 => E::Plus(boxed(int_expr(rng, depth - 1, reads)), boxed(int_expr(rng, depth - 1, reads))),
        4 => E::Minus(boxed(int_expr(rng, depth - 1, reads)), boxed(int_expr(rng, depth - 1, reads))),
        5 => E::If(
            boxed(bool_expr(rng, depth - 1, reads)),
            boxed(int_expr(rng, depth - 1, reads)),
            boxed(int_expr(rng, depth - 1, reads)),
        ),
        _ => E::Int(rng.small()),
    }
}

fn bool_expr(rng: &mut Rng, depth: usize, reads: Reads) -> E {
    let choice = if depth == 0 { rng.below(7) } else { rng.below(15) };
    let below = depth.saturating_sub(1);
    match choice {
        0 => E::Bool(rng.chance(70)),
        1 if reads.record => E::Field("flag"),
        2 if reads.input => E::Input("b"),
        3 if reads.record => E::Equal(boxed(E::Field("status")), boxed(E::Status(rng.pick(&STATUSES)))),
        4 if reads.record => E::Equal(boxed(E::Field("note")), boxed(E::Text(rng.pick(&["x", "y"])))),
        5 => E::AtMost(boxed(E::Now), boxed(E::Moment(rng.moment()))),
        6 if reads.record => E::Less(boxed(E::Field("at")), boxed(E::Moment(rng.moment()))),
        7 => E::Equal(boxed(int_expr(rng, below, reads)), boxed(int_expr(rng, below, reads))),
        8 => E::Less(boxed(int_expr(rng, below, reads)), boxed(int_expr(rng, below, reads))),
        9 => E::AtMost(boxed(int_expr(rng, below, reads)), boxed(int_expr(rng, below, reads))),
        10 => E::And(boxed(bool_expr(rng, below, reads)), boxed(second_side(rng, below, reads))),
        11 => E::Or(boxed(bool_expr(rng, below, reads)), boxed(second_side(rng, below, reads))),
        12 => E::Not(boxed(bool_expr(rng, below, reads))),
        13 => E::If(
            boxed(bool_expr(rng, below, reads)),
            boxed(bool_expr(rng, below, reads)),
            boxed(bool_expr(rng, below, reads)),
        ),
        14 => E::Less(boxed(millis_expr(rng, reads)), boxed(millis_expr(rng, reads))),
        _ => E::Bool(rng.chance(70)),
    }
}

/// The second side of an `and` or an `or`: often one that would stop, to show whether it ran.
fn second_side(rng: &mut Rng, depth: usize, reads: Reads) -> E {
    if rng.chance(40) {
        let less = E::MinusCount(boxed(millis_expr(rng, reads)), boxed(E::Millis(rng.natural())));
        E::Less(boxed(less), boxed(E::Millis(rng.natural())))
    } else {
        bool_expr(rng, depth, reads)
    }
}

fn millis_expr(rng: &mut Rng, reads: Reads) -> E {
    match rng.below(6) {
        0 if reads.record => E::Field("wait"),
        1 if reads.input => E::Input("ms"),
        2 => E::If(
            boxed(bool_expr(rng, 1, reads)),
            boxed(E::Millis(rng.natural())),
            boxed(millis_expr(rng, reads)),
        ),
        3 => E::MinusCount(boxed(millis_expr(rng, reads)), boxed(E::Millis(rng.natural()))),
        4 => E::Plus(boxed(millis_expr(rng, reads)), boxed(E::Millis(rng.natural()))),
        _ => E::Millis(rng.natural()),
    }
}

fn id_expr(rng: &mut Rng, reads: Reads) -> E {
    match rng.below(3) {
        0 if reads.record => E::Field("peer"),
        1 if reads.input => E::Input("who"),
        _ => E::Id(rng.below(IDS)),
    }
}

fn field_value(rng: &mut Rng, field: &str, reads: Reads) -> E {
    match field {
        "at" => {
            if reads.record && rng.chance(30) {
                E::Field("at")
            } else {
                E::Now
            }
        }
        "flag" => bool_expr(rng, 2, reads),
        "m" | "n" => int_expr(rng, 2, reads),
        "note" => {
            if rng.chance(30) {
                E::If(boxed(bool_expr(rng, 1, reads)), boxed(E::Text("x")), boxed(E::Text("y")))
            } else {
                E::Text(rng.pick(&["x", "y"]))
            }
        }
        "peer" => id_expr(rng, reads),
        "status" => {
            if rng.chance(30) {
                E::If(
                    boxed(bool_expr(rng, 1, reads)),
                    boxed(E::Status(rng.pick(&STATUSES))),
                    boxed(E::Status(rng.pick(&STATUSES))),
                )
            } else {
                E::Status(rng.pick(&STATUSES))
            }
        }
        _ => millis_expr(rng, reads),
    }
}

fn armed_input(rng: &mut Rng, reads: Reads) -> Vec<(&'static str, E)> {
    vec![
        ("b", bool_expr(rng, 1, reads)),
        ("i", int_expr(rng, 1, reads)),
        ("ms", millis_expr(rng, reads)),
        ("who", id_expr(rng, reads)),
    ]
}

// ---- one app, in both forms ----

#[derive(Clone, Debug)]
struct Paths(Option<String>, Option<String>, Option<String>, Option<String>);

impl Paths {
    fn ir(&self) -> OutcomePaths {
        let of = |path: &Option<String>| path.as_deref().map(name);
        OutcomePaths {
            applied: of(&self.0),
            failed: of(&self.1),
            unknown: of(&self.2),
            refused: of(&self.3),
        }
    }

    fn lean(&self) -> String {
        let of = |path: &Option<String>| match path {
            Some(path) => format!("some \"{path}\""),
            None => "none".to_string(),
        };
        format!("⟨{}, {}, {}, {}⟩", of(&self.0), of(&self.1), of(&self.2), of(&self.3))
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Timer { name: String, fires: String, wait: E },
    Intent { action: String },
    Message { action: String, to: E, paths: Paths },
    Call { request: Request, paths: Paths },
}

/// A call's request: its Lean type and one expression of that type.
#[derive(Clone, Debug)]
struct Request {
    ty: &'static str,
    value: E,
}

#[derive(Clone, Debug)]
struct Plan {
    kind: Kind,
    input: Vec<(&'static str, E)>,
}

#[derive(Clone, Debug)]
struct Act {
    name: String,
    record: &'static str,
    /// `None` for a first move.
    sources: Option<Vec<&'static str>>,
    /// Whether it declares the input keys, or none.
    takes_input: bool,
    guard: E,
    effects: Vec<(&'static str, E)>,
    plans: Vec<Plan>,
}

fn later_moves(record: &str) -> Vec<String> {
    (0..4).map(|number| format!("{record}_go{number}")).collect()
}

fn first_moves(record: &str) -> Vec<String> {
    (0..2).map(|number| format!("{record}_make{number}")).collect()
}

/// What a message's paths name: later moves with no input keys.
fn heard_moves(record: &str) -> Vec<String> {
    (0..2).map(|number| format!("{record}_heard{number}")).collect()
}

fn random_paths(rng: &mut Rng, moves: &[String]) -> Paths {
    let mut path = |percent| {
        rng.chance(percent)
            .then(|| moves[(rng.next() % moves.len() as u64) as usize].clone())
    };
    Paths(path(75), path(75), path(75), path(75))
}

/// A record type's timers. Actions share them, so a move can arm one that another move armed, or arm one twice.
fn random_timers(rng: &mut Rng, record: &str) -> Vec<Kind> {
    let moves = later_moves(record);
    (0..3)
        .map(|number| Kind::Timer {
            name: format!("{record}_timer{number}"),
            fires: moves[rng.below(moves.len())].clone(),
            // Often the field itself, so a move that changes it shows which record the wait reads, and then
            // whether what it stops on is that record too.
            wait: match rng.below(4) {
                0 | 1 => E::Field("wait"),
                2 => E::MinusCount(boxed(E::Field("wait")), boxed(E::Millis(rng.below(12) as i128))),
                _ => millis_expr(
                    rng,
                    Reads {
                        record: true,
                        input: false,
                    },
                ),
            },
        })
        .collect()
}

/// A request of any type, read as the other values a move fixes are. Often one that can stop the move.
fn random_request(rng: &mut Rng, reads: Reads) -> Request {
    match rng.below(4) {
        0 => Request {
            ty: ".text",
            value: E::Text("ask"),
        },
        1 => Request {
            ty: ".int",
            value: int_expr(rng, 1, reads),
        },
        2 => Request {
            ty: ".bool",
            value: second_side(rng, 1, reads),
        },
        _ => Request {
            ty: ".int",
            value: E::MinusCount(boxed(millis_expr(rng, reads)), boxed(E::Millis(rng.natural()))),
        },
    }
}

fn random_plan(rng: &mut Rng, record: &str, reads: Reads, timers: &[Kind]) -> Plan {
    let input = armed_input(rng, reads);
    let moves = later_moves(record);
    let kind = match rng.below(6) {
        0..=2 => timers[rng.below(timers.len())].clone(),
        3 => Kind::Intent {
            action: moves[rng.below(moves.len())].clone(),
        },
        4 => {
            let receivers: Vec<String> = later_moves(RECEIVER).into_iter().chain(first_moves(RECEIVER)).collect();
            Kind::Message {
                action: receivers[rng.below(receivers.len())].clone(),
                to: id_expr(rng, reads),
                paths: random_paths(rng, &heard_moves(record)),
            }
        }
        _ => Kind::Call {
            request: random_request(rng, reads),
            paths: random_paths(rng, &moves),
        },
    };
    Plan { kind, input }
}

fn random_app(rng: &mut Rng) -> Vec<Act> {
    let mut acts = Vec::new();
    for record in TYPES {
        let timers = random_timers(rng, record);
        for action in first_moves(record) {
            let reads = Reads {
                record: false,
                input: true,
            };
            let mut effects = Vec::new();
            for field in ["flag", "n", "note", "status"] {
                effects.push((field, field_value(rng, field, reads)));
            }
            for field in ["at", "m", "peer", "wait"] {
                if rng.chance(40) {
                    effects.push((field, field_value(rng, field, reads)));
                }
            }
            let plans = (0..rng.below(3))
                .map(|_| random_plan(rng, record, reads, &timers))
                .collect();
            acts.push(Act {
                name: action,
                record,
                sources: None,
                takes_input: true,
                guard: if rng.chance(50) { E::Bool(true) } else { bool_expr(rng, 1, reads) },
                effects,
                plans,
            });
        }
        let later = later_moves(record).into_iter().map(|action| (action, true));
        for (action, takes_input) in later.chain(heard_moves(record).into_iter().map(|action| (action, false))) {
            let reads = Reads {
                record: true,
                input: takes_input,
            };
            let mut sources: Vec<&'static str> = STATUSES.iter().copied().filter(|_| rng.chance(60)).collect();
            if sources.is_empty() {
                sources.push(rng.pick(&STATUSES));
            }
            let mut effects = Vec::new();
            for (field, _, _) in FIELDS {
                if rng.chance(45) {
                    effects.push((field, field_value(rng, field, reads)));
                }
            }
            let plans = (0..rng.below(3))
                .map(|_| random_plan(rng, record, reads, &timers))
                .collect();
            acts.push(Act {
                name: action,
                record,
                sources: Some(sources),
                takes_input,
                guard: if rng.chance(30) { E::Bool(true) } else { bool_expr(rng, 2, reads) },
                effects,
                plans,
            });
        }
    }
    acts
}

fn plain_field(field: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(field),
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

fn record_of(record: &str) -> Record {
    Record {
        name: name(record),
        fields: vec![
            plain_field("at", Type::Time, Some(Value::Time(time(0)))),
            plain_field("flag", Type::Bool, None),
            plain_field("m", Type::Int, Some(int(3))),
            plain_field("n", Type::Int, None),
            plain_field("note", Type::Text, None),
            plain_field("peer", Type::Id(name(RECEIVER)), Some(id_of(0))),
            plain_field(
                "status",
                Type::Sum(STATUSES.iter().map(|one| (name(one), None)).collect()),
                None,
            ),
            plain_field("wait", Type::Milliseconds, Some(millis(5))),
        ],
        status: name("status"),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
        status_sentences: Default::default(),
    }
}

fn input_schema() -> InputSchema {
    let key = |key: &str, ty| InputKey {
        name: name(key),
        ty,
        source: InputSource::Caller,
    };
    InputSchema {
        keys: vec![
            key("b", Type::Bool),
            key("i", Type::Int),
            key("ms", Type::Milliseconds),
            key("who", Type::Id(name(RECEIVER))),
        ],
    }
}

fn input_map(input: &[(&'static str, E)], record: &str) -> BTreeMap<Name, Expr> {
    input.iter().map(|(key, value)| (name(key), value.ir(record))).collect()
}

fn ir_app(acts: &[Act]) -> App {
    let mut timers = Vec::new();
    let actions = acts
        .iter()
        .map(|act| {
            let follow_ons = act
                .plans
                .iter()
                .map(|plan| match &plan.kind {
                    Kind::Timer {
                        name: timer,
                        fires,
                        wait,
                    } => {
                        if !timers.iter().any(|declared: &Timer| declared.name == name(timer)) {
                            timers.push(Timer {
                                name: name(timer),
                                record: name(act.record),
                                when: TimerWhen::Wait { after: wait.ir(act.record) },
                                fires: name(fires),
                            });
                        }
                        FollowOn::ArmTimer {
                            timer: name(timer),
                            input: input_map(&plan.input, act.record).into(),
                        }
                    }
                    Kind::Intent { action } => FollowOn::Intent {
                        action: name(action),
                        on: Target::This,
                        input: input_map(&plan.input, act.record).into(),
                    },
                    Kind::Message { action, to, paths } => FollowOn::Message {
                        record: name(RECEIVER),
                        action: name(action),
                        to: to.ir(act.record),
                        input: input_map(&plan.input, act.record).into(),
                        paths: paths.ir(),
                    },
                    Kind::Call { request, paths } => FollowOn::OutsideCall {
                        destination: name("outside"),
                        request: request.value.ir(act.record),
                        paths: paths.ir(),
                    },
                })
                .collect();
            Action {
                name: name(&act.name),
                record: name(act.record),
                sources: match &act.sources {
                    None => Sources::Absent,
                    Some(from) => Sources::Statuses(from.iter().map(|one| name(one)).collect()),
                },
                input: if act.takes_input { input_schema() } else { InputSchema { keys: Vec::new() } },
                guard: vec![Require {
                    condition: act.guard.ir(act.record),
                    sentence: Sentence("a sampled guard".to_string().into()),
                }],
                effects: act
                    .effects
                    .iter()
                    .map(|(field, value)| Effect::Set {
                        on: Target::This,
                        field: name(field),
                        value: value.ir(act.record),
                    })
                    .collect(),
                follow_ons,
                published: false,
                sentence: None,
            }
        })
        .collect();
    App {
        records: TYPES.iter().map(|record| record_of(record)).collect(),
        actions,
        rules: Vec::new(),
        timers,
        imports: Vec::new(),
        integrations: vec![Integration::Destination(Destination {
            name: name("outside"),
            deadline: Milliseconds(1),
            honours_keys: true,
            may_carry_personal_data: false,
            keeps_keys_for: None,
            status_query: None,
            at_most_once: false,
            middleware: None,
            params: Default::default(),
            keys: Vec::new(),
            reach: Reach::Endpoint(Endpoint {
                scheme: Scheme::Https,
                host: "outside.example".to_string().into(),
                port: 443,
                path_prefix: "/".to_string().into(),
                streamed: None,
            }),
        })],
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

fn lean_effects(effects: &[(&'static str, E)], table: &[(&str, &str, &str)]) -> String {
    let each: Vec<String> = effects
        .iter()
        .map(|(key, value)| format!("⟨{}, {}⟩", lean_of(table, key), value.lean()))
        .collect();
    format!("[{}]", each.join(", "))
}

fn lean_app(acts: &[Act]) -> String {
    let actions: Vec<String> = acts
        .iter()
        .map(|act| {
            let start = match &act.sources {
                None => "(.firstMove initial)".to_string(),
                Some(from) => {
                    let names: Vec<String> = from.iter().map(|one| format!("\"{one}\"")).collect();
                    format!("(.fromStatuses [{}])", names.join(", "))
                }
            };
            let plans: Vec<String> = act
                .plans
                .iter()
                .map(|plan| {
                    let input = lean_effects(&plan.input, &INPUTS);
                    match &plan.kind {
                        Kind::Timer {
                            name: timer,
                            fires,
                            wait,
                        } => format!("⟨\"{timer}\", .timer \"{fires}\" {}, {input}⟩", wait.lean()),
                        Kind::Intent { action } => format!("⟨\"intent\", .intent \"{action}\", {input}⟩"),
                        Kind::Message { action, to, paths } => {
                            format!("⟨\"message\", .message \"{action}\" {} {}, {input}⟩", to.lean(), paths.lean())
                        }
                        Kind::Call { request, paths } => format!(
                            "⟨\"call\", .call ⟨{}, {}⟩ {}, []⟩",
                            request.ty,
                            request.value.lean(),
                            paths.lean()
                        ),
                    }
                })
                .collect();
            format!(
                "⟨\"{}\", \"{}\", {start}, {}, {}, [{}]⟩",
                act.name,
                act.record,
                act.guard.lean(),
                lean_effects(&act.effects, &FIELDS),
                plans.join(", "),
            )
        })
        .collect();
    format!("⟨[{}]⟩", actions.join(",\n  "))
}

// ---- one step, in both forms ----

#[derive(Clone, Debug)]
struct GivenInput {
    b: bool,
    i: i128,
    ms: i128,
    who: usize,
}

impl GivenInput {
    fn random(rng: &mut Rng) -> Self {
        Self {
            b: rng.chance(50),
            i: rng.small(),
            ms: rng.natural(),
            who: rng.below(IDS),
        }
    }

    fn values(&self) -> BTreeMap<Name, Value> {
        [
            (name("b"), Value::Bool(self.b)),
            (name("i"), int(self.i)),
            (name("ms"), millis(self.ms)),
            (name("who"), id_of(self.who)),
        ]
        .into()
    }

    fn lean(&self) -> String {
        format!(
            "(rowFrom [⟨iB, {}⟩, ⟨iI, ({} : Int)⟩, ⟨iMs, ({} : Int)⟩, ⟨iWho, ({} : Nat)⟩])",
            self.b, self.i, self.ms, self.who
        )
    }
}

#[derive(Clone, Copy, Debug)]
enum Ended {
    Failed,
    Unknown,
    Refused,
}

#[derive(Clone, Debug)]
enum Sampled {
    Idle,
    Call { action: String, id: usize, input: GivenInput, now: i128 },
    Deliver { position: usize, answer: GivenInput, now: i128 },
    GiveUp { position: usize, ended: Ended, answer: GivenInput, now: i128 },
}

impl Sampled {
    fn lean(&self) -> String {
        match self {
            Sampled::Idle => ".idle".to_string(),
            Sampled::Call { action, id, input, now } => {
                format!(".call \"{action}\" {id} {} (atTime {now})", input.lean())
            }
            Sampled::Deliver { position, answer, now } => {
                format!(".deliver {position} {} (atTime {now})", answer.lean())
            }
            Sampled::GiveUp {
                position,
                ended,
                answer,
                now,
            } => {
                let ended = match ended {
                    Ended::Failed => ".failed",
                    Ended::Unknown => ".unknown",
                    Ended::Refused => ".refused",
                };
                format!(".giveUp {position} {ended} {} (atTime {now})", answer.lean())
            }
        }
    }
}

fn random_step(rng: &mut Rng, acts: &[Act], queued: usize) -> Sampled {
    let now = rng.moment();
    let answer = GivenInput::random(rng);
    // A position past the queue's end is a step too, and it must do nothing on either side.
    let position = rng.below(queued + 1);
    match rng.below(20) {
        0 => Sampled::Idle,
        1..=10 => Sampled::Call {
            action: acts[rng.below(acts.len())].name.clone(),
            id: rng.below(IDS),
            input: answer,
            now,
        },
        11..=16 => Sampled::Deliver { position, answer, now },
        _ => Sampled::GiveUp {
            position,
            ended: match rng.below(3) {
                0 => Ended::Failed,
                1 => Ended::Unknown,
                _ => Ended::Refused,
            },
            answer,
            now,
        },
    }
}

// ---- the Rust side ----

#[derive(Clone, Debug)]
enum RowKind {
    Timer { timer: Name, fires: Name, due: i128 },
    Intent { action: Name },
    Message { action: Name, to: String, paths: OutcomePaths },
    Call { request: String, paths: OutcomePaths },
}

#[derive(Clone, Debug)]
struct Row {
    kind: RowKind,
    /// The record whose commit armed it: its type and its id.
    record: Name,
    sender: String,
    input: BTreeMap<Name, Value>,
}

impl Row {
    /// This row is a new arming of the timer that row holds, on the same record.
    fn replaces(&self, older: &Row) -> bool {
        let (RowKind::Timer { timer, .. }, RowKind::Timer { timer: other, .. }) = (&self.kind, &older.kind) else {
            return false;
        };
        timer == other && self.record == older.record && self.sender == older.sender
    }
}

#[derive(Default)]
struct World {
    records: BTreeMap<(String, String), BTreeMap<Name, Value>>,
    pending: Vec<Row>,
    /// How many armings a later arming has replaced.
    replaced: usize,
}

impl World {
    /// One commit's row joins the queue. A record holds one arming per timer (`follow_timers`, S-WORK-02).
    fn queue(&mut self, row: Row) {
        let before = self.pending.len();
        self.pending.retain(|older| !row.replaces(older));
        self.replaced += before - self.pending.len();
        self.pending.push(row);
    }
}

fn number_of(number: &Int) -> i128 {
    let magnitude = number
        .magnitude()
        .iter()
        .fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if number.is_negative() { -magnitude } else { magnitude }
}

fn show_value(value: &Value) -> String {
    match value {
        Value::Bool(holds) => holds.to_string(),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => number_of(number).to_string(),
        Value::Text(text) => text.as_str().to_string(),
        Value::Sum { variant, .. } => variant.as_str().to_string(),
        Value::Id { id, .. } => id.as_str().to_string(),
        other => format!("{other:?}"),
    }
}

fn show_values(keys: impl Iterator<Item = &'static str>, values: &BTreeMap<Name, Value>) -> String {
    let shown: Vec<String> = keys
        .map(|key| format!("{key}={}", values.get(&name(key)).map_or("?".to_string(), show_value)))
        .collect();
    shown.join(" ")
}

fn show_paths(paths: &OutcomePaths) -> String {
    let of = |path: &Option<Name>| path.as_ref().map_or("-", Name::as_str).to_string();
    [
        of(&paths.applied),
        of(&paths.failed),
        of(&paths.unknown),
        of(&paths.refused),
    ]
    .join("/")
}

/// What Lean prints for a message's outcome, which holds no input: a row there gives every key a value, and
/// its blank row is the value it gives where nothing was given. This only prints: no move reads these.
fn blank_input() -> BTreeMap<Name, Value> {
    GivenInput {
        b: false,
        i: 0,
        ms: 0,
        who: 0,
    }
    .values()
}

fn show_row(row: &Row) -> String {
    let sender = format!("sender={}", row.sender);
    let blank = blank_input();
    let holds = if row.input.is_empty() { &blank } else { &row.input };
    let input = show_values(INPUTS.iter().map(|entry| entry.0), holds);
    match &row.kind {
        RowKind::Timer { fires, due, .. } => format!("timer fires={} due={due} {sender} {input}", fires.as_str()),
        RowKind::Intent { action } => format!("intent action={} {sender} {input}", action.as_str()),
        RowKind::Message { action, to, paths } => format!(
            "message action={} to={to} paths={} {sender} {input}",
            action.as_str(),
            show_paths(paths)
        ),
        RowKind::Call { request, paths } => format!("call request={request} paths={} {sender}", show_paths(paths)),
    }
}

fn show_world(world: &World, out: &mut String) {
    for ((record, id), fields) in &world.records {
        let shown = show_values(FIELDS.iter().map(|entry| entry.0), fields);
        writeln!(out, " {record} {id} {shown}").expect("writing to a string");
    }
    for row in &world.pending {
        writeln!(out, " row {}", show_row(row)).expect("writing to a string");
    }
}

fn row_of(table: &TransitionTable, planned: &Planned<Value>, record: &Name, sender: &str) -> Row {
    let row = |kind, input: &BTreeMap<Name, Value>| Row {
        kind,
        record: record.clone(),
        sender: sender.to_string(),
        input: input.clone(),
    };
    match planned {
        Planned::ArmTimer { timer, at, input } => {
            let fires = table.app().timer(timer).expect("a declared timer").fires.clone();
            let Value::Time(Time(due)) = at else {
                panic!("a timer's time is a time");
            };
            row(
                RowKind::Timer {
                    timer: timer.clone(),
                    fires,
                    due: number_of(due),
                },
                input,
            )
        }
        Planned::Intent { action, input, .. } => row(RowKind::Intent { action: action.clone() }, input),
        Planned::Message { action, to, input, paths } => row(
            RowKind::Message {
                action: action.clone(),
                to: show_value(to),
                paths: paths.clone(),
            },
            input,
        ),
        Planned::OutsideCall { request, paths, .. } => row(
            RowKind::Call {
                request: show_value(request),
                paths: paths.clone(),
            },
            &BTreeMap::new(),
        ),
        other => panic!("a sample plans only these: {other:?}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Result_ {
    Nothing,
    Applied,
    Refused,
}

/// The record type that declares the action of this name. A sampled app names each action after its type, so one
/// type declares each name.
fn type_declaring<'a>(table: &'a TransitionTable, action: &Name) -> Option<&'a Name> {
    table.app().actions.iter().find(|one| one.name == *action).map(|one| &one.record)
}

/// One move through the one step, on one actor's records.
fn run_move(
    table: &TransitionTable,
    world: &mut World,
    action: &Name,
    id: &str,
    input: &BTreeMap<Name, Value>,
    now: i128,
    out: &mut String,
) -> Result_ {
    let Some(declared) = type_declaring(table, action).and_then(|set| table.app().action(set, action)) else {
        return Result_::Nothing;
    };
    let record = declared.record.clone();
    let key = (record.as_str().to_string(), id.to_string());
    let opaque = OpaqueId::new(id.to_string());
    let principal = Principal::verified(CallerKind::Platform, OpaqueId::new("kernel".to_string()), None);
    let mut actor = ActorRecords::new();
    if let Some(fields) = world.records.get(&key) {
        actor = actor.with_stored(&record, &opaque, fields.clone());
    }
    let request: Vec<(String, Value)> = input
        .iter()
        .map(|(key, value)| (key.as_str().to_string(), value.clone()))
        .collect();
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: time(now),
        stored_bytes: None,
    };
    let checked = declared.input.check_request(&request, &server).expect("a sampled input fits");
    let one = Move {
        set: declared.record.clone(),
        action: action.clone(),
        record: opaque.clone(),
        input: checked,
        now: time(now),
        principal,
        cause: Cause::Request,
    };
    match step(table, &actor, &one) {
        StepOutcome::Applied(moved) => {
            let after = moved.next_records().record(&record, &opaque).expect("the move's own record");
            world.records.insert(key, after.clone());
            for planned in moved.follow_ons() {
                world.queue(row_of(table, planned, &record, id));
            }
            Result_::Applied
        }
        StepOutcome::Refused(refused) => {
            // A guard that stops says why, and an effect or a follow-on that stops only which (S-COMMIT-02).
            match &refused.refusal {
                Refusal::CouldNotRun(why) => {
                    writeln!(out, "could not run {}: {why:?}", action.as_str()).expect("writing to a string");
                }
                Refusal::EffectCannotApply { .. } => {
                    writeln!(out, "could not run {}: an effect", action.as_str()).expect("writing to a string");
                }
                _ => {}
            }
            Result_::Refused
        }
    }
}

fn path_of(paths: &OutcomePaths, ended: Ended) -> Option<&Name> {
    match ended {
        Ended::Failed => paths.failed.as_ref(),
        Ended::Unknown => paths.unknown.as_ref(),
        Ended::Refused => paths.refused.as_ref(),
    }
}

/// What a move that was given these values takes: an action with no input keys takes none (S-IR-06).
fn input_for(table: &TransitionTable, action: &Name, given: &GivenInput) -> BTreeMap<Name, Value> {
    let declared = type_declaring(table, action).and_then(|set| table.app().action(set, action));
    if declared.is_some_and(|action| action.input.keys.is_empty()) {
        BTreeMap::new()
    } else {
        given.values()
    }
}

fn take_step(table: &TransitionTable, world: &mut World, sampled: &Sampled, out: &mut String) -> Result_ {
    match sampled {
        Sampled::Idle => Result_::Nothing,
        Sampled::Call { action, id, input, now } => {
            let action = name(action);
            let input = input_for(table, &action, input);
            run_move(table, world, &action, &id.to_string(), &input, *now, out)
        }
        Sampled::Deliver { position, answer, now } => {
            let Some(row) = world.pending.get(*position).cloned() else {
                return Result_::Nothing;
            };
            if let RowKind::Timer { due, .. } = &row.kind {
                if *due > *now {
                    return Result_::Nothing;
                }
            }
            world.pending.remove(*position);
            match &row.kind {
                RowKind::Timer { fires, .. } => run_move(table, world, fires, &row.sender, &row.input, *now, out),
                RowKind::Intent { action } => run_move(table, world, action, &row.sender, &row.input, *now, out),
                RowKind::Message { action, to, paths } => {
                    let result = run_move(table, world, action, to, &row.input, *now, out);
                    let path = if result == Result_::Applied { &paths.applied } else { &paths.refused };
                    if let Some(path) = path {
                        world.queue(Row {
                            kind: RowKind::Intent { action: path.clone() },
                            record: row.record.clone(),
                            sender: row.sender.clone(),
                            input: BTreeMap::new(),
                        });
                    }
                    result
                }
                RowKind::Call { paths, .. } => match &paths.applied {
                    Some(path) => {
                        let input = input_for(table, path, answer);
                        run_move(table, world, path, &row.sender, &input, *now, out)
                    }
                    None => Result_::Nothing,
                },
            }
        }
        Sampled::GiveUp {
            position,
            ended,
            answer,
            now,
        } => {
            let Some(row) = world.pending.get(*position).cloned() else {
                return Result_::Nothing;
            };
            if let RowKind::Timer { due, .. } = &row.kind {
                if *due > *now {
                    return Result_::Nothing;
                }
            }
            world.pending.remove(*position);
            let path = match &row.kind {
                RowKind::Timer { .. } | RowKind::Intent { .. } => None,
                RowKind::Message { paths, .. } | RowKind::Call { paths, .. } => path_of(paths, *ended),
            };
            match path {
                Some(path) => {
                    let input = input_for(table, path, answer);
                    run_move(table, world, path, &row.sender, &input, *now, out)
                }
                None => Result_::Nothing,
            }
        }
    }
}

fn lean_prelude() -> String {
    let mut text = String::from(
        "import Translation.Trace\n\nopen Translation Translation.Trace\n\nset_option maxRecDepth 100000\n\n",
    );
    for (key, abbreviation, ty) in FIELDS {
        if abbreviation != "statusField" {
            writeln!(text, "abbrev {abbreviation} : Field := ⟨\"{key}\", {ty}⟩").expect("writing to a string");
        }
    }
    for (key, abbreviation, ty) in INPUTS {
        writeln!(text, "abbrev {abbreviation} : Field := ⟨\"{key}\", {ty}⟩").expect("writing to a string");
    }
    let names = |table: &[(&str, &str, &str)]| {
        let names: Vec<&str> = table.iter().map(|entry| entry.1).collect();
        names.join(", ")
    };
    write!(
        text,
        "\ndef initial : Row := rowFrom [⟨fAt, (0 : Int)⟩, ⟨fM, (3 : Int)⟩, ⟨fPeer, (0 : Nat)⟩, ⟨fWait, (5 : Int)⟩]\n\
         def fields : List Field := [{}]\ndef inputs : List Field := [{}]\n\
         def types : List String := [\"A\", \"B\"]\ndef ids : List Nat := List.range {IDS}\n\n",
        names(&FIELDS),
        names(&INPUTS),
    )
    .expect("writing to a string");
    text
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, seed, samples, steps, out_dir] = args.as_slice() else {
        eprintln!("usage: compare <seed> <samples> <steps each> <directory>");
        return ExitCode::from(2);
    };
    let seed: u64 = seed.parse().expect("a seed");
    let samples: usize = samples.parse().expect("a count of samples");
    let steps: usize = steps.parse().expect("a count of steps");
    let mut rng = Rng(seed.wrapping_mul(2).wrapping_add(0x9E37_79B9_7F4A_7C15));
    let mut lean = lean_prelude();
    let mut trace = String::new();
    let mut main_lines = Vec::new();
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(1),
    };
    let (mut applied, mut refused, mut nothing, mut stopped, mut replaced) = (0, 0, 0, 0, 0);
    let mut shown_rows = [0_usize; 4];
    for sample in 0..samples {
        let acts = random_app(&mut rng);
        let app = ir_app(&acts);
        if let Err(refusal) = check_app(&app, &ceilings) {
            eprintln!("the loader refuses sample {sample}: {refusal:?}");
            return ExitCode::from(2);
        }
        let table = TransitionTable::new(app);
        let mut world = World::default();
        let mut sampled = Vec::new();
        writeln!(trace, "sample {sample}").expect("writing to a string");
        for number in 0..steps {
            let one = random_step(&mut rng, &acts, world.pending.len());
            let mut out = String::new();
            let result = take_step(&table, &mut world, &one, &mut out);
            match result {
                Result_::Applied => applied += 1,
                Result_::Refused => refused += 1,
                Result_::Nothing => nothing += 1,
            }
            trace.push_str(&out);
            stopped += out.lines().count();
            let shown = match result {
                Result_::Applied => "applied",
                Result_::Refused => "refused",
                Result_::Nothing => "none",
            };
            writeln!(trace, "step {number} {shown}").expect("writing to a string");
            show_world(&world, &mut trace);
            for row in &world.pending {
                let kind = match row.kind {
                    RowKind::Timer { .. } => 0,
                    RowKind::Intent { .. } => 1,
                    RowKind::Message { .. } => 2,
                    RowKind::Call { .. } => 3,
                };
                shown_rows[kind] += 1;
            }
            sampled.push(one.lean());
        }
        replaced += world.replaced;
        write!(
            lean,
            "def app{sample} : App := {}\n\ndef steps{sample} : List Step := [{}]\n\n",
            lean_app(&acts),
            sampled.join(",\n  "),
        )
        .expect("writing to a string");
        main_lines.push(format!(
            "  IO.println \"sample {sample}\"\n  for line in showRun types ids fields inputs app{sample} steps{sample} do\n    IO.println line\n"
        ));
    }
    write!(lean, "def main : IO Unit := do\n{}", main_lines.concat()).expect("writing to a string");
    // A comparison that exercised nothing proves nothing.
    if applied == 0 || refused == 0 || stopped == 0 || replaced == 0 || shown_rows.contains(&0) {
        eprintln!(
            "the sample exercised too little: {applied} applied, {refused} refused, {stopped} stopped, {replaced} armings replaced, rows {shown_rows:?}"
        );
        return ExitCode::from(2);
    }
    std::fs::write(format!("{out_dir}/Sample.lean"), lean).expect("writing the Lean file");
    std::fs::write(format!("{out_dir}/rust.trace"), trace).expect("writing the Rust side's trace");
    println!(
        "{samples} apps, {} steps: {applied} moves applied, {refused} refused of which {stopped} stopped, {nothing} with no move, {replaced} armings replaced",
        samples * steps
    );
    ExitCode::SUCCESS
}
