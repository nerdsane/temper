//! Small apps as the IR holds them, for the explorer to run through the one step: what `on_the_step` holds it
//! to. Each is the one form an app has once it is loaded, built here with no skin in the way.

use std::collections::BTreeMap;

use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, ModulePaths, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::message::AppMessage;
use temper_ir::kinds::policy::{Grantable, Policy};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::values::{Int, Name, Time, Type, Value};

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these apps is a name")
}

fn field(called: &str, ty: Type, initial: Option<Value>) -> Field {
    Field {
        name: name(called),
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

fn flag(called: &str) -> Field {
    field(called, Type::Bool, Some(Value::Bool(false)))
}

fn record(called: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>) -> Record {
    let sum = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    let mut all = vec![field("status", sum, None)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: BTreeMap::new().into(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
}

fn app(records: Vec<Record>, actions: Vec<Action>, rules: Vec<Rule>, timers: Vec<Timer>) -> App {
    App {
        records,
        actions,
        rules,
        timers,
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy::default(),
        limits: vec![],
    }
}

fn sentence(text: &str) -> Sentence {
    Sentence(text.to_string().into())
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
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

fn set_status(variant: &str) -> Effect {
    set("status", status(variant))
}

/// A module call's paths, each outcome's one move as a list of it, or of none.
fn one_each(paths: OutcomePaths) -> ModulePaths {
    ModulePaths {
        applied: paths.applied.into_iter().collect(),
        failed: paths.failed.into_iter().collect(),
        unknown: paths.unknown.into_iter().collect(),
        refused: paths.refused.into_iter().collect(),
    }
}

fn truth(held: bool) -> Expr {
    Expr::Literal(Value::Bool(held))
}

pub fn number(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

/// What only one cause's move may do.
fn only_by(cause: Cause) -> Require {
    Require {
        condition: Expr::CausedBy(cause),
        sentence: sentence("Only the kernel starts this."),
    }
}

fn action(called: &str, of: &str, sources: Sources) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![],
        follow_ons: vec![],
        published: false,
        sentence: None,
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name(status)).collect())
}

fn caller_key(called: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(called),
        ty,
        source: InputSource::Caller,
    }
}

fn intent(target: &str) -> FollowOn {
    FollowOn::Intent {
        action: name(target),
        on: Target::This,
        input: BTreeMap::new().into(),
    }
}

fn message(target: &str, of: &str, to: Expr, refused: Option<&str>) -> FollowOn {
    FollowOn::Message {
        record: name(of),
        action: name(target),
        to,
        input: BTreeMap::new().into(),
        paths: OutcomePaths {
            refused: refused.map(name),
            ..OutcomePaths::default()
        },
    }
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: BTreeMap::new().into(),
    }
}

fn cancel(timer: &str) -> FollowOn {
    FollowOn::CancelTimer { timer: name(timer) }
}

fn timer(called: &str, of: &str, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name(of),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(1_000))),
        },
        fires: name(fires),
    }
}

fn rule(called: &str, form: RuleForm) -> Rule {
    Rule {
        name: name(called),
        sentence: sentence(called),
        form,
        helper_facts: vec![],
        proof_steps: vec![],
        leads_to_outline: vec![],
    }
}

/// One binder over every id of a table, reading each row as `row`.
fn over_rows(op: BindOp, table: &str, bound: &str, body: Expr) -> Expr {
    Expr::Bind {
        op,
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name(table))))),
        bound: name(bound),
        body: Box::new(body),
    }
}

/// The status of the row a binder holds.
fn status_of(table: &str, bound: &str) -> Expr {
    Expr::Field {
        of: Box::new(binary(
            BinaryOp::Get,
            Expr::Table(name(table)),
            Expr::Bound(name(bound)),
        )),
        record: name(table),
        field: name("status"),
    }
}

fn some_row_is(table: &str, bound: &str, statuses: &[&str]) -> Expr {
    let each = statuses
        .iter()
        .map(|variant| binary(BinaryOp::Equal, status_of(table, bound), status(variant)))
        .collect();
    over_rows(BindOp::Exists, table, bound, Expr::Many(ManyOp::Or, each))
}

fn cross(called: &str, holds: Expr) -> Rule {
    rule(called, RuleForm::CrossRecord { holds })
}

/// An order paid queues its shipping for itself and its bill for an invoice, each as a later move, so that any
/// other allowed move may land first, and a bill can reach an invoice that isn't open. Its rules read two actors,
/// so no check inside one transaction can read them, and only exploring finds the two that are false.
pub fn shop() -> App {
    let order = record("Order", None, &["Paid", "Shipped"], vec![flag("bill_refused")]);
    let invoice = record("Invoice", None, &["Open", "Billed"], vec![]);
    let pay = Action {
        input: InputSchema {
            keys: vec![caller_key("invoice", Type::Id(name("Invoice")))],
        },
        effects: vec![set_status("Paid")],
        follow_ons: vec![
            intent("ship"),
            message("bill", "Invoice", Expr::Input(name("invoice")), Some("note_refusal")),
        ],
        ..action("pay", "Order", Sources::Absent)
    };
    let ship = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set_status("Shipped")],
        ..action("ship", "Order", from(&["Paid"]))
    };
    let note_refusal = Action {
        guard: vec![only_by(Cause::Message)],
        effects: vec![set("bill_refused", truth(true))],
        ..action("note_refusal", "Order", from(&["Paid", "Shipped"]))
    };
    let open_invoice = Action {
        effects: vec![set_status("Open")],
        ..action("open_invoice", "Invoice", Sources::Absent)
    };
    let bill = Action {
        guard: vec![only_by(Cause::Message)],
        effects: vec![set_status("Billed")],
        ..action("bill", "Invoice", from(&["Open"]))
    };
    let rule_of = |called: &str, of_order: &[&str], then: Expr| {
        let one_row = binary(BinaryOp::Implies, over_or(of_order, "o"), then);
        cross(called, over_rows(BindOp::ForAll, "Order", "o", one_row))
    };
    let billed = || some_row_is("Invoice", "i", &["Billed"]);
    let billed_has_a_payment = binary(
        BinaryOp::Implies,
        billed(),
        some_row_is("Order", "o", &["Paid", "Shipped"]),
    );
    app(
        vec![order, invoice],
        vec![pay, ship, note_refusal, open_invoice, bill],
        vec![
            cross("billed_has_a_payment", billed_has_a_payment),
            rule_of("paid_has_a_bill", &["Paid"], billed()),
            rule_of("shipped_has_a_bill", &["Shipped"], billed()),
        ],
        vec![],
    )
}

/// Is the order a binder holds in one of these statuses?
fn over_or(statuses: &[&str], bound: &str) -> Expr {
    let each = statuses
        .iter()
        .map(|variant| binary(BinaryOp::Equal, status_of("Order", bound), status(variant)))
        .collect();
    Expr::Many(ManyOp::Or, each)
}

/// A timer goes round three armings, each fire arming the next, and only a person's finish can end it. It reads as
/// `tla/rounds.tla` does.
pub fn timers() -> App {
    let task = record("Task", None, &["One", "Two", "Three", "Done"], vec![]);
    let tick = |called: &str, on: &str, to: &str, next: &str| Action {
        guard: vec![only_by(Cause::TimerFire)],
        effects: vec![set_status(to)],
        follow_ons: vec![arm(next)],
        ..action(called, "Task", from(&[on]))
    };
    let start = Action {
        effects: vec![set_status("One")],
        follow_ons: vec![arm("after_one")],
        ..action("start", "Task", Sources::Absent)
    };
    let finish = Action {
        effects: vec![set_status("Done")],
        follow_ons: vec![cancel("after_one"), cancel("after_two"), cancel("after_three")],
        ..action("finish", "Task", from(&["One", "Two", "Three"]))
    };
    let goes_on = some_row_is("Task", "t", &["One", "Two", "Three"]);
    let done = some_row_is("Task", "t", &["Done"]);
    app(
        vec![task],
        vec![
            start,
            finish,
            tick("tick_one", "One", "Two", "after_two"),
            tick("tick_two", "Two", "Three", "after_three"),
            tick("tick_three", "Three", "One", "after_one"),
        ],
        vec![
            rule(
                "any_started_gets_done",
                RuleForm::Liveness {
                    when: goes_on,
                    leads_to: done,
                },
            ),
            rule(
                "some_second_arming_leaves",
                RuleForm::Liveness {
                    when: some_row_is("Task", "t", &["Two"]),
                    leads_to: some_row_is("Task", "t", &["One", "Three", "Done"]),
                },
            ),
        ],
        vec![
            timer("after_one", "Task", "tick_one"),
            timer("after_two", "Task", "tick_two"),
            timer("after_three", "Task", "tick_three"),
        ],
    )
}

/// Opening a door queues bringing something in, and the door may close before that lands. Its rule reads one
/// record, so the check on every move holds it: the stale bring is refused for it, and that is the bug. It reads
/// as `tla/door.tla` does.
pub fn door() -> App {
    let door = record("Door", None, &["Shut", "Ajar"], vec![flag("brought")]);
    let open_door = Action {
        effects: vec![set_status("Ajar")],
        follow_ons: vec![intent("bring")],
        ..action("open_door", "Door", Sources::Opening(vec![name("Shut")]))
    };
    let close = Action {
        effects: vec![set_status("Shut"), set("brought", truth(false))],
        ..action("close", "Door", from(&["Ajar"]))
    };
    let bring = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set("brought", truth(true))],
        ..action("bring", "Door", from(&["Shut", "Ajar"]))
    };
    let brought = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Door"),
        field: name("brought"),
    };
    let ajar = binary(
        BinaryOp::Equal,
        Expr::Field {
            of: Box::new(Expr::This),
            record: name("Door"),
            field: name("status"),
        },
        status("Ajar"),
    );
    app(
        vec![door],
        vec![open_door, close, bring],
        vec![rule(
            "brought_only_while_open",
            RuleForm::SingleRecord {
                record: name("Door"),
                holds: binary(BinaryOp::Implies, brought, ajar),
            },
        )],
        vec![],
    )
}

/// Callers send to seats by id, a send to any seat the search can name. A ring wants a seat that is open, a
/// sowing's delivery is a first move, a dead end's guard never lets it in and a wish is a first move whose guard
/// never lets it in. With `noted`, each send names a path for a refusal, so none of them claims anything.
pub fn sends(noted: bool) -> App {
    let refused = noted.then_some("note_refusal");
    let caller = record("Caller", None, &["Calling", "Noted"], vec![]);
    let seat = record("Seat", None, &["Open", "Shut"], vec![]);
    let seat_key = || InputSchema {
        keys: vec![caller_key("seat", Type::Id(name("Seat")))],
    };
    let to_seat = || Expr::Input(name("seat"));
    let call = Action {
        input: seat_key(),
        effects: vec![set_status("Calling")],
        follow_ons: vec![message("ring", "Seat", to_seat(), refused)],
        ..action("call", "Caller", Sources::Absent)
    };
    let sow = Action {
        input: seat_key(),
        effects: vec![set_status("Calling")],
        follow_ons: vec![message("sprout", "Seat", to_seat(), refused)],
        ..action("sow", "Caller", Sources::Absent)
    };
    let dial = Action {
        input: seat_key(),
        effects: vec![set_status("Calling")],
        follow_ons: vec![message("dead_end", "Seat", to_seat(), refused)],
        ..action("dial", "Caller", Sources::Absent)
    };
    let note_refusal = Action {
        guard: vec![only_by(Cause::Message)],
        effects: vec![set_status("Noted")],
        ..action("note_refusal", "Caller", from(&["Calling"]))
    };
    let open_seat = Action {
        effects: vec![set_status("Open")],
        ..action("open_seat", "Seat", Sources::Absent)
    };
    let shut = Action {
        effects: vec![set_status("Shut")],
        ..action("shut", "Seat", from(&["Open"]))
    };
    let ring = Action {
        guard: vec![only_by(Cause::Message)],
        ..action("ring", "Seat", from(&["Open"]))
    };
    let sprout = Action {
        guard: vec![only_by(Cause::Message)],
        effects: vec![set_status("Open")],
        ..action("sprout", "Seat", Sources::Absent)
    };
    let never = || Require {
        condition: truth(false),
        sentence: sentence("Nothing lets this in."),
    };
    let dead_end = Action {
        guard: vec![never()],
        ..action("dead_end", "Seat", from(&["Open"]))
    };
    let wish = Action {
        guard: vec![never()],
        effects: vec![set_status("Open")],
        ..action("wish", "Seat", Sources::Absent)
    };
    let any_seat = over_rows(BindOp::ForAll, "Seat", "s", truth(true));
    app(
        vec![caller, seat],
        vec![
            call,
            sow,
            dial,
            note_refusal,
            open_seat,
            shut,
            ring,
            sprout,
            dead_end,
            wish,
        ],
        vec![cross("seats_are_seats", any_seat)],
        vec![],
    )
}

/// A job owns its parts, which are made in its moves with ids of their own and polished by intents, and whose
/// rule the check on every move holds, in the job's actor.
pub fn jobs() -> App {
    let job = record("Job", None, &["Open"], vec![]);
    let part = record("Part", Some("Job"), &["Fresh", "Polished"], vec![]);
    let part_id = || {
        binary(
            BinaryOp::ChildId,
            Expr::This,
            Expr::Literal(Value::Text("part".to_string().into())),
        )
    };
    let open_job = Action {
        effects: vec![set_status("Open")],
        ..action("open_job", "Job", Sources::Absent)
    };
    let add_part = Action {
        effects: vec![Effect::Spawn {
            record: name("Part"),
            id: part_id(),
            fields: [(name("status"), status("Fresh"))].into(),
        }],
        follow_ons: vec![FollowOn::Intent {
            action: name("polish"),
            on: Target::Child {
                record: name("Part"),
                id: part_id(),
            },
            input: BTreeMap::new().into(),
        }],
        ..action("add_part", "Job", from(&["Open"]))
    };
    let polish = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set_status("Polished")],
        ..action("polish", "Part", from(&["Fresh"]))
    };
    let part_status = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Part"),
        field: name("status"),
    };
    app(
        vec![job, part],
        vec![open_job, add_part, polish],
        vec![
            cross(
                "a_part_has_a_job",
                binary(
                    BinaryOp::Implies,
                    some_row_is("Part", "p", &["Fresh", "Polished"]),
                    some_row_is("Job", "j", &["Open"]),
                ),
            ),
            rule(
                "no_part_is_polished",
                RuleForm::SingleRecord {
                    record: name("Part"),
                    holds: binary(BinaryOp::NotEqual, part_status, status("Polished")),
                },
            ),
        ],
        vec![],
    )
}

/// A call waits for its answer, which comes when it comes. Each of the four kinds of call goes on to `settle`
/// when it is answered, and with `all_paths`, on every outcome.
pub fn calls_out(all_paths: bool) -> App {
    let job = record("Job", None, &["Idle", "Waiting", "Settled"], vec![]);
    let paths = || {
        let settle = Some(name("settle"));
        OutcomePaths {
            applied: settle.clone(),
            failed: if all_paths { settle.clone() } else { None },
            unknown: if all_paths { settle.clone() } else { None },
            refused: if all_paths { settle } else { None },
        }
    };
    let asks = |called: &str, follow_on: FollowOn| Action {
        effects: vec![set_status("Waiting")],
        follow_ons: vec![follow_on],
        ..action(called, "Job", from(&["Idle"]))
    };
    let begin = Action {
        effects: vec![set_status("Idle")],
        ..action("begin", "Job", Sources::Absent)
    };
    let settle = Action {
        input: InputSchema {
            keys: vec![caller_key("score", Type::Int)],
        },
        effects: vec![set_status("Settled")],
        ..action("settle", "Job", from(&["Waiting"]))
    };
    let not_settled = |statuses: &[&str]| some_row_is("Job", "j", statuses);
    app(
        vec![job],
        vec![
            begin,
            settle,
            asks(
                "ask_outside",
                FollowOn::OutsideCall {
                    destination: name("mailer"),
                    request: truth(true),
                    paths: paths(),
                },
            ),
            asks(
                "ask_module",
                FollowOn::ModuleCall {
                    module: name("scorer"),
                    input: truth(true),
                    paths: one_each(paths()),
                },
            ),
            asks(
                "ask_other_app",
                FollowOn::ToOtherApp(AppMessage {
                    alias: name("billing"),
                    action: name("charge"),
                    foreign_id: None,
                    input: BTreeMap::new().into(),
                    paths: paths(),
                }),
            ),
            asks(
                "ask_grant",
                FollowOn::Grant(Box::new(GrantChange {
                    gives: true,
                    holder: truth(true),
                    what: Grantable::Ownership,
                    scope: None,
                    expiry: None,
                    budget: None,
                    paths: paths(),
                })),
            ),
        ],
        vec![rule(
            "every_call_settles",
            RuleForm::Liveness {
                when: not_settled(&["Waiting"]),
                leads_to: not_settled(&["Settled"]),
            },
        )],
        vec![],
    )
}

/// A timer that arms itself again, for ever unless a person stops it, and a queued row that queues itself.
pub fn polls() -> App {
    let poller = record("Poller", None, &["Polling", "Stopped"], vec![]);
    let begin = Action {
        effects: vec![set_status("Polling")],
        follow_ons: vec![arm("every_so_often")],
        ..action("begin", "Poller", Sources::Absent)
    };
    let poll = Action {
        guard: vec![only_by(Cause::TimerFire)],
        follow_ons: vec![arm("every_so_often")],
        ..action("poll", "Poller", from(&["Polling"]))
    };
    let stop = Action {
        effects: vec![set_status("Stopped")],
        follow_ons: vec![cancel("every_so_often")],
        ..action("stop", "Poller", from(&["Polling"]))
    };
    let repeater = record("Repeater", None, &["Going"], vec![]);
    let go = Action {
        effects: vec![set_status("Going")],
        follow_ons: vec![intent("again")],
        ..action("go", "Repeater", Sources::Absent)
    };
    let again = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        follow_ons: vec![intent("again")],
        ..action("again", "Repeater", from(&["Going"]))
    };
    app(
        vec![poller, repeater],
        vec![begin, poll, stop, go, again],
        vec![
            rule(
                "polling_stops",
                RuleForm::Liveness {
                    when: some_row_is("Poller", "p", &["Polling"]),
                    leads_to: some_row_is("Poller", "p", &["Stopped"]),
                },
            ),
            rule(
                "going_ends",
                RuleForm::Liveness {
                    when: some_row_is("Repeater", "r", &["Going"]),
                    leads_to: over_rows(BindOp::Exists, "Repeater", "r", truth(false)),
                },
            ),
        ],
        vec![timer("every_so_often", "Poller", "poll")],
    )
}

/// A record that moves one way through two intents its first move queues in order, so the second is refused
/// unless the first has gone.
pub fn ordered() -> App {
    let pair = record("Pair", None, &["Begun", "First", "Second"], vec![]);
    let begin = Action {
        effects: vec![set_status("Begun")],
        follow_ons: vec![intent("first"), intent("second")],
        ..action("begin", "Pair", Sources::Absent)
    };
    let first = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set_status("First")],
        ..action("first", "Pair", from(&["Begun"]))
    };
    let second = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set_status("Second")],
        ..action("second", "Pair", from(&["First"]))
    };
    app(
        vec![pair],
        vec![begin, first, second],
        vec![cross(
            "pairs_are_pairs",
            over_rows(BindOp::ForAll, "Pair", "p", truth(true)),
        )],
        vec![],
    )
}

/// One action of every type of key, and rules of each form that a key's values and the search's bounds read.
pub fn every_kind_of_input() -> App {
    let counter = record(
        "Counter",
        None,
        &["Counting"],
        vec![
            field("count", Type::Int, Some(number(0))),
            field("opened_by", Type::Principal, None),
        ],
    );
    let sum = Type::Sum([(name("Red"), None), (name("Blue"), Some(Type::Bool))].into());
    let keys = vec![
        caller_key("amount", Type::Int),
        caller_key("wait", Type::Milliseconds),
        caller_key("label", Type::Text),
        caller_key("on", Type::Bool),
        caller_key("shade", sum),
        caller_key("other", Type::Id(name("Counter"))),
        caller_key("at", Type::Time),
        caller_key("file", Type::Blob),
        caller_key("shape", Type::Record([(name("wide"), Type::Int)].into())),
        caller_key("items", Type::List(Box::new(Type::Int))),
        caller_key("names", Type::Set(Box::new(Type::Text))),
        caller_key("counts", Type::Map(Box::new(Type::Text), Box::new(Type::Int))),
        caller_key("abroad", Type::ForeignId(name("billing"))),
        caller_key("person", Type::User),
        caller_key("who", Type::Principal),
        InputKey {
            name: name("stamped"),
            ty: Type::Time,
            source: InputSource::Server(ServerSource::CommitTime),
        },
    ];
    let open_counter = Action {
        input: InputSchema { keys },
        guard: vec![Require {
            condition: binary(BinaryOp::Less, Expr::Input(name("amount")), Expr::Literal(number(10))),
            sentence: sentence("It starts small."),
        }],
        effects: vec![
            set_status("Counting"),
            set("count", Expr::Input(name("amount"))),
            set("opened_by", Expr::Input(name("who"))),
        ],
        ..action("open_counter", "Counter", Sources::Absent)
    };
    let lower = Action {
        input: InputSchema {
            keys: vec![caller_key("by", Type::Int)],
        },
        effects: vec![set(
            "count",
            binary(
                BinaryOp::Subtract,
                Expr::Field {
                    of: Box::new(Expr::This),
                    record: name("Counter"),
                    field: name("count"),
                },
                Expr::Input(name("by")),
            ),
        )],
        ..action("lower", "Counter", from(&["Counting"]))
    };
    let count_of = |table: Expr, bound: &str| Expr::Field {
        of: Box::new(binary(BinaryOp::Get, table, Expr::Bound(name(bound)))),
        record: name("Counter"),
        field: name("count"),
    };
    let never_lower = over_rows(
        BindOp::ForAll,
        "Counter",
        "c",
        binary(
            BinaryOp::LessOrEqual,
            count_of(Expr::Table(name("Counter")), "c"),
            count_of(Expr::NextTable(name("Counter")), "c"),
        ),
    );
    let compares = over_rows(
        BindOp::ForAll,
        "Counter",
        "a",
        over_rows(BindOp::ForAll, "Counter", "b", truth(true)),
    );
    app(
        vec![counter],
        vec![open_counter, lower],
        vec![
            cross("counters_compare", compares),
            rule(
                "a_count_never_goes_down",
                RuleForm::Step {
                    record: name("Counter"),
                    holds: never_lower,
                },
            ),
        ],
        vec![],
    )
}

/// One input key, `flag`, a boolean, and a follow-on's input that hands it on.
fn flag_key() -> InputKey {
    caller_key("flag", Type::Bool)
}

fn hands_on_its_flag() -> BTreeMap<Name, Expr> {
    [(name("flag"), Expr::Input(name("flag")))].into()
}

/// A holder's first move sends a flag on by an intent and by a timer's arming, each to a later move of its own, and
/// arming again replaces what the arming carries. It reads as `tla/carried.tla` does.
pub fn carried() -> App {
    let holder = record("Holder", None, &["Filled"], vec![flag("by_intent"), flag("by_timer")]);
    let takes_flag = || InputSchema { keys: vec![flag_key()] };
    let the_arming = || FollowOn::ArmTimer {
        timer: name("later"),
        input: hands_on_its_flag().into(),
    };
    let fill = Action {
        input: takes_flag(),
        effects: vec![set_status("Filled")],
        follow_ons: vec![
            FollowOn::Intent {
                action: name("take_intent"),
                on: Target::This,
                input: hands_on_its_flag().into(),
            },
            the_arming(),
        ],
        ..action("fill", "Holder", Sources::Absent)
    };
    let arm_again = Action {
        input: takes_flag(),
        follow_ons: vec![the_arming()],
        ..action("arm_again", "Holder", from(&["Filled"]))
    };
    let take_intent = Action {
        input: takes_flag(),
        guard: vec![only_by(Cause::IntentDelivery)],
        effects: vec![set("by_intent", Expr::Input(name("flag")))],
        ..action("take_intent", "Holder", from(&["Filled"]))
    };
    let take_timer = Action {
        input: takes_flag(),
        guard: vec![only_by(Cause::TimerFire)],
        effects: vec![set("by_timer", Expr::Input(name("flag")))],
        ..action("take_timer", "Holder", from(&["Filled"]))
    };
    // Its rule holds whatever is carried: a rule on what a holder's flags hold would have the check on every move
    // refuse what breaks it, and this is here so that every state stays to be read.
    app(
        vec![holder],
        vec![fill, arm_again, take_intent, take_timer],
        vec![cross(
            "holders_are_holders",
            over_rows(BindOp::ForAll, "Holder", "h", truth(true)),
        )],
        vec![timer("later", "Holder", "take_timer")],
    )
}

/// A message hands a flag to its receiver, and its outcome comes back to its sender as a move of its own, heard if
/// it was applied and unheard if it was refused. It reads as `tla/heard.tla` does.
pub fn heard() -> App {
    let sender = record("Sender", None, &["Sent", "Heard", "Unheard"], vec![]);
    let receiver = record("Receiver", None, &["Open"], vec![flag("took")]);
    let send = Action {
        input: InputSchema {
            keys: vec![flag_key(), caller_key("to", Type::Id(name("Receiver")))],
        },
        effects: vec![set_status("Sent")],
        follow_ons: vec![FollowOn::Message {
            record: name("Receiver"),
            action: name("take"),
            to: Expr::Input(name("to")),
            input: hands_on_its_flag().into(),
            paths: OutcomePaths {
                applied: Some(name("hear")),
                refused: Some(name("hear_nothing")),
                ..OutcomePaths::default()
            },
        }],
        ..action("send", "Sender", Sources::Absent)
    };
    let comes_back = |called: &str, to: &str| Action {
        guard: vec![only_by(Cause::Message)],
        effects: vec![set_status(to)],
        ..action(called, "Sender", from(&["Sent"]))
    };
    let open_receiver = Action {
        effects: vec![set_status("Open")],
        ..action("open_receiver", "Receiver", Sources::Absent)
    };
    let take = Action {
        input: InputSchema { keys: vec![flag_key()] },
        guard: vec![only_by(Cause::Message)],
        effects: vec![set("took", Expr::Input(name("flag")))],
        ..action("take", "Receiver", from(&["Open"]))
    };
    let some_sender_heard = || some_row_is("Sender", "s", &["Heard"]);
    let some_receiver_took = || {
        let took = Expr::Field {
            of: Box::new(binary(
                BinaryOp::Get,
                Expr::Table(name("Receiver")),
                Expr::Bound(name("r")),
            )),
            record: name("Receiver"),
            field: name("took"),
        };
        over_rows(BindOp::Exists, "Receiver", "r", took)
    };
    app(
        vec![sender, receiver],
        vec![
            send,
            comes_back("hear", "Heard"),
            comes_back("hear_nothing", "Unheard"),
            open_receiver,
            take,
        ],
        vec![
            cross(
                "heard_means_taken",
                binary(BinaryOp::Implies, some_sender_heard(), some_receiver_took()),
            ),
            cross(
                "took_means_heard",
                binary(BinaryOp::Implies, some_receiver_took(), some_sender_heard()),
            ),
        ],
        vec![],
    )
}

/// Each of the four kinds of call has its answer run under its own cause, on a path that takes no other.
pub fn answers_by_cause() -> App {
    let job = record("Job", None, &["Idle", "Waiting", "Settled"], vec![]);
    let on_answer = |path: &str| OutcomePaths {
        applied: Some(name(path)),
        ..OutcomePaths::default()
    };
    let asks = |called: &str, follow_on: FollowOn| Action {
        effects: vec![set_status("Waiting")],
        follow_ons: vec![follow_on],
        ..action(called, "Job", from(&["Idle"]))
    };
    let settles_by = |called: &str, cause: Cause| Action {
        guard: vec![only_by(cause)],
        effects: vec![set_status("Settled")],
        ..action(called, "Job", from(&["Waiting"]))
    };
    let begin = Action {
        effects: vec![set_status("Idle")],
        ..action("begin", "Job", Sources::Absent)
    };
    app(
        vec![job],
        vec![
            begin,
            settles_by("settle_outside", Cause::EffectAnswer),
            settles_by("settle_module", Cause::ModuleAnswer),
            settles_by("settle_other_app", Cause::Message),
            settles_by("settle_grant", Cause::Message),
            asks(
                "ask_outside",
                FollowOn::OutsideCall {
                    destination: name("mailer"),
                    request: truth(true),
                    paths: on_answer("settle_outside"),
                },
            ),
            asks(
                "ask_module",
                FollowOn::ModuleCall {
                    module: name("scorer"),
                    input: truth(true),
                    paths: one_each(on_answer("settle_module")),
                },
            ),
            asks(
                "ask_other_app",
                FollowOn::ToOtherApp(AppMessage {
                    alias: name("billing"),
                    action: name("charge"),
                    foreign_id: None,
                    input: BTreeMap::new().into(),
                    paths: on_answer("settle_other_app"),
                }),
            ),
            asks(
                "ask_grant",
                FollowOn::Grant(Box::new(GrantChange {
                    gives: true,
                    holder: truth(true),
                    what: Grantable::Ownership,
                    scope: None,
                    expiry: None,
                    budget: None,
                    paths: on_answer("settle_grant"),
                })),
            ),
        ],
        vec![cross(
            "jobs_are_jobs",
            over_rows(BindOp::ForAll, "Job", "j", truth(true)),
        )],
        vec![],
    )
}

/// A module's answer goes on to a path that only an answer may run, with a value its guard reads or with an id,
/// so that each of its rules is false only on what the report says an answer tries.
pub fn answer_bound() -> App {
    let job = record(
        "Job",
        None,
        &["Waiting", "Settled", "Paired"],
        vec![field("partner", Type::Id(name("Job")), None)],
    );
    let begin = Action {
        effects: vec![set_status("Waiting")],
        follow_ons: vec![FollowOn::ModuleCall {
            module: name("scorer"),
            input: truth(true),
            paths: ModulePaths {
                applied: vec![name("settle")],
                failed: vec![name("pair_up")],
                ..ModulePaths::default()
            },
        }],
        ..action("begin", "Job", Sources::Absent)
    };
    let settle = Action {
        input: InputSchema {
            keys: vec![caller_key("score", Type::Int)],
        },
        guard: vec![
            only_by(Cause::ModuleAnswer),
            Require {
                condition: binary(BinaryOp::Greater, Expr::Input(name("score")), Expr::Literal(number(10))),
                sentence: sentence("A high score settles it."),
            },
        ],
        effects: vec![set_status("Settled")],
        ..action("settle", "Job", from(&["Waiting"]))
    };
    let pair_up = Action {
        input: InputSchema {
            keys: vec![caller_key("partner", Type::Id(name("Job")))],
        },
        guard: vec![only_by(Cause::ModuleAnswer)],
        effects: vec![set_status("Paired"), set("partner", Expr::Input(name("partner")))],
        ..action("pair_up", "Job", from(&["Waiting"]))
    };
    let nobody_is = |called: &str, the_status: &str| {
        let not_it = binary(BinaryOp::NotEqual, status_of("Job", "j"), status(the_status));
        cross(called, over_rows(BindOp::ForAll, "Job", "j", not_it))
    };
    app(
        vec![job],
        vec![begin, settle, pair_up],
        vec![
            nobody_is("nobody_settles", "Settled"),
            nobody_is("nobody_pairs", "Paired"),
        ],
        vec![],
    )
}

/// What holds a reference to another record's id.
#[derive(Clone, Copy)]
pub enum Kept {
    Alone,
    InList,
    InSet,
    InMap,
    InMapValue,
    InRecord,
    InSum,
}

/// An order keeps a reference to an invoice, the most ordinary thing an app does, either way round: it may be paid
/// before that invoice is there. The rule is false once an order points at an invoice that is there, two moves in.
pub fn stored_reference(kept: Kept) -> App {
    let invoice_id = || Type::Id(name("Invoice"));
    let given = || Expr::Input(name("invoice"));
    let this_invoice = || Expr::Bound(name("i"));
    let what_it_keeps = || Expr::Field {
        of: Box::new(binary(
            BinaryOp::Get,
            Expr::Table(name("Order")),
            Expr::Bound(name("o")),
        )),
        record: name("Order"),
        field: name("invoice"),
    };
    let is_it = |held: Expr| binary(BinaryOp::Equal, this_invoice(), held);
    let (ty, value, points_at) = match kept {
        Kept::Alone => (invoice_id(), given(), is_it(what_it_keeps())),
        Kept::InList => (
            Type::List(Box::new(invoice_id())),
            Expr::Many(ManyOp::MakeList, vec![given()]),
            is_it(Expr::Unary(UnaryOp::Head, Box::new(what_it_keeps()))),
        ),
        Kept::InSet => (
            Type::Set(Box::new(invoice_id())),
            Expr::Many(ManyOp::MakeSet, vec![given()]),
            binary(BinaryOp::Contains, what_it_keeps(), this_invoice()),
        ),
        Kept::InMap => (
            Type::Map(Box::new(invoice_id()), Box::new(Type::Bool)),
            Expr::MakeMap(vec![(given(), truth(true))]),
            binary(
                BinaryOp::Contains,
                Expr::Unary(UnaryOp::Keys, Box::new(what_it_keeps())),
                this_invoice(),
            ),
        ),
        Kept::InMapValue => (
            Type::Map(Box::new(Type::Bool), Box::new(invoice_id())),
            Expr::MakeMap(vec![(truth(true), given())]),
            is_it(binary(BinaryOp::Get, what_it_keeps(), truth(true))),
        ),
        Kept::InRecord => (
            Type::Record([(name("of"), invoice_id())].into()),
            Expr::MakeRecord([(name("of"), given())].into()),
            is_it(Expr::Field {
                of: Box::new(what_it_keeps()),
                record: name("Order"),
                field: name("of"),
            }),
        ),
        Kept::InSum => (
            Type::Sum([(name("Held"), Some(invoice_id()))].into()),
            Expr::Variant {
                name: name("Held"),
                payload: Some(Box::new(given())),
            },
            Expr::Match {
                on: Box::new(what_it_keeps()),
                arms: vec![MatchArm {
                    variant: name("Held"),
                    bound: Some(name("held")),
                    body: is_it(Expr::Bound(name("held"))),
                }],
            },
        ),
    };
    let order = record("Order", None, &["Paid"], vec![field("invoice", ty, None)]);
    let invoice = record("Invoice", None, &["Open"], vec![]);
    let pay = Action {
        input: InputSchema {
            keys: vec![caller_key("invoice", invoice_id())],
        },
        effects: vec![set_status("Paid"), set("invoice", value)],
        ..action("pay", "Order", Sources::Absent)
    };
    let open_invoice = Action {
        effects: vec![set_status("Open")],
        ..action("open_invoice", "Invoice", Sources::Absent)
    };
    let there = over_rows(BindOp::Exists, "Invoice", "i", points_at);
    let none = Expr::Unary(UnaryOp::Not, Box::new(there));
    app(
        vec![order, invoice],
        vec![pay, open_invoice],
        vec![cross(
            "no_order_points_at_an_invoice",
            over_rows(BindOp::ForAll, "Order", "o", none),
        )],
        vec![],
    )
}

/// Bounds that only rules set. No guard compares `amount`, so its values come from what a rule compares a count
/// with, and a rule about one record that goes through its own type compares records of it.
pub fn bound_by_rules() -> App {
    let tally = record(
        "Tally",
        None,
        &["Open"],
        vec![field("count", Type::Int, Some(number(0)))],
    );
    let open_tally = Action {
        input: InputSchema {
            keys: vec![caller_key("amount", Type::Int)],
        },
        effects: vec![set_status("Open"), set("count", Expr::Input(name("amount")))],
        ..action("open_tally", "Tally", Sources::Absent)
    };
    let its_count = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Tally"),
        field: name("count"),
    };
    app(
        vec![tally],
        vec![open_tally],
        vec![
            rule(
                "never_forty",
                RuleForm::SingleRecord {
                    record: name("Tally"),
                    holds: binary(BinaryOp::NotEqual, its_count, Expr::Literal(number(40))),
                },
            ),
            rule(
                "goes_through_its_own_type",
                RuleForm::SingleRecord {
                    record: name("Tally"),
                    holds: over_rows(BindOp::ForAll, "Tally", "t", truth(true)),
                },
            ),
        ],
        vec![],
    )
}

/// A time input is an unbounded input: one guard needs it past a moment the app names, and one before the commit's.
pub fn booked() -> App {
    let booking = record("Booking", None, &["Booked"], vec![]);
    let takes_a_time = |called: &str, op: BinaryOp, against: Expr| Action {
        input: InputSchema {
            keys: vec![caller_key("at", Type::Time)],
        },
        guard: vec![Require {
            condition: binary(op, Expr::Input(name("at")), against),
            sentence: sentence("Only at the right moment."),
        }],
        effects: vec![set_status("Booked")],
        ..action(called, "Booking", Sources::Absent)
    };
    let a_moment = Expr::Literal(Value::Time(Time(Int::from_i128(100))));
    let not_booked = binary(BinaryOp::NotEqual, status_of("Booking", "b"), status("Booked"));
    app(
        vec![booking],
        vec![
            takes_a_time("book_late", BinaryOp::Greater, a_moment),
            takes_a_time("book_past", BinaryOp::Less, Expr::Context(Context::Now)),
        ],
        vec![cross(
            "nobody_books",
            over_rows(BindOp::ForAll, "Booking", "b", not_booked),
        )],
        vec![],
    )
}

/// A timer whose fire its guard always refuses: the row goes, and its action never ran.
pub fn a_fire_it_refuses() -> App {
    let alarm = record("Alarm", None, &["Set"], vec![]);
    let set_alarm = Action {
        effects: vec![set_status("Set")],
        follow_ons: vec![arm("alarm")],
        ..action("set_alarm", "Alarm", Sources::Absent)
    };
    let ring = Action {
        guard: vec![Require {
            condition: truth(false),
            sentence: sentence("Nothing lets this in."),
        }],
        ..action("ring", "Alarm", from(&["Set"]))
    };
    app(
        vec![alarm],
        vec![set_alarm, ring],
        vec![cross(
            "alarms_are_alarms",
            over_rows(BindOp::ForAll, "Alarm", "a", truth(true)),
        )],
        vec![timer("alarm", "Alarm", "ring")],
    )
}

/// A guard reads only its own actor's state (section 0). An order's guard asks that no order be paid, and it can see
/// only itself, so that any number can be paid, and a rule that reads them all is false.
pub fn sees_only_itself() -> App {
    let order = record("Order", None, &["Paid"], vec![]);
    let is_paid = |bound: &str| binary(BinaryOp::Equal, status_of("Order", bound), status("Paid"));
    let none_paid = over_rows(
        BindOp::ForAll,
        "Order",
        "o",
        Expr::Unary(UnaryOp::Not, Box::new(is_paid("o"))),
    );
    let pay = Action {
        guard: vec![Require {
            condition: none_paid,
            sentence: sentence("No order is paid yet."),
        }],
        effects: vec![set_status("Paid")],
        ..action("pay", "Order", Sources::Absent)
    };
    let two_paid = Expr::Many(
        ManyOp::And,
        vec![
            binary(BinaryOp::NotEqual, Expr::Bound(name("a")), Expr::Bound(name("b"))),
            is_paid("a"),
            is_paid("b"),
        ],
    );
    let some_two = over_rows(
        BindOp::Exists,
        "Order",
        "a",
        over_rows(BindOp::Exists, "Order", "b", two_paid),
    );
    app(
        vec![order],
        vec![pay],
        vec![cross(
            "at_most_one_is_paid",
            Expr::Unary(UnaryOp::Not, Box::new(some_two)),
        )],
        vec![],
    )
}

/// A job's first move makes a call, whose every outcome goes on to `settle`, and only that answer settles a job. So a
/// job is absent, waiting on a call of its own or settled, and a call waits on the record that made it. Its rule reads
/// two actors, so no check inside one transaction can read it, and only exploring finds that it is false. It reads as
/// `tla/asked.tla` does.
pub fn asked() -> App {
    let job = record("Job", None, &["Waiting", "Settled"], vec![]);
    let stamp = record("Stamp", None, &["Open"], vec![]);
    let open_stamp = Action {
        effects: vec![set_status("Open")],
        ..action("open_stamp", "Stamp", Sources::Absent)
    };
    let settles = || vec![name("settle")];
    let begin = Action {
        effects: vec![set_status("Waiting")],
        follow_ons: vec![FollowOn::ModuleCall {
            module: name("scorer"),
            input: truth(true),
            paths: ModulePaths {
                applied: settles(),
                failed: settles(),
                unknown: settles(),
                refused: settles(),
            },
        }],
        ..action("begin", "Job", Sources::Absent)
    };
    let settle = Action {
        guard: vec![only_by(Cause::ModuleAnswer)],
        effects: vec![set_status("Settled")],
        ..action("settle", "Job", from(&["Waiting"]))
    };
    let settled_has_a_stamp = binary(
        BinaryOp::Implies,
        some_row_is("Job", "j", &["Settled"]),
        some_row_is("Stamp", "s", &["Open"]),
    );
    app(
        vec![job, stamp],
        vec![begin, settle, open_stamp],
        vec![cross("settled_has_a_stamp", settled_has_a_stamp)],
        vec![],
    )
}

/// A door's first move queues a bring, and only a door still open takes it, so a close that lands first has it refused.
/// An intent names no path for a refusal, so it claims none will come, and a bring refused is a false send.
pub fn stale_bring() -> App {
    let door = record("Door", None, &["Ajar", "Shut"], vec![]);
    let open_door = Action {
        effects: vec![set_status("Ajar")],
        follow_ons: vec![intent("bring")],
        ..action("open_door", "Door", Sources::Absent)
    };
    let close = Action {
        effects: vec![set_status("Shut")],
        ..action("close", "Door", from(&["Ajar"]))
    };
    let bring = Action {
        guard: vec![only_by(Cause::IntentDelivery)],
        ..action("bring", "Door", from(&["Ajar"]))
    };
    app(
        vec![door],
        vec![open_door, close, bring],
        vec![cross(
            "doors_are_doors",
            over_rows(BindOp::ForAll, "Door", "d", truth(true)),
        )],
        vec![],
    )
}

/// One text and two variants of a sum, each the only value a guard lets in, and rules each false only on such a move,
/// beside one that holds, whose search goes through every state. So an action here runs only if the search tries the
/// value its guard names.
pub fn picked_whole() -> App {
    let tag = record("Tag", None, &["Named", "Azure", "Crimson"], vec![]);
    let shade = || Type::Sum([(name("Azure"), None), (name("Crimson"), None)].into());
    let wants = |called: &str, key: &str, ty: Type, value: Expr, to: &str| Action {
        input: InputSchema {
            keys: vec![caller_key(key, ty)],
        },
        guard: vec![Require {
            condition: binary(BinaryOp::Equal, Expr::Input(name(key)), value),
            sentence: sentence("Only this one."),
        }],
        effects: vec![set_status(to)],
        ..action(called, "Tag", Sources::Absent)
    };
    let the_word = Expr::Literal(Value::Text("secret".to_string().into()));
    let nobody_is = |called: &str, the_status: &str| {
        let not_it = binary(BinaryOp::NotEqual, status_of("Tag", "t"), status(the_status));
        cross(called, over_rows(BindOp::ForAll, "Tag", "t", not_it))
    };
    app(
        vec![tag],
        vec![
            wants("name_it", "label", Type::Text, the_word, "Named"),
            wants("paint_azure", "shade", shade(), status("Azure"), "Azure"),
            wants("paint_crimson", "shade", shade(), status("Crimson"), "Crimson"),
        ],
        vec![
            nobody_is("nobody_is_named", "Named"),
            nobody_is("nobody_is_azure", "Azure"),
            nobody_is("nobody_is_crimson", "Crimson"),
            cross("tags_are_tags", over_rows(BindOp::ForAll, "Tag", "t", truth(true))),
        ],
        vec![],
    )
}

/// Two types with nothing between them, and an action with more assignments than the other does: 2 to the 4 of them.
/// A rule on one type runs only that type's actions.
pub fn unconnected() -> App {
    let small = record("Small", None, &["Open"], vec![]);
    let big = record("Big", None, &["Open"], vec![]);
    let open_small = Action {
        effects: vec![set_status("Open")],
        ..action("open_small", "Small", Sources::Absent)
    };
    let open_big = Action {
        input: InputSchema {
            keys: ["one", "two", "three", "four"]
                .map(|key| caller_key(key, Type::Bool))
                .to_vec(),
        },
        effects: vec![set_status("Open")],
        ..action("open_big", "Big", Sources::Absent)
    };
    app(
        vec![small, big],
        vec![open_small, open_big],
        vec![
            cross("smalls_are_small", over_rows(BindOp::ForAll, "Small", "s", truth(true))),
            cross("bigs_are_big", over_rows(BindOp::ForAll, "Big", "b", truth(true))),
        ],
        vec![],
    )
}

/// Rules that compare a count of records with a number, each of which only that many records and one more can break, so
/// that a search that holds fewer finds nothing: a size, a size across two types, a fold, and one table gone through four
/// times at once. Lamps and bins come and go through two statuses, so that each count goes up and down.
pub fn counted() -> App {
    let lamp = record(
        "Lamp",
        None,
        &["Lit", "Dim"],
        vec![field("weight", Type::Int, Some(number(0)))],
    );
    let bin = record("Bin", None, &["Full", "Empty"], vec![]);
    let light = Action {
        effects: vec![set_status("Lit"), set("weight", Expr::Literal(number(1)))],
        ..action("light", "Lamp", Sources::Absent)
    };
    let dim = Action {
        effects: vec![set_status("Dim")],
        ..action("dim", "Lamp", from(&["Lit"]))
    };
    let relight = Action {
        effects: vec![set_status("Lit")],
        ..action("relight", "Lamp", from(&["Dim"]))
    };
    let fill = Action {
        effects: vec![set_status("Full")],
        ..action("fill", "Bin", Sources::Absent)
    };
    let empty = Action {
        effects: vec![set_status("Empty")],
        ..action("empty", "Bin", from(&["Full"]))
    };
    let refill = Action {
        effects: vec![set_status("Full")],
        ..action("refill", "Bin", from(&["Empty"]))
    };
    let how_many = |table: &str, variant: &str| {
        let rows = Expr::Bind {
            op: BindOp::Filter,
            over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name(table))))),
            bound: name("row"),
            body: Box::new(binary(BinaryOp::Equal, status_of(table, "row"), status(variant))),
        };
        Expr::Unary(UnaryOp::Size, Box::new(rows))
    };
    let at_most = |counted: Expr, most: i128| binary(BinaryOp::LessOrEqual, counted, Expr::Literal(number(most)));
    let weight_of_each = Expr::Fold {
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Lamp"))))),
        start: Box::new(Expr::Literal(number(0))),
        total: name("total"),
        bound: name("row"),
        body: Box::new(binary(
            BinaryOp::Add,
            Expr::Bound(name("total")),
            Expr::Field {
                of: Box::new(binary(
                    BinaryOp::Get,
                    Expr::Table(name("Lamp")),
                    Expr::Bound(name("row")),
                )),
                record: name("Lamp"),
                field: name("weight"),
            },
        )),
    };
    let four = ["a", "b", "c", "d"];
    let mut each = Vec::new();
    for (place, one) in four.iter().enumerate() {
        each.push(binary(BinaryOp::Equal, status_of("Lamp", one), status("Lit")));
        for other in four.iter().skip(place + 1) {
            each.push(binary(
                BinaryOp::NotEqual,
                Expr::Bound(name(one)),
                Expr::Bound(name(other)),
            ));
        }
    }
    let no_four_lit = four.iter().fold(
        Expr::Unary(UnaryOp::Not, Box::new(Expr::Many(ManyOp::And, each))),
        |body, bound| over_rows(BindOp::ForAll, "Lamp", bound, body),
    );
    app(
        vec![lamp, bin],
        vec![light, dim, relight, fill, empty, refill],
        vec![
            cross("at_most_two_lit", at_most(how_many("Lamp", "Lit"), 2)),
            cross("at_most_three_lit", at_most(how_many("Lamp", "Lit"), 3)),
            cross(
                "at_most_two_lit_or_full",
                at_most(
                    binary(BinaryOp::Add, how_many("Lamp", "Lit"), how_many("Bin", "Full")),
                    2,
                ),
            ),
            cross("weight_at_most_three", at_most(weight_of_each, 3)),
            cross("no_four_lit", no_four_lit),
            cross("at_most_four_lit", at_most(how_many("Lamp", "Lit"), 4)),
            cross("at_most_a_million_lit", at_most(how_many("Lamp", "Lit"), 1_000_000)),
        ],
        vec![],
    )
}
