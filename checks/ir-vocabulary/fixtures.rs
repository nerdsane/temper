//! `checks/49-ir-vocabulary`, second half (S-IR-04, S-IR-06): the production loader checks and the production
//! request check, run on fixture apps with no mock, and the one loader on a spec through the production skin.
//!
//! One whole app that uses every kind must load, and then each way of breaking it must be refused for
//! its own typed reason, so that a check switched off shows up here even when another would have caught
//! the same bundle. Requests go through the production schema check the same way. The app is written as IR, and
//! not as what the Quint skin lowers, because most of its breaks are IR the skin would never write: a
//! check that holds only against a skin's mistake has nothing else to show it works. So `through_the_skin`
//! holds the join: what the skin lowers reaches these same checks through the one loader, each refused as
//! itself, and the forms this file reads as IR come out of the skin as that IR, each destination, route, key
//! handle, statement, grant, path, contract, converter, limit and import compared with what the file writes.
//!
//! The script builds this file against v2's crates and runs it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem, check_app};
use temper_check::obligation::aggregate_form;
use temper_ir::errors::{InputError, LimitReached};
use temper_ir::json::{
    Json, JsonRefusal, as_its_type, field_from_json, field_to_json, fields_to_json, from_json, key_as_its_type, key_from_json,
    to_json, to_json_typed,
};
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, ModulePaths, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::integration::{
    Destination, Endpoint, HookMove, Integration, KeyHandle, Part, Reach, Route, Scheme, StreamDecoder, Verifier,
    WireHint,
};
use temper_ir::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::message::{AppMessage, Import, PinnedContract, PublishedInput, PublishedKey};
use temper_ir::kinds::module::{Constraint, ModuleContract, ModuleForm, verifying_answer, verifying_input};
use temper_ir::kinds::policy::{
    ActionRef, AppChange, AppPart, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement,
    What, Who,
};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{AlternateId, Field, Record, ShortLived, Stamp, Superstate, ThirdParty};
use temper_ir::kinds::rule::{AGGREGATE_FORMS, AggregateForm, HelperFact, ProofStep, Rule, RuleForm};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, BundleLimit, KINDS, Kind, ProofMethod, Sentence};
use temper_ir::limits::{BLOB_SIZE_CEILING, Bytes, Count, DECIMAL_DIGITS, DepthLeft, Milliseconds, RECURSION, Unit};
use temper_ir::sorted::SortedMap;
use temper_ir::schema::{
    InputKey, InputRefusal, InputRefusalReason, InputSchema, InputSource, ServerSource, ServerValues,
};
use temper_ir::values::{Blob, ERASED_VALUE, Int, Name, OpaqueId, Time, Type, Value};

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(fixtures) = args.get(1) else {
        eprintln!("ir-vocabulary: needs the checks directory");
        return ExitCode::from(2);
    };
    let mut broken = Vec::new();
    proof_methods(&mut broken);
    whole_app_loads(&mut broken);
    each_break_is_refused(&mut broken);
    no_app_declares_the_list(&mut broken);
    every_form_and_place(&mut broken);
    every_path_of_every_outcome(&mut broken);
    every_type_nesting(&mut broken);
    counting_rules(&mut broken);
    requests(&mut broken);
    values(&mut broken);
    json_table(&mut broken);
    inputs_as_they_come(&mut broken);
    if let Err(why) = through_the_skin(Path::new(fixtures), &mut broken) {
        eprintln!("ir-vocabulary: {why}");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("ir-vocabulary: fixtures ok");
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

fn sentence(text: &str) -> Sentence {
    Sentence(text.to_string().into())
}

fn sum(variants: &[&str]) -> Type {
    Type::Sum(variants.iter().map(|variant| (name(variant), None)).collect())
}

/// What a personal field of this type is declared as: its value, or the library's erased value.
fn personal(ty: Type) -> Type {
    Type::Sum([(name("PersonalValue"), Some(ty)), (name(ERASED_VALUE), None)].into())
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn number(value: i128) -> Expr {
    Expr::Literal(int(value))
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn input(key: &str) -> Expr {
    Expr::Input(name(key))
}

fn this_field(record: &str, field: &str) -> Expr {
    Expr::Field {
        of: Box::new(Expr::This),
        record: name(record),
        field: name(field),
    }
}

fn binary(op: BinaryOp, one: Expr, two: Expr) -> Expr {
    Expr::Binary(op, Box::new(one), Box::new(two))
}

/// A guard's link saying that a message caused the move, `require(by_message(c), ...)`.
fn by_message() -> Require {
    Require {
        condition: Expr::CausedBy(Cause::Message),
        sentence: sentence("A message brings this."),
    }
}

/// A guard's link that reads the move's sender.
fn reads_its_sender() -> Require {
    Require {
        condition: binary(BinaryOp::NotEqual, Expr::Sender, Expr::Literal(Value::Text("".to_string().into()))),
        sentence: sentence("Some record sent it."),
    }
}

/// The move's sender as text.
fn sender_as_text() -> Expr {
    Expr::Format {
        template: "{}".to_string().into(),
        values: vec![Expr::Sender],
    }
}

fn set(field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(field),
        value,
    }
}

fn field(field_name: &str, ty: Type) -> Field {
    Field {
        name: name(field_name),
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

fn record(record_name: &str, statuses: &[&str], mut fields: Vec<Field>) -> Record {
    fields.insert(0, field("status", sum(statuses)));
    Record {
        name: name(record_name),
        fields,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: None,
    }
}

fn caller_key(key: &str, ty: Type) -> InputKey {
    InputKey {
        name: name(key),
        ty,
        source: InputSource::Caller,
    }
}

fn server_key(key: &str, ty: Type, source: ServerSource) -> InputKey {
    InputKey {
        name: name(key),
        ty,
        source: InputSource::Server(source),
    }
}

fn action(action_name: &str, on: &str, sources: Sources, keys: Vec<InputKey>) -> Action {
    Action {
        name: name(action_name),
        record: name(on),
        sources,
        input: InputSchema { keys },
        guard: Vec::new(),
        effects: Vec::new(),
        follow_ons: Vec::new(),
        published: false,
        sentence: None,
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name(status)).collect())
}

fn rule(rule_name: &str, form: RuleForm) -> Rule {
    Rule {
        name: name(rule_name),
        sentence: sentence("It always holds."),
        form,
        helper_facts: Vec::new(),
        proof_steps: Vec::new(),
        leads_to_outline: Vec::new(),
    }
}

fn endpoint() -> Endpoint {
    Endpoint {
        scheme: Scheme::Https,
        host: "pay.example.com".to_string().into(),
        port: 443,
        path_prefix: "/v1/".to_string().into(),
        streamed: None,
    }
}

fn stated_destination(destination_name: &str, reach: Reach) -> Destination {
    Destination {
        name: name(destination_name),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: Some(Milliseconds(86_400_000)),
        status_query: Some(StatusQuery {
            path: "/v1/status".to_string().into(),
        }),
        at_most_once: false,
        middleware: None,
        params: SortedMap::new(),
        keys: Vec::new(),
        reach,
    }
}

fn destination(destination_name: &str, reach: Reach) -> Integration {
    Integration::Destination(stated_destination(destination_name, reach))
}

fn keys_of(table: &str) -> Expr {
    Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name(table))))
}

fn row_field(table: &str, key: &str, field_name: &str) -> Expr {
    Expr::Field {
        of: Box::new(binary(BinaryOp::Get, Expr::Table(name(table)), Expr::Bound(name(key)))),
        record: name(table),
        field: name(field_name),
    }
}

/// `table.keys().size()`.
fn count_of_records(table: &str) -> Expr {
    Expr::Unary(UnaryOp::Size, Box::new(keys_of(table)))
}

/// `table.keys().filter(id => table.get(id).total > 0).size()`.
fn count_where(table: &str) -> Expr {
    let meeting = Expr::Bind {
        op: BindOp::Filter,
        over: Box::new(keys_of(table)),
        bound: name("id"),
        body: Box::new(binary(BinaryOp::Greater, row_field(table, "id", "total"), number(0))),
    };
    Expr::Unary(UnaryOp::Size, Box::new(meeting))
}

/// `table.keys().fold(0, (sum, id) => sum + table.get(id).field)`.
fn sum_of_field(table: &str, field_name: &str) -> Expr {
    Expr::Fold {
        over: Box::new(keys_of(table)),
        start: Box::new(number(0)),
        total: name("sum"),
        bound: name("id"),
        body: Box::new(binary(
            BinaryOp::Add,
            Expr::Bound(name("sum")),
            row_field(table, "id", field_name),
        )),
    }
}

/// One app that uses every kind, every mark and every follow-on, and must load.
fn whole_app() -> App {
    let mut order = record(
        "Order",
        &["Open", "Paid", "Closed"],
        vec![
            field("total", Type::Int),
            field("code", Type::Text),
            Field {
                server_derived: true,
                ..field("owner", Type::User)
            },
            Field {
                personal_to: Some(name("owner")),
                ..field("email", personal(Type::Text))
            },
            Field {
                initial: Some(int(0)),
                ..field("ledger_number", Type::Int)
            },
            Field {
                initial: Some(Value::Text(String::new().into())),
                ..field("summary", Type::Text)
            },
            field("customer", Type::Id(name("Customer"))),
            Field {
                elements_owned_by: Some(name("note_owners")),
                sentence: Some(sentence("Notes, each its owner's.")),
                initial: Some(Value::List(Vec::new())),
                ..field("notes", Type::List(Box::new(Type::Text)))
            },
            Field {
                initial: Some(Value::List(Vec::new())),
                ..field("note_owners", Type::List(Box::new(Type::User)))
            },
            Field {
                third_party: Some(ThirdParty {
                    owner: Some(name("owner")),
                    destroyed_by: Some(name("Close")),
                }),
                initial: Some(Value::Text(String::new().into())),
                ..field("guest_phone", Type::Text)
            },
            Field {
                short_lived: Some(ShortLived {
                    destroyed_by: Some(name("Close")),
                    expires_after: Some(Milliseconds(60_000)),
                }),
                initial: Some(Value::Text(String::new().into())),
                ..field("access_code", Type::Text)
            },
        ],
    );
    order.status_sentences = [(name("Closed"), sentence("Nothing more happens to it."))].into();
    order.fields[1].index = true;
    order.superstates = vec![Superstate {
        name: name("Live"),
        statuses: vec![name("Open"), name("Paid")],
    }];
    order.alternate_ids = vec![AlternateId {
        name: name("by_code"),
        fields: vec![name("code")],
    }];
    let customer = record("Customer", &["Active"], vec![field("nick", Type::Text)]);
    let item = Record {
        parent: Some(name("Order")),
        ..record("Item", &["Held"], vec![field("quantity", Type::Int)])
    };
    // Three levels: its actor is the Order's, by two steps.
    let part = Record {
        parent: Some(name("Item")),
        ..record("Part", &["Fitted"], vec![field("size", Type::Int)])
    };
    let attachment = Record {
        parent: Some(name("Order")),
        ..record(
            "Attachment",
            &["Stored"],
            vec![Field {
                server_derived: true,
                ..field("file", Type::Blob)
            }],
        )
    };

    let mut open_order = action(
        "OpenOrder",
        "Order",
        Sources::Absent,
        vec![
            caller_key("total", Type::Int),
            caller_key("code", Type::Text),
            caller_key("email", Type::Text),
            caller_key("customer", Type::Id(name("Customer"))),
            caller_key("tags", Type::List(Box::new(Type::Text))),
            server_key("at", Type::Time, ServerSource::CommitTime),
            server_key("who", Type::Principal, ServerSource::Principal),
            server_key("for_whom", Type::User, ServerSource::ActingFor),
            server_key("rate", Type::Int, ServerSource::Spec(int(5))),
        ],
    );
    open_order.guard = vec![Require {
        condition: binary(BinaryOp::GreaterOrEqual, input("total"), number(0)),
        sentence: sentence("A total is never below zero."),
    }];
    open_order.effects = vec![
        set("status", status("Open")),
        set("total", input("total")),
        set("code", input("code")),
        set(
            "email",
            Expr::Variant {
                name: name("PersonalValue"),
                payload: Some(Box::new(input("email"))),
            },
        ),
        set("customer", input("customer")),
        set(
            "owner",
            Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))),
        ),
    ];

    let mut pay = action("Pay", "Order", from(&["Open"]), vec![caller_key("amount", Type::Int)]);
    pay.guard = vec![Require {
        condition: binary(BinaryOp::Equal, input("amount"), this_field("Order", "total")),
        sentence: sentence("The amount paid is the order's total."),
    }];
    pay.sentence = Some(sentence("The customer pays the order."));
    pay.effects = vec![
        set("status", status("Paid")),
        set(
            "summary",
            Expr::Format {
                template: "paid {}".to_string().into(),
                values: vec![input("amount")],
            },
        ),
    ];
    let to_paid = OutcomePaths {
        applied: Some(name("Settled")),
        failed: Some(name("Settled")),
        unknown: Some(name("Settled")),
        refused: Some(name("Settled")),
    };
    pay.follow_ons = vec![
        FollowOn::Intent {
            action: name("Close"),
            on: Target::This,
            input: Default::default(),
        },
        FollowOn::Message {
            record: name("Customer"),
            action: name("Greet"),
            to: this_field("Order", "customer"),
            input: [(name("note"), Expr::Literal(Value::Text("thanks".to_string().into())))].into(),
            paths: to_paid.clone(),
        },
        FollowOn::ToOtherApp(AppMessage {
            alias: name("billing"),
            action: name("Invoice"),
            foreign_id: None,
            input: [(name("amount"), input("amount"))].into(),
            paths: to_paid.clone(),
        }),
        FollowOn::ArmTimer {
            timer: name("reminder"),
            input: Default::default(),
        },
        FollowOn::CancelTimer { timer: name("nightly") },
        FollowOn::OutsideCall {
            destination: name("payments"),
            request: input("amount"),
            paths: to_paid.clone(),
        },
        FollowOn::ModuleCall {
            module: name("score"),
            input: input("amount"),
            paths: one_each(to_paid.clone()),
        },
        FollowOn::Grant(Box::new(GrantChange {
            gives: true,
            holder: this_field("Order", "owner"),
            what: Grantable::Group(GroupRef(name("staff"))),
            scope: None,
            expiry: Some(Expr::Context(Context::Now)),
            budget: None,
            paths: to_paid,
        })),
    ];

    let mut close = action("Close", "Order", from(&["Paid"]), Vec::new());
    close.effects = vec![set("status", status("Closed"))];
    // A child of its own actor is inside what a guard may read.
    close.guard = vec![Require {
        condition: Expr::Bind {
            op: BindOp::ForAll,
            over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Item"))))),
            bound: name("part"),
            body: Box::new(binary(
                BinaryOp::GreaterOrEqual,
                Expr::Field {
                    of: Box::new(binary(
                        BinaryOp::Get,
                        Expr::Table(name("Item")),
                        Expr::Bound(name("part")),
                    )),
                    record: name("Item"),
                    field: name("quantity"),
                },
                number(0),
            )),
        },
        sentence: sentence("No item's quantity is below zero."),
    }];
    let settled = action("Settled", "Order", from(&["Paid"]), Vec::new());
    let remind = action("Remind", "Order", from(&["Open", "Paid"]), Vec::new());

    let mut add_item = action(
        "AddItem",
        "Order",
        from(&["Open"]),
        vec![caller_key("part", Type::Text), caller_key("quantity", Type::Int)],
    );
    add_item.effects = vec![Effect::Spawn {
        record: name("Item"),
        id: binary(BinaryOp::ChildId, Expr::This, input("part")),
        fields: [(name("status"), status("Held")), (name("quantity"), input("quantity"))].into(),
    }];
    let mut change_item = action(
        "ChangeItem",
        "Order",
        from(&["Open"]),
        vec![caller_key("part", Type::Text), caller_key("quantity", Type::Int)],
    );
    change_item.effects = vec![Effect::Set {
        on: Target::Child {
            record: name("Item"),
            id: binary(BinaryOp::ChildId, Expr::This, input("part")),
        },
        field: name("quantity"),
        value: input("quantity"),
    }];
    let mut attach = action(
        "Attach",
        "Order",
        from(&["Open"]),
        vec![
            caller_key("part", Type::Text),
            server_key("file", Type::Blob, ServerSource::StoredBytes),
        ],
    );
    attach.effects = vec![Effect::Spawn {
        record: name("Attachment"),
        id: binary(BinaryOp::ChildId, Expr::This, input("part")),
        fields: [(name("status"), status("Stored")), (name("file"), input("file"))].into(),
    }];
    let mut add_part = action(
        "AddPart",
        "Order",
        from(&["Open"]),
        vec![caller_key("part", Type::Text), caller_key("size", Type::Int)],
    );
    add_part.guard = vec![Require {
        condition: binary(
            BinaryOp::GreaterOrEqual,
            Expr::Unary(
                UnaryOp::Size,
                Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Part"))))),
            ),
            number(0),
        ),
        sentence: sentence("A part three levels down is inside what a guard may read."),
    }];
    // A part is its item's child, so its item spawns it, under the item's own id.
    let mut fit_part = action(
        "FitPart",
        "Item",
        from(&["Held"]),
        vec![caller_key("part", Type::Text), caller_key("size", Type::Int)],
    );
    fit_part.effects = vec![Effect::Spawn {
        record: name("Part"),
        id: binary(BinaryOp::ChildId, Expr::This, input("part")),
        fields: [(name("status"), status("Fitted")), (name("size"), input("size"))].into(),
    }];
    let mut greet = action(
        "Greet",
        "Customer",
        from(&["Active"]),
        vec![caller_key("note", Type::Text)],
    );
    greet.effects = vec![set("nick", input("note"))];
    greet.published = true;

    let all_totals = Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(name("Order"))))),
        bound: name("id"),
        body: Box::new(binary(
            BinaryOp::GreaterOrEqual,
            Expr::Field {
                of: Box::new(binary(
                    BinaryOp::Get,
                    Expr::Table(name("Order")),
                    Expr::Bound(name("id")),
                )),
                record: name("Order"),
                field: name("total"),
            },
            number(0),
        )),
    };
    let mut cross = rule(
        "totals_hold",
        RuleForm::CrossRecord {
            holds: all_totals.clone(),
        },
    );
    cross.helper_facts = vec![HelperFact {
        name: name("every_total"),
        holds: all_totals.clone(),
    }];
    cross.proof_steps = vec![ProofStep {
        claim: all_totals.clone(),
        cites: vec![name("every_total"), name("total_not_below_zero")],
    }];
    let mut liveness = rule(
        "paid_closes",
        RuleForm::Liveness {
            when: all_totals.clone(),
            leads_to: all_totals.clone(),
        },
    );
    liveness.leads_to_outline = vec![all_totals];

    App {
        records: vec![order, customer, item, part, attachment],
        actions: vec![
            open_order,
            pay,
            close,
            settled,
            remind,
            add_item,
            change_item,
            attach,
            add_part,
            fit_part,
            greet,
        ],
        rules: vec![
            rule(
                "total_not_below_zero",
                RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: binary(BinaryOp::GreaterOrEqual, this_field("Order", "total"), number(0)),
                },
            ),
            cross,
            liveness,
            rule(
                "items_stay",
                RuleForm::Step {
                    record: name("Order"),
                    holds: binary(
                        BinaryOp::Equal,
                        Expr::Table(name("Item")),
                        Expr::NextTable(name("Item")),
                    ),
                },
            ),
            rule(
                "anonymous_never_closes",
                RuleForm::Policy {
                    who: Who::Caller(CallerKind::Anonymous),
                    what: What::Moves {
                        record: RecordRef(name("Order")),
                        actions: vec![ActionRef(name("Close"))],
                    },
                    decides: Decision::Forbid,
                },
            ),
            rule(
                "some_orders",
                RuleForm::CrossRecord {
                    holds: binary(BinaryOp::GreaterOrEqual, count_of_records("Order"), number(0)),
                },
            ),
            rule(
                "some_paid_orders",
                RuleForm::CrossRecord {
                    holds: binary(BinaryOp::GreaterOrEqual, count_where("Order"), number(0)),
                },
            ),
            rule(
                "summed_totals",
                RuleForm::Step {
                    record: name("Order"),
                    holds: binary(BinaryOp::GreaterOrEqual, sum_of_field("Order", "total"), number(0)),
                },
            ),
            rule(
                "few_notes",
                RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: binary(
                        BinaryOp::LessOrEqual,
                        Expr::Unary(UnaryOp::Length, Box::new(this_field("Order", "notes"))),
                        number(100),
                    ),
                },
            ),
        ],
        timers: vec![
            Timer {
                name: name("reminder"),
                record: name("Order"),
                when: TimerWhen::Wait {
                    after: Expr::Literal(Value::Milliseconds(Int::from_i128(1_000))),
                },
                fires: name("Remind"),
            },
            Timer {
                name: name("nightly"),
                record: name("Order"),
                when: TimerWhen::Cron {
                    schedule: "0 2 * * *".to_string().into(),
                    zone: "UTC".to_string().into(),
                },
                fires: name("Remind"),
            },
        ],
        imports: vec![Import {
            alias: name("billing"),
            app_id: OpaqueId::new("app-1".to_string()),
            contract: PinnedContract {
                inputs: vec![PublishedInput {
                    action: name("Invoice"),
                    keys: vec![PublishedKey {
                        name: name("amount"),
                        ty: Type::Int,
                        personal: false,
                    }],
                }],
            },
        }],
        integrations: vec![
            Integration::Route(signed_route("hook", "/hooks/pay", "Order", "Pay")),
            Integration::Route(signed_route("closing_hook", "/hooks/close", "Order", "Close")),
            Integration::KeyHandle(KeyHandle {
                name: name("hook_key"),
            }),
            destination("payments", Reach::Endpoint(endpoint())),
            Integration::Destination(Destination {
                honours_keys: false,
                keeps_keys_for: None,
                at_most_once: true,
                ..stated_destination("mailer", Reach::Endpoint(endpoint()))
            }),
            destination(
                "model",
                Reach::Endpoint(Endpoint {
                    streamed: Some(StreamDecoder::TextDeltasInServerSentEvents),
                    ..endpoint()
                }),
            ),
            destination(
                "calendar",
                Reach::ConnectionService {
                    service: name("executor"),
                    tool: name("send_invite"),
                },
            ),
            Integration::Mark(WireHint::KeepsTextForm {
                record: name("Order"),
                field: name("ledger_number"),
            }),
            Integration::Mark(WireHint::ShortLivedReply {
                of: name("mailer"),
                mark: ShortLived {
                    destroyed_by: Some(name("Close")),
                    expires_after: None,
                },
            }),
            Integration::Mark(WireHint::ShortLivedReply {
                of: name("score"),
                mark: ShortLived {
                    destroyed_by: None,
                    expires_after: Some(Milliseconds(60_000)),
                },
            }),
        ],
        module_contracts: vec![
            ModuleContract {
                name: name("score"),
                source_hash: vec![1, 2, 3],
                form: ModuleForm::Pure,
                input: Type::Int,
                answer: Type::Int,
                constraints: vec![Constraint {
                    answer: name("answer"),
                    holds: binary(BinaryOp::GreaterOrEqual, Expr::Bound(name("answer")), number(0)),
                    must_never_fail: false,
                }],
            },
            ModuleContract {
                name: name("charge"),
                source_hash: vec![4, 5, 6],
                form: ModuleForm::Calling {
                    destinations: vec![name("payments")],
                },
                input: Type::Int,
                answer: Type::Int,
                constraints: Vec::new(),
            },
            ModuleContract {
                name: name("paid_verify"),
                source_hash: vec![7, 8, 9],
                form: ModuleForm::Verifying,
                input: verifying_input(),
                answer: verifying_answer(),
                constraints: Vec::new(),
            },
        ],
        converters: vec![Converter {
            record: name("Order"),
            from_version: vec![7],
            fields: [(name("total"), this_field("Order", "amount_in_the_old_version"))].into(),
        }],
        policy: Policy {
            groups: vec![name("staff")],
            roles: vec![name("admin")],
            statements: vec![
                Statement {
                    decision: Decision::Permit,
                    who: Who::Group(GroupRef(name("staff"))),
                    what: What::Moves {
                        record: RecordRef(name("Order")),
                        actions: vec![ActionRef(name("Pay")), ActionRef(name("Close"))],
                    },
                    condition: Some(Expr::CausedBy(Cause::Request)),
                },
                Statement {
                    decision: Decision::Permit,
                    who: Who::Role(RoleRef(name("admin"))),
                    what: What::Reads {
                        record: RecordRef(name("Order")),
                        fields: ReadFields::All,
                    },
                    condition: None,
                },
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Person),
                    what: What::Reads {
                        record: RecordRef(name("Order")),
                        fields: ReadFields::Only(vec![name("total")]),
                    },
                    condition: Some(binary(
                        BinaryOp::Equal,
                        Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))),
                        this_field("Order", "owner"),
                    )),
                },
                Statement {
                    decision: Decision::Permit,
                    who: Who::ImportedApp(name("billing")),
                    what: What::Moves {
                        record: RecordRef(name("Customer")),
                        actions: vec![ActionRef(name("Greet"))],
                    },
                    condition: None,
                },
            ],
        },
        limits: vec![
            BundleLimit::ModuleFuel {
                module: name("score"),
                fuel: Count(1_000),
            },
            BundleLimit::ModuleMemory {
                module: name("score"),
                memory: Bytes(1_000),
            },
            BundleLimit::ModuleCalls {
                module: name("charge"),
                calls: Count(3),
            },
            BundleLimit::ChainBound { follow_ons: Count(10) },
            BundleLimit::BlobSize {
                record: name("Attachment"),
                field: name("file"),
                size: Bytes(1_000),
            },
        ],
    }
}

fn the_record<'a>(app: &'a mut App, record_name: &str) -> &'a mut Record {
    let wanted = name(record_name);
    app.records
        .iter_mut()
        .find(|record| record.name == wanted)
        .expect("the fixture declares this record")
}

fn the_field<'a>(app: &'a mut App, record_name: &str, field_name: &str) -> &'a mut Field {
    let wanted = name(field_name);
    the_record(app, record_name)
        .fields
        .iter_mut()
        .find(|field| field.name == wanted)
        .expect("the fixture declares this field")
}

fn the_action<'a>(app: &'a mut App, action_name: &str) -> &'a mut Action {
    let wanted = name(action_name);
    app.actions
        .iter_mut()
        .find(|action| action.name == wanted)
        .expect("the fixture declares this action")
}

fn the_rule<'a>(app: &'a mut App, rule_name: &str) -> &'a mut Rule {
    let wanted = name(rule_name);
    app.rules
        .iter_mut()
        .find(|rule| rule.name == wanted)
        .expect("the fixture declares this rule")
}

/// The fixture's first route, which is its first integration.
fn the_route(app: &mut App) -> &mut Route {
    match &mut app.integrations[0] {
        Integration::Route(route) => route,
        _ => unreachable!("the fixture's first integration is a route"),
    }
}

fn the_destination<'a>(app: &'a mut App, destination_name: &str) -> &'a mut Destination {
    let wanted = name(destination_name);
    app.integrations
        .iter_mut()
        .find_map(|integration| match integration {
            Integration::Destination(destination) if destination.name == wanted => Some(destination),
            _ => None,
        })
        .expect("the fixture declares this destination")
}

fn the_endpoint<'a>(app: &'a mut App, destination_name: &str) -> &'a mut Endpoint {
    match &mut the_destination(app, destination_name).reach {
        Reach::Endpoint(endpoint) => endpoint,
        Reach::ConnectionService { .. } => unreachable!("the fixture's destination has an endpoint"),
    }
}

/// This reply's mark, and no other, is the one given.
fn mark_reply(app: &mut App, of: &str, mark: ShortLived) {
    let wanted = name(of);
    app.integrations.retain(
        |integration| !matches!(integration, Integration::Mark(WireHint::ShortLivedReply { of: marked, .. }) if *marked == wanted),
    );
    app.integrations.push(Integration::Mark(WireHint::ShortLivedReply { of: wanted, mark }));
}

fn the_contract<'a>(app: &'a mut App, contract_name: &str) -> &'a mut ModuleContract {
    let wanted = name(contract_name);
    app.module_contracts
        .iter_mut()
        .find(|contract| contract.name == wanted)
        .expect("the fixture declares this contract")
}

fn nested_not(levels: usize) -> Expr {
    let mut expr = Expr::Literal(Value::Bool(true));
    for _ in 0..levels {
        expr = Expr::Unary(UnaryOp::Not, Box::new(expr));
    }
    expr
}

fn levels_past_the_limit() -> usize {
    usize::try_from(RECURSION.value().0).expect("the limit fits") + 2
}

fn too_deep() -> LimitReached {
    let limit = RECURSION.value().0;
    LimitReached {
        resource: RECURSION.resource(),
        unit: Unit::Levels,
        limit,
        amount: limit + 1,
        reason: RECURSION.reason(),
    }
}

fn close_follows(app: &mut App, follow_on: FollowOn) {
    the_action(app, "Close").follow_ons.push(follow_on);
}

fn granting(what: Grantable) -> FollowOn {
    FollowOn::Grant(Box::new(GrantChange {
        gives: true,
        holder: this_field("Order", "owner"),
        what,
        scope: None,
        expiry: None,
        budget: None,
        paths: OutcomePaths::default(),
    }))
}

fn intent_to(action_name: &str, input: BTreeMap<Name, Expr>) -> FollowOn {
    FollowOn::Intent {
        action: name(action_name),
        on: Target::This,
        input: input.into(),
    }
}

fn arming(timer: Name, input: BTreeMap<Name, Expr>) -> FollowOn {
    FollowOn::ArmTimer { timer, input: input.into() }
}

/// A new timer of the Order's actor that fires this action, and its name.
fn app_timer(app: &mut App, fires: &str) -> Name {
    let timer = name("later");
    app.timers.push(Timer {
        name: timer.clone(),
        record: name("Order"),
        when: TimerWhen::Cron {
            schedule: "0 2 * * *".to_string().into(),
            zone: "UTC".to_string().into(),
        },
        fires: name(fires),
    });
    timer
}

fn format_call() -> Expr {
    Expr::Format {
        template: "{}".to_string().into(),
        values: Vec::new(),
    }
}

/// Makes the first rule read one field of one record type.
fn rule_reads(app: &mut App, record_name: &str, field_name: &str) {
    the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
        record: name(record_name),
        holds: this_field(record_name, field_name),
    };
}

// ---- the proof-method table ----

/// SPEC's table, kind by kind (S-IR-04).
fn proof_methods(broken: &mut Vec<String>) {
    let table = [
        (Kind::Record, "LoaderKindAndMarkChecks"),
        (Kind::Action, "StepObligationsVacuityWitnessAndTemplate"),
        (Kind::Rule, "ExploreThenCheckedProof"),
        (Kind::Timer, "SeparateLaterMove"),
        (Kind::Message, "SeparateLaterMoveAsIntegration"),
        (Kind::Integration, "LoaderMarkChecksWithOutcomesAsInputs"),
        (Kind::ModuleContract, "VerusAgainstGeneratedSpecification"),
        (Kind::Converter, "ObligationOverOldAndNewIrAndStepRun"),
        (Kind::Policy, "CedarDifferentialAndRaisingProof"),
        (Kind::PrincipalAndCause, "StepTypesOnlyTheKernelBuilds"),
    ];
    let listed: BTreeSet<Kind> = KINDS.into_iter().collect();
    if listed.len() != table.len() || KINDS.len() != table.len() {
        broken.push(format!(
            "KINDS lists {} kinds, and SPEC has {}",
            KINDS.len(),
            table.len()
        ));
    }
    for (kind, method) in table {
        if !listed.contains(&kind) {
            broken.push(format!("KINDS leaves out {kind:?}, so the loader never reads it"));
        }
        let stated = format!("{:?}", kind.proof_method());
        if stated != method {
            broken.push(format!(
                "{kind:?} states the proof method {stated}, and SPEC gives {method}"
            ));
        }
    }
}

// ---- the loader ----

fn whole_app_loads(broken: &mut Vec<String>) {
    let app = whole_app();
    if let Err(refusal) = check_app(&app, &CEILINGS) {
        broken.push(format!("a whole, sound app was refused: {refusal:?}"));
    }
    let wanted: Vec<Name> = vec![name("Closed")];
    let order = app.record(&name("Order")).expect("the fixture declares Order");
    if app.final_statuses(order).into_iter().cloned().collect::<Vec<_>>() != wanted {
        broken.push("Closed is the one status no action leaves, and the IR says otherwise".to_string());
    }
    if !destination_of(&app, "mailer").may_repeat() || destination_of(&app, "payments").may_repeat() {
        broken.push("\"may repeat\" must be exactly the destinations that do not honour keys".to_string());
    }
    // Two types may share a status's name, and each leaves its own: what another type's action leaves
    // says nothing of this one.
    let mut sharing = app.clone();
    sharing
        .records
        .push(record("Ticket", &["Closed", "Done"], vec![field("note", Type::Text)]));
    sharing
        .actions
        .push(action("OpenTicket", "Ticket", Sources::Absent, Vec::new()));
    the_action(&mut sharing, "OpenTicket").effects = vec![
        set("status", status("Closed")),
        set("note", Expr::Literal(Value::Text(String::new().into()))),
    ];
    let mut reopen = action("Reopen", "Ticket", from(&["Closed"]), Vec::new());
    reopen.effects = vec![set("status", status("Done"))];
    sharing.actions.push(reopen);
    if let Err(refusal) = check_app(&sharing, &CEILINGS) {
        broken.push(format!("two types that share a status's name were refused: {refusal:?}"));
    }
    let finals = |type_name: &str| -> Vec<Name> {
        let declared = sharing.record(&name(type_name)).expect("the fixture declares this type");
        sharing.final_statuses(declared).into_iter().cloned().collect()
    };
    if finals("Order") != vec![name("Closed")] || finals("Ticket") != vec![name("Done")] {
        broken.push(format!(
            "a final status is one its own type's actions do not leave, and Order has {:?} and Ticket {:?}",
            finals("Order"),
            finals("Ticket")
        ));
    }
    // An entity group goes up as far as it goes, and no further.
    for (type_name, root) in [
        ("Part", "Order"),
        ("Item", "Order"),
        ("Attachment", "Order"),
        ("Order", "Order"),
        ("Customer", "Customer"),
    ] {
        let wanted = name(type_name);
        if *app.group_root(&wanted) != name(root) {
            broken.push(format!("{type_name}'s group has its top at {:?}, not {root}", app.group_root(&wanted)));
        }
    }
    if !app.same_group(&name("Part"), &name("Attachment")) || app.same_group(&name("Part"), &name("Customer")) {
        broken.push("two types are in one group exactly when their tops are the same".to_string());
    }
}

fn destination_of<'a>(app: &'a App, destination_name: &str) -> &'a Destination {
    match app.integration(&name(destination_name)) {
        Some(Integration::Destination(destination)) => destination,
        _ => unreachable!("the fixture declares this destination"),
    }
}

/// One way to break the whole app, and the refusal it must get.
struct Break {
    what: &'static str,
    change: fn(&mut App),
    kind: Kind,
    problem: Problem,
}

fn breaks() -> Vec<Break> {
    let mut all = record_breaks();
    all.extend(action_breaks());
    all.extend(rule_breaks());
    all.extend(other_kind_breaks());
    all
}

fn record_breaks() -> Vec<Break> {
    vec![
        Break {
            what: "two record types with one name",
            change: |app| {
                let again = app.records[0].clone();
                app.records.push(again);
            },
            kind: Kind::Record,
            problem: Problem::Repeated(name("Order")),
        },
        Break {
            what: "two fields with one name",
            change: |app| the_record(app, "Order").fields.push(field("total", Type::Int)),
            kind: Kind::Record,
            problem: Problem::Repeated(name("total")),
        },
        Break {
            what: "a field that takes the created time's name",
            change: |app| {
                the_record(app, "Order").fields.push(Field {
                    initial: Some(int(0)),
                    ..field("created", Type::Int)
                });
            },
            kind: Kind::Record,
            problem: Problem::FieldTakesStampName(name("created")),
        },
        Break {
            what: "a field that takes the updated time's name",
            change: |app| {
                the_record(app, "Order").fields.push(Field {
                    initial: Some(int(0)),
                    ..field("updated", Type::Int)
                });
            },
            kind: Kind::Record,
            problem: Problem::FieldTakesStampName(name("updated")),
        },
        Break {
            what: "a status mark naming no field",
            change: |app| the_record(app, "Order").status = name("state"),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("state")),
        },
        Break {
            what: "a status field that is no sum",
            change: |app| the_record(app, "Order").status = name("total"),
            kind: Kind::Record,
            problem: Problem::StatusNotPayloadFree(name("total")),
        },
        Break {
            what: "a status variant with a payload",
            change: |app| {
                let mut variants: BTreeMap<Name, Option<Type>> = BTreeMap::new();
                variants.insert(name("Open"), Some(Type::Int));
                the_field(app, "Order", "status").ty = Type::Sum(variants.into());
            },
            kind: Kind::Record,
            problem: Problem::StatusNotPayloadFree(name("status")),
        },
        Break {
            what: "a sum with no status at all",
            change: |app| the_field(app, "Order", "status").ty = Type::Sum(Default::default()),
            kind: Kind::Record,
            problem: Problem::StatusNotPayloadFree(name("status")),
        },
        Break {
            what: "a personal field whose owner is undeclared",
            change: |app| the_field(app, "Order", "email").personal_to = Some(name("nobody")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("nobody")),
        },
        Break {
            what: "a personal field whose owner is not a user field",
            change: |app| the_field(app, "Order", "email").personal_to = Some(name("code")),
            kind: Kind::Record,
            problem: Problem::PersonalOwnerNotAUser(name("code")),
        },
        Break {
            what: "a reference to an undeclared record type",
            change: |app| the_field(app, "Order", "customer").ty = Type::Id(name("Ghost")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a reference inside a list to an undeclared record type",
            change: |app| {
                the_field(app, "Order", "customer").ty = Type::List(Box::new(Type::Id(name("Ghost"))));
            },
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a foreign id under no import",
            change: |app| the_field(app, "Order", "customer").ty = Type::ForeignId(name("nowhere")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("nowhere")),
        },
        Break {
            what: "a list's element owners that name no field",
            change: |app| the_field(app, "Order", "notes").elements_owned_by = Some(name("nobody")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("nobody")),
        },
        Break {
            what: "a list's element owners that are no list of users",
            change: |app| the_field(app, "Order", "notes").elements_owned_by = Some(name("owner")),
            kind: Kind::Record,
            problem: Problem::ElementOwnersNotListsOfUsers(name("owner")),
        },
        Break {
            what: "element owners on a field that is no list",
            change: |app| the_field(app, "Order", "email").elements_owned_by = Some(name("note_owners")),
            kind: Kind::Record,
            problem: Problem::ElementOwnersNotListsOfUsers(name("note_owners")),
        },
        Break {
            what: "a third party's value that nothing can destroy",
            change: |app| {
                the_field(app, "Order", "guest_phone").third_party = Some(ThirdParty {
                    owner: None,
                    destroyed_by: None,
                });
            },
            kind: Kind::Record,
            problem: Problem::NothingDestroysItsKey(name("guest_phone")),
        },
        Break {
            what: "a third party's value whose owner is undeclared",
            change: |app| {
                the_field(app, "Order", "guest_phone").third_party = Some(ThirdParty {
                    owner: Some(name("nobody")),
                    destroyed_by: None,
                });
            },
            kind: Kind::Record,
            problem: Problem::Undeclared(name("nobody")),
        },
        Break {
            what: "a third party's value whose owner is not a user field",
            change: |app| {
                the_field(app, "Order", "guest_phone").third_party = Some(ThirdParty {
                    owner: Some(name("code")),
                    destroyed_by: None,
                });
            },
            kind: Kind::Record,
            problem: Problem::PersonalOwnerNotAUser(name("code")),
        },
        Break {
            what: "a third party's value destroyed by an undeclared move",
            change: |app| {
                the_field(app, "Order", "guest_phone").third_party = Some(ThirdParty {
                    owner: None,
                    destroyed_by: Some(name("Ghost")),
                });
            },
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a short-lived value that nothing can destroy",
            change: |app| {
                the_field(app, "Order", "access_code").short_lived = Some(ShortLived {
                    destroyed_by: None,
                    expires_after: None,
                });
            },
            kind: Kind::Record,
            problem: Problem::NothingDestroysItsKey(name("access_code")),
        },
        Break {
            what: "a short-lived value destroyed by another record's move",
            change: |app| {
                the_field(app, "Order", "access_code").short_lived = Some(ShortLived {
                    destroyed_by: Some(name("Greet")),
                    expires_after: None,
                });
            },
            kind: Kind::Record,
            problem: Problem::ActionOfAnotherRecord(name("Greet")),
        },
        Break {
            what: "a field with a blank sentence",
            change: |app| the_field(app, "Order", "notes").sentence = Some(sentence(" ")),
            kind: Kind::Record,
            problem: Problem::NoSentence,
        },
        Break {
            what: "a sentence on an undeclared status",
            change: |app| {
                the_record(app, "Order")
                    .status_sentences
                    .insert(name("Lost"), sentence("It is gone."));
            },
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Lost")),
        },
        Break {
            what: "a status with a blank sentence",
            change: |app| {
                the_record(app, "Order")
                    .status_sentences
                    .insert(name("Open"), sentence(""));
            },
            kind: Kind::Record,
            problem: Problem::NoSentence,
        },
        Break {
            what: "an initial value of another type",
            change: |app| the_field(app, "Order", "summary").initial = Some(int(1)),
            kind: Kind::Record,
            problem: Problem::InitialNotOfItsType(name("summary")),
        },
        Break {
            what: "a superstate of an undeclared status",
            change: |app| the_record(app, "Order").superstates[0].statuses.push(name("Lost")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Lost")),
        },
        Break {
            what: "an alternate id with no field",
            change: |app| the_record(app, "Order").alternate_ids[0].fields.clear(),
            kind: Kind::Record,
            problem: Problem::EmptyAlternateId(name("by_code")),
        },
        Break {
            what: "an alternate id on an undeclared field",
            change: |app| the_record(app, "Order").alternate_ids[0].fields.push(name("nope")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("nope")),
        },
        Break {
            what: "a child of an undeclared parent",
            change: |app| the_record(app, "Item").parent = Some(name("Ghost")),
            kind: Kind::Record,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a type that owns itself",
            change: |app| the_record(app, "Order").parent = Some(name("Order")),
            kind: Kind::Record,
            problem: Problem::OwnershipCycle(name("Order")),
        },
        Break {
            what: "two types that own each other",
            change: |app| the_record(app, "Order").parent = Some(name("Item")),
            kind: Kind::Record,
            problem: Problem::OwnershipCycle(name("Order")),
        },
        Break {
            what: "two superstates with one name",
            change: |app| {
                let again = the_record(app, "Order").superstates[0].clone();
                the_record(app, "Order").superstates.push(again);
            },
            kind: Kind::Record,
            problem: Problem::Repeated(name("Live")),
        },
        Break {
            what: "two alternate ids with one name",
            change: |app| {
                let again = the_record(app, "Order").alternate_ids[0].clone();
                the_record(app, "Order").alternate_ids.push(again);
            },
            kind: Kind::Record,
            problem: Problem::Repeated(name("by_code")),
        },
        Break {
            what: "a personal field whose type has no erased value",
            change: |app| the_field(app, "Order", "email").ty = Type::Text,
            kind: Kind::Record,
            problem: Problem::PersonalFieldCannotBeErased(name("email")),
        },
        Break {
            what: "a personal field whose erased value holds something",
            change: |app| {
                the_field(app, "Order", "email").ty = Type::Sum([(name(ERASED_VALUE), Some(Type::Text))].into());
            },
            kind: Kind::Record,
            problem: Problem::PersonalFieldCannotBeErased(name("email")),
        },
        Break {
            what: "a personal field of the library's optional type, which is no erased value",
            change: |app| {
                the_field(app, "Order", "email").ty =
                    Type::Sum([(name("None"), None), (name("Some"), Some(Type::Text))].into());
            },
            kind: Kind::Record,
            problem: Problem::PersonalFieldCannotBeErased(name("email")),
        },
        Break {
            what: "a size budget on a field that holds no blob",
            change: |app| {
                app.limits.push(BundleLimit::BlobSize {
                    record: name("Order"),
                    field: name("total"),
                    size: Bytes(1),
                });
            },
            kind: Kind::Record,
            problem: Problem::SizeBudgetOnNonBlob(name("total")),
        },
        Break {
            what: "a blob's size budget past what an object store takes in one PUT, which no upload could be stored at",
            change: |app| {
                for limit in &mut app.limits {
                    if let BundleLimit::BlobSize { size, .. } = limit {
                        *size = Bytes(BLOB_SIZE_CEILING.value().0.saturating_add(1));
                    }
                }
            },
            kind: Kind::Record,
            problem: Problem::SizeBudgetPastOnePut(name("file")),
        },
    ]
}

fn action_breaks() -> Vec<Break> {
    vec![
        Break {
            what: "two actions with one name",
            change: |app| {
                let again = app.actions[0].clone();
                app.actions.push(again);
            },
            kind: Kind::Action,
            problem: Problem::Repeated(name("OpenOrder")),
        },
        Break {
            what: "an action on an undeclared record type",
            change: |app| the_action(app, "Remind").record = name("Ghost"),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a source status its record does not declare",
            change: |app| the_action(app, "Pay").sources = from(&["Lost"]),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("Lost")),
        },
        Break {
            what: "an action on an existing record with no source status",
            change: |app| the_action(app, "Pay").sources = Sources::Statuses(Vec::new()),
            kind: Kind::Action,
            problem: Problem::NoSourceStatus,
        },
        Break {
            what: "an opening action on a type with a field that has no initial value",
            change: |app| the_action(app, "Pay").sources = Sources::Opening(vec![name("Open")]),
            kind: Kind::Action,
            problem: Problem::OpeningWithNoBlankValue(name("status")),
        },
        Break {
            what: "an import action that carries no time it entered its status",
            change: |app| {
                let open = the_action(app, "OpenOrder");
                open.sources = Sources::Imported;
                open.input.keys.extend(["first_at", "last_at"].map(|time| caller_key(time, Type::Time)));
            },
            kind: Kind::Action,
            problem: Problem::ImportWithoutTime(name("entered_at")),
        },
        Break {
            what: "a second import action on one record type",
            change: |app| {
                let open = the_action(app, "OpenOrder");
                open.sources = Sources::Imported;
                open.input.keys.extend(["first_at", "last_at", "entered_at"].map(|time| caller_key(time, Type::Time)));
                let mut again = open.clone();
                again.name = name("OpenOrderAgain");
                app.actions.push(again);
            },
            kind: Kind::Action,
            problem: Problem::TwoImportActions(name("Order")),
        },
        Break {
            what: "an opening action with no source status",
            change: |app| the_action(app, "Pay").sources = Sources::Opening(Vec::new()),
            kind: Kind::Action,
            problem: Problem::NoSourceStatus,
        },
        Break {
            what: "a schema that declares one key twice",
            change: |app| the_action(app, "Pay").input.keys.push(caller_key("amount", Type::Int)),
            kind: Kind::Action,
            problem: Problem::Repeated(name("amount")),
        },
        Break {
            what: "a key whose type names an undeclared record",
            change: |app| {
                the_action(app, "Remind").input.keys.push(server_key(
                    "ghost",
                    Type::Id(name("Ghost")),
                    ServerSource::StoredBytes,
                ));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a key a caller gives that holds a blob's hash and size",
            change: |app| {
                the_action(app, "AddItem")
                    .input
                    .keys
                    .push(caller_key("upload", Type::Blob));
            },
            kind: Kind::Action,
            problem: Problem::CallerKeyHoldsServerValue(name("upload")),
        },
        Break {
            what: "a key a caller gives that holds a principal, deep in a record",
            change: |app| {
                let shape = [(name("who"), Type::List(Box::new(Type::Principal)))].into();
                the_action(app, "AddItem")
                    .input
                    .keys
                    .push(caller_key("claim", Type::Record(shape)));
            },
            kind: Kind::Action,
            problem: Problem::CallerKeyHoldsServerValue(name("claim")),
        },
        Break {
            what: "a key a caller gives with a server-derived field's name",
            change: |app| {
                the_action(app, "AddItem")
                    .input
                    .keys
                    .push(caller_key("owner", Type::User))
            },
            kind: Kind::Action,
            problem: Problem::CallerKeyNamesServerField(name("owner")),
        },
        Break {
            what: "the commit's time as a key of another type",
            change: |app| {
                the_action(app, "Remind")
                    .input
                    .keys
                    .push(server_key("at", Type::Int, ServerSource::CommitTime));
            },
            kind: Kind::Action,
            problem: Problem::ServerSourceNotOfItsType(name("at")),
        },
        Break {
            what: "the principal as a key of another type",
            change: |app| {
                the_action(app, "Remind")
                    .input
                    .keys
                    .push(server_key("who", Type::Text, ServerSource::Principal));
            },
            kind: Kind::Action,
            problem: Problem::ServerSourceNotOfItsType(name("who")),
        },
        Break {
            what: "a spec-given key whose value is of another type",
            change: |app| {
                the_action(app, "Remind")
                    .input
                    .keys
                    .push(server_key("rate", Type::Text, ServerSource::Spec(int(5))));
            },
            kind: Kind::Action,
            problem: Problem::ServerSourceNotOfItsType(name("rate")),
        },
        Break {
            what: "one person's id from a key of another type",
            change: |app| {
                the_action(app, "Remind")
                    .input
                    .keys
                    .push(server_key("for_whom", Type::Text, ServerSource::ActingFor));
            },
            kind: Kind::Action,
            problem: Problem::ServerSourceNotOfItsType(name("for_whom")),
        },
        Break {
            what: "stored bytes as a key of another type",
            change: |app| {
                the_action(app, "Remind")
                    .input
                    .keys
                    .push(server_key("stored", Type::Text, ServerSource::StoredBytes));
            },
            kind: Kind::Action,
            problem: Problem::ServerSourceNotOfItsType(name("stored")),
        },
        Break {
            what: "one source status twice",
            change: |app| the_action(app, "Pay").sources = from(&["Open", "Open"]),
            kind: Kind::Action,
            problem: Problem::Repeated(name("Open")),
        },
        Break {
            what: "a cron's next time of an undeclared timer",
            change: |app| {
                the_action(app, "Pay").guard[0].condition = Expr::CronNext {
                    timer: name("ghost"),
                    after: Box::new(Expr::Context(Context::Now)),
                };
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a spawn of a child of another entity group",
            change: |app| {
                let tag = Record {
                    parent: Some(name("Customer")),
                    ..record("Tag", &["Worn"], Vec::new())
                };
                app.records.push(tag);
                let Effect::Spawn { record, fields, .. } = &mut the_action(app, "AddItem").effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                *record = name("Tag");
                *fields = [(name("status"), status("Worn"))].into();
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Tag")),
        },
        Break {
            what: "a grant of an undeclared role",
            change: |app| close_follows(app, granting(Grantable::Role(RoleRef(name("ghost"))))),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a grant of a key's use by an undeclared module",
            change: |app| {
                let what = Grantable::KeyUse {
                    module: name("ghost"),
                    destination: name("payments"),
                };
                close_follows(app, granting(what));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a grant of a key's use for an undeclared destination",
            change: |app| {
                let what = Grantable::KeyUse {
                    module: name("score"),
                    destination: name("anywhere"),
                };
                close_follows(app, granting(what));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("anywhere")),
        },
        Break {
            what: "a grant of a key's use for what is no destination",
            change: |app| {
                let what = Grantable::KeyUse {
                    module: name("score"),
                    destination: name("hook_key"),
                };
                close_follows(app, granting(what));
            },
            kind: Kind::Action,
            problem: Problem::WrongIntegrationKind(name("hook_key")),
        },
        Break {
            what: "an action with a blank sentence",
            change: |app| the_action(app, "Pay").sentence = Some(sentence(" ")),
            kind: Kind::Action,
            problem: Problem::NoSentence,
        },
        Break {
            what: "a guard with no sentence",
            change: |app| the_action(app, "Pay").guard[0].sentence = sentence("  "),
            kind: Kind::Action,
            problem: Problem::NoSentence,
        },
        Break {
            what: "a guard that reads another actor's table",
            change: |app| the_action(app, "Pay").guard[0].condition = Expr::Table(name("Customer")),
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
        Break {
            what: "an effect that reads another actor's table",
            change: |app| {
                the_action(app, "Pay")
                    .effects
                    .push(set("total", Expr::Table(name("Customer"))))
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
        Break {
            what: "a guard that reads an undeclared table",
            change: |app| the_action(app, "Pay").guard[0].condition = Expr::Table(name("Ghost")),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "an effect that reads the records after the move, as a sequential order would",
            change: |app| {
                the_action(app, "Pay")
                    .effects
                    .push(set("total", Expr::NextTable(name("Order"))))
            },
            kind: Kind::Action,
            problem: Problem::NextStateOutsideAStepRule(name("Order")),
        },
        Break {
            what: "a guard that reads the records after the move",
            change: |app| the_action(app, "Pay").guard[0].condition = Expr::NextTable(name("Order")),
            kind: Kind::Action,
            problem: Problem::NextStateOutsideAStepRule(name("Order")),
        },
        Break {
            what: "a first move that reads the record it creates",
            change: |app| the_action(app, "OpenOrder").guard[0].condition = this_field("Order", "total"),
            kind: Kind::Action,
            problem: Problem::NoRecordHere,
        },
        Break {
            what: "a guard that reads an undeclared key",
            change: |app| the_action(app, "Pay").guard[0].condition = input("surprise"),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("surprise")),
        },
        Break {
            what: "a guard that reads an undeclared field",
            change: |app| the_action(app, "Pay").guard[0].condition = this_field("Order", "surprise"),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("surprise")),
        },
        Break {
            what: "a name no binder holds",
            change: |app| the_action(app, "Pay").guard[0].condition = Expr::Bound(name("loose")),
            kind: Kind::Action,
            problem: Problem::Unbound(name("loose")),
        },
        Break {
            what: "a guard nested past the limit",
            change: |app| the_action(app, "Pay").guard[0].condition = nested_not(levels_past_the_limit()),
            kind: Kind::Action,
            problem: Problem::Limit(too_deep()),
        },
        Break {
            what: "an effect on an undeclared field",
            change: |app| the_action(app, "Pay").effects.push(set("surprise", number(1))),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("surprise")),
        },
        Break {
            what: "an effect on the created time, which no effect may set",
            change: |app| the_action(app, "Pay").effects.push(set("created", number(1))),
            kind: Kind::Action,
            problem: Problem::Undeclared(name("created")),
        },
        Break {
            what: "two effects on one field",
            change: |app| the_action(app, "Pay").effects.push(set("status", status("Closed"))),
            kind: Kind::Action,
            problem: Problem::Repeated(name("status")),
        },
        Break {
            what: "a server-derived field set from a key a caller gives",
            change: |app| {
                let action = the_action(app, "AddItem");
                action.input.keys.push(caller_key("new_owner", Type::User));
                action.effects.push(set("owner", input("new_owner")));
            },
            kind: Kind::Action,
            problem: Problem::ServerFieldFromCaller(name("owner")),
        },
        Break {
            what: "a server-derived field set from a field a caller's key reached",
            change: |app| {
                the_action(app, "Pay")
                    .effects
                    .push(set("owner", this_field("Order", "code")))
            },
            kind: Kind::Action,
            problem: Problem::ServerFieldFromCaller(name("owner")),
        },
        Break {
            what: "a server-derived field spawned from a key a caller gives",
            change: |app| {
                let action = the_action(app, "Attach");
                action.input.keys.push(caller_key("claimed", Type::Text));
                let Effect::Spawn { fields, .. } = &mut action.effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                fields.insert(name("file"), input("claimed"));
            },
            kind: Kind::Action,
            problem: Problem::ServerFieldFromCaller(name("file")),
        },
        Break {
            what: "a first move that leaves a field with no value",
            change: |app| {
                the_action(app, "OpenOrder")
                    .effects
                    .retain(|effect| !matches!(effect, Effect::Set { field, .. } if *field == name("code")));
            },
            kind: Kind::Action,
            problem: Problem::FieldLeftUnset(name("code")),
        },
        Break {
            what: "a spawn that leaves a field with no value",
            change: |app| {
                let Effect::Spawn { fields, .. } = &mut the_action(app, "AddItem").effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                fields.remove(&name("quantity"));
            },
            kind: Kind::Action,
            problem: Problem::FieldLeftUnset(name("quantity")),
        },
        Break {
            what: "a spawn under an id that names another record as its parent",
            change: |app| {
                let Effect::Spawn { id, .. } = &mut the_action(app, "AddItem").effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                *id = binary(BinaryOp::ChildId, id.clone(), input("part"));
            },
            kind: Kind::Action,
            problem: Problem::SpawnsNonChild(name("Item")),
        },
        Break {
            what: "a spawn of its group's grandchild type, under its own id",
            change: |app| {
                let fit = the_action(app, "FitPart").effects.clone();
                the_action(app, "AddPart").effects = fit;
            },
            kind: Kind::Action,
            problem: Problem::SpawnsNonChild(name("Part")),
        },
        Break {
            what: "a spawn of a type outside the entity group",
            change: |app| {
                let Effect::Spawn { record, .. } = &mut the_action(app, "AddItem").effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                *record = name("Customer");
            },
            kind: Kind::Action,
            problem: Problem::SpawnsNonChild(name("Customer")),
        },
        Break {
            what: "an effect on a child of another entity group",
            change: |app| {
                let child = Target::Child {
                    record: name("Customer"),
                    id: input("part"),
                };
                let Effect::Set { on, .. } = &mut the_action(app, "ChangeItem").effects[0] else {
                    unreachable!("the fixture's effect sets a field")
                };
                *on = child;
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
        Break {
            what: "an intent to an action of another actor",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Intent {
                    action: name("Greet"),
                    on: Target::This,
                    input: [(name("note"), number(1))].into(),
                });
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Greet")),
        },
        Break {
            what: "an intent on one record to an action of another type",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Intent {
                    action: name("Remind"),
                    on: Target::Child {
                        record: name("Item"),
                        id: number(1),
                    },
                    input: Default::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::ActionOfAnotherRecord(name("Remind")),
        },
        Break {
            what: "a message that gives a key its target does not declare",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: this_field("Order", "customer"),
                    input: [(name("note"), number(1)), (name("extra"), number(1))].into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("extra")),
        },
        Break {
            what: "a message that gives a server-derived key",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Order"),
                    action: name("Attach"),
                    to: this_field("Order", "customer"),
                    input: [(name("file"), number(1))].into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::FollowOnGivesServerKey(name("file")),
        },
        Break {
            what: "a message that leaves out a key its target needs",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: this_field("Order", "customer"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::FollowOnLeavesKeyOut(name("note")),
        },
        Break {
            what: "a message to an undeclared action",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Ghost"),
                    to: this_field("Order", "customer"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("Ghost")),
        },
        // Decision 164 (s): a move reads its own id in a make's id, and nowhere else. Decision 191 (j): a message's input
        // never holds it, since its receiver reads its sender.
        Break {
            what: "a message to the record the sender's own id names",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: Expr::OwnId,
                    input: [(name("note"), number(1))].into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::OwnIdOutsideAMakesId,
        },
        Break {
            what: "a message whose input holds the sender's own id",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: this_field("Order", "customer"),
                    input: [(
                        name("note"),
                        Expr::Format {
                            template: "{}".to_string().into(),
                            values: vec![Expr::OwnId],
                        },
                    )]
                    .into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::OwnIdOutsideAMakesId,
        },
        Break {
            what: "a guard that reads the move's own id",
            change: |app| {
                the_action(app, "Close").guard.push(Require {
                    condition: binary(BinaryOp::Equal, Expr::OwnId, this_field("Order", "customer")),
                    sentence: sentence("It is its own customer."),
                });
            },
            kind: Kind::Action,
            problem: Problem::OwnIdOutsideAMakesId,
        },
        // Decision 191 (j): only a move a message caused reads its sender, past the guard's link that says so.
        Break {
            what: "a move no message names that reads its sender",
            change: |app| {
                let close = the_action(app, "Close");
                close.guard.push(by_message());
                close.guard.push(reads_its_sender());
            },
            kind: Kind::Action,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "a message's receiver that reads its sender with no link saying a message caused it",
            change: |app| {
                let greet = the_action(app, "Greet");
                greet.published = false;
                greet.effects = vec![set("nick", sender_as_text())];
            },
            kind: Kind::Action,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "a message's receiver that reads its sender before the link saying a message caused it",
            change: |app| {
                let greet = the_action(app, "Greet");
                greet.published = false;
                greet.guard.push(reads_its_sender());
                greet.guard.push(by_message());
            },
            kind: Kind::Action,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "a published message's receiver that reads its sender, which another app may send",
            change: |app| {
                let greet = the_action(app, "Greet");
                greet.guard.push(by_message());
                greet.effects = vec![set("nick", sender_as_text())];
            },
            kind: Kind::Action,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "how a message ended, read as though a record sent it, by an action a message names too",
            change: |app| {
                // A message names Settled, so what refuses its sender is that it is a path: how a message ended runs as a
                // message, and no record sent it.
                the_action(app, "Greet").follow_ons.push(FollowOn::Message {
                    record: name("Order"),
                    action: name("Settled"),
                    to: Expr::Literal(Value::Id {
                        record: name("Order"),
                        id: OpaqueId::new("o1".to_string()),
                    }),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                });
                let settled = the_action(app, "Settled");
                settled.guard.push(by_message());
                settled.effects.push(set("summary", sender_as_text()));
            },
            kind: Kind::Action,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "a message's receiver that answers its sender by an action of another type",
            change: |app| {
                let greet = the_action(app, "Greet");
                greet.published = false;
                greet.guard.push(by_message());
                greet.follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: Expr::Sender,
                    input: [(name("note"), input("note"))].into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::AnswersItsSenderAsAnotherType(name("Greet")),
        },
        Break {
            what: "a message's receiver that answers its sender, held in a branch, by an action of another type",
            change: |app| {
                let greet = the_action(app, "Greet");
                greet.published = false;
                greet.guard.push(by_message());
                greet.follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: Expr::If {
                        condition: Box::new(Expr::Literal(Value::Bool(true))),
                        then: Box::new(Expr::Sender),
                        otherwise: Box::new(Expr::Sender),
                    },
                    input: [(name("note"), input("note"))].into(),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::AnswersItsSenderAsAnotherType(name("Greet")),
        },
        Break {
            what: "a make of the sender's own type under the sender's own id",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Make {
                    record: name("Order"),
                    id: Some(Expr::OwnId),
                    action: name("OpenOrder"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                    if_missing: true,
                });
            },
            kind: Kind::Action,
            problem: Problem::MakesItselfUnderItsOwnId(name("Order")),
        },
        // Decision 191 (p): a make's id is typed, the maker's own id as it is: not its text, and not an id a field holds.
        Break {
            what: "a make under the text of the sender's own id",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Make {
                    record: name("Order"),
                    id: Some(Expr::Format {
                        template: "{}".to_string().into(),
                        values: vec![Expr::OwnId],
                    }),
                    action: name("OpenOrder"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                    if_missing: true,
                });
            },
            kind: Kind::Action,
            problem: Problem::MadeIdNotOwnOrMinted(name("Order")),
        },
        Break {
            what: "a make of another type under an id a field holds",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Make {
                    record: name("Customer"),
                    id: Some(this_field("Order", "customer")),
                    action: name("Join"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                    if_missing: false,
                });
            },
            kind: Kind::Action,
            problem: Problem::MadeIdNotOwnOrMinted(name("Customer")),
        },
        Break {
            what: "a make under an id a field holds",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Make {
                    record: name("Order"),
                    id: Some(this_field("Order", "customer")),
                    action: name("OpenOrder"),
                    input: Default::default(),
                    paths: OutcomePaths::default(),
                    if_missing: false,
                });
            },
            kind: Kind::Action,
            problem: Problem::MadeIdNotOwnOrMinted(name("Order")),
        },
        Break {
            what: "an intent that gives a key its target does not declare",
            change: |app| {
                let input = [
                    (name("part"), number(1)),
                    (name("quantity"), number(1)),
                    (name("extra"), number(1)),
                ];
                close_follows(app, intent_to("AddItem", input.into()));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("extra")),
        },
        Break {
            what: "an intent that gives a server-derived key",
            change: |app| {
                let input = [(name("part"), number(1)), (name("file"), number(1))];
                close_follows(app, intent_to("Attach", input.into()));
            },
            kind: Kind::Action,
            problem: Problem::FollowOnGivesServerKey(name("file")),
        },
        Break {
            what: "an intent that leaves out a key its target needs",
            change: |app| close_follows(app, intent_to("AddItem", [(name("part"), number(1))].into())),
            kind: Kind::Action,
            problem: Problem::FollowOnLeavesKeyOut(name("quantity")),
        },
        Break {
            what: "arming a timer with a key its action does not declare",
            change: |app| {
                let input = [(name("extra"), number(1))].into();
                let timer = app_timer(app, "AddItem");
                close_follows(app, arming(timer, input));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("extra")),
        },
        Break {
            what: "arming a timer with a server-derived key",
            change: |app| {
                let input = [(name("part"), number(1)), (name("file"), number(1))];
                let timer = app_timer(app, "Attach");
                close_follows(app, arming(timer, input.into()));
            },
            kind: Kind::Action,
            problem: Problem::FollowOnGivesServerKey(name("file")),
        },
        Break {
            what: "arming a timer and leaving out a key its action needs",
            change: |app| {
                let input = [(name("part"), number(1))].into();
                let timer = app_timer(app, "AddItem");
                close_follows(app, arming(timer, input));
            },
            kind: Kind::Action,
            problem: Problem::FollowOnLeavesKeyOut(name("quantity")),
        },
        Break {
            what: "arming a timer of another actor",
            change: |app| {
                app.timers.push(Timer {
                    name: name("other"),
                    record: name("Customer"),
                    when: TimerWhen::Cron {
                        schedule: "0 2 * * *".to_string().into(),
                        zone: "UTC".to_string().into(),
                    },
                    fires: name("Greet"),
                });
                close_follows(app, arming(name("other"), BTreeMap::new()));
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("other")),
        },
        Break {
            what: "a server-derived child field set from a key a caller gives",
            change: |app| {
                let child = Target::Child {
                    record: name("Attachment"),
                    id: input("part"),
                };
                let Effect::Set { on, field, value } = &mut the_action(app, "ChangeItem").effects[0] else {
                    unreachable!("the fixture's effect sets a field")
                };
                *on = child;
                *field = name("file");
                *value = input("part");
            },
            kind: Kind::Action,
            problem: Problem::ServerFieldFromCaller(name("file")),
        },
        Break {
            what: "an outcome that goes on to another actor's action",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::OutsideCall {
                    destination: name("payments"),
                    request: number(1),
                    paths: OutcomePaths {
                        failed: Some(name("Greet")),
                        ..OutcomePaths::default()
                    },
                });
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Greet")),
        },
        Break {
            what: "a call to an undeclared destination",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::OutsideCall {
                    destination: name("anywhere"),
                    request: number(1),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("anywhere")),
        },
        Break {
            what: "a call to something that is no destination",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::OutsideCall {
                    destination: name("hook_key"),
                    request: number(1),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::WrongIntegrationKind(name("hook_key")),
        },
        Break {
            what: "a call of an undeclared module",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::ModuleCall {
                    module: name("ghost"),
                    input: number(1),
                    paths: ModulePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "arming an undeclared timer",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::ArmTimer {
                    timer: name("ghost"),
                    input: Default::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "cancelling an undeclared timer",
            change: |app| {
                the_action(app, "Close")
                    .follow_ons
                    .push(FollowOn::CancelTimer { timer: name("ghost") });
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a grant of an undeclared group",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::Grant(Box::new(GrantChange {
                    gives: true,
                    holder: this_field("Order", "owner"),
                    what: Grantable::Group(GroupRef(name("ghosts"))),
                    scope: None,
                    expiry: None,
                    budget: None,
                    paths: OutcomePaths::default(),
                })));
            },
            kind: Kind::Action,
            problem: Problem::Undeclared(name("ghosts")),
        },
        Break {
            what: "a follow-on input that reads another actor's table",
            change: |app| {
                the_action(app, "Close").follow_ons.push(FollowOn::OutsideCall {
                    destination: name("payments"),
                    request: Expr::Table(name("Customer")),
                    paths: OutcomePaths::default(),
                });
            },
            kind: Kind::Action,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
    ]
}

fn rule_breaks() -> Vec<Break> {
    vec![
        Break {
            what: "two rules with one name",
            change: |app| {
                let again = app.rules[0].clone();
                app.rules.push(again);
            },
            kind: Kind::Rule,
            problem: Problem::Repeated(name("total_not_below_zero")),
        },
        Break {
            what: "a single-record rule that reads a sender, which only a move a message caused has (decision 191 (j))",
            change: |app| {
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: binary(BinaryOp::Equal, Expr::Sender, Expr::This),
                };
            },
            kind: Kind::Rule,
            problem: Problem::SenderOutsideAMessage,
        },
        Break {
            what: "a rule with no sentence",
            change: |app| the_rule(app, "paid_closes").sentence = sentence(""),
            kind: Kind::Rule,
            problem: Problem::NoSentence,
        },
        Break {
            what: "a single-record rule that reads a table",
            change: |app| {
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: Expr::Table(name("Order")),
                };
            },
            kind: Kind::Rule,
            problem: Problem::OutsideItsActor(name("Order")),
        },
        Break {
            what: "a cross-record rule with no one record to read",
            change: |app| {
                the_rule(app, "totals_hold").form = RuleForm::CrossRecord {
                    holds: this_field("Order", "total"),
                };
            },
            kind: Kind::Rule,
            problem: Problem::NoRecordHere,
        },
        Break {
            what: "a step rule that reads another actor",
            change: |app| {
                the_rule(app, "items_stay").form = RuleForm::Step {
                    record: name("Order"),
                    holds: Expr::NextTable(name("Customer")),
                };
            },
            kind: Kind::Rule,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
        Break {
            what: "a safety rule that reads the records after a move",
            change: |app| {
                the_rule(app, "totals_hold").form = RuleForm::CrossRecord {
                    holds: Expr::NextTable(name("Order")),
                };
            },
            kind: Kind::Rule,
            problem: Problem::NextStateOutsideAStepRule(name("Order")),
        },
        Break {
            what: "a rule on an undeclared record type",
            change: |app| {
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Ghost"),
                    holds: number(1),
                };
            },
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a rule that reads what the kernel hands a move",
            change: |app| {
                the_rule(app, "totals_hold").form = RuleForm::CrossRecord {
                    holds: Expr::Context(Context::Now),
                };
            },
            kind: Kind::Rule,
            problem: Problem::ContextOutsideAMove,
        },
        Break {
            what: "a rule that calls the format function",
            change: |app| {
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: binary(
                        BinaryOp::Equal,
                        Expr::Format {
                            template: "{}".to_string().into(),
                            values: vec![this_field("Order", "total")],
                        },
                        Expr::Literal(Value::Text("1".to_string().into())),
                    ),
                };
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads a field the format function wrote",
            change: |app| {
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: binary(
                        BinaryOp::Equal,
                        this_field("Order", "summary"),
                        Expr::Literal(Value::Text("paid 1".to_string().into())),
                    ),
                };
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text copied through a message and two fields",
            change: |app| {
                the_action(app, "Pay").follow_ons.push(FollowOn::Message {
                    record: name("Customer"),
                    action: name("Greet"),
                    to: this_field("Order", "customer"),
                    input: [(name("note"), this_field("Order", "summary"))].into(),
                    paths: OutcomePaths::default(),
                });
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Customer"),
                    holds: this_field("Customer", "nick"),
                };
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text spawned into a child",
            change: |app| {
                let Effect::Spawn { fields, .. } = &mut the_action(app, "AddItem").effects[0] else {
                    unreachable!("the fixture's effect is a spawn")
                };
                fields.insert(name("quantity"), format_call());
                rule_reads(app, "Item", "quantity");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text set on a child",
            change: |app| {
                let Effect::Set { value, .. } = &mut the_action(app, "ChangeItem").effects[0] else {
                    unreachable!("the fixture's effect sets a field")
                };
                *value = format_call();
                rule_reads(app, "Item", "quantity");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text given through an intent",
            change: |app| {
                let close = the_action(app, "Close");
                close.input.keys.push(caller_key("note", Type::Text));
                close.effects.push(set("code", input("note")));
                let FollowOn::Intent { input, .. } = &mut the_action(app, "Pay").follow_ons[0] else {
                    unreachable!("the fixture's first follow-on is an intent")
                };
                input.insert(name("note"), format_call());
                rule_reads(app, "Order", "code");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text given through a timer",
            change: |app| {
                let remind = the_action(app, "Remind");
                remind.input.keys.push(caller_key("note", Type::Text));
                remind.effects.push(set("code", input("note")));
                let FollowOn::ArmTimer { input, .. } = &mut the_action(app, "Pay").follow_ons[3] else {
                    unreachable!("the fixture's fourth follow-on arms a timer")
                };
                input.insert(name("note"), format_call());
                rule_reads(app, "Order", "code");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text copied against the order of the actions",
            change: |app| {
                the_record(app, "Order").fields.push(Field {
                    initial: Some(Value::Text(String::new().into())),
                    ..field("note", Type::Text)
                });
                // Each copy's action runs before the action that writes what it copies, so each pass
                // over the actions gets one link further along.
                the_action(app, "Attach").effects.push(set("email", format_call()));
                the_action(app, "Remind")
                    .effects
                    .push(set("code", this_field("Order", "email")));
                the_action(app, "Close")
                    .effects
                    .push(set("note", this_field("Order", "code")));
                rule_reads(app, "Order", "note");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a helper fact that reads format's text",
            change: |app| {
                the_rule(app, "totals_hold").helper_facts.push(HelperFact {
                    name: name("fact"),
                    holds: Expr::Format {
                        template: "{}".to_string().into(),
                        values: Vec::new(),
                    },
                });
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text a converter wrote",
            change: |app| {
                app.converters[0].fields.insert(name("code"), format_call());
                rule_reads(app, "Order", "code");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text a converter copied from a field that holds it",
            change: |app| {
                app.converters[0].fields.insert(name("code"), this_field("Order", "summary"));
                rule_reads(app, "Order", "code");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "a rule that reads format's text copied from a converter's by a later move",
            change: |app| {
                app.converters[0].fields.insert(name("code"), format_call());
                the_action(app, "Remind")
                    .effects
                    .push(set("email", this_field("Order", "code")));
                rule_reads(app, "Order", "email");
            },
            kind: Kind::Rule,
            problem: Problem::RuleReadsFormatText,
        },
        Break {
            what: "two helper facts with one name",
            change: |app| {
                let rule = the_rule(app, "totals_hold");
                let again = rule.helper_facts[0].clone();
                rule.helper_facts.push(again);
            },
            kind: Kind::Rule,
            problem: Problem::Repeated(name("every_total")),
        },
        Break {
            what: "a step rule on an undeclared record type",
            change: |app| {
                the_rule(app, "items_stay").form = RuleForm::Step {
                    record: name("Ghost"),
                    holds: number(1),
                };
            },
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a rule about the policy for an undeclared group",
            change: |app| {
                the_rule(app, "anonymous_never_closes").form = RuleForm::Policy {
                    who: Who::Group(GroupRef(name("ghosts"))),
                    what: What::Moves {
                        record: RecordRef(name("Order")),
                        actions: vec![ActionRef(name("Close"))],
                    },
                    decides: Decision::Forbid,
                };
            },
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("ghosts")),
        },
        Break {
            what: "a rule about the policy on an undeclared action",
            change: |app| {
                the_rule(app, "anonymous_never_closes").form = RuleForm::Policy {
                    who: Who::Caller(CallerKind::Anonymous),
                    what: What::Moves {
                        record: RecordRef(name("Order")),
                        actions: vec![ActionRef(name("Ghost"))],
                    },
                    decides: Decision::Forbid,
                };
            },
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a rule about the policy on another record type's action",
            change: |app| {
                the_rule(app, "anonymous_never_closes").form = RuleForm::Policy {
                    who: Who::Caller(CallerKind::Anonymous),
                    what: What::Moves {
                        record: RecordRef(name("Order")),
                        actions: vec![ActionRef(name("Greet"))],
                    },
                    decides: Decision::Forbid,
                };
            },
            kind: Kind::Rule,
            problem: Problem::ActionOfAnotherRecord(name("Greet")),
        },
        Break {
            what: "a rule about the policy on an undeclared field",
            change: |app| {
                the_rule(app, "anonymous_never_closes").form = RuleForm::Policy {
                    who: Who::Caller(CallerKind::Anonymous),
                    what: What::Reads {
                        record: RecordRef(name("Order")),
                        fields: ReadFields::Only(vec![name("ghost")]),
                    },
                    decides: Decision::Forbid,
                };
            },
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a rule about the policy whose helper fact reads a table",
            change: |app| {
                the_rule(app, "anonymous_never_closes").helper_facts.push(HelperFact {
                    name: name("fact"),
                    holds: Expr::Table(name("Order")),
                });
            },
            kind: Kind::Rule,
            problem: Problem::OutsideItsActor(name("Order")),
        },
        Break {
            what: "an outline on a rule that is no liveness rule",
            change: |app| the_rule(app, "totals_hold").leads_to_outline.push(number(1)),
            kind: Kind::Rule,
            problem: Problem::OutlineOutsideLiveness,
        },
        Break {
            what: "a proof step that cites what no one declared",
            change: |app| the_rule(app, "totals_hold").proof_steps[0].cites.push(name("hearsay")),
            kind: Kind::Rule,
            problem: Problem::Undeclared(name("hearsay")),
        },
    ]
}

fn other_kind_breaks() -> Vec<Break> {
    vec![
        // Timer
        Break {
            what: "a timer that fires an undeclared action",
            change: |app| app.timers[1].fires = name("Ghost"),
            kind: Kind::Timer,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a timer that fires another actor's action",
            change: |app| app.timers[1].fires = name("Greet"),
            kind: Kind::Timer,
            problem: Problem::OutsideItsActor(name("Greet")),
        },
        Break {
            what: "a wait that reads another actor's table",
            change: |app| {
                app.timers[0].when = TimerWhen::Wait {
                    after: Expr::Table(name("Customer")),
                };
            },
            kind: Kind::Timer,
            problem: Problem::OutsideItsActor(name("Customer")),
        },
        Break {
            what: "two timers with one name",
            change: |app| {
                let again = app.timers[0].clone();
                app.timers.push(again);
            },
            kind: Kind::Timer,
            problem: Problem::Repeated(name("reminder")),
        },
        // Message to another app
        Break {
            what: "a send under no import",
            change: |app| {
                let FollowOn::ToOtherApp(message) = &mut the_action(app, "Pay").follow_ons[2] else {
                    unreachable!("the fixture's third follow-on is a send")
                };
                message.alias = name("nowhere");
            },
            kind: Kind::Message,
            problem: Problem::Undeclared(name("nowhere")),
        },
        Break {
            what: "a send of an action the pinned contract does not publish",
            change: |app| {
                let FollowOn::ToOtherApp(message) = &mut the_action(app, "Pay").follow_ons[2] else {
                    unreachable!("the fixture's third follow-on is a send")
                };
                message.action = name("Refund");
            },
            kind: Kind::Message,
            problem: Problem::Undeclared(name("Refund")),
        },
        Break {
            what: "a send with a key the pinned contract does not have",
            change: |app| {
                let FollowOn::ToOtherApp(message) = &mut the_action(app, "Pay").follow_ons[2] else {
                    unreachable!("the fixture's third follow-on is a send")
                };
                message.input.insert(name("extra"), number(1));
            },
            kind: Kind::Message,
            problem: Problem::Undeclared(name("extra")),
        },
        Break {
            what: "a send that leaves out a key of the pinned contract",
            change: |app| {
                let FollowOn::ToOtherApp(message) = &mut the_action(app, "Pay").follow_ons[2] else {
                    unreachable!("the fixture's third follow-on is a send")
                };
                message.input.clear();
            },
            kind: Kind::Message,
            problem: Problem::FollowOnLeavesKeyOut(name("amount")),
        },
        Break {
            what: "two imports under one alias",
            change: |app| {
                let again = app.imports[0].clone();
                app.imports.push(again);
            },
            kind: Kind::Message,
            problem: Problem::Repeated(name("billing")),
        },
        Break {
            what: "one action published twice under an import",
            change: |app| {
                let again = app.imports[0].contract.inputs[0].clone();
                app.imports[0].contract.inputs.push(again);
            },
            kind: Kind::Message,
            problem: Problem::Repeated(name("Invoice")),
        },
        Break {
            what: "one published key twice",
            change: |app| {
                let again = app.imports[0].contract.inputs[0].keys[0].clone();
                app.imports[0].contract.inputs[0].keys.push(again);
            },
            kind: Kind::Message,
            problem: Problem::Repeated(name("amount")),
        },
        Break {
            what: "a pinned contract's key of an undeclared type",
            change: |app| app.imports[0].contract.inputs[0].keys[0].ty = Type::Id(name("Ghost")),
            kind: Kind::Message,
            problem: Problem::Undeclared(name("Ghost")),
        },
        // Integration
        Break {
            what: "a field that keeps a text form and holds text",
            change: |app| {
                app.integrations.push(Integration::Mark(WireHint::KeepsTextForm {
                    record: name("Order"),
                    field: name("code"),
                }));
            },
            kind: Kind::Integration,
            problem: Problem::TextFormOnNoNumber(name("code")),
        },
        Break {
            what: "a text form on an undeclared record type",
            change: |app| {
                app.integrations.push(Integration::Mark(WireHint::KeepsTextForm {
                    record: name("Ghost"),
                    field: name("total"),
                }));
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a text form on an undeclared field",
            change: |app| {
                app.integrations.push(Integration::Mark(WireHint::KeepsTextForm {
                    record: name("Order"),
                    field: name("ghost"),
                }));
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a short-lived reply that nothing can destroy",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: None,
                    expires_after: None,
                };
                mark_reply(app, "mailer", mark);
            },
            kind: Kind::Integration,
            problem: Problem::NothingDestroysItsKey(name("mailer")),
        },
        Break {
            what: "a short-lived reply destroyed by an undeclared move",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: Some(name("Ghost")),
                    expires_after: None,
                };
                mark_reply(app, "mailer", mark);
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a short-lived reply of nothing declared",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: Some(name("Close")),
                    expires_after: None,
                };
                mark_reply(app, "ghost", mark);
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a short-lived reply of a key handle, which replies to nothing",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: Some(name("Close")),
                    expires_after: None,
                };
                mark_reply(app, "hook_key", mark);
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("hook_key")),
        },
        Break {
            what: "two marks on one reply",
            change: |app| {
                app.integrations.push(Integration::Mark(WireHint::ShortLivedReply {
                    of: name("mailer"),
                    mark: ShortLived {
                        destroyed_by: None,
                        expires_after: Some(Milliseconds(1)),
                    },
                }));
            },
            kind: Kind::Integration,
            problem: Problem::Repeated(name("mailer")),
        },
        Break {
            what: "two integrations with one name",
            change: |app| {
                let again = app.integrations[0].clone();
                app.integrations.push(again);
            },
            kind: Kind::Integration,
            problem: Problem::Repeated(name("hook")),
        },
        Break {
            what: "a route that runs an undeclared action",
            change: |app| {
                let Integration::Route(route) = &mut app.integrations[0] else {
                    unreachable!("the fixture's first integration is a route")
                };
                route.moves[0].action = name("Ghost");
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a verifier with an undeclared key handle",
            change: |app| {
                let Integration::Route(route) = &mut app.integrations[0] else {
                    unreachable!("the fixture's first integration is a route")
                };
                route.verifier.keys = vec![name("ghost")];
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a verifier whose key is a destination",
            change: |app| {
                let Integration::Route(route) = &mut app.integrations[0] else {
                    unreachable!("the fixture's first integration is a route")
                };
                route.verifier.keys = vec![name("payments")];
            },
            kind: Kind::Integration,
            problem: Problem::WrongIntegrationKind(name("payments")),
        },
        Break {
            what: "a route's path with no slash at its start",
            change: |app| the_route(app).path = "no/slash".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "a route's path that goes up",
            change: |app| the_route(app).path = "/hooks/../pay".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "a route's path that stays where it is",
            change: |app| the_route(app).path = "/hooks/./pay".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "a route's path with a query",
            change: |app| the_route(app).path = "/hooks/pay?q=1".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "a route's path with a fragment",
            change: |app| the_route(app).path = "/hooks/pay#x".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "a route's path with a backslash",
            change: |app| the_route(app).path = "/hooks\\pay".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "every shape of a route's path at once",
            change: |app| the_route(app).path = "no/slash/../?q=1#x".into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "no route's path at all",
            change: |app| the_route(app).path = String::new().into(),
            kind: Kind::Integration,
            problem: Problem::RoutePathNotPlain,
        },
        Break {
            what: "two routes on one path, running two actions",
            change: |app| the_route(app).path = "/hooks/close".into(),
            kind: Kind::Integration,
            problem: Problem::TwoRoutesOnOnePath(name("hook")),
        },
        Break {
            what: "two routes on two spellings of one path",
            change: |app| the_route(app).path = "/hooks//close/".into(),
            kind: Kind::Integration,
            problem: Problem::TwoRoutesOnOnePath(name("hook")),
        },
        Break {
            what: "a destination with no deadline",
            change: |app| the_destination(app, "payments").deadline = Milliseconds(0),
            kind: Kind::Integration,
            problem: Problem::NoDeadline,
        },
        Break {
            what: "a deadline over the host's ceiling",
            change: |app| the_destination(app, "payments").deadline = Milliseconds(30_001),
            kind: Kind::Integration,
            problem: Problem::DeadlineOverCeiling,
        },
        Break {
            what: "a connection service's deadline over the host's ceiling",
            change: |app| the_destination(app, "calendar").deadline = Milliseconds(30_001),
            kind: Kind::Integration,
            problem: Problem::DeadlineOverCeiling,
        },
        Break {
            what: "how long a target keeps keys it does not honour",
            change: |app| the_destination(app, "payments").honours_keys = false,
            kind: Kind::Integration,
            problem: Problem::KeepsKeysItDoesNotHonour,
        },
        Break {
            what: "how long a connection service keeps keys it does not honour",
            change: |app| the_destination(app, "calendar").honours_keys = false,
            kind: Kind::Integration,
            problem: Problem::KeepsKeysItDoesNotHonour,
        },
        Break {
            what: "a host that says more than a host",
            change: |app| the_endpoint(app, "payments").host = "pay.example.com/other@evil".to_string().into(),
            kind: Kind::Integration,
            problem: Problem::HostNotFixed,
        },
        Break {
            what: "no host",
            change: |app| the_endpoint(app, "payments").host = String::new().into(),
            kind: Kind::Integration,
            problem: Problem::HostNotFixed,
        },
        Break {
            what: "a path prefix that is not absolute",
            change: |app| the_endpoint(app, "payments").path_prefix = "v1".to_string().into(),
            kind: Kind::Integration,
            problem: Problem::PathPrefixNotFixed,
        },
        Break {
            what: "a path prefix that climbs out",
            change: |app| the_endpoint(app, "payments").path_prefix = "/v1/../admin".to_string().into(),
            kind: Kind::Integration,
            problem: Problem::PathPrefixNotFixed,
        },
        Break {
            what: "a status query with a query string of its own",
            change: |app| {
                the_destination(app, "payments").status_query = Some(StatusQuery {
                    path: "/v1/status?as=admin".to_string().into(),
                });
            },
            kind: Kind::Integration,
            problem: Problem::PathPrefixNotFixed,
        },
        // Module contract
        Break {
            what: "two contracts with one name",
            change: |app| {
                let again = app.module_contracts[0].clone();
                app.module_contracts.push(again);
            },
            kind: Kind::ModuleContract,
            problem: Problem::Repeated(name("score")),
        },
        Break {
            what: "a contract whose input names an undeclared record type",
            change: |app| the_contract(app, "score").input = Type::Id(name("Ghost")),
            kind: Kind::ModuleContract,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a short-lived answer that nothing can destroy",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: None,
                    expires_after: None,
                };
                mark_reply(app, "score", mark);
            },
            kind: Kind::Integration,
            problem: Problem::NothingDestroysItsKey(name("score")),
        },
        Break {
            what: "a short-lived answer destroyed by an undeclared move",
            change: |app| {
                let mark = ShortLived {
                    destroyed_by: Some(name("Ghost")),
                    expires_after: None,
                };
                mark_reply(app, "score", mark);
            },
            kind: Kind::Integration,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a contract whose answer names an undeclared record type",
            change: |app| the_contract(app, "score").answer = Type::Id(name("Ghost")),
            kind: Kind::ModuleContract,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a calling module's contract that names a streamed destination",
            change: |app| {
                the_contract(app, "charge").form = ModuleForm::Calling {
                    destinations: vec![name("model")],
                };
            },
            kind: Kind::ModuleContract,
            problem: Problem::StreamedInCallingContract(name("model")),
        },
        Break {
            what: "a calling module's contract that names an undeclared destination",
            change: |app| {
                the_contract(app, "charge").form = ModuleForm::Calling {
                    destinations: vec![name("anywhere")],
                };
            },
            kind: Kind::ModuleContract,
            problem: Problem::Undeclared(name("anywhere")),
        },
        Break {
            what: "a constraint over what it does not hold",
            change: |app| {
                the_contract(app, "score").constraints[0].holds = Expr::Bound(name("other"));
            },
            kind: Kind::ModuleContract,
            problem: Problem::Unbound(name("other")),
        },
        Break {
            what: "a limit on an undeclared module",
            change: |app| {
                app.limits.push(BundleLimit::ModuleFuel {
                    module: name("ghost"),
                    fuel: Count(1),
                });
            },
            kind: Kind::ModuleContract,
            problem: Problem::Undeclared(name("ghost")),
        },
        // Converter
        Break {
            what: "a converter of an undeclared record type",
            change: |app| app.converters[0].record = name("Ghost"),
            kind: Kind::Converter,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a converter that sets an undeclared field",
            change: |app| {
                app.converters[0].fields.insert(name("surprise"), number(1));
            },
            kind: Kind::Converter,
            problem: Problem::Undeclared(name("surprise")),
        },
        Break {
            what: "a converter that reads what only a move has",
            change: |app| {
                app.converters[0]
                    .fields
                    .insert(name("code"), Expr::Context(Context::Principal));
            },
            kind: Kind::Converter,
            problem: Problem::ContextOutsideAMove,
        },
        Break {
            what: "two converters of one record from one version",
            change: |app| {
                let again = app.converters[0].clone();
                app.converters.push(again);
            },
            kind: Kind::Converter,
            problem: Problem::Repeated(name("Order")),
        },
        // Policy
        Break {
            what: "two groups with one name",
            change: |app| app.policy.groups.push(name("staff")),
            kind: Kind::Policy,
            problem: Problem::Repeated(name("staff")),
        },
        Break {
            what: "two roles with one name",
            change: |app| app.policy.roles.push(name("admin")),
            kind: Kind::Policy,
            problem: Problem::Repeated(name("admin")),
        },
        Break {
            what: "a statement on the moves of an undeclared record type, naming no action",
            change: |app| {
                app.policy.statements[0].what = What::Moves {
                    record: RecordRef(name("Ghost")),
                    actions: Vec::new(),
                };
            },
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a statement on the reads of an undeclared record type",
            change: |app| {
                app.policy.statements[1].what = What::Reads {
                    record: RecordRef(name("Ghost")),
                    fields: ReadFields::All,
                };
            },
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a statement for an undeclared group",
            change: |app| app.policy.statements[0].who = Who::Group(GroupRef(name("ghosts"))),
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("ghosts")),
        },
        Break {
            what: "a statement for an undeclared role",
            change: |app| app.policy.statements[0].who = Who::Role(RoleRef(name("ghost"))),
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a statement for an app under no import",
            change: |app| app.policy.statements[0].who = Who::ImportedApp(name("nowhere")),
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("nowhere")),
        },
        Break {
            what: "a statement on an undeclared action",
            change: |app| {
                app.policy.statements[0].what = What::Moves {
                    record: RecordRef(name("Order")),
                    actions: vec![ActionRef(name("Ghost"))],
                };
            },
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("Ghost")),
        },
        Break {
            what: "a statement on another record type's action",
            change: |app| {
                app.policy.statements[0].what = What::Moves {
                    record: RecordRef(name("Order")),
                    actions: vec![ActionRef(name("Greet"))],
                };
            },
            kind: Kind::Policy,
            problem: Problem::ActionOfAnotherRecord(name("Greet")),
        },
        Break {
            what: "a statement on an undeclared field",
            change: |app| {
                app.policy.statements[1].what = What::Reads {
                    record: RecordRef(name("Order")),
                    fields: ReadFields::Only(vec![name("ghost")]),
                };
            },
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a condition that reads what the bundle does not declare",
            change: |app| app.policy.statements[0].condition = Some(this_field("Order", "ghost")),
            kind: Kind::Policy,
            problem: Problem::Undeclared(name("ghost")),
        },
        Break {
            what: "a condition on a statement about a part of the app",
            change: |app| app.policy.statements[0].what = What::ReadsOfApp(AppPart::Grants),
            kind: Kind::Policy,
            problem: Problem::ConditionOnAppPart,
        },
        Break {
            what: "a condition on a statement about a change to the app",
            change: |app| app.policy.statements[0].what = What::ChangesOfApp(AppChange::Propose),
            kind: Kind::Policy,
            problem: Problem::ConditionOnAppPart,
        },
        // Principal and cause
        Break {
            what: "a spec that writes a principal in a guard",
            change: |app| {
                the_action(app, "Pay").guard[0].condition = Expr::Literal(Value::Principal(a_principal()));
            },
            kind: Kind::PrincipalAndCause,
            problem: Problem::SpecWritesKernelValue,
        },
        Break {
            what: "a spec that writes a principal deep in a literal",
            change: |app| {
                let held = Value::List(vec![Value::Principal(a_principal())]);
                the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                    record: name("Order"),
                    holds: Expr::Literal(held),
                };
            },
            kind: Kind::PrincipalAndCause,
            problem: Problem::SpecWritesKernelValue,
        },
        Break {
            what: "a spec that writes a user as a field's initial value",
            change: |app| {
                the_field(app, "Order", "owner").initial = Some(Value::User(OpaqueId::new("someone".to_string())));
            },
            kind: Kind::PrincipalAndCause,
            problem: Problem::SpecWritesKernelValue,
        },
        Break {
            what: "a spec that gives a key a principal",
            change: |app| {
                the_action(app, "Remind").input.keys.push(server_key(
                    "who",
                    Type::Principal,
                    ServerSource::Spec(Value::Principal(a_principal())),
                ));
            },
            kind: Kind::PrincipalAndCause,
            problem: Problem::SpecWritesKernelValue,
        },
        Break {
            what: "a spec that writes a blob's hash and size",
            change: |app| {
                let forged = Value::Blob(Blob {
                    hash: vec![1],
                    size: Bytes(1),
                });
                the_action(app, "Pay").guard[0].condition = Expr::Literal(forged);
            },
            kind: Kind::PrincipalAndCause,
            problem: Problem::SpecWritesKernelValue,
        },
    ]
}

fn a_principal() -> Principal {
    Principal::verified(
        CallerKind::Person,
        OpaqueId::new("person-1".to_string()),
        Some(OpaqueId::new("person-1".to_string())),
    )
}

/// Each break is tried alone on a fresh whole app. The refusal must be its own, or a check switched off
/// would hide behind another that catches the same bundle.
fn each_break_is_refused(broken: &mut Vec<String>) {
    let all = breaks();
    let mut kinds_refusing = BTreeSet::new();
    for one in all {
        let mut app = whole_app();
        (one.change)(&mut app);
        match check_app(&app, &CEILINGS) {
            Ok(()) => broken.push(format!("{} was admitted", one.what)),
            Err(LoaderRefusal { kind, problem, .. }) if kind == one.kind && problem == one.problem => {
                kinds_refusing.insert(kind);
            }
            Err(refusal) => broken.push(format!(
                "{} was refused for another reason: {refusal:?}, not {:?} {:?}",
                one.what, one.kind, one.problem
            )),
        }
    }
    for kind in KINDS {
        if !kinds_refusing.contains(&kind) {
            broken.push(format!(
                "no fixture was refused by {kind:?}'s check, so nothing reads that kind"
            ));
        }
    }
}

/// A whole app with one more declaration of each kind, under this name. Each copies what loads, or takes a value
/// no other check refuses, so the name is all that is wrong with it.
fn declaring(word: &str) -> Vec<(&'static str, App)> {
    let mut each = Vec::new();
    let mut with = |what, change: &dyn Fn(&mut App)| {
        let mut app = whole_app();
        change(&mut app);
        each.push((what, app));
    };
    with("a record", &|app| app.records.push(record(word, &["Open"], Vec::new())));
    with("a field", &|app| {
        let added = Field { initial: Some(int(0)), ..field(word, Type::Int) };
        the_record(app, "Order").fields.push(added);
    });
    with("a variant of a type", &|app| {
        let ty = Type::Sum([(name(word), None), (name("Plain"), None)].into());
        let initial = Value::Sum { variant: name("Plain"), payload: None };
        the_record(app, "Order").fields.push(Field { initial: Some(initial), ..field("plain", ty) });
    });
    with("a part of a type", &|app| {
        let ty = Type::Record([(name(word), Type::Int)].into());
        let initial = Value::Record([(name(word), int(0))].into());
        the_record(app, "Order").fields.push(Field { initial: Some(initial), ..field("plain", ty) });
    });
    with("a superstate", &|app| {
        the_record(app, "Order").superstates.push(Superstate { name: name(word), statuses: Vec::new() });
    });
    with("an alternate id", &|app| {
        the_record(app, "Order").alternate_ids.push(AlternateId { name: name(word), fields: vec![name("total")] });
    });
    with("an action", &|app| {
        let copy = the_action(app, "Pay").clone();
        app.actions.push(Action { name: name(word), ..copy });
    });
    with("an action's key", &|app| {
        let ty = Type::Sum([(name("None"), None), (name("Some"), Some(Type::Int))].into());
        the_action(app, "Pay").input.keys.push(InputKey { name: name(word), ty, source: InputSource::Caller });
    });
    with("a rule", &|app| {
        let copy = app.rules[0].clone();
        app.rules.push(Rule { name: name(word), ..copy });
    });
    with("a helper fact", &|app| {
        app.rules[0].helper_facts.push(HelperFact { name: name(word), holds: filler() });
    });
    with("a timer", &|app| {
        let copy = app.timers[0].clone();
        app.timers.push(Timer { name: name(word), ..copy });
    });
    with("an import", &|app| {
        let copy = app.imports[0].clone();
        app.imports.push(Import { alias: name(word), ..copy });
    });
    with("an integration", &|app| {
        let copy = destination_of(app, "mailer").clone();
        app.integrations.push(Integration::Destination(Destination { name: name(word), ..copy }));
    });
    with("a module contract", &|app| {
        let copy = app.module_contracts[0].clone();
        app.module_contracts.push(ModuleContract { name: name(word), ..copy });
    });
    with("a group", &|app| app.policy.groups.push(name(word)));
    with("a role", &|app| app.policy.roles.push(name(word)));
    each
}

/// Slot-specific kernel name refusals and regression checks that ordinary words freed from the old global
/// `NO_APP_DECLARES` list (`change`, `blob`, `Some`, `None`, `ErasedValue`) load in every declaration slot.
fn no_app_declares_the_list(broken: &mut Vec<String>) {
    // 1. Slot-specific kernel names: refused ONLY in their colliding slot, allowed in every other slot.
    let slot_reserved: [(&str, &[(&str, Problem)]); 4] = [
        ("kernel_outside_change", &[("a record", Problem::RecordTakesKernelName(name("kernel_outside_change")))]),
        (
            "kernel_commit",
            &[
                ("a record", Problem::RecordTakesKernelName(name("kernel_commit"))),
                ("a field", Problem::FieldTakesKernelName(name("kernel_commit"))),
            ],
        ),
        ("created", &[("a field", Problem::FieldTakesStampName(name("created")))]),
        ("updated", &[("a field", Problem::FieldTakesStampName(name("updated")))]),
    ];
    for (word, refused_slots) in slot_reserved {
        for (what, app) in declaring(word) {
            let expected = refused_slots.iter().find(|(slot, _)| *slot == what).map(|(_, problem)| problem);
            match (expected, check_app(&app, &CEILINGS)) {
                (Some(want), Err(LoaderRefusal { problem, .. })) if problem == *want => {}
                (None, Ok(())) => {}
                (want, outcome) => broken.push(format!("{what} named {word} expected {want:?}, got {outcome:?}")),
            }
        }
    }
    // 2. Platform hook and type names remain refused in every slot, case-insensitively (S-AUTH-03).
    for word in ["GenerateCedarPolicy", "generatecedarpolicy", "AgentCredential", "agentcredential"] {
        for (what, app) in declaring(word) {
            match check_app(&app, &CEILINGS) {
                Err(LoaderRefusal { problem: Problem::NamesPlatform(said), .. }) if said.as_str() == word => {}
                outcome => broken.push(format!("{what} named {word} was answered {outcome:?}")),
            }
        }
    }
    // 3. Ordinary words with zero kernel collision load in every single declaration slot.
    for word in ["change", "blob", "Some", "None", "ErasedValue"] {
        for (what, app) in declaring(word) {
            if let Err(outcome) = check_app(&app, &CEILINGS) {
                broken.push(format!("{what} named {word} must load cleanly, got {outcome:?}"));
            }
        }
    }
}

// ---- every form, every place ----

fn filler() -> Expr {
    Expr::Literal(Value::Bool(true))
}

/// Every form that holds another expression, once for each place it holds one, with `inner` there. A
/// check that reads a whole expression must find `inner` in each.
fn nestings(inner: &Expr) -> Vec<(&'static str, Expr)> {
    let held = || Box::new(inner.clone());
    let plain = || Box::new(filler());
    let arm = |variant: &str, bound: Option<&str>, body: Expr| MatchArm {
        variant: name(variant),
        bound: bound.map(name),
        body,
    };
    let make_map = |key: Expr, value: Expr| Expr::MakeMap(vec![(filler(), filler()), (key, value)]);
    let make_match = |on: Box<Expr>, arms: Vec<MatchArm>| Expr::Match { on, arms };
    let bind = |over: Box<Expr>, body: Box<Expr>| Expr::Bind {
        op: BindOp::Exists,
        over,
        bound: name("each"),
        body,
    };
    let fold = |over: Box<Expr>, start: Box<Expr>, body: Box<Expr>| Expr::Fold {
        over,
        start,
        total: name("total"),
        bound: name("each"),
        body,
    };
    let make_if = |condition: Box<Expr>, then: Box<Expr>, otherwise: Box<Expr>| Expr::If {
        condition,
        then,
        otherwise,
    };
    let with = |of: Box<Expr>, value: Box<Expr>| Expr::With {
        of,
        field: name("a"),
        value,
    };
    let put = |map: Box<Expr>, key: Box<Expr>, value: Box<Expr>| Expr::Put { map, key, value };
    vec![
        (
            "a field's record",
            Expr::Field {
                of: held(),
                record: name("Order"),
                field: name("owner"),
            },
        ),
        (
            "a stamp's record",
            Expr::Stamp {
                of: held(),
                which: Stamp::Created,
            },
        ),
        ("a unary's operand", Expr::Unary(UnaryOp::Not, held())),
        (
            "a binary's first operand",
            Expr::Binary(BinaryOp::Equal, held(), plain()),
        ),
        (
            "a binary's second operand",
            Expr::Binary(BinaryOp::Equal, plain(), held()),
        ),
        (
            "a many's later item",
            Expr::Many(ManyOp::And, vec![filler(), inner.clone()]),
        ),
        ("an if's condition", make_if(held(), plain(), plain())),
        ("an if's first branch", make_if(plain(), held(), plain())),
        ("an if's other branch", make_if(plain(), plain(), held())),
        (
            "a made record's later field",
            Expr::MakeRecord([(name("a"), filler()), (name("b"), inner.clone())].into()),
        ),
        ("a with's record", with(held(), plain())),
        ("a with's value", with(plain(), held())),
        ("a made map's later key", make_map(inner.clone(), filler())),
        ("a made map's later value", make_map(filler(), inner.clone())),
        ("a put's map", put(held(), plain(), plain())),
        ("a put's key", put(plain(), held(), plain())),
        ("a put's value", put(plain(), plain(), held())),
        (
            "a variant's payload",
            Expr::Variant {
                name: name("A"),
                payload: Some(held()),
            },
        ),
        ("a match's subject", make_match(held(), vec![arm("A", None, filler())])),
        (
            "a match's later arm",
            make_match(plain(), vec![arm("A", None, filler()), arm("B", None, inner.clone())]),
        ),
        (
            "a match's arm that holds a value",
            make_match(plain(), vec![arm("A", Some("payload"), inner.clone())]),
        ),
        ("a bind's collection", bind(held(), plain())),
        ("a bind's body", bind(plain(), held())),
        ("a fold's collection", fold(held(), plain(), plain())),
        ("a fold's start", fold(plain(), held(), plain())),
        ("a fold's body", fold(plain(), plain(), held())),
        (
            "a format's later value",
            Expr::Format {
                template: "{}".to_string().into(),
                values: vec![filler(), inner.clone()],
            },
        ),
        (
            "a cron's moment",
            Expr::CronNext {
                timer: name("nightly"),
                after: held(),
            },
        ),
        ("a digest's text", Expr::Digest(held())),
        (
            "a calendar part's time",
            Expr::Calendar {
                part: CalendarPart::Year,
                of: held(),
            },
        ),
    ]
}

/// How many places `nestings` gives this form. A new form does not build until it is added here, which
/// is the reminder to give it its places there.
fn places(expr: &Expr) -> usize {
    match expr {
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_) => 0,
        Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Unary(..)
        | Expr::Many(..)
        | Expr::MakeRecord(_)
        | Expr::Variant { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(_)
        | Expr::Calendar { .. } => 1,
        Expr::Binary(..) | Expr::With { .. } | Expr::MakeMap(_) | Expr::Bind { .. } => 2,
        Expr::If { .. } | Expr::Put { .. } | Expr::Match { .. } | Expr::Fold { .. } => 3,
    }
}

type Place = (&'static str, fn(&mut App, Expr));

/// Every place an action holds an expression.
fn action_places() -> Vec<Place> {
    fn grant(holder: Expr) -> GrantChange {
        GrantChange {
            gives: true,
            holder,
            what: Grantable::Group(GroupRef(name("staff"))),
            scope: None,
            expiry: None,
            budget: None,
            paths: OutcomePaths::default(),
        }
    }
    fn send(foreign_id: Option<Expr>, amount: Expr) -> FollowOn {
        FollowOn::ToOtherApp(AppMessage {
            alias: name("billing"),
            action: name("Invoice"),
            foreign_id,
            input: [(name("amount"), amount)].into(),
            paths: OutcomePaths::default(),
        })
    }
    fn message(to: Expr, note: Expr) -> FollowOn {
        FollowOn::Message {
            record: name("Customer"),
            action: name("Greet"),
            to,
            input: [(name("note"), note)].into(),
            paths: OutcomePaths::default(),
        }
    }
    vec![
        ("a guard", |app, expr| the_action(app, "Pay").guard[0].condition = expr),
        ("an effect's value", |app, expr| {
            the_action(app, "Pay").effects.push(set("code", expr));
        }),
        ("the child an effect sets", |app, expr| {
            let Effect::Set { on, .. } = &mut the_action(app, "ChangeItem").effects[0] else {
                unreachable!("the fixture's effect sets a field")
            };
            *on = Target::Child {
                record: name("Item"),
                id: expr,
            };
        }),
        // In the part, since a spawn's id is its own record's and a part (S-COMMIT-04).
        ("a spawn's id", |app, expr| {
            let Effect::Spawn { id, .. } = &mut the_action(app, "AddItem").effects[0] else {
                unreachable!("the fixture's effect is a spawn")
            };
            *id = binary(BinaryOp::ChildId, Expr::This, expr);
        }),
        ("a spawn's field", |app, expr| {
            let Effect::Spawn { fields, .. } = &mut the_action(app, "AddItem").effects[0] else {
                unreachable!("the fixture's effect is a spawn")
            };
            fields.insert(name("quantity"), expr);
        }),
        ("an intent's input", |app, expr| {
            let input = [(name("part"), expr), (name("quantity"), number(1))];
            close_follows(app, intent_to("AddItem", input.into()));
        }),
        ("the child an intent moves", |app, expr| {
            app.actions.push(action("Hold", "Item", from(&["Held"]), Vec::new()));
            close_follows(
                app,
                FollowOn::Intent {
                    action: name("Hold"),
                    on: Target::Child {
                        record: name("Item"),
                        id: expr,
                    },
                    input: Default::default(),
                },
            );
        }),
        ("a message's address", |app, expr| {
            close_follows(app, message(expr, number(1)))
        }),
        ("a message's input", |app, expr| {
            close_follows(app, message(this_field("Order", "customer"), expr));
        }),
        ("a send's foreign id", |app, expr| {
            close_follows(app, send(Some(expr), number(1)));
        }),
        ("a send's input", |app, expr| close_follows(app, send(None, expr))),
        ("a timer's input", |app, expr| {
            let input = [(name("part"), expr), (name("quantity"), number(1))];
            let timer = app_timer(app, "AddItem");
            close_follows(app, arming(timer, input.into()));
        }),
        ("an outside call's request", |app, expr| {
            let call = FollowOn::OutsideCall {
                destination: name("payments"),
                request: expr,
                paths: OutcomePaths::default(),
            };
            close_follows(app, call);
        }),
        ("a module call's input", |app, expr| {
            let call = FollowOn::ModuleCall {
                module: name("score"),
                input: expr,
                paths: ModulePaths::default(),
            };
            close_follows(app, call);
        }),
        ("a grant's holder", |app, expr| {
            close_follows(app, FollowOn::Grant(Box::new(grant(expr))))
        }),
        ("a grant's scope", |app, expr| {
            let change = GrantChange {
                scope: Some(expr),
                ..grant(this_field("Order", "owner"))
            };
            close_follows(app, FollowOn::Grant(Box::new(change)));
        }),
        ("a grant's expiry", |app, expr| {
            let change = GrantChange {
                expiry: Some(expr),
                ..grant(this_field("Order", "owner"))
            };
            close_follows(app, FollowOn::Grant(Box::new(change)));
        }),
        ("a grant's budget", |app, expr| {
            let change = GrantChange {
                budget: Some(expr),
                ..grant(this_field("Order", "owner"))
            };
            close_follows(app, FollowOn::Grant(Box::new(change)));
        }),
    ]
}

/// Every place a rule holds an expression.
fn rule_places() -> Vec<Place> {
    vec![
        ("a single-record rule", |app, holds| {
            the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                record: name("Order"),
                holds,
            };
        }),
        ("a cross-record rule", |app, holds| {
            the_rule(app, "totals_hold").form = RuleForm::CrossRecord { holds };
        }),
        ("where a liveness rule starts", |app, when| {
            the_rule(app, "paid_closes").form = RuleForm::Liveness {
                when,
                leads_to: filler(),
            };
        }),
        ("where a liveness rule ends", |app, leads_to| {
            the_rule(app, "paid_closes").form = RuleForm::Liveness {
                when: filler(),
                leads_to,
            };
        }),
        ("a step rule", |app, holds| {
            the_rule(app, "items_stay").form = RuleForm::Step {
                record: name("Order"),
                holds,
            };
        }),
        ("a helper fact", |app, holds| {
            the_rule(app, "totals_hold").helper_facts.push(HelperFact {
                name: name("fact"),
                holds,
            });
        }),
        ("a proof step", |app, claim| {
            the_rule(app, "totals_hold").proof_steps.push(ProofStep {
                claim,
                cites: Vec::new(),
            });
        }),
        ("a leads-to outline", |app, expr| {
            the_rule(app, "paid_closes").leads_to_outline.push(expr);
        }),
    ]
}

/// The places where a rule is held to one actor or one record, and what it may reach.
fn actor_rule_places() -> Vec<Place> {
    vec![
        ("a single-record rule", |app, holds| {
            the_rule(app, "total_not_below_zero").form = RuleForm::SingleRecord {
                record: name("Order"),
                holds,
            };
        }),
        ("a step rule", |app, holds| {
            the_rule(app, "items_stay").form = RuleForm::Step {
                record: name("Order"),
                holds,
            };
        }),
        ("a step rule's helper fact", |app, holds| {
            the_rule(app, "items_stay").helper_facts.push(HelperFact {
                name: name("fact"),
                holds,
            });
        }),
        ("a step rule's proof step", |app, claim| {
            the_rule(app, "items_stay").proof_steps.push(ProofStep {
                claim,
                cites: Vec::new(),
            });
        }),
    ]
}

/// Every other place an app holds an expression, with the kind that reads it.
fn other_places() -> Vec<(&'static str, Kind, fn(&mut App, Expr))> {
    vec![
        ("a wait", Kind::Timer, |app, after| {
            app.timers[0].when = TimerWhen::Wait { after };
        }),
        ("a module's constraint", Kind::ModuleContract, |app, holds| {
            the_contract(app, "score").constraints[0].holds = holds;
        }),
        ("a converter's field", Kind::Converter, |app, value| {
            app.converters[0].fields.insert(name("total"), value);
        }),
        ("a policy condition", Kind::Policy, |app, condition| {
            app.policy.statements[0].condition = Some(condition);
        }),
    ]
}

fn another_actors_table() -> Expr {
    Expr::Table(name("Customer"))
}

/// A field of another actor's record, read through a reference this record holds.
fn another_actors_field() -> Expr {
    Expr::Field {
        of: Box::new(this_field("Order", "customer")),
        record: name("Customer"),
        field: name("nick"),
    }
}

fn outside_actor() -> Problem {
    Problem::OutsideItsActor(name("Customer"))
}

/// What only the kernel knows, each by itself and inside each value that holds another.
fn kernel_values() -> Vec<Value> {
    let mut values = vec![
        Value::Principal(a_principal()),
        Value::User(OpaqueId::new("someone".to_string())),
        Value::Blob(Blob {
            hash: vec![1],
            size: Bytes(1),
        }),
        Value::ForeignId {
            alias: name("billing"),
            id: OpaqueId::new("far".to_string()),
        },
    ];
    let inside = |held: Value| {
        vec![
            Value::List(vec![int(1), held.clone()]),
            Value::Set([held.clone()].into()),
            Value::Map([(held.clone(), int(1))].into()),
            Value::Map([(int(1), held.clone())].into()),
            Value::Record([(name("a"), held.clone())].into()),
            Value::Sum {
                variant: name("A"),
                payload: Some(Box::new(held)),
            },
        ]
    };
    let nested: Vec<Value> = values.iter().cloned().flat_map(inside).collect();
    values.extend(nested);
    values
}

fn expect_refusal(what: String, app: &App, kind: Kind, problem: Problem, broken: &mut Vec<String>) {
    match check_app(app, &CEILINGS) {
        Ok(()) => broken.push(format!("{what} was admitted")),
        Err(LoaderRefusal {
            kind: refused_by,
            problem: found,
            ..
        }) if refused_by == kind && found == problem => {}
        Err(refusal) => broken.push(format!(
            "{what} was refused for another reason: {refusal:?}, not {kind:?} {problem:?}"
        )),
    }
}

/// What an app holds in one place, on a fresh whole app.
fn with_place(place: fn(&mut App, Expr), expr: Expr) -> App {
    let mut app = whole_app();
    place(&mut app, expr);
    app
}

/// What a check must find wherever it sits. One expression in every place reads every place, and every
/// form with one expression inside it reads every form, so a read switched off in any of them shows.
fn every_form_and_place(broken: &mut Vec<String>) {
    let marker = Expr::Input(name("marker"));
    let forms = nestings(&marker);
    for (place, expr) in &forms {
        if !expr.parts().contains(&&marker) {
            broken.push(format!("Expr::parts leaves out {place}"));
        }
        let same_form = |other: &&(&str, Expr)| std::mem::discriminant(&other.1) == std::mem::discriminant(expr);
        if forms.iter().filter(same_form).count() != places(expr) {
            broken.push(format!("nestings does not give every place of the form of {place}"));
        }
    }

    let forbidden_literal = || Expr::Literal(Value::Principal(a_principal()));
    let scan = Kind::PrincipalAndCause;
    let writes_kernel_value = || Problem::SpecWritesKernelValue;
    let guard = |app: &mut App, expr: Expr| the_action(app, "Pay").guard[0].condition = expr;

    // The actor rule, the kernel-value scan and format's text, through every form.
    for (what, outside) in [("a table", another_actors_table()), ("a field", another_actors_field())] {
        for (place, nested) in nestings(&outside) {
            let mut app = whole_app();
            guard(&mut app, nested);
            let what = format!("a guard that reads another actor's {what} in {place}");
            expect_refusal(what, &app, Kind::Action, outside_actor(), broken);
        }
    }
    for (place, nested) in nestings(&forbidden_literal()) {
        let mut app = whole_app();
        guard(&mut app, nested);
        let what = format!("a principal written in {place}");
        expect_refusal(what, &app, scan, writes_kernel_value(), broken);
    }
    for (place, nested) in nestings(&format_call()) {
        let mut app = whole_app();
        the_action(&mut app, "Pay").effects.push(set("code", nested));
        rule_reads(&mut app, "Order", "code");
        let what = format!("a rule that reads a field whose value holds format's text in {place}");
        expect_refusal(what, &app, Kind::Rule, Problem::RuleReadsFormatText, broken);
    }

    // A server-derived field, through every form, from a key and from a field a caller reached.
    for (place, nested) in nestings(&input("part")) {
        let mut app = whole_app();
        the_action(&mut app, "AddItem").effects.push(set("owner", nested));
        let what = format!("a server-derived field set from a caller's key in {place}");
        let problem = Problem::ServerFieldFromCaller(name("owner"));
        expect_refusal(what, &app, Kind::Action, problem, broken);
    }
    for (place, nested) in nestings(&this_field("Order", "code")) {
        let mut app = whole_app();
        the_action(&mut app, "Pay").effects.push(set("owner", nested));
        let what = format!("a server-derived field set from a caller's field in {place}");
        let problem = Problem::ServerFieldFromCaller(name("owner"));
        expect_refusal(what, &app, Kind::Action, problem, broken);
    }
    for (place, nested) in nestings(&input("part")) {
        let mut app = whole_app();
        let Effect::Spawn { fields, .. } = &mut the_action(&mut app, "Attach").effects[0] else {
            unreachable!("the fixture's effect is a spawn")
        };
        fields.insert(name("file"), nested);
        let what = format!("a server-derived field spawned from a caller's key in {place}");
        let problem = Problem::ServerFieldFromCaller(name("file"));
        expect_refusal(what, &app, Kind::Action, problem, broken);
    }
    // What the kernel hands a move may reach one, however deep.
    let mut app = whole_app();
    let from_the_kernel = Expr::If {
        condition: Box::new(filler()),
        then: Box::new(Expr::Context(Context::ActingFor)),
        otherwise: Box::new(Expr::Context(Context::Principal)),
    };
    the_action(&mut app, "Pay").effects.push(set("owner", from_the_kernel));
    if let Err(refusal) = check_app(&app, &CEILINGS) {
        broken.push(format!(
            "a server-derived field set from the principal was refused: {refusal:?}"
        ));
    }

    // Every place in an action.
    for (place, hold) in action_places() {
        for (what, outside) in [("table", another_actors_table()), ("field", another_actors_field())] {
            let what = format!("{place} that reads another actor's {what}");
            expect_refusal(what, &with_place(hold, outside), Kind::Action, outside_actor(), broken);
        }
        let what = format!("a principal written in {place}");
        expect_refusal(
            what,
            &with_place(hold, forbidden_literal()),
            scan,
            writes_kernel_value(),
            broken,
        );
    }

    // Every place in a rule.
    for (place, hold) in rule_places() {
        let what = format!("{place} that reads what the kernel hands a move");
        let context = Expr::Context(Context::Now);
        expect_refusal(
            what,
            &with_place(hold, context),
            Kind::Rule,
            Problem::ContextOutsideAMove,
            broken,
        );
        let what = format!("{place} that calls the format function");
        expect_refusal(
            what,
            &with_place(hold, format_call()),
            Kind::Rule,
            Problem::RuleReadsFormatText,
            broken,
        );
        let what = format!("a principal written in {place}");
        expect_refusal(
            what,
            &with_place(hold, forbidden_literal()),
            scan,
            writes_kernel_value(),
            broken,
        );
    }
    for (place, hold) in actor_rule_places() {
        for (what, outside) in [("table", another_actors_table()), ("field", another_actors_field())] {
            let what = format!("{place} that reads another actor's {what}");
            expect_refusal(what, &with_place(hold, outside), Kind::Rule, outside_actor(), broken);
        }
    }

    // Every other place.
    for (place, kind, hold) in other_places() {
        for (what, outside) in [("table", another_actors_table()), ("field", another_actors_field())] {
            let what = format!("{place} that reads another actor's {what}");
            expect_refusal(what, &with_place(hold, outside), kind, outside_actor(), broken);
        }
        let what = format!("a principal written in {place}");
        expect_refusal(
            what,
            &with_place(hold, forbidden_literal()),
            scan,
            writes_kernel_value(),
            broken,
        );
    }

    // Every value only the kernel knows, however deep in a literal.
    for value in kernel_values() {
        let mut app = whole_app();
        guard(&mut app, Expr::Literal(value.clone()));
        let what = format!("a literal that holds what only the kernel knows, {value:?},");
        expect_refusal(what, &app, scan, writes_kernel_value(), broken);
    }
}

// ---- every outcome's path ----

/// Every follow-on that ends in a typed outcome, with these paths.
fn with_paths() -> Vec<(&'static str, fn(OutcomePaths) -> FollowOn)> {
    vec![
        ("a message", |paths| FollowOn::Message {
            record: name("Customer"),
            action: name("Greet"),
            to: this_field("Order", "customer"),
            input: [(name("note"), number(1))].into(),
            paths,
        }),
        ("a send", |paths| {
            FollowOn::ToOtherApp(AppMessage {
                alias: name("billing"),
                action: name("Invoice"),
                foreign_id: None,
                input: [(name("amount"), number(1))].into(),
                paths,
            })
        }),
        ("an outside call", |paths| FollowOn::OutsideCall {
            destination: name("payments"),
            request: number(1),
            paths,
        }),
        ("a module call", |paths| FollowOn::ModuleCall {
            module: name("score"),
            input: number(1),
            paths: one_each(paths),
        }),
        ("a grant", |paths| {
            FollowOn::Grant(Box::new(GrantChange {
                gives: true,
                holder: this_field("Order", "owner"),
                what: Grantable::Group(GroupRef(name("staff"))),
                scope: None,
                expiry: None,
                budget: None,
                paths,
            }))
        }),
    ]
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

/// A path to this action for this one outcome.
fn one_path(outcome: &str, action: &str) -> OutcomePaths {
    let named = Some(name(action));
    match outcome {
        "applied" => OutcomePaths {
            applied: named,
            ..OutcomePaths::default()
        },
        "failed" => OutcomePaths {
            failed: named,
            ..OutcomePaths::default()
        },
        "unknown" => OutcomePaths {
            unknown: named,
            ..OutcomePaths::default()
        },
        _ => OutcomePaths {
            refused: named,
            ..OutcomePaths::default()
        },
    }
}

/// Each outcome of each follow-on goes on to an action of the sender's own actor, and no other.
fn every_path_of_every_outcome(broken: &mut Vec<String>) {
    for (what, follow_on) in with_paths() {
        for outcome in ["applied", "failed", "unknown", "refused"] {
            let mut app = whole_app();
            close_follows(&mut app, follow_on(one_path(outcome, "Greet")));
            let said = format!("{what} whose {outcome} goes on to another actor's action");
            let problem = Problem::OutsideItsActor(name("Greet"));
            expect_refusal(said, &app, Kind::Action, problem, broken);

            let mut app = whole_app();
            close_follows(&mut app, follow_on(one_path(outcome, "Ghost")));
            let said = format!("{what} whose {outcome} goes on to an undeclared action");
            expect_refusal(said, &app, Kind::Action, Problem::Undeclared(name("Ghost")), broken);

            let mut app = whole_app();
            close_follows(&mut app, follow_on(one_path(outcome, "Settled")));
            if let Err(refusal) = check_app(&app, &CEILINGS) {
                broken.push(format!("{what} whose {outcome} goes on to its own actor was refused: {refusal:?}"));
            }
        }
    }
}

// ---- every type, however deep ----

/// Every type that holds another, once for each place it holds one, with `inner` there.
fn type_nestings(inner: &Type) -> Vec<(&'static str, Type)> {
    let held = || Box::new(inner.clone());
    vec![
        ("a list's item", Type::List(held())),
        ("a set's item", Type::Set(held())),
        ("a map's key", Type::Map(held(), Box::new(Type::Int))),
        ("a map's value", Type::Map(Box::new(Type::Int), held())),
        ("a record's field", Type::Record([(name("a"), inner.clone())].into())),
        ("a sum's payload", Type::Sum([(name("A"), Some(inner.clone()))].into())),
        (
            "an optional's payload",
            Type::Sum([(name("None"), None), (name("Some"), Some(inner.clone()))].into()),
        ),
    ]
}

/// How many places `type_nestings` gives this type. A new type does not build until it is added here.
fn type_places(ty: &Type) -> usize {
    match ty {
        Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Bytes
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => 0,
        Type::List(_) | Type::Set(_) => 1,
        Type::Record(_) => 1,
        Type::Map(..) => 2,
        Type::Sum(_) => 2,
    }
}

fn every_type_nesting(broken: &mut Vec<String>) {
    for (place, ty) in type_nestings(&Type::Principal) {
        let inside = ty.parts();
        if !inside.contains(&&Type::Principal) {
            broken.push(format!("Type::parts leaves out {place}"));
        }
        let same_form = |other: &&(&str, Type)| std::mem::discriminant(&other.1) == std::mem::discriminant(&ty);
        if type_nestings(&Type::Principal).iter().filter(same_form).count() != type_places(&ty) {
            broken.push(format!("type_nestings does not give every place of the type of {place}"));
        }
    }
    // What a caller may not give, wherever it sits and however deep.
    for server_only in [Type::Principal, Type::Blob] {
        let once = type_nestings(&server_only);
        let twice = once.iter().flat_map(|(_, ty)| type_nestings(ty));
        for (place, ty) in once.iter().cloned().chain(twice) {
            let mut app = whole_app();
            the_action(&mut app, "AddItem").input.keys.push(caller_key("claim", ty));
            let what = format!("a key a caller gives that holds {server_only:?} in {place}");
            let problem = Problem::CallerKeyHoldsServerValue(name("claim"));
            expect_refusal(what, &app, Kind::Action, problem, broken);
        }
    }
    // A name no one declared, wherever it sits, in every place a type is written.
    let ghosts = [
        (Type::Id(name("Ghost")), Problem::Undeclared(name("Ghost"))),
        (Type::ForeignId(name("nowhere")), Problem::Undeclared(name("nowhere"))),
    ];
    let places: [(&str, Kind, fn(&mut App, Type)); 6] = [
        ("a field", Kind::Record, |app, ty| {
            the_field(app, "Order", "customer").ty = ty;
        }),
        ("a key", Kind::Action, |app, ty| {
            the_action(app, "Remind")
                .input
                .keys
                .push(server_key("ghost", ty, ServerSource::StoredBytes));
        }),
        ("a contract's input", Kind::ModuleContract, |app, ty| {
            the_contract(app, "score").input = ty;
        }),
        ("a contract's answer", Kind::ModuleContract, |app, ty| {
            the_contract(app, "score").answer = ty;
        }),
        ("a pinned key", Kind::Message, |app, ty| {
            app.imports[0].contract.inputs[0].keys[0].ty = ty;
        }),
        ("a pinned key of a second action", Kind::Message, |app, ty| {
            app.imports[0].contract.inputs.push(PublishedInput {
                action: name("Refund"),
                keys: vec![PublishedKey {
                    name: name("amount"),
                    ty,
                    personal: false,
                }],
            });
        }),
    ];
    for (ghost, problem) in &ghosts {
        for (place, kind, write) in places {
            for (nesting, ty) in type_nestings(ghost) {
                let mut app = whole_app();
                write(&mut app, ty);
                let what = format!("{place} whose type names {ghost:?} in {nesting}");
                expect_refusal(what, &app, kind, problem.clone(), broken);
            }
        }
    }
    // What holds nothing the kernel gives is no server-only value, however it is nested.
    for (place, ty) in type_nestings(&Type::Int) {
        if ty.holds_server_only_value() {
            broken.push(format!("{place} of a number is read as holding what only the kernel gives"));
        }
    }
}

// ---- counting ----

/// What a rule may not count with, each one short of a form in the way an author's would be.
fn counts_outside_the_forms() -> Vec<(&'static str, Expr)> {
    let fold = |over: Expr, start: Expr, body: Expr| Expr::Fold {
        over: Box::new(over),
        start: Box::new(start),
        total: name("sum"),
        bound: name("id"),
        body: Box::new(body),
    };
    let total = || Expr::Bound(name("sum"));
    let field = || row_field("Order", "id", "total");
    let filtered = |op: BindOp| Expr::Bind {
        op,
        over: Box::new(keys_of("Order")),
        bound: name("id"),
        body: Box::new(binary(BinaryOp::Greater, field(), number(0))),
    };
    vec![
        (
            "a fold that multiplies",
            fold(keys_of("Order"), number(0), binary(BinaryOp::Multiply, total(), field())),
        ),
        ("a fold that adds one", fold(keys_of("Order"), number(0), binary(BinaryOp::Add, total(), number(1)))),
        (
            "a fold that adds two fields",
            fold(
                keys_of("Order"),
                number(0),
                binary(BinaryOp::Add, field(), row_field("Order", "id", "ledger_number")),
            ),
        ),
        (
            "a fold of another table's field",
            fold(
                keys_of("Order"),
                number(0),
                binary(BinaryOp::Add, total(), row_field("Customer", "id", "nick")),
            ),
        ),
        (
            "a fold that picks the largest",
            fold(
                keys_of("Order"),
                number(0),
                Expr::If {
                    condition: Box::new(binary(BinaryOp::Greater, field(), total())),
                    then: Box::new(field()),
                    otherwise: Box::new(total()),
                },
            ),
        ),
        (
            "a fold from another count",
            fold(keys_of("Order"), count_of_records("Order"), binary(BinaryOp::Add, total(), field())),
        ),
        (
            "a fold from no number",
            fold(
                keys_of("Order"),
                Expr::Literal(Value::Bool(true)),
                binary(BinaryOp::Add, total(), field()),
            ),
        ),
        (
            "a fold over part of a table",
            fold(filtered(BindOp::Filter), number(0), binary(BinaryOp::Add, total(), field())),
        ),
        (
            "a fold over a literal that reads a table",
            fold(
                Expr::Literal(Value::Set(BTreeSet::new().into())),
                number(0),
                binary(BinaryOp::Add, total(), field()),
            ),
        ),
        ("a count of what a table is mapped to", Expr::Unary(UnaryOp::Size, Box::new(filtered(BindOp::Transform)))),
        (
            "a count of a union of tables",
            Expr::Unary(
                UnaryOp::Size,
                Box::new(binary(BinaryOp::Union, keys_of("Order"), keys_of("Customer"))),
            ),
        ),
        (
            "a count of a list made from a table",
            Expr::Unary(UnaryOp::Length, Box::new(Expr::Many(ManyOp::MakeList, vec![keys_of("Order")]))),
        ),
    ]
}

/// A rule counts only through the closed forms, whatever it wraps them in, and each form is what it says.
fn counting_rules(broken: &mut Vec<String>) {
    for (what, count) in counts_outside_the_forms() {
        let problem = || Problem::CountOutsideTheAggregateForms;
        let holds = |app: &mut App, holds: Expr| {
            the_rule(app, "totals_hold").form = RuleForm::CrossRecord { holds };
        };
        let mut app = whole_app();
        holds(&mut app, count.clone());
        expect_refusal(format!("{what}, in a cross-record rule"), &app, Kind::Rule, problem(), broken);
        for (place, nested) in nestings(&count) {
            // What one of the library's opaque functions reads is refused as its text before anything else
            // reads it.
            if matches!(nested, Expr::Format { .. } | Expr::Digest(_) | Expr::Calendar { .. }) {
                let mut app = whole_app();
                holds(&mut app, nested);
                let what = format!("{what}, in {place}");
                expect_refusal(what, &app, Kind::Rule, Problem::RuleReadsFormatText, broken);
                continue;
            }
            let mut app = whole_app();
            holds(&mut app, nested);
            expect_refusal(format!("{what}, in {place}"), &app, Kind::Rule, problem(), broken);
        }
        let mut app = whole_app();
        the_rule(&mut app, "paid_closes").form = RuleForm::Liveness {
            when: count.clone(),
            leads_to: filler(),
        };
        expect_refusal(format!("{what}, where a liveness rule starts"), &app, Kind::Rule, problem(), broken);
        let mut app = whole_app();
        the_rule(&mut app, "totals_hold").helper_facts.push(HelperFact {
            name: name("fact"),
            holds: count.clone(),
        });
        expect_refusal(format!("{what}, in a helper fact"), &app, Kind::Rule, problem(), broken);
        let mut app = whole_app();
        the_rule(&mut app, "totals_hold").proof_steps.push(ProofStep {
            claim: count.clone(),
            cites: Vec::new(),
        });
        expect_refusal(format!("{what}, in a proof step"), &app, Kind::Rule, problem(), broken);
    }
    let said = Problem::CountOutsideTheAggregateForms.suggestion().unwrap_or_default();
    if !(said.contains("message") && said.contains("index")) {
        broken.push(format!("a refused count must suggest a message or an index, and says {said:?}"));
    }
    if Problem::NoSentence.suggestion().is_some() {
        broken.push("only a refused count has this suggestion".to_string());
    }

    // Each form is itself, and nothing but itself.
    let of_each = [
        (AggregateForm::CountOfRecords, count_of_records("Order")),
        (AggregateForm::CountWhere, count_where("Order")),
        (AggregateForm::SumOfField, sum_of_field("Order", "total")),
    ];
    if of_each.len() != AGGREGATE_FORMS.len() {
        broken.push("every aggregate form is read here".to_string());
    }
    for (form, expr) in of_each {
        if aggregate_form(&expr) != Some(form) {
            broken.push(format!("{expr:?} is the form {form:?}, and reads as {:?}", aggregate_form(&expr)));
        }
        if !AGGREGATE_FORMS.contains(&form) {
            broken.push(format!("AGGREGATE_FORMS leaves out {form:?}"));
        }
        if !matches!(form.proof_method(), ProofMethod::ExploreThenCheckedProof) {
            broken.push(format!("{form:?} goes as a rule goes, and says {:?}", form.proof_method()));
        }
        // After the move, as a step rule reads it, it is the same form.
        let after = next_table_form(&expr);
        if aggregate_form(&after) != Some(form) {
            broken.push(format!("{form:?} over the records after a move reads as {:?}", aggregate_form(&after)));
        }
        // Under another expression it is still counted, and still loads.
        let mut app = whole_app();
        the_rule(&mut app, "totals_hold").form = RuleForm::CrossRecord {
            holds: binary(BinaryOp::LessOrEqual, expr, number(100)),
        };
        if let Err(refusal) = check_app(&app, &CEILINGS) {
            broken.push(format!("a rule that counts through {form:?} was refused: {refusal:?}"));
        }
    }
    // A sum is added either way round.
    let Expr::Fold {
        over,
        start,
        total,
        bound,
        body,
    } = sum_of_field("Order", "total")
    else {
        unreachable!("a sum is a fold")
    };
    let Expr::Binary(op, one, two) = *body else {
        unreachable!("a sum adds")
    };
    let flipped = Expr::Fold {
        over,
        start,
        total,
        bound,
        body: Box::new(Expr::Binary(op, two, one)),
    };
    if aggregate_form(&flipped) != Some(AggregateForm::SumOfField) {
        broken.push("a sum is the same sum added the other way round".to_string());
    }
    // How many items one record's field holds is one stored value, in any rule, and no count of records.
    let row_list = Expr::Unary(UnaryOp::Length, Box::new(row_field("Order", "id", "notes")));
    let row_keys = Expr::Unary(
        UnaryOp::Size,
        Box::new(Expr::Unary(UnaryOp::Keys, Box::new(row_field("Order", "id", "notes")))),
    );
    for one_value in [row_list, row_keys] {
        let mut app = whole_app();
        the_rule(&mut app, "totals_hold").form = RuleForm::CrossRecord {
            holds: Expr::Bind {
                op: BindOp::ForAll,
                over: Box::new(keys_of("Order")),
                bound: name("id"),
                body: Box::new(binary(BinaryOp::LessOrEqual, one_value, number(100))),
            },
        };
        if let Err(refusal) = check_app(&app, &CEILINGS) {
            broken.push(format!("how many items one field holds is no count of records: {refusal:?}"));
        }
    }
    // A guard counts what it likes: this holds rules, which S-VERIFY-03 gives a verdict.
    let mut app = whole_app();
    the_action(&mut app, "Pay").guard[0].condition = binary(
        BinaryOp::Equal,
        Expr::Unary(UnaryOp::Size, Box::new(Expr::Many(ManyOp::MakeSet, vec![keys_of("Item")]))),
        number(1),
    );
    if let Err(refusal) = check_app(&app, &CEILINGS) {
        broken.push(format!("a guard's count over its own actor was refused: {refusal:?}"));
    }
}

/// This form with each table read after the move.
fn next_table_form(expr: &Expr) -> Expr {
    let next = |expr: &Expr| Box::new(next_table_form(expr));
    match expr {
        Expr::Table(record) => Expr::NextTable(record.clone()),
        Expr::Unary(op, one) => Expr::Unary(*op, next(one)),
        Expr::Binary(op, one, two) => Expr::Binary(*op, next(one), next(two)),
        Expr::Field { of, record, field } => Expr::Field {
            of: next(of),
            record: record.clone(),
            field: field.clone(),
        },
        Expr::Bind { op, over, bound, body } => Expr::Bind {
            op: *op,
            over: next(over),
            bound: bound.clone(),
            body: next(body),
        },
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => Expr::Fold {
            over: next(over),
            start: start.clone(),
            total: total.clone(),
            bound: bound.clone(),
            body: next(body),
        },
        other => other.clone(),
    }
}

// ---- requests ----

fn open_order_schema() -> InputSchema {
    let mut app = whole_app();
    the_action(&mut app, "OpenOrder").input.clone()
}

fn server() -> ServerValues {
    ServerValues {
        principal: a_principal(),
        commit_time: Time(Int::from_i128(1_000)),
        stored_bytes: None,
    }
}

fn good_request() -> Vec<(String, Value)> {
    vec![
        ("total".to_string(), int(3)),
        ("code".to_string(), Value::Text("A1".to_string().into())),
        ("email".to_string(), Value::Text("a@example.com".to_string().into())),
        (
            "customer".to_string(),
            Value::Id {
                record: name("Customer"),
                id: OpaqueId::new("c-1".to_string()),
            },
        ),
        ("tags".to_string(), Value::List(vec![Value::Text("new".to_string().into())])),
    ]
}

fn with_key(key: &str, value: Value) -> Vec<(String, Value)> {
    let mut request: Vec<(String, Value)> = good_request().into_iter().filter(|(have, _)| have != key).collect();
    request.push((key.to_string(), value));
    request
}

fn requests(broken: &mut Vec<String>) {
    let schema = open_order_schema();
    match schema.check_request(&good_request(), &server()) {
        Err(refusal) => broken.push(format!("a sound request was refused: {refusal:?}")),
        Ok(checked) => {
            let keys: BTreeSet<&str> = checked.keys().map(Name::as_str).collect();
            let declared: BTreeSet<&str> = schema.keys.iter().map(|key| key.name.as_str()).collect();
            if keys != declared {
                broken.push(format!(
                    "a checked input holds {keys:?}, and its schema declares {declared:?}"
                ));
            }
            let expected = [
                ("total", int(3)),
                ("at", Value::Time(Time(Int::from_i128(1_000)))),
                ("who", Value::Principal(a_principal())),
                ("for_whom", Value::User(OpaqueId::new("person-1".to_string()))),
                ("rate", int(5)),
            ];
            for (key, value) in expected {
                if checked.get(&name(key)) != Some(&value) {
                    broken.push(format!("the checked input's {key} is not what its source gives"));
                }
            }
        }
    }

    let refused =
        |request: Vec<(String, Value)>, key: &str, reason: InputRefusalReason| (request, key.to_string(), reason);
    let mut repeated = good_request();
    repeated.push(("total".to_string(), int(4)));
    let mut left_out = good_request();
    left_out.retain(|(key, _)| key != "email");
    let cases = vec![
        refused(with_key("surprise", int(1)), "surprise", InputRefusalReason::Undeclared),
        // A record's field is no key of its action's input, whatever the name: no same-named write.
        refused(with_key("status", int(1)), "status", InputRefusalReason::Undeclared),
        refused(with_key("owner", int(1)), "owner", InputRefusalReason::Undeclared),
        refused(with_key("created", int(1)), "created", InputRefusalReason::Undeclared),
        refused(with_key("updated", int(1)), "updated", InputRefusalReason::Undeclared),
        refused(with_key("at", int(1)), "at", InputRefusalReason::ServerDerived),
        refused(
            with_key("who", Value::Principal(a_principal())),
            "who",
            InputRefusalReason::ServerDerived,
        ),
        refused(
            with_key("for_whom", int(1)),
            "for_whom",
            InputRefusalReason::ServerDerived,
        ),
        refused(with_key("rate", int(1)), "rate", InputRefusalReason::ServerDerived),
        refused(
            with_key("total", Value::Text("3".to_string().into())),
            "total",
            InputRefusalReason::WrongType,
        ),
        refused(with_key("code", int(1)), "code", InputRefusalReason::WrongType),
        refused(
            with_key("tags", Value::List(vec![int(1)])),
            "tags",
            InputRefusalReason::WrongType,
        ),
        refused(
            with_key(
                "customer",
                Value::Id {
                    record: name("Order"),
                    id: OpaqueId::new("o-1".to_string()),
                },
            ),
            "customer",
            InputRefusalReason::WrongType,
        ),
        refused(repeated, "total", InputRefusalReason::Repeated),
        refused(left_out, "email", InputRefusalReason::Missing),
    ];
    for (request, key, reason) in cases {
        expect_refused(&schema, &request, &server(), &key, reason, broken);
    }

    // Stored bytes come only from the kernel: off the upload route there are none.
    let mut app = whole_app();
    let attach = the_action(&mut app, "Attach").input.clone();
    let part = vec![("part".to_string(), Value::Text("p".to_string().into()))];
    expect_refused(
        &attach,
        &part,
        &server(),
        "file",
        InputRefusalReason::NoServerValue,
        broken,
    );
    let stored = Blob {
        hash: vec![9],
        size: Bytes(4),
    };
    let uploading = ServerValues {
        stored_bytes: Some(stored.clone()),
        ..server()
    };
    let checked = attach.check_request(&part, &uploading);
    if checked.ok().and_then(|input| input.get(&name("file")).cloned()) != Some(Value::Blob(stored.clone())) {
        broken.push("a blob's key does not hold what the kernel computed from the stored bytes".to_string());
    }
    let mut claimed = part.clone();
    claimed.push(("file".to_string(), Value::Blob(stored)));
    expect_refused(
        &attach,
        &claimed,
        &uploading,
        "file",
        InputRefusalReason::ServerDerived,
        broken,
    );

    // A count of milliseconds below zero is of no type (L2-091's negative size).
    let wait = InputSchema {
        keys: vec![caller_key("wait", Type::Milliseconds)],
    };
    let negative = vec![("wait".to_string(), Value::Milliseconds(Int::from_i128(-1)))];
    expect_refused(
        &wait,
        &negative,
        &server(),
        "wait",
        InputRefusalReason::WrongType,
        broken,
    );

    // No person behind the move: an acting-for key has no value, and nothing stands in for one.
    let alone = ServerValues {
        principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_string()), None),
        ..server()
    };
    expect_refused(
        &schema,
        &good_request(),
        &alone,
        "for_whom",
        InputRefusalReason::NoServerValue,
        broken,
    );

    // A wrongly typed value inside a collection is refused like one at the top.
    let collections = InputSchema {
        keys: vec![
            caller_key("set", Type::Set(Box::new(Type::Int))),
            caller_key("map", Type::Map(Box::new(Type::Int), Box::new(Type::Int))),
        ],
    };
    let sound = || {
        vec![
            ("set".to_string(), Value::Set([int(1)].into())),
            ("map".to_string(), Value::Map([(int(1), int(1))].into())),
        ]
    };
    if let Err(refusal) = collections.check_request(&sound(), &server()) {
        broken.push(format!("a sound request of collections was refused: {refusal:?}"));
    }
    let mut in_a_set = sound();
    in_a_set[0].1 = Value::Set([Value::Bool(true)].into());
    expect_refused(
        &collections,
        &in_a_set,
        &server(),
        "set",
        InputRefusalReason::WrongType,
        broken,
    );
    let mut in_a_map = sound();
    in_a_map[1].1 = Value::Map([(int(1), Value::Bool(true))].into());
    expect_refused(
        &collections,
        &in_a_map,
        &server(),
        "map",
        InputRefusalReason::WrongType,
        broken,
    );

    // An optional key may be left out, meaning None. Anything else stays what it was: a required key
    // stays required, a wrong payload stays wrong, and an undeclared key stays refused.
    let optional_int = || Type::Sum([(name("None"), None), (name("Some"), Some(Type::Int))].into());
    let optional = InputSchema {
        keys: vec![caller_key("maybe", optional_int()), caller_key("must", Type::Int)],
    };
    let none = Value::Sum {
        variant: name("None"),
        payload: None,
    };
    let some = |value: Value| Value::Sum {
        variant: name("Some"),
        payload: Some(Box::new(value)),
    };
    let must = ("must".to_string(), int(1));
    match optional.check_request(std::slice::from_ref(&must), &server()) {
        Ok(checked) if checked.get(&name("maybe")) == Some(&none) => {}
        other => broken.push(format!("a left-out optional key must mean None, and got {other:?}")),
    }
    let given = vec![must.clone(), ("maybe".to_string(), some(int(2)))];
    match optional.check_request(&given, &server()) {
        Ok(checked) if checked.get(&name("maybe")) == Some(&some(int(2))) => {}
        other => broken.push(format!("a given optional key must keep its value, and got {other:?}")),
    }
    let cases = [
        (vec![], "must", InputRefusalReason::Missing),
        (
            vec![must.clone(), ("maybe".to_string(), some(Value::Bool(true)))],
            "maybe",
            InputRefusalReason::WrongType,
        ),
        (
            vec![must.clone(), ("surprise".to_string(), none.clone())],
            "surprise",
            InputRefusalReason::Undeclared,
        ),
    ];
    for (request, key, reason) in cases {
        expect_refused(&optional, &request, &server(), key, reason, broken);
    }
    // Only the library's optional type: a sum that merely has a payload-free variant has to be given.
    let not_optional = [
        sum(&["None", "Other"]),
        Type::Sum([(name("None"), None), (name("Some"), None)].into()),
        Type::Sum([(name("None"), Some(Type::Int)), (name("Some"), Some(Type::Int))].into()),
        Type::Sum(
            [
                (name("None"), None),
                (name("Some"), Some(Type::Int)),
                (name("Zed"), None),
            ]
            .into(),
        ),
        // Of the same shape, with other names.
        Type::Sum([(name("Nope"), None), (name("Yes"), Some(Type::Int))].into()),
        Type::Sum([(name("Absent"), None), (name("Some"), Some(Type::Int))].into()),
        Type::Sum([(name("None"), None), (name("Other"), Some(Type::Int))].into()),
        Type::Sum([(name("Empty"), None), (name("Some"), Some(Type::Int))].into()),
    ];
    for ty in not_optional {
        let schema = InputSchema {
            keys: vec![caller_key("maybe", ty)],
        };
        expect_refused(&schema, &[], &server(), "maybe", InputRefusalReason::Missing, broken);
    }
    // So may a follow-on and a send, since each gives what a caller would.
    let mut app = whole_app();
    the_action(&mut app, "Greet")
        .input
        .keys
        .push(caller_key("maybe", optional_int()));
    app.imports[0].contract.inputs[0].keys.push(PublishedKey {
        name: name("maybe"),
        ty: optional_int(),
        personal: false,
    });
    if let Err(refusal) = check_app(&app, &CEILINGS) {
        broken.push(format!(
            "a follow-on that leaves out an optional key was refused: {refusal:?}"
        ));
    }

    // A value nested past the limit is a typed refusal, not a crash.
    let mut deep_type = Type::Int;
    let mut deep_value = int(1);
    for _ in 0..levels_past_the_limit() {
        deep_type = Type::List(Box::new(deep_type));
        deep_value = Value::List(vec![deep_value]);
    }
    let deep_schema = InputSchema {
        keys: vec![caller_key("deep", deep_type)],
    };
    let deep_request = vec![("deep".to_string(), deep_value)];
    expect_refused(
        &deep_schema,
        &deep_request,
        &server(),
        "deep",
        InputRefusalReason::Limit(too_deep()),
        broken,
    );
}

fn expect_refused(
    schema: &InputSchema,
    request: &[(String, Value)],
    server: &ServerValues,
    key: &str,
    reason: InputRefusalReason,
    broken: &mut Vec<String>,
) {
    let expected = InputRefusal {
        key: key.to_string(),
        reason,
    };
    match schema.check_request(request, server) {
        Ok(_) => broken.push(format!("a request was let through that must get {expected:?}")),
        Err(refusal) if refusal == expected => {}
        Err(refusal) => broken.push(format!("a request got {refusal:?} and must get {expected:?}")),
    }
}

// ---- values ----

fn values(broken: &mut Vec<String>) {
    // One stated store encoding: sign and magnitude, each number in one form.
    for number in [0_i128, 1, -1, 255, 256, -256, i128::MAX, i128::MIN + 1] {
        let held = Int::from_i128(number);
        let back = Int::from_store_bytes(&held.to_store_bytes());
        if back.as_ref() != Ok(&held) {
            broken.push(format!("{number} does not come back from its store encoding"));
        }
    }
    let expected: [(i128, &[u8]); 4] = [(0, &[0]), (1, &[0, 1]), (-1, &[1, 1]), (256, &[0, 1, 0])];
    for (number, bytes) in expected {
        if Int::from_i128(number).to_store_bytes() != bytes {
            broken.push(format!("{number}'s store encoding is not sign and magnitude"));
        }
    }
    let not_canonical: [&[u8]; 5] = [&[], &[2], &[1], &[0, 0], &[1, 0, 1]];
    for bytes in not_canonical {
        if Int::from_store_bytes(bytes).is_ok() {
            broken.push(format!("{bytes:?} is no number's one form, and it was read as one"));
        }
    }
    let in_order = [-256_i128, -255, -1, 0, 1, 255, 256];
    for pair in in_order.windows(2) {
        if Int::from_i128(pair[0]) >= Int::from_i128(pair[1]) {
            broken.push(format!("{} and {} are out of the numbers' order", pair[0], pair[1]));
        }
    }

    // Each value has one type.
    let of_each = [
        (Type::Bool, Value::Bool(true)),
        (Type::Int, int(1)),
        (Type::Text, Value::Text(String::new().into())),
        (Type::Time, Value::Time(Time(Int::from_i128(1)))),
        (Type::Milliseconds, Value::Milliseconds(Int::from_i128(1))),
        (
            Type::Blob,
            Value::Blob(Blob {
                hash: vec![1],
                size: Bytes(1),
            }),
        ),
        (
            Type::Record([(name("a"), Type::Int)].into()),
            Value::Record([(name("a"), int(1))].into()),
        ),
        (Type::List(Box::new(Type::Int)), Value::List(vec![int(1)])),
        (Type::Set(Box::new(Type::Int)), Value::Set([int(1)].into())),
        (
            Type::Map(Box::new(Type::Int), Box::new(Type::Int)),
            Value::Map([(int(1), int(1))].into()),
        ),
        (
            sum(&["A"]),
            Value::Sum {
                variant: name("A"),
                payload: None,
            },
        ),
        (
            Type::Id(name("Order")),
            Value::Id {
                record: name("Order"),
                id: OpaqueId::new("o".to_string()),
            },
        ),
        (
            Type::ForeignId(name("billing")),
            Value::ForeignId {
                alias: name("billing"),
                id: OpaqueId::new("o".to_string()),
            },
        ),
        (Type::User, Value::User(OpaqueId::new("u".to_string()))),
        (Type::Principal, Value::Principal(a_principal())),
    ];
    let depth = || DepthLeft::of(RECURSION);
    for (one, (ty, _)) in of_each.iter().enumerate() {
        for (other, (_, value)) in of_each.iter().enumerate() {
            let fits = value.conforms_to(ty, depth()) == Ok(true);
            if fits != (one == other) {
                broken.push(format!("{value:?} against {ty:?} says {fits}"));
            }
        }
    }
    // A sum's payload is its variant's type, and a record has exactly its fields.
    let optional = Type::Sum([(name("Some"), Some(Type::Int)), (name("None"), None)].into());
    let with_payload = |payload: Option<Box<Value>>| Value::Sum {
        variant: name("Some"),
        payload,
    };
    let wrong_shapes = [
        (optional.clone(), with_payload(None)),
        (optional.clone(), with_payload(Some(Box::new(Value::Bool(true))))),
        (
            optional.clone(),
            Value::Sum {
                variant: name("Other"),
                payload: None,
            },
        ),
        // A payload on a variant that holds none.
        (
            optional,
            Value::Sum {
                variant: name("None"),
                payload: Some(Box::new(int(1))),
            },
        ),
        // An id is of its own record type, and a foreign id of its own alias.
        (
            Type::ForeignId(name("billing")),
            Value::ForeignId {
                alias: name("shipping"),
                id: OpaqueId::new("o".to_string()),
            },
        ),
        (
            Type::Id(name("Order")),
            Value::Id {
                record: name("Customer"),
                id: OpaqueId::new("o".to_string()),
            },
        ),
        (
            Type::Record([(name("a"), Type::Int)].into()),
            Value::Record([(name("a"), int(1)), (name("b"), int(1))].into()),
        ),
        (
            Type::Record([(name("a"), Type::Int)].into()),
            Value::Record([(name("b"), int(1))].into()),
        ),
        (
            Type::Record([(name("a"), Type::Int)].into()),
            Value::Record([(name("a"), Value::Bool(true))].into()),
        ),
        // A wrongly typed value nested in a collection is as wrong as one at the top.
        (
            Type::List(Box::new(Type::Int)),
            Value::List(vec![int(1), Value::Bool(true)]),
        ),
        (
            Type::Set(Box::new(Type::Int)),
            Value::Set([int(1), Value::Bool(true)].into()),
        ),
        (
            Type::Map(Box::new(Type::Int), Box::new(Type::Int)),
            Value::Map([(Value::Bool(true), int(1))].into()),
        ),
        (
            Type::Map(Box::new(Type::Int), Box::new(Type::Int)),
            Value::Map([(int(1), Value::Bool(true))].into()),
        ),
    ];
    for (ty, value) in wrong_shapes {
        if value.conforms_to(&ty, depth()) != Ok(false) {
            broken.push(format!("{value:?} must not fit {ty:?}"));
        }
    }
    for bad in ["", "1a", "a b", "a-b", "a.b", "a::b"] {
        if Name::parse(bad).is_ok() {
            broken.push(format!("{bad:?} was read as a declared name"));
        }
    }
}

// ---- the JSON table ----

fn text(value: &str) -> Json {
    Json::Text(value.to_string())
}

fn json_number(value: i128) -> Json {
    Json::Number(Int::from_i128(value))
}

/// S-IR-06's table, type by type, both ways.
fn json_table(broken: &mut Vec<String>) {
    let depth = || DepthLeft::of(RECURSION);
    let id = |id: &str| OpaqueId::new(id.to_string());
    let some = |value: Value| Value::Sum {
        variant: name("Some"),
        payload: Some(Box::new(value)),
    };
    let none = Value::Sum {
        variant: name("None"),
        payload: None,
    };
    let optional = Type::Sum([(name("None"), None), (name("Some"), Some(Type::Int))].into());
    let rows: Vec<(Type, Value, Json)> = vec![
        (Type::Bool, Value::Bool(true), Json::Bool(true)),
        (Type::Bool, Value::Bool(false), Json::Bool(false)),
        (Type::Int, int(-3), json_number(-3)),
        (Type::Int, int(i128::MAX), json_number(i128::MAX)),
        (Type::Text, Value::Text("a".to_string().into()), text("a")),
        (Type::Time, Value::Time(Time(Int::from_i128(5))), json_number(5)),
        (Type::Milliseconds, Value::Milliseconds(Int::from_i128(7)), json_number(7)),
        (
            Type::Record([(name("a"), Type::Int), (name("b"), Type::Text)].into()),
            Value::Record([(name("a"), int(1)), (name("b"), Value::Text("x".to_string().into()))].into()),
            Json::Object(vec![("a".to_string(), json_number(1)), ("b".to_string(), text("x"))]),
        ),
        (
            Type::List(Box::new(Type::Int)),
            Value::List(vec![int(2), int(1), int(2)]),
            Json::Array(vec![json_number(2), json_number(1), json_number(2)]),
        ),
        (
            Type::Set(Box::new(Type::Int)),
            Value::Set([int(2), int(1)].into()),
            Json::Array(vec![json_number(1), json_number(2)]),
        ),
        (
            Type::Map(Box::new(Type::Int), Box::new(Type::Text)),
            Value::Map([(int(2), Value::Text("b".to_string().into())), (int(1), Value::Text("a".to_string().into()))].into()),
            Json::Array(vec![
                Json::Array(vec![json_number(1), text("a")]),
                Json::Array(vec![json_number(2), text("b")]),
            ]),
        ),
        (optional.clone(), none.clone(), text("None")),
        (
            optional.clone(),
            some(int(4)),
            Json::Object(vec![("Some".to_string(), json_number(4))]),
        ),
        (
            Type::Id(name("Order")),
            Value::Id {
                record: name("Order"),
                id: id("o-1"),
            },
            text("o-1"),
        ),
        (
            Type::ForeignId(name("billing")),
            Value::ForeignId {
                alias: name("billing"),
                id: id("f-1"),
            },
            text("f-1"),
        ),
        (Type::User, Value::User(id("u-1")), text("u-1")),
    ];
    for (ty, value, form) in &rows {
        match to_json(value, depth()) {
            Ok(said) if said == *form => {}
            other => broken.push(format!("{value:?} must have the JSON form {form:?}, and has {other:?}")),
        }
        match from_json(form, ty, depth()) {
            Ok(said) if said == *value => {
                if said.conforms_to(ty, depth()) != Ok(true) {
                    broken.push(format!("{form:?} read as {ty:?} gives a value of no such type"));
                }
            }
            other => broken.push(format!("{form:?} must read as {value:?} of {ty:?}, and gives {other:?}")),
        }
    }
    // What only the kernel gives leaves in its form and never comes back in.
    let blob = Value::Blob(Blob {
        hash: vec![0x0a, 0xff],
        size: Bytes(4),
    });
    let blob_form = Json::Object(vec![("hash".to_string(), text("0aff")), ("size".to_string(), json_number(4))]);
    let principal = Value::Principal(a_principal());
    let principal_form = Json::Object(vec![
        ("kind".to_string(), text("person")),
        ("id".to_string(), text("person-1")),
        ("acting_for".to_string(), text("person-1")),
    ]);
    for (ty, value, form) in [(Type::Blob, blob, blob_form), (Type::Principal, principal, principal_form)] {
        match to_json(&value, depth()) {
            Ok(said) if said == form => {}
            other => broken.push(format!("{value:?} must have the JSON form {form:?}, and has {other:?}")),
        }
        let inside = Type::List(Box::new(ty.clone()));
        for (expected, given) in [(&ty, form.clone()), (&inside, Json::Array(vec![form.clone()]))] {
            if from_json(&given, expected, depth()) != Err(JsonRefusal::OnlyTheKernelGives) {
                broken.push(format!("{given:?} was read as {expected:?}, which only the kernel gives"));
            }
        }
    }
    // What is no value of its type is refused, each for its reason.
    let record_of_a = Type::Record([(name("a"), Type::Int)].into());
    let set_of_int = Type::Set(Box::new(Type::Int));
    let map_of_int = Type::Map(Box::new(Type::Int), Box::new(Type::Int));
    let pair = |key: i128, value: i128| Json::Array(vec![json_number(key), json_number(value)]);
    let refused: Vec<(Type, Json, JsonRefusal)> = vec![
        (Type::Bool, json_number(1), JsonRefusal::NotOfItsType),
        (Type::Bool, text("true"), JsonRefusal::NotOfItsType),
        (Type::Int, text("1"), JsonRefusal::NotOfItsType),
        (Type::Int, Json::Bool(true), JsonRefusal::NotOfItsType),
        (Type::Text, json_number(1), JsonRefusal::NotOfItsType),
        (Type::Time, text("1"), JsonRefusal::NotOfItsType),
        (Type::Milliseconds, json_number(-1), JsonRefusal::NotOfItsType),
        (Type::User, json_number(1), JsonRefusal::NotOfItsType),
        (Type::Id(name("Order")), json_number(1), JsonRefusal::NotOfItsType),
        (Type::ForeignId(name("billing")), json_number(1), JsonRefusal::NotOfItsType),
        (Type::List(Box::new(Type::Int)), json_number(1), JsonRefusal::NotOfItsType),
        (Type::List(Box::new(Type::Int)), Json::Array(vec![text("1")]), JsonRefusal::NotOfItsType),
        (set_of_int.clone(), json_number(1), JsonRefusal::NotOfItsType),
        (
            set_of_int.clone(),
            Json::Array(vec![json_number(1), json_number(1)]),
            JsonRefusal::Repeated,
        ),
        (map_of_int.clone(), Json::Array(vec![json_number(1)]), JsonRefusal::NotOfItsType),
        (
            map_of_int.clone(),
            Json::Array(vec![Json::Array(vec![json_number(1)])]),
            JsonRefusal::NotOfItsType,
        ),
        (map_of_int.clone(), Json::Array(vec![pair(1, 1), pair(1, 2)]), JsonRefusal::Repeated),
        (record_of_a.clone(), json_number(1), JsonRefusal::NotOfItsType),
        (
            record_of_a.clone(),
            Json::Object(vec![("a".to_string(), json_number(1)), ("b".to_string(), json_number(1))]),
            JsonRefusal::UndeclaredKey("b".to_string()),
        ),
        (record_of_a.clone(), Json::Object(Vec::new()), JsonRefusal::MissingKey(name("a"))),
        (
            record_of_a.clone(),
            Json::Object(vec![("a".to_string(), json_number(1)), ("a".to_string(), json_number(2))]),
            JsonRefusal::Repeated,
        ),
        (optional.clone(), text("Other"), JsonRefusal::NotOfItsType),
        (optional.clone(), text("Some"), JsonRefusal::NotOfItsType),
        (
            optional.clone(),
            Json::Object(vec![("None".to_string(), json_number(1))]),
            JsonRefusal::NotOfItsType,
        ),
        (optional.clone(), Json::Object(Vec::new()), JsonRefusal::NotOfItsType),
        (
            optional.clone(),
            Json::Object(vec![("Some".to_string(), json_number(1)), ("Some".to_string(), json_number(2))]),
            JsonRefusal::NotOfItsType,
        ),
        (
            optional.clone(),
            Json::Object(vec![("Some".to_string(), text("1"))]),
            JsonRefusal::NotOfItsType,
        ),
    ];
    for (ty, form, reason) in refused {
        let said = from_json(&form, &ty, depth());
        if said != Err(reason.clone()) {
            broken.push(format!("{form:?} as {ty:?} must be refused as {reason:?}, and gives {said:?}"));
        }
    }
    // No type's form is null.
    let mut every_type: Vec<Type> = vec![
        Type::Bool,
        Type::Int,
        Type::Text,
        Type::Time,
        Type::Milliseconds,
        Type::Id(name("Order")),
        Type::ForeignId(name("billing")),
        Type::User,
    ];
    every_type.extend(type_nestings(&Type::Int).into_iter().map(|(_, ty)| ty));
    for ty in every_type {
        if from_json(&Json::Null, &ty, depth()).is_ok() {
            broken.push(format!("null was read as {ty:?}, and it is no type's form"));
        }
    }
    // A value nested past the limit is a typed refusal, both ways, not a crash.
    let mut deep_type = Type::Int;
    let mut deep_value = int(1);
    let mut deep_form = json_number(1);
    for _ in 0..levels_past_the_limit() {
        deep_type = Type::List(Box::new(deep_type));
        deep_value = Value::List(vec![deep_value]);
        deep_form = Json::Array(vec![deep_form]);
    }
    if to_json(&deep_value, depth()) != Err(too_deep()) {
        broken.push("a value nested past the limit must be refused, on its way out".to_string());
    }
    if from_json(&deep_form, &deep_type, depth()) != Err(JsonRefusal::Limit(too_deep())) {
        broken.push("a value nested past the limit must be refused, on its way in".to_string());
    }

    // A field that keeps a text form has its number's digits, both ways, and a plain one the table's.
    let numbers = [
        (Type::Int, int(-12)),
        (Type::Int, int(0)),
        (Type::Time, Value::Time(Time(Int::from_i128(12)))),
        (Type::Milliseconds, Value::Milliseconds(Int::from_i128(12))),
    ];
    let order = name("Order");
    // The whole app with one more number field, marked or not.
    let with_number = |ty: &Type, marked: bool| {
        let mut app = whole_app();
        the_record(&mut app, "Order").fields.push(field("n", ty.clone()));
        if marked {
            app.integrations.push(Integration::Mark(WireHint::KeepsTextForm {
                record: name("Order"),
                field: name("n"),
            }));
        }
        app
    };
    for (ty, value) in numbers {
        let number = field("n", ty.clone());
        let plain = with_number(&ty, false);
        let marked = with_number(&ty, true);
        let digits = match &value {
            Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => number.to_decimal(),
            other => unreachable!("{other:?} is a number here"),
        };
        match field_to_json(&marked, &order, &number, &value) {
            Ok(Some(said)) if said == text(&digits) => {}
            other => broken.push(format!("{value:?} that keeps a text form must be {digits:?}, and is {other:?}")),
        }
        match field_from_json(&marked, &order, &number, &text(&digits)) {
            Ok(said) if said == value => {}
            other => broken.push(format!("{digits:?} must read as {value:?}, and gives {other:?}")),
        }
        if let Ok(Some(Json::Text(_))) = field_to_json(&plain, &order, &number, &value) {
            broken.push(format!("{value:?} with no mark must have the table's form, and has text"));
        }
        if let Ok(Some(form)) = field_to_json(&marked, &order, &number, &value)
            && field_from_json(&plain, &order, &number, &form).is_ok()
        {
            broken.push(format!("{form:?} read as {ty:?} with no mark, and it holds a number's digits"));
        }
        if let Ok(Some(form)) = field_to_json(&plain, &order, &number, &value)
            && field_from_json(&marked, &order, &number, &form).is_ok()
        {
            broken.push(format!("{form:?} read as a field that keeps a text form, and it is a number"));
        }
        // The mark is this field's, of this record type's, and no other's.
        if field_from_json(&marked, &name("Customer"), &number, &text(&digits)).is_ok() {
            broken.push(format!("{digits:?} read as text on a record type with no mark"));
        }
    }
    let millis = field("n", Type::Milliseconds);
    let marked_millis = with_number(&Type::Milliseconds, true);
    if field_from_json(&marked_millis, &order, &millis, &text("-1")) != Err(JsonRefusal::NotOfItsType) {
        broken.push("a count of milliseconds below zero is of no type, in text too".to_string());
    }

    // A number has one decimal form, and comes back from it whatever its size.
    for number in [0_i128, 1, -1, 9, 10, 255, 256, -256, 1_000_000, i128::MAX, i128::MIN + 1] {
        let held = Int::from_i128(number);
        if held.to_decimal() != number.to_string() {
            broken.push(format!("{number} is written {:?}", held.to_decimal()));
        }
        if Int::from_decimal(&number.to_string()).as_ref() != Ok(&held) {
            broken.push(format!("{number} does not come back from its digits"));
        }
    }
    let many_digits = "1".repeat(usize::try_from(DECIMAL_DIGITS.value().0).expect("the limit fits") + 1);
    let not_one_form = ["", "-", "+1", "01", "-0", "-01", "1a", " 1", "1 ", "1.5"];
    for bad in not_one_form {
        if !matches!(Int::from_decimal(bad), Err(InputError::Malformed { .. })) {
            broken.push(format!("{bad:?} is no number's one form, and it was read as one"));
        }
    }
    if !matches!(Int::from_decimal(&many_digits), Err(InputError::Limit(_))) {
        broken.push("a number past the limit on its digits must be refused before it is read".to_string());
    }
}

// ---- an input as a route hands it ----

/// S-IR-06 on a request's values as a route hands them on, each JSON form as it came and read with no type, so a number
/// is an `Int`, a string a `Text`, an array a `List` and an object a `Record`: each key's type reads it with the kernel's
/// own `as_its_type` and `key_as_its_type`, and v2's schema check takes or refuses what they give. An optional value
/// has one form both ways (decision 191 (q)): where a key holds it, an input key or a record's field, what it holds, or
/// the key left out for `None`, so the table's `{"Some": v}` and `"None"` are refused there unless what it holds reads
/// them as itself, as text and an id read `"None"`. Where no key holds it, in a list or as an option's own value, it
/// keeps the sum's form. No key takes null, and an answer writes each optional field as what it holds or not at all.
fn inputs_as_they_come(broken: &mut Vec<String>) {
    let depth = || DepthLeft::of(RECURSION);
    let optional = |held: Type| Type::Sum([(name("None"), None), (name("Some"), Some(held))].into());
    let some = |value: Value| Value::Sum {
        variant: name("Some"),
        payload: Some(Box::new(value)),
    };
    let none = Value::Sum {
        variant: name("None"),
        payload: None,
    };
    let words = |value: &str| Value::Text(value.to_string().into());
    // The table's `{"Some": <payload>}`, as a route hands it on.
    let some_form = |value: Value| Value::Record([(name("Some"), value)].into());
    let field_a = |value: Value| Value::Record([(name("a"), value)].into());
    let opt_int = optional(Type::Int);
    let opt_text = optional(Type::Text);
    let opt_order = optional(Type::Id(name("Order")));
    let opt_opt_int = optional(opt_int.clone());
    let record_of_opt = Type::Record([(name("a"), opt_int.clone())].into());
    let list_of_opt = Type::List(Box::new(opt_int.clone()));
    let order_one = Value::Id {
        record: name("Order"),
        id: OpaqueId::new("o-1".to_string()),
    };
    // Each value as it came, the key's type, and what the key then holds, or none where it must be refused.
    let rows: Vec<(&str, Type, Value, Option<Value>)> = vec![
        ("a bare number, in an option of a number", opt_int.clone(), int(4), Some(some(int(4)))),
        ("the table's Some, in an option of a number", opt_int.clone(), some_form(int(4)), None),
        ("the table's None, in an option of a number", opt_int.clone(), words("None"), None),
        ("a bare string, in an option of a number", opt_int.clone(), words("4"), None),
        ("a bare boolean, in an option of a number", opt_int.clone(), Value::Bool(true), None),
        ("a bare string, in an option of text", opt_text.clone(), words("a"), Some(some(words("a")))),
        ("the string None, in an option of text", opt_text.clone(), words("None"), Some(some(words("None")))),
        ("the string Some, in an option of text", opt_text.clone(), words("Some"), Some(some(words("Some")))),
        ("the table's Some, in an option of text", opt_text.clone(), some_form(words("a")), None),
        ("a bare number, in an option of text", opt_text.clone(), int(4), None),
        ("a None the kernel holds, in an option of text", opt_text.clone(), none.clone(), Some(none.clone())),
        ("a bare id, in an option of an id", opt_order.clone(), words("o-1"), Some(some(order_one))),
        (
            "the string None, in an option of an id",
            opt_order.clone(),
            words("None"),
            Some(some(Value::Id {
                record: name("Order"),
                id: OpaqueId::new("None".to_string()),
            })),
        ),
        ("a bare number, in an option of an option", opt_opt_int.clone(), int(4), None),
        ("the inner Some, in an option of an option", opt_opt_int.clone(), some_form(int(4)), Some(some(some(int(4))))),
        ("the inner None, in an option of an option", opt_opt_int.clone(), words("None"), Some(some(none.clone()))),
        ("two Somes, in an option of an option", opt_opt_int.clone(), some_form(some_form(int(4))), None),
        ("a bare number, in a record's optional field", record_of_opt.clone(), field_a(int(4)), Some(field_a(some(int(4))))),
        ("the table's form, in a record's optional field", record_of_opt.clone(), field_a(some_form(int(4))), None),
        (
            "a record's optional field left out",
            record_of_opt.clone(),
            Value::Record(BTreeMap::new().into()),
            Some(field_a(none.clone())),
        ),
        ("a bare number, in a list of options", list_of_opt.clone(), Value::List(vec![int(4)]), None),
        (
            "the sum's form, in a list of options",
            list_of_opt.clone(),
            Value::List(vec![some_form(int(4))]),
            Some(Value::List(vec![some(int(4))])),
        ),
        ("a string, as a number", Type::Int, words("4"), None),
        ("a number, as text", Type::Text, int(4), None),
        ("a string, as text", Type::Text, words("None"), Some(words("None"))),
    ];
    for (what, ty, came, holds) in rows {
        let schema = InputSchema {
            keys: vec![caller_key("k", ty.clone())],
        };
        let request = vec![("k".to_string(), as_its_type(came, &ty))];
        match (holds, schema.check_request(&request, &server())) {
            (Some(value), Ok(checked)) if checked.get(&name("k")) == Some(&value) => {}
            (Some(value), said) => broken.push(format!("{what} must hold {value:?}, and gives {said:?}")),
            (None, said) => {
                let expected = InputRefusal {
                    key: "k".to_string(),
                    reason: InputRefusalReason::WrongType,
                };
                if said.as_ref().err() != Some(&expected) {
                    broken.push(format!("{what} must be refused as {expected:?}, and gives {said:?}"));
                }
            }
        }
    }
    // An option of text is None only when its key is left out.
    let schema = InputSchema {
        keys: vec![caller_key("k", opt_text.clone())],
    };
    match schema.check_request(&[], &server()) {
        Ok(checked) if checked.get(&name("k")) == Some(&none) => {}
        said => broken.push(format!("a left-out option of text must mean None, and gives {said:?}")),
    }
    // No key takes null.
    for ty in [&opt_int, &opt_text, &opt_order, &opt_opt_int] {
        if from_json(&Json::Null, ty, depth()).is_ok() || key_from_json(&Json::Null, ty, depth()).is_ok() {
            broken.push(format!("null was read as {ty:?}, and it is no form of an input key"));
        }
    }
    answers_write_one_form(broken);
    // A key that sets a field keeping a text form reads by that field's rule, and any other key by its type.
    let with_n = |marked: bool| {
        let mut app = whole_app();
        the_record(&mut app, "Order").fields.push(field("n", Type::Int));
        if marked {
            app.integrations.push(Integration::Mark(WireHint::KeepsTextForm {
                record: name("Order"),
                field: name("n"),
            }));
        }
        app
    };
    let (marked, plain) = (with_n(true), with_n(false));
    let mut app_of_the_action = whole_app();
    let opening = the_action(&mut app_of_the_action, "OpenOrder").clone();
    let by_field = [
        ("its digits, for a field that keeps a text form", &marked, caller_key("n", Type::Int), words("12"), int(12)),
        ("its digits, for a field with no mark", &plain, caller_key("n", Type::Int), words("12"), words("12")),
        ("a text key, on an app with the mark", &marked, caller_key("code", Type::Text), words("12"), words("12")),
        ("a bare number, in an optional key", &marked, caller_key("n", opt_int.clone()), int(4), some(int(4))),
    ];
    for (what, app, key, came, holds) in by_field {
        let said = key_as_its_type(app, &opening, &key, came);
        if said != holds {
            broken.push(format!("{what} must read as {holds:?}, and reads as {said:?}"));
        }
    }
}

/// An answer writes each optional field as what it holds, or leaves its key out for `None`, by the one writer the API
/// answers a read and a record's history with (`fields_to_json`, S-IR-06, decision 191 (q)), at any depth of a record,
/// while an option no key holds keeps the sum's form. Each answer reads back as the record it came from.
fn answers_write_one_form(broken: &mut Vec<String>) {
    let depth = || DepthLeft::of(RECURSION);
    let optional = |held: Type| Type::Sum([(name("None"), None), (name("Some"), Some(held))].into());
    let some = |value: Value| Value::Sum {
        variant: name("Some"),
        payload: Some(Box::new(value)),
    };
    let none = Value::Sum {
        variant: name("None"),
        payload: None,
    };
    let words = |value: &str| Value::Text(value.to_string().into());
    let opt_int = optional(Type::Int);
    let inner = Type::Record([(name("a"), opt_int.clone())].into());
    let declared = [
        ("note", optional(Type::Text)),
        ("count", opt_int.clone()),
        ("twice", optional(opt_int.clone())),
        ("inner", inner.clone()),
        ("many", Type::List(Box::new(opt_int.clone()))),
        ("held", optional(inner.clone())),
    ];
    let mut app = whole_app();
    let order = name("Order");
    for (field_name, ty) in &declared {
        the_record(&mut app, "Order").fields.push(field(field_name, ty.clone()));
    }
    let field_a = |value: Value| Value::Record([(name("a"), value)].into());
    let object = |pairs: Vec<(&str, Json)>| Json::Object(pairs.into_iter().map(|(key, held)| (key.to_string(), held)).collect());
    let some_json = |held: Json| object(vec![("Some", held)]);
    // Each record's optional fields, and the object an answer writes of them.
    let cases: Vec<(&str, Vec<(&str, Value)>, Json)> = vec![
        (
            "each option a Some",
            vec![
                ("note", some(words("None"))),
                ("count", some(int(4))),
                ("twice", some(some(int(5)))),
                ("inner", field_a(some(int(6)))),
                ("many", Value::List(vec![some(int(7)), none.clone()])),
                ("held", some(field_a(some(int(8))))),
            ],
            object(vec![
                ("count", json_number(4)),
                ("held", object(vec![("a", json_number(8))])),
                ("inner", object(vec![("a", json_number(6))])),
                ("many", Json::Array(vec![some_json(json_number(7)), text("None")])),
                ("note", text("None")),
                ("twice", some_json(json_number(5))),
            ]),
        ),
        (
            "each option a None",
            vec![
                ("note", none.clone()),
                ("count", none.clone()),
                ("twice", none.clone()),
                ("inner", field_a(none.clone())),
                ("many", Value::List(vec![none.clone()])),
                ("held", none.clone()),
            ],
            object(vec![("inner", object(Vec::new())), ("many", Json::Array(vec![text("None")]))]),
        ),
        (
            "an option of an option holding a None",
            vec![("twice", some(none.clone()))],
            object(vec![("twice", text("None"))]),
        ),
    ];
    for (what, fields, form) in cases {
        let fields: BTreeMap<Name, Value> = fields.into_iter().map(|(key, value)| (name(key), value)).collect();
        match fields_to_json(Some(&app), &order, &fields) {
            Ok(said) if said == form => {}
            said => broken.push(format!("an answer with {what} must write {form:?}, and writes {said:?}")),
        }
        // What the answer wrote reads back as the record, a left-out key as None.
        let types: BTreeMap<Name, Type> = declared
            .iter()
            .filter(|(key, _)| fields.contains_key(&name(key)))
            .map(|(key, ty)| (name(key), ty.clone()))
            .collect();
        let whole = Type::Record(types.into());
        match from_json(&form, &whole, depth()) {
            Ok(Value::Record(read)) if read.iter().all(|(key, value)| fields.get(key) == Some(value)) => {}
            said => broken.push(format!("the answer with {what} must read back as its record, and reads as {said:?}")),
        }
        for (key, value) in &fields {
            let Some(declared_field) = app.record(&order).and_then(|record| record.fields.iter().find(|one| &one.name == key)) else {
                continue;
            };
            let written = field_to_json(&app, &order, declared_field, value);
            let wanted = match &form {
                Json::Object(pairs) => pairs.iter().find(|(held, _)| held == key.as_str()).map(|(_, held)| held.clone()),
                Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
            };
            if written != Ok(wanted.clone()) {
                broken.push(format!("the field {key:?} of {what} must write {wanted:?}, and writes {written:?}"));
            }
        }
    }
    // A wrapped form under a key is no form of the option there, and a record refuses it naming nothing else.
    let wrapped = [
        (optional(Type::Int), some_json(json_number(4))),
        (optional(Type::Int), text("None")),
        (inner.clone(), object(vec![("a", some_json(json_number(4)))])),
        (inner.clone(), object(vec![("a", text("None"))])),
    ];
    for (ty, form) in wrapped {
        let read = match &ty {
            Type::Record(_) => from_json(&form, &ty, depth()),
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Sum(_)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => key_from_json(&form, &ty, depth()),
        };
        if read != Err(JsonRefusal::NotOfItsType) {
            broken.push(format!("{form:?} under a key of {ty:?} must be refused as no form of it, and reads as {read:?}"));
        }
    }
    // A value's form is the table's, but for the options a record's keys hold: an option no key holds, as an item of a
    // list or a set, a map's key or value, a variant's payload or an option's own value, keeps the sum's form, an option
    // of text's Some("None") included, both ways.
    let opt_text = optional(Type::Text);
    let within = Type::Sum([(name("Within"), Some(opt_int.clone()))].into());
    let written = [
        (opt_int.clone(), some(int(4)), some_json(json_number(4))),
        (inner.clone(), field_a(some(int(3))), object(vec![("a", json_number(3))])),
        (
            Type::List(Box::new(inner.clone())),
            Value::List(vec![field_a(none.clone())]),
            Json::Array(vec![object(Vec::new())]),
        ),
        (
            Type::List(Box::new(opt_text.clone())),
            Value::List(vec![some(words("None")), none.clone()]),
            Json::Array(vec![some_json(text("None")), text("None")]),
        ),
        (
            Type::Set(Box::new(opt_int.clone())),
            Value::Set([some(int(1))].into()),
            Json::Array(vec![some_json(json_number(1))]),
        ),
        (
            Type::Map(Box::new(opt_int.clone()), Box::new(opt_text.clone())),
            Value::Map([(some(int(1)), none.clone())].into()),
            Json::Array(vec![Json::Array(vec![some_json(json_number(1)), text("None")])]),
        ),
        (
            within,
            Value::Sum {
                variant: name("Within"),
                payload: Some(Box::new(some(int(2)))),
            },
            object(vec![("Within", some_json(json_number(2)))]),
        ),
        (optional(opt_text.clone()), some(some(words("None"))), some_json(some_json(text("None")))),
    ];
    for (ty, value, form) in written {
        match to_json_typed(&value, &ty, depth()) {
            Ok(said) if said == form => {}
            said => broken.push(format!("{value:?} must write {form:?}, and writes {said:?}")),
        }
        match from_json(&form, &ty, depth()) {
            Ok(said) if said == value => {}
            said => broken.push(format!("{form:?} must read as {value:?} of {ty:?}, and reads as {said:?}")),
        }
    }
    // App-declared sums whose variants happen to be named `Some` or `None` are NOT `Opt[T]`, so type-directed
    // JSON encoding never drops `"None"` keys or unwraps `"Some"` payloads at top level or inside nested records.
    let flag_ty = Type::Sum([(name("Everyone"), None), (name("Off"), None), (name("Some"), None)].into());
    let scope_ty = Type::Sum([(name("All"), None), (name("None"), None)].into());
    let tri_ty = Type::Sum([(name("All"), None), (name("None"), None), (name("Some"), Some(Type::Text))].into());
    let nested_ty = Type::Record(
        [
            (name("flag"), flag_ty.clone()),
            (name("opt"), opt_int.clone()),
            (name("scope"), scope_ty.clone()),
            (name("tri"), tri_ty.clone()),
        ]
        .into(),
    );
    let mut sum_app = whole_app();
    the_record(&mut sum_app, "Order").fields.extend([
        field("flag", flag_ty.clone()),
        field("scope", scope_ty.clone()),
        field("tri", tri_ty.clone()),
        field("nested", nested_ty.clone()),
    ]);
    let flag_some = Value::Sum { variant: name("Some"), payload: None };
    let scope_none = Value::Sum { variant: name("None"), payload: None };
    let tri_some = Value::Sum { variant: name("Some"), payload: Some(Box::new(words("hi"))) };
    let nested_val = Value::Record(
        [
            (name("flag"), flag_some.clone()),
            (name("opt"), none.clone()),
            (name("scope"), scope_none.clone()),
            (name("tri"), tri_some.clone()),
        ]
        .into(),
    );
    let sum_fields: BTreeMap<Name, Value> = [
        (name("flag"), flag_some.clone()),
        (name("scope"), scope_none.clone()),
        (name("tri"), tri_some.clone()),
        (name("nested"), nested_val.clone()),
    ]
    .into();
    let expected_sum_json = object(vec![
        ("flag", text("Some")),
        (
            "nested",
            object(vec![
                ("tri", some_json(text("hi"))),
                ("flag", text("Some")),
                ("scope", text("None")),
            ]),
        ),
        ("scope", text("None")),
        ("tri", some_json(text("hi"))),
    ]);
    match fields_to_json(Some(&sum_app), &order, &sum_fields) {
        Ok(said) if said == expected_sum_json => {}
        said => broken.push(format!("non-option sums named Some/None must write {expected_sum_json:?}, and write {said:?}")),
    }
    let sum_whole_ty = Type::Record(
        [
            (name("flag"), flag_ty),
            (name("nested"), nested_ty),
            (name("scope"), scope_ty),
            (name("tri"), tri_ty),
        ]
        .into(),
    );
    match from_json(&expected_sum_json, &sum_whole_ty, depth()) {
        Ok(Value::Record(read)) if read.iter().all(|(key, value)| sum_fields.get(key) == Some(value)) => {}
        said => broken.push(format!("non-option sums named Some/None must round-trip from JSON, and read as {said:?}")),
    }
}

// ---- through the skin ----

/// The whole form, as an author writes it, through the one loader, with one change.
fn loaded_with(
    spec: &str,
    score: &str,
    charge: &str,
    paid_verify: &str,
    from: &str,
    to: &str,
) -> Result<LoadRefusal, String> {
    if !spec.contains(from) {
        return Err(format!("the whole-form fixture no longer holds {from:?}"));
    }
    let edited = spec.replacen(from, to, 1);
    let bundle = [
        BundleFile {
            path: "shop.qnt".to_string(),
            text: edited,
        },
        BundleFile {
            path: "score.rs".to_string(),
            text: score.to_string(),
        },
        BundleFile {
            path: "charge.rs".to_string(),
            text: charge.to_string(),
        },
        BundleFile {
            path: "paid_verify.rs".to_string(),
            text: paid_verify.to_string(),
        },
    ];
    match load(&bundle, &CEILINGS) {
        Ok(_) => Err(format!("changing {from:?} to {to:?} still loads")),
        Err(refusal) => Ok(refusal),
    }
}

/// What the skin lowers reaches the loader's checks through the one loader, each refused for its own
/// reason, so that `load` not calling them shows here, and the forms this file reads as IR come out of the
/// skin as that IR.
fn through_the_skin(checks: &Path, broken: &mut Vec<String>) -> Result<(), String> {
    let dir = checks.join("quint-skin/shop");
    let read = |file: &str| fs::read_to_string(dir.join(file)).map_err(|why| format!("{file}: {why}"));
    let (spec, score, charge, paid_verify) = (
        read("shop.qnt")?,
        read("score.rs")?,
        read("charge.rs")?,
        read("paid_verify.rs")?,
    );
    let bundle = [
        BundleFile {
            path: "shop.qnt".to_string(),
            text: spec.clone(),
        },
        BundleFile {
            path: "score.rs".to_string(),
            text: score.clone(),
        },
        BundleFile {
            path: "charge.rs".to_string(),
            text: charge.clone(),
        },
        BundleFile {
            path: "paid_verify.rs".to_string(),
            text: paid_verify.clone(),
        },
    ];
    match load(&bundle, &CEILINGS) {
        Ok(admitted) => {
            lowered_marks(&admitted.ir, broken);
            as_the_file_writes(&admitted.ir, broken);
        }
        Err(refusal) => broken.push(format!("the whole form was refused through the one loader: {refusal:?}")),
    }
    as_each_form_writes(&spec, &score, &charge, &paid_verify, broken);
    // A route naming an undeclared verifying module is refused by the loader's checks.
    match loaded_with(
        &spec,
        &score,
        &charge,
        &paid_verify,
        "middleware: \"paid_verify\"",
        "middleware: \"no_such_verifier\"",
    ) {
        Err(why) => broken.push(format!("a route naming an undeclared verifying module: {why}")),
        Ok(LoadRefusal::Checks(LoaderRefusal {
            kind: Kind::Integration,
            problem: Problem::Undeclared(missing),
            ..
        })) if missing == name("no_such_verifier") => {}
        Ok(refusal) => broken.push(format!(
            "a route naming an undeclared verifying module, through the one loader, was refused as {refusal:?}"
        )),
    }
    let cases: [(&str, &str, &str, Kind, Problem); 12] = [
        (
            "a route's path that says more than a path",
            "path: \"/hooks/paid\"",
            "path: \"no/slash/../?q=1#x\"",
            Kind::Integration,
            Problem::RoutePathNotPlain,
        ),
        (
            "two routes on one path, running two actions",
            "Route({ name: \"paid_hook\",",
            "Route({ name: \"other_hook\", path: \"/hooks/paid\", middleware: \"paid_verify\", params: [], keys: [\"hook_key\"], event_id: None, moves: [{ when: [], move: \"close\", id: FromBody(\"/id\"), inputs: [] }] }),\n    Route({ name: \"paid_hook\",",
            Kind::Integration,
            Problem::TwoRoutesOnOnePath(name("other_hook")),
        ),
        (
            "a route that moves nothing",
            "moves: [{ when: [], move: \"remind\", id: FromBody(\"/id\"), inputs: [] }] })",
            "moves: [] })",
            Kind::Integration,
            Problem::RouteMovesNothing,
        ),
        (
            "a route's move that an earlier move always takes first",
            "moves: [{ when: [], move: \"remind\", id: FromBody(\"/id\"), inputs: [] }] })",
            "moves: [{ when: [], move: \"remind\", id: FromBody(\"/id\"), inputs: [] }, { when: [{ part: FromHeader(\"x-event\"), is: \"paid\" }], move: \"close\", id: FromBody(\"/id\"), inputs: [] }] })",
            Kind::Integration,
            Problem::RouteMoveNeverRuns(name("close")),
        ),
        (
            "a route that names no verifying middleware",
            "middleware: \"paid_verify\"",
            "middleware: \"\"",
            Kind::Integration,
            Problem::RouteWithoutMiddleware,
        ),
        (
            "a superstate of an undeclared status",
            "Superstate({ name: \"Live\", statuses: [\"Open\", \"Paid\"] })",
            "Superstate({ name: \"Live\", statuses: [\"Open\", \"Lost\"] })",
            Kind::Record,
            Problem::Undeclared(name("Lost")),
        ),
        (
            "a personal field with no erased value",
            "PersonalTo({ field: \"email\", owner: \"owner\" })",
            "PersonalTo({ field: \"code\", owner: \"owner\" })",
            Kind::Record,
            Problem::PersonalFieldCannotBeErased(name("code")),
        ),
        (
            "a field that keeps a text form and holds text",
            "KeepsTextForm(\"total\")",
            "KeepsTextForm(\"code\")",
            Kind::Integration,
            Problem::TextFormOnNoNumber(name("code")),
        ),
        (
            "a rule that counts by a fold of more than one field",
            "(sum, id) => sum + item_record::item_record_rows.get(id).quantity",
            "(sum, id) => sum * item_record::item_record_rows.get(id).quantity",
            Kind::Rule,
            Problem::CountOutsideTheAggregateForms,
        ),
        (
            "a rule about the policy on another record type's action",
            "policy_rule(CallerAnonymous, MovesOf({ record: \"Order\", moves: [\"close\"] })",
            "policy_rule(CallerAnonymous, MovesOf({ record: \"Customer\", moves: [\"close\"] })",
            Kind::Rule,
            Problem::ActionOfAnotherRecord(name("close")),
        ),
        (
            "a short-lived reply that nothing can destroy",
            "{ of: \"stream_out\", destroyed_by: None, expires_after: Some(minutes(1)) }",
            "{ of: \"stream_out\", destroyed_by: None, expires_after: None }",
            Kind::Integration,
            Problem::NothingDestroysItsKey(name("stream_out")),
        ),
        (
            "a grant of an undeclared group",
            "what: GrantGroup(\"staff\")",
            "what: GrantGroup(\"ghosts\")",
            Kind::Action,
            Problem::Undeclared(name("ghosts")),
        ),
    ];
    for (what, from, to, kind, problem) in cases {
        match loaded_with(&spec, &score, &charge, &paid_verify, from, to) {
            Err(why) => broken.push(format!("{what}: {why}")),
            Ok(LoadRefusal::Checks(LoaderRefusal {
                kind: refused_by,
                problem: found,
                ..
            })) if refused_by == kind && found == problem => {}
            Ok(refusal) => broken.push(format!(
                "{what}, through the one loader, was refused as {refusal:?}, not {kind:?} {problem:?}"
            )),
        }
    }
    Ok(())
}

/// One thing the skin lowered, against what the file writes, which is written out here by hand.
fn same_as_written<T: PartialEq + std::fmt::Debug>(what: &str, lowered: &T, written: &T, broken: &mut Vec<String>) {
    if lowered != written {
        broken.push(format!(
            "{what} did not come through the skin as written: it is written {written:?}, and lowered to {lowered:?}"
        ));
    }
}

/// A route as the fixtures write one: verified by `paid_verify` with its key `hook_key`, and one move that
/// always runs on the record the body's `/id` names.
fn signed_route(route: &str, path: &str, record: &str, action: &str) -> Route {
    Route {
        name: name(route),
        path: path.to_string().into(),
        verifier: Verifier {
            middleware: Some(name("paid_verify")),
            params: {
                let mut params = SortedMap::new();
                params.insert(name("digest"), "sha256".into());
                params.insert(name("header"), "x-signature".into());
                params.insert(name("prefix"), "sha256=".into());
                params
            },
            keys: vec![name("hook_key")],
        },
        event_id: None,
        moves: vec![HookMove {
            when: Vec::new(),
            record: name(record),
            action: name(action),
            id: Part::Body("/id".to_string().into()),
            inputs: SortedMap::new(),
        }],
    }
}

fn hook_route() -> Integration {
    Integration::Route(signed_route("paid_hook", "/hooks/paid", "Order", "remind"))
}

/// A destination, as `shop.qnt` writes `stream_out`, with what its other destinations write in its place.
fn stream_out() -> Destination {
    Destination {
        name: name("stream_out"),
        deadline: Milliseconds(5_000),
        honours_keys: false,
        may_carry_personal_data: true,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: true,
        middleware: None,
        params: SortedMap::new(),
        keys: Vec::new(),
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: "local.example.com".into(),
            port: 8080,
            path_prefix: "/".into(),
            streamed: Some(StreamDecoder::TextDeltasInNewlineDelimitedJson),
        }),
    }
}

fn outcome_paths(applied: &str, failed: &str, unknown: &str, refused: &str) -> OutcomePaths {
    OutcomePaths {
        applied: Some(name(applied)),
        failed: Some(name(failed)),
        unknown: Some(name(unknown)),
        refused: Some(name(refused)),
    }
}

/// What `shop.qnt` writes as `pay`'s follow-ons, with these paths where it names its one set of them.
fn pay_follow_ons(paths: &OutcomePaths, gives: Grantable, scope: Option<Expr>) -> Vec<FollowOn> {
    let amount_key = || -> BTreeMap<Name, Expr> { [(name("amount"), input("amount"))].into() };
    let asks = |variant: &str, fields: BTreeMap<Name, Expr>| Expr::Variant {
        name: name(variant),
        payload: Some(Box::new(Expr::MakeRecord(fields.into()))),
    };
    vec![
        FollowOn::Intent {
            action: name("close"),
            on: Target::This,
            input: Default::default(),
        },
        FollowOn::Intent {
            action: name("change_item"),
            on: Target::Child {
                record: name("Item"),
                id: binary(BinaryOp::ChildId, Expr::This, Expr::Literal(Value::Text("first".into()))),
            },
            input: [(name("quantity"), number(1))].into(),
        },
        FollowOn::Message {
            record: name("Customer"),
            action: name("greet"),
            to: this_field("Order", "customer"),
            input: [(name("note"), Expr::Literal(Value::Text("thanks".into())))].into(),
            paths: paths.clone(),
        },
        FollowOn::ToOtherApp(AppMessage {
            alias: name("billing"),
            action: name("invoice"),
            foreign_id: None,
            input: amount_key().into(),
            paths: paths.clone(),
        }),
        FollowOn::ArmTimer {
            timer: name("by_field"),
            input: Default::default(),
        },
        FollowOn::CancelTimer { timer: name("nightly") },
        FollowOn::OutsideCall {
            destination: name("payments"),
            request: asks("AskCharge", amount_key()),
            paths: paths.clone(),
        },
        FollowOn::ModuleCall {
            module: name("score"),
            // The Ask variant only says which ask it is: the module is given its payload, its contract's ScoreIn (DST
            // findings 195).
            input: Expr::MakeRecord(BTreeMap::from([(name("total"), this_field("Order", "total"))]).into()),
            paths: one_each(outcome_paths("settled", "settled", "settled", "settled")),
        },
        FollowOn::Grant(Box::new(GrantChange {
            gives: true,
            holder: this_field("Order", "owner"),
            what: gives,
            scope,
            expiry: Some(Expr::Context(Context::Now)),
            budget: None,
            paths: paths.clone(),
        })),
        FollowOn::Grant(Box::new(GrantChange {
            gives: false,
            holder: this_field("Order", "owner"),
            what: Grantable::KeyUse {
                module: name("charge"),
                destination: name("payments"),
            },
            scope: None,
            expiry: None,
            budget: Some(number(3)),
            paths: OutcomePaths::default(),
        })),
    ]
}

/// Lower-case hex, as the file writes a hash.
fn bytes_of(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("a fixture's hash is text");
            u8::from_str_radix(pair, 16).expect("a fixture's hash is hex")
        })
        .collect()
}

fn module_contracts_as_written(score_constraint_never_fails: bool) -> Vec<ModuleContract> {
    vec![
        ModuleContract {
            name: name("score"),
            source_hash: bytes_of("ef218e2c7f7e82ecd358a2accece9fb2a2cf8485fb72c7e599f417bb80563c00"),
            form: ModuleForm::Pure,
            input: Type::Record([(name("total"), Type::Int)].into()),
            answer: Type::Int,
            constraints: vec![Constraint {
                answer: name("answer"),
                holds: binary(BinaryOp::GreaterOrEqual, Expr::Bound(name("answer")), number(0)),
                must_never_fail: score_constraint_never_fails,
            }],
        },
        ModuleContract {
            name: name("charge"),
            source_hash: bytes_of("88d5e5b5f7de85c285e4da62c4ec4234d69497e91fd90f4d8119b91a135b0c0b"),
            form: ModuleForm::Calling {
                destinations: vec![name("payments")],
            },
            input: Type::Record([(name("amount"), Type::Int)].into()),
            answer: Type::Bool,
            constraints: Vec::new(),
        },
        ModuleContract {
            name: name("paid_verify"),
            source_hash: bytes_of("bb5e4855d944f40195a5eb2bdcc80a961049c9b8d9a2d06cb6990acf1445e31e"),
            form: ModuleForm::Verifying,
            input: verifying_input(),
            answer: verifying_answer(),
            constraints: Vec::new(),
        },
    ]
}

/// Every statement of `shop.qnt`, in its order.
fn statements_as_written() -> Vec<Statement> {
    let statement = |decision: Decision, who: Who, what: What, condition: Option<Expr>| Statement {
        decision,
        who,
        what,
        condition,
    };
    let moves = |record: &str, actions: &[&str]| What::Moves {
        record: RecordRef(name(record)),
        actions: actions.iter().map(|action| ActionRef(name(action))).collect(),
    };
    let staff = || Who::Group(GroupRef(name("staff")));
    let manager = || Who::Role(RoleRef(name("manager")));
    let owner_only = || {
        binary(
            BinaryOp::Equal,
            Expr::Unary(UnaryOp::PersonOf, Box::new(Expr::Context(Context::Principal))),
            this_field("Order", "owner"),
        )
    };
    let helper_of_the_owner = Expr::Many(
        ManyOp::And,
        vec![Expr::AgentKindIs(name("helper")), owner_only()],
    );
    vec![
        statement(Decision::Permit, Who::Caller(CallerKind::Person), moves("Order", &["OpenOrder"]), None),
        statement(
            Decision::Permit,
            Who::Caller(CallerKind::AgentForPerson),
            moves("Order", &["pay"]),
            Some(owner_only()),
        ),
        statement(
            Decision::Permit,
            Who::Caller(CallerKind::AgentForPerson),
            moves("Order", &["close"]),
            Some(helper_of_the_owner),
        ),
        statement(
            Decision::Forbid,
            Who::AgentOfKind(name("service")),
            moves("Order", &["close"]),
            None,
        ),
        statement(
            Decision::Permit,
            Who::AgentOfKind(name("helper")),
            What::Reads {
                record: RecordRef(name("Order")),
                fields: ReadFields::Only(vec![name("total")]),
            },
            None,
        ),
        statement(
            Decision::Permit,
            staff(),
            What::Reads {
                record: RecordRef(name("Order")),
                fields: ReadFields::All,
            },
            None,
        ),
        statement(
            Decision::Permit,
            manager(),
            What::Reads {
                record: RecordRef(name("Order")),
                fields: ReadFields::Only(vec![name("total"), name("code")]),
            },
            None,
        ),
        statement(
            Decision::Permit,
            Who::ImportedApp(name("partner")),
            moves("Customer", &["greet"]),
            None,
        ),
        statement(Decision::Forbid, Who::Caller(CallerKind::Anonymous), moves("Order", &["close"]), None),
        statement(Decision::Permit, Who::Caller(CallerKind::App), moves("Customer", &["greet"]), None),
        statement(Decision::Permit, Who::Caller(CallerKind::Platform), moves("Customer", &["join"]), None),
        statement(Decision::Permit, Who::Owners, What::ReadsOfApp(AppPart::Grants), None),
        statement(Decision::Permit, staff(), What::ReadsOfApp(AppPart::EventStream), None),
        statement(Decision::Permit, manager(), What::ReadsOfApp(AppPart::PendingWork), None),
        statement(Decision::Permit, Who::Owners, What::ReadsOfApp(AppPart::VaultKeys), None),
    ]
}

/// What `shop.qnt`'s `order_from_old` writes, field by field.
fn converter_fields_as_written() -> BTreeMap<Name, Expr> {
    let nothing = || Expr::Literal(Value::Text(String::new().into()));
    let of_the_old = |field: &str| this_field("Order", field);
    [
        ("status", status("Opened")),
        ("shipping", status("NotShipped")),
        ("last_status", status("Opened")),
        ("total", of_the_old("amount")),
        ("code", nothing()),
        ("owner", of_the_old("owner")),
        ("email", status(ERASED_VALUE)),
        ("summary", nothing()),
        ("customer", of_the_old("customer")),
        ("notes", Expr::Many(ManyOp::MakeList, Vec::new())),
        ("note_owners", Expr::Many(ManyOp::MakeList, Vec::new())),
        ("guest_phone", nothing()),
        ("access_code", nothing()),
        ("due", of_the_old("due")),
        ("wait", Expr::Literal(Value::Milliseconds(Int::from_i128(1_000)))),
        ("tags", Expr::Many(ManyOp::MakeSet, Vec::new())),
        ("counts", Expr::MakeMap(Vec::new())),
        ("settled_with", status("None")),
    ]
    .into_iter()
    .map(|(field, value)| (name(field), value))
    .collect()
}

/// Each destination, route, key handle, statement, grant, path, contract, converter, limit and import of
/// `shop.qnt`, whole, as the file writes it, so that a mark the skin drops or a form it lowers to another shows here.
/// All of it is written out by hand from the file and none of it from what the skin gives.
fn as_the_file_writes(ir: &App, broken: &mut Vec<String>) {
    let integrations = [
        Integration::KeyHandle(KeyHandle {
            name: name("hook_key"),
        }),
        Integration::KeyHandle(KeyHandle {
            name: name("query_key"),
        }),
        hook_route(),
        Integration::Destination(Destination {
            name: name("payments"),
            deadline: Milliseconds(5_000),
            honours_keys: true,
            may_carry_personal_data: false,
            keeps_keys_for: Some(Milliseconds(86_400_000)),
            status_query: Some(StatusQuery {
                path: "/v1/status".into(),
            }),
            at_most_once: false,
            middleware: None,
            params: SortedMap::new(),
            keys: Vec::new(),
            reach: Reach::Endpoint(Endpoint {
                scheme: Scheme::Https,
                host: "pay.example.com".into(),
                port: 443,
                path_prefix: "/v1/".into(),
                streamed: None,
            }),
        }),
        Integration::Destination(stream_out()),
        Integration::Destination(Destination {
            name: name("calendar"),
            deadline: Milliseconds(500),
            honours_keys: true,
            may_carry_personal_data: true,
            keeps_keys_for: None,
            status_query: None,
            at_most_once: false,
            middleware: None,
            params: SortedMap::new(),
            keys: Vec::new(),
            reach: Reach::ConnectionService {
                service: name("google"),
                tool: name("add_event"),
            },
        }),
    ];
    for integration in &integrations {
        let declared = integration.name().and_then(|integration_name| ir.integration(integration_name));
        same_as_written(&format!("the integration {:?}", integration.name()), &declared, &Some(integration), broken);
    }
    let named: Vec<&Name> = ir.integrations.iter().filter_map(Integration::name).collect();
    let written: Vec<&Name> = integrations.iter().filter_map(Integration::name).collect();
    same_as_written("the integrations' names", &named, &written, broken);
    // Only what its target does not honour is labelled, and the label is read from the mark.
    let may_repeat: Vec<&str> = ir
        .integrations
        .iter()
        .filter_map(|integration| match integration {
            Integration::Destination(destination) if destination.may_repeat() => Some(destination.name.as_str()),
            Integration::Route(_) | Integration::KeyHandle(_) | Integration::Destination(_) | Integration::Mark(_) => None,
        })
        .collect();
    same_as_written("what may repeat", &may_repeat, &vec!["stream_out"], broken);

    same_as_written("the groups", &ir.policy.groups, &vec![name("staff")], broken);
    same_as_written("the roles", &ir.policy.roles, &vec![name("manager")], broken);
    same_as_written("the statements", &ir.policy.statements, &statements_as_written(), broken);

    let settled = outcome_paths("settled", "settled", "settled", "settled");
    let staff = Grantable::Group(GroupRef(name("staff")));
    let pay = ir.action(&name("Order"), &name("pay")).map(|pay| &pay.follow_ons);
    same_as_written("pay's follow-ons", &pay, &Some(&pay_follow_ons(&settled, staff, None)), broken);

    same_as_written(
        "the module contracts",
        &ir.module_contracts,
        &module_contracts_as_written(false),
        broken,
    );

    same_as_written(
        "the converters",
        &ir.converters,
        &vec![Converter {
            record: name("Order"),
            from_version: vec![0x00, 0xff],
            fields: converter_fields_as_written().into(),
        }],
        broken,
    );

    same_as_written(
        "the limits",
        &ir.limits,
        &vec![
            BundleLimit::ModuleFuel {
                module: name("score"),
                fuel: Count(1_000),
            },
            BundleLimit::ModuleMemory {
                module: name("score"),
                memory: Bytes(65_536),
            },
            BundleLimit::ModuleCalls {
                module: name("charge"),
                calls: Count(3),
            },
            BundleLimit::ChainBound { follow_ons: Count(10) },
            BundleLimit::BlobSize {
                record: name("Item"),
                field: name("file"),
                size: Bytes(1_024),
            },
        ],
        broken,
    );

    let optional_text = Type::Sum([(name("Some"), Some(Type::Text)), (name("None"), None)].into());
    same_as_written(
        "the imports",
        &ir.imports,
        &vec![
            Import {
                alias: name("billing"),
                app_id: OpaqueId::new("app-billing".to_string()),
                contract: PinnedContract {
                    inputs: vec![PublishedInput {
                        action: name("invoice"),
                        keys: vec![
                            PublishedKey {
                                name: name("amount"),
                                ty: Type::Int,
                                personal: false,
                            },
                            PublishedKey {
                                name: name("who"),
                                ty: optional_text,
                                personal: true,
                            },
                        ],
                    }],
                },
            },
            Import {
                alias: name("partner"),
                app_id: OpaqueId::new("app-partner".to_string()),
                contract: PinnedContract { inputs: Vec::new() },
            },
        ],
        broken,
    );
}

/// What the file writes only one way, written another way, so that each form the file does not use, and each of
/// the four paths apart from the others, shows what it lowers to.
fn as_each_form_writes(spec: &str, score: &str, charge: &str, paid_verify: &str, broken: &mut Vec<String>) {
    let loads = |from: &str, to: &str| -> Option<App> {
        let bundle = [
            BundleFile {
                path: "shop.qnt".to_string(),
                text: spec.replacen(from, to, 1),
            },
            BundleFile {
                path: "score.rs".to_string(),
                text: score.to_string(),
            },
            BundleFile {
                path: "charge.rs".to_string(),
                text: charge.to_string(),
            },
            BundleFile {
                path: "paid_verify.rs".to_string(),
                text: paid_verify.to_string(),
            },
        ];
        spec.contains(from)
            .then(|| load(&bundle, &CEILINGS).ok().map(|admitted| admitted.ir))
            .flatten()
    };
    let settled = outcome_paths("settled", "settled", "settled", "settled");
    let staff = || Grantable::Group(GroupRef(name("staff")));
    let grants = [
        ("what: GrantGroup(\"staff\")", "what: GrantRole(\"manager\")", Grantable::Role(RoleRef(name("manager")))),
        (
            "what: GrantGroup(\"staff\")",
            "what: GrantClass(\"irreversible\")",
            Grantable::ConsequenceClass(name("irreversible")),
        ),
        ("what: GrantGroup(\"staff\")", "what: GrantOwnership", Grantable::Ownership),
        ("what: GrantGroup(\"staff\")", "what: GrantApprover", Grantable::Approver),
    ];
    for (from, to, what) in grants {
        match loads(from, to) {
            Some(ir) => {
                let pay = ir.action(&name("Order"), &name("pay")).map(|pay| &pay.follow_ons);
                same_as_written(to, &pay, &Some(&pay_follow_ons(&settled, what, None)), broken);
            }
            None => broken.push(format!("changing {from:?} to {to:?} no longer loads")),
        }
    }
    // A grant's scope, which the file leaves out of both of its grants.
    let scoped_from = "what: GrantGroup(\"staff\"), scope: None";
    let scoped_to = "what: GrantGroup(\"staff\"), scope: Some(v.self.code)";
    match loads(scoped_from, scoped_to) {
        Some(ir) => {
            let pay = ir.action(&name("Order"), &name("pay")).map(|pay| &pay.follow_ons);
            let written = pay_follow_ons(&settled, staff(), Some(this_field("Order", "code")));
            same_as_written(scoped_to, &pay, &Some(&written), broken);
        }
        None => broken.push(format!("changing {scoped_from:?} to {scoped_to:?} no longer loads")),
    }
    // Each path by itself, so that two swapped show.
    let one_path = "applied: Some(\"settled\"), failed: Some(\"settled\"), unknown: Some(\"settled\"), refused: Some(\"settled\"),";
    let four_paths = "applied: Some(\"settled\"), failed: Some(\"close\"), unknown: Some(\"remind\"), refused: Some(\"pay\"),";
    match loads(one_path, four_paths) {
        Some(ir) => {
            let pay = ir.action(&name("Order"), &name("pay")).map(|pay| &pay.follow_ons);
            let written = pay_follow_ons(&outcome_paths("settled", "close", "remind", "pay"), staff(), None);
            same_as_written(four_paths, &pay, &Some(&written), broken);
        }
        None => broken.push(format!("changing {one_path:?} to {four_paths:?} no longer loads")),
    }
    // A module call's candidates, each outcome's list by itself and in its order, an empty one among them.
    let one_each_list = "applied: [\"settled\"], failed: [\"settled\"], unknown: [\"settled\"], refused: [\"settled\"],";
    let lists = "applied: [\"settled\", \"close\"], failed: [\"close\"], unknown: [], refused: [\"remind\", \"pay\"],";
    match loads(one_each_list, lists) {
        Some(ir) => {
            let pay = ir.action(&name("Order"), &name("pay")).map(|pay| &pay.follow_ons);
            let mut written = pay_follow_ons(&settled, staff(), None);
            for one in &mut written {
                if let FollowOn::ModuleCall { paths, .. } = one {
                    *paths = ModulePaths {
                        applied: vec![name("settled"), name("close")],
                        failed: vec![name("close")],
                        unknown: Vec::new(),
                        refused: vec![name("remind"), name("pay")],
                    };
                }
            }
            same_as_written(lists, &pay, &Some(&written), broken);
        }
        None => broken.push(format!("changing {one_each_list:?} to {lists:?} no longer loads")),
    }
    let (sse_from, sse_to) = ("DeltasInNewlineJson", "DeltasInServerSentEvents");
    match loads(sse_from, sse_to) {
        Some(ir) => {
            let stream = Integration::Destination(Destination {
                reach: Reach::Endpoint(Endpoint {
                    scheme: Scheme::Http,
                    host: "local.example.com".into(),
                    port: 8080,
                    path_prefix: "/".into(),
                    streamed: Some(StreamDecoder::TextDeltasInServerSentEvents),
                }),
                ..stream_out()
            });
            same_as_written(sse_to, &ir.integration(&name("stream_out")), &Some(&stream), broken);
        }
        None => broken.push(format!("changing {sse_from:?} to {sse_to:?} no longer loads")),
    }
    let (never_from, never_to) = ("must_never_fail: false", "must_never_fail: true");
    match loads(never_from, never_to) {
        Some(ir) => same_as_written(never_to, &ir.module_contracts, &module_contracts_as_written(true), broken),
        None => broken.push(format!("changing {never_from:?} to {never_to:?} no longer loads")),
    }
}

/// The record type that declares the action of this name. The whole-form fixture loaded when an action was named by
/// its name alone, so one type declares each name.
fn type_declaring<'a>(app: &'a App, action: &str) -> Option<&'a Name> {
    app.actions.iter().find(|one| one.name.as_str() == action).map(|one| &one.record)
}

/// The forms this file reads as IR, as the skin lowers them: every mark, each with what it says, on what it
/// marks and nowhere else.
fn lowered_marks(ir: &App, broken: &mut Vec<String>) {
    let order = ir.record(&name("Order"));
    let item = ir.record(&name("Item"));
    let field_of = |field: &str| order.and_then(|order| order.field(&name(field)));
    let says = |text: &str| Some(sentence(text));
    let moved_by_close = Some(name("close"));
    if !field_of("email").is_some_and(|email| email.personal_to == Some(name("owner")) && email.ty.includes_erased_value()) {
        broken.push("a personal field's mark and its erased value did not come through the skin".to_string());
    }
    if !field_of("total").is_some_and(|total| total.index) {
        broken.push("an indexed field did not come through the skin".to_string());
    }
    if !field_of("owner").is_some_and(|owner| owner.server_derived) {
        broken.push("a server-derived field did not come through the skin".to_string());
    }
    if !field_of("notes").is_some_and(|notes| notes.elements_owned_by == Some(name("note_owners"))) {
        broken.push("a list's element owners did not come through the skin".to_string());
    }
    if !field_of("notes").is_some_and(|notes| notes.sentence == says("Notes, each its owner's.")) {
        broken.push("a field's sentence did not come through the skin".to_string());
    }
    let third_party = ThirdParty {
        owner: Some(name("owner")),
        destroyed_by: moved_by_close.clone(),
    };
    if !field_of("guest_phone").is_some_and(|phone| phone.third_party == Some(third_party.clone())) {
        broken.push("a third-party value's mark did not come through the skin".to_string());
    }
    let short_lived = ShortLived {
        destroyed_by: moved_by_close.clone(),
        expires_after: Some(Milliseconds(60_000)),
    };
    if !field_of("access_code").is_some_and(|code| code.short_lived == Some(short_lived.clone())) {
        broken.push("a short-lived field's mark did not come through the skin".to_string());
    }
    // A field with none of these has none of them.
    if !field_of("code").is_some_and(|code| {
        !code.index
            && !code.server_derived
            && code.personal_to.is_none()
            && code.elements_owned_by.is_none()
            && code.third_party.is_none()
            && code.short_lived.is_none()
            && code.sentence.is_none()
    }) {
        broken.push("a field with no marks came through the skin with one".to_string());
    }
    if !ir.keeps_text_form(&name("Order"), &name("total")) {
        broken.push("a field's text form did not come through the skin".to_string());
    }
    if ir.keeps_text_form(&name("Order"), &name("code")) {
        broken.push("a field with no text form came through the skin with one".to_string());
    }
    let by_code = AlternateId {
        name: name("by_code"),
        fields: vec![name("code")],
    };
    if order.is_none_or(|order| order.alternate_ids != [by_code.clone()]) {
        broken.push("an alternate id did not come through the skin".to_string());
    }
    let live = Superstate {
        name: name("Live"),
        statuses: vec![name("Opened"), name("Paid")],
    };
    if order.is_none_or(|order| order.superstates != [live.clone()]) {
        broken.push("a superstate did not come through the skin".to_string());
    }
    let closed_says = sentence("Nothing more happens to it.");
    if order.is_none_or(|order| order.status_sentences.get(&name("Closed")) != Some(&closed_says)) {
        broken.push("a status's sentence did not come through the skin".to_string());
    }
    if item.is_none_or(|item| item.parent != Some(name("Order"))) {
        broken.push("a child type's parent did not come through the skin".to_string());
    }
    let action_of = |action: &str| ir.action(type_declaring(ir, action)?, &name(action));
    if action_of("pay").is_none_or(|pay| pay.sentence != says("The customer pays the order.")) {
        broken.push("a move's sentence did not come through the skin".to_string());
    }
    if action_of("close").is_none_or(|close| close.sentence.is_some()) {
        broken.push("a move with no sentence came through the skin with one".to_string());
    }
    if action_of("greet").is_none_or(|greet| !greet.published) {
        broken.push("a published move did not come through the skin".to_string());
    }
    if action_of("pay").is_none_or(|pay| pay.published) {
        broken.push("a move published by nothing came through the skin as published".to_string());
    }
    // Where each key's value comes from, by its own mark: a key the kernel gives can't turn into a caller's.
    let key_sources = [
        ("OpenOrder", "at", InputSource::Server(ServerSource::CommitTime)),
        ("OpenOrder", "who", InputSource::Server(ServerSource::Principal)),
        ("OpenOrder", "for_whom", InputSource::Server(ServerSource::ActingFor)),
        ("OpenOrder", "rate", InputSource::Server(ServerSource::Spec(int(5)))),
        ("add_item", "file", InputSource::Server(ServerSource::StoredBytes)),
        ("attach", "file", InputSource::Server(ServerSource::StoredBytes)),
        ("OpenOrder", "total", InputSource::Caller),
        ("add_item", "part", InputSource::Caller),
    ];
    for (action, key, source) in key_sources {
        let declared = action_of(action).and_then(|action| action.input.keys.iter().find(|one| one.name == name(key)));
        if declared.map(|one| &one.source) != Some(&source) {
            broken.push(format!(
                "{action}'s key {key} must come from {source:?} through the skin, and is {declared:?}"
            ));
        }
    }
    let reply_of = |of: &str| ir.reply_short_lived(&name(of));
    let of_stream_out = ShortLived {
        destroyed_by: None,
        expires_after: Some(Milliseconds(60_000)),
    };
    if reply_of("stream_out") != Some(&of_stream_out) {
        broken.push("a destination's short-lived replies did not come through the skin".to_string());
    }
    if reply_of("payments").is_some() {
        broken.push("a destination with no mark came through the skin with one".to_string());
    }
    let of_score = ShortLived {
        destroyed_by: moved_by_close,
        expires_after: None,
    };
    if reply_of("score") != Some(&of_score) {
        broken.push("a module's short-lived answers did not come through the skin".to_string());
    }
    let policy_rule = ir.rules.iter().find(|rule| rule.name == name("anonymous_never_closes"));
    if !policy_rule.is_some_and(|rule| {
        matches!(
            &rule.form,
            RuleForm::Policy {
                who: Who::Caller(CallerKind::Anonymous),
                decides: Decision::Forbid,
                ..
            }
        )
    }) {
        broken.push("a rule about the policy did not come through the skin".to_string());
    }
    let forms: Vec<Option<AggregateForm>> = ["item_count", "large_item_count", "item_total"]
        .into_iter()
        .map(|rule_name| {
            let rule = ir.rules.iter().find(|rule| rule.name == name(rule_name));
            let holds = rule.and_then(|rule| match &rule.form {
                RuleForm::CrossRecord { holds } => Some(holds),
                _ => None,
            });
            holds.and_then(|holds| match holds {
                Expr::Binary(_, one, _) => aggregate_form(one),
                _ => None,
            })
        })
        .collect();
    let expected = vec![
        Some(AggregateForm::CountOfRecords),
        Some(AggregateForm::CountWhere),
        Some(AggregateForm::SumOfField),
    ];
    if forms != expected {
        broken.push(format!("the counts the library writes lowered to {forms:?}, not {expected:?}"));
    }
}
