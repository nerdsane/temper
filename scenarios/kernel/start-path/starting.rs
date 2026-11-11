//! What the scenarios of the start path share: a small real app and the real machine serving it, a real platform
//! log, how a caller asks either, and what each node says of each actor's start.
//!
//! An order is an actor of its own. `Open` makes one and `Hold` makes one with a timer armed, `Note` adds a commit
//! to its log, and `Picky` is a first move whose guard never holds, so the step refuses it on the blank record.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Require, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest, WriteOutcome};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig, ReadAnswer, StartFailure, StartStatus};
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
pub const BUNDLE: &str = "822d14d1a8fc7cd0e5ba89cdac8b9c4a9578a5dc0d1748b509d222df3276f092";
/// The position of the control actor's log these actors run under: the first, as serve starts every app it holds.
pub const CONTROL_POSITION: u64 = 0;
/// How many times, with time passing, one ask is sent before what it last heard stands.
const ATTEMPTS: usize = 6;
/// How many times a caller asks a door whose listing keeps failing, under faults that end.
const DOOR_ASKS: usize = 16;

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

pub fn field_of(called: &str, ty: Type) -> Field {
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
        input: Default::default(),
    };
    let mut picky = action("Picky", Sources::Absent, to_status("Open"), vec![]);
    picky.guard = vec![Require {
        condition: Expr::Literal(Value::Bool(false)),
        sentence: Sentence("this first move never goes through".into()),
    }];
    let actions = vec![
        action("Open", Sources::Absent, to_status("Open"), vec![]),
        action("Hold", Sources::Absent, to_status("Held"), vec![arm_expiry]),
        action("Note", any(), vec![], vec![]),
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
            fields: vec![field_of("status", statuses)],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![
                everyone(CallerKind::AgentForPerson),
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::AgentForPerson),
                    what: What::Reads {
                        record: RecordRef(name("Order")),
                        fields: ReadFields::All,
                    },
                    condition: None,
                },
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Platform),
                    what: What::Reads {
                        record: RecordRef(name("Order")),
                        fields: ReadFields::All,
                    },
                    condition: None,
                },
            ],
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

/// The tenant and the app the orders' actors are held under, by which a node names them.
pub const ORDERS_TENANT: u128 = 3;
pub const ORDERS_APP: u128 = 31;

/// The name a node's door gives the actor of the order with this id.
pub fn an_order(id: &str) -> String {
    actor_of(ORDERS_TENANT, ORDERS_APP, &name_at_the_door(&name("Order"), id))
}

/// The one real machine a node runs, serving the orders' app as the node holds it (`orders_on_the_seam`), not a table
/// of its own (inventory E-W85).
pub type Orders = ServedMachine;

/// `on_the_seam`, with the orders' app held as a node holds it: this app's table under its bundle, from the control
/// actor's first position.
pub fn orders_on_the_seam() -> Options {
    let serving = Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    };
    Options {
        apps: vec![(
            actor_of(ORDERS_TENANT, ORDERS_APP, "any"),
            HeldBundle::of(app(), serving),
        )],
        ..on_the_seam()
    }
}

/// An agent acting for a person, as the door would verify one.
pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

/// The id of the record an actor of this name holds, which is the name past its scope: the scope is the kernel's, and no
/// part of an id. An order's actor goes by the door's name, `Order-` and its id, which for the ids here, letters, digits
/// and `-` alone, is that id unchanged.
pub fn id_held_by(actor: &str) -> OpaqueId {
    match mint_running(actor) {
        Ok(RunningScope::Actor(actor)) => {
            let own = actor.scope().actor().as_str();
            OpaqueId::new(own.strip_prefix("Order-").unwrap_or(own).to_owned())
        }
        Ok(RunningScope::PlatformLog(_)) | Err(_) => OpaqueId::new(actor.to_owned()),
    }
}

/// This move on this order, under this key.
pub fn move_of(called: &str, order: &str, key: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: name("Order"),
        action: name(called),
        record: id_held_by(order),
        input: vec![],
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
        id: id_held_by(order),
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
    Value::List(vec![Value::Record(
        BTreeMap::from([
            (name("kid"), Value::Text(format!("k{version}").into())),
            (name("crv"), Value::Text("P-256".into())),
            (
                name("x"),
                Value::Text("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296".into()),
            ),
            (
                name("y"),
                Value::Text("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5".into()),
            ),
        ])
        .into(),
    )])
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

/// How a run of these goes: with the seam on, which is what section 0 of SPEC says a node has, and all the kinds of
/// fault the simulator draws, which only come while a script is in `Sim::run`.
pub fn on_the_seam() -> Options {
    Options {
        seam: true,
        ..Options::default()
    }
}

/// Is this what a fault can make of a healthy actor's start? A disk that fails or fills, or a recovery cut short,
/// says nothing of what the actor holds or of what its app's bundle is, and none of it panicked (S-TENANT-05).
const fn a_fault_can_say(why: StartFailure) -> bool {
    matches!(why, StartFailure::StoreCannotWrite | StartFailure::RecoveryFailed)
}

/// What a run hears, and the rules [`Heard::holding_ready_to_its_word`] turns on, on every transition: a caller's
/// handler runs only on a holder its node reports ready; an actor is reported ready only once its first snapshot is
/// stored and every arming its log leaves live is loaded, and with the answer its read through the read door must
/// have had; and only an actor a script damaged reports anything but what a fault can make of a start.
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
    /// The asks of the seed's workload still to come, each of which the seed makes something of.
    pub work: Vec<Request>,
    /// How many of them it has drawn.
    drawn: u64,
    holds_ready: bool,
    /// What callers have sent.
    callers: BTreeSet<Vec<u8>>,
    /// The epoch each node last restored each actor under.
    epochs: BTreeMap<(u64, String), u64>,
    /// Each start seen reported ready.
    ready_starts: BTreeSet<(u64, String, u64)>,
    /// What a start of each of these has to have read through the read door, from here on.
    reads: BTreeMap<String, ReadAnswer>,
    /// The position each of these answered before its nodes died, which no later read may come in behind.
    answered: BTreeMap<String, u64>,
    /// The actors a script damaged, and what their starts may say of it.
    damaged: BTreeMap<String, StartFailure>,
}

impl Heard {
    pub fn holding_ready_to_its_word() -> Self {
        Self {
            holds_ready: true,
            ..Self::default()
        }
    }
    /// From here on, every start of this actor that reports ready has to have read this.
    pub fn reads_as(&mut self, actor: &str, read: ReadAnswer) {
        self.reads.insert(actor.to_owned(), read);
    }
    /// This actor answered this position before its nodes died: from here on no read of it comes in behind that.
    pub fn answered(&mut self, actor: &str, position: u64) {
        self.answered.insert(actor.to_owned(), position);
    }
    /// A script damaged this actor, so its start may say this. Its handler may still run, to fail what it is asked.
    pub fn damaged(&mut self, actor: &str, why: StartFailure) {
        self.damaged.insert(actor.to_owned(), why);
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

    /// What the seed makes of one ask of the workload: the ask itself, a read of its actor, or on an order of the
    /// same app that nothing has asked for yet, a first move, a read, or a first move the step refuses.
    fn draw(&mut self, asked: Request, rng: &mut Schedule) -> Request {
        self.drawn += 1;
        let fresh = format!("{}-drawn-{}", asked.actor, self.drawn);
        let key = format!("drawn-{}", self.drawn);
        let (actor, body) = match rng.choose(6) {
            0 => (asked.actor.clone(), read_of(&asked.actor)),
            1 => (fresh.clone(), move_of("Open", &fresh, &key)),
            2 => (fresh.clone(), read_of(&fresh)),
            3 => (fresh.clone(), move_of("Picky", &fresh, &key)),
            _ => (asked.actor, asked.body),
        };
        self.callers.insert(body.clone());
        Request { actor, body }
    }

    /// A read of an actor that answered before its nodes died gets that or later, or a typed failure.
    fn look_at_a_read(&self, actor: &str, body: &[u8], event: &Event) -> Result<(), String> {
        let Some(position) = self.answered.get(actor) else {
            return Ok(());
        };
        if body != read_of(actor) {
            return Ok(());
        }
        match event.read_outcome() {
            Some(ReadOutcome::Found { reflects, .. }) if reflects.position >= Some(*position) => Ok(()),
            Some(ReadOutcome::Failed { .. }) | None => Ok(()),
            other => Err(format!(
                "{actor} answered {position} before its nodes died, and a read since was told {other:?}"
            )),
        }
    }

    fn look_at_a_failed_start(&self, node: &NodeView<'_>, actor: &str, why: StartFailure) -> Result<(), String> {
        if a_fault_can_say(why) || self.damaged.get(actor) == Some(&why) {
            return Ok(());
        }
        Err(format!(
            "{actor} on node {} reports Failed {why:?}, and nothing the script did to it says so",
            node.id()
        ))
    }

    fn look_at_what_a_start_read(&self, node: &NodeView<'_>, actor: &str, read: ReadAnswer) -> Result<(), String> {
        match self.reads.get(actor) {
            Some(wanted) if *wanted != read => Err(format!(
                "{actor} on node {} reports ready on a read that answered {read:?}, and what its log holds answers {wanted:?}",
                node.id()
            )),
            _ => Ok(()),
        }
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
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.work.is_empty() {
            return None;
        }
        let asked = self.work.swap_remove(rng.choose(self.work.len()));
        Some(self.draw(asked, rng))
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } | Event::NotAnswered { actor, body, .. } => {
                self.ended.insert(body.clone(), event.clone());
                self.look_at_a_read(actor, body, event)?;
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
                let ready = matches!(status, Some(StartStatus::Ready { .. }));
                if self.holds_ready && self.callers.contains(body) && !ready && !self.damaged.contains_key(actor) {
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
            let held: BTreeSet<String> = node.actors().into_iter().collect();
            for actor in held.iter().chain(self.claimed.difference(&held)) {
                match node.start_status(actor) {
                    StartStatus::Ready { read } => self.look_at_what_a_start_read(&node, actor, read)?,
                    StartStatus::Failed { why } => self.look_at_a_failed_start(&node, actor, why)?,
                    StartStatus::Starting => {}
                }
            }
            for actor in &held {
                if matches!(node.start_status(actor), StartStatus::Ready { .. }) {
                    self.look_at_a_ready_start(world, &node, actor)?;
                }
            }
        }
        Ok(())
    }
}

/// How a call ended, as its caller hears it, with no body in it.
pub fn how_it_ended(ended: Option<&Event>) -> String {
    match ended {
        Some(Event::Answered { reply, .. }) => format!("answered with {} bytes", reply.len()),
        Some(Event::NotAnswered { node, told, .. }) => format!("told on node {node} {told:?}"),
        Some(other) => format!("{other:?}"),
        None => "with no end yet".to_owned(),
    }
}

/// One run of a script.
#[derive(Debug)]
pub struct Run<M: MakesMachine> {
    pub sim: Sim<M>,
    pub heard: Heard,
    pub seed: u64,
    next_key: u64,
    /// The nodes [`Self::every_node_dies`] took down. A node lost for good is not among them.
    died: Vec<u64>,
}

impl<M: MakesMachine> Run<M> {
    pub fn start(seed: u64, options: Options, mut heard: Heard) -> Result<Self, Failure> {
        let sim = Sim::<M>::start(seed, options, &mut heard)?;
        Ok(Self {
            sim,
            heard,
            seed,
            next_key: 0,
            died: vec![],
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

    /// A request sent now, whatever has recovered, and nothing waited for: what comes of it comes under what runs next.
    pub fn send_now(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<(), Failure> {
        self.heard.callers.insert(body.to_vec());
        self.heard.ended.remove(body);
        self.sim.send(from, actor, body, &mut self.heard)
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

    /// Some node reports this actor ready, and its read through the read door answered this.
    pub fn is_ready_on(&self, actor: &str, read: ReadAnswer) -> bool {
        let statuses = self.statuses(actor);
        statuses
            .iter()
            .any(|(_, status)| *status == StartStatus::Ready { read })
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

    /// Every node dies at once.
    pub fn every_node_dies(&mut self) -> Result<(), Failure> {
        self.died = self.up();
        for node in self.died.clone() {
            self.sim.apply(Step::Crash(node), &mut self.heard)?;
        }
        Ok(())
    }

    /// Time passes in one jump with every node down, so nothing brings one back, and then each of them boots. Nothing
    /// has had a turn at recovering when this returns.
    pub fn every_node_boots_after(&mut self, down_ms: u64) -> Result<(), Failure> {
        self.sim.apply(Step::Advance(down_ms), &mut self.heard)?;
        for node in self.died.clone() {
            self.sim.apply(Step::Boot(node), &mut self.heard)?;
        }
        Ok(())
    }

    /// Every node dies at once, stays down past any lease, and comes back.
    pub fn every_node_restarts(&mut self) -> Result<(), Failure> {
        self.every_node_dies()?;
        self.every_node_boots_after(PAST_ANY_LEASE_MS)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(())
    }

    /// The seed's faults and workload run through whatever is going on now, and then end: every node is back and
    /// everything has settled.
    pub fn under_the_seeds_faults(&mut self) -> Result<(), Failure> {
        self.sim.run(&mut self.heard)?;
        self.sim.quiet(&mut self.heard)
    }

    /// A node up, or the first of them if none is.
    pub fn a_node_up(&self) -> u64 {
        self.up().first().copied().unwrap_or(NODES[0])
    }

    /// How a call through a node's door ended, which lists an unloaded actor's files before anything claims it. A caller told
    /// that a door could not list, by a fault the seed drew or a node that died with its listing out, asks again as any
    /// caller may: that says nothing of what is there. One a scenario fails on purpose ends there, for it to read.
    pub fn through_the_door(&mut self, actor: &str, body: &[u8]) -> Result<Event, Failure> {
        self.heard.callers.insert(body.to_vec());
        for _ in 0..DOOR_ASKS {
            self.heard.ended.remove(body);
            self.sim.call(self.a_node_up(), actor, body, &mut self.heard)?;
            self.sim.drive(&mut self.heard, |_| true, |_| false)?;
            let Some(event) = self.heard_of(body) else {
                return self.fail(format!("{actor} was asked through the door and said nothing"));
            };
            if !event.found_no_connection() || self.sim.listings_fail() {
                return Ok(event);
            }
        }
        self.fail(format!(
            "{actor} was asked through the door {DOOR_ASKS} times and no listing ended"
        ))
    }

    /// A call through this node's door, and what has been heard of it once what it set going has settled, with no time
    /// passing: nothing, if its listing is still out.
    pub fn door_of(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<Option<Event>, Failure> {
        self.whose_door_of(from, actor, body).map(|(_, heard)| heard)
    }

    /// As [`Self::door_of`], and whose door took the call: the node asked, or the node up that `Sim::call` gives a call
    /// asked of a node lost for good.
    pub fn whose_door_of(&mut self, from: u64, actor: &str, body: &[u8]) -> Result<(u64, Option<Event>), Failure> {
        self.heard.callers.insert(body.to_vec());
        self.heard.ended.remove(body);
        let took = self.sim.call(from, actor, body, &mut self.heard)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok((took, self.heard_of(body)))
    }

    /// Nothing of this actor came of being asked: no owner, no file, no claim and no handler.
    pub fn left_no_trace(&self, actor: &str, asked: &str) -> Result<(), Failure> {
        let world = self.sim.world();
        let owner = world.owner_epoch(actor);
        let files = world.stored_files(actor);
        let claimed = self.heard.claimed.contains(actor);
        let ran = self.heard.ran.contains(actor);
        if owner.is_some() || !files.is_empty() || claimed || ran {
            return self.fail(format!(
                "{asked} on {actor}, which has no files, left owner epoch {owner:?}, files {files:?}, a claim {claimed}, a handler {ran}"
            ));
        }
        Ok(())
    }
}

/// A run of platform logs, with the operator's configuration naming what the options say.
pub type Platform = Run<PlatformMachine>;

impl Platform {
    /// One ask of a platform log, as the platform would say it.
    pub fn platform_ask(&mut self, action: PlatformAction, input: Vec<(String, Value)>) -> Result<Vec<u8>, Failure> {
        self.next_key += 1;
        let request = PlatformRequest {
            key: self.next_key,
            action,
            input,
            principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
            verified_under: None,
        };
        match request.to_bytes() {
            Ok(body) => Ok(body),
            Err(why) => self.fail(format!("a platform form did not read: {}", why.0)),
        }
    }

    /// One ask of a platform log, as the platform.
    pub fn ask_log(
        &mut self,
        log: &str,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformReply, Failure> {
        let body = self.platform_ask(action, input)?;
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
                    issuer: issuer.to_string(),
                    keys: keys.clone(),
                }))
            }
            PlatformReply::Refused { .. } => Ok(None),
            PlatformReply::Applied { .. } => self.fail("a read of the platform issuer committed"),
        }
    }

    /// The cluster's log holds the issuer the operator named, and that one journaled move is all it holds.
    pub fn holds_the_issuers_one_move(&mut self, named: &OperatorConfig) -> Result<(), Failure> {
        let Some(stored) = self.stored_issuer()? else {
            return self.fail("the operator's configuration names a platform issuer, and the cluster's log holds none");
        };
        if Some(&stored) != named.platform_issuer.as_ref() {
            return self.fail(format!(
                "the cluster's log holds {stored:?}, and the operator named {named:?}"
            ));
        }
        let rows = self.rows_of(CLUSTER_LOG)?;
        let commits = commits_in(&rows).or_else(|why| self.fail(why))?;
        let word = name(PlatformAction::RecordPlatformIssuer.word());
        let names: Vec<&str> = commits.iter().map(|commit| commit.action.as_str()).collect();
        if commits.len() != 1 || commits[0].action != word {
            return self.fail(format!(
                "the cluster's log holds {names:?}, one journaled move of the issuer being all a start adds"
            ));
        }
        Ok(())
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
