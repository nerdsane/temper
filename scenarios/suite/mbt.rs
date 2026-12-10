//! Model-based testing (decision 189, the suite's `mbt.rs`): traces of the kernel's log model
//! (models/kernel/quint/log.qnt over kernel.qnt), as `quint run --mbt` writes them in ITF (traces/README.md), replayed
//! step by step on the cluster, as vendor/temperd/crates/dst/src/mbt.rs replays temperd's own model on its Cluster.
//! Each ITF state names the step the model took and what it picked, and holds the model's whole state after it. The
//! driver takes the cluster steps that model step stands for, and then holds what an observer of the cluster sees to
//! the model's state: the owner record's epoch, each epoch's files in the bucket, each node's hold on the actor and the
//! epoch it holds, a serving holder's log, and every answer a client heard. Past a trace's last state, each replaced
//! holder whose commit the store took hears it stored, and its fence at the reply must hold the answer back.
//!
//! The cluster is production's: two nodes, its one machine for a transition table (`MachineFrom`) on one record
//! type whose moves are the model's `a` and `b`, and keyed moves sent to a node's request handler as a client sends them. Each
//! model step stands for these cluster steps, the faults among them the model's own:
//!
//! | Model step | On the cluster |
//! |---|---|
//! | `acquire_lost_actor(n)` | node n loads the actor with no one asking, as a host does on a wake, and its claim goes through at the model's epoch; if the owner record names another node, that node's lease runs out first, with time passing on the others |
//! | `steal(n)` (a fault: a stall past a lease) | the holder stands still while one of the run's leases passes on the other nodes, which renew theirs; node n claims; the holder runs again, never told |
//! | `recover(n)` | node n restores from the bucket and sends its first snapshot |
//! | `request(n, key, move)` | a client sends the keyed move to node n's authorizer; the node commits and sends the change file, or answers a repeat with its first receipt |
//! | `store_receive(part)` (a fault when late: the part lands after its epoch moved on) | the bucket takes that part's write |
//! | `recheck(n)` | node n hears its part stored, and its check at the reply lets the answer go |
//! | `crash(n)` (a fault: crash and restart) | the process dies; it boots again, and its start ends, before the model's next step on it |
//!
//! A replaced holder, which the model never tells, stands still whenever time passes, so it never sees its lease run
//! out. No seeded fault is drawn (fault-free.txt's row, decision 189): the model's steps are the faults. The traces
//! leave out the model's `unload` and `load`, which keep the node's epoch, where the host's eviction stores a last
//! snapshot and its reload claims the next epoch (traces/README.md).
//!
//! Each seed runs every trace on a cluster of its own; the seed draws the run's lease and which of a node's enabled
//! steps goes first. It names no SPEC promise until a plant written by another hand shows its own comparison
//! catching one (AGENTS.md, "Plants"): it is shaped for S-COMMIT-03, a repeat's first receipt.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::json::{Json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect as Change, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::{BOOT_ASK_AGAIN, DepthLeft, RECURSION};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{CommitKey, CommitRecord, MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Event, IoId, Options, Scenario, Schedule, Sim, Step, StoreKind, World, node_of};
use temper_step::TransitionTable;

use crate::Ending;

/// Why a trace does not read as the log model's.
pub type Unread = String;

/// One value of an ITF trace, with Quint's encodings undone: `#bigint`, `#set`, `#map`, `#tup` and a variant's
/// `tag` and `value`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Itf {
    Bool(bool),
    Int(i128),
    Str(String),
    List(Vec<Itf>),
    Set(BTreeSet<Itf>),
    Map(BTreeMap<Itf, Itf>),
    Tuple(Vec<Itf>),
    Record(BTreeMap<String, Itf>),
    Variant(String, Box<Itf>),
}

impl Itf {
    fn of(json: &Json) -> Result<Self, Unread> {
        Ok(match json {
            Json::Null => return Err("an ITF value is null".into()),
            Json::Bool(b) => Self::Bool(*b),
            Json::Number(n) => Self::Int(n.small().ok_or("an ITF number past i128")?),
            Json::Text(text) => Self::Str(text.clone()),
            Json::Array(items) => Self::List(items.iter().map(Self::of).collect::<Result<_, _>>()?),
            Json::Object(fields) => Self::of_object(fields)?,
        })
    }

    fn of_object(fields: &[(String, Json)]) -> Result<Self, Unread> {
        let one = |name: &str| match fields {
            [(key, value)] if key == name => Some(value),
            _ => None,
        };
        if let Some(Json::Text(digits)) = one("#bigint") {
            return digits
                .parse()
                .map(Self::Int)
                .map_err(|e| format!("#bigint {digits}: {e}"));
        }
        if let Some(Json::Array(items)) = one("#set") {
            return Ok(Self::Set(items.iter().map(Self::of).collect::<Result<_, _>>()?));
        }
        if let Some(Json::Array(items)) = one("#tup") {
            return Ok(Self::Tuple(items.iter().map(Self::of).collect::<Result<_, _>>()?));
        }
        if let Some(Json::Array(pairs)) = one("#map") {
            let mut map = BTreeMap::new();
            for pair in pairs {
                let Json::Array(kv) = pair else {
                    return Err("a #map entry is no pair".into());
                };
                let [key, value] = kv.as_slice() else {
                    return Err("a #map entry is no pair".into());
                };
                map.insert(Self::of(key)?, Self::of(value)?);
            }
            return Ok(Self::Map(map));
        }
        if let [(t, Json::Text(tag)), (v, value)] = fields
            && t == "tag"
            && v == "value"
        {
            return Ok(Self::Variant(tag.clone(), Box::new(Self::of(value)?)));
        }
        let mut record = BTreeMap::new();
        for (key, value) in fields {
            if record.insert(key.clone(), Self::of(value)?).is_some() {
                return Err(format!("a record names {key} twice"));
            }
        }
        Ok(Self::Record(record))
    }

    fn field(&self, name: &str) -> Result<&Self, Unread> {
        match self {
            Self::Record(fields) => fields.get(name).ok_or_else(|| format!("no field {name}")),
            other => Err(format!("{name} asked of a non-record {other:?}")),
        }
    }

    fn int(&self) -> Result<i128, Unread> {
        match self {
            Self::Int(n) => Ok(*n),
            other => Err(format!("{other:?} is no int")),
        }
    }

    fn str(&self) -> Result<&str, Unread> {
        match self {
            Self::Str(text) => Ok(text),
            other => Err(format!("{other:?} is no text")),
        }
    }

    fn bool(&self) -> Result<bool, Unread> {
        match self {
            Self::Bool(b) => Ok(*b),
            other => Err(format!("{other:?} is no bool")),
        }
    }

    fn items(&self) -> Result<Vec<&Self>, Unread> {
        match self {
            Self::List(items) => Ok(items.iter().collect()),
            Self::Set(items) => Ok(items.iter().collect()),
            other => Err(format!("{other:?} is no list or set")),
        }
    }

    /// `Some(x)` or `None`/`Nothing`, as a pick or an `Option` field comes.
    fn option(&self) -> Result<Option<&Self>, Unread> {
        match self {
            Self::Variant(tag, value) if tag == "Some" => Ok(Some(value)),
            Self::Variant(tag, _) if tag == "None" || tag == "Nothing" => Ok(None),
            other => Err(format!("{other:?} is no option")),
        }
    }
}

/// What a commit does (kernel.qnt `Effect`); the log model uses `Move` alone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effect {
    Move(String),
    /// Any of the timers model's effects, kept as the trace gives it.
    Other(Itf),
}

/// One commit of the actor (kernel.qnt `Commit`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Commit {
    pub epoch: i128,
    pub key: String,
    pub effect: Effect,
}

/// One entry of an epoch's area: the new owner's `Snap`, then its commits.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entry {
    Snap(Vec<Commit>),
    Stored(Commit),
}

/// A node's hold on the actor (kernel.qnt `Role`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Follower,
    Recovering,
    Holder,
}

/// A node's memory of the actor (kernel.qnt `NodeMemory`), as much of it as an observer can compare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeMemory {
    pub role: Role,
    pub epoch: i128,
    pub view: Vec<Commit>,
    /// The part it has sent and waits on, by its epoch and position, and what it carries.
    pub in_flight: Option<(i128, i128)>,
    pub sending: Option<Entry>,
    pub loaded: bool,
}

/// An answer a client heard (kernel.qnt `Answer`): what it asked for and the commit that answers it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Answer {
    pub asked: Effect,
    pub commit: Commit,
}

/// The model's state after one step, as far as the cluster can be held to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub store_epoch: i128,
    pub areas: BTreeMap<i128, Vec<Entry>>,
    pub nodes: BTreeMap<String, NodeMemory>,
    pub answers: BTreeSet<Answer>,
}

/// One state of the trace: the step the model took, what it picked, and its state after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub action: String,
    pub node: Option<String>,
    pub key: Option<String>,
    pub move_name: Option<String>,
    /// The part `store_receive` lands: its epoch and position in that epoch's area.
    pub part: Option<(i128, i128)>,
    pub state: State,
}

fn effect(itf: &Itf) -> Result<Effect, Unread> {
    match itf {
        Itf::Variant(tag, value) if tag == "Move" => Ok(Effect::Move(value.str()?.to_owned())),
        other => Ok(Effect::Other(other.clone())),
    }
}

fn commit(itf: &Itf) -> Result<Commit, Unread> {
    Ok(Commit {
        epoch: itf.field("epoch")?.int()?,
        key: itf.field("key")?.str()?.to_owned(),
        effect: effect(itf.field("effect")?)?,
    })
}

fn commits(itf: &Itf) -> Result<Vec<Commit>, Unread> {
    itf.items()?.into_iter().map(commit).collect()
}

fn entry(itf: &Itf) -> Result<Entry, Unread> {
    match itf {
        Itf::Variant(tag, value) if tag == "Snap" => Ok(Entry::Snap(commits(value)?)),
        Itf::Variant(tag, value) if tag == "Stored" => Ok(Entry::Stored(commit(value)?)),
        other => Err(format!("{other:?} is no area entry")),
    }
}

fn role(itf: &Itf) -> Result<Role, Unread> {
    match itf {
        Itf::Variant(tag, _) if tag == "Follower" => Ok(Role::Follower),
        Itf::Variant(tag, _) if tag == "Recovering" => Ok(Role::Recovering),
        Itf::Variant(tag, _) if tag == "Holder" => Ok(Role::Holder),
        other => Err(format!("{other:?} is no role")),
    }
}

fn state(itf: &Itf) -> Result<State, Unread> {
    let Itf::Map(areas) = itf.field("areas")? else {
        return Err("areas is no map".into());
    };
    let Itf::Map(nodes) = itf.field("nodes")? else {
        return Err("nodes is no map".into());
    };
    Ok(State {
        store_epoch: itf.field("store_epoch")?.int()?,
        areas: areas
            .iter()
            .map(|(epoch, area)| {
                Ok((
                    epoch.int()?,
                    area.items()?.into_iter().map(entry).collect::<Result<_, Unread>>()?,
                ))
            })
            .collect::<Result<_, Unread>>()?,
        nodes: nodes
            .iter()
            .map(|(name, memory)| {
                Ok((
                    name.str()?.to_owned(),
                    NodeMemory {
                        role: role(memory.field("role")?)?,
                        epoch: memory.field("epoch")?.int()?,
                        view: commits(memory.field("view")?)?,
                        in_flight: memory
                            .field("in_flight")?
                            .option()?
                            .map(|part| Ok::<_, Unread>((part.field("epoch")?.int()?, part.field("position")?.int()?)))
                            .transpose()?,
                        sending: memory
                            .field("in_flight")?
                            .option()?
                            .map(|part| entry(part.field("entry")?))
                            .transpose()?,
                        loaded: memory.field("loaded")?.bool()?,
                    },
                ))
            })
            .collect::<Result<_, Unread>>()?,
        answers: itf
            .field("answers")?
            .items()?
            .into_iter()
            .map(|answer| {
                Ok(Answer {
                    asked: effect(answer.field("asked")?)?,
                    commit: commit(answer.field("commit")?)?,
                })
            })
            .collect::<Result<_, Unread>>()?,
    })
}

/// A trace `quint run --mbt` wrote, read as the log model's frames, first to last.
pub fn frames(text: &[u8]) -> Result<Vec<Frame>, Unread> {
    let json = json_from_text(text, DepthLeft::of(RECURSION)).map_err(|e| format!("no JSON: {e:?}"))?;
    let trace = Itf::of(&json)?;
    let states = trace.field("states")?.items()?;
    let mut out = Vec::with_capacity(states.len());
    for (at, one) in states.into_iter().enumerate() {
        let Itf::Record(fields) = one else {
            return Err(format!("state {at} is no record"));
        };
        let model = fields
            .iter()
            .find(|(name, _)| name.ends_with("::state") || name.as_str() == "state")
            .map(|(_, value)| value)
            .ok_or_else(|| format!("state {at} holds no model state"))?;
        let picks = one.field("mbt::nondetPicks")?;
        let pick = |name: &str| -> Result<Option<String>, Unread> {
            picks.field(name).ok().map_or(Ok(None), |p| {
                p.option()
                    .and_then(|o| o.map(|v| v.str().map(str::to_owned)).transpose())
            })
        };
        let part = match picks.field("part").ok().map(Itf::option).transpose()?.flatten() {
            Some(part) => Some((part.field("epoch")?.int()?, part.field("position")?.int()?)),
            None => None,
        };
        out.push(Frame {
            action: one.field("mbt::actionTaken")?.str()?.to_owned(),
            node: pick("n")?,
            key: pick("key")?,
            move_name: pick("move")?,
            part,
            state: state(model).map_err(|e| format!("state {at}: {e}"))?,
        });
    }
    if out.first().is_none_or(|f| f.action != "init") {
        return Err("a trace starts with init".into());
    }
    Ok(out)
}

// ---- The cluster the trace is replayed on ----

/// The most steps a drive takes to reach the boundary of one model step, past which the replay fails: the bound
/// temperd's own model-trace replay holds a node's drive to (vendor/temperd/crates/dst/src/mbt.rs,
/// `advance_node_until`). `background`'s drive of every node after a boot is held to it too, which is stricter than
/// temperd's bound for a drain of the cluster (1,000).
const STEPS_TO_A_BOUNDARY: usize = 64;

/// The record type of the one actor the log model holds, and the id that names it.
const RECORD: &str = "Thing";
const ID: &str = "t";
/// The status every move leaves.
const STATUS: &str = "Here";
/// The moves the traces ask for: the log model's `MOVES` as the traces were made with it (traces/README.md).
const MOVES: [&str; 2] = ["a", "b"];
/// The bundle the one production machine says it serves: any hash, since it serves the table and no bundle.
const BUNDLE: &str = "6d6274206d6f64656c2d74726163652072657065617420666978747572652031";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name of this app is a name")
}

/// One record type whose every move is opening, so either move can be an actor's first, as the model lets it be.
fn app() -> App {
    let here = || Expr::Variant {
        name: name(STATUS),
        payload: None,
    };
    let actions: Vec<Action> = MOVES
        .iter()
        .map(|called| Action {
            name: name(called),
            record: name(RECORD),
            sources: Sources::Opening(vec![name(STATUS)]),
            input: InputSchema { keys: vec![] },
            guard: vec![],
            effects: vec![Change::Set {
                on: Target::This,
                field: name("status"),
                value: here(),
            }],
            follow_ons: vec![],
            published: false,
            sentence: None,
        })
        .collect();
    let statements = vec![Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(RECORD)),
            actions: actions.iter().map(|action| ActionRef(action.name.clone())).collect(),
        },
        condition: None,
    }];
    App {
        records: vec![Record {
            name: name(RECORD),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(std::iter::once((name(STATUS), None)).collect()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements,
        },
        actions,
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// Which app the one machine serves: production's own machine for a transition table (`MachineFrom`).
#[derive(Debug)]
pub struct Things;
impl MoveTable for Things {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: 1,
        }
    }
}
pub(crate) type ThingsMachine = MachineFrom<Things>;

/// A client's keyed move on the one actor, as `request(n, key, move)` asks it.
fn asked(key: &str, move_name: &str) -> Vec<u8> {
    a_things_move(ID, key, move_name)
}

/// A client's keyed move on the `Thing` of this id, and the actor the actor names it as: any number of records of the
/// one machine, for a scenario that needs more than the log model's one (scenarios/files).
pub(crate) fn a_things_move(id: &str, key: &str, move_name: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: name(RECORD),
        action: name(move_name),
        record: OpaqueId::new(id.to_owned()),
        input: vec![],
        principal: Principal::verified(CallerKind::Person, OpaqueId::new("caller".to_owned()), None),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// The actor the actor names the `Thing` of this id.
pub(crate) fn a_things_actor(id: &str) -> String {
    actor_name(&name(RECORD), id)
}

/// The model's node `n1` is the cluster's node 1.
fn node_number(model_name: &str) -> Result<u64, String> {
    let digits = model_name.strip_prefix('n');
    digits
        .and_then(|digits| digits.parse().ok())
        .ok_or_else(|| format!("the model's node {model_name} names no node of the cluster"))
}

/// Everything the run's events said, in order, as a client and an operator hear them.
#[derive(Default)]
struct Hearing {
    events: Vec<Event>,
}
impl Scenario for Hearing {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.events.push(event.clone());
        Ok(())
    }
}

/// A part the model has sent, as the cluster sends it: the node that sent it, the object it writes, and the request
/// whose commit it carries, if it carries one.
#[derive(Clone, Debug)]
struct Part {
    node: u64,
    key: String,
    asked: Option<Vec<u8>>,
    /// The store operation that landed it, whose answer only `recheck` delivers.
    landed: Option<IoId>,
}

/// One trace's replay on one cluster.
struct Replay {
    sim: Sim<ThingsMachine>,
    hearing: Hearing,
    /// The one actor, as the actor names it, and as the runtime holds it.
    actor: String,
    runtime: String,
    /// The model's parts, by epoch and position.
    parts: BTreeMap<(i128, i128), Part>,
    /// Which of a node's steps a model step takes, where several are enabled.
    pick: Schedule,
}

/// What clients heard, as (key, move), and each key's first receipt's position.
type Heard = (BTreeSet<(String, String)>, BTreeMap<String, u64>);

impl Replay {
    fn failed(&self, why: impl Into<String>) -> String {
        why.into()
    }

    fn apply(&mut self, step: Step) -> Result<(), String> {
        self.sim
            .apply(step, &mut self.hearing)
            .map_err(|failure| format!("{SIMULATOR}{}", failure.message))
    }

    fn up(&self, node: u64) -> bool {
        self.sim.world().nodes().iter().any(|view| view.id() == node)
    }

    fn stalled(&self, node: u64) -> bool {
        self.sim
            .world()
            .nodes()
            .iter()
            .any(|view| view.id() == node && view.stalled())
    }

    /// The store operations of the model's parts, which only `store_receive` lands and only `recheck` hears.
    fn held(&self) -> Vec<IoId> {
        let ops = self.sim.pending_store_ops().into_iter();
        let ours = ops.filter(|op| op.kind == StoreKind::Put && self.parts.values().any(|part| part.key == op.key));
        let landed = self.parts.values().filter_map(|part| part.landed);
        ours.map(|op| op.id).chain(landed).collect()
    }

    /// What no step but the model's own may move: each write to the store under the actor's folder on its way, and the
    /// answer of each part the model has landed.
    fn writes_held(&self) -> Vec<IoId> {
        let prefix = Sim::<ThingsMachine>::bucket_prefix(&self.actor);
        let ops = self.sim.pending_store_ops().into_iter();
        let writes =
            ops.filter(|op| matches!(op.kind, StoreKind::Put | StoreKind::Delete) && op.key.starts_with(&prefix));
        let landed = self.parts.values().filter_map(|part| part.landed);
        writes.map(|op| op.id).chain(landed).collect()
    }

    /// Everything else goes on, on every node, until nothing is left: a node's start after its boot (its program's
    /// listing, its ask of the cluster's log, the frames that carry them), with no write of the actor's landing or
    /// heard, so that no model step is taken in it.
    fn background(&mut self) -> Result<(), String> {
        for _ in 0..STEPS_TO_A_BOUNDARY {
            let held = self.writes_held();
            let steps: Vec<Step> = self
                .sim
                .enabled_steps()
                .into_iter()
                .filter(|step| !matches!(step, Step::Apply(id) | Step::Deliver(id) if held.contains(id)))
                .collect();
            if steps.is_empty() {
                return Ok(());
            }
            let at = self.pick.choose(steps.len());
            let step = steps.into_iter().nth(at).ok_or("no step")?;
            self.apply(step)?;
        }
        Err(self.failed(format!("the cluster was still busy after {STEPS_TO_A_BOUNDARY} steps")))
    }

    /// The next step this node may take that a model step stands for: its own work, never the landing or the answer
    /// of a part the model sent.
    fn next_step(&mut self, node: u64) -> Option<Step> {
        let held = self.held();
        let steps: Vec<Step> = self
            .sim
            .enabled_steps()
            .into_iter()
            .filter(|step| node_of(step) == Some(node))
            .filter(|step| !matches!(step, Step::Apply(id) | Step::Deliver(id) if held.contains(id)))
            .collect();
        if steps.is_empty() {
            return None;
        }
        let at = self.pick.choose(steps.len());
        steps.into_iter().nth(at)
    }

    /// This node's own work goes on until `done` holds.
    fn advance(&mut self, node: u64, what: &str, done: impl Fn(&Self) -> bool) -> Result<(), String> {
        for _ in 0..STEPS_TO_A_BOUNDARY {
            if done(self) {
                return Ok(());
            }
            let Some(step) = self.next_step(node) else {
                return Err(self.failed(format!(
                    "node {node} had nothing left to do before {what}; enabled: {:?}; store: {:?}",
                    self.sim.enabled_steps(),
                    self.sim.pending_store_ops()
                )));
            };
            self.apply(step)?;
        }
        Err(self.failed(format!(
            "node {node} did not reach {what} in {STEPS_TO_A_BOUNDARY} steps"
        )))
    }

    /// This node's own work goes on until it has none left.
    fn settle(&mut self, node: u64) -> Result<(), String> {
        for _ in 0..STEPS_TO_A_BOUNDARY {
            let Some(step) = self.next_step(node) else {
                return Ok(());
            };
            self.apply(step)?;
        }
        Err(self.failed(format!("node {node} was still busy after {STEPS_TO_A_BOUNDARY} steps")))
    }

    /// A crash folds in the restart (kernel.qnt `crash`): a node the model takes a step on is up again first, with its
    /// start ended, which asks the cluster's log and then waits `BOOT_ASK_AGAIN` on its clock before its authorizer hands a
    /// request on (temper_host::start), while the replaced holders stand still.
    fn boot_if_down(&mut self, node: u64, before: &State) -> Result<(), String> {
        if !self.up(node) {
            self.apply(Step::Boot(node))?;
            self.background()?;
            let paused = self.time_passes(BOOT_ASK_AGAIN.value().0, &Self::replaced(before)?)?;
            self.resume(paused)?;
        }
        Ok(())
    }

    fn heard_since(&self, from: usize, fits: impl Fn(&Event) -> bool) -> bool {
        self.hearing
            .events
            .get(from..)
            .is_some_and(|events| events.iter().any(fits))
    }

    fn answered_since(&self, from: usize, body: &[u8]) -> bool {
        self.heard_since(
            from,
            |event| matches!(event, Event::Answered { body: asked, .. } if asked == body),
        )
    }

    /// The node the owner record names, as its last claim that went through says.
    fn named_by_the_record(&self) -> Option<u64> {
        let epoch = self.sim.world().owner_epoch(&self.actor)?;
        self.hearing.events.iter().rev().find_map(|event| match event {
            Event::RestoreBegan { node, actor, epoch: at } if *actor == self.actor && *at == epoch => Some(*node),
            _ => None,
        })
    }

    /// The epoch of this node's hold on the actor in its life now, as its last claim that went through says.
    fn held_epoch(&self, node: u64) -> Option<u64> {
        let events = self.hearing.events.iter().rev();
        let mut back = events.take_while(|event| !matches!(event, Event::NodeLost { node: lost, .. } if *lost == node));
        back.find_map(|event| match event {
            Event::RestoreBegan { node: on, actor, epoch } if *on == node && *actor == self.actor => Some(*epoch),
            _ => None,
        })
    }

    /// A new store write of this node's under the actor's folder that no part of the model's names yet.
    fn new_write(&self, node: u64) -> Option<String> {
        let prefix = Sim::<ThingsMachine>::bucket_prefix(&self.actor);
        let ops = self.sim.pending_store_ops().into_iter();
        let mut fresh = ops.filter(|op| {
            op.node == node
                && op.kind == StoreKind::Put
                && op.key.starts_with(&prefix)
                && !self.parts.values().any(|part| part.key == op.key)
        });
        fresh.next().map(|op| op.key)
    }

    /// Time passes, as the simulator passes time (`Sim::pass_where`), on every node but these, which stand still: a
    /// stall (kernel.qnt `steal`, "a stall past a lease"), and a replaced holder that is never told, since it never
    /// sees the time go by in which its lease ran out. The others run their timers and renew their leases, as nodes
    /// do, and no write of the actor's lands or is heard meanwhile. Says which it stalled, for `resume`.
    fn time_passes(&mut self, ms: u64, still: &[u64]) -> Result<Vec<u64>, String> {
        let mut paused = vec![];
        for node in still.iter().copied() {
            if self.up(node) && !self.stalled(node) {
                self.apply(Step::Pause(node))?;
                paused.push(node);
            }
        }
        let going: Vec<u64> = self
            .sim
            .world()
            .nodes()
            .iter()
            .filter(|view| !view.stalled())
            .map(|view| view.id())
            .collect();
        let held = self.writes_held();
        let ours = move |step: &Step| !matches!(step, Step::Apply(id) | Step::Deliver(id) if held.contains(id));
        self.sim
            .pass_where(ms, ours, &going, &mut self.hearing)
            .map_err(|failure| format!("{SIMULATOR}{}", failure.message))?;
        Ok(paused)
    }

    /// The lease of whoever the record names runs out: the stall the model's steal is, "a stall past a lease"
    /// (kernel.qnt), lasts one of the run's leases. A lease's record says it ends a lease after its last renewal, which
    /// came no later than the stall's start, so once a lease has passed, a claim reads it as ended.
    fn lease_runs_out(&mut self, still: &[u64]) -> Result<Vec<u64>, String> {
        let ms = self.sim.lease_ms();
        self.time_passes(ms, still)
    }

    fn resume(&mut self, paused: Vec<u64>) -> Result<(), String> {
        for node in paused {
            self.apply(Step::Resume(node))?;
        }
        Ok(())
    }

    /// Acquire (kernel.qnt `take_the_next_epoch`): the node loads the actor with no one asking, as a host does, and
    /// its claim goes through at the model's epoch.
    fn claim(&mut self, node: u64, epoch: i128) -> Result<(), String> {
        let from = self.hearing.events.len();
        let runtime = self.runtime.clone();
        self.apply(Step::Load(node, runtime))?;
        let actor = self.actor.clone();
        self.advance(node, "its claim at the model's epoch", |replay| {
            replay.heard_since(from, |event| {
                matches!(event, Event::RestoreBegan { node: on, actor: of, epoch: at }
                    if *on == node && *of == actor && i128::from(*at) == epoch)
            })
        })
    }

    /// The model's replaced holders: a node that holds an epoch past which the store has moved on.
    fn replaced(before: &State) -> Result<Vec<u64>, String> {
        let replaced = before
            .nodes
            .iter()
            .filter(|(_, memory)| memory.role != Role::Follower && memory.epoch < before.store_epoch);
        replaced.map(|(name, _)| node_number(name)).collect()
    }

    fn acquire(&mut self, node: u64, before: &State, after: &State) -> Result<(), String> {
        self.boot_if_down(node, before)?;
        let mut still = Self::replaced(before)?;
        // A record naming a node that holds nothing still names it while that node's lease lasts. It holds nothing,
        // so its standing still changes nothing the model holds.
        let named = self.named_by_the_record();
        if let Some(other) = named.filter(|other| *other != node) {
            still.push(other);
        }
        let paused = if named.is_some_and(|other| other != node) {
            self.lease_runs_out(&still)?
        } else {
            vec![]
        };
        self.claim(node, after.store_epoch)?;
        self.resume(paused)
    }

    fn steal(&mut self, node: u64, before: &State, after: &State) -> Result<(), String> {
        self.boot_if_down(node, before)?;
        let holder = before
            .nodes
            .iter()
            .find(|(_, memory)| memory.role != Role::Follower && memory.epoch == before.store_epoch);
        let (holder, _) = holder.ok_or_else(|| self.failed("a steal with no holder of the current epoch"))?;
        let mut still = Self::replaced(before)?;
        still.push(node_number(holder)?);
        let paused = self.lease_runs_out(&still)?;
        self.claim(node, after.store_epoch)?;
        self.resume(paused)
    }

    /// `stage` (kernel.qnt): the node's work goes on until it sends the part the model says it sent.
    fn stage(&mut self, node: u64, model_name: &str, after: &State, asked: Option<Vec<u8>>) -> Result<(), String> {
        let part = after
            .nodes
            .get(model_name)
            .and_then(|memory| memory.in_flight)
            .ok_or_else(|| self.failed(format!("the model's {model_name} sent no part")))?;
        self.advance(node, "the part the model sent", |replay| {
            replay.new_write(node).is_some()
        })?;
        let key = self.new_write(node).ok_or("no part")?;
        self.parts.insert(
            part,
            Part {
                node,
                key,
                asked,
                landed: None,
            },
        );
        Ok(())
    }

    fn request(&mut self, node: u64, model_name: &str, before: &State, frame: &Frame) -> Result<(), String> {
        let key = frame.key.as_deref().ok_or("a request with no key picked")?;
        let move_name = frame.move_name.as_deref().ok_or("a request with no move picked")?;
        if !MOVES.contains(&move_name) {
            return Err(self.failed(format!("the trace asks for {move_name}, a move the fixture has not")));
        }
        self.boot_if_down(node, before)?;
        let body = asked(key, move_name);
        let from = self.hearing.events.len();
        let actor = self.actor.clone();
        let transition = self.sim.world().transition();
        self.sim
            .send(node, &actor, &body, &mut self.hearing)
            .map_err(|failure| format!("{SIMULATOR}{}", failure.message))?;
        // A node's listener hands a request on at once once its start has ended (`boot_if_down`); a wait at the authorizer
        // would take the seed's steps, which no model step stands for.
        let took = self.sim.world().transition() - transition;
        if took > 1 {
            return Err(self.failed(format!(
                "node {node}'s authorizer held the request for {took} transitions"
            )));
        }
        let staged = frame.state.nodes.get(model_name).and_then(|memory| memory.in_flight);
        if staged.is_some() {
            self.stage(node, model_name, &frame.state, Some(body))
        } else {
            // A repeat (G-DEDUP): the first receipt, with nothing sent to the store.
            self.advance(node, "the repeat's answer", |replay| replay.answered_since(from, &body))
        }
    }

    /// StoreReceive (kernel.qnt): the store takes this part.
    fn land(&mut self, at: (i128, i128)) -> Result<(), String> {
        let part = self
            .parts
            .get(&at)
            .cloned()
            .ok_or_else(|| self.failed(format!("no part was sent at {at:?}")))?;
        let op = self
            .sim
            .pending_store_ops()
            .into_iter()
            .find(|op| op.kind == StoreKind::Put && op.key == part.key);
        let op = op.ok_or_else(|| self.failed(format!("the part at {at:?}, {}, is not on its way", part.key)))?;
        self.apply(Step::Apply(op.id))?;
        if let Some(sent) = self.parts.get_mut(&at) {
            sent.landed = Some(op.id);
        }
        Ok(())
    }

    /// Recheck (kernel.qnt): the node hears its part is stored, and its check at the reply lets the answer go.
    fn recheck(&mut self, node: u64, model_name: &str, before: &State) -> Result<(), String> {
        let at = before
            .nodes
            .get(model_name)
            .and_then(|memory| memory.in_flight)
            .ok_or_else(|| self.failed(format!("{model_name} rechecks with no part out")))?;
        let part = self
            .parts
            .get(&at)
            .cloned()
            .ok_or_else(|| self.failed(format!("no part was sent at {at:?}")))?;
        if part.node != node {
            return Err(self.failed(format!(
                "node {node} rechecks the part at {at:?}, which node {} sent",
                part.node
            )));
        }
        let id = part
            .landed
            .ok_or_else(|| self.failed(format!("the part at {at:?}, {}, has not landed", part.key)))?;
        let from = self.hearing.events.len();
        self.apply(Step::Deliver(id))?;
        self.parts.remove(&at);
        match part.asked {
            Some(body) => self.advance(node, "the commit's answer", |replay| replay.answered_since(from, &body)),
            None => self.settle(node),
        }
    }

    fn take(&mut self, before: &State, frame: &Frame) -> Result<(), String> {
        let model_name = frame.node.clone().unwrap_or_default();
        let node = || node_number(&model_name);
        match frame.action.as_str() {
            "init" => Ok(()),
            "acquire_lost_actor" => self.acquire(node()?, before, &frame.state),
            "steal" => self.steal(node()?, before, &frame.state),
            "recover" => {
                self.boot_if_down(node()?, before)?;
                self.stage(node()?, &model_name, &frame.state, None)
            }
            "request" => self.request(node()?, &model_name, before, frame),
            "store_receive_noting_late_writes" => self.land(frame.part.ok_or("a landing with no part picked")?),
            "recheck" => self.recheck(node()?, &model_name, before),
            // The process dies; its restart waits for the model's next step on it (`boot_if_down`).
            "crash" => self.apply(Step::Crash(node()?)),
            // Unload and load (protocol 4.2) keep the node's epoch in the model, where the host's eviction stores a
            // last snapshot and its reload claims the next epoch, so they have no one counterpart, and the traces
            // are made without them (traces/README.md).
            other => Err(self.failed(format!("{other}: no step of the cluster stands for it"))),
        }
    }

    /// The fence at the reply (S-LOG-02), past the trace's last state: each replaced holder whose commit the store
    /// took hears it stored and runs its check at the reply, which must let no answer go, as the model never rechecks
    /// a holder whose epoch the store has moved past (kernel.qnt `recheck`, G-RECHECK). Nothing after is held to the
    /// model: the holder finds it has lost the actor, which the model never tells it.
    fn the_fence_holds(&mut self, last: &State) -> Result<(), String> {
        for (at, part) in self.parts.clone() {
            let (Some(id), Some(body)) = (part.landed, part.asked) else {
                continue;
            };
            if at.0 >= last.store_epoch || !self.sim.enabled_steps().contains(&Step::Deliver(id)) {
                continue;
            }
            let from = self.hearing.events.len();
            self.apply(Step::Deliver(id))?;
            self.settle(part.node)?;
            if self.answered_since(from, &body) {
                return Err(format!(
                    "node {} answered its commit at {at:?} once it heard it stored, with the store at epoch {}",
                    part.node, last.store_epoch
                ));
            }
        }
        Ok(())
    }

    /// Every answer a client heard, and each key's first receipt, read before anything else the step is held to, so a
    /// move refused for any reason (`Refused { NeedsClaims }`, which only the shell carries on from, among them) or not
    /// answered is the failure named, not a log it left short (the lead and B, about 6:43 pm).
    fn heard(&self) -> Result<Heard, String> {
        // Every answer a client heard, as the key it asked under and the move it asked for; and each receipt under one
        // key: none after the first is a commit of its own, each after it is marked a repeat, and all name one position
        // (S-COMMIT-03).
        let mut heard = BTreeSet::new();
        let mut receipts: BTreeMap<String, u64> = BTreeMap::new();
        for event in &self.hearing.events {
            match event {
                Event::Answered { body, reply, .. } => {
                    let request = MoveRequest::from_bytes(body).map_err(|why| format!("a body reads as {why:?}"))?;
                    let reply = MoveReply::from_bytes(reply).map_err(|why| format!("a reply reads as {why:?}"))?;
                    let (position, repeat) = match reply {
                        MoveReply::Applied { position } => (position, false),
                        MoveReply::Replayed { position } => (position, true),
                        // A move that stopped before its key was looked up fails the run, as a try not answered does.
                        MoveReply::BeforeItsKey { why } => {
                            return Err(format!(
                                "{} under {} stopped before its key: {why:?}",
                                request.action.as_str(),
                                request.key
                            ));
                        }
                        MoveReply::Refused { .. } => {
                            return Err(format!(
                                "{} under {} was refused: {reply:?}",
                                request.action.as_str(),
                                request.key
                            ));
                        }
                    };
                    // A first heard may be a repeat's: its commit's own answer can have been held back by the fence.
                    match (receipts.get(&request.key), repeat) {
                        (None, _) => {
                            receipts.insert(request.key.clone(), position);
                        }
                        (Some(first), false) => {
                            return Err(format!(
                                "a second receipt under {} is a commit of its own at {position}, the first at {first}",
                                request.key
                            ));
                        }
                        (Some(first), true) if *first != position => {
                            return Err(format!(
                                "a repeat under {} names position {position}, its first receipt {first}",
                                request.key
                            ));
                        }
                        (Some(_), true) => {}
                    }
                    heard.insert((request.key.clone(), request.action.as_str().to_owned()));
                }
                Event::NotAnswered { body, error, .. } => {
                    return Err(format!(
                        "a client was told {error} for {:?}",
                        MoveRequest::from_bytes(body).ok().map(|r| r.key)
                    ));
                }
                _ => {}
            }
        }
        Ok((heard, receipts))
    }

    /// What the cluster shows, held to the model's state after the step.
    fn compare(&self, model: &State) -> Result<(), String> {
        let (heard, receipts) = self.heard()?;
        let world = self.sim.world();
        let epoch = world.owner_epoch(&self.actor).map_or(0, i128::from);
        if epoch != model.store_epoch {
            return Err(format!(
                "the owner record's epoch is {epoch}, the model's {}",
                model.store_epoch
            ));
        }
        // Each epoch's area: its files in the bucket, a snapshot or a change, in the order they were written.
        let files = world.stored_files(&self.actor);
        let mut areas: BTreeMap<i128, Vec<bool>> = BTreeMap::new();
        for file in &files {
            areas.entry(i128::from(file.epoch)).or_default().push(file.snapshot);
        }
        let modelled: BTreeMap<i128, Vec<bool>> = model
            .areas
            .iter()
            .filter(|(_, area)| !area.is_empty())
            .map(|(epoch, area)| {
                (
                    *epoch,
                    area.iter().map(|entry| matches!(entry, Entry::Snap(_))).collect(),
                )
            })
            .collect();
        if areas != modelled {
            return Err(format!(
                "the bucket's files by epoch (true for a snapshot) are {areas:?}, the model's areas {modelled:?}"
            ));
        }
        // Each node's hold, and a serving holder's log, which is its view with the commit it has sent and not yet
        // heard stored.
        let views = world.nodes();
        for (model_name, memory) in &model.nodes {
            let node = node_number(model_name)?;
            let view = views.iter().find(|view| view.id() == node);
            let holds = view.is_some_and(|view| view.actors().contains(&self.actor));
            if holds != (memory.role != Role::Follower) {
                return Err(format!(
                    "node {node} has a place for the actor: {holds}; the model's {model_name} is {:?}",
                    memory.role
                ));
            }
            if memory.role == Role::Follower {
                continue;
            }
            let held = self.held_epoch(node).map_or(0, i128::from);
            if held != memory.epoch {
                return Err(format!(
                    "node {node} holds epoch {held}, the model's {model_name} {}",
                    memory.epoch
                ));
            }
            if memory.role != Role::Holder || !memory.loaded {
                continue;
            }
            let Some(view) = view else { continue };
            let rows = view.rows(&self.actor, LOG_PREFIX)?.unwrap_or_default();
            let mut log = vec![];
            for (_, row) in &rows {
                let commit =
                    CommitRecord::from_row(row).map_err(|why| format!("node {node}: a log row reads as {why:?}"))?;
                let CommitKey::Caller(key) = &commit.key else {
                    return Err(format!("node {node}: a commit with no caller's key, {:?}", commit.key));
                };
                log.push((key.clone(), commit.action.as_str().to_owned()));
            }
            let mut expected: Vec<(String, String)> = memory.view.iter().map(key_and_move).collect();
            if let Some(Entry::Stored(commit)) = &memory.sending {
                expected.push(key_and_move(commit));
            }
            if log != expected {
                return Err(format!(
                    "node {node}'s log is {log:?}, the model's {model_name} {expected:?}"
                ));
            }
        }
        let answered: BTreeSet<(String, String)> = model
            .answers
            .iter()
            .map(|answer| (answer.commit.key.clone(), effect_name(&answer.asked)))
            .collect();
        if heard != answered {
            return Err(format!("clients heard {heard:?}, the model answered {answered:?}"));
        }
        // A receipt names where the model's log holds its key's commit, as the serving holder of the store's epoch has
        // it.
        let serving = model
            .nodes
            .values()
            .find(|memory| memory.role == Role::Holder && memory.loaded && memory.epoch == model.store_epoch);
        if let Some(memory) = serving {
            for (key, position) in &receipts {
                let at = memory.view.iter().position(|commit| commit.key == *key);
                if at.and_then(|at| u64::try_from(at).ok()) != Some(*position) {
                    return Err(format!(
                        "the receipt under {key} names position {position}, and the model's log holds it at {at:?}"
                    ));
                }
            }
        }
        Ok(())
    }
}

fn effect_name(effect: &Effect) -> String {
    match effect {
        Effect::Move(move_name) => move_name.clone(),
        Effect::Other(other) => format!("{other:?}"),
    }
}

fn key_and_move(commit: &Commit) -> (String, String) {
    (commit.key.clone(), effect_name(&commit.effect))
}

/// One trace replayed from its first state to its last, each step taken on the cluster and its state compared.
fn replay(seed: u64, trace: &str, text: &[u8]) -> Result<String, (String, String)> {
    let frames = frames(text).map_err(|why| (String::new(), format!("{trace}: {why}")))?;
    let options = Options {
        nodes: vec![1, 2],
        // The model's faults are its own steps (crash, steal, a part landing after its epoch moved on), taken where the
        // trace takes them; a seeded fault between them would leave its state (decision 189's row in fault-free.txt).
        faults: vec![],
        ..Options::default()
    };
    let mut hearing = Hearing::default();
    let sim = Sim::<ThingsMachine>::start(seed, options, &mut hearing)
        .map_err(|failure| (failure.trace, format!("{SIMULATOR}{}", failure.message)))?;
    let actor = actor_name(&name(RECORD), ID);
    let mut run = Replay {
        sim,
        hearing,
        runtime: Sim::<ThingsMachine>::runtime_actor(&actor),
        actor,
        parts: BTreeMap::new(),
        pick: Schedule::stream(seed, "mbt"),
    };
    let mut before = frames
        .first()
        .map(|frame| frame.state.clone())
        .ok_or_else(|| (String::new(), format!("{trace}: no states")))?;
    for (at, frame) in frames.iter().enumerate() {
        let from = run.hearing.events.len();
        let went = run.take(&before, frame).and_then(|()| run.compare(&frame.state));
        // A move the step sent that was refused or not answered is the failure named, wherever the step stopped.
        let went = went.map_err(|why| run.heard().err().unwrap_or(why));
        if let Err(why) = went {
            let heard: Vec<String> = run.hearing.events[from..]
                .iter()
                .map(|event| format!("{event:?}").chars().take(160).collect())
                .collect();
            return Err((
                run.sim.trace_hash(),
                format!(
                    "{trace}, state {at} ({} {:?}): {why}; heard in the step: [{}]",
                    frame.action,
                    frame.node,
                    heard.join("; ")
                ),
            ));
        }
        before = frame.state.clone();
    }
    if let Err(why) = run.the_fence_holds(&before) {
        return Err((run.sim.trace_hash(), format!("{trace}, past its last state: {why}")));
    }
    Ok(run.sim.trace_hash())
}

/// The traces, as `quint run --mbt` wrote them (traces/README.md).
const TRACES: [(&str, &[u8]); 13] = [
    ("random-1", include_bytes!("traces/random-1.itf.json")),
    ("random-2", include_bytes!("traces/random-2.itf.json")),
    ("random-3", include_bytes!("traces/random-3.itf.json")),
    ("random-4", include_bytes!("traces/random-4.itf.json")),
    ("random-5", include_bytes!("traces/random-5.itf.json")),
    ("random-6", include_bytes!("traces/random-6.itf.json")),
    ("random-7", include_bytes!("traces/random-7.itf.json")),
    ("random-8", include_bytes!("traces/random-8.itf.json")),
    (
        "witness_a_repeat_reaches_the_new_holder",
        include_bytes!("traces/witness_a_repeat_reaches_the_new_holder.itf.json"),
    ),
    (
        "witness_a_write_lands_after_replacement",
        include_bytes!("traces/witness_a_write_lands_after_replacement.itf.json"),
    ),
    (
        "witness_an_answer_outlives_a_takeover",
        include_bytes!("traces/witness_an_answer_outlives_a_takeover.itf.json"),
    ),
    (
        "witness_the_fence_holds_an_answer_back",
        include_bytes!("traces/witness_the_fence_holds_an_answer_back.itf.json"),
    ),
    (
        "witness_two_nodes_hold_at_once",
        include_bytes!("traces/witness_two_nodes_hold_at_once.itf.json"),
    ),
];

/// The scenario's name, as mod.rs registers it (the suite's guard lets mod.rs name this file only as its module and
/// its `run`), and as its failure names what broke.
const NAME: &str = "the_log_models_traces_replay_on_the_cluster";

/// What a failure the simulator's own judges found starts with: the trace check, the core's looks, a drive that
/// wedged. It is not this replay's comparison that broke, so a plant filed against it is not its catch.
const SIMULATOR: &str = "the simulator's own judge: ";

/// Every trace replayed, each on a cluster this seed starts. A run that fails names every trace that left the model:
/// first those its own comparison or driver found, as `<NAME> () broke: ...` (the form a storm invariant's break
/// takes, which the plant runner reads), and then those the simulator's own judges found.
pub fn run(seed: u64) -> Ending {
    let mut hashes = String::new();
    let mut failed = vec![];
    for (trace, text) in TRACES {
        let (hash, why) = match replay(seed, trace, text) {
            Ok(hash) => (hash, None),
            Err((hash, why)) => (hash, Some(why)),
        };
        hashes.push_str(&hash);
        failed.extend(why);
    }
    if failed.is_empty() {
        Ending::passed(hashes)
    } else {
        let (judges, own): (Vec<String>, Vec<String>) = failed.into_iter().partition(|why| why.contains(SIMULATOR));
        let mut said = vec![];
        if !own.is_empty() {
            said.push(format!("{NAME} () broke: {}", own.join(" | ")));
        }
        said.extend(judges);
        // One line, as a failed assertion is (`temper-v2 dst` reads the last line of stderr as what failed).
        Ending::failed(hashes, said.join(" | ").replace('\n', " "))
    }
}
