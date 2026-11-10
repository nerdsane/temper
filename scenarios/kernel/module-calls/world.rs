//! What the scenarios of a calling module share (S-MODULE-11, S-MODULE-09, S-WORK-07): a small real app whose moves ask for
//! a calling module's run, the real machine serving it on real nodes, the real module host running what admission compiled,
//! one declared destination with a stand-in at its address that does not honour keys, and the rules every log and every
//! request the stand-in heard must keep, on every transition. A scenario looks only at logs, at the stand-in and at the
//! records, so nothing here says how a node carries a run out.
use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet};

use temper_egress::effects::KEY_HEADER;
use temper_ir::hash::sha256;
use temper_ir::kinds::action::{Action, Effect, FollowOn, OutcomePaths, Sources, Target};
use temper_ir::kinds::door::{Destination, Door, Endpoint, Reach, Scheme};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::{Count, Milliseconds};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::commit::{CommitCause, CommitRecord, MoveReply, MoveRequest, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::module_call::{ModuleEnded, ModuleEntry};
use temper_kernel::outcome::ReadRequest;
use temper_kernel::scope::{RunningScope, mint_running};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::outside::{Answer, Heard, Outside};
use temper_sim::{
    Event, Failure, ModulesOfApp, NodeView, Options, OutsideWork, Request, Scenario, Schedule, Sim, World,
};
use temper_step::Planned;
use temper_wasm::NamedArtefact;

use super::modules::compiled;
use crate::Ending;

/// It asks once, and answers what its one reply says.
pub const ASKS_ONCE: &str = "asks_once";
/// It asks twice, and its bundle lets it make one call.
pub const ASKS_TWICE: &str = "asks_twice";
/// The same module as [`ASKS_TWICE`], which its bundle lets make the two calls it asks.
pub const PAGES: &str = "pages";
/// The one destination, which does not honour keys, so a second request of one call would be a second effect.
pub const KEEPER: &str = "keeper";

pub const TENANT: u128 = 5;
pub const THE_APP: u128 = 23;
const BUNDLE: &str = "bundle-of-calls";
const CONTROL_POSITION: u64 = 1;
const STATUSES: &[&str] = &["Asked", "Answered", "Failed", "Refused"];
pub const TOOK_ANSWER: &str = "took_answer";
pub const CALL_FAILED: &str = "call_failed";
pub const CALL_REFUSED: &str = "call_refused";
const ANSWER: &str = "answer";

/// What the stand-in answers each of the two calls, and what each module makes of it, as the modules' text says.
pub const ASK_TARGET: &str = "/v1/ask";
pub const AGAIN_TARGET: &str = "/v1/again";
const ASK_STATUS: u16 = 201;
const ASK_BODY: &str = "seven";
const AGAIN_STATUS: u16 = 200;
const AGAIN_BODY: &str = "ok";
/// What `asks_once` answers when its call is answered as the stand-in answers it.
pub const ASKED_ONCE: i64 = 201_005;
/// What `pages` answers when both its calls are.
pub const PAGED: i64 = 401_007;

/// How far a wait lets time pass before it looks again.
const TICK_MS: u64 = 1_000;
const ANSWERED_WITHIN_MS: u64 = 60_000;
/// How long a run may take to come to its outcome with no faults on.
pub const COMES_TO_ITS_OUTCOME_WITHIN_MS: u64 = 120_000;
const TRIES: usize = 4;
/// How many ordinary moves one workload move takes, on average.
const WORK_ODDS: usize = 4;
const WORK_MODULES: [&str; 3] = [ASKS_ONCE, ASKS_TWICE, PAGES];
const DEADLINE_MS: u64 = 30_000;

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
pub fn order(called: &str) -> String {
    format!("t{TENANT:032x}-a{THE_APP:032x}-{called}")
}

/// The action that makes an order and asks for this module's run.
pub fn ask(module: &str) -> String {
    format!("ask_{module}")
}

fn address() -> IpAddr {
    IpAddr::V4(Ipv4Addr::new(93, 184, 216, 60))
}

fn host() -> String {
    format!("{KEEPER}.declared.example")
}

fn doors() -> Vec<Door> {
    vec![Door::Destination(Destination {
        name: name(KEEPER),
        deadline: Milliseconds(DEADLINE_MS),
        honours_keys: false,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: host().into(),
            port: 80,
            path_prefix: "/v1/".into(),
            streamed: None,
        }),
    })]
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

fn moves() -> Vec<Action> {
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
    ];
    for module in WORK_MODULES {
        all.push(action(
            &ask(module),
            Sources::Absent,
            taking(&[]),
            vec![set("status", status("Asked"))],
            vec![FollowOn::ModuleCall {
                module: name(module),
                input: Expr::Literal(int(0)),
                paths: paths(),
            }],
        ));
    }
    all
}

fn contract_of(module: &str) -> ModuleContract {
    ModuleContract {
        name: name(module),
        source_hash: vec![],
        form: ModuleForm::Calling {
            destinations: vec![name(KEEPER)],
        },
        input: Type::Int,
        answer: Type::Int,
        constraints: vec![],
    }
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
    let most_calls = |module: &str, calls: u64| BundleLimit::ModuleCalls {
        module: name(module),
        calls: Count(calls),
    };
    App {
        records: vec![Record {
            name: name("Order"),
            fields: vec![
                field("status", Type::Sum(statuses), None),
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
        doors: doors(),
        module_contracts: WORK_MODULES.iter().map(|module| contract_of(module)).collect(),
        converters: vec![],
        limits: vec![
            most_calls(ASKS_ONCE, 1),
            most_calls(ASKS_TWICE, 1),
            most_calls(PAGES, 2),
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
    vec![
        artefact(ASKS_ONCE, compiled::ASKS_ONCE),
        artefact(ASKS_TWICE, compiled::ASKS_TWICE),
        artefact(PAGES, compiled::ASKS_TWICE),
    ]
}

pub fn held() -> HeldBundle {
    HeldBundle::of(
        app(),
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        },
    )
}

pub fn the_agent() -> Principal {
    Principal::verified(
        CallerKind::AgentForPerson,
        OpaqueId::new("agent-1".to_owned()),
        Some(OpaqueId::new("person-1".to_owned())),
    )
}

fn move_of(called: &str, record: &str, key: &str) -> MoveRequest {
    MoveRequest {
        action: name(called),
        record: id_held_by(record),
        input: vec![],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
    }
}

/// What one log says of one run it asks.
#[derive(Clone, Debug)]
pub struct Called {
    pub key: String,
    pub module: Name,
    pub entry: Option<ModuleEntry>,
    /// The action its outcome's commit made.
    pub outcome: Option<String>,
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

/// One log's runs, with the rules that hold of any prefix of it. Each run a commit's follow-ons name has a stored key.
/// Each final outcome names a run asked before it, one to a run, of the module asked, and commits with the path its spec
/// declares, as the module's answer (S-MODULE-06).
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
                "{actor} at {at} names {} runs and stores {} keys",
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
                return Err(format!(
                    "{actor} at {at} journals a second final outcome of {}",
                    entry.key
                ));
            }
            if call.module != entry.module {
                return Err(format!(
                    "{actor} at {at} says {} ended, and {} was asked",
                    entry.module.as_str(),
                    call.module.as_str()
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
            call.outcome = Some(commit.action.as_str().to_owned());
            call.entry = Some(entry.clone());
        }
    }
    Ok(calls)
}

/// The key a request the stand-in heard carries, which names one call of one run.
pub fn key_of(heard: &Heard) -> String {
    heard.header(KEY_HEADER).join(",")
}

/// The requests the stand-in heard for this target.
pub fn heard_for<'a>(heard: &'a [Heard], target: &str) -> Vec<&'a Heard> {
    heard.iter().filter(|one| one.target == target).collect()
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
    outside: Outside,
    unread: BTreeSet<(u64, String)>,
    epochs: BTreeMap<(u64, String), u64>,
    views: BTreeMap<(u64, String), View>,
    replies: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    pub touched: BTreeSet<String>,
    /// How many runs of each module a move asked, the workload's and a script's.
    pub asked: BTreeMap<String, u64>,
    workload: Option<Workload>,
}

impl Ledger {
    fn new(outside: Outside) -> Self {
        Self {
            outside,
            unread: BTreeSet::new(),
            epochs: BTreeMap::new(),
            views: BTreeMap::new(),
            replies: BTreeMap::new(),
            touched: BTreeSet::new(),
            asked: BTreeMap::new(),
            workload: None,
        }
    }

    fn newest(&self, actor: &str) -> Option<&View> {
        let each = self.views.iter().filter(|((_, of), _)| of == actor);
        let view = each.max_by_key(|((node, _), view)| (view.epoch, *node));
        view.map(|(_, view)| view)
    }

    pub fn log(&self, actor: &str) -> &[CommitRecord] {
        self.newest(actor).map_or(&[], |view| view.commits.as_slice())
    }

    pub fn calls(&self, actor: &str) -> Result<Vec<Called>, String> {
        fold_calls(actor, self.log(actor))
    }

    /// Every request the stand-in heard, so far.
    pub fn heard(&self) -> Vec<Heard> {
        self.outside.heard()
    }
}

/// The stand-in does not honour keys, so no call may reach it twice: each request it hears carries a key no other did, a
/// crash and a replay included (S-MODULE-11). And no call past `ask` reaches it from a run its bundle lets make one call,
/// so it never hears more `again` than the runs that may make them.
fn the_stand_in_heard_each_call_once(heard: &[Heard], pages_asked: u64) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for one in heard {
        let key = key_of(one);
        if key.is_empty() {
            return Err(format!("the stand-in heard {} {} with no key", one.method, one.target));
        }
        if !keys.insert(key.clone()) {
            return Err(format!(
                "the stand-in heard a second request of the call keyed {key}: {} {}",
                one.method, one.target
            ));
        }
    }
    let again = heard_for(heard, AGAIN_TARGET).len() as u64;
    if again > pages_asked {
        return Err(format!(
            "the stand-in heard {again} calls past the first, and only {pages_asked} runs may make one"
        ));
    }
    Ok(())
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
        let asked = move_of(&ask(module), &record, &format!("work-{}", work.next));
        let body = asked.to_bytes().ok()?;
        self.touched.insert(record.clone());
        *self.asked.entry(module.to_owned()).or_insert(0) += 1;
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

    fn across_nodes(&mut self, _: &World<'_>) -> Result<(), String> {
        let pages = self.asked.get(PAGES).copied().unwrap_or(0);
        the_stand_in_heard_each_call_once(&self.outside.heard(), pages)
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

/// One seed's run: real nodes, on the seam, with this app's modules on each and its destination's stand-in outside.
pub struct Run {
    pub sim: Sim<ServedMachine>,
    pub ledger: Ledger,
    pub outside: Outside,
    next_key: u64,
}

impl Run {
    /// A run under the seed's faults, the stand-in's own among them, with this many moves in its workload.
    pub fn under_faults(seed: u64, moves: u32, steps: usize) -> Result<Self, Ending> {
        let outside = Outside::new(seed);
        let options = Options {
            steps,
            ..Self::options(&outside)
        };
        let mut run = Self::with(seed, outside, options)?;
        run.ledger.workload = Some(Workload { left: moves, next: 0 });
        Ok(run)
    }

    /// One app, its bundle and its modules on each node, and its destination's stand-in answering each call.
    fn options(outside: &Outside) -> Options {
        outside.name(&host(), vec![vec![address()]]);
        outside.answer(address(), ASK_TARGET, Answer::plain(ASK_STATUS, ASK_BODY));
        outside.answer(address(), AGAIN_TARGET, Answer::plain(AGAIN_STATUS, AGAIN_BODY));
        Options {
            seam: true,
            apps: vec![(order("any"), held())],
            modules: vec![ModulesOfApp {
                of: order("any"),
                app: app(),
                artefacts: artefacts(),
            }],
            outside: Some(OutsideWork {
                world: outside.clone(),
                doors: doors(),
            }),
            ..Options::default()
        }
    }

    fn with(seed: u64, outside: Outside, options: Options) -> Result<Self, Ending> {
        let mut ledger = Ledger::new(outside.clone());
        match Sim::<ServedMachine>::start(seed, options, &mut ledger) {
            Ok(sim) => Ok(Self {
                sim,
                ledger,
                outside,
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

    /// The move that asks for this module's run, on a record of its own, which must commit.
    pub fn ask(&mut self, module: &str, record: &str) -> Going<u64> {
        self.next_key += 1;
        let action = ask(module);
        let key = format!("{action}-{}", self.next_key);
        let body = move_of(&action, record, &key)
            .to_bytes()
            .map_err(|why| Stop::Said(why.0))?;
        self.ledger.touched.insert(record.to_owned());
        *self.ledger.asked.entry(module.to_owned()).or_insert(0) += 1;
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
        let starts: Vec<_> = self
            .sim
            .world()
            .nodes()
            .iter()
            .map(|node| node.start_status(record))
            .collect();
        Err(Stop::Said(format!(
            "{action} on {record}: no answer in {TRIES} tries, and its actor's start on each node says {starts:?}"
        )))
    }

    /// Waits for this log's runs to have come to this many final outcomes, and comes back with them all.
    pub fn until_outcomes(&mut self, actor: &str, outcomes: usize, most_ms: u64) -> Going<Vec<Called>> {
        let owned = actor.to_owned();
        let said = {
            let owned = owned.clone();
            move || format!("{owned}'s log did not come to {outcomes} final outcomes of a run")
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

    /// The seed's faults, and its workload under them, and then a last look with them over. The stand-in's own faults end
    /// with them, so what a script asks next is answered as scripted.
    pub fn through_the_seeds_faults(&mut self) -> Going<()> {
        self.sim.run(&mut self.ledger)?;
        self.sim.quiet(&mut self.ledger)?;
        self.outside.end_seeded_faults();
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
pub const WORK_BEFORE_A_SCRIPT: u32 = 12;
pub const STEPS_BEFORE_A_SCRIPT: usize = 2_000;

/// A script, on a run that has been through the seed's faults with runs of each module among them, so what it looks at is
/// what a cluster that took those faults does next.
pub fn scripted(seed: u64, script: fn(&mut Run) -> Going<()>) -> Ending {
    let mut run = match Run::under_faults(seed, WORK_BEFORE_A_SCRIPT, STEPS_BEFORE_A_SCRIPT) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = run.through_the_seeds_faults().and_then(|()| script(&mut run));
    run.finish(went)
}
