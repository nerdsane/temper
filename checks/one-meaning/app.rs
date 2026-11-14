//! An app in the IR that uses every operation the one step asks of its value trait, and each way a move can stop, with
//! one move for each. The moves go through the real step over values and the real step over solver terms.

use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, ModulePaths, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::message::{AppMessage, Import};
use temper_ir::kinds::policy::{Grantable, Policy};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record, Stamp};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerValues};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_step::{ActorRecords, Move};

pub const RECORD: &str = "Box";
/// An action whose one effect is a term too big to be one.
pub const TOO_BIG: &str = "too_big_for_a_term";
/// How many times over a number is doubled to get there, each doubling a term twice the size.
const TERM_DOUBLINGS: u32 = 21;
pub const CHILD: &str = "Slot";
/// The one case on the stored record's kept child: its move reads its parent's record by the parent's id (decision 204
/// (c)), which only a child's move reads.
pub const PARENT_OF: &str = "parent_of";
/// The id of the stored record every case but the first moves runs on.
pub const STORED_ID: &str = "box-1";
const NOW: i128 = 90_061_000;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn ms(value: i128) -> Value {
    Value::Milliseconds(Int::from_i128(value))
}

fn list(items: &[i128]) -> Value {
    Value::List(items.iter().copied().map(int).collect())
}

fn set(items: &[i128]) -> Value {
    Value::Set(items.iter().copied().map(int).collect())
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

fn sum(variant: &str, payload: Option<Value>) -> Value {
    Value::Sum {
        variant: name(variant),
        payload: payload.map(Box::new),
    }
}

fn lit(value: Value) -> Expr {
    Expr::Literal(value)
}

fn num(value: i128) -> Expr {
    lit(int(value))
}

fn field(called: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(RECORD),
        field: name(called),
    }
}

fn unary(op: UnaryOp, one: Expr) -> Expr {
    Expr::Unary(op, Box::new(one))
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

fn bound(called: &str) -> Expr {
    Expr::Bound(name(called))
}

fn bind(op: BindOp, over: Expr, body: Expr) -> Expr {
    Expr::Bind {
        op,
        over: Box::new(over),
        bound: name("x"),
        body: Box::new(body),
    }
}

fn is_positive() -> Expr {
    binary(BinaryOp::Less, num(0), bound("x"))
}

fn match_sum(on: Expr, variant: &str) -> Expr {
    Expr::Match {
        on: Box::new(on),
        arms: vec![MatchArm {
            variant: name(variant),
            bound: Some(name("held")),
            body: bound("held"),
        }],
    }
}

fn twice_over_again(of: Expr, times: u32) -> Expr {
    (0..times).fold(of, |so_far, _| binary(BinaryOp::Add, so_far.clone(), so_far))
}

/// What each case sets its own record's `out` to, by the case's name: every operation of the value trait.
fn applying() -> Vec<(&'static str, Expr)> {
    let calendar = |part| Expr::Calendar {
        part,
        of: Box::new(Expr::Context(Context::Now)),
    };
    vec![
        ("not", unary(UnaryOp::Not, field("flag"))),
        ("negate", unary(UnaryOp::Negate, field("n"))),
        ("size", unary(UnaryOp::Size, field("set"))),
        ("length", unary(UnaryOp::Length, field("list"))),
        ("head", unary(UnaryOp::Head, field("list"))),
        ("tail", unary(UnaryOp::Tail, field("list"))),
        ("keys", unary(UnaryOp::Keys, field("map"))),
        ("person_of", unary(UnaryOp::PersonOf, Expr::Context(Context::Principal))),
        (
            "implies",
            binary(BinaryOp::Implies, field("flag"), lit(Value::Bool(false))),
        ),
        (
            "implies_settled",
            binary(
                BinaryOp::Implies,
                lit(Value::Bool(false)),
                unary(UnaryOp::Head, lit(list(&[]))),
            ),
        ),
        ("iff", binary(BinaryOp::Iff, field("flag"), field("flag"))),
        ("equal", binary(BinaryOp::Equal, field("n"), field("m"))),
        ("not_equal", binary(BinaryOp::NotEqual, field("n"), field("m"))),
        ("add", binary(BinaryOp::Add, field("n"), field("m"))),
        ("subtract", binary(BinaryOp::Subtract, field("n"), field("m"))),
        ("multiply", binary(BinaryOp::Multiply, field("n"), field("m"))),
        ("divide", binary(BinaryOp::Divide, field("m"), num(-2))),
        ("remainder", binary(BinaryOp::Remainder, field("m"), num(-2))),
        ("add_milliseconds", binary(BinaryOp::Add, field("ms"), field("ms"))),
        (
            "subtract_milliseconds",
            binary(BinaryOp::Subtract, field("ms"), lit(ms(1))),
        ),
        (
            "multiply_milliseconds",
            binary(BinaryOp::Multiply, field("ms"), lit(ms(2))),
        ),
        ("divide_milliseconds", binary(BinaryOp::Divide, field("ms"), lit(ms(3)))),
        (
            "remainder_milliseconds",
            binary(BinaryOp::Remainder, field("ms"), lit(ms(3))),
        ),
        ("less", binary(BinaryOp::Less, field("n"), field("m"))),
        ("less_or_equal", binary(BinaryOp::LessOrEqual, field("n"), field("m"))),
        ("greater", binary(BinaryOp::Greater, field("n"), field("m"))),
        (
            "greater_or_equal",
            binary(BinaryOp::GreaterOrEqual, field("at"), field("at")),
        ),
        ("time_plus", binary(BinaryOp::TimePlus, field("at"), field("ms"))),
        (
            "time_between",
            binary(BinaryOp::TimeBetween, field("at"), Expr::Context(Context::Now)),
        ),
        (
            "time_between_back",
            binary(BinaryOp::TimeBetween, Expr::Context(Context::Now), field("at")),
        ),
        ("contains", binary(BinaryOp::Contains, field("set"), num(3))),
        ("union", binary(BinaryOp::Union, field("set"), lit(set(&[9])))),
        (
            "intersection",
            binary(BinaryOp::Intersection, field("set"), lit(set(&[3, 9]))),
        ),
        ("difference", binary(BinaryOp::Difference, field("set"), lit(set(&[3])))),
        ("is_subset", binary(BinaryOp::IsSubset, lit(set(&[3])), field("set"))),
        ("append", binary(BinaryOp::Append, field("list"), num(8))),
        ("concat", binary(BinaryOp::Concat, field("list"), field("list"))),
        ("at", binary(BinaryOp::At, field("list"), num(1))),
        ("get", binary(BinaryOp::Get, field("map"), lit(text("k")))),
        ("child_id", binary(BinaryOp::ChildId, Expr::This, lit(text("part")))),
        (
            "and",
            Expr::Many(ManyOp::And, vec![field("flag"), lit(Value::Bool(false))]),
        ),
        (
            "or",
            Expr::Many(ManyOp::Or, vec![field("flag"), lit(Value::Bool(false))]),
        ),
        ("make_set", Expr::Many(ManyOp::MakeSet, vec![field("n"), field("m")])),
        ("make_list", Expr::Many(ManyOp::MakeList, vec![field("n"), field("m")])),
        (
            "if",
            Expr::If {
                condition: Box::new(field("flag")),
                then: Box::new(field("n")),
                otherwise: Box::new(unary(UnaryOp::Head, lit(list(&[])))),
            },
        ),
        ("make_record", Expr::MakeRecord([(name("a"), field("n"))].into())),
        (
            "with",
            Expr::With {
                of: Box::new(lit(Value::Record([(name("a"), int(1))].into()))),
                field: name("b"),
                value: Box::new(field("n")),
            },
        ),
        ("make_map", Expr::MakeMap(vec![(lit(text("k")), field("n"))])),
        (
            "put",
            Expr::Put {
                map: Box::new(field("map")),
                key: Box::new(lit(text("l"))),
                value: Box::new(field("n")),
            },
        ),
        (
            "variant",
            Expr::Variant {
                name: name("B"),
                payload: None,
            },
        ),
        (
            "variant_holding",
            Expr::Variant {
                name: name("A"),
                payload: Some(Box::new(field("n"))),
            },
        ),
        ("match", match_sum(field("sum"), "A")),
        ("for_all", bind(BindOp::ForAll, field("list"), is_positive())),
        ("exists", bind(BindOp::Exists, field("set"), is_positive())),
        ("filter", bind(BindOp::Filter, field("list"), is_positive())),
        ("filter_set", bind(BindOp::Filter, field("set"), is_positive())),
        (
            "transform",
            bind(
                BindOp::Transform,
                field("list"),
                binary(BinaryOp::Add, bound("x"), field("n")),
            ),
        ),
        ("transform_set", bind(BindOp::Transform, field("set"), bound("x"))),
        (
            "fold",
            Expr::Fold {
                over: Box::new(field("list")),
                start: Box::new(num(0)),
                total: name("total"),
                bound: name("x"),
                body: Box::new(binary(BinaryOp::Add, bound("total"), bound("x"))),
            },
        ),
        (
            "format",
            Expr::Format {
                template: "{} of {} at {} with {} and {}".to_owned().into(),
                values: vec![field("n"), field("text"), field("at"), field("flag"), field("sum")],
            },
        ),
        ("digest", Expr::Digest(Box::new(field("text")))),
        ("year", calendar(CalendarPart::Year)),
        ("month", calendar(CalendarPart::Month)),
        ("day", calendar(CalendarPart::Day)),
        ("hour", calendar(CalendarPart::Hour)),
        ("minute", calendar(CalendarPart::Minute)),
        ("second", calendar(CalendarPart::Second)),
        ("weekday", calendar(CalendarPart::Weekday)),
        (
            "stamp_created",
            Expr::Stamp {
                of: Box::new(Expr::This),
                which: Stamp::Created,
            },
        ),
        (
            "stamp_updated",
            Expr::Stamp {
                of: Box::new(Expr::This),
                which: Stamp::Updated,
            },
        ),
        ("now", Expr::Context(Context::Now)),
        ("principal", Expr::Context(Context::Principal)),
        ("acting_for", Expr::Context(Context::ActingFor)),
        ("caused_by", Expr::CausedBy(Cause::Request)),
        ("caller_is", Expr::CallerIs(CallerKind::AgentForPerson)),
        ("agent_kind_is", Expr::AgentKindIs(name("helper"))),
        ("input", Expr::Input(name("by"))),
        ("literal_truth", lit(Value::Bool(true))),
        ("literal_number", num(-5)),
        ("literal_milliseconds", lit(ms(5))),
        ("literal_time", lit(Value::Time(Time(Int::from_i128(5))))),
        ("literal_text", lit(text("a text"))),
        ("literal_list", lit(list(&[1, 2]))),
        ("literal_set", lit(set(&[1, 2]))),
        ("literal_map", lit(Value::Map([(text("k"), int(1))].into()))),
        ("literal_record", lit(Value::Record([(name("a"), int(1))].into()))),
        ("literal_variant", lit(sum("B", None))),
        ("literal_variant_holding", lit(sum("A", Some(int(1))))),
        (
            "literal_id",
            lit(Value::Id {
                record: name(RECORD),
                id: OpaqueId::new("an-id".to_owned()),
            }),
        ),
    ]
}

/// What stops each of these on the record every case starts from, so that the move is refused.
fn stopping() -> Vec<(&'static str, Expr)> {
    vec![
        ("stop_head", unary(UnaryOp::Head, lit(list(&[])))),
        ("stop_tail", unary(UnaryOp::Tail, lit(list(&[])))),
        ("stop_at", binary(BinaryOp::At, field("list"), num(99))),
        ("stop_at_below_zero", binary(BinaryOp::At, field("list"), num(-1))),
        ("stop_get", binary(BinaryOp::Get, field("map"), lit(text("absent")))),
        ("stop_divide", binary(BinaryOp::Divide, field("n"), num(0))),
        ("stop_remainder", binary(BinaryOp::Remainder, field("n"), num(0))),
        (
            "stop_below_no_milliseconds",
            binary(BinaryOp::Subtract, lit(ms(1)), lit(ms(2))),
        ),
        ("stop_no_field", field("absent")),
        ("stop_no_arm", match_sum(field("sum"), "B")),
        (
            "stop_no_payload",
            Expr::Match {
                on: Box::new(lit(sum("A", None))),
                arms: vec![MatchArm {
                    variant: name("A"),
                    bound: Some(name("held")),
                    body: bound("held"),
                }],
            },
        ),
        (
            "stop_in_a_body",
            bind(
                BindOp::Transform,
                field("list"),
                binary(BinaryOp::Divide, bound("x"), num(0)),
            ),
        ),
        (
            "stop_format",
            Expr::Format {
                template: "{}".to_owned().into(),
                values: vec![],
            },
        ),
        (
            "stop_format_too_many",
            Expr::Format {
                template: "".to_owned().into(),
                values: vec![field("n")],
            },
        ),
        (
            "stop_cron",
            Expr::CronNext {
                timer: name("each_day"),
                after: Box::new(Expr::Context(Context::Now)),
            },
        ),
    ]
}

fn plain(called: &str, ty: Type) -> Field {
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

fn status_field() -> Field {
    let statuses = [(name("Open"), None), (name("Done"), None)].into_iter().collect();
    Field {
        initial: Some(sum("Open", None)),
        ..plain("status", Type::Sum(statuses))
    }
}

fn record(called: &str, parent: Option<&str>, fields: Vec<Field>) -> Record {
    Record {
        name: name(called),
        fields,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: parent.map(name),
    }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>) -> Action {
    Action {
        name: name(called),
        record: name(RECORD),
        sources,
        input: InputSchema {
            keys: vec![InputKey {
                name: name("by"),
                ty: Type::Int,
                source: InputSource::Caller,
            }],
        },
        guard: Vec::new(),
        effects,
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn from_open() -> Sources {
    Sources::Statuses(vec![name("Open")])
}

fn set_out(value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name("out"),
        value,
    }
}

fn spawn_child(part: &str) -> Effect {
    Effect::Spawn {
        record: name(CHILD),
        id: binary(BinaryOp::ChildId, Expr::This, lit(text(part))),
        fields: [(name("holds"), field("n"))].into(),
    }
}

fn set_child(part: &str) -> Effect {
    Effect::Set {
        on: Target::Child {
            record: name(CHILD),
            id: binary(BinaryOp::ChildId, Expr::This, lit(text(part))),
        },
        field: name("holds"),
        value: num(7),
    }
}

fn paths() -> OutcomePaths {
    OutcomePaths {
        applied: Some(name("add")),
        ..OutcomePaths::default()
    }
}

fn input_of_one() -> BTreeMap<Name, Expr> {
    [(name("by"), field("n"))].into()
}

/// A move that leaves its record open, with a follow-on for each of these statuses: the one it leaves, and another.
const LEFT_IN: [(&str, &str); 2] = [("when_left_open", "Open"), ("when_left_done", "Done")];
/// A message if any, to the record an optional id names: one whose value holds an id, so it goes, and one whose
/// value holds none, so it doesn't.
const IF_ANY: [(&str, bool); 2] = [("when_holds_some", true), ("when_holds_none", false)];

/// An optional id of the fixture's record, holding one or none.
fn optional_id(holds: bool) -> Expr {
    let id = lit(Value::Id {
        record: name(RECORD),
        id: OpaqueId::new("another".to_owned()),
    });
    Expr::Variant {
        name: name(if holds { "Some" } else { "None" }),
        payload: holds.then(|| Box::new(id)),
    }
}

/// Each kind of follow-on a move can leave, so that what it leaves is read over both.
fn following() -> Vec<(&'static str, FollowOn)> {
    vec![
        (
            "intent",
            FollowOn::Intent {
                action: name("add"),
                on: Target::This,
                input: input_of_one().into(),
            },
        ),
        (
            "intent_on_child",
            FollowOn::Intent {
                action: name("add"),
                on: Target::Child {
                    record: name(CHILD),
                    id: binary(BinaryOp::ChildId, Expr::This, lit(text("kept"))),
                },
                input: input_of_one().into(),
            },
        ),
        (
            "message",
            FollowOn::Message {
                record: name(RECORD),
                action: name("add"),
                to: lit(Value::Id {
                    record: name(RECORD),
                    id: OpaqueId::new("another".to_owned()),
                }),
                input: input_of_one().into(),
                paths: paths(),
            },
        ),
        (
            "to_other_app",
            FollowOn::ToOtherApp(AppMessage {
                alias: name("partner"),
                action: name("hear"),
                foreign_id: Some(field("text")),
                input: input_of_one().into(),
                paths: paths(),
            }),
        ),
        (
            "arm_timer",
            FollowOn::ArmTimer {
                timer: name("later"),
                input: input_of_one().into(),
            },
        ),
        ("cancel_timer", FollowOn::CancelTimer { timer: name("later") }),
        (
            "outside_call",
            FollowOn::OutsideCall {
                destination: name("elsewhere"),
                request: field("text"),
                paths: paths(),
            },
        ),
        (
            "module_call",
            FollowOn::ModuleCall {
                module: name("computes"),
                input: field("n"),
                paths: ModulePaths {
                    applied: vec![name("add")],
                    ..ModulePaths::default()
                },
            },
        ),
        (
            "make_a_record",
            FollowOn::Make {
                record: name(RECORD),
                id: Some(Expr::OwnId),
                action: name("make"),
                input: input_of_one().into(),
                paths: paths(),
                if_missing: false,
            },
        ),
        (
            "make_under_a_minted_id",
            FollowOn::Make {
                record: name(RECORD),
                id: None,
                action: name("make"),
                input: input_of_one().into(),
                paths: paths(),
                if_missing: false,
            },
        ),
        (
            "make_if_missing",
            FollowOn::Make {
                record: name(RECORD),
                id: Some(Expr::OwnId),
                action: name("make"),
                input: input_of_one().into(),
                paths: paths(),
                if_missing: true,
            },
        ),
        (
            "grant",
            FollowOn::Grant(Box::new(GrantChange {
                gives: true,
                holder: field("text"),
                what: Grantable::Ownership,
                scope: Some(field("text")),
                expiry: Some(field("at")),
                budget: None,
                paths: paths(),
            })),
        ),
    ]
}

/// The whole app, with a rule of each form that has a check.
pub fn the_app() -> App {
    let int_list = Type::List(Box::new(Type::Int));
    let box_fields = vec![
        status_field(),
        plain("n", Type::Int),
        plain("m", Type::Int),
        plain("ms", Type::Milliseconds),
        plain("at", Type::Time),
        plain("text", Type::Text),
        plain("flag", Type::Bool),
        plain("list", int_list.clone()),
        plain("set", Type::Set(Box::new(Type::Int))),
        plain("map", Type::Map(Box::new(Type::Text), Box::new(Type::Int))),
        plain("sum", Type::Sum(BTreeMap::new().into())),
        plain("out", Type::Bool),
    ];
    let mut actions = vec![action(
        "make",
        Sources::Absent,
        vec![
            Effect::Set {
                on: Target::This,
                field: name("n"),
                value: Expr::Input(name("by")),
            },
            Effect::Set {
                on: Target::This,
                field: name("m"),
                value: num(0),
            },
            Effect::Set {
                on: Target::This,
                field: name("text"),
                value: lit(text("words")),
            },
            Effect::Set {
                on: Target::This,
                field: name("list"),
                value: lit(list(&[])),
            },
        ],
    )];
    actions.push(action(
        "open_or_add",
        Sources::Opening(vec![name("Open")]),
        vec![set_out(Expr::Input(name("by")))],
    ));
    for (called, value) in applying().into_iter().chain(stopping()) {
        actions.push(action(called, from_open(), vec![set_out(value)]));
    }
    for (called, follow_on) in following() {
        actions.push(Action {
            follow_ons: vec![follow_on],
            ..action(called, from_open(), Vec::new())
        });
    }
    // A follow-on on the status the move leaves: one it leaves, so it happens, and one it doesn't, so it doesn't.
    for (called, status) in LEFT_IN {
        let nudge = FollowOn::Intent {
            action: name("add"),
            on: Target::This,
            input: input_of_one().into(),
        };
        actions.push(Action {
            follow_ons: vec![FollowOn::WhenLeft { statuses: vec![name(status)] }, nudge],
            ..action(called, from_open(), Vec::new())
        });
    }
    // A message to the record an optional id names, as the skin writes a message if any: read only while it holds one.
    for (called, holds) in IF_ANY {
        let message = FollowOn::Message {
            record: name(RECORD),
            action: name("add"),
            to: match_sum(optional_id(holds), "Some"),
            input: input_of_one().into(),
            paths: paths(),
        };
        let condition = FollowOn::WhenHolds {
            of: optional_id(holds),
            variant: name("Some"),
        };
        actions.push(Action {
            follow_ons: vec![condition, message],
            ..action(called, from_open(), Vec::new())
        });
    }
    actions.push(action(
        TOO_BIG,
        from_open(),
        vec![set_out(twice_over_again(field("n"), TERM_DOUBLINGS))],
    ));
    actions.push(action("spawn", from_open(), vec![spawn_child("new")]));
    actions.push(action("spawn_again", from_open(), vec![spawn_child("kept")]));
    actions.push(action("set_child", from_open(), vec![set_child("kept")]));
    actions.push(action("set_no_child", from_open(), vec![set_child("absent")]));
    let parent = binary(BinaryOp::Get, Expr::Table(name(RECORD)), unary(UnaryOp::ParentOf, Expr::OwnId));
    let holds = Effect::Set {
        on: Target::This,
        field: name("holds"),
        value: Expr::Field {
            of: Box::new(parent),
            record: name(RECORD),
            field: name("n"),
        },
    };
    actions.push(Action {
        record: name(CHILD),
        ..action(PARENT_OF, from_open(), vec![holds])
    });
    actions.push(Action {
        guard: vec![Require {
            condition: lit(Value::Bool(false)),
            sentence: Sentence("no".to_owned().into()),
        }],
        ..action("guard_refuses", from_open(), Vec::new())
    });
    actions.push(action("from_done", Sources::Statuses(vec![name("Done")]), Vec::new()));
    actions.push(action(
        "breaks_a_rule",
        from_open(),
        vec![Effect::Set {
            on: Target::This,
            field: name("n"),
            value: num(-1),
        }],
    ));
    actions.push(action(
        "breaks_a_step_rule",
        from_open(),
        vec![Effect::Set {
            on: Target::This,
            field: name("m"),
            value: num(-1),
        }],
    ));
    actions.push(action(
        "breaks_a_table_rule",
        from_open(),
        vec![Effect::Set {
            on: Target::This,
            field: name("text"),
            value: lit(text("forbidden")),
        }],
    ));
    let rule = |called: &str, form| Rule {
        name: name(called),
        sentence: Sentence(format!("the sentence of {called}").into()),
        form,
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    };
    App {
        records: vec![
            record(RECORD, None, box_fields),
            record(CHILD, Some(RECORD), vec![status_field(), plain("holds", Type::Int)]),
        ],
        actions,
        rules: vec![
            rule(
                "n_stays_up",
                RuleForm::SingleRecord {
                    record: name(RECORD),
                    holds: Expr::Many(
                        ManyOp::Or,
                        vec![
                            binary(BinaryOp::LessOrEqual, num(0), field("n")),
                            binary(BinaryOp::Equal, field("n"), num(-3)),
                        ],
                    ),
                },
            ),
            rule(
                "no_text_is_forbidden",
                RuleForm::CrossRecord {
                    holds: bind(
                        BindOp::ForAll,
                        unary(UnaryOp::Keys, Expr::Table(name(RECORD))),
                        binary(
                            BinaryOp::NotEqual,
                            Expr::Field {
                                of: Box::new(binary(BinaryOp::Get, Expr::Table(name(RECORD)), bound("x"))),
                                record: name(RECORD),
                                field: name("text"),
                            },
                            lit(text("forbidden")),
                        ),
                    ),
                },
            ),
            rule(
                "m_never_goes_below_zero",
                RuleForm::Step {
                    record: name(RECORD),
                    holds: bind(
                        BindOp::ForAll,
                        unary(UnaryOp::Keys, Expr::NextTable(name(RECORD))),
                        binary(
                            BinaryOp::LessOrEqual,
                            num(0),
                            Expr::Field {
                                of: Box::new(binary(BinaryOp::Get, Expr::NextTable(name(RECORD)), bound("x"))),
                                record: name(RECORD),
                                field: name("m"),
                            },
                        ),
                    ),
                },
            ),
        ],
        timers: vec![
            Timer {
                name: name("later"),
                record: name(RECORD),
                when: TimerWhen::Wait { after: field("ms") },
                fires: name("add"),
            },
            Timer {
                name: name("each_day"),
                record: name(RECORD),
                when: TimerWhen::Cron {
                    schedule: "0 0 * * *".to_owned().into(),
                    zone: "UTC".to_owned().into(),
                },
                fires: name("add"),
            },
        ],
        imports: Vec::<Import>::new(),
        doors: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

/// The principal every move but those that say otherwise runs as.
pub fn someone() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("an-agent".to_owned()),
        Some(OpaqueId::new("a-person".to_owned())),
    )
}

/// A move of this case on this record, or on its kept child for the case a child's move is.
pub fn a_move(action: &str, id: &str, principal: Principal, cause: Cause, schema: &InputSchema) -> Move {
    let on_the_child = action == PARENT_OF;
    let now = Time(Int::from_i128(NOW));
    let server = ServerValues {
        principal: principal.clone(),
        commit_time: now.clone(),
        stored_bytes: None::<Blob>,
    };
    let input = schema
        .check_request(&[("by".to_owned(), int(3))], &server)
        .expect("a fixture's input has its form");
    Move {
        set: name(if on_the_child { CHILD } else { RECORD }),
        action: name(action),
        record: OpaqueId::new(if on_the_child { format!("{id}.kept") } else { id.to_owned() }),
        input,
        now,
        principal,
        cause,
    }
}

/// The stored record every case starts from, with its kept child.
pub fn records_before() -> ActorRecords {
    let stamp = Value::Time(Time(Int::from_i128(1_000)));
    let fields: BTreeMap<Name, Value> = [
        ("status", sum("Open", None)),
        ("n", int(5)),
        ("m", int(-7)),
        ("ms", ms(10)),
        ("at", Value::Time(Time(Int::from_i128(2_000)))),
        ("text", text("words")),
        ("flag", Value::Bool(true)),
        ("list", list(&[-2, 3, 4])),
        ("set", set(&[-2, 3])),
        ("map", Value::Map([(text("k"), int(1))].into())),
        ("sum", sum("A", Some(int(6)))),
        ("out", Value::Bool(false)),
        ("created", stamp.clone()),
        ("updated", stamp.clone()),
    ]
    .into_iter()
    .map(|(field, value)| (name(field), value))
    .collect();
    // The rule on `m` reads every box's after the move, so this one starts where the rule holds on what it reads.
    let fields_above_zero = {
        let mut held = fields;
        held.insert(name("m"), int(7));
        held
    };
    let child_fields: BTreeMap<Name, Value> = [
        ("status", sum("Open", None)),
        ("holds", int(1)),
        ("created", stamp.clone()),
        ("updated", stamp),
    ]
    .into_iter()
    .map(|(field, value)| (name(field), value))
    .collect();
    let child_id = OpaqueId::new(format!("{STORED_ID}.kept"));
    ActorRecords::new()
        .with_stored(&name(RECORD), &OpaqueId::new(STORED_ID.to_owned()), fields_above_zero)
        .with_stored(&name(CHILD), &child_id, child_fields)
}

/// The names of the cases that must apply, and of those that must be refused.
pub fn expected() -> (BTreeSet<String>, BTreeSet<String>) {
    let mut applied: BTreeSet<String> = applying().iter().map(|(called, _)| (*called).to_owned()).collect();
    applied.extend(following().iter().map(|(called, _)| (*called).to_owned()));
    applied.extend(LEFT_IN.iter().map(|(called, _)| (*called).to_owned()));
    applied.extend(IF_ANY.iter().map(|(called, _)| (*called).to_owned()));
    applied.extend(["open_or_add", "spawn", "set_child", PARENT_OF].map(str::to_owned));
    let mut refused: BTreeSet<String> = stopping().iter().map(|(called, _)| (*called).to_owned()).collect();
    refused.extend(
        [
            "spawn_again",
            "set_no_child",
            "guard_refuses",
            "from_done",
            "breaks_a_rule",
            "breaks_a_step_rule",
            "breaks_a_table_rule",
            "make",
        ]
        .map(str::to_owned),
    );
    (applied, refused)
}
