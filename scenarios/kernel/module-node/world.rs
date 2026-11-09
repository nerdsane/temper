//! What the scenarios of a module on a node share: a small real app whose moves ask for module calls, the real machine serving
//! it on real nodes, the real module host running what admission compiled, and the rules every log must keep, on every
//! transition. A scenario looks only at logs and at which calls ran, so nothing here says how a node carries a call out.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::hash::sha256;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::{Bytes, Count};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MoveReply, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::module_call::{FailedCall, ModuleEnded, ModuleEntry};
use temper_kernel::outcome::ReadRequest;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::outside::Outside;
use temper_sim::{
    Event, Failure, ModuleRun, ModulesOfApp, NodeView, Options, OutsideWork, Request, Scenario, Schedule, Sim, Step,
    World,
};
use temper_step::Planned;
use temper_wasm::NamedArtefact;

use super::modules::compiled;
use crate::Ending;

pub const DOUBLES: &str = "doubles";
pub const COUNTS: &str = "counts";
pub const TRAPS: &str = "traps";
pub const LOOPS: &str = "loops";
pub const ALLOCATES: &str = "allocates";
pub const STARTS_TOO_BIG: &str = "starts_too_big";
pub const ANSWERS_WRONGLY: &str = "answers_wrongly";
pub const ANSWERS_NOTHING: &str = "answers_nothing";
pub const ADDS: &str = "adds";

/// Each module of the app, by name: the hex of what admission compiled, and the type it declares it answers.
fn modules() -> Vec<(&'static str, &'static str, Type)> {
    vec![
        (DOUBLES, compiled::DOUBLES, Type::Int),
        (COUNTS, compiled::COUNTS, Type::Int),
        (TRAPS, compiled::TRAPS, Type::Int),
        (LOOPS, compiled::LOOPS, Type::Int),
        (ALLOCATES, compiled::ALLOCATES, Type::Int),
        (STARTS_TOO_BIG, compiled::STARTS_TOO_BIG, Type::Int),
        // It answers an integer, and its contract declares a text.
        (ANSWERS_WRONGLY, compiled::DOUBLES, Type::Text),
        (ANSWERS_NOTHING, compiled::ANSWERS_NOTHING, Type::Int),
    ]
}

/// What its bundle gives each module, which is well under the ceilings a slow machine would take long to reach.
pub const SOME_INSTRUCTIONS: u64 = 50_000;
const ONE_PAGE: u64 = 65_536;
const SOME_PAGES: u64 = 4 * ONE_PAGE;

pub const TENANT: u128 = 5;
pub const THE_APP: u128 = 21;
pub const OTHER_APP: u128 = 22;
const BUNDLE: &str = "bundle-of-orders";
const CONTROL_POSITION: u64 = 1;
const STATUSES: &[&str] = &["Asked", "Answered", "Failed", "Refused"];
pub const TOOK_ANSWER: &str = "took_answer";
pub const CALL_FAILED: &str = "call_failed";
pub const CALL_REFUSED: &str = "call_refused";
/// A move that gives a module of two inputs both of them.
pub const ADD_BOTH: &str = "add_both";
/// A move that gives it one of them.
pub const ADD_ONE: &str = "add_one";
pub const FIRST: &str = "first";
pub const SECOND: &str = "second";
const AMOUNT: &str = "amount";
const ANSWER: &str = "answer";

/// How far a wait lets time pass before it looks again.
const TICK_MS: u64 = 1_000;
const ANSWERED_WITHIN_MS: u64 = 60_000;
/// How long a call may take to come to its outcome with no faults on.
pub const COMES_TO_ITS_OUTCOME_WITHIN_MS: u64 = 60_000;
const TRIES: usize = 4;
/// How many ordinary moves one workload move takes, on average.
const WORK_ODDS: usize = 4;
/// Every way a call of one input can come out, so each is reached with the seed's faults on.
const WORK_MODULES: [&str; 8] = [
    DOUBLES,
    COUNTS,
    TRAPS,
    LOOPS,
    ALLOCATES,
    STARTS_TOO_BIG,
    ANSWERS_WRONGLY,
    ANSWERS_NOTHING,
];

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this app is a name")
}

pub fn int(number: i64) -> Value {
    Value::Int(Int::from_i128(i128::from(number)))
}

/// The id of the record an actor of this name holds: the name past its scope, which is the kernel's and no part of an id.
pub fn id_held_by(actor: &str) -> OpaqueId {
    match mint_running(actor) {
        Ok(RunningScope::Actor(actor)) => OpaqueId::new(actor.scope().actor().as_str().to_owned()),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => OpaqueId::new(actor.to_owned()),
    }
}

/// The name the runtime holds an order of this app under.
pub fn order_of(app: u128, order: &str) -> String {
    format!("t{TENANT:032x}-a{app:032x}-{order}")
}

pub fn order(called: &str) -> String {
    order_of(THE_APP, called)
}

/// The action that makes an order and asks this module.
pub fn ask(module: &str) -> String {
    format!("ask_{module}")
}

/// The action that asks this module of an order made already.
pub fn again(module: &str) -> String {
    format!("again_{module}")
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

fn any_status() -> Sources {
    Sources::Statuses(STATUSES.iter().map(|one| name(one)).collect())
}

fn paths() -> OutcomePaths {
    OutcomePaths {
        applied: Some(name(TOOK_ANSWER)),
        failed: Some(name(CALL_FAILED)),
        unknown: None,
        refused: Some(name(CALL_REFUSED)),
    }
}

fn taking(keys: &[&str]) -> InputSchema {
    let each = keys.iter().map(|key| InputKey {
        name: name(key),
        ty: Type::Int,
        source: InputSource::Caller,
    });
    InputSchema { keys: each.collect() }
}

fn action(
    called: &str,
    sources: Sources,
    input: InputSchema,
    effects: Vec<Effect>,
    follow_ons: Vec<FollowOn>,
) -> Action {
    Action {
        name: name(called),
        record: name("Order"),
        sources,
        input,
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

fn two_fields(fields: &[(&str, i64)]) -> Expr {
    let each = fields.iter().map(|(field, number)| (name(field), int(*number)));
    Expr::Literal(Value::Record(each.collect::<BTreeMap<_, _>>().into()))
}

fn moves() -> Vec<Action> {
    let asked = |called: &str, module: &str, sources: Sources| {
        action(
            called,
            sources,
            taking(&[AMOUNT]),
            vec![set("status", status("Asked")), set(AMOUNT, Expr::Input(name(AMOUNT)))],
            vec![FollowOn::ModuleCall {
                module: name(module),
                input: Expr::Input(name(AMOUNT)),
                paths: paths(),
            }],
        )
    };
    let adding = |called: &str, input: Expr| {
        action(
            called,
            Sources::Absent,
            taking(&[]),
            vec![set("status", status("Asked"))],
            vec![FollowOn::ModuleCall {
                module: name(ADDS),
                input,
                paths: paths(),
            }],
        )
    };
    let mut all = vec![
        action(
            TOOK_ANSWER,
            any_status(),
            taking(&[ANSWER]),
            vec![
                set("status", status("Answered")),
                set(ANSWER, Expr::Input(name(ANSWER))),
            ],
            vec![],
        ),
        action(
            CALL_FAILED,
            any_status(),
            taking(&[]),
            vec![set("status", status("Failed"))],
            vec![],
        ),
        action(
            CALL_REFUSED,
            any_status(),
            taking(&[]),
            vec![set("status", status("Refused"))],
            vec![],
        ),
        adding(ADD_BOTH, two_fields(&[(FIRST, 30), (SECOND, 12)])),
        adding(ADD_ONE, two_fields(&[(FIRST, 30)])),
    ];
    for (module, ..) in modules() {
        all.push(asked(&ask(module), module, Sources::Absent));
        all.push(asked(&again(module), module, any_status()));
    }
    all
}

fn contract_of(module: &str, answer: Type) -> ModuleContract {
    ModuleContract {
        name: name(module),
        source_hash: vec![],
        form: ModuleForm::Pure,
        input: Type::Int,
        answer,
        constraints: vec![],
    }
}

fn contracts() -> Vec<ModuleContract> {
    let mut all: Vec<ModuleContract> = modules()
        .into_iter()
        .map(|(module, _, answer)| contract_of(module, answer))
        .collect();
    let two = [(name(FIRST), Type::Int), (name(SECOND), Type::Int)];
    all.push(ModuleContract {
        input: Type::Record(two.into_iter().collect()),
        ..contract_of(ADDS, Type::Int)
    });
    all
}

fn everyone_moves(actions: &[Action]) -> Policy {
    let statement = |who: CallerKind| Statement {
        decision: Decision::Permit,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: actions.iter().map(|one| ActionRef(one.name.clone())).collect(),
        },
        condition: None,
    };
    let kinds = [CallerKind::Person, CallerKind::AgentForPerson, CallerKind::App];
    Policy {
        groups: vec![],
        roles: vec![],
        statements: kinds.into_iter().map(statement).collect(),
    }
}

pub fn app() -> App {
    let statuses = STATUSES.iter().map(|one| (name(one), None)).collect();
    let actions = moves();
    let some_instructions = |module: &str| BundleLimit::ModuleFuel {
        module: name(module),
        fuel: Count(SOME_INSTRUCTIONS),
    };
    let some_memory = |module: &str, memory: u64| BundleLimit::ModuleMemory {
        module: name(module),
        memory: Bytes(memory),
    };
    App {
        records: vec![Record {
            name: name("Order"),
            fields: vec![
                field("status", Type::Sum(statuses), None),
                field(AMOUNT, Type::Int, Some(int(0))),
                field(ANSWER, Type::Int, Some(int(0))),
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: everyone_moves(&actions),
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        doors: vec![],
        module_contracts: contracts(),
        converters: vec![],
        limits: vec![
            some_instructions(LOOPS),
            some_instructions(ALLOCATES),
            some_memory(ALLOCATES, SOME_PAGES),
            some_memory(STARTS_TOO_BIG, ONE_PAGE),
        ],
    }
}

fn bytes_of(hex: &str) -> Vec<u8> {
    let digit = |letter: u8| char::from(letter).to_digit(16).expect("hex is hex") as u8;
    let (pairs, _) = hex.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|[high, low]| digit(*high) << 4 | digit(*low))
        .collect()
}

fn artefact(module: &str, hex: &str) -> NamedArtefact {
    let bytes = bytes_of(hex);
    NamedArtefact {
        module: name(module),
        named: sha256(&bytes).0,
        bytes,
    }
}

/// What a verdict names of each of the app's modules, as admission compiled them.
pub fn artefacts() -> Vec<NamedArtefact> {
    let mut all: Vec<NamedArtefact> = modules()
        .into_iter()
        .map(|(module, hex, _)| artefact(module, hex))
        .collect();
    all.push(artefact(ADDS, compiled::ADDS));
    all
}

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    }
}

pub fn held() -> HeldBundle {
    HeldBundle::of(app(), serving())
}

pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn move_of(called: &str, record: &str, key: &str, input: Vec<(String, Value)>) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: id_held_by(record),
        input,
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
    }
}

/// What one log says of one module call it asks.
#[derive(Clone, Debug)]
pub struct Called {
    pub key: String,
    pub module: Name,
    pub entry: Option<ModuleEntry>,
    /// The action its outcome's commit made, and why it was refused, if it was.
    pub outcome: Option<(String, bool)>,
}

/// What each outcome's declared path is, if it has one.
fn path_of(ended: &ModuleEnded) -> Option<&'static str> {
    match ended {
        ModuleEnded::Answered(Some(_)) => Some(TOOK_ANSWER),
        ModuleEnded::Answered(None) => None,
        ModuleEnded::Failed(_) => Some(CALL_FAILED),
        ModuleEnded::Refused(_) => Some(CALL_REFUSED),
    }
}

/// One log's module calls, with the rules that hold of any prefix of it. Each call a commit's follow-ons name has a stored
/// key. Each outcome names a call asked before it, one to a call, and commits with the path its spec declares, or moves
/// nothing if it has none. A call that never started is charged nothing, and one that ran is charged what it ran (S-WORK-09).
pub fn fold_calls(actor: &str, log: &[CommitRecord]) -> Result<Vec<Called>, String> {
    let mut calls: Vec<Called> = vec![];
    for commit in log {
        let at = commit.position;
        let named: Vec<&Name> = commit
            .follow_ons
            .iter()
            .filter_map(|one| match one {
                Planned::ModuleCall { module, .. } => Some(module),
                _ => None,
            })
            .collect();
        if named.len() != commit.asked_modules.len() {
            return Err(format!(
                "{actor} at {at} names {} module calls and stores {} keys",
                named.len(),
                commit.asked_modules.len()
            ));
        }
        for (asked, module) in commit.asked_modules.iter().zip(named) {
            calls.push(Called {
                key: asked.key.clone(),
                module: module.clone(),
                entry: None,
                outcome: None,
            });
        }
        for entry in &commit.module_journal {
            let Some(call) = calls.iter_mut().find(|call| call.key == entry.key) else {
                return Err(format!(
                    "{actor} at {at} journals {entry:?}, which no commit before it asks"
                ));
            };
            if call.entry.is_some() {
                return Err(format!("{actor} at {at} journals a second outcome of {}", entry.key));
            }
            if call.module != entry.module {
                return Err(format!(
                    "{actor} at {at} says {} ended, and {} was asked",
                    entry.module.as_str(),
                    call.module.as_str()
                ));
            }
            let as_charged = match &entry.ended {
                // It never started.
                ModuleEnded::Refused(_) => entry.instructions.0 == 0,
                // Stopped at instantiation or inside a growth, it may have got no further than what the engine had counted.
                ModuleEnded::Failed(FailedCall::OverMemory | FailedCall::CouldNotCall) => true,
                ModuleEnded::Answered(_) | ModuleEnded::Failed(_) => entry.instructions.0 > 0,
            };
            if !as_charged {
                return Err(format!(
                    "{actor} at {at} journals {entry:?}, which is not charged for what it ran"
                ));
            }
            match path_of(&entry.ended) {
                Some(path)
                    if commit.action.as_str() != path || commit.cause != CommitCause::Move(Cause::ModuleAnswer) =>
                {
                    return Err(format!(
                        "{actor} at {at} journals {entry:?} in a commit of {} under {:?}, and not the path it declares",
                        commit.action.as_str(),
                        commit.cause
                    ));
                }
                None if !commit.written.is_empty() => {
                    return Err(format!(
                        "{actor} at {at} journals {entry:?}, which moves nothing, and wrote a record"
                    ));
                }
                _ => {}
            }
            call.outcome = Some((commit.action.as_str().to_owned(), commit.refused.is_some()));
            call.entry = Some(entry.clone());
        }
    }
    Ok(calls)
}

/// One node's view of one log.
#[derive(Debug)]
struct View {
    epoch: u64,
    commits: Vec<CommitRecord>,
}

/// A seed's moves under faults, each on a record of its own.
struct Workload {
    left: u32,
    next: u32,
}

/// The rules that run on every transition, and how a run's moves reach its schedule.
pub struct Ledger {
    unread: BTreeSet<(u64, String)>,
    epochs: BTreeMap<(u64, String), u64>,
    views: BTreeMap<(u64, String), View>,
    replies: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    pub touched: BTreeSet<String>,
    workload: Option<Workload>,
}

impl Ledger {
    fn new() -> Self {
        Self {
            unread: BTreeSet::new(),
            epochs: BTreeMap::new(),
            views: BTreeMap::new(),
            replies: BTreeMap::new(),
            touched: BTreeSet::new(),
            workload: None,
        }
    }

    /// Each log's view on the node with the highest epoch, which a takeover has not left behind.
    fn newest(&self, actor: &str) -> Option<&View> {
        let each = self.views.iter().filter(|((_, of), _)| of == actor);
        let view = each.max_by_key(|((node, _), view)| (view.epoch, *node));
        view.map(|(_, view)| view)
    }

    pub fn log(&self, actor: &str) -> &[CommitRecord] {
        self.newest(actor).map_or(&[], |view| view.commits.as_slice())
    }

    pub fn holder(&self, actor: &str) -> Option<u64> {
        let each = self.views.iter().filter(|((_, of), _)| of == actor);
        let view = each.max_by_key(|((node, _), view)| (view.epoch, *node));
        view.map(|((node, _), _)| *node)
    }

    pub fn calls(&self, actor: &str) -> Result<Vec<Called>, String> {
        fold_calls(actor, self.log(actor))
    }
}

impl Scenario for Ledger {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let work = self.workload.as_mut()?;
        if work.left == 0 || rng.choose(WORK_ODDS) != 0 {
            return None;
        }
        work.left -= 1;
        work.next += 1;
        let record = order(&format!("w{}", work.next));
        let module = WORK_MODULES[rng.choose(WORK_MODULES.len())];
        let number = i64::from(work.next);
        let input = vec![(AMOUNT.to_owned(), int(number))];
        let asked = move_of(&ask(module), &record, &format!("work-{}", work.next), input);
        let body = asked.to_bytes().ok()?;
        self.touched.insert(record.clone());
        Some(Request { actor: record, body })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished { node, actor, epoch, .. } | Event::Restored { node, actor, epoch, .. } => {
                self.unread.insert((*node, actor.clone()));
                self.epochs.insert((*node, actor.clone()), *epoch);
            }
            Event::NodeLost { node, .. } => {
                self.views.retain(|(on, _), _| on != node);
                self.epochs.retain(|(on, _), _| on != node);
                self.unread.retain(|(on, _)| on != node);
            }
            Event::Answered { body, reply, .. } => {
                self.replies.insert(body.clone(), Some(reply.clone()));
            }
            Event::NotAnswered { body, .. } => {
                self.replies.entry(body.clone()).or_insert(None);
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let at = (node.id(), actor.clone());
            if !self.unread.contains(&at) {
                continue;
            }
            let Some(rows) = node.rows(&actor, LOG_PREFIX)? else {
                continue;
            };
            let each = rows.iter().map(|(_, row)| {
                CommitRecord::from_row(row).map_err(|why| format!("a row of {actor}'s log does not read: {why:?}"))
            });
            let commits = each.collect::<Result<Vec<_>, _>>()?;
            fold_calls(&actor, &commits)?;
            let epoch = self.epochs.get(&at).copied().unwrap_or(0);
            self.unread.remove(&at);
            self.views.insert(at, View { epoch, commits });
        }
        Ok(())
    }
}

/// Why a script stopped: the simulator's own checks, or what it was there to see.
pub enum Stop {
    Sim(Failure),
    Said(String),
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
pub type Going<T> = Result<T, Stop>;

/// Stops a script with this, if it does not hold.
pub fn holds(holds: bool, said: impl FnOnce() -> String) -> Going<()> {
    if holds { Ok(()) } else { Err(Stop::Said(said())) }
}

/// One seed's run: real nodes, on the seam, with this app's modules on each, under the seed's faults.
pub struct Run {
    pub sim: Sim<ServedMachine>,
    pub ledger: Ledger,
    next_key: u64,
}

impl Run {
    /// A run under the seed's faults, with this many moves in its workload.
    pub fn under_faults(seed: u64, moves: u32, steps: usize) -> Result<Self, Ending> {
        let mut run = Self::with(
            seed,
            Options {
                steps,
                ..Self::options(seed)
            },
        )?;
        run.ledger.workload = Some(Workload { left: moves, next: 0 });
        Ok(run)
    }

    /// One app, its bundle on each node and each of its modules as a verdict named it. Calls go off any handler, as a node's
    /// outside work does, and there is nothing outside for them to reach.
    pub fn options(seed: u64) -> Options {
        let outside = Outside::new(seed);
        outside.end_seeded_faults();
        Options {
            seam: true,
            apps: vec![(order("any"), held())],
            modules: vec![ModulesOfApp {
                of: order("any"),
                app: app(),
                artefacts: artefacts(),
            }],
            outside: Some(OutsideWork {
                world: outside,
                doors: vec![],
            }),
            ..Options::default()
        }
    }

    pub fn with(seed: u64, options: Options) -> Result<Self, Ending> {
        let mut ledger = Ledger::new();
        match Sim::<ServedMachine>::start(seed, options, &mut ledger) {
            Ok(sim) => Ok(Self {
                sim,
                ledger,
                next_key: 0,
            }),
            Err(failure) => Err(Ending::failed(failure.trace, failure.message)),
        }
    }

    pub fn up(&self) -> Vec<u64> {
        self.sim.world().nodes().iter().map(NodeView::id).collect()
    }

    fn up_first(&self) -> u64 {
        self.up().first().copied().unwrap_or(1)
    }

    /// Time passes until this holds, a second at a time, or stops the script with what it was waiting for.
    pub fn pass_until(
        &mut self,
        most_ms: u64,
        waiting_for: impl Fn() -> String,
        holds: impl Fn(&Self) -> bool,
    ) -> Going<()> {
        let mut left = most_ms;
        loop {
            if holds(self) {
                return Ok(());
            }
            if left == 0 {
                return Err(Stop::Said(format!("after {most_ms} ms: {}", waiting_for())));
            }
            let by = left.min(TICK_MS);
            left -= by;
            let up = self.up();
            self.sim.pass(by, &up, &mut self.ledger)?;
        }
    }

    pub fn pass(&mut self, ms: u64) -> Going<()> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.ledger)?;
        Ok(())
    }

    /// A move with this input on its record's actor, which must commit. Comes back with its position.
    pub fn ask_with(&mut self, action: &str, record: &str, input: Vec<(String, Value)>) -> Going<u64> {
        self.next_key += 1;
        let key = format!("{action}-{}", self.next_key);
        let body = move_of(action, record, &key, input)
            .to_bytes()
            .map_err(|why| Stop::Said(why.0))?;
        self.ledger.touched.insert(record.to_owned());
        for _ in 0..TRIES {
            self.ledger.replies.remove(&body);
            let from = self.up_first();
            self.sim.send(from, record, &body, &mut self.ledger)?;
            let wanted = body.clone();
            let said = || format!("{action} on {record} was never answered");
            self.pass_until(ANSWERED_WITHIN_MS, said, move |run| {
                run.ledger.replies.contains_key(&wanted)
            })?;
            let Some(reply) = self.ledger.replies.get(&body).cloned().flatten() else {
                continue;
            };
            return match MoveReply::from_bytes(&reply) {
                Ok(MoveReply::Applied { position }) => Ok(position),
                other => Err(Stop::Said(format!("{action} on {record} answered {other:?}"))),
            };
        }
        Err(Stop::Said(format!("{action} on {record}: no answer in {TRIES} tries")))
    }

    /// A move that gives its module this number.
    pub fn ask_of(&mut self, action: &str, record: &str, number: i64) -> Going<u64> {
        self.ask_with(action, record, vec![(AMOUNT.to_owned(), int(number))])
    }

    /// Waits for this log's calls to have come to this many outcomes, and comes back with them all.
    pub fn until_outcomes(&mut self, actor: &str, outcomes: usize, most_ms: u64) -> Going<Vec<Called>> {
        let owned = actor.to_owned();
        let said = {
            let owned = owned.clone();
            move || format!("{owned}'s log did not come to {outcomes} module outcomes")
        };
        self.pass_until(most_ms, said, move |run| {
            run.ledger
                .calls(&owned)
                .is_ok_and(|calls| calls.iter().filter(|call| call.entry.is_some()).count() >= outcomes)
        })?;
        Ok(self.ledger.calls(actor)?)
    }

    /// The record's value of this field, as the log that lasted has it.
    pub fn field_of(&self, record: &str, called: &str) -> Option<Value> {
        let log = self.ledger.log(record);
        let id = id_held_by(record);
        let wrote = log.iter().rev().find_map(|commit| {
            commit
                .written
                .iter()
                .find(|written| written.id == id)
                .map(|written| written.fields.clone())
        })?;
        wrote.get(&name(called)).cloned()
    }

    /// The word of the record's status.
    pub fn status_of(&self, record: &str) -> Option<String> {
        match self.field_of(record, "status")? {
            Value::Sum { variant, .. } => Some(variant.as_str().to_owned()),
            _ => None,
        }
    }

    /// Which calls have run on any node, in order.
    pub fn runs(&self) -> Vec<ModuleRun> {
        self.sim.module_runs()
    }

    /// The node holding this actor, whose machine is gone, disk and all, and comes back blank.
    pub fn lose_holder(&mut self, actor: &str) -> Going<u64> {
        let Some(node) = self.ledger.holder(actor) else {
            return Err(Stop::Said(format!("no node holds {actor} to lose")));
        };
        self.sim.apply(Step::LoseNode(node), &mut self.ledger)?;
        self.sim.apply(Step::Boot(node), &mut self.ledger)?;
        Ok(node)
    }

    pub fn restart_every_node(&mut self) -> Going<()> {
        let all = self.up();
        for node in &all {
            self.sim.apply(Step::Crash(*node), &mut self.ledger)?;
        }
        for node in &all {
            self.sim.apply(Step::Boot(*node), &mut self.ledger)?;
        }
        Ok(())
    }

    /// Asks this actor for a read, so a holder has it loaded, and its newest view is its log as that holder has it.
    pub fn read_through(&mut self, actor: &str) -> Going<()> {
        let read = ReadRequest {
            record: name("Order"),
            id: id_held_by(actor),
            principal: the_agent(),
        };
        let body = read.to_bytes().map_err(|why| Stop::Said(why.0))?;
        for _ in 0..TRIES {
            self.ledger.replies.remove(&body);
            let from = self.up_first();
            self.sim.send(from, actor, &body, &mut self.ledger)?;
            let wanted = body.clone();
            let said = || format!("a read of {actor} was never answered");
            self.pass_until(ANSWERED_WITHIN_MS, said, move |run| {
                run.ledger.replies.contains_key(&wanted)
            })?;
            if self.ledger.replies.get(&body).is_some_and(Option::is_some) {
                return Ok(());
            }
        }
        Err(Stop::Said(format!("no read of {actor} was answered in {TRIES} tries")))
    }

    /// The seed's faults, and its workload under them, and then a last look with them over.
    pub fn through_the_seeds_faults(&mut self) -> Going<()> {
        self.sim.run(&mut self.ledger)?;
        self.sim.quiet(&mut self.ledger)?;
        Ok(())
    }

    /// What this run came to.
    pub fn finish(self, went: Going<()>) -> Ending {
        let trace = self.sim.trace_hash();
        match went {
            Ok(()) => Ending::passed(trace),
            Err(Stop::Sim(failure)) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
            Err(Stop::Said(said)) => Ending::failed(trace, said),
        }
    }
}

/// How many moves the seed's workload asks for before a script takes over, and the most transitions they get.
const WORK_BEFORE_A_SCRIPT: u32 = 16;
const STEPS_BEFORE_A_SCRIPT: usize = 2_000;

/// A script, on a run that has been through the seed's faults with calls of every kind among them, so what it looks at is
/// what a cluster that took those faults does next. The crashes a script needs for itself are real ones too.
pub fn scripted(seed: u64, script: fn(&mut Run) -> Going<()>) -> Ending {
    let mut run = match Run::under_faults(seed, WORK_BEFORE_A_SCRIPT, STEPS_BEFORE_A_SCRIPT) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = run.through_the_seeds_faults().and_then(|()| script(&mut run));
    run.finish(went)
}
