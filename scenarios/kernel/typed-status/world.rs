//! What the scenarios of typed status share (S-CLUSTER-07): one real app, written in Quint and read by the one loader,
//! real nodes running the one machine, and a shell that moves what the production API asks it to and nothing else. All
//! that is outside the production code here is what is outside v2 anyway: callers, and issuers, each a program with a
//! key of its own, and what a node's operator tells its program: its commit, its bucket's reach, and the apps it serves.
//!
//! On every transition each watched app's state is held to what the nodes themselves say. A shell hears what a real one
//! would, and that is all that ever wakes a wait.
use std::collections::{BTreeMap, BTreeSet};

use crate::Ending;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use temper_api::{Api, ApiAnswer, ApiRequest, Asking, NodeAsk, NodeHeard, Turn};
use temper_check::gate::{bundle_hash, verdict_on};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::MachineError;
use temper_kernel::commit::{MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::start::{Holding, StartStatus};
use temper_kernel::status::{AppServed, AppState, Durability, KernelCommit, NodeReport, reading_of};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld};
use temper_step::TransitionTable;

pub const NODES: [u64; 3] = [1, 2, 3];
/// The node that runs another release, as one does in a roll.
pub const ROLLED: u64 = 3;
/// How long a record's actor stays loaded with nothing to do.
pub const IDLE_MS: u64 = 5_000;
/// Past the longest lease a seed can draw, and past the idle time of anything loaded.
pub const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 6;
/// More turns than any exchange takes.
const MOST_TURNS: usize = 256;
/// How many transitions a run's last part takes under its faults.
pub const STEPS_UNDER_FAULTS: usize = 3_000;
/// How long a credential here stays good, in seconds: past the longest wait in a scenario.
const GOOD_FOR_S: u64 = 2 * 24 * 60 * 60;
/// What a note's reminder comes due after, as its timer declares.
pub const REMINDER_MS: u64 = 3_600_000;
/// Every word a state may be said in.
pub const STATE_WORDS: [&str; 5] = ["asleep", "starting", "serving", "ready", "failed"];

/// What the record this app serves is called, which is its set in a route.
pub const NOTE_SET: &str = "Note";

const NOTES_SPEC: &str = r#"
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Reminded
  type Row = { phase: Phase, says: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "remind_me", from: Statuses([Open]) },
    { name: "reminded", from: Statuses([Open]) },
  ]
  pure val timers: List[TimerDecl] = [
    { name: "reminder", fires: "reminded", when: WaitFor(seconds(3600)) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def remind_me_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def remind_me_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: t,
    follow: [ArmTimer({ timer: "reminder", input: DoReminded(Nothing) })],
  }
  pure def reminded_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def reminded_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Reminded }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "amend", "remind_me", "reminded"] }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// The app's whole spec, its marked part written by the real generator.
pub fn notes_bundle() -> String {
    generate_marked_part(NOTES_SPEC).expect("the notes spec is one the generator takes")
}

/// What a node makes machines from: the IR the one loader made of the notes spec, and its bundle's hash.
#[derive(Debug)]
pub struct Notes;
impl MoveTable for Notes {
    fn table() -> TransitionTable {
        let files = [BundleFile {
            path: "spec.qnt".to_owned(),
            text: notes_bundle(),
        }];
        let ceilings = Ceilings {
            destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
        };
        TransitionTable::new(load(&files, &ceilings).expect("the one loader takes the notes spec").ir)
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(notes_bundle().as_bytes()),
            control_position: 0,
        }
    }
}
/// The one machine a node runs, for a run of these scenarios: every platform log and every actor of an app.
pub type Node = MachineFrom<Notes>;

/// The commit this node's program was built from. The rolled node's differs.
pub fn commit_of(node: u64) -> KernelCommit {
    let digit = if node == ROLLED { "b" } else { "a" };
    KernelCommit::parse(&digit.repeat(40)).expect("forty hex digits name a commit")
}

/// What every node says of itself right now, told what its program serves.
pub fn reports_of(world: &SimWorld<'_>, served: &[AppServed]) -> Vec<NodeReport> {
    let nodes = world.nodes();
    nodes
        .iter()
        .map(|node| NodeReport {
            node: node.id(),
            commit: commit_of(node.id()),
            durability: Durability::OnOneMachine,
            actors: node.actor_reports(),
            apps: served.to_vec(),
        })
        .collect()
}

/// Why a script ended early: what it asserted, or what the simulator's own checks found.
#[derive(Debug)]
pub enum Stop {
    Said(String),
    Sim(Failure),
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
impl From<&str> for Stop {
    fn from(said: &str) -> Self {
        Self::Said(said.to_owned())
    }
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<MachineError> for Stop {
    fn from(error: MachineError) -> Self {
        Self::Said(format!("a form did not read: {}", error.0))
    }
}

/// What has run on any actor, or been stored by one, since counting began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub handlers: u64,
    pub commits: u64,
    pub restores: u64,
}

/// A wait a shell holds, and whether anything it heard can have moved what it reads.
#[derive(Debug)]
pub struct Held {
    waiting: Asking,
    woken: bool,
}

/// A shell's part of a run: it hears what a node would and holds what must hold on every transition.
#[derive(Default)]
pub struct Hearing {
    /// Replies to what a shell asked an actor.
    raw: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The waits it holds, each by the number it was given.
    held: BTreeMap<u64, Held>,
    next_held: u64,
    pub cost: Cost,
    /// What every app's actors' names start with, whose state is held on every transition.
    pub watched: Vec<String>,
    /// What the nodes' programs serve.
    pub served: Vec<AppServed>,
    /// Every state seen of a watched app.
    pub seen: BTreeSet<&'static str>,
    /// The seed's workload.
    pub work: Vec<Request>,
}

impl Hearing {
    fn tell_waits(&mut self, heard: &NodeHeard<'_>) {
        for held in self.held.values_mut() {
            held.woken |= held.waiting.moved_by(heard);
        }
    }

    /// Whether what this shell heard can have moved what this wait reads.
    pub fn woken(&self, wait: u64) -> bool {
        self.held.get(&wait).is_some_and(|held| held.woken)
    }

    /// What the state of the app under this prefix is held to: what no node says isn't said of it.
    fn hold_state(&mut self, prefix: &str, reports: &[NodeReport], world: &SimWorld<'_>) -> Result<(), String> {
        let reading = reading_of(prefix, reports);
        self.seen.insert(reading.state.word());
        let control = format!("{prefix}{CONTROL_ACTOR}");
        let nodes = world.nodes();
        let serves_ready = |actor: &str| {
            nodes
                .iter()
                .any(|node| node.ready(actor) && matches!(node.start_status(actor), StartStatus::Ready { .. }))
        };
        // Its owner's epoch names the one holder no later start has replaced.
        let holder_serves = reports.iter().flat_map(|report| &report.actors).any(|one| {
            one.actor.starts_with(prefix)
                && matches!(one.start, StartStatus::Ready { .. })
                && matches!(one.holding, Holding::Serving { epoch } if world.owner_epoch(&one.actor) == Some(epoch))
        });
        match reading.state {
            AppState::Asleep | AppState::Starting if holder_serves => Err(format!(
                "{prefix} reads {} and an actor of it is served by its current holder",
                reading.state.word()
            )),
            AppState::Ready if !serves_ready(&control) => {
                Err(format!("{prefix} reads ready and no node serves its control actor"))
            }
            AppState::Failed { why }
                if !nodes
                    .iter()
                    .any(|node| node.start_status(&control) == StartStatus::Failed { why }) =>
            {
                Err(format!("{prefix} reads failed for {why:?} and no node says so"))
            }
            AppState::Asleep | AppState::Starting | AppState::Serving | AppState::Ready | AppState::Failed { .. } => {
                Ok(())
            }
        }?;
        for holder in &reading.holders {
            if holder.commit != commit_of(holder.node) {
                return Err(format!("{prefix} names node {} under another's commit", holder.node));
            }
        }
        Ok(())
    }
}

impl Scenario for Hearing {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        self.work.pop()
    }

    fn heard(&mut self, event: &Event, _world: &SimWorld<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                self.raw.insert(body.clone(), reply.clone());
            }
            Event::Started { .. } => self.cost.handlers += 1,
            Event::Committing { made, actor, .. } if !made.is_empty() => {
                self.cost.commits += 1;
                self.tell_waits(&NodeHeard::Commit(actor));
            }
            Event::RestoreBegan { actor, .. } => {
                self.cost.restores += 1;
                self.tell_waits(&NodeHeard::Start(actor));
            }
            Event::Unloaded { actor, .. }
            | Event::HandedOff { actor, .. }
            | Event::StartEnded { actor, .. }
            | Event::StoreFailed { actor, .. } => self.tell_waits(&NodeHeard::Start(actor)),
            Event::Stopped { .. } | Event::NodeLost { .. } => self.tell_waits(&NodeHeard::NodeWent),
            _ => {}
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &SimWorld<'_>) -> Result<(), String> {
        let reports = reports_of(world, &self.served);
        for prefix in self.watched.clone() {
            self.hold_state(&prefix, &reports, world)?;
        }
        Ok(())
    }
}

/// How a request ended, as far as it goes on its own.
#[derive(Debug)]
pub enum Ended {
    Answered(ApiAnswer),
    /// What it says has not moved, so it waits, costing nothing, for a shell to hear something that may have moved it.
    /// This is the number the shell holds it by.
    Waiting(u64),
}

/// One run: a real cluster, and the shell that moves bytes through it.
pub struct World {
    pub sim: Sim<Node>,
    pub hearing: Hearing,
    api: Api,
    turns: Schedule,
    next_key: u64,
    /// The platform's issuer, as a cluster's first start recorded it.
    platform: Issuer,
}

impl World {
    /// A cluster's first start, which records the platform issuer the operator named and nothing else.
    fn start(seed: u64) -> Result<Self, Stop> {
        let mut hearing = Hearing::default();
        let options = Options {
            nodes: NODES.to_vec(),
            steps: STEPS_UNDER_FAULTS,
            idle_ms: IDLE_MS,
            ..Options::default()
        };
        let sim = Sim::<Node>::start(seed, options, &mut hearing)?;
        let mut keys = Schedule::stream(seed, "cluster-root-key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        let mut world = Self {
            sim,
            hearing,
            api: Api::new(KeyMaterial::from_bytes(bytes)),
            turns: Schedule::stream(seed, "typed-status"),
            next_key: 0,
            platform: Issuer::drawn(seed, "https://operator.example/"),
        };
        let recorded = PlatformRequest {
            key: world.key(),
            action: PlatformAction::RecordPlatformIssuer,
            input: vec![
                (
                    field::ISSUER.to_owned(),
                    Value::Text(world.platform.name.clone().into()),
                ),
                (field::KEYS.to_owned(), world.platform.keys_value()),
            ],
            principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
            verified_under: None,
        };
        let reply = world.ask_now(CLUSTER_LOG, &recorded.to_bytes()?)?;
        let reply = reply.ok_or("the cluster's first start got no answer from its platform log")?;
        match PlatformReply::from_bytes(&reply)? {
            PlatformReply::Applied { .. } => Ok(world),
            other => Err(format!("the cluster's first start did not record its issuer: {other:?}").into()),
        }
    }

    fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    pub fn now_ms(&self) -> u64 {
        self.sim.world().elapsed_ms()
    }

    pub fn up(&self) -> Vec<u64> {
        let world = self.sim.world();
        world.nodes().iter().map(NodeView::id).collect()
    }

    /// Asks one actor one thing, sent again as it was if time has to pass, and `None` if nothing ever answered.
    fn ask_now(&mut self, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Stop> {
        self.hearing.raw.remove(body);
        for _ in 0..ATTEMPTS {
            let up = self.up();
            if let Some(from) = up.get(self.turns.choose(up.len().max(1))).copied() {
                self.sim.send(from, actor, body, &mut self.hearing)?;
            }
            self.sim.drive(&mut self.hearing, |_| true, |_| false)?;
            if let Some(reply) = self.hearing.raw.remove(body) {
                return Ok(Some(reply));
            }
            self.sim.pass(LEASE_PASSED_MS, &up, &mut self.hearing)?;
            if let Some(reply) = self.hearing.raw.remove(body) {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    /// Moves a request on as far as it goes on its own. The install gate runs here as the program does, on the bytes it
    /// was given and nothing else, with no tools named.
    fn settle(&mut self, mut turn: Turn) -> Result<Ended, Stop> {
        for _ in 0..MOST_TURNS {
            let now_ms = self.now_ms();
            turn = match turn {
                Turn::Done(answer) => return Ok(Ended::Answered(answer)),
                Turn::Admit(asked) => {
                    let verdict = verdict_on(&asked.bundle, Vec::new());
                    self.api.admitted(asked, Some(&verdict), now_ms)
                }
                Turn::Ask(asking) => match asking.of_the_node() {
                    Some(NodeAsk::Reports) => {
                        let reports = reports_of(&self.sim.world(), &self.hearing.served);
                        self.api.reported(asking, &reports, now_ms)
                    }
                    Some(NodeAsk::Change) => {
                        let wait = self.hearing.next_held;
                        self.hearing.next_held += 1;
                        let held = Held {
                            waiting: asking,
                            woken: false,
                        };
                        self.hearing.held.insert(wait, held);
                        return Ok(Ended::Waiting(wait));
                    }
                    None => {
                        let reply = self.ask_now(&asking.actor, &asking.body)?;
                        self.api.heard(asking, reply.as_deref(), now_ms)
                    }
                },
            };
        }
        Err("an exchange was still going after more turns than any takes".into())
    }

    /// A request, as far as it goes on its own.
    pub fn request(&mut self, request: &ApiRequest) -> Result<Ended, Stop> {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.turns.choose(256)).unwrap_or(0);
        }
        let turn = self.api.begin(request, self.now_ms(), &Nonce(bytes));
        self.settle(turn)
    }

    /// A request that has its answer without waiting for anything to change.
    pub fn http(&mut self, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
        match self.request(request)? {
            Ended::Answered(answer) => Ok(answer),
            Ended::Waiting(_) => Err("a request went to wait, and nothing it asked for was a wait".into()),
        }
    }

    /// A shell has heard something that may have moved what this wait reads, so it reads again.
    pub fn wake(&mut self, wait: u64) -> Result<Ended, Stop> {
        let held = self.hearing.held.remove(&wait).ok_or("a shell holds no such wait")?;
        if !held.woken {
            return Err("a shell woke a wait it had heard nothing to wake".into());
        }
        let turn = self.api.changed(held.waiting, self.now_ms());
        self.settle(turn)
    }

    /// A POST under a key of its own, and this credential if it presents one.
    pub fn post(&mut self, path: &str, credential: Option<&str>, body: &str) -> ApiRequest {
        let key = self.key();
        let mut request = get(path, credential);
        request.method = "POST".to_owned();
        request
            .headers
            .push(("Idempotency-Key".to_owned(), format!("key-{key}")));
        request.body = body.as_bytes().to_vec();
        request
    }

    /// The platform's credential as an operator presents it.
    pub fn platform_credential(&self) -> String {
        self.platform_credential_for(GOOD_FOR_S)
    }

    /// The platform's credential, good for this many seconds.
    pub fn platform_credential_for(&self, good_for_s: u64) -> String {
        self.platform
            .signed("platform", "operator", self.now_ms() / 1_000 + good_for_s)
    }

    /// What the platform reads now of this path.
    pub fn read_as_platform(&mut self, path: &str) -> Result<Status, Stop> {
        let credential = self.platform_credential();
        let answer = self.http(&get(path, Some(&credential)))?;
        Status::of(&answer, path)
    }

    /// What the platform reads now of the whole cluster.
    pub fn status(&mut self) -> Result<Status, Stop> {
        self.read_as_platform("/status")
    }

    /// What the platform reads now of one app.
    pub fn app_status(&mut self, app: &App) -> Result<Status, Stop> {
        self.read_as_platform(&format!("/status/{}", app.id))
    }

    /// A tenant with a person who can sign in, as the platform makes one, and that person's credential.
    pub fn tenant_with_person(&mut self, seed: u64, called: &str) -> Result<(String, String), Stop> {
        let credential = self.platform_credential();
        let request = self.post("/tenants", Some(&credential), "{}");
        let answer = self.http(&request)?;
        goes(&answer, "a tenant, under the platform's credential")?;
        let tenant = said(&answer, "tenant").ok_or("a new tenant's answer names no tenant")?;
        let site = Issuer::drawn(seed, &format!("https://{called}.example/"));
        let body = format!(
            r#"{{"issuer":"{}","audience":"records","keys":[{}],"{}":true}}"#,
            site.name,
            site.key_json(),
            field::SIGNS_PEOPLE_IN
        );
        let request = self.post(&format!("/tenants/{tenant}/issuers"), Some(&credential), &body);
        goes(&self.http(&request)?, "a binding, under the platform's credential")?;
        let person = site.signed(
            "records",
            &format!("subject-{called}"),
            self.now_ms() / 1_000 + GOOD_FOR_S,
        );
        Ok((tenant, person))
    }

    /// An app this person makes.
    pub fn app_by(&mut self, tenant: &str, credential: &str, readable: &str) -> Result<App, Stop> {
        let request = self.post(
            "/apps",
            Some(credential),
            &format!(r#"{{"readable_name":"{readable}"}}"#),
        );
        let answer = self.http(&request)?;
        goes(&answer, &format!("the app {readable}"))?;
        let id = said(&answer, "app").ok_or("a new app's answer names no app")?;
        let prefix = format!("t{tenant:0>32}-a{id:0>32}-");
        self.hearing.watched.push(prefix.clone());
        Ok(App { id, prefix })
    }

    /// This person deploys the notes bundle on this app, the node's program is told of it, and it is the hash.
    pub fn deploy(&mut self, app: &App, credential: &str) -> Result<String, Stop> {
        let bundle = notes_bundle();
        let request = self.post(&format!("/apps/{}/bundles", app.id), Some(credential), &bundle);
        let answer = self.http(&request)?;
        goes(&answer, "a deploy of a bundle the gate admits")?;
        let hash = said(&answer, "bundle").ok_or("a deploy's answer names no bundle")?;
        self.hearing.served.push(AppServed {
            actors: app.prefix.clone(),
            serving: Notes::serving(),
        });
        Ok(hash)
    }

    /// This person writes a note of this app.
    pub fn write(&mut self, app: &App, credential: &str, note: &str) -> Result<(), Stop> {
        let path = format!("/apps/{}/tdata/{NOTE_SET}('{note}')/App.write", app.id);
        let request = self.post(&path, Some(credential), r#"{"says":"a note"}"#);
        goes(&self.http(&request)?, "a write of a note")
    }

    /// This person arms this note's reminder.
    pub fn remind(&mut self, app: &App, credential: &str, note: &str) -> Result<(), Stop> {
        let path = format!("/apps/{}/tdata/{NOTE_SET}('{note}')/App.remind_me", app.id);
        let request = self.post(&path, Some(credential), "{}");
        goes(&self.http(&request)?, "a note's reminder")
    }

    /// Time passes on every node, with nothing else asked of them.
    pub fn time_passes(&mut self, ms: u64) -> Result<(), Stop> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.hearing)?;
        Ok(())
    }

    /// Long enough that whatever nothing is asking of unloads.
    pub fn goes_idle(&mut self) -> Result<(), Stop> {
        self.time_passes(LEASE_PASSED_MS)
    }

    /// A node loads this actor, as a timer's wake does, with no caller: this one first, and if an owner record names
    /// another, each other in turn. It says which came to hold it, or to fail its start.
    pub fn loads(&mut self, first: u64, actor: &str) -> Result<u64, Stop> {
        let mut nodes = vec![first];
        nodes.extend(NODES.iter().copied().filter(|node| *node != first));
        for node in nodes {
            self.sim.apply(Step::Load(node, actor.to_owned()), &mut self.hearing)?;
            self.sim.drive(&mut self.hearing, |_| true, |_| false)?;
            let view = self.sim.world();
            let holder = view
                .nodes()
                .into_iter()
                .find(|one| one.ready(actor) || matches!(one.start_status(actor), StartStatus::Failed { .. }));
            if let Some(holder) = holder {
                return Ok(holder.id());
            }
        }
        Err(format!("no node would load {actor}").into())
    }

    /// A move a workload sends straight to a note's actor, as what comes through a route does.
    pub fn move_of(
        &mut self,
        app: &App,
        note: &str,
        action: &str,
        input: Vec<(String, Value)>,
    ) -> Result<Request, Stop> {
        let key = self.key();
        let asked = MoveRequest {
            action: Name::parse(action).map_err(|_| "a move in this app has a name")?,
            record: OpaqueId::new(note.to_owned()),
            input,
            principal: Principal::verified(CallerKind::Person, OpaqueId::new("workload".to_owned()), None),
            key: format!("work-{key}"),
            trace_context: vec![],
            platform_positions: vec![],
        };
        Ok(Request {
            actor: app.note_actor(note),
            body: asked.to_bytes()?,
        })
    }
}

/// A GET of this path, under this credential if it presents one.
pub fn get(path: &str, credential: Option<&str>) -> ApiRequest {
    let headers = credential
        .map(|credential| ("Authorization".to_owned(), format!("Bearer {credential}")))
        .into_iter()
        .collect();
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers,
        body: Vec::new(),
    }
}

/// An app, as its maker's answer named it.
#[derive(Clone, Debug)]
pub struct App {
    pub id: String,
    pub prefix: String,
}
impl App {
    pub fn control(&self) -> String {
        format!("{}{CONTROL_ACTOR}", self.prefix)
    }
    pub fn note_actor(&self, note: &str) -> String {
        format!("{}{NOTE_SET}-{note}", self.prefix)
    }
}

/// What a status's answer said, read as text: every scenario here reads what a caller is sent.
#[derive(Clone, Debug)]
pub struct Status {
    pub body: String,
}

impl Status {
    /// This answer as a status, which is a 200 with a version, or else what stops the script.
    pub fn of(answer: &ApiAnswer, what: &str) -> Result<Self, Stop> {
        let body = String::from_utf8_lossy(&answer.body).into_owned();
        if answer.status != 200 {
            return Err(format!("{what} was answered {} {body}", answer.status).into());
        }
        Ok(Self { body })
    }

    pub fn version(&self) -> Result<String, Stop> {
        text_after(&self.body, "version").ok_or_else(|| format!("a status with no version: {}", self.body).into())
    }

    /// What this whole status says of one app.
    pub fn app(&self, app: &App) -> Result<Self, Stop> {
        let opens = format!(r#"{{"app":"{}""#, app.id);
        let at = self
            .body
            .find(&opens)
            .ok_or_else(|| format!("the status lists no app {}: {}", app.id, self.body))?;
        let rest = &self.body[at..];
        // Up to the next app, or the last app's end, which is where the list of nodes follows the list of apps.
        let next = rest[1..].find(r#"{"app":""#).map(|next| next + 1);
        let last = rest.find(r#"}],"nodes":[{"node""#);
        let ends = next.or(last).unwrap_or(rest.len());
        Ok(Self {
            body: rest[..ends].to_owned(),
        })
    }

    /// The text said under this word, first in the body.
    pub fn says(&self, word: &str) -> Option<String> {
        text_after(&self.body, word)
    }

    /// The number said under this word, first in the body.
    pub fn says_number(&self, word: &str) -> Option<u64> {
        let needle = format!(r#""{word}":"#);
        let after = &self.body[self.body.find(&needle)? + needle.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        after[..digits].parse().ok()
    }

    /// That under this word it says exactly this, in its JSON form.
    pub fn holds(&self, word: &str, value: &str) -> bool {
        self.body.contains(&format!(r#""{word}":{value}"#))
    }

    /// What this state says, held to the closed list of words.
    pub fn state(&self) -> Result<String, Stop> {
        let state = self.says("state").ok_or_else(|| format!("no state in {}", self.body))?;
        if STATE_WORDS.contains(&state.as_str()) {
            Ok(state)
        } else {
            Err(format!("a state no type says: {state}").into())
        }
    }

    pub fn is_in_state(&self, wanted: &str, what: &str) -> Result<(), Stop> {
        let state = self.state()?;
        if state == wanted {
            Ok(())
        } else {
            Err(format!("{what} should read {wanted}, and reads {}", self.body).into())
        }
    }
}

fn text_after(body: &str, word: &str) -> Option<String> {
    let needle = format!(r#""{word}":""#);
    let after = &body[body.find(&needle)? + needle.len()..];
    Some(after[..after.find('"')?].to_owned())
}

/// The text an answer's JSON holds under this key.
pub fn said(answer: &ApiAnswer, key: &str) -> Option<String> {
    text_after(std::str::from_utf8(&answer.body).ok()?, key)
}

/// That this answer went through.
pub fn goes(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if answer.status == 200 {
        Ok(())
    } else {
        let body = String::from_utf8_lossy(&answer.body);
        Err(format!(
            "{what} should have gone through, and was answered {} {body}",
            answer.status
        )
        .into())
    }
}

/// That this answer is the typed refusal it should be.
pub fn refused_as(answer: &ApiAnswer, status: u16, code: &str, what: &str) -> Result<(), Stop> {
    if answer.status == status && said(answer, "code").as_deref() == Some(code) {
        Ok(())
    } else {
        let body = String::from_utf8_lossy(&answer.body);
        Err(format!(
            "{what} should be refused {status} {code}, and was answered {} {body}",
            answer.status
        )
        .into())
    }
}

/// A run of one script, as an ending.
pub fn ran(seed: u64, script: impl FnOnce(&mut World, u64) -> Result<(), Stop>) -> Ending {
    let mut world = match World::start(seed) {
        Ok(world) => world,
        Err(stop) => return ending_of(String::new(), stop),
    };
    let went = script(&mut world, seed);
    let trace = world.sim.trace_hash();
    match went {
        Ok(()) => Ending::passed(trace),
        Err(stop) => ending_of(trace, stop),
    }
}

fn ending_of(trace: String, stop: Stop) -> Ending {
    match stop {
        Stop::Said(said) => Ending::failed(trace, said),
        Stop::Sim(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0_u32, |total, byte| (total << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for at in 0..=chunk.len() {
            let index = (bits >> (18 - 6 * at)) & 63;
            out.push(char::from(LETTERS[usize::try_from(index).unwrap_or(0)]));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An issuer: a program outside v2, with a key of its own. v2 only ever verifies what this signs.
#[derive(Clone, Debug)]
pub struct Issuer {
    pub name: String,
    signing: SigningKey,
}

impl Issuer {
    /// An issuer by this name, with a key the seed draws for this name.
    pub fn drawn(seed: u64, called: &str) -> Self {
        let mut draws = Schedule::stream(seed, called);
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: called.to_owned(),
                    signing,
                };
            }
        }
    }

    fn point(&self) -> (String, String) {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        (hex(x), hex(y))
    }

    /// The one key it publishes, as a platform log holds a key.
    fn keys_value(&self) -> Value {
        let (x, y) = self.point();
        let text = |value: &str| Value::Text(value.into());
        let name = |word: &str| Name::parse(word).expect("a key's fields have names");
        Value::List(vec![Value::Record(
            BTreeMap::from([
                (name("kid"), text("k1")),
                (name("crv"), text("P-256")),
                (name("x"), text(&x)),
                (name("y"), text(&y)),
            ])
            .into(),
        )])
    }

    /// The one key it publishes, as a request says it.
    pub fn key_json(&self) -> String {
        let (x, y) = self.point();
        format!(r#"{{"kid":"k1","crv":"P-256","x":"{x}","y":"{y}"}}"#)
    }

    /// A credential: header, then claims, then signature, under its own key, good until this second.
    pub fn signed(&self, audience: &str, subject: &str, expires: u64) -> String {
        let header = r#"{"alg":"ES256","kid":"k1"}"#;
        let payload = format!(
            r#"{{"iss":"{}","aud":"{audience}","sub":"{subject}","exp":{expires}}}"#,
            self.name
        );
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}
