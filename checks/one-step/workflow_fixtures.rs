//! `checks/49-no-waits-in-a-step` (S-WORK-08): long work as a workflow record, on the one step.
//!
//! An order goes through a human approval, an outside charge with its compensation, a wait with its
//! expiry, a child it owns, a message to an actor it does not own and a module's answer. Each move is one
//! step that returns at once, and what it starts leaves as data, one item for each follow-on the action
//! declares, with the outcome paths the spec declares. No move changes a record its action does not
//! name, so nothing cascades: what a move says it wrote is its own record and the children its effects
//! name, and every other record stays as it was, whether or not the move lists it. Only a later move,
//! started by whatever carried the follow-on out, takes the record on. The loader admits this app, so all
//! of it is declared.
//!
//! The script builds this file against v2's crates and runs it.

use std::collections::BTreeSet;
use std::process::ExitCode;

use temper_check::loader_checks::{Ceilings, check_app};
use temper_ir::kinds::action::{Action, Effect, FollowOn, ModulePaths, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::integration::{Destination, Integration, Endpoint, Reach, Scheme};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::Milliseconds;
use temper_ir::schema::{InputKey, InputSchema, InputSource, ServerValues};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_step::interpret::{Planned, Refusal};
use temper_step::{ActorRecords, Move, Moved, StepOutcome, TransitionTable, step};

const NOW: i128 = 5_000;
const EXPIRES_AFTER: i128 = 1_000;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixture's name is a name")
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn status(status: &str) -> Expr {
    Expr::Literal(status_value(status))
}

fn status_value(status: &str) -> Value {
    Value::Sum {
        variant: name(status),
        payload: None,
    }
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
    let sum = Type::Sum(statuses.iter().map(|one| (name(one), None)).collect());
    let mut all = vec![plain_field("status", sum, None)];
    all.extend(fields);
    Record {
        name: name(record),
        fields: all,
        status: name("status"),
        superstates: Vec::new(),
        alternate_ids: Vec::new(),
        parent: parent.map(name),
        status_sentences: Default::default(),
    }
}

fn set(field: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(field),
        value,
    }
}

fn move_of(action: &str, record: &str, from: &[&str], effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(action),
        record: name(record),
        sources: Sources::Statuses(from.iter().map(|one| name(one)).collect()),
        input: InputSchema { keys: Vec::new() },
        guard: Vec::new(),
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn paths(applied: &str, failed: &str) -> OutcomePaths {
    OutcomePaths {
        applied: Some(name(applied)),
        failed: Some(name(failed)),
        unknown: Some(name(failed)),
        refused: Some(name(failed)),
    }
}

/// A module call's paths: `applied` on its answer, and `failed` on every other outcome, each a list of one.
fn module_paths(applied: &str, failed: &str) -> ModulePaths {
    ModulePaths {
        applied: vec![name(applied)],
        failed: vec![name(failed)],
        unknown: vec![name(failed)],
        refused: vec![name(failed)],
    }
}

fn task_id() -> Expr {
    Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::This),
        Box::new(Expr::Literal(Value::Text("charge".to_string().into()))),
    )
}

/// An order: a person approves it or it expires, then an outside charge, which a declared move undoes if
/// it fails. The task it owns changes in its own commits, and a shipment it does not own hears by message.
fn orders() -> App {
    let shipment_id = Expr::Literal(Value::Id {
        record: name("Shipment"),
        id: OpaqueId::new("the_shipment".to_string()),
    });
    let mut request = move_of(
        "Request",
        "Order",
        &[],
        vec![set("status", status("Requested")), set("amount", Expr::Input(name("amount")))],
        vec![FollowOn::ArmTimer {
            timer: name("expiry"),
            input: Default::default(),
        }],
    );
    request.sources = Sources::Absent;
    request.input = InputSchema {
        keys: vec![InputKey {
            name: name("amount"),
            ty: Type::Int,
            source: InputSource::Caller,
        }],
    };
    let mut approve = move_of(
        "Approve",
        "Order",
        &["Requested"],
        vec![
            set("status", status("Approved")),
            Effect::Spawn {
                record: name("Task"),
                id: task_id(),
                fields: [(name("status"), status("Waiting"))].into(),
            },
        ],
        vec![
            FollowOn::CancelTimer { timer: name("expiry") },
            FollowOn::Intent {
                action: name("Charge"),
                on: Target::This,
                input: Default::default(),
            },
        ],
    );
    approve.guard = vec![Require {
        condition: Expr::CallerIs(CallerKind::Person),
        sentence: Sentence("a person approves".to_string().into()),
    }];
    app_of(vec![
        request,
        approve,
        move_of(
            "Charge",
            "Order",
            &["Approved"],
            vec![
                set("status", status("Charging")),
                set(
                    "attempts",
                    Expr::Binary(
                        BinaryOp::Add,
                        Box::new(Expr::Field {
                            of: Box::new(Expr::This),
                            record: name("Order"),
                            field: name("attempts"),
                        }),
                        Box::new(Expr::Literal(int(1))),
                    ),
                ),
            ],
            vec![FollowOn::OutsideCall {
                destination: name("payments"),
                request: Expr::Literal(Value::Text("charge".to_string().into())),
                paths: paths("Charged", "Compensate"),
            }],
        ),
        move_of(
            "Charged",
            "Order",
            &["Charging"],
            vec![
                set("status", status("Paid")),
                Effect::Set {
                    on: Target::Child {
                        record: name("Task"),
                        id: task_id(),
                    },
                    field: name("status"),
                    value: status("Done"),
                },
            ],
            vec![
                FollowOn::Message {
                    record: name("Shipment"),
                    action: name("Ship"),
                    to: shipment_id,
                    input: Default::default(),
                    paths: paths("ShipHeard", "ShipHeard"),
                },
                FollowOn::ModuleCall {
                    module: name("receipt"),
                    input: Expr::Literal(Value::Text("charged".to_string().into())),
                    paths: module_paths("ReceiptKept", "ReceiptKept"),
                },
            ],
        ),
        move_of("Compensate", "Order", &["Charging"], vec![set("status", status("Refunded"))], Vec::new()),
        move_of("ShipHeard", "Order", &["Paid"], Vec::new(), Vec::new()),
        move_of("ReceiptKept", "Order", &["Paid"], Vec::new(), Vec::new()),
        move_of("Expire", "Order", &["Requested"], vec![set("status", status("Expired"))], Vec::new()),
        move_of("Ship", "Shipment", &["Pending"], vec![set("status", status("Sent"))], Vec::new()),
    ])
}

fn app_of(actions: Vec<Action>) -> App {
    App {
        records: vec![
            record(
                "Order",
                None,
                &["Requested", "Approved", "Charging", "Paid", "Refunded", "Expired"],
                vec![plain_field("amount", Type::Int, None), plain_field("attempts", Type::Int, Some(int(0)))],
            ),
            record("Task", Some("Order"), &["Waiting", "Done"], Vec::new()),
            record("Shipment", None, &["Pending", "Sent"], Vec::new()),
        ],
        actions,
        rules: Vec::new(),
        timers: vec![Timer {
            name: name("expiry"),
            record: name("Order"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(EXPIRES_AFTER))),
            },
            fires: name("Expire"),
        }],
        imports: Vec::new(),
        integrations: vec![Integration::Destination(Destination {
            name: name("payments"),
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
                host: "payments.example".to_string().into(),
                port: 443,
                path_prefix: "/".to_string().into(),
                streamed: None,
            }),
        })],
        module_contracts: vec![ModuleContract {
            name: name("receipt"),
            source_hash: Vec::new(),
            form: ModuleForm::Pure,
            input: Type::Text,
            answer: Type::Text,
            constraints: Vec::new(),
        }],
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    }
}

struct Walk {
    table: TransitionTable,
    actor: ActorRecords,
    broken: Vec<String>,
}

fn order_id() -> OpaqueId {
    OpaqueId::new("order".to_string())
}

/// What `task_id` makes on the order, written out here: the parent's id, a dot, then its part.
fn the_task_id() -> OpaqueId {
    OpaqueId::new("order.charge".to_string())
}

/// What an action declares it writes: its own record, and the child each of its effects names. Every
/// effect here on a child names the one task.
fn declared_writes(action: &Action) -> BTreeSet<(Name, Value)> {
    let written = |record: &Name, id: OpaqueId| {
        let id = Value::Id {
            record: record.clone(),
            id,
        };
        (record.clone(), id)
    };
    let mut writes = BTreeSet::from([written(&action.record, order_id())]);
    for effect in &action.effects {
        match effect {
            Effect::Set {
                on: Target::Child { record, .. },
                ..
            }
            | Effect::Spawn { record, .. } => {
                writes.insert(written(record, the_task_id()));
            }
            Effect::Set { on: Target::This, .. } => {}
        }
    }
    writes
}

impl Walk {
    fn outcome(&self, action: &str, keys: &[(String, Value)], kind: CallerKind, cause: Cause) -> StepOutcome {
        let principal = Principal::verified(kind, OpaqueId::new("someone".to_string()), None);
        let server = ServerValues {
            principal: principal.clone(),
            commit_time: Time(Int::from_i128(NOW)),
            stored_bytes: None,
        };
        let declared = self.table.app().action(&name("Order"), &name(action)).expect("a fixture's action is declared");
        let one = Move {
            set: declared.record.clone(),
            action: declared.name.clone(),
            record: order_id(),
            input: declared.input.check_request(keys, &server).expect("a fixture's request fits"),
            now: Time(Int::from_i128(NOW)),
            principal,
            cause,
        };
        step(&self.table, &self.actor, &one)
    }

    /// One move that must happen. It holds that the move left one planned item per declared follow-on,
    /// and wrote its own record and the children its effects name and changed nothing else.
    fn go(&mut self, action: &str, keys: &[(String, Value)], cause: Cause) -> Option<Moved> {
        let moved = match self.outcome(action, keys, CallerKind::Person, cause) {
            StepOutcome::Applied(moved) => moved,
            StepOutcome::Refused(refused) => {
                self.broken.push(format!("{action} was refused: {:?}", refused.refusal));
                return None;
            }
        };
        let declared = self.table.app().action(&name("Order"), &name(action)).expect("a fixture's action is declared");
        if moved.follow_ons().len() != declared.follow_ons.len() {
            self.broken.push(format!(
                "{action} declares {} follow-ons and left {}",
                declared.follow_ons.len(),
                moved.follow_ons().len()
            ));
        }
        for (record, _) in moved.written() {
            if !self.table.app().same_group(record, &declared.record) {
                self.broken.push(format!(
                    "{action} wrote a {} in its own step, which is another actor, and only a message reaches one",
                    record.as_str()
                ));
            }
        }
        let written: BTreeSet<(Name, Value)> = moved.written().iter().cloned().collect();
        let declares = declared_writes(declared);
        if written != declares {
            self.broken.push(format!(
                "{action} wrote {written:?}, and declares {declares:?}: a child changes only by a declared move"
            ));
        }
        // A record's first move makes its group's empty tables, so there it has nothing to cascade to.
        let is_first = self.actor == ActorRecords::new();
        if !is_first && self.with_only_what_it_lists(&moved) != *moved.next_records() {
            self.broken.push(format!("{action} changed a record it does not list as written"));
        }
        self.actor = moved.next_records().clone();
        Some(moved)
    }

    /// These records with only what the move lists as written taken from what it left.
    fn with_only_what_it_lists(&self, moved: &Moved) -> ActorRecords {
        let listed = moved.written().iter().filter_map(|(record, id)| {
            let Value::Id { id, .. } = id else { return None };
            Some((record, id, moved.next_records().record(record, id)?.clone()))
        });
        listed.fold(self.actor.clone(), |records, (record, id, fields)| records.with_stored(record, id, fields))
    }

    fn status(&self) -> Option<Value> {
        let fields = self.actor.record(&name("Order"), &order_id())?;
        fields.get(&name("status")).cloned()
    }

    fn the_status_is(&mut self, after: &str, wanted: &str) {
        let status = self.status();
        if status != Some(status_value(wanted)) {
            self.broken.push(format!(
                "after {after} the order is {status:?}, and only a later move may take it past {wanted}"
            ));
        }
    }

    fn task_status(&self) -> Option<Value> {
        self.actor.record(&name("Task"), &the_task_id())?.get(&name("status")).cloned()
    }

    fn start(table: TransitionTable) -> Self {
        Self {
            table,
            actor: ActorRecords::new(),
            broken: Vec::new(),
        }
    }

    fn requested(&mut self) -> Option<Moved> {
        let amount = [("amount".to_string(), int(40))];
        let moved = self.go("Request", &amount, Cause::Request)?;
        self.the_status_is("Request", "Requested");
        Some(moved)
    }
}

/// The approval, the charge, what the child and the other actor get: every step returns with the record
/// where its own action left it, and all that follows is data.
fn the_long_way(table: &TransitionTable) -> Vec<String> {
    let mut walk = Walk::start(table.clone());
    let Some(requested) = walk.requested() else { return walk.broken };
    let due = Time(Int::from_i128(NOW + EXPIRES_AFTER));
    match requested.follow_ons() {
        [Planned::ArmTimer { timer, at, .. }] if *timer == name("expiry") && *at == Value::Time(due) => {}
        other => walk.broken.push(format!("a wait is a timer in the commit, and Request left {other:?}")),
    }

    // A human approval is a declared move: an agent is refused by its guard, and nothing is waiting.
    match walk.outcome("Approve", &[], CallerKind::App, Cause::Request) {
        StepOutcome::Refused(refused) if matches!(refused.refusal, Refusal::Guard { .. }) => {}
        other => walk.broken.push(format!("an approval a person's guard refuses gave {other:?}")),
    }
    let Some(approved) = walk.go("Approve", &[], Cause::Request) else { return walk.broken };
    walk.the_status_is("Approve", "Approved");
    if walk.task_status() != Some(status_value("Waiting")) {
        walk.broken.push("the child an approval spawns is in the approval's own commit".to_string());
    }
    match approved.follow_ons() {
        [Planned::CancelTimer { timer }, Planned::Intent { action, on: None, .. }]
            if *timer == name("expiry") && *action == name("Charge") => {}
        other => walk.broken.push(format!("Approve left {other:?}")),
    }

    // The outside call waits for nothing: the record is Charging, its answer a separate later move.
    let Some(charged) = walk.go("Charge", &[], Cause::IntentDelivery) else { return walk.broken };
    walk.the_status_is("Charge", "Charging");
    match charged.follow_ons() {
        [Planned::OutsideCall { destination, paths: taken, .. }]
            if *destination == name("payments") && *taken == paths("Charged", "Compensate") => {}
        other => walk.broken.push(format!("Charge left {other:?}")),
    }

    let Some(paid) = walk.go("Charged", &[], Cause::EffectAnswer) else { return walk.broken };
    walk.the_status_is("Charged", "Paid");
    if walk.task_status() != Some(status_value("Done")) {
        walk.broken.push("a child its group owns changes in the same commit, by its declared effect".to_string());
    }
    match paid.follow_ons() {
        [
            Planned::Message { action, paths: heard, .. },
            Planned::ModuleCall { module, paths: kept, .. },
        ] if *action == name("Ship")
            && *heard == paths("ShipHeard", "ShipHeard")
            && *module == name("receipt")
            && *kept == module_paths("ReceiptKept", "ReceiptKept") => {}
        other => walk.broken.push(format!("Charged left {other:?}")),
    }
    let another_actor = walk.actor.record(&name("Shipment"), &OpaqueId::new("the_shipment".to_string()));
    if another_actor.is_some() {
        walk.broken.push("a move reached a record of another actor without a message".to_string());
    }
    walk.broken
}

/// A failed charge's compensation and an unanswered approval's expiry are moves like any other.
fn the_other_ways(table: &TransitionTable) -> Vec<String> {
    let mut walk = Walk::start(table.clone());
    if walk.requested().is_none() {
        return walk.broken;
    }
    let _ = walk.go("Approve", &[], Cause::Request);
    let _ = walk.go("Charge", &[], Cause::IntentDelivery);
    let _ = walk.go("Compensate", &[], Cause::EffectAnswer);
    walk.the_status_is("Compensate", "Refunded");
    // The order is final and the task it owns stays as it was: no declared move reached it.
    if walk.task_status() != Some(status_value("Waiting")) {
        walk.broken.push("a parent's final status changed its child with no declared move".to_string());
    }

    let mut waiting = Walk::start(table.clone());
    if waiting.requested().is_none() {
        return waiting.broken;
    }
    let _ = waiting.go("Expire", &[], Cause::TimerFire);
    waiting.the_status_is("Expire", "Expired");
    walk.broken.extend(waiting.broken);
    walk.broken
}

fn main() -> ExitCode {
    let app = orders();
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(1),
    };
    if let Err(refusal) = check_app(&app, &ceilings) {
        println!("no-waits: the loader refuses the fixture: {refusal:?}");
        return ExitCode::from(2);
    }
    let table = TransitionTable::new(app);
    let mut broken = the_long_way(&table);
    broken.extend(the_other_ways(&table));
    if broken.is_empty() {
        println!("no-waits: the workflow ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("no-waits: {line}");
    }
    ExitCode::FAILURE
}
