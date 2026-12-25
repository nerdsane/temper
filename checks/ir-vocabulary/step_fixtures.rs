//! `checks/49-ir-vocabulary`, third part (S-IR-04, S-IR-06): what the one step and the kernel's actor machine do
//! with a move, on fixture apps the one loader admits.
//!
//! Every effect reads the records as they were before the move, so its result stands whatever order the effects
//! are written in, on the worked example's loss message too, whose values here are what Quint gives: `t` is the
//! record before the move. A statechart runs as its written rules say, and most of all a self-transition that
//! calls no helper enters nothing. A field changes only through an effect its action declares, whatever the
//! keys of its input are called, on the move's own record and on a child it spawns or sets. A key its schema
//! does not declare is refused through the kernel's actor machine, which writes nothing for it, and a key the kernel
//! gives holds what that machine hands in. An integer keeps every bit past any machine word, through the one
//! step and through the machine's commit row.
//!
//! The rows behind the machine's transaction are the one thing this program stands in for. The script builds it
//! against v2's crates and runs it.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use with_authorizer::with_authorizer;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{Admitted, BundleFile, load};
use temper_check::loader_checks::{Ceilings, check_app};
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, UnaryOp};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::kinds::App;
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitCause, CommitKey, CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving, fire_key,
};
use temper_kernel::log::log_key;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::interpret::Planned;
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
const NOW: i128 = 5_000;
/// 2^128 - 1 and 2^128: the last number 128 bits hold, and the first they do not.
const TOP_OF_128_BITS: &str = "340282366920938463463374607431768211455";
const PAST_128_BITS: &str = "340282366920938463463374607431768211456";
/// 2^200 and what the operators make of it, each worked out apart from the code it checks.
const BIG: &str = "1606938044258990275541962092341162602522202993782792835301376";
const BIG_PLUS_ONE: &str = "1606938044258990275541962092341162602522202993782792835301377";
const BIG_NEGATED: &str = "-1606938044258990275541962092341162602522202993782792835301376";
const BIG_PLUS_ONE_NEGATED: &str = "-1606938044258990275541962092341162602522202993782792835301377";
const TWICE_BIG: &str = "3213876088517980551083924184682325205044405987565585670602752";
const THRICE_BIG: &str = "4820814132776970826625886277023487807566608981348378505904128";
const BIG_SQUARED: &str =
    "2582249878086908589655919172003011874329705792829223512830659356540647622016841194629645353280137831435903171972747493376";
const BIG_SQUARED_NEGATED: &str =
    "-2582249878086908589655919172003011874329705792829223512830659356540647622016841194629645353280137831435903171972747493376";
const THIRD_OF_BIG: &str = "535646014752996758513987364113720867507400997927597611767125";
const THIRD_OF_BIG_NEGATED: &str = "-535646014752996758513987364113720867507400997927597611767125";
const EARLIER: i128 = 1_000;
/// How long the statechart's delayed transition waits, as its spec says.
const THIRTY_SECONDS: i128 = 30_000;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(checks) = args.get(1) else {
        eprintln!("ir-vocabulary: needs the checks directory");
        return ExitCode::from(2);
    };
    let specs = Path::new(checks).join("quint-skin/apps");
    let mut broken = Vec::new();
    let ran = effects_read_the_records_before_the_move(&mut broken)
        .and_then(|()| the_loss_message(&specs, &mut broken))
        .and_then(|()| the_statechart(&specs, &mut broken));
    if let Err(why) = ran {
        // A move a fixture needs that does not run is what a broken step looks like here, so it counts as one.
        broken.push(why);
    }
    fields_change_only_through_effects(&mut broken);
    if let Err(why) = child_fields_change_only_through_effects(&mut broken) {
        broken.push(why);
    }
    undeclared_keys_through_the_machine(&mut broken);
    if let Err(why) = integers_past_128_bits(&mut broken) {
        broken.push(why);
    }
    if broken.is_empty() {
        println!("ir-vocabulary: step fixtures ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("ir-vocabulary: {line}");
    }
    ExitCode::FAILURE
}

// ---- building fixtures ----

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn number(value: i128) -> Expr {
    Expr::Literal(int(value))
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn this(record: &str, field: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(record),
        field: name(field),
    }
}

fn input(key: &str) -> Expr {
    Expr::Input(name(key))
}

fn time(value: i128) -> Value {
    Value::Time(Time(Int::from_i128(value)))
}

fn status_value(status: &str) -> Value {
    Value::Sum {
        variant: name(status),
        payload: None,
    }
}

fn text(value: &str) -> Value {
    Value::Text(value.to_string().into())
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

fn record(record: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>) -> Record {
    let [first, ..] = statuses else {
        panic!("a fixture's record has a status");
    };
    let status_type = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    let mut all = vec![plain_field("status", status_type, Some(status_value(first)))];
    all.extend(fields);
    Record {
        name: name(record),
        fields: all,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: parent.map(name),
    }
}

fn caller_key(key: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(key),
        ty,
        source: InputSource::Caller,
    }
}

fn action(action: &str, on: &str, sources: Sources, keys: Vec<InputKey>, effects: Vec<Effect>) -> Action {
    Action {
        name: name(action),
        record: name(on),
        sources,
        input: InputSchema { keys },
        guard: Vec::new(),
        effects,
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn from(status: &str) -> Sources {
    Sources::Statuses(vec![name(status)])
}

fn set(field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(field),
        value,
    }
}

fn app(records: Vec<Record>, actions: Vec<Action>) -> App {
    App {
        records,
        actions,
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

fn someone() -> Principal {
    Principal::verified(
        CallerKind::Person,
        OpaqueId::new("person-1".to_string()),
        Some(OpaqueId::new("person-1".to_string())),
    )
}

fn table_of(app: App, broken: &mut Vec<String>, what: &str) -> TransitionTable {
    if let Err(refusal) = check_app(&app, &CEILINGS) {
        broken.push(format!("the loader refused {what}: {refusal:?}"));
    }
    TransitionTable::new(app)
}

/// The record type that declares the action of this name. These fixtures loaded when an action was named by its name
/// alone, so one type declares each name.
fn type_declaring<'a>(table: &'a TransitionTable, action: &str) -> Option<&'a Name> {
    table.app().actions.iter().find(|one| one.name.as_str() == action).map(|one| &one.record)
}

/// One move through the one step, its keys through their own schema.
fn run_move(
    table: &TransitionTable,
    actor: &ActorRecords,
    action: &str,
    id: &str,
    keys: &[(&str, Value)],
) -> Result<Moved, String> {
    let declared = type_declaring(table, action)
        .and_then(|set| table.app().action(set, &name(action)))
        .ok_or_else(|| format!("{action} is not declared"))?;
    let request: Vec<(String, Value)> = keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect();
    let server = ServerValues {
        principal: someone(),
        commit_time: Time(Int::from_i128(NOW)),
        stored_bytes: None,
    };
    let checked = declared
        .input
        .check_request(&request, &server)
        .map_err(|why| format!("{action}'s input was refused: {why:?}"))?;
    let one = Move {
        set: declared.record.clone(),
        action: name(action),
        record: OpaqueId::new(id.to_string()),
        input: checked,
        now: Time(Int::from_i128(NOW)),
        principal: someone(),
        cause: Cause::Request,
    };
    match step(table, actor, &one) {
        StepOutcome::Applied(moved) => Ok(moved),
        StepOutcome::Refused(refused) => Err(format!("{action} was refused: {:?}", refused.refusal)),
    }
}

/// What a whole record holds: these fields, and the two times a move leaves on it.
fn whole_record(fields: &[(&str, Value)], created: i128, updated: i128) -> BTreeMap<Name, Value> {
    let mut made: BTreeMap<Name, Value> = fields.iter().map(|(field, value)| (name(field), value.clone())).collect();
    made.insert(name("created"), time(created));
    made.insert(name("updated"), time(updated));
    made
}

fn expect_record(
    what: &str,
    actor: &ActorRecords,
    record: &str,
    id: &str,
    expected: &BTreeMap<Name, Value>,
    broken: &mut Vec<String>,
) {
    let found = actor.record(&name(record), &OpaqueId::new(id.to_string()));
    if found.as_ref() != Some(expected) {
        broken.push(format!("{what}: the {record} {id} must hold {expected:?}, and holds {found:?}"));
    }
}

// ---- every effect reads the records before the move ----

const PART: &str = "p";

fn id_of_child(part: &str) -> Expr {
    binary(BinaryOp::ChildId, Expr::This, Expr::Literal(text(part)))
}

fn on_child(part: &str, field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::Child {
            record: name("Part"),
            id: id_of_child(part),
        },
        field: name(field),
        value,
    }
}

fn spawning(part: &str, amount: Expr) -> Effect {
    Effect::Spawn {
        record: name("Part"),
        id: id_of_child(part),
        fields: [(name("status"), Expr::Literal(status_value("Held"))), (name("amount"), amount)].into(),
    }
}

fn pair_app() -> App {
    let int_field = |field: &str| plain_field(field, Type::Int, Some(int(0)));
    let pair = record(
        "Pair",
        None,
        &["Live"],
        vec![int_field("first"), int_field("second"), int_field("seen")],
    );
    let part = record("Part", Some("Pair"), &["Held"], vec![plain_field("amount", Type::Int, None)]);
    let on_pair = |action_name: &str, keys: Vec<InputKey>, effects: Vec<Effect>| {
        action(action_name, "Pair", from("Live"), keys, effects)
    };
    let nine = || number(9);
    // How many parts hold 5, so that what it reads is the table, and what an effect on a part wrote shows.
    let parts_holding_five = Expr::Unary(
        UnaryOp::Size,
        Box::new(Expr::Bind {
            op: BindOp::Filter,
            over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Part"))))),
            bound: name("key"),
            body: Box::new(binary(
                BinaryOp::Equal,
                Expr::Field {
                    of: Box::new(binary(
                        BinaryOp::Get,
                        Expr::Table(name("Part")),
                        Expr::Bound(name("key")),
                    )),
                    record: name("Part"),
                    field: name("amount"),
                },
                number(5),
            )),
        }),
    );
    let own_first_by_table = Expr::Field {
        of: Box::new(binary(BinaryOp::Get, Expr::Table(name("Pair")), input("me"))),
        record: name("Pair"),
        field: name("first"),
    };
    let parts = || Expr::Unary(UnaryOp::Size, Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Part"))))));
    let mut set_then_follow = on_pair("SetThenFollow", Vec::new(), vec![set("first", nine())]);
    set_then_follow.follow_ons = vec![FollowOn::Intent {
        action: name("Noted"),
        on: Target::This,
        input: [(name("value"), this("Pair", "first"))].into(),
    }];
    app(
        vec![pair, part],
        vec![
            on_pair("SeedPart", Vec::new(), vec![spawning(PART, number(5))]),
            on_pair(
                "SwapOneWay",
                Vec::new(),
                vec![set("first", this("Pair", "second")), set("second", this("Pair", "first"))],
            ),
            on_pair(
                "SwapOtherWay",
                Vec::new(),
                vec![set("second", this("Pair", "first")), set("first", this("Pair", "second"))],
            ),
            on_pair(
                "SetThenCopy",
                Vec::new(),
                vec![set("first", nine()), set("seen", this("Pair", "first"))],
            ),
            on_pair(
                "CopyThenSet",
                Vec::new(),
                vec![set("seen", this("Pair", "first")), set("first", nine())],
            ),
            on_pair(
                "SetThenTable",
                vec![caller_key("me", Type::Id(name("Pair")))],
                vec![set("first", nine()), set("seen", own_first_by_table)],
            ),
            on_pair(
                "SetThenChild",
                Vec::new(),
                vec![set("first", nine()), on_child(PART, "amount", this("Pair", "first"))],
            ),
            on_pair(
                "ChildThenRead",
                Vec::new(),
                vec![on_child(PART, "amount", nine()), set("seen", parts_holding_five)],
            ),
            on_pair(
                "SpawnThenCount",
                Vec::new(),
                vec![spawning("q", number(1)), set("seen", parts())],
            ),
            on_pair(
                "SetThenSpawn",
                Vec::new(),
                vec![set("first", nine()), spawning("q", this("Pair", "first"))],
            ),
            set_then_follow,
            on_pair(
                "Noted",
                vec![caller_key("value", Type::Int)],
                vec![set("seen", input("value"))],
            ),
        ],
    )
}

/// A pair holding 1 and 2, with one part of 5 that its `SeedPart` move spawned.
fn seeded_pair(table: &TransitionTable) -> Result<ActorRecords, String> {
    let fields = whole_record(
        &[
            ("status", status_value("Live")),
            ("first", int(1)),
            ("second", int(2)),
            ("seen", int(0)),
        ],
        EARLIER,
        EARLIER,
    );
    let pair = ActorRecords::new().with_stored(&name("Pair"), &OpaqueId::new("one".to_string()), fields);
    Ok(run_move(table, &pair, "SeedPart", "one", &[])?.next_records().clone())
}

/// What the one part a move wrote holds.
fn amount_of_the_part_written(moved: &Moved) -> Option<Value> {
    moved.written().iter().find_map(|(of_type, id)| match id {
        Value::Id { id, .. } if *of_type == name("Part") => moved
            .next_records()
            .record(&name("Part"), id)
            .and_then(|fields| fields.get(&name("amount")).cloned()),
        _ => None,
    })
}

/// Every effect reads the records as they were before the move, in whatever order they are written, on the
/// move's own record, on a table, on a child and on a spawned child, and so does a follow-on.
fn effects_read_the_records_before_the_move(broken: &mut Vec<String>) -> Result<(), String> {
    let table = table_of(pair_app(), broken, "the pair app");
    let actor = seeded_pair(&table)?;
    let me = Value::Id {
        record: name("Pair"),
        id: OpaqueId::new("one".to_string()),
    };
    let own = |first: i128, second: i128, seen: i128| {
        whole_record(
            &[
                ("status", status_value("Live")),
                ("first", int(first)),
                ("second", int(second)),
                ("seen", int(seen)),
            ],
            EARLIER,
            NOW,
        )
    };
    // The move, its keys, what the pair holds after it, and what the part it writes holds if it writes one.
    let cases: [(&str, Vec<(&str, Value)>, BTreeMap<Name, Value>, Option<i128>); 9] = [
        ("SwapOneWay", Vec::new(), own(2, 1, 0), None),
        ("SwapOtherWay", Vec::new(), own(2, 1, 0), None),
        ("SetThenCopy", Vec::new(), own(9, 2, 1), None),
        ("CopyThenSet", Vec::new(), own(9, 2, 1), None),
        ("SetThenTable", vec![("me", me)], own(9, 2, 1), None),
        ("SetThenChild", Vec::new(), own(9, 2, 0), Some(1)),
        ("ChildThenRead", Vec::new(), own(1, 2, 1), Some(9)),
        ("SpawnThenCount", Vec::new(), own(1, 2, 1), Some(1)),
        ("SetThenSpawn", Vec::new(), own(9, 2, 0), Some(1)),
    ];
    for (action_name, keys, expected, part) in cases {
        let moved = run_move(&table, &actor, action_name, "one", &keys)?;
        expect_record(action_name, moved.next_records(), "Pair", "one", &expected, broken);
        let wanted = part.map(int);
        if amount_of_the_part_written(&moved).as_ref() != wanted.as_ref() {
            broken.push(format!(
                "{action_name} must leave the part it writes holding {wanted:?}, and it holds {:?}",
                amount_of_the_part_written(&moved)
            ));
        }
    }
    // A follow-on reads them too.
    let moved = run_move(&table, &actor, "SetThenFollow", "one", &[])?;
    match moved.follow_ons() {
        [Planned::Intent { input, .. }] if input.get(&name("value")) == Some(&int(1)) => {}
        other => broken.push(format!("a follow-on must read the record before the move, and left {other:?}")),
    }
    Ok(())
}

// ---- a spec through the skin and the one loader ----

fn loaded(specs: &Path, file: &str) -> Result<Admitted, String> {
    let spec = fs::read_to_string(specs.join(file)).map_err(|why| format!("{file}: {why}"))?;
    let bundle = [BundleFile {
        path: file.to_string(),
        text: spec,
    }];
    load(&bundle, &CEILINGS).map_err(|why| format!("{file} was refused: {why:?}"))
}

/// The worked example's loss message: the record takes the new loss time, what it held before stays what a
/// field and the message read, and the message sends the new loss time from the input.
fn the_loss_message(specs: &Path, broken: &mut Vec<String>) -> Result<(), String> {
    const LOST_AT: i128 = 777;
    let admitted = loaded(specs, "loss.qnt")?;
    let table = TransitionTable::new(admitted.ir);
    let keys = [("last_checked_ms", int(LOST_AT - 1))];
    let started = run_move(&table, &ActorRecords::new(), "start", "t", &keys)?;
    let keys = [("last_checked_ms", int(LOST_AT))];
    let lost = run_move(&table, started.next_records(), "record_loss", "t", &keys)?;
    let expected = whole_record(
        &[
            ("status", status_value("Complete")),
            ("last_checked_ms", int(LOST_AT)),
            ("verdict_ms", int(LOST_AT)),
            ("was_verdict_ms", int(0)),
        ],
        NOW,
        NOW,
    );
    expect_record("a recorded loss", lost.next_records(), "Test", "t", &expected, broken);
    match lost.follow_ons() {
        [Planned::ToOtherApp { action, input, .. }] => {
            if *action != name("note_transfer_loss") {
                broken.push(format!("the loss message names the action {action:?}"));
            }
            let sent = |key: &str| input.get(&name(key));
            if sent("transfer_lost_ms") != Some(&int(LOST_AT)) {
                broken.push(format!(
                    "the loss message must send the new loss time {LOST_AT}, and sends {:?}",
                    sent("transfer_lost_ms")
                ));
            }
            if sent("verdict_ms_before") != Some(&int(0)) {
                broken.push(format!(
                    "`t` is the record before the move, as Quint means it, so `t.verdict_ms` must send 0, and sends {:?}",
                    sent("verdict_ms_before")
                ));
            }
        }
        other => broken.push(format!("a recorded loss must leave one message, and left {other:?}")),
    }
    Ok(())
}

// ---- a statechart ----

/// One lamp's record, as a move must leave it.
#[derive(Clone)]
struct Lamp {
    status: &'static str,
    fan: &'static str,
    last_lit: &'static str,
    entries: i128,
    exits: i128,
    nudges: i128,
}

impl Lamp {
    fn whole(&self) -> BTreeMap<Name, Value> {
        whole_record(
            &[
                ("status", status_value(self.status)),
                ("fan", status_value(self.fan)),
                ("last_lit", status_value(self.last_lit)),
                ("entries", int(self.entries)),
                ("exits", int(self.exits)),
                ("nudges", int(self.nudges)),
            ],
            NOW,
            NOW,
        )
    }
}

/// The written rules, on a fixture statechart through the production skin, the one loader and the one step.
fn the_statechart(specs: &Path, broken: &mut Vec<String>) -> Result<(), String> {
    let admitted = loaded(specs, "statechart.qnt")?;
    flattened_to_no_new_kind(&admitted.ir, broken);
    let table = TransitionTable::new(admitted.ir);
    let mut lamp = Lamp {
        status: "Off",
        fan: "FanStill",
        last_lit: "Dim",
        entries: 0,
        exits: 0,
        nudges: 0,
    };
    let mut actor = run_move(&table, &ActorRecords::new(), "install", "l", &[])?
        .next_records()
        .clone();
    expect_record("an installed lamp", &actor, "Lamp", "l", &lamp.whole(), broken);

    // Each move, and what its apply says it does. Nothing here that the apply does not call runs.
    let brighten = run_move(&table, &run_move(&table, &actor, "switch_on", "l", &[])?.next_records().clone(), "brighten", "l", &[])?;
    match brighten.follow_ons() {
        [Planned::ArmTimer { timer, at, .. }] if *timer == name("dim_later") && *at == time(NOW + THIRTY_SECONDS) => {}
        other => broken.push(format!("brighten must arm dim_later for 30 seconds on, and left {other:?}")),
    }
    lamp.status = "Bright";
    lamp.entries = 2;
    expect_record("switch_on then brighten", brighten.next_records(), "Lamp", "l", &lamp.whole(), broken);
    actor = brighten.next_records().clone();
    let steps: [(&str, fn(&mut Lamp)); 9] = [
        // A self-transition that calls no helper enters nothing and leaves nothing.
        ("nudge", |lamp| lamp.nudges += 1),
        ("nudge", |lamp| lamp.nudges += 1),
        // One that calls both runs each once.
        ("relight", |lamp| {
            lamp.entries += 1;
            lamp.exits += 1;
        }),
        // A region moves on its own, and the status does not know.
        ("spin_up", |lamp| lamp.fan = "FanTurning"),
        // History is an explicit field: going out keeps where it was.
        ("switch_off", |lamp| {
            lamp.status = "Off";
            lamp.last_lit = "Bright";
            lamp.exits += 1;
        }),
        ("come_back", |lamp| {
            lamp.status = "Bright";
            lamp.entries += 1;
        }),
        // A delayed transition is a move like any other once its timer fires.
        ("dim_down", |lamp| {
            lamp.status = "Dim";
            lamp.entries += 1;
        }),
        ("switch_off", |lamp| {
            lamp.status = "Off";
            lamp.last_lit = "Dim";
            lamp.exits += 1;
        }),
        ("come_back", |lamp| {
            lamp.status = "Dim";
            lamp.entries += 1;
        }),
    ];
    for (action_name, what_it_does) in steps {
        let moved = run_move(&table, &actor, action_name, "l", &[])?;
        what_it_does(&mut lamp);
        expect_record(action_name, moved.next_records(), "Lamp", "l", &lamp.whole(), broken);
        // Nothing arms on entry, or otherwise leaves for later, unless its apply says so.
        let leaves_nothing = moved.follow_ons().is_empty();
        if !leaves_nothing {
            broken.push(format!(
                "{action_name} says nothing of later, and it left {:?}",
                moved.follow_ons()
            ));
        }
        actor = moved.next_records().clone();
    }

    // Entering Dim armed nothing just now. A delayed transition arms its timer only where an apply says so.
    Ok(())
}

/// A statechart's shorthand is flattened: one status, a named set of it, plain fields and one timer, with no
/// kind and no action for what the helpers hold.
fn flattened_to_no_new_kind(ir: &App, broken: &mut Vec<String>) {
    let Some(lamp) = ir.record(&name("Lamp")) else {
        broken.push("the statechart has no Lamp".to_string());
        return;
    };
    let mut statuses: Vec<&str> = lamp
        .statuses()
        .map(|statuses| statuses.keys().map(Name::as_str).collect())
        .unwrap_or_default();
    statuses.sort_unstable();
    if statuses != ["Bright", "Dim", "Off"] {
        broken.push(format!("a superstate is no status of its own, and the statuses are {statuses:?}"));
    }
    match lamp.superstates.as_slice() {
        [lit] if lit.name == name("Lit") && lit.statuses == [name("Dim"), name("Bright")] => {}
        other => broken.push(format!("a superstate is a named set of statuses kept for the sheet: {other:?}")),
    }
    if lamp.status != name("status") {
        broken.push(format!("the region must not take the status mark, and {:?} has it", lamp.status));
    }
    let is_payload_free = |field: &str| lamp.field(&name(field)).is_some_and(|field| field.ty.is_payload_free_sum());
    if !is_payload_free("fan") {
        broken.push("a region is a second payload-free field".to_string());
    }
    if lamp.field(&name("last_lit")).map(|field| &field.ty) != lamp.field(&name("status")).map(|field| &field.ty) {
        broken.push("history is an explicit field that holds a status".to_string());
    }
    for helper in ["entering", "leaving"] {
        if ir.actions.iter().any(|action| action.name == name(helper)) || lamp.field(&name(helper)).is_some() {
            broken.push(format!("{helper} is a helper the apply defs call, and it became a declaration"));
        }
    }
    match ir.timers.as_slice() {
        [timer] if timer.name == name("dim_later") && matches!(timer.when, TimerWhen::Wait { .. }) => {}
        other => broken.push(format!("a delayed transition is the one timer kind, and the timers are {other:?}")),
    }
    let arms_a_timer = |action: &Action| {
        action
            .follow_ons
            .iter()
            .any(|follow_on| matches!(follow_on, FollowOn::ArmTimer { .. }))
    };
    let arming: Vec<&str> = ir
        .actions
        .iter()
        .filter(|action| arms_a_timer(action))
        .map(|action| action.name.as_str())
        .collect();
    if arming != ["brighten"] {
        broken.push(format!("only the apply that says so arms a timer, and these do: {arming:?}"));
    }
}

// ---- a field changes only through a declared effect ----

/// A note whose every key shares a field's name, with effects on some of them only.
fn note_app() -> App {
    let note = record(
        "Note",
        None,
        &["Open", "Closed"],
        vec![
            plain_field("body", Type::Text, Some(text("first"))),
            plain_field("count", Type::Int, Some(int(0))),
            plain_field("tag", Type::Text, Some(text("kept"))),
        ],
    );
    let named_like_fields = || {
        vec![
            caller_key("body", Type::Text),
            caller_key("count", Type::Int),
            caller_key("tag", Type::Text),
        ]
    };
    app(
        vec![note],
        vec![
            action(
                "Write",
                "Note",
                Sources::Absent,
                named_like_fields(),
                vec![set("count", input("count"))],
            ),
            action(
                "Touch",
                "Note",
                from("Open"),
                named_like_fields(),
                vec![set("count", input("count"))],
            ),
            action("Nothing", "Note", from("Open"), named_like_fields(), Vec::new()),
        ],
    )
}

fn note_keys(count: i128) -> Vec<(&'static str, Value)> {
    vec![
        ("body", text("from the caller")),
        ("count", int(count)),
        ("tag", text("from the caller")),
    ]
}

fn fields_change_only_through_effects(broken: &mut Vec<String>) {
    let table = table_of(note_app(), broken, "the note app");
    let id = "n";
    let written = match run_move(&table, &ActorRecords::new(), "Write", id, &note_keys(1)) {
        Ok(written) => written,
        Err(why) => {
            broken.push(why);
            return;
        }
    };
    let as_written = |count: i128, created: i128, updated: i128| {
        whole_record(
            &[
                ("status", status_value("Open")),
                ("body", text("first")),
                ("count", int(count)),
                ("tag", text("kept")),
            ],
            created,
            updated,
        )
    };
    // A first move's keys reach no field but through its effects, and the rest keep their initial values.
    expect_record(
        "a key named like a field, on a first move with no effect on it",
        written.next_records(),
        "Note",
        id,
        &as_written(1, NOW, NOW),
        broken,
    );
    match run_move(&table, written.next_records(), "Touch", id, &note_keys(2)) {
        Err(why) => broken.push(why),
        Ok(moved) => expect_record(
            "a key named like a field, with no effect on it",
            moved.next_records(),
            "Note",
            id,
            &as_written(2, NOW, NOW),
            broken,
        ),
    }
    match run_move(&table, written.next_records(), "Nothing", id, &note_keys(3)) {
        Err(why) => broken.push(why),
        Ok(moved) => expect_record(
            "every key named like a field, on an action with no effect at all",
            moved.next_records(),
            "Note",
            id,
            &as_written(1, NOW, NOW),
            broken,
        ),
    }
}

/// A holder and its part, whose every key shares a field's name, with an effect on one of them only. A child
/// is where v1's params wrote same-named fields too (L2-086).
fn holder_app() -> App {
    let fields = || {
        vec![
            plain_field("body", Type::Text, Some(text("first"))),
            plain_field("count", Type::Int, Some(int(0))),
            plain_field("tag", Type::Text, Some(text("kept"))),
        ]
    };
    let named_like_fields = || {
        vec![
            caller_key("body", Type::Text),
            caller_key("count", Type::Int),
            caller_key("tag", Type::Text),
        ]
    };
    app(
        vec![
            record("Holder", None, &["Live"], fields()),
            record("Part", Some("Holder"), &["Held"], fields()),
        ],
        vec![
            action(
                "AddPart",
                "Holder",
                from("Live"),
                named_like_fields(),
                vec![Effect::Spawn {
                    record: name("Part"),
                    id: id_of_child(PART),
                    fields: [(name("count"), input("count"))].into(),
                }],
            ),
            action(
                "TouchPart",
                "Holder",
                from("Live"),
                named_like_fields(),
                vec![on_child(PART, "count", input("count"))],
            ),
        ],
    )
}

/// The one part this move wrote, whole.
fn part_written(moved: &Moved) -> Option<BTreeMap<Name, Value>> {
    moved.written().iter().find_map(|(of_type, id)| match id {
        Value::Id { id, .. } if *of_type == name("Part") => moved.next_records().record(&name("Part"), id),
        _ => None,
    })
}

fn child_fields_change_only_through_effects(broken: &mut Vec<String>) -> Result<(), String> {
    let table = table_of(holder_app(), broken, "the holder app");
    let at_rest = |status: &str, count: i128| {
        vec![
            ("status", status_value(status)),
            ("body", text("first")),
            ("count", int(count)),
            ("tag", text("kept")),
        ]
    };
    let id = OpaqueId::new("one".to_string());
    let holder = whole_record(&at_rest("Live", 0), EARLIER, EARLIER);
    let actor = ActorRecords::new().with_stored(&name("Holder"), &id, holder.clone());
    let keys = note_keys(7);
    let holder_is_untouched = |moved: &Moved, broken: &mut Vec<String>, what: &str| {
        for field in ["status", "body", "count", "tag"] {
            let found = moved.next_records().record(&name("Holder"), &id).and_then(|fields| fields.get(&name(field)).cloned());
            if found.as_ref() != holder.get(&name(field)) {
                broken.push(format!("{what}: the holder's {field} must stay as it was, and holds {found:?}"));
            }
        }
    };

    // A spawned child takes the fields its effect gives it, and its type's initial values for the rest.
    let spawned = run_move(&table, &actor, "AddPart", "one", &keys)?;
    let expected = whole_record(&at_rest("Held", 7), NOW, NOW);
    if part_written(&spawned).as_ref() != Some(&expected) {
        broken.push(format!(
            "a spawned child's keys named like its fields reach it only through its effect: it must hold \
             {expected:?}, and holds {:?}",
            part_written(&spawned)
        ));
    }
    holder_is_untouched(&spawned, broken, "a spawn with keys named like the holder's fields");

    // A set child changes in the one field its effect names.
    let held = spawned.next_records().clone();
    let touched = run_move(&table, &held, "TouchPart", "one", &note_keys(9))?;
    let expected = whole_record(&at_rest("Held", 9), NOW, NOW);
    if part_written(&touched).as_ref() != Some(&expected) {
        broken.push(format!(
            "a set child's keys named like its fields reach it only through its effect: it must hold {expected:?}, \
             and holds {:?}",
            part_written(&touched)
        ));
    }
    holder_is_untouched(&touched, broken, "a set on a child with keys named like the holder's fields");
    Ok(())
}

// ---- an undeclared key, through the kernel's actor machine ----

/// One actor's rows behind the transaction: all a machine sees of the world.
#[derive(Clone, Default, PartialEq)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    left: usize,
    /// How far the holder's clock stands from `NOW`, which can go back across a takeover.
    ahead: i128,
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        u64::try_from(NOW + self.ahead).unwrap_or_default()
    }

    fn epoch(&self) -> u64 {
        1
    }

    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }

    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self
            .rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }

    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }

    fn set_timer(&mut self, _name: &str, _deadline_ms: u64, _payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }

    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        self.left += 1;
        Ok(())
    }
}

/// The caller a machine's fixture moves are made for, an agent, so that who it is and who it acts for differ.
fn an_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_string()),
        Some(OpaqueId::new("person-1".to_string())),
    )
}

/// A note with a key of each source the machine has a value of, each stored by an effect, so that what the
/// machine hands in shows in its commit.
fn machine_app() -> App {
    let mut app = note_app();
    if let Some(note) = app.records.iter_mut().find(|record| record.name == name("Note")) {
        note.fields.extend([
            plain_field("seen", Type::Time, Some(time(0))),
            plain_field("by", Type::Principal, Some(Value::Principal(someone()))),
            plain_field("for_whom", Type::User, Some(Value::User(OpaqueId::new("nobody".to_string())))),
            plain_field("rate", Type::Int, Some(int(0))),
        ]);
    }
    if let Some(touch) = app.actions.iter_mut().find(|action| action.name == name("Touch")) {
        let server_key = |key: &str, ty: Type, source: ServerSource| InputKey {
            name: name(key),
            ty,
            source: InputSource::Server(source),
        };
        touch.input.keys.extend([
            server_key("at", Type::Time, ServerSource::CommitTime),
            server_key("who", Type::Principal, ServerSource::Principal),
            server_key("acting_for", Type::User, ServerSource::ActingFor),
            server_key("from_the_spec", Type::Int, ServerSource::Spec(int(5))),
        ]);
        touch.effects.extend([
            set("seen", input("at")),
            set("by", input("who")),
            set("for_whom", input("acting_for")),
            set("rate", input("from_the_spec")),
        ]);
    }
    app
}

fn request(set: &str, action: &str, keys: &[(&str, Value)]) -> MoveRequest {
    MoveRequest {
        set: name(set),
        action: name(action),
        record: OpaqueId::new("n".to_string()),
        input: keys.iter().map(|(key, value)| (key.to_string(), value.clone())).collect(),
        principal: an_agent(),
        key: format!("{action} {keys:?}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    }
}

fn with_key(mut keys: Vec<(&'static str, Value)>, key: &'static str, value: Value) -> Vec<(&'static str, Value)> {
    keys.retain(|(have, _)| *have != key);
    keys.push((key, value));
    keys
}

fn commit_at(rows: &Rows, position: u64) -> Result<CommitRecord, String> {
    let row = rows
        .rows
        .get(&log_key(position))
        .ok_or_else(|| format!("no commit at {position}"))?;
    CommitRecord::from_row(row).map_err(|why| format!("the commit at {position}: {why:?}"))
}

/// Sent as a caller sends it: bytes, in through what the host calls.
fn handled(machine: &mut MoveMachine, rows: &mut Rows, one: &MoveRequest) -> Result<MoveReply, String> {
    let bytes = one.to_bytes().map_err(|why| format!("{why:?}"))?;
    let reply = machine.handle(&bytes, rows).map_err(|why| format!("{why:?}"))?;
    MoveReply::from_bytes(&reply).map_err(|why| format!("{why:?}"))
}

fn undeclared_keys_through_the_machine(broken: &mut Vec<String>) {
    if let Err(why) = through_the_machine(broken) {
        broken.push(why);
    }
}

fn through_the_machine(broken: &mut Vec<String>) -> Result<(), String> {
    let serving = Serving {
        bundle: "the note app".to_string(),
        control_position: 0,
    };
    let mut machine = with_authorizer(TransitionTable::new(machine_app()), serving);
    let mut rows = Rows::default();
    match handled(&mut machine, &mut rows, &request("Note", "Write", &note_keys(1)))? {
        MoveReply::Applied { position: 0 } => {}
        other => broken.push(format!("a first move must commit at position 0, and got {other:?}")),
    }

    // Each is sent with all its other keys sound, so what it says is what its key is.
    let cases: [(&str, Vec<(&str, Value)>, &str); 7] = [
        (
            "an undeclared key",
            with_key(note_keys(2), "surprise", int(1)),
            "surprise",
        ),
        (
            "a key named like a field its schema does not declare",
            with_key(note_keys(2), "status", status_value("Closed")),
            "status",
        ),
        (
            "a key named like the time a record was created",
            with_key(note_keys(2), "created", time(1)),
            "created",
        ),
        ("a key the kernel gives", with_key(note_keys(2), "at", time(1)), "at"),
        (
            "a wrongly typed value",
            with_key(note_keys(2), "count", text("2")),
            "count",
        ),
        (
            "a key given twice",
            {
                let mut keys = note_keys(2);
                keys.push(("count", int(3)));
                keys
            },
            "count",
        ),
        (
            "a declared key left out",
            note_keys(2).into_iter().filter(|(key, _)| *key != "tag").collect(),
            "tag",
        ),
    ];
    for (what, keys, named) in cases {
        let before = rows.clone();
        let reply = handled(&mut machine, &mut rows, &request("Note", "Touch", &keys))?;
        match &reply {
            MoveReply::Refused {
                reason: RefusedFor::BadInput { why },
            } if why.contains(&format!("\"{named}\"")) => {}
            other => broken.push(format!(
                "{what} through the machine must be refused by its schema, naming {named}, and got {other:?}"
            )),
        }
        if rows != before {
            broken.push(format!("{what} was refused, and something changed"));
        }
    }

    // The same request, with those keys gone, is what commits: that is what the refusals turned on. Each key
    // the kernel gives holds what it says: the commit's time, ahead of the first move's here, then held when the
    // holder's clock goes back, the verified principal, who it acts for, and the spec's value.
    let later = NOW + 1_000;
    let expected = |count: i128, updated: i128| {
        whole_record(
            &[
                ("status", status_value("Open")),
                ("body", text("first")),
                ("count", int(count)),
                ("tag", text("kept")),
                ("seen", time(later)),
                ("by", Value::Principal(an_agent())),
                ("for_whom", Value::User(OpaqueId::new("person-1".to_string()))),
                ("rate", int(5)),
            ],
            NOW,
            updated,
        )
    };
    for (position, ahead, count) in [(1, 1_000, 2), (2, -1_000, 3)] {
        rows.ahead = ahead;
        match handled(&mut machine, &mut rows, &request("Note", "Touch", &note_keys(count)))? {
            MoveReply::Applied { position: at } if at == position => {}
            other => broken.push(format!("the sound request must commit at position {position}, and got {other:?}")),
        }
        let commit = commit_at(&rows, position)?;
        match commit.written.as_slice() {
            [written] if written.fields == expected(count, later) => {}
            other => broken.push(format!(
                "with the clock {ahead} ms from the first move's, keys named like fields reach a commit only through \
                 effects, and keys the kernel gives hold what it gives: it must hold {:?}, and holds {other:?}",
                expected(count, later)
            )),
        }
    }

    // A kernel move with an undeclared key has no caller, so its refusal is journaled, and it changes no record.
    // A commit arms the fire first, due by now and writing nothing, since a delivery with no arming fires nothing.
    let fire = Name::parse("fire").map_err(|why| format!("{why:?}"))?;
    let due = commit_at(&rows, 2)?.commit_time;
    let arming = CommitRecord {
        position: 3,
        action: Name::parse("Touch").map_err(|why| format!("{why:?}"))?,
        cause: CommitCause::Move(Cause::Request),
        principal: someone(),
        commit_time: due.clone(),
        written: Vec::new(),
        key: CommitKey::Caller("a fixture's arming".to_string()),
        params_digest: Vec::new(),
        bundle: "the note app".to_string(),
        control_position: 0,
        platform_positions: Vec::new(),
        follow_ons: vec![Planned::ArmTimer {
            timer: fire.clone(),
            at: Value::Time(due.clone()),
            input: BTreeMap::new(),
        }],
        follow_on_keys: vec![CommitKey::Kernel(b"a fixture's fire".to_vec())],
        next_due: Some(due),
        trace_context: Vec::new(),
        refused: None,
        fired: None,
        caused_by: None,
        message_outcome: None,
        claims: Vec::new(),
        asked_effects: Vec::new(),
        effect_journal: Vec::new(),
        previous_hash: Vec::new(),
        asked_modules: Vec::new(),
        module_journal: Vec::new(),
        egress_journal: Vec::new(),
        moved: None,
        standing: CauseStanding::MayChangeApps,
    };
    let row = arming.to_row().map_err(|why| format!("{why:?}"))?;
    rows.put(&log_key(3), &row).map_err(|why| format!("{why:?}"))?;
    let mut fired = request("Note", "Touch", &with_key(note_keys(4), "surprise", int(1)));
    fired.key = fire_key(3, &fire);
    let timer = DueTimer {
        name: fire.as_str().to_string(),
        deadline_ms: u64::try_from(NOW).unwrap_or_default(),
        attempt: 0,
        payload: fired.to_bytes().map_err(|why| format!("{why:?}"))?,
    };
    machine.on_timer(&timer, &mut rows).map_err(|why| format!("{why:?}"))?;
    let journaled = commit_at(&rows, 4)?;
    if !journaled.written.is_empty() || !matches!(journaled.refused, Some(RefusedFor::BadInput { .. })) {
        broken.push(format!(
            "a kernel move's undeclared key must be journaled as refused and write nothing: {journaled:?}"
        ));
    }
    Ok(())
}

// ---- integers past any machine word ----

fn big(digits: &str) -> Value {
    Value::Int(Int::from_decimal(digits).expect("a fixture's digits are a number"))
}

/// A number with a key to work it by, each operator's result stored.
fn big_app() -> App {
    let number = record(
        "Number",
        None,
        &["Live"],
        vec![
            plain_field("n", Type::Int, Some(int(0))),
            plain_field("below", Type::Bool, Some(Value::Bool(false))),
        ],
    );
    let key = || vec![caller_key("by", Type::Int)];
    let working = |action_name: &str, op: BinaryOp| {
        action(
            action_name,
            "Number",
            from("Live"),
            key(),
            vec![set("n", binary(op, this("Number", "n"), input("by")))],
        )
    };
    app(
        vec![number],
        vec![
            action("Start", "Number", Sources::Absent, key(), vec![set("n", input("by"))]),
            working("Add", BinaryOp::Add),
            working("Subtract", BinaryOp::Subtract),
            working("Multiply", BinaryOp::Multiply),
            working("Divide", BinaryOp::Divide),
            working("Remainder", BinaryOp::Remainder),
            action(
                "Compare",
                "Number",
                from("Live"),
                key(),
                vec![set("below", binary(BinaryOp::Less, this("Number", "n"), input("by")))],
            ),
        ],
    )
}

/// Integers are unbounded (S-IR-04): each operator keeps every bit through the one step, the one store encoding
/// holds them, and they come back from a commit row the kernel wrote.
fn integers_past_128_bits(broken: &mut Vec<String>) -> Result<(), String> {
    let table = table_of(big_app(), broken, "the number app");
    let id = OpaqueId::new("n".to_string());
    let holding = |digits: &str| {
        let fields = whole_record(
            &[
                ("status", status_value("Live")),
                ("n", big(digits)),
                ("below", Value::Bool(false)),
            ],
            EARLIER,
            EARLIER,
        );
        ActorRecords::new().with_stored(&name("Number"), &id, fields)
    };
    let cases = [
        ("Add", TOP_OF_128_BITS, "1", PAST_128_BITS),
        ("Subtract", PAST_128_BITS, "1", TOP_OF_128_BITS),
        ("Add", BIG, BIG, TWICE_BIG),
        ("Add", BIG, "1", BIG_PLUS_ONE),
        ("Subtract", TWICE_BIG, BIG, BIG),
        ("Subtract", BIG, TWICE_BIG, BIG_NEGATED),
        ("Add", BIG_NEGATED, TWICE_BIG, BIG),
        ("Multiply", BIG, BIG, BIG_SQUARED),
        ("Multiply", BIG_NEGATED, "1", BIG_NEGATED),
        ("Divide", BIG_SQUARED, BIG, BIG),
        ("Divide", BIG, "3", THIRD_OF_BIG),
        ("Remainder", BIG, "3", "1"),
        ("Remainder", BIG_PLUS_ONE, BIG, "1"),
        // A quotient truncates towards zero, and a remainder takes its dividend's sign, as Quint's integers do.
        ("Divide", BIG_NEGATED, "3", THIRD_OF_BIG_NEGATED),
        ("Divide", BIG, "-3", THIRD_OF_BIG_NEGATED),
        ("Divide", BIG_NEGATED, "-3", THIRD_OF_BIG),
        ("Divide", BIG_SQUARED_NEGATED, BIG, BIG_NEGATED),
        ("Divide", BIG_SQUARED, BIG_NEGATED, BIG_NEGATED),
        ("Divide", BIG_SQUARED_NEGATED, BIG_NEGATED, BIG),
        ("Remainder", BIG_NEGATED, "3", "-1"),
        ("Remainder", BIG, "-3", "1"),
        ("Remainder", BIG_NEGATED, "-3", "-1"),
        ("Remainder", BIG_PLUS_ONE_NEGATED, BIG, "-1"),
        ("Remainder", BIG_PLUS_ONE, BIG_NEGATED, "1"),
        ("Remainder", BIG_SQUARED_NEGATED, BIG, "0"),
    ];
    for (action_name, from_digits, by, wanted) in cases {
        let moved = run_move(&table, &holding(from_digits), action_name, "n", &[("by", big(by))])?;
        let found = moved.next_records().record(&name("Number"), &id).and_then(|fields| fields.get(&name("n")).cloned());
        if found != Some(big(wanted)) {
            broken.push(format!("{from_digits} {action_name} {by} must be {wanted}, and is {found:?}"));
        }
    }
    let orders = [(BIG, BIG_PLUS_ONE, true), (BIG_PLUS_ONE, BIG, false), (BIG, BIG, false), (BIG_NEGATED, BIG, true)];
    for (from_digits, by, below) in orders {
        let moved = run_move(&table, &holding(from_digits), "Compare", "n", &[("by", big(by))])?;
        let found = moved.next_records().record(&name("Number"), &id).and_then(|fields| fields.get(&name("below")).cloned());
        if found != Some(Value::Bool(below)) {
            broken.push(format!("{from_digits} < {by} must be {below}, and is {found:?}"));
        }
    }

    // The one store encoding: a sign byte, then 2^200's 26 bytes, of which the first is 1 and the rest 0.
    let mut stored = vec![0_u8, 1];
    stored.extend([0_u8; 25]);
    let two_to_the_200 = Int::from_decimal(BIG).map_err(|why| format!("{BIG}: {why:?}"))?;
    if two_to_the_200.to_store_bytes() != stored {
        broken.push(format!("2^200's store encoding must be {stored:?}, and is {:?}", two_to_the_200.to_store_bytes()));
    }
    for digits in [TOP_OF_128_BITS, PAST_128_BITS, BIG, BIG_NEGATED, BIG_SQUARED] {
        let number = Int::from_decimal(digits).map_err(|why| format!("{digits}: {why:?}"))?;
        if number.to_decimal() != digits {
            broken.push(format!("{digits} is written {}", number.to_decimal()));
        }
        if Int::from_store_bytes(&number.to_store_bytes()).as_ref() != Ok(&number) {
            broken.push(format!("{digits} does not come back from its store encoding"));
        }
    }

    // Through the machine: the commit row holds it whole, and the next move reads it back from the log.
    let serving = Serving {
        bundle: "the number app".to_string(),
        control_position: 0,
    };
    let mut machine = with_authorizer(TransitionTable::new(big_app()), serving);
    let mut rows = Rows::default();
    let steps = [("Start", BIG, BIG), ("Add", BIG, TWICE_BIG), ("Add", BIG, THRICE_BIG)];
    for (position, (action_name, by, wanted)) in (0_u64..).zip(steps) {
        // The two Adds are alike, and each is a move of its own, so each has its own key: with one key the second
        // is the first's retry, and the machine answers it with the first's receipt (S-COMMIT-03).
        let one_step = MoveRequest {
            key: format!("step {position}"),
            ..request("Number", action_name, &[("by", big(by))])
        };
        match handled(&mut machine, &mut rows, &one_step)? {
            MoveReply::Applied { position: at } if at == position => {}
            other => broken.push(format!("{action_name} of {by} must commit at position {position}, and got {other:?}")),
        }
        let commit = commit_at(&rows, position)?;
        match commit.written.as_slice() {
            [written] if written.fields.get(&name("n")) == Some(&big(wanted)) => {}
            other => broken.push(format!("the commit of {action_name} must hold n = {wanted}, and holds {other:?}")),
        }
    }
    Ok(())
}
