//! What the scenarios of one move, one commit share (S-COMMIT-01): a small real app, the real machine
//! serving it, and each node's view of each actor's log. The rules on those views are each scenario's.
//!
//! An order is an actor of its own, with the lines it owns. A shipment is another actor, which an order
//! reaches only by a message. An order's two timers are due long after any run ends, so no timer fires
//! here, and no scenario here waits on a follow-on being carried out.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Require, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::kinds::{App, Sentence};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::MakesMachine;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, PlatformPosition, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};
use temper_step::TransitionTable;

use crate::Ending;

/// The hash of the bundle these actors run under.
pub const BUNDLE: &str = "bundle-of-orders";
/// The position of the control actor's log these actors run under.
pub const CONTROL_POSITION: u64 = 3;
/// How long after the move that arms it an order's `expiry` comes due.
pub const EXPIRY_MS: i128 = 7 * 24 * 60 * 60 * 1_000;
/// How long after the move that arms it an order's `reminder` comes due.
pub const REMINDER_MS: i128 = 24 * 60 * 60 * 1_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// A run under faults, after a scenario's script.
pub const STEPS_UNDER_FAULTS: usize = 3_000;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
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

fn record(called: &str, parent: Option<&str>, statuses: &[&str], fields: Vec<Field>) -> Record {
    let sum = Type::Sum(statuses.iter().map(|status| (name(status), None)).collect());
    let mut all = vec![field("status", sum, None)];
    all.extend(fields);
    Record {
        name: name(called),
        fields: all,
        status: name("status"),
        status_sentences: Default::default(),
        superstates: vec![],
        alternate_ids: vec![],
        parent: parent.map(name),
    }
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

fn now() -> Expr {
    Expr::Context(Context::Now)
}

fn line_id(part: &str) -> Expr {
    Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::This),
        Box::new(Expr::Literal(Value::Text(part.into()))),
    )
}

fn spawn_line(part: &str) -> Effect {
    Effect::Spawn {
        record: name("Line"),
        id: line_id(part),
        fields: [(name("status"), status("Fresh"))].into(),
    }
}

/// The one shipment orders tell.
pub const SHIPMENT: &str = "s1";

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: Default::default(),
    }
}

fn cancel(timer: &str) -> FollowOn {
    FollowOn::CancelTimer { timer: name(timer) }
}

fn tell_the_shipment() -> FollowOn {
    FollowOn::Message {
        action: name("Told"),
        to: Expr::Literal(Value::Id {
            record: name("Shipment"),
            id: OpaqueId::new(SHIPMENT.to_owned()),
        }),
        input: Default::default(),
        paths: OutcomePaths::default(),
    }
}

fn settle_later() -> FollowOn {
    FollowOn::Intent {
        action: name("Settled"),
        on: Target::This,
        input: Default::default(),
    }
}

fn action(called: &str, of: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name(of),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn from(statuses: &[&str]) -> Sources {
    Sources::Statuses(statuses.iter().map(|status| name(status)).collect())
}

fn timer(called: &str, after: i128, fires: &str) -> Timer {
    Timer {
        name: name(called),
        record: name("Order"),
        when: TimerWhen::Wait {
            after: Expr::Literal(Value::Milliseconds(Int::from_i128(after))),
        },
        fires: name(fires),
    }
}

/// Everyone these scenarios run as may make every move.
fn everyone_moves(actions: &[Action]) -> Policy {
    let statement = |who: CallerKind, of: &str| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name(of)),
            actions: actions
                .iter()
                .filter(|action| action.record == name(of))
                .map(|action| ActionRef(action.name.clone()))
                .collect(),
        },
        condition: None,
    };
    let kinds = [CallerKind::Person, CallerKind::AgentForPerson];
    Policy {
        groups: vec![],
        roles: vec![],
        statements: kinds
            .into_iter()
            .flat_map(|who| ["Order", "Shipment"].map(|of| statement(who, of)))
            .collect(),
    }
}

/// The app. Every order move is here for one scenario or another, and the actions' names say what each
/// does: `Wait` makes an order straight into a timed status, `Hold` moves one there, `AddLines` spawns
/// two lines at once and names one on the order, and `Everything` does all a move can in its one commit.
pub fn app() -> App {
    const ANY: &[&str] = &["Open", "Waiting"];
    let first_line = Type::Sum([(name("None"), None), (name("Some"), Some(Type::Id(name("Line"))))].into());
    let no_line = Value::Sum {
        variant: name("None"),
        payload: None,
    };
    let names_line_a = Expr::Variant {
        name: name("Some"),
        payload: Some(Box::new(line_id("a"))),
    };
    let mut checked = action("Checked", "Order", from(ANY), vec![set("seen", now())], vec![]);
    checked.guard = vec![Require {
        condition: Expr::Binary(
            BinaryOp::GreaterOrEqual,
            Box::new(now()),
            Box::new(Expr::Field {
                of: Box::new(Expr::This),
                record: name("Order"),
                field: name("seen"),
            }),
        ),
        sentence: Sentence("a move's now is never before the time this order last saw".into()),
    }];
    let actions = vec![
        action(
            "Open",
            "Order",
            Sources::Absent,
            vec![set("status", status("Open")), set("seen", now())],
            vec![],
        ),
        action(
            "Wait",
            "Order",
            Sources::Absent,
            vec![set("status", status("Waiting")), set("seen", now())],
            vec![arm("expiry")],
        ),
        action(
            "Hold",
            "Order",
            from(&["Open"]),
            vec![set("status", status("Waiting"))],
            vec![arm("expiry")],
        ),
        action(
            "Release",
            "Order",
            from(&["Waiting"]),
            vec![set("status", status("Open"))],
            vec![cancel("expiry")],
        ),
        action("Remind", "Order", from(&["Waiting"]), vec![], vec![arm("reminder")]),
        action("Quiet", "Order", from(&["Waiting"]), vec![], vec![cancel("reminder")]),
        action("Touch", "Order", from(ANY), vec![set("seen", now())], vec![]),
        checked,
        action(
            "AddLines",
            "Order",
            from(ANY),
            vec![spawn_line("a"), spawn_line("b"), set("first_line", names_line_a)],
            vec![],
        ),
        action(
            "AddOverLine",
            "Order",
            from(ANY),
            vec![spawn_line("c"), spawn_line("a")],
            vec![],
        ),
        action(
            "FinishLine",
            "Order",
            from(ANY),
            vec![
                Effect::Set {
                    on: Target::Child {
                        record: name("Line"),
                        id: line_id("a"),
                    },
                    field: name("status"),
                    value: status("Done"),
                },
                set("seen", now()),
            ],
            vec![],
        ),
        action(
            "Everything",
            "Order",
            from(&["Open"]),
            vec![set("status", status("Waiting")), set("seen", now()), spawn_line("x")],
            vec![arm("expiry"), tell_the_shipment(), settle_later()],
        ),
        action("Settled", "Order", from(ANY), vec![set("seen", now())], vec![]),
        action("Expired", "Order", from(&["Waiting"]), vec![], vec![]),
        action("Reminded", "Order", from(&["Waiting"]), vec![], vec![]),
        action(
            "Told",
            "Shipment",
            Sources::Absent,
            vec![set("status", status("Told"))],
            vec![],
        ),
    ];
    App {
        records: vec![
            record(
                "Order",
                None,
                ANY,
                vec![
                    field("seen", Type::Time, None),
                    field("first_line", first_line, Some(no_line)),
                ],
            ),
            record("Line", Some("Order"), &["Fresh", "Done"], vec![]),
            record("Shipment", None, &["Told"], vec![]),
        ],
        policy: everyone_moves(&actions),
        actions,
        rules: vec![],
        timers: vec![
            timer("expiry", EXPIRY_MS, "Expired"),
            timer("reminder", REMINDER_MS, "Reminded"),
        ],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What the orders' actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct OrdersApp;
impl MoveTable for OrdersApp {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Orders = MachineFrom<OrdersApp>;

/// An agent acting for a person, as the door would verify one.
pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// A move of this action on this order, under this key.
pub fn move_of(called: &str, order: &str, key: &str) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: OpaqueId::new(order.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: trace_of(key),
        platform_positions: vec![PlatformPosition {
            log: "tenant-platform-log".to_owned(),
            position: 5,
        }],
    }
}

pub fn body_of(request: &MoveRequest) -> Vec<u8> {
    request.to_bytes().expect("a request of this app has a form")
}

pub fn request_of(request: &MoveRequest) -> Request {
    Request {
        actor: request.record.as_str().to_owned(),
        body: body_of(request),
    }
}

/// A time as a number, to add to and compare.
pub fn millis(time: &Time) -> i128 {
    let magnitude = time.0.magnitude().iter();
    let value = magnitude.fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    if time.0.is_negative() { -value } else { value }
}

pub fn time_of(ms: i128) -> Time {
    Time(Int::from_i128(ms))
}

/// One of the two times the kernel keeps on a record.
pub fn stamp<'a>(fields: &'a BTreeMap<Name, Value>, which: &str) -> Option<&'a Time> {
    match fields.get(&name(which)) {
        Some(Value::Time(time)) => Some(time),
        _ => None,
    }
}

/// What a commit wrote, by type and id, to say in a failure.
pub fn written_names(commit: &CommitRecord) -> Vec<String> {
    let each = commit.written.iter();
    each.map(|one| format!("{} {}", one.record.as_str(), one.id.as_str()))
        .collect()
}

/// One node's committed view of one actor's log, with the timers committed beside it.
#[derive(Debug)]
pub struct LogView {
    pub node: u64,
    pub actor: String,
    pub commits: Vec<CommitRecord>,
    pub timers: Vec<String>,
}

/// What each scenario holds of a log, wherever it looks.
pub trait LogRule {
    /// The rule, on a view that may have changed since it last looked.
    fn view(&mut self, view: &LogView) -> Result<(), String>;
    /// Hears each event, before it looks at any view.
    fn heard(&mut self, _event: &Event) {}
    /// The next move of the seed's workload, if it has one now.
    fn next(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }
}

/// A scenario that holds a [`LogRule`] on every node's view of every log, read again on each transition
/// that ends a run or a restore there, and every row's place in its log along with it.
#[derive(Debug, Default)]
pub struct Watching<R> {
    pub rule: R,
    unread: BTreeSet<(u64, String)>,
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
}
impl<R> Watching<R> {
    pub fn with(rule: R) -> Self {
        Self {
            rule,
            unread: BTreeSet::new(),
            reply: None,
            not_answered: None,
        }
    }
}
impl<R: LogRule> Watching<R> {
    fn read(&self, node: &NodeView<'_>, actor: &str) -> Result<Option<LogView>, String> {
        let (Some(rows), Some(timers)) = (node.rows(actor, LOG_PREFIX)?, node.timers(actor)?) else {
            return Ok(None);
        };
        let mut commits = Vec::with_capacity(rows.len());
        for (at, (key, row)) in rows.iter().enumerate() {
            let commit = CommitRecord::from_row(row)
                .map_err(|why| format!("{actor} on node {}: a row of its log does not read: {why:?}", node.id()))?;
            let first = commits
                .first()
                .map_or(commit.position, |first: &CommitRecord| first.position);
            let in_place = u64::try_from(at).is_ok_and(|at| first + at == commit.position);
            if !in_place || *key != log_key(commit.position) {
                return Err(format!(
                    "{actor} on node {}: row {at} under {} holds position {}",
                    node.id(),
                    String::from_utf8_lossy(key),
                    commit.position
                ));
            }
            commits.push(commit);
        }
        Ok(Some(LogView {
            node: node.id(),
            actor: actor.to_owned(),
            commits,
            timers,
        }))
    }
}
impl<R: LogRule> Scenario for Watching<R> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.rule.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.rule.heard(event);
        match event {
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if !self.unread.contains(&(node.id(), actor.clone())) {
                continue;
            }
            if let Some(view) = self.read(node, &actor)? {
                self.unread.remove(&(node.id(), actor));
                self.rule.view(&view)?;
            }
        }
        Ok(())
    }
}

/// A run's script stopped on this.
pub fn stopped(sim: &Sim<Orders>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// Nodes up, with no faults drawn and no time passing unless the work needs it: a request is answered,
/// and the answer comes back. A script's moves go this way, so what it sets out to test is always there.
pub fn ask<R: LogRule>(
    sim: &mut Sim<Orders>,
    checks: &mut Watching<R>,
    seed: u64,
    (from, actor): (u64, &str),
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    checks.reply = None;
    checks.not_answered = None;
    sim.send(from, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if checks.reply.is_none() && checks.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    if let Some(reply) = checks.reply.take() {
        return Ok(reply);
    }
    let said = checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(
        sim,
        seed,
        format!("{actor} was asked from node {from} and said {said}"),
    ))
}

/// The position a move's reply says it committed at. A move a script needs must commit.
pub fn applied(sim: &Sim<Orders>, seed: u64, what: &str, reply: &[u8]) -> Result<u64, Failure> {
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position }) => Ok(position),
        other => Err(stopped(
            sim,
            seed,
            format!("{what} did not commit: it answered {other:?}"),
        )),
    }
}

/// Moves of a seed's workload, each under a key of its own.
#[derive(Debug, Default)]
pub struct Workload {
    next_key: u64,
}
impl Workload {
    /// One of these actions on one of these orders.
    pub fn draw(&mut self, rng: &mut Schedule, actions: &[&str], orders: &[&str]) -> MoveRequest {
        self.next_key += 1;
        let key = format!("work-{}", self.next_key);
        let action = actions[rng.choose(actions.len())];
        let order = orders[rng.choose(orders.len())];
        move_of(action, order, &key)
    }
}

/// How a run under a scenario's faults goes, after its script.
pub fn under_faults() -> Options {
    Options {
        steps: STEPS_UNDER_FAULTS,
        ..Options::default()
    }
}

/// The log of this actor as this node has it now. A script reads it when no handler is open.
pub fn log_on(sim: &Sim<Orders>, seed: u64, node: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
    let world = sim.world();
    let nodes = world.nodes();
    let rows = nodes
        .iter()
        .find(|view| view.id() == node)
        .map(|view| view.rows(actor, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return Err(stopped(
            sim,
            seed,
            format!("node {node} has no log of {actor} to read: {rows:?}"),
        ));
    };
    rows.iter()
        .map(|(_, row)| {
            CommitRecord::from_row(row)
                .map_err(|why| stopped(sim, seed, format!("a row of {actor}'s log does not read: {why:?}")))
        })
        .collect()
}

/// What a run came to, for a machine `MachineFrom` makes, the failure in it if there was one.
pub fn ended<M: MakesMachine>(sim: &Sim<M>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(sim.trace_hash()),
    }
}

/// A seed's script, then the same rule under the seed's faults for the rest of the run.
pub fn script_then_faults<R: LogRule>(
    seed: u64,
    options: Options,
    rule: R,
    script: fn(&mut Sim<Orders>, &mut Watching<R>, u64) -> Result<(), Failure>,
) -> Ending {
    let mut checks = Watching::with(rule);
    let mut sim = match Sim::<Orders>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| sim.run(&mut checks));
    ended(&sim, went.err())
}

/// A W3C trace context for this key: a request's is one of these, or none.
fn trace_of(key: &str) -> Vec<u8> {
    let digest = temper_ir::hash::sha256(key.as_bytes()).hex();
    format!("00-{}-{}-01", &digest[..32], &digest[32..48]).into_bytes()
}
