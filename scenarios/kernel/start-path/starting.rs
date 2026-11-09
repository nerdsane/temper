//! What the scenarios of the start path share: a small real app and the real machine serving it, a real platform
//! log, how a caller asks either, and what each node says of each actor's start.
//!
//! An order is an actor of its own. `Open` makes one and `Hold` makes one with a timer armed, `Note` adds a commit
//! to its log, `Say` keeps a text on it, and `Picky` is a first move whose guard never holds, so the step refuses it
//! on the blank record.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Require, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest, WriteOutcome};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig, StartStatus};
use temper_kernel::{MakesMachine, Row};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};
use temper_step::{Planned, TransitionTable};

use crate::Ending;

pub const NODES: [u64; 3] = [1, 2, 3];
/// How long an order stays loaded with nothing to do.
pub const IDLE_MS: u64 = 5_000;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long after the move that arms it an order's `expiry` comes due: past an idle order's unload.
pub const EXPIRY_MS: i128 = 60_000;
/// The hash of the bundle these actors run under.
pub const BUNDLE: &str = "bundle-of-orders";
/// The position of the control actor's log these actors run under.
pub const CONTROL_POSITION: u64 = 1;
/// How many times, with time passing, one ask is sent before what it last heard stands.
const ATTEMPTS: usize = 6;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// What everything of an app sits under, in the runtime's names.
pub fn app_prefix(tenant: u128, app: u128) -> String {
    format!("t{tenant:032x}-a{app:032x}-")
}

/// The name the runtime holds an actor of an app under.
pub fn actor_of(tenant: u128, app: u128, actor: &str) -> String {
    format!("{}{actor}", app_prefix(tenant, app))
}

fn field_of(called: &str, ty: Type) -> Field {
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

/// What `Say` keeps, which reads as empty before it has said anything.
fn said_field() -> Field {
    Field {
        initial: Some(Value::Text(String::new())),
        ..field_of("said", Type::Text)
    }
}

fn to_status(variant: &str) -> Vec<Effect> {
    vec![Effect::Set {
        on: Target::This,
        field: name("status"),
        value: Expr::Variant {
            name: name(variant),
            payload: None,
        },
    }]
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

/// The app these scenarios run.
pub fn app() -> App {
    const ANY: [&str; 3] = ["Open", "Held", "Expired"];
    let any = || Sources::Statuses(ANY.iter().map(|one| name(one)).collect());
    let arm_expiry = FollowOn::ArmTimer {
        timer: name("expiry"),
        input: BTreeMap::new(),
    };
    let mut picky = action("Picky", Sources::Absent, to_status("Open"), vec![]);
    picky.guard = vec![Require {
        condition: Expr::Literal(Value::Bool(false)),
        sentence: Sentence("this first move never goes through".to_owned()),
    }];
    let keeps_the_text = vec![Effect::Set {
        on: Target::This,
        field: name("said"),
        value: Expr::Input(name("text")),
    }];
    let mut say = action("Say", any(), keeps_the_text, vec![]);
    say.input = InputSchema {
        keys: vec![InputKey {
            name: name("text"),
            ty: Type::Text,
            source: InputSource::Caller,
        }],
    };
    let actions = vec![
        action("Open", Sources::Absent, to_status("Open"), vec![]),
        action("Hold", Sources::Absent, to_status("Held"), vec![arm_expiry]),
        action("Note", any(), vec![], vec![]),
        say,
        action(
            "Expire",
            Sources::Statuses([name("Held")].into_iter().collect()),
            to_status("Expired"),
            vec![],
        ),
        picky,
    ];
    let everyone = |who: CallerKind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
        },
        condition: None,
    };
    let statuses = Type::Sum(ANY.iter().map(|one| (name(one), None)).collect());
    App {
        records: vec![Record {
            name: name("Order"),
            fields: vec![field_of("status", statuses), said_field()],
            status: name("status"),
            status_sentences: BTreeMap::new(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![everyone(CallerKind::AgentForPerson)],
        },
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("expiry"),
            record: name("Order"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(EXPIRY_MS))),
            },
            fires: name("Expire"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

pub fn the_table() -> TransitionTable {
    TransitionTable::new(app())
}

/// What the orders' actors serve: this app's table, under this bundle and control position.
#[derive(Debug)]
pub struct OrdersApp;
impl MoveTable for OrdersApp {
    fn table() -> TransitionTable {
        the_table()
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

/// This move on this order, under this key.
pub fn move_of(called: &str, order: &str, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        action: name(called),
        record: OpaqueId::new(order.to_owned()),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// `Say`, of this text, on this order, under this key.
pub fn say_of(text: &str, order: &str, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        action: name("Say"),
        record: OpaqueId::new(order.to_owned()),
        input: vec![("text".to_owned(), Value::Text(text.to_owned()))],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// A read of this order, as a caller asks through the read door.
pub fn read_of(order: &str) -> Vec<u8> {
    let request = ReadRequest {
        record: name("Order"),
        id: OpaqueId::new(order.to_owned()),
        principal: the_agent(),
    };
    request.to_bytes().expect("a read of this app has a form")
}

/// The operator's configuration naming this issuer, with these keys.
pub fn naming(issuer: &str, keys: Value) -> OperatorConfig {
    OperatorConfig {
        platform_issuer: Some(ConfiguredIssuer {
            issuer: issuer.to_owned(),
            keys,
        }),
    }
}

/// A key set of one key, whose id says which version it is.
pub fn keys(version: u64) -> Value {
    Value::List(vec![Value::Record(BTreeMap::from([
        (name("kid"), Value::Text(format!("k{version}"))),
        (name("crv"), Value::Text("P-256".to_owned())),
        (
            name("x"),
            Value::Text("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296".to_owned()),
        ),
        (
            name("y"),
            Value::Text("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5".to_owned()),
        ),
    ]))])
}

/// A position of a log, in the form a platform log's input takes.
pub fn position_value(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}

/// A log's commits, as the rows hold them.
pub fn commits_in(rows: &[Row]) -> Result<Vec<CommitRecord>, String> {
    let of_the_log = rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
    of_the_log
        .map(|(_, row)| CommitRecord::from_row(row).map_err(|why| format!("a row of a log does not read: {why:?}")))
        .collect()
}

/// A log leaves an arming of `expiry` live: it was armed, and no fire has spent it.
fn expiry_is_live(commits: &[CommitRecord]) -> bool {
    let armed = |commit: &CommitRecord| {
        let mut follow_ons = commit.follow_ons.iter();
        follow_ons.any(|one| matches!(one, Planned::ArmTimer { timer, .. } if *timer == name("expiry")))
    };
    commits.iter().any(armed) && !commits.iter().any(|commit| commit.action == name("Expire"))
}

/// What a run hears, and the rule [`Heard::holding_ready_to_its_word`] turns on, on every transition: a caller's
/// handler runs only on a holder its node reports ready, and an actor is reported ready only once its first
/// snapshot is stored and every arming its log leaves live is loaded.
#[derive(Debug, Default)]
pub struct Heard {
    /// How the last call with this body ended.
    ended: BTreeMap<Vec<u8>, Event>,
    /// The actors some node began to restore.
    pub claimed: BTreeSet<String>,
    /// The actors a handler ran on, and with what.
    pub ran: BTreeSet<String>,
    pub unloaded: BTreeSet<String>,
    /// How many restores have ended.
    pub restores: u64,
    /// The seed's workload.
    pub work: Vec<Request>,
    holds_ready: bool,
    /// What callers have sent.
    callers: BTreeSet<Vec<u8>>,
    /// The epoch each node last restored each actor under.
    epochs: BTreeMap<(u64, String), u64>,
    /// Each start seen reported ready.
    ready_starts: BTreeSet<(u64, String, u64)>,
}

impl Heard {
    pub fn holding_ready_to_its_word() -> Self {
        Self {
            holds_ready: true,
            ..Self::default()
        }
    }
    /// How many starts have been seen reported ready.
    pub fn ready_seen(&self) -> usize {
        self.ready_starts.len()
    }
    /// A workload's request, which is a caller's like any other.
    pub fn sends(&mut self, request: Request) {
        self.callers.insert(request.body.clone());
        self.work.push(request);
    }

    fn look_at_a_ready_start(&mut self, world: &World<'_>, node: &NodeView<'_>, actor: &str) -> Result<(), String> {
        let Some(epoch) = self.epochs.get(&(node.id(), actor.to_owned())).copied() else {
            return Err(format!(
                "{actor} is reported ready on node {} and no restore there has ended",
                node.id()
            ));
        };
        let start = (node.id(), actor.to_owned(), epoch);
        if self.ready_starts.contains(&start) {
            return Ok(());
        }
        let files = world.stored_files(actor);
        if !files.iter().any(|file| file.snapshot && file.epoch >= epoch) {
            return Err(format!(
                "{actor} is reported ready on node {} under epoch {epoch} with no first snapshot stored, in {files:?}",
                node.id()
            ));
        }
        // A handler has the database open: its next look reads the rows.
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(());
        };
        if expiry_is_live(&commits_in(&rows)?) && node.earliest_timer_ms(actor).is_none() {
            return Err(format!(
                "{actor} is reported ready on node {} and the arming its log leaves live is not loaded",
                node.id()
            ));
        }
        self.ready_starts.insert(start);
        Ok(())
    }
}

impl Scenario for Heard {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        self.work.pop()
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, .. } | Event::NotAnswered { body, .. } => {
                self.ended.insert(body.clone(), event.clone());
            }
            Event::RestoreBegan { actor, .. } => {
                self.claimed.insert(actor.clone());
            }
            Event::Restored { node, actor, epoch, .. } => {
                self.restores += 1;
                self.epochs.insert((*node, actor.clone()), *epoch);
            }
            Event::Unloaded { actor, .. } => {
                self.unloaded.insert(actor.clone());
            }
            Event::Started { node, actor, body, .. } => {
                self.ran.insert(actor.clone());
                let nodes = world.nodes();
                let here = nodes.iter().find(|one| one.id() == *node);
                let status = here.map(|one| one.start_status(actor));
                if self.holds_ready && self.callers.contains(body) && !matches!(status, Some(StartStatus::Ready { .. }))
                {
                    return Err(format!(
                        "a caller's request ran on {actor} on node {node}, whose start there reports {status:?}"
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        if !self.holds_ready {
            return Ok(());
        }
        for node in world.nodes() {
            for actor in node.actors() {
                if matches!(node.start_status(&actor), StartStatus::Ready { .. }) {
                    self.look_at_a_ready_start(world, &node, &actor)?;
                }
            }
        }
        Ok(())
    }
}

/// One run of a script.
#[derive(Debug)]
pub struct Run<M: MakesMachine> {
    pub sim: Sim<M>,
    pub heard: Heard,
    pub seed: u64,
    next_key: u64,
}

impl<M: MakesMachine> Run<M> {
    pub fn start(seed: u64, options: Options, mut heard: Heard) -> Result<Self, Failure> {
        let sim = Sim::<M>::start(seed, options, &mut heard)?;
        Ok(Self {
            sim,
            heard,
            seed,
            next_key: 0,
        })
    }

    pub fn fail<T>(&self, message: impl Into<String>) -> Result<T, Failure> {
        Err(Failure {
            seed: self.seed,
            transition: self.sim.world().transition(),
            message: message.into(),
            trace: self.sim.trace_hash(),
        })
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    /// Time passes on the nodes that are up.
    pub fn pass(&mut self, ms: u64) -> Result<(), Failure> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.heard)
    }

    /// A key no other request here has.
    pub fn next_key(&mut self) -> String {
        self.next_key += 1;
        format!("key-{}", self.next_key)
    }

    /// One ask with nothing sent again, and what has been heard of it once what it set going has settled.
    pub fn ask_once(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<Event>, Failure> {
        self.heard.callers.insert(body.to_vec());
        self.heard.ended.remove(body);
        self.sim.send(from, actor, body, &mut self.heard)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(self.heard.ended.get(body).cloned())
    }

    /// An ask sent again, with time passing, until something answers it, and the last thing it heard.
    pub fn ask(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.heard.callers.insert(body.to_vec());
        let mut last = None;
        for _ in 0..ATTEMPTS {
            self.heard.ended.remove(body);
            let sender = if self.up().contains(&from) {
                from
            } else {
                self.up().first().copied().unwrap_or(from)
            };
            self.sim.send(sender, actor, body, &mut self.heard)?;
            self.sim.drive(&mut self.heard, |_| true, |_| false)?;
            if !self.heard.ended.contains_key(body) {
                self.pass(PAST_ANY_LEASE_MS)?;
            }
            last = self.heard.ended.get(body).cloned().or(last);
            if matches!(last, Some(Event::Answered { .. })) {
                break;
            }
            self.pass(PAST_ANY_LEASE_MS)?;
        }
        match last {
            Some(event) => Ok(event),
            None => self.fail(format!("{actor} was asked from node {from} and said nothing at all")),
        }
    }

    /// How the last call with this body ended, if one has.
    pub fn heard_of(&self, body: &[u8]) -> Option<Event> {
        self.heard.ended.get(body).cloned()
    }

    /// What a read of this order came to.
    pub fn read(&mut self, from: u64, order: &str) -> Result<ReadOutcome, Failure> {
        let ended = self.ask(from, order, &read_of(order))?;
        match ended.read_outcome() {
            Some(outcome) => Ok(outcome),
            None => self.fail(format!("a read of {order} ended as {ended:?}")),
        }
    }

    /// A move a script needs committed.
    pub fn committed(&mut self, from: u64, order: &str, action: &str) -> Result<u64, Failure> {
        let key = self.next_key();
        let ended = self.ask(from, order, &move_of(action, order, &key))?;
        match ended.write_outcome() {
            Some(WriteOutcome::Committed { receipt }) => Ok(receipt.position),
            other => self.fail(format!("{action} on {order} from node {from} was told {other:?}")),
        }
    }

    /// A move a script needs committed, already in its form.
    pub fn committed_body(&mut self, from: u64, order: &str, body: &[u8]) -> Result<u64, Failure> {
        let ended = self.ask(from, order, body)?;
        match ended.write_outcome() {
            Some(WriteOutcome::Committed { receipt }) => Ok(receipt.position),
            other => self.fail(format!("a move on {order} from node {from} was told {other:?}")),
        }
    }

    /// Each node's say on this actor's start.
    pub fn statuses(&self, actor: &str) -> Vec<(u64, StartStatus)> {
        let world = self.sim.world();
        let nodes = world.nodes();
        nodes.iter().map(|node| (node.id(), node.start_status(actor))).collect()
    }

    /// Some node reports this actor ready, having had a typed answer from a read through the read door.
    pub fn is_ready(&self, actor: &str) -> bool {
        let statuses = self.statuses(actor);
        statuses
            .iter()
            .any(|(_, status)| matches!(status, StartStatus::Ready { .. }))
    }

    /// Every row of this actor, as the node with the longest copy of it has them.
    pub fn rows_of(&self, actor: &str) -> Result<Vec<Row>, Failure> {
        let world = self.sim.world();
        let mut best: Vec<Row> = vec![];
        for node in world.nodes() {
            if !node.ready(actor) {
                continue;
            }
            match node.rows(actor, b"") {
                Ok(Some(rows)) if rows.len() >= best.len() => best = rows,
                Ok(_) => {}
                Err(why) => return self.fail(format!("{actor}'s rows on node {}: {why}", node.id())),
            }
        }
        Ok(best)
    }

    /// Every node dies at once, stays down past any lease, and comes back.
    pub fn every_node_restarts(&mut self) -> Result<(), Failure> {
        for node in self.up() {
            self.sim.apply(Step::Crash(node), &mut self.heard)?;
        }
        self.sim.pass(PAST_ANY_LEASE_MS, &[], &mut self.heard)?;
        for node in NODES {
            self.sim.apply(Step::Boot(node), &mut self.heard)?;
        }
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(())
    }
}

/// A run of platform logs, with the operator's configuration naming what the options say.
pub type Platform = Run<PlatformMachine>;

impl Platform {
    /// One ask of a platform log, as the platform.
    pub fn ask_log(
        &mut self,
        log: &str,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformReply, Failure> {
        self.next_key += 1;
        let request = PlatformRequest {
            key: self.next_key,
            action,
            input,
            principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
            verified_under: None,
        };
        let body = match request.to_bytes() {
            Ok(body) => body,
            Err(why) => return self.fail(format!("a platform form did not read: {}", why.0)),
        };
        let ended = self.ask(NODES[0], log, &body)?;
        let Event::Answered { reply, .. } = &ended else {
            return self.fail(format!("{} on {log} ended as {ended:?}", action.word()));
        };
        match PlatformReply::from_bytes(reply) {
            Ok(reply) => Ok(reply),
            Err(why) => self.fail(format!("a platform form did not read: {}", why.0)),
        }
    }

    /// What the cluster's log says of the platform issuer, if it holds one.
    pub fn stored_issuer(&mut self) -> Result<Option<ConfiguredIssuer>, Failure> {
        match self.ask_log(CLUSTER_LOG, PlatformAction::ReadPlatformIssuer, vec![])? {
            PlatformReply::Found { fact, .. } => {
                let (Some(Value::Text(issuer)), Some(keys)) =
                    (fact.get(&name(field::ISSUER)), fact.get(&name(field::KEYS)))
                else {
                    return self.fail(format!("the platform issuer's fact reads {fact:?}"));
                };
                Ok(Some(ConfiguredIssuer {
                    issuer: issuer.clone(),
                    keys: keys.clone(),
                }))
            }
            PlatformReply::Refused { .. } => Ok(None),
            PlatformReply::Applied { .. } => self.fail("a read of the platform issuer committed"),
        }
    }
}

/// What a run came to, the failure in it if there was one.
pub fn ended<M: MakesMachine>(run: &Run<M>, went: Result<(), Failure>) -> Ending {
    match went {
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        Ok(()) => Ending::passed(run.sim.trace_hash()),
    }
}

/// A seed's script on a new run.
pub fn scripted<M: MakesMachine>(
    seed: u64,
    options: Options,
    heard: Heard,
    script: fn(&mut Run<M>) -> Result<(), Failure>,
) -> Ending {
    let mut run = match Run::<M>::start(seed, options, heard) {
        Ok(run) => run,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut run);
    ended(&run, went)
}
