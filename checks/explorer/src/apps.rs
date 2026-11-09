//! Small apps as the IR holds them, for the explorer to run through the real step: what `on_the_step` holds it
//! to. Each is the one form an app has once it is loaded, built here with no skin in the way.

use std::collections::BTreeMap;

use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::message::AppMessage;
use temper_ir::kinds::policy::{Grantable, Policy};
use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerSource};
use temper_ir::values::{Int, Name, Type, Value};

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
        status_sentences: BTreeMap::new(),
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
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy::default(),
        limits: vec![],
    }
}

fn sentence(text: &str) -> Sentence {
    Sentence(text.to_string())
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
        input: BTreeMap::new(),
    }
}

fn message(target: &str, to: Expr, refused: Option<&str>) -> FollowOn {
    FollowOn::Message {
        action: name(target),
        to,
        input: BTreeMap::new(),
        paths: OutcomePaths {
            refused: refused.map(name),
            ..OutcomePaths::default()
        },
    }
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: BTreeMap::new(),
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
            message("bill", Expr::Input(name("invoice")), Some("note_refusal")),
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
        follow_ons: vec![message("ring", to_seat(), refused)],
        ..action("call", "Caller", Sources::Absent)
    };
    let sow = Action {
        input: seat_key(),
        effects: vec![set_status("Calling")],
        follow_ons: vec![message("sprout", to_seat(), refused)],
        ..action("sow", "Caller", Sources::Absent)
    };
    let dial = Action {
        input: seat_key(),
        effects: vec![set_status("Calling")],
        follow_ons: vec![message("dead_end", to_seat(), refused)],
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
            Expr::Literal(Value::Text("part".to_string())),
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
            input: BTreeMap::new(),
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
                    paths: paths(),
                },
            ),
            asks(
                "ask_other_app",
                FollowOn::ToOtherApp(AppMessage {
                    alias: name("billing"),
                    action: name("charge"),
                    foreign_id: None,
                    input: BTreeMap::new(),
                    paths: paths(),
                }),
            ),
            asks(
                "ask_grant",
                FollowOn::Grant(GrantChange {
                    gives: true,
                    holder: truth(true),
                    what: Grantable::Ownership,
                    scope: None,
                    expiry: None,
                    budget: None,
                    paths: paths(),
                }),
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
