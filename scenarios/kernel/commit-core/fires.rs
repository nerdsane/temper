//! What the scenarios of a fire's whole move share: the orders' app with fires that do something, the real
//! machine serving it, and how a script waits on a fire.
//!
//! In `orders.rs` a fire changes nothing and leaves nothing, and is due days after any run ends. Here an order
//! that starts waiting arms `expiry`, due within a run, and `deadline`, due after any. `Expired`, its fire, moves
//! the order to `Lapsed`, copies what the order saw onto it, spawns a line, arms `reminder`, cancels `deadline`,
//! tells the shipment and leaves an intent. `Reminded`, the fire of that `reminder`, moves it back to `Open`.
//! Only what a fire wrote lets `Reopen` and `FinishLapse` through. So each of those facts is one a commit can
//! lose and a later move can notice.
use super::orders::{
    self, BUNDLE, CONTROL_POSITION, LogRule, LogView, PAST_ANY_LEASE_MS, SHIPMENT, Watching, ended, name,
};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::{BinaryOp, Context, Expr};
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MachineFrom, MoveReply, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, Failure, NodeView, Options, Sim};
use temper_step::{Planned, TransitionTable};

/// How long after the move that arms it `expiry` comes due.
pub const EXPIRES_IN_MS: i128 = 2_000;
/// How long after the fire that arms it `reminder` comes due: long enough for a script's moves to go first.
pub const REMINDS_IN_MS: i128 = 5_000;
/// How long after the move that arms it `deadline` comes due, which is after any run ends.
const DEADLINE_IN_MS: i128 = 7 * 24 * 60 * 60 * 1_000;
/// Long enough for every timer armed before it to come due and fire, and for a lease to be taken or lost.
const FIRES_WITHIN_MS: u64 = 3 * PAST_ANY_LEASE_MS;
/// How much time passes before looking again.
const LOOK_EVERY_MS: u64 = 1_000;

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn status(variant: &str) -> Expr {
    Expr::Variant {
        name: name(variant),
        payload: None,
    }
}

fn now() -> Expr {
    Expr::Context(Context::Now)
}

/// The line a fire spawns.
fn lapse_line() -> Expr {
    Expr::Binary(
        BinaryOp::ChildId,
        Box::new(Expr::This),
        Box::new(Expr::Literal(Value::Text("lapse".into()))),
    )
}

fn arm(timer: &str) -> FollowOn {
    FollowOn::ArmTimer {
        timer: name(timer),
        input: Default::default(),
    }
}

fn cancel(timer: &str) -> FollowOn {
    FollowOn::CancelTimer { timer: name(timer) }
}

fn action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Order"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn from(status: &str) -> Sources {
    Sources::Statuses(vec![name(status)])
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

/// The actions this app has in place of the orders' own, or beside them.
fn actions_that_fire() -> Vec<Action> {
    let tell = FollowOn::Message {
        record: name("Shipment"),
        action: name("Told"),
        to: Expr::Literal(shipment()),
        input: Default::default(),
        paths: OutcomePaths::default(),
    };
    let settle = FollowOn::Intent {
        action: name("Settled"),
        on: Target::This,
        input: Default::default(),
    };
    let seen = Expr::Field {
        of: Box::new(Expr::This),
        record: name("Order"),
        field: name("seen"),
    };
    let spawn = Effect::Spawn {
        record: name("Line"),
        id: lapse_line(),
        fields: [(name("status"), status("Fresh"))].into(),
    };
    let finish = Effect::Set {
        on: Target::Child {
            record: name("Line"),
            id: lapse_line(),
        },
        field: name("status"),
        value: status("Done"),
    };
    let waits = || vec![arm("expiry"), arm("deadline")];
    vec![
        action(
            "Wait",
            Sources::Absent,
            vec![set("status", status("Waiting")), set("seen", now())],
            waits(),
        ),
        action("Hold", from("Open"), vec![set("status", status("Waiting"))], waits()),
        action(
            "Release",
            from("Waiting"),
            vec![set("status", status("Open"))],
            vec![cancel("expiry"), cancel("deadline")],
        ),
        action(
            "Expired",
            from("Waiting"),
            vec![set("status", status("Lapsed")), set("seen_then", seen), spawn],
            vec![arm("reminder"), cancel("deadline"), tell, settle],
        ),
        action(
            "Reminded",
            from("Lapsed"),
            vec![set("status", status("Open")), set("reminded", now())],
            vec![],
        ),
        action("Overdue", from("Lapsed"), vec![], vec![]),
        action("Reopen", from("Lapsed"), vec![set("status", status("Open"))], vec![]),
        action("FinishLapse", from("Lapsed"), vec![finish], vec![]),
    ]
}

/// The orders' Order, able to lapse and holding what its fires wrote.
fn order_that_lapses(order: &mut Record) {
    let statuses = ["Open", "Waiting", "Lapsed"].map(|status| (name(status), None));
    for field in order.fields.iter_mut().filter(|field| field.name == name("status")) {
        field.ty = Type::Sum(statuses.clone().into());
    }
    let starts_at_nothing = |called: &str| Field {
        name: name(called),
        ty: Type::Time,
        index: false,
        server_derived: false,
        personal_to: None,
        initial: Some(Value::Time(Time(Int::from_i128(0)))),
        elements_owned_by: None,
        third_party: None,
        short_lived: None,
        sentence: None,
    };
    order.fields.push(starts_at_nothing("seen_then"));
    order.fields.push(starts_at_nothing("reminded"));
}

/// The app: the orders', with fires that do something.
pub fn app() -> App {
    let mut app = orders::app();
    let replaced = actions_that_fire();
    app.actions
        .retain(|action| !replaced.iter().any(|one| one.name == action.name));
    let ours = replaced.iter().map(|action| ActionRef(action.name.clone())).collect();
    app.actions.extend(replaced);
    app.policy.statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::AgentForPerson),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: ours,
        },
        condition: None,
    });
    for order in app.records.iter_mut().filter(|record| record.name == name("Order")) {
        order_that_lapses(order);
    }
    app.timers = vec![
        timer("expiry", EXPIRES_IN_MS, "Expired"),
        timer("reminder", REMINDS_IN_MS, "Reminded"),
        timer("deadline", DEADLINE_IN_MS, "Overdue"),
    ];
    app
}

/// The one shipment a fire tells.
fn shipment() -> Value {
    Value::Id {
        record: name("Shipment"),
        id: OpaqueId::new(SHIPMENT.to_owned()),
    }
}

/// All that this action, as a fire that happened, leaves for later at this time.
pub fn left_by_the_fire(action: &Name, at: &Time) -> Vec<Planned<Value>> {
    if *action != name("Expired") {
        return vec![];
    }
    vec![
        Planned::ArmTimer {
            timer: name("reminder"),
            at: Value::Time(orders::time_of(orders::millis(at) + REMINDS_IN_MS)),
            input: Default::default(),
        },
        Planned::CancelTimer {
            timer: name("deadline"),
        },
        Planned::Message {
            action: name("Told"),
            to: shipment(),
            input: Default::default(),
            paths: OutcomePaths::default(),
        },
        Planned::Intent {
            action: name("Settled"),
            on: None,
            input: Default::default(),
        },
    ]
}

/// What this app's actors serve, under the orders' bundle and control position.
#[derive(Debug)]
pub struct FiringApp;
impl MoveTable for FiringApp {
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
pub type Firing = MachineFrom<FiringApp>;

/// The timers a log holds armed, one row at a time, as its rows say.
#[derive(Debug, Default)]
pub struct ArmedInTheLog {
    armed: BTreeMap<Name, (Time, u64)>,
}
impl ArmedInTheLog {
    /// Follows one commit. If it fires a timer, this says the position of the commit that armed it.
    pub fn follow(&mut self, commit: &CommitRecord) -> Option<u64> {
        let spent = commit.fired.as_ref().and_then(|timer| self.armed.remove(timer));
        for follow_on in &commit.follow_ons {
            match follow_on {
                Planned::ArmTimer {
                    timer,
                    at: Value::Time(at),
                    ..
                } => {
                    self.armed.insert(timer.clone(), (at.clone(), commit.position));
                }
                Planned::CancelTimer { timer } => {
                    self.armed.remove(timer);
                }
                _ => {}
            }
        }
        spent.map(|(_, armed_at)| armed_at)
    }

    /// When the soonest of them is due.
    pub fn soonest(&self) -> Option<&Time> {
        self.armed.values().map(|(due, _)| due).min()
    }

    /// Which timers are armed, by name.
    pub fn names(&self) -> BTreeSet<&str> {
        self.armed.keys().map(Name::as_str).collect()
    }
}

/// What a rule keeps of how each call ended and of the fires its log holds.
#[derive(Debug, Default)]
pub struct Heard {
    reply: Option<Vec<u8>>,
    not_answered: Option<String>,
    fires: BTreeSet<(String, u64)>,
}
impl Heard {
    pub fn event(&mut self, event: &Event) {
        match event {
            Event::Answered { reply, .. } => self.reply = Some(reply.clone()),
            Event::NotAnswered { error, .. } => self.not_answered = Some(error.clone()),
            _ => {}
        }
    }

    /// Notes each fire this view holds. A commit that says the host gave up on a timer is no fire.
    pub fn read(&mut self, view: &LogView) {
        let is_a_fire = |commit: &&CommitRecord| commit.cause == CommitCause::Move(Cause::TimerFire);
        let fires = view.commits.iter().filter(is_a_fire);
        let at = fires.map(|commit| (view.actor.clone(), commit.position));
        self.fires.extend(at);
    }
}

/// A rule that keeps what a script needs to know.
pub trait Hearing: LogRule {
    fn ears(&mut self) -> &mut Heard;
}

/// A run's script stopped on this.
pub fn stopped(sim: &Sim<Firing>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// With no faults drawn and no time passing unless the work needs it, a request is answered.
pub fn ask<R: Hearing>(
    sim: &mut Sim<Firing>,
    checks: &mut Watching<R>,
    seed: u64,
    (from, actor): (u64, &str),
    body: &[u8],
) -> Result<Vec<u8>, Failure> {
    let ears = checks.rule.ears();
    ears.reply = None;
    ears.not_answered = None;
    sim.send(from, actor, body, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let ears = checks.rule.ears();
    if ears.reply.is_none() && ears.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, checks)?;
    }
    let ears = checks.rule.ears();
    if let Some(reply) = ears.reply.take() {
        return Ok(reply);
    }
    let said = ears.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(
        sim,
        seed,
        format!("{actor} was asked from node {from} and said {said}"),
    ))
}

/// This move of a script commits, on this node, and its position comes back.
pub fn commits<R: Hearing>(
    sim: &mut Sim<Firing>,
    checks: &mut Watching<R>,
    seed: u64,
    node: u64,
    (action, actor, key): (&str, &str, &str),
) -> Result<u64, Failure> {
    let body = orders::body_of(&orders::move_of(action, actor, key));
    let reply = ask(sim, checks, seed, (node, actor), &body)?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Applied { position }) => Ok(position),
        other => Err(stopped(
            sim,
            seed,
            format!("{action} on {actor} did not commit: it answered {other:?}"),
        )),
    }
}

/// This move of a script is refused, on this node.
pub fn refused<R: Hearing>(
    sim: &mut Sim<Firing>,
    checks: &mut Watching<R>,
    seed: u64,
    node: u64,
    (action, actor, key): (&str, &str, &str),
) -> Result<(), Failure> {
    let body = orders::body_of(&orders::move_of(action, actor, key));
    let reply = ask(sim, checks, seed, (node, actor), &body)?;
    match MoveReply::from_bytes(&reply) {
        Ok(MoveReply::Refused { .. }) => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("{action} on {actor} should find what the last commit left and refuse: it answered {other:?}"),
        )),
    }
}

/// Time passes on these nodes until this many fires are in the logs read, every timer armed by now among them.
pub fn until_fires<R: Hearing>(
    sim: &mut Sim<Firing>,
    checks: &mut Watching<R>,
    seed: u64,
    nodes: &[u64],
    wanted: usize,
) -> Result<(), Failure> {
    let mut waited = 0;
    while checks.rule.ears().fires.len() < wanted && waited < FIRES_WITHIN_MS {
        sim.pass(LOOK_EVERY_MS, nodes, checks)?;
        waited += LOOK_EVERY_MS;
    }
    let read = checks.rule.ears().fires.len();
    if read < wanted {
        return Err(stopped(
            sim,
            seed,
            format!("{wanted} timers were due by now, and the logs hold {read} fires"),
        ));
    }
    Ok(())
}

/// The log of this actor as this node has it now. A script reads it when no handler is open.
pub fn log_on(sim: &Sim<Firing>, seed: u64, node: u64, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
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

type Script<R> = fn(&mut Sim<Firing>, &mut Watching<R>, u64) -> Result<(), Failure>;

/// A seed's script, then the same rule under the seed's faults for the rest of the run.
pub fn script_then_faults<R: Hearing>(seed: u64, options: Options, rule: R, script: Script<R>) -> Ending {
    let mut checks = Watching::with(rule);
    let mut sim = match Sim::<Firing>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut checks, seed).and_then(|()| sim.run(&mut checks));
    ended(&sim, went.err())
}
