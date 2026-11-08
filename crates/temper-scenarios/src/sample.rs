//! A small actor for the simulator's own scenarios. It lives only here.
//!
//! A request is one line of text. `add 7` writes two rows, which only ever exist together.
//! `read` lists what it finds, `epoch` says its holder's epoch and `now` its wall clock. `relay 7 x` does what `add` does
//! and sends `x` an `add 7`. `fail 7` does what `add` does, then sets a timer, sends a message and
//! returns an error, so none of it may ever show. `timed 7` does what `add` does and sets a timer
//! named for the write, due soon, in one successful run, and its row says so. `bulk 7 40` writes 40
//! such pairs from 7 on, large enough to span many pages. `page 7 3` lists at most 3 pair rows from write 7
//! on. `timer t 5000 2 1` sets timer `t` due in 5 s, with 2 retries, whose first run fails. `cancel t`
//! cancels it. A run of a timer writes `fired/<name>`.
use std::collections::BTreeMap;
use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::commit::MoveMachine;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_step::TransitionTable;

pub const DOOMED_TIMER: &str = "doomed";
pub const DOOMED_ACTOR: &str = "doomed";
/// How long after its run a `timed` write's timer comes due.
const TIMED_DUE_IN_MS: u64 = 2_000;
/// What a row says if a timer was set with it.
pub const TIMED: &[u8] = b"timed";
/// How long a `bulk` write's values are.
const BULK_VALUE_BYTES: usize = 1_024;

/// The row a write leaves.
pub fn row_key(id: u64) -> Vec<u8> {
    format!("row/{id:016}").into_bytes()
}
/// The row that goes with it.
pub fn pair_key(id: u64) -> Vec<u8> {
    format!("pair/{id:016}").into_bytes()
}
/// The timer a `timed` write sets.
pub fn timed_timer(id: u64) -> String {
    format!("w{id}")
}
/// The IDs under a prefix of rows as this actor's keys write them.
pub fn ids(rows: &[(Vec<u8>, Vec<u8>)]) -> Vec<u64> {
    rows.iter()
        .filter_map(|(key, _)| std::str::from_utf8(key).ok()?.rsplit('/').next()?.parse().ok())
        .collect()
}
/// The IDs of the writes among any rows of this actor.
pub fn written(rows: &[(Vec<u8>, Vec<u8>)]) -> Vec<u64> {
    let of_writes: Vec<_> = rows
        .iter()
        .filter(|(key, _)| key.starts_with(b"row/"))
        .cloned()
        .collect();
    ids(&of_writes)
}
/// The number in `add 7`.
pub fn request_id(body: &[u8]) -> Option<u64> {
    std::str::from_utf8(body)
        .ok()?
        .split_ascii_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
/// A request of the given kind.
pub fn request(kind: &str, id: u64) -> Vec<u8> {
    format!("{kind} {id}").into_bytes()
}

fn err(text: impl Into<String>) -> MachineError {
    MachineError(text.into())
}
fn put_both(txn: &mut impl Txn, id: u64) -> Result<(), MachineError> {
    put_pair(txn, id, b"1")
}
fn put_pair(txn: &mut impl Txn, id: u64, value: &[u8]) -> Result<(), MachineError> {
    txn.put(&row_key(id), value)?;
    txn.put(&pair_key(id), value)
}
fn seen(txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
    let rows = txn.list(b"row/", b"", usize::MAX)?;
    Ok(said(&rows))
}
/// A reply: these rows' IDs, as `ids_in_reply` reads them.
fn said(rows: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    let text: Vec<String> = ids(rows).iter().map(u64::to_string).collect();
    text.join(" ").into_bytes()
}
/// The IDs a reply lists.
pub fn ids_in_reply(reply: &[u8]) -> Vec<u64> {
    let text = String::from_utf8_lossy(reply);
    text.split_ascii_whitespace().filter_map(|id| id.parse().ok()).collect()
}

/// The actor every conformance scenario runs.
#[derive(Debug, Default)]
pub struct Sample;

impl ActorMachine for Sample {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let text = std::str::from_utf8(request).map_err(|_| err("a request is text"))?;
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        let number = |at: usize| -> Result<u64, MachineError> {
            words
                .get(at)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| err(format!("bad request: {text}")))
        };
        match words.first().copied() {
            Some("add") => {
                put_both(txn, number(1)?)?;
                seen(txn)
            }
            Some("read") => seen(txn),
            Some("page") => {
                let most = usize::try_from(number(2)?).map_err(|_| err("too many rows"))?;
                Ok(said(&txn.list(b"pair/", &pair_key(number(1)?), most)?))
            }
            Some("epoch") => Ok(txn.epoch().to_string().into_bytes()),
            Some("now") => Ok(txn.now().to_string().into_bytes()),
            Some("relay") => {
                let id = number(1)?;
                put_both(txn, id)?;
                let to = words.get(2).ok_or_else(|| err("a relay has a target"))?;
                txn.send(to, id, self::request("add", id));
                seen(txn)
            }
            Some("fail") => {
                let id = number(1)?;
                put_both(txn, id)?;
                txn.set_timer(DOOMED_TIMER, txn.now(), b"0", 0)?;
                txn.send(DOOMED_ACTOR, id, self::request("add", id));
                Err(err("this request always fails"))
            }
            Some("timed") => {
                let id = number(1)?;
                put_pair(txn, id, TIMED)?;
                txn.set_timer(&timed_timer(id), txn.now() + TIMED_DUE_IN_MS, &0_u64.to_be_bytes(), 8)?;
                seen(txn)
            }
            Some("bulk") => {
                let (first, count) = (number(1)?, number(2)?);
                for id in first..first.saturating_add(count) {
                    put_pair(txn, id, &[b'b'; BULK_VALUE_BYTES])?;
                }
                seen(txn)
            }
            Some("cancel") => {
                let name = words.get(1).ok_or_else(|| err("a timer has a name"))?;
                txn.cancel_timer(name)?;
                Ok(b"cancelled".to_vec())
            }
            Some("timer") => {
                let name = words.get(1).ok_or_else(|| err("a timer has a name"))?;
                let deadline = txn.now() + number(2)?;
                let retries = u32::try_from(number(3)?).map_err(|_| err("too many retries"))?;
                txn.set_timer(name, deadline, &number(4)?.to_be_bytes(), retries)?;
                Ok(b"set".to_vec())
            }
            _ => Err(err(format!("no such request: {text}"))),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        let fails = timer.payload.as_slice().try_into().map(u64::from_be_bytes).unwrap_or(0);
        if u64::from(timer.attempt) < fails {
            return Err(err("this run of the timer fails"));
        }
        txn.put(format!("fired/{}", timer.name).as_bytes(), &timer.attempt.to_be_bytes())
    }
}

// ---- The shipping app, on the real machine ----

/// The hash of the bundle an actor serves until it is deployed to the second.
pub const FIRST_BUNDLE: &str = "shipping-first";
/// The hash of the second.
pub const SECOND_BUNDLE: &str = "shipping-second";
/// The request that moves an actor to the second bundle, standing in for the app's pointer.
pub const DEPLOY: &[u8] = b"deploy the second bundle";
/// The request that puts a row in the actor's log that no commit wrote.
pub const DAMAGE: &[u8] = b"damage the next row of the log";
/// What an order starts with in its `total`.
pub const TOTAL: i128 = 10;
/// What the second bundle declares an order's `priority` starts as.
pub const PRIORITY: i128 = 7;
/// How long after the move that arms it `soon` comes due.
pub const SOON_MS: i128 = 2_000;

const BUNDLE_ROW: &[u8] = b"bundle";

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
/// is. The second version changes what the first did: `Ship` no longer ends in `Shipped` and makes another
/// label, a `Note` of a number at or above zero is refused, `Expired` takes an order out of `Closed`, no
/// order may be `Shipped`, and an order has a `priority`, with a declared initial value, that none stored
/// under the first version holds.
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
        &[value.clone()],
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
    let mut arm = action("Arm", from(OPEN), &[value.clone()], vec![set("last", input("value"))]);
    arm.follow_ons = vec![FollowOn::ArmTimer {
        timer: name_of("soon"),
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
                &[value.clone()],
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
            &[value.clone()],
            vec![set("last", input("value")), set("status", status("Planned"))],
        ),
        note,
        ship,
        action(
            "Close",
            from(OPEN),
            &[value.clone()],
            vec![set("last", input("value")), set("status", status("Closed"))],
        ),
        action(
            "Tally",
            from(OPEN),
            &[value, ("divisor", Type::Int)],
            vec![
                set("last", input("value")),
                set(
                    "count",
                    binary(BinaryOp::Add, own("count"), Expr::Literal(int_value(1))),
                ),
                set("ratio", binary(BinaryOp::Divide, own("total"), input("divisor"))),
            ],
        ),
        arm,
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
                fields: vec![status_of(&["Fresh"])],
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
        timers: vec![Timer {
            name: name_of("soon"),
            record: name_of("Order"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(SOON_MS))),
            },
            fires: name_of("Expired"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// The real machine, as a host makes one by `Default`, serving the bundle the actor's own row names, which it
/// reads as it starts, so that a request's own reads are the machine's. That row, and [`DAMAGE`], are all this
/// adds to it.
#[derive(Debug, Default)]
pub struct Shipping {
    second: bool,
}

impl Shipping {
    fn machine(&self) -> MoveMachine {
        let (bundle, control_position) = if self.second {
            (SECOND_BUNDLE, 2)
        } else {
            (FIRST_BUNDLE, 1)
        };
        MoveMachine::serving(
            TransitionTable::new(shipping_app(self.second)),
            bundle,
            control_position,
        )
    }
}

impl ActorMachine for Shipping {
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        // A new actor has no table to read yet, and so no bundle but the first.
        self.second = matches!(txn.get(BUNDLE_ROW), Ok(Some(_)));
        Ok(())
    }
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if request == DEPLOY {
            txn.put(BUNDLE_ROW, SECOND_BUNDLE.as_bytes())?;
            self.second = true;
            return Ok(DEPLOY.to_vec());
        }
        if request == DAMAGE {
            let next = txn.list(LOG_PREFIX, b"", usize::MAX)?.len();
            let at = u64::try_from(next).map_err(|_| err("too long a log"))?;
            txn.put(&log_key(at), b"no commit wrote this")?;
            return Ok(DAMAGE.to_vec());
        }
        self.machine().handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.machine().on_timer(timer, txn)
    }
}
