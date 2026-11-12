//! What the scenarios of a deploy on one node share (S-VERIFY-02, S-EVOLVE-03): a small real app with several
//! bundles, what a node is started with for it, the one real machine a host makes, a caller, and the rule every
//! scenario holds on every log.
//!
//! An order is an actor of its own. Each bundle's `Open` and `Touch` write that bundle's own name into the order,
//! so a commit shows which table ran as well as which hash it names. `FIRST` is what an app serves before anything
//! is deployed, and two apps of one tenant run here, each with its own control actor.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MoveReply, MoveRequest, Serving};
use temper_kernel::control::{
    AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest, PointerMove, pointer_moves,
};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::{Event, Failure, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};

use crate::Ending;

/// What an app serves before anything is deployed.
pub const FIRST: &str = "e38146216231136647cbf1da85df830a3d89a8af4165054ff5b6e82e0826404f";
pub const SECOND: &str = "cc4c87747cbd4a3f1ac366c7937cbd35f8fbce09f871bec25141a4653b01a921";
pub const THIRD: &str = "8f03d30573f750b112f9a12688af03e2d93c4db89a8488b716fb3d7b38f761d6";
/// A bundle whose verdicts here refuse it. A node has its modules compiled, so a defect can reach it.
pub const NEVER: &str = "22abdd7eee757c23c99e8ca25989fe0f352a9125409bd9a40a6ae695fe40c7c2";
/// A bundle a node here holds no compiled form of.
pub const UNCOMPILED: &str = "3a567805406446dc37520874950ef1512e587c82874f72622675e0a8ed152581";
/// `SECOND`'s moves, with a converter from `FIRST` for what every order holds.
pub const CONVERTING: &str = "5d0f4a3c2b1e6f7a8c9d0e1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d";
/// A bundle no node here was started with, which only a store holds.
pub const FROM_THE_STORE: &str = "9a8b7c6d5e4f30211203f4e5d6c7b8a99a8b7c6d5e4f30211203f4e5d6c7b8a9";

/// The one node these scenarios run.
pub const NODE: u64 = 1;
pub const APP: u128 = 1;
pub const OTHER_APP: u128 = 2;
/// An app no node here was started with.
pub const STORED_APP: u128 = 3;
const TENANT: u128 = 7;
/// What a converter makes of an order's label, and what it reads before any.
pub const CONVERTED: &str = "converted";
pub const PLAIN: &str = "plain";
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;
/// How long a script lets a thing it waits for take, in steps of a second.
const MOST_SECONDS: u64 = 240;
const A_SECOND_MS: u64 = 1_000;
/// How many times a script asks again after a restart.
const MOST_TRIES: u64 = 10;

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

/// The name the runtime holds an actor of an app under.
pub fn actor_of(app: u128, actor: &str) -> String {
    format!("t{TENANT:032x}-a{app:032x}-{actor}")
}

pub fn control_of(app: u128) -> String {
    actor_of(app, CONTROL_ACTOR)
}

/// What a node's door names the actor of the order of this id, as a real request and a real send name it: by its record's
/// type and its id (S-COMMIT-04, decision 135, DST-FINDINGS 129 and 171). An app record's actor has no other name.
pub fn order_named(id: &str) -> String {
    name_at_the_door(&name("Order"), id)
}

/// The order of this id, of the first app.
pub fn order(of: &str) -> String {
    actor_of(APP, &order_named(of))
}

/// The order of this id, of the other app.
pub fn other_order(of: &str) -> String {
    actor_of(OTHER_APP, &order_named(of))
}

/// What every actor of this app's name begins with.
pub fn scope_of(app: u128) -> String {
    actor_of(app, "")
}

/// The id of the order the door names by this name, or the name as it is when no order's door gives it.
fn id_of_order(own: &str) -> &str {
    own.split_once('-')
        .map(|(_, id)| id)
        .filter(|id| order_named(id) == own)
        .unwrap_or(own)
}

fn control_of_actor(actor: &str) -> Option<String> {
    let scope = actor.get(..scope_of(APP).len())?;
    let own = actor.get(scope.len()..)?;
    (own != CONTROL_ACTOR).then(|| format!("{scope}{CONTROL_ACTOR}"))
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

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

/// An app whose moves say they ran under this bundle.
pub fn app(bundle: &str, converters: Vec<Converter>) -> App {
    let open = Type::Sum([(name("Open"), None)].into());
    let served = || set("served_by", Expr::Literal(text(bundle)));
    let moved = |called: &str, sources, mut effects: Vec<Effect>| {
        effects.push(served());
        Action {
            name: name(called),
            record: name("Order"),
            sources,
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects,
            follow_ons: vec![],
            published: false,
            sentence: None,
        }
    };
    let opened = Expr::Variant {
        name: name("Open"),
        payload: None,
    };
    let actions = vec![
        moved("Open", Sources::Absent, vec![set("status", opened)]),
        moved("Touch", Sources::Statuses([name("Open")].into_iter().collect()), vec![]),
    ];
    let statement = |who| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
        },
        condition: None,
    };
    App {
        records: vec![Record {
            name: name("Order"),
            fields: vec![
                field("status", open, None),
                field("served_by", Type::Text, None),
                field("label", Type::Text, Some(text(PLAIN))),
            ],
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
                statement(CallerKind::Person),
                statement(CallerKind::AgentForPerson),
                Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(CallerKind::Person),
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
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters,
        limits: vec![],
    }
}

/// What a node is started with for each app here: `FIRST`, and every other bundle held with its modules compiled, so a
/// defect can reach them.
pub fn held() -> HeldBundle {
    let serving = Serving {
        bundle: FIRST.to_owned(),
        control_position: 0,
    };
    let converter = Converter {
        record: name("Order"),
        from_version: FIRST.as_bytes().to_vec(),
        fields: [(name("label"), Expr::Literal(text(CONVERTED)))].into_iter().collect(),
    };
    HeldBundle::of(app(FIRST, vec![]), serving)
        .also_holds(SECOND, app(SECOND, vec![]))
        .also_holds(THIRD, app(THIRD, vec![]))
        .also_holds(NEVER, app(NEVER, vec![]))
        .also_holds(CONVERTING, app(CONVERTING, vec![converter]))
}

/// The real machine serving them, as a host makes one.
pub type Deploying = ServedMachine;

/// One person, as the door would verify them.
pub fn a_person() -> Principal {
    Principal::verified(
        CallerKind::Person,
        OpaqueId::new("person-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

pub fn anonymous() -> Principal {
    Principal::verified(CallerKind::Anonymous, OpaqueId::new("nobody".to_owned()), None)
}

/// What admission's tools wrote of this bundle, made beforehand and read here as the store holds it: a verdict
/// admitting it, or one refusing it at a gate step.
pub fn verdict(bundle: &str, admits: bool) -> String {
    let versions = THIS_RELEASE;
    let refused = if admits {
        ""
    } else {
        "refused-at rules a rule is false\n"
    };
    format!(
        "temper-verdict\nbundle {bundle}\nkernel {}\nverifier {}\nproof-checker {}\nreviewer {}\nbudget {}\n{refused}\
         tool z3 4.13.0 0000000000000000000000000000000000000000000000000000000000000000\ntrusted-base rustc\nnot-yet-proven the-step\nend\n",
        versions.kernel, versions.verifier, versions.proof_checker, versions.reviewer, versions.calibration
    )
}

/// The id of the record an actor of this name holds, which is the name past its scope, as the door named it from the id:
/// the scope is the kernel's, and no part of an id.
fn id_held_by(actor: &str) -> OpaqueId {
    match mint_running(actor) {
        Ok(RunningScope::Actor(actor)) => OpaqueId::new(id_of_order(actor.scope().actor().as_str()).to_owned()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => OpaqueId::new(actor.to_owned()),
    }
}

pub fn move_of(action: &str, actor: &str, key: &str) -> MoveRequest {
    MoveRequest {
        set: name("Order"),
        action: name(action),
        record: id_held_by(actor),
        input: vec![],
        principal: a_person(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    }
}

pub fn move_body(action: &str, actor: &str, key: &str) -> Vec<u8> {
    move_of(action, actor, key)
        .to_bytes()
        .expect("a move of this app has a form")
}

pub fn control_body(request: &ControlRequest) -> Vec<u8> {
    request.to_bytes().expect("a control request has a form")
}

pub fn read_body(actor: &str) -> Vec<u8> {
    ReadRequest {
        record: name("Order"),
        id: id_held_by(actor),
        principal: a_person(),
    }
    .to_bytes()
    .expect("a read has a form")
}

/// The hash the pointer named at this position of its log, by these moves of it.
pub fn named_at(moves: &[PointerMove], position: u64) -> &str {
    let at_or_before = moves.iter().rev().find(|one| one.position <= position);
    at_or_before.map_or(FIRST, |one| one.bundle.as_str())
}

/// What the bundle wrote into an order at this commit, if it wrote one.
pub fn served_by(commit: &CommitRecord) -> Option<&str> {
    let order = commit.written.iter().find(|one| one.record == name("Order"))?;
    match order.fields.get(&name("served_by")) {
        Some(Value::Text(bundle)) => Some(bundle),
        _ => None,
    }
}

/// The label a commit left on an order, if it left an order.
pub fn label_of(commit: &CommitRecord) -> Option<&str> {
    let order = commit.written.iter().find(|one| one.record == name("Order"))?;
    match order.fields.get(&name("label")) {
        Some(Value::Text(label)) => Some(label),
        _ => None,
    }
}

/// What a scenario holds beyond what every scenario does.
pub trait Rule {
    /// A view of an order's log, which may have grown since the last.
    fn view(&mut self, _actor: &str, _commits: &[CommitRecord]) -> Result<(), String> {
        Ok(())
    }
    fn heard(&mut self, _event: &Event) -> Result<(), String> {
        Ok(())
    }
    /// The next request of the seed's workload, if it has one now.
    fn next(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }
}

/// Nothing beyond what every scenario does.
#[derive(Debug, Default)]
pub struct NoMore;
impl Rule for NoMore {}

/// How a call ended.
#[derive(Clone, Debug)]
pub struct Ended {
    pub actor: String,
    pub body: Vec<u8>,
    pub reply: Result<Vec<u8>, String>,
}

/// What happened since a script last cleared this.
#[derive(Debug, Default)]
pub struct Tally {
    /// Handlers started, by actor.
    pub started: BTreeMap<String, u64>,
    pub restores: Vec<String>,
    pub unloads: Vec<String>,
    /// Every call that ended, in order.
    pub ended: Vec<Ended>,
}

/// The rule every scenario holds on every log, read again on each transition that ends a run or a restore: a move
/// records the position of its control actor's log it ran under, that position never goes back along its log, it
/// commits under the one hash the pointer named there, and that hash's table is the one that ran.
#[derive(Debug)]
pub struct Watch<R> {
    pub rule: R,
    pub tally: Tally,
    unread: BTreeSet<String>,
    /// Each control actor's log as far as it has been read.
    controls: BTreeMap<String, Vec<CommitRecord>>,
}

impl<R: Rule> Watch<R> {
    fn hold(&mut self, node: &NodeView<'_>, actor: &str) -> Result<bool, String> {
        let Some(rows) = node.rows(actor, LOG_PREFIX)? else {
            return Ok(false);
        };
        let read = |(_, row): &(Vec<u8>, Vec<u8>)| {
            CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))
        };
        let commits: Vec<CommitRecord> = rows.iter().map(read).collect::<Result<_, _>>()?;
        let Some(control) = control_of_actor(actor) else {
            return self.hold_control(actor, commits);
        };
        let known = self.controls.get(&control).map_or(&[][..], Vec::as_slice);
        let last = commits.iter().map(|commit| commit.control_position).max();
        if last.is_some_and(|last| last != 0 && known.last().is_none_or(|top| top.position < last)) {
            // It ran under a position of the control log that this has not read yet.
            return Ok(false);
        }
        let moves = pointer_moves(known);
        let mut before = 0;
        for commit in &commits {
            let here = format!("{actor} at position {}", commit.position);
            if commit.control_position < before {
                return Err(format!(
                    "{here}: it ran under position {} of the control log, after a commit under {before}",
                    commit.control_position
                ));
            }
            before = commit.control_position;
            let named = named_at(&moves, commit.control_position);
            if commit.bundle != named {
                return Err(format!(
                    "{here}: it commits under {} at control position {}, where the pointer named {named}",
                    commit.bundle, commit.control_position
                ));
            }
            let is_a_request = commit.cause.of_move() == Some(Cause::Request);
            if is_a_request && served_by(commit).is_some_and(|ran| ran != commit.bundle) {
                return Err(format!(
                    "{here}: it says it committed under {}, and the table of {:?} ran",
                    commit.bundle,
                    served_by(commit)
                ));
            }
        }
        self.rule.view(actor, &commits)?;
        Ok(true)
    }

    fn hold_control(&mut self, actor: &str, commits: Vec<CommitRecord>) -> Result<bool, String> {
        let moves = pointer_moves(&commits);
        let mut head = if actor == control_of(STORED_APP) { "" } else { FIRST };
        for one in &moves {
            if one.parent != head {
                return Err(format!(
                    "{actor} at position {}: the pointer moved to {} from {}, and it named {head}",
                    one.position, one.bundle, one.parent
                ));
            }
            if one.bundle == NEVER {
                return Err(format!(
                    "{actor} at position {}: the pointer moved to a bundle no verdict admits",
                    one.position
                ));
            }
            head = &one.bundle;
        }
        let known = self.controls.entry(actor.to_owned()).or_default();
        if commits.len() >= known.len() {
            *known = commits;
        }
        Ok(true)
    }
}

impl<R: Rule> Scenario for Watch<R> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.rule.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.rule.heard(event)?;
        match event {
            Event::Finished { actor, .. } | Event::Restored { actor, .. } => {
                self.unread.insert(actor.clone());
            }
            Event::Started { actor, .. } => *self.tally.started.entry(actor.clone()).or_default() += 1,
            Event::RestoreBegan { actor, .. } => self.tally.restores.push(actor.clone()),
            Event::Unloaded { actor, .. } => self.tally.unloads.push(actor.clone()),
            Event::Answered { actor, body, reply, .. } => self.tally.ended.push(Ended {
                actor: actor.clone(),
                body: body.clone(),
                reply: Ok(reply.clone()),
            }),
            Event::NotAnswered { actor, body, error, .. } => self.tally.ended.push(Ended {
                actor: actor.clone(),
                body: body.clone(),
                reply: Err(error.clone()),
            }),
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        // The control log first, since a move's position is read against it.
        let (controls, others): (Vec<String>, Vec<String>) = self
            .unread
            .iter()
            .cloned()
            .partition(|actor| control_of_actor(actor).is_none());
        for actor in controls.iter().chain(&others) {
            if self.hold(node, actor)? {
                self.unread.remove(actor);
            }
        }
        Ok(())
    }
}

/// One simulated run and its caller, who asks from the one node.
#[derive(Debug)]
pub struct Run<R> {
    pub sim: Sim<Deploying>,
    pub checks: Watch<R>,
    pub seed: u64,
    keys: u64,
}

/// One node, and the faults it can have.
pub fn on_one_node(steps: usize) -> Options {
    Options {
        nodes: vec![NODE],
        steps,
        apps: vec![(control_of(APP), held()), (control_of(OTHER_APP), held())],
        faults: vec![
            FaultKind::CrashRestart,
            FaultKind::CrashInCommit,
            FaultKind::CrashBetweenWrites,
            FaultKind::StalledHolder,
            FaultKind::MessageLost,
            FaultKind::MessageDelayed,
            FaultKind::MessageDuplicated,
            FaultKind::StoreReplyLost,
            FaultKind::UploadCorrupted,
            FaultKind::TornWrite,
            FaultKind::LostFsync,
            FaultKind::DiskError,
            FaultKind::DiskFull,
            FaultKind::ClockSkew,
        ],
        ..Options::default()
    }
}

impl<R: Rule> Run<R> {
    pub fn start(seed: u64, options: Options, rule: R) -> Result<Self, Failure> {
        let mut checks = Watch {
            rule,
            tally: Tally::default(),
            unread: BTreeSet::new(),
            controls: BTreeMap::new(),
        };
        let sim = Sim::<Deploying>::start(seed, options, &mut checks)?;
        Ok(Self {
            sim,
            checks,
            seed,
            keys: 0,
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

    pub fn key(&mut self) -> String {
        self.keys += 1;
        format!("key-{}", self.keys)
    }

    /// Sends this, and moves nothing along.
    pub fn send(&mut self, actor: &str, body: &[u8]) -> Result<(), Failure> {
        self.sim.send(NODE, actor, body, &mut self.checks)
    }

    /// Moves work along, with no time passing, until nothing is left to do.
    pub fn settle(&mut self) -> Result<(), Failure> {
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        Ok(())
    }

    pub fn pass(&mut self, ms: u64) -> Result<(), Failure> {
        self.sim.pass(ms, &[NODE], &mut self.checks)
    }

    fn ended_of(&self, actor: &str, body: &[u8], since: usize) -> Option<Ended> {
        let mut ended = self.checks.tally.ended.iter().skip(since);
        ended.find(|one| one.actor == actor && one.body == body).cloned()
    }

    /// One call, with time passing only if the work needs it, and how it ended if it ended.
    pub fn call(&mut self, actor: &str, body: &[u8]) -> Result<Option<Ended>, Failure> {
        let since = self.checks.tally.ended.len();
        self.send(actor, body)?;
        self.settle()?;
        for _ in 0..MOST_SECONDS {
            if let Some(ended) = self.ended_of(actor, body, since) {
                return Ok(Some(ended));
            }
            self.pass(A_SECOND_MS)?;
        }
        Ok(None)
    }

    /// One call that must be answered.
    pub fn ask(&mut self, actor: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
        match self.call(actor, body)?.map(|ended| ended.reply) {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(said)) => self.fail(format!("{actor} was asked and said {said}")),
            None => self.fail(format!("{actor} was asked and never answered")),
        }
    }

    /// One call that must be answered, however many times it takes: a restart can refuse the first few.
    pub fn ask_again(&mut self, actor: &str, body: &[u8]) -> Result<Vec<u8>, Failure> {
        for _ in 0..MOST_TRIES {
            if let Some(Ok(reply)) = self.call(actor, body)?.map(|ended| ended.reply) {
                return Ok(reply);
            }
            self.pass(PAST_ANY_LEASE_MS)?;
        }
        self.fail(format!("{actor} was asked {MOST_TRIES} times and never answered"))
    }

    /// One move that must commit, and the commit it made.
    pub fn commits(&mut self, action: &str, actor: &str) -> Result<CommitRecord, Failure> {
        let key = self.key();
        let reply = self.ask_again(actor, &move_body(action, actor, &key))?;
        let position = match MoveReply::from_bytes(&reply) {
            Ok(MoveReply::Applied { position }) => position,
            other => return self.fail(format!("{action} on {actor} did not commit: it answered {other:?}")),
        };
        let log = self.log(actor)?;
        match log.into_iter().find(|commit| commit.position == position) {
            Some(commit) => Ok(commit),
            None => self.fail(format!(
                "{action} on {actor} answered position {position}, and no such row"
            )),
        }
    }

    /// What a read of this order must find.
    pub fn read(&mut self, actor: &str) -> Result<BTreeMap<Name, Value>, Failure> {
        let reply = self.ask(actor, &read_body(actor))?;
        match read_outcome(actor, CallEnded::Replied(&reply)) {
            ReadOutcome::Found { fields, .. } => Ok(fields),
            other => self.fail(format!("a read of {actor} did not find it: it answered {other:?}")),
        }
    }

    /// This actor's log on the one node now. A script reads it when no handler is open.
    pub fn log(&self, actor: &str) -> Result<Vec<CommitRecord>, Failure> {
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|view| view.id() == NODE)
            .map(|view| view.rows(actor, LOG_PREFIX));
        let Some(Ok(Some(rows))) = rows else {
            return self.fail(format!("the node has no log of {actor} to read: {rows:?}"));
        };
        let read = |(_, row): &(Vec<u8>, Vec<u8>)| CommitRecord::from_row(row);
        match rows.iter().map(read).collect() {
            Ok(commits) => Ok(commits),
            Err(why) => self.fail(format!("a row of {actor}'s log does not read: {why:?}")),
        }
    }

    pub fn control(&mut self, app: u128, request: &ControlRequest) -> Result<ControlReply, Failure> {
        let reply = self.ask_again(&control_of(app), &control_body(request))?;
        match ControlReply::from_bytes(&reply) {
            Ok(reply) => Ok(reply),
            Err(why) => self.fail(format!("{request:?} got a reply that does not read: {why:?}")),
        }
    }

    /// A proposal that must be journaled, and its position.
    pub fn propose(&mut self, app: u128, bundle: &str, parent: &str) -> Result<u64, Failure> {
        let request = ControlRequest::Propose {
            bundle: bundle.to_owned(),
            parent: parent.to_owned(),
            principal: a_person(),
            key: self.key(),
        };
        match self.control(app, &request)? {
            ControlReply::Proposed { position } => Ok(position),
            other => self.fail(format!(
                "a proposal of {bundle} was not journaled: it answered {other:?}"
            )),
        }
    }

    pub fn admission_of(&mut self, app: u128, proposal: u64) -> Result<AdmissionOutcome, Failure> {
        match self.control(app, &ControlRequest::AdmissionOf { proposal })? {
            ControlReply::Admission { outcome } => Ok(outcome),
            other => self.fail(format!(
                "an admission's outcome was asked for, and it answered {other:?}"
            )),
        }
    }

    /// The answer of an admission comes back from outside with this verdict's text, and what it came to.
    pub fn end_admission(&mut self, app: u128, proposal: u64, verdict: String) -> Result<AdmissionOutcome, Failure> {
        match self.control(app, &ControlRequest::EndAdmission { proposal, verdict })? {
            ControlReply::Admission { outcome } => Ok(outcome),
            other => self.fail(format!("the end of an admission answered {other:?}")),
        }
    }

    /// A proposal admitted, by a verdict that admits it.
    pub fn admitted(&mut self, app: u128, bundle: &str, parent: &str) -> Result<u64, Failure> {
        let proposal = self.propose(app, bundle, parent)?;
        match self.end_admission(app, proposal, verdict(bundle, true))? {
            AdmissionOutcome::Admitted => Ok(proposal),
            other => self.fail(format!(
                "{bundle}'s verdict admits it, and its admission ended {other:?}"
            )),
        }
    }

    /// The request of a deploy of this proposal, by a person.
    pub fn deploy_request(&mut self, proposal: u64) -> ControlRequest {
        ControlRequest::Deploy {
            proposal,
            principal: a_person(),
            key: self.key(),
        }
    }

    /// A deploy that must commit, and its position.
    pub fn deploy(&mut self, app: u128, proposal: u64) -> Result<u64, Failure> {
        let request = self.deploy_request(proposal);
        match self.control(app, &request)? {
            ControlReply::Committed { position } => Ok(position),
            other => self.fail(format!(
                "a deploy of an admitted bundle did not commit: it answered {other:?}"
            )),
        }
    }

    /// Waits for the barrier to answer this deploy.
    pub fn answered(&mut self, app: u128, deploy: u64) -> Result<String, Failure> {
        for _ in 0..MOST_SECONDS {
            match self.control(app, &ControlRequest::AnswerOf { deploy })? {
                ControlReply::Answered { bundle, .. } => return Ok(bundle),
                ControlReply::Waiting { .. } => self.pass(A_SECOND_MS)?,
                other => return self.fail(format!("a committed deploy's answer was asked for: {other:?}")),
            }
        }
        self.fail(format!("the deploy at position {deploy} was never answered"))
    }

    /// A whole deploy of this bundle, from this parent, as far as its answer. Comes back with its position.
    pub fn deployed(&mut self, app: u128, bundle: &str, parent: &str) -> Result<u64, Failure> {
        let proposal = self.admitted(app, bundle, parent)?;
        let position = self.deploy(app, proposal)?;
        let answered = self.answered(app, position)?;
        if answered != bundle {
            return self.fail(format!("a deploy of {bundle} was answered as a deploy of {answered}"));
        }
        Ok(position)
    }

    /// What the pointer names now, and the position that named it.
    pub fn pointer(&mut self, app: u128) -> Result<(String, u64), Failure> {
        match self.control(app, &ControlRequest::Pointer)? {
            ControlReply::Pointer { bundle, position } => Ok((bundle, position)),
            other => self.fail(format!("the pointer was asked for, and it answered {other:?}")),
        }
    }

    /// The pointer must name this.
    pub fn pointer_names(&mut self, app: u128, bundle: &str) -> Result<(), Failure> {
        let (named, _) = self.pointer(app)?;
        if named != bundle {
            return self.fail(format!("the pointer names {named}, and it must name {bundle}"));
        }
        Ok(())
    }

    /// A move on this order must run under this bundle now.
    pub fn runs_under(&mut self, actor: &str, bundle: &str) -> Result<CommitRecord, Failure> {
        let commit = self.commits("Touch", actor)?;
        if commit.bundle != bundle || served_by(&commit) != Some(bundle) {
            return self.fail(format!(
                "a move on {actor} ran under {} with the table of {:?}, and it must run under {bundle}",
                commit.bundle,
                served_by(&commit)
            ));
        }
        Ok(commit)
    }
}

/// What a run came to, the failure in it if there was one.
pub fn ended<R>(run: &Run<R>, failure: Option<Failure>) -> Ending {
    match failure {
        Some(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        None => Ending::passed(run.sim.trace_hash()),
    }
}

/// A seed's script on one node with no faults drawn unless it asks for them.
pub fn scripted<R: Rule>(seed: u64, rule: R, script: fn(&mut Run<R>) -> Result<(), Failure>) -> Ending {
    scripted_with(seed, on_one_node(0), rule, script)
}

/// A seed's script on these options.
pub fn scripted_with<R: Rule>(
    seed: u64,
    options: Options,
    rule: R,
    script: fn(&mut Run<R>) -> Result<(), Failure>,
) -> Ending {
    let mut run = match Run::start(seed, options, rule) {
        Ok(run) => run,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut run);
    ended(&run, went.err())
}
