//! What this unit's scenarios share: one real app, written in Quint and read by the one loader, real nodes running the one
//! machine, the production API holding the IR its program would hold, and a shell that moves the bytes that API asks it to
//! and nothing else. A script's requests run one at a time, each actor their turns name asked through a node's door by the
//! scenarios' one client, which waits under the seed's faults as a real caller does, the holder deaths the seed draws
//! besides; and its last part runs under the seed's faults.
use crate::Ending;
use crate::client::{self, Ask, Asks, Way};
use crate::read_first_path::{Claims, Issuer, Marks, bind_body};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem;
use temper_api::{Api, ApiAnswer, ApiRequest, Asking, Turn};
use temper_check::gate::{bundle_hash, verdict_on};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::json::{Json, json_from_text};
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::chain::Link;
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveTable, Serving};
use temper_kernel::control::{CONTROL_ACTOR, ControlRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::CallEnded;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld};
use temper_step::TransitionTable;

/// Past the longest lease a seed can draw, and past the 20 s a caller's keepalive gives a silent peer.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its actor's holder has just died.
const REPLACED_ONE_IN: usize = 8;
/// How many of the workload's turns an ask waits under its faults before it counts as lost.
const MOST_TURNS_WAITING: usize = 100;
/// How many transitions a run's last part takes under its faults.
const STEPS_UNDER_FAULTS: usize = 3_000;
/// More asks than any request of these scripts takes.
const MOST_ASKS: usize = 512;

/// The app every run serves, before its marked part is written. Two record types, an index, a status as an input, and one
/// action no statement permits to a request. It states no rule, so the gate needs no solver to judge it.
const PARCELS_SPEC: &str = r#"
module parcel_record {
  import temper.* from "./temper"

  type ParcelId = Id
  type Phase = Open | Sent
  type Kind = Box | Crate
  type Row = { phase: Phase, label: str, kind: Kind, weight: int, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type MakeIn = { label: str, kind: Kind, weight: int }
  type SendIn = { note: str }

  pure val record: RecordDecl = { name: "Parcel", status: "phase" }
  pure val marks: List[Mark] = [Indexed("label")]
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "make", from: FirstMove },
    { name: "send", from: Statuses([Open]) },
    { name: "audit", from: Statuses([Open, Sent]) },
  ]

  pure def make_guard(i: MakeIn, c: Ctx): bool = true
  pure def make_apply(i: MakeIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, label: i.label, kind: i.kind, weight: i.weight, note: "" }, follow: [] }
  pure def send_guard(t: Row, i: SendIn, c: Ctx): bool = true
  pure def send_apply(t: Row, i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Sent, note: i.note }, follow: [] }
  pure def audit_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def audit_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: t, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module depot_record {
  import temper.* from "./temper"

  type DepotId = Id
  type Stage = | Running
  type Row = { stage: Stage }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Depot", status: "stage" }
  pure val moves: List[MoveDecl[Stage]] = [
    { name: "open_depot", from: FirstMove },
  ]

  pure def open_depot_guard(i: NoInput, c: Ctx): bool = true
  pure def open_depot_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { stage: Running }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module parcels {
  import temper.* from "./temper"
  import parcel_record as parcel_record
  import depot_record as depot_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Parcel", moves: ["make", "send"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Depot", moves: ["open_depot"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Parcel", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// A later version's text: the same app under another hash, which a pin can name and a proposal can bring.
const ANOTHER_VERSION: &str = "// a later version\n";

/// The app's whole spec, its marked part written by the real generator.
pub fn parcels_bundle() -> String {
    generate_marked_part(PARCELS_SPEC).expect("the parcels spec is one the generator takes")
}

/// The spec of another version of the app, with its marked part written, as a hash a pin may name.
pub fn another_version() -> String {
    format!("{ANOTHER_VERSION}{}", parcels_bundle())
}

/// The app, through the one loader.
fn parcels_app() -> App {
    let files = [BundleFile {
        path: "spec.qnt".to_owned(),
        text: parcels_bundle(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .expect("the one loader takes the parcels spec")
        .ir
}

/// What a node makes machines from: the IR the one loader made of the spec, and its bundle's hash.
#[derive(Debug)]
pub struct Parcels;
impl MoveTable for Parcels {
    fn table() -> TransitionTable {
        TransitionTable::new(parcels_app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(parcels_bundle().as_bytes()),
            control_position: 0,
        }
    }
}
/// The one machine a node runs here: every platform log and every actor of the app.
pub type Node = MachineFrom<Parcels>;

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

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these scenarios is a name")
}

/// What one answer may be, whatever the seed's faults did.
pub type Holds = Box<dyn Fn(&ApiAnswer) -> Result<(), String>>;

/// One request of a run's workload, with what its answer may be.
pub struct Work {
    pub request: ApiRequest,
    pub holds: Holds,
}

struct Out {
    holds: Holds,
    asking: Asking,
    sent: bool,
    tries: usize,
    waited: usize,
}

/// A shell's part of a run: it hears what the simulator says, moves its one request on, and holds what must hold.
pub struct Shell {
    api: Api,
    draws: Schedule,
    work: VecDeque<Work>,
    out: Option<Out>,
    broken: Option<String>,
    /// What no row of an actor whose name holds the first of these may hold, for as long as the run lasts.
    pub never_kept: Vec<(String, String)>,
    unread: BTreeSet<(u64, String)>,
    /// How many commits each actor's holders have made.
    commits: BTreeMap<String, usize>,
    clock_ms: u64,
}

impl Shell {
    fn new(seed: u64) -> Self {
        let mut keys = Schedule::stream(seed, "cluster-root-key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        let mut api = Api::new(KeyMaterial::from_bytes(bytes));
        let bundle = parcels_bundle();
        let verdict = verdict_on(bundle.as_bytes(), Vec::new());
        api.hold(&bundle_hash(bundle.as_bytes()), parcels_app(), Some(verdict));
        Self {
            api,
            draws: Schedule::stream(seed, "api-nonces"),
            work: VecDeque::new(),
            out: None,
            broken: None,
            never_kept: Vec::new(),
            unread: BTreeSet::new(),
            commits: BTreeMap::new(),
            clock_ms: 0,
        }
    }

    fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.draws.choose(256)).unwrap_or(0);
        }
        Nonce(bytes)
    }

    /// Moves a request on as far as it goes without an actor. The gate runs here as the program does, on the bytes it was
    /// given and nothing else, with no tools named.
    fn settled(&self, mut turn: Turn, now_ms: u64) -> Result<Asking, ApiAnswer> {
        loop {
            match turn {
                Turn::Ask(asking) => return Ok(asking),
                Turn::Done(answer) => return Err(answer),
                Turn::Admit(asked) => {
                    let verdict = verdict_on(&asked.bundle, Vec::new());
                    turn = self.api.admitted(asked, Some(&verdict), now_ms);
                }
            }
        }
    }

    /// The next of the run's requests goes out, or as far as it goes.
    fn open_next(&mut self) {
        while self.out.is_none() {
            let Some(next) = self.work.pop_front() else {
                return;
            };
            let now_ms = self.clock_ms;
            let nonce = self.nonce();
            let turn = self.api.begin(&next.request, now_ms, &nonce);
            match self.settled(turn, now_ms) {
                Ok(asking) => {
                    self.out = Some(Out {
                        holds: next.holds,
                        asking,
                        sent: false,
                        tries: 0,
                        waited: 0,
                    });
                }
                Err(answer) => self.judge(&next.holds, &answer),
            }
        }
    }

    fn judge(&mut self, holds: &Holds, answer: &ApiAnswer) {
        if let Err(said) = holds(answer) {
            self.broken.get_or_insert(said);
        }
    }

    /// What came back goes into the request, which asks again or ends.
    fn goes_on(&mut self, reply: Option<&[u8]>) {
        let Some(out) = self.out.take() else {
            return;
        };
        let turn = self.api.heard(out.asking, reply, self.clock_ms);
        match self.settled(turn, self.clock_ms) {
            Ok(asking) => {
                self.out = Some(Out {
                    holds: out.holds,
                    asking,
                    sent: false,
                    tries: 0,
                    waited: 0,
                });
            }
            Err(answer) => self.judge(&out.holds, &answer),
        }
    }

    fn no_reply(&mut self) {
        let Some(out) = &mut self.out else {
            return;
        };
        out.tries += 1;
        out.sent = false;
        out.waited = 0;
        if out.tries >= ATTEMPTS {
            self.goes_on(None);
        }
    }

    fn is_for_out(&self, actor: &str, body: &[u8]) -> bool {
        self.out
            .as_ref()
            .is_some_and(|out| out.sent && out.asking.actor == actor && out.asking.body == body)
    }
}

impl Scenario for Shell {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        if let Some(out) = &mut self.out
            && out.sent
        {
            out.waited += 1;
            if out.waited >= MOST_TURNS_WAITING {
                self.no_reply();
            }
        }
        self.open_next();
        let out = self.out.as_mut()?;
        if out.sent {
            return None;
        }
        out.sent = true;
        Some(Request {
            actor: out.asking.actor.clone(),
            body: out.asking.body.clone(),
        })
    }

    fn heard(&mut self, event: &Event, world: &SimWorld<'_>) -> Result<(), String> {
        self.clock_ms = world.elapsed_ms();
        match event {
            Event::Answered { actor, body, reply, .. } => {
                if self.is_for_out(actor, body) {
                    self.goes_on(Some(reply));
                }
            }
            Event::NotAnswered { actor, body, .. } => {
                if self.is_for_out(actor, body) {
                    self.no_reply();
                }
            }
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            Event::Committing { actor, made, .. } if made.iter().any(|key| key.starts_with(LOG_PREFIX)) => {
                *self.commits.entry(actor.clone()).or_default() += 1;
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if self.unread.contains(&(node.id(), actor.clone()))
                && let Some(rows) = node.rows(&actor, b"")?
            {
                self.unread.remove(&(node.id(), actor.clone()));
                for (part, held) in &self.never_kept {
                    let holds = |row: &[u8]| row.windows(held.len()).any(|bytes| bytes == held.as_bytes());
                    if actor.contains(part.as_str()) && rows.iter().any(|(_, row)| holds(row)) {
                        return Err(format!("{actor} holds {held}, which nothing may have kept"));
                    }
                }
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &SimWorld<'_>) -> Result<(), String> {
        self.clock_ms = world.elapsed_ms();
        self.broken.take().map_or(Ok(()), Err)
    }

    fn done(&self, _world: &SimWorld<'_>) -> bool {
        self.work.is_empty() && self.out.is_none()
    }
}

/// A cast everything here runs with: one app of one owner, a stranger in its tenant, and a person of another tenant.
#[derive(Clone, Debug)]
pub struct Cast {
    pub ann: String,
    pub cara: String,
    pub bea: String,
    pub app: String,
    pub hash: String,
}

impl Cast {
    pub fn path(&self, rest: &str) -> String {
        format!("/apps/{}{rest}", self.app)
    }
}

/// One run: a real cluster, and the shell that moves bytes through it.
pub struct World {
    pub sim: Sim<Node>,
    pub shell: Shell,
    turns: Schedule,
    next_key: u64,
    pub platform: Issuer,
}

fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// An issuer's published key as a platform log holds one.
fn keys_of(issuer: &Issuer) -> Result<Value, Stop> {
    let form = json_from_text(issuer.key_json().as_bytes(), DepthLeft::of(RECURSION))
        .map_err(|why| format!("an issuer's key is no JSON: {why:?}"))?;
    let Json::Object(fields) = form else {
        return Err("an issuer's key is no object".into());
    };
    let mut key = BTreeMap::new();
    for (word, value) in fields {
        let Json::Text(text) = value else {
            return Err("an issuer's key holds what is no text".into());
        };
        key.insert(name(&word), Value::Text(text.into()));
    }
    Ok(Value::List(vec![Value::Record(key.into())]))
}

impl World {
    /// A cluster's first start, which records the platform issuer the operator named and nothing else.
    fn start(seed: u64) -> Result<Self, Stop> {
        let mut shell = Shell::new(seed);
        let options = Options {
            steps: STEPS_UNDER_FAULTS,
            ..Options::default()
        };
        let sim = Sim::<Node>::start(seed, options, &mut shell)?;
        let platform = Issuer::drawn(seed, "https://operator.example/", 1);
        let mut world = Self {
            sim,
            shell,
            turns: Schedule::stream(seed, "api-and-install"),
            next_key: 0,
            platform,
        };
        let recorded = PlatformRequest {
            key: world.key(),
            action: PlatformAction::RecordPlatformIssuer,
            input: vec![
                (
                    field::ISSUER.to_owned(),
                    Value::Text(world.platform.name.clone().into()),
                ),
                (field::KEYS.to_owned(), keys_of(&world.platform)?),
            ],
            principal: the_platform(),
            verified_under: None,
        };
        let body = recorded
            .to_bytes()
            .map_err(|why| format!("a request's form: {}", why.0))?;
        let ended = world.ask(CLUSTER_LOG, &body)?;
        let Some((_, CallEnded::Replied(reply))) = ended.as_ref().and_then(Event::call_ended) else {
            return Err("the cluster's first start got no answer".into());
        };
        match PlatformReply::from_bytes(reply) {
            Ok(PlatformReply::Applied { .. }) => Ok(world),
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

    fn up(&self) -> Vec<u64> {
        let world = self.sim.world();
        world.nodes().iter().map(NodeView::id).collect()
    }

    /// A POST under a key of its own, and this credential if it presents one.
    pub fn post(&mut self, path: &str, credential: Option<&str>, body: &str) -> ApiRequest {
        let key = self.key();
        let mut headers = vec![("Idempotency-Key".to_owned(), format!("key-{key}"))];
        if let Some(credential) = credential {
            headers.push(("Authorization".to_owned(), format!("Bearer {credential}")));
        }
        ApiRequest {
            method: "POST".to_owned(),
            path: path.to_owned(),
            headers,
            body: body.as_bytes().to_vec(),
        }
    }

    /// A GET, under this credential if it presents one.
    pub fn get(&self, path: &str, credential: Option<&str>) -> ApiRequest {
        let headers = credential.map(|credential| ("Authorization".to_owned(), format!("Bearer {credential}")));
        ApiRequest {
            method: "GET".to_owned(),
            path: path.to_owned(),
            headers: headers.into_iter().collect(),
            body: Vec::new(),
        }
    }

    /// One ask of an actor, through a node's door as a node's shell asks it, by the scenarios' one client (decision
    /// 164 (h)), and how its last try ended, if anything was heard of it.
    fn ask(&mut self, actor: &str, body: &[u8]) -> Result<Option<Event>, Stop> {
        let ask = Ask {
            way: Way::Door,
            is: Asks::of(body),
            actor,
            body,
        };
        Ok(client::ask(&mut self.sim, &mut self.shell, ask)?.ended)
    }

    /// The API hears how this ask of the turn it made ended, as a node's shell tells it, at the time it ended: nothing
    /// heard may have run.
    fn heard(&mut self, asking: Asking) -> Result<Turn, Stop> {
        let ended = self.ask(&asking.actor, &asking.body)?;
        let ended = ended
            .as_ref()
            .and_then(Event::call_ended)
            .map_or(CallEnded::MayHaveRun, |(_, ended)| ended);
        Ok(self.shell.api.heard(asking, ended, self.now_ms()))
    }

    /// The node that holds this actor, whose copy of its log is the longest.
    fn holder(&self, actor: &str) -> Result<Option<u64>, Stop> {
        let world = self.sim.world();
        let mut best = None;
        for node in world.nodes() {
            if node.ready(actor) {
                let held = node
                    .rows(actor, LOG_PREFIX)
                    .map_err(Stop::Said)?
                    .map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    /// The holder dies, its lease runs out on the others, and it comes back.
    fn holder_dies(&mut self, actor: &str) -> Result<(), Stop> {
        let Some(holder) = self.holder(actor)? else {
            return Ok(());
        };
        let others: Vec<u64> = self.up().into_iter().filter(|node| *node != holder).collect();
        self.sim.apply(Step::Crash(holder), &mut self.shell)?;
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.shell)?;
        self.sim.apply(Step::Boot(holder), &mut self.shell)?;
        self.sim.drive(&mut self.shell, |_| true, |_| false)?;
        Ok(())
    }

    /// One request, to its answer, a holder dying as the seed likes.
    pub fn http(&mut self, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
        let nonce = self.shell.nonce();
        let now_ms = self.now_ms();
        let turn = self.shell.api.begin(request, now_ms, &nonce);
        self.run_out(turn)
    }

    /// Moves a request on until it is answered.
    pub fn run_out(&mut self, first: Turn) -> Result<ApiAnswer, Stop> {
        let mut turn = first;
        for _ in 0..MOST_ASKS {
            let now_ms = self.now_ms();
            let asking = match self.shell.settled(turn, now_ms) {
                Ok(asking) => asking,
                Err(answer) => return Ok(answer),
            };
            if self.turns.choose(REPLACED_ONE_IN) == 0 {
                self.holder_dies(&asking.actor)?;
            }
            turn = self.heard(asking)?;
        }
        Err("a request asked more than any takes".into())
    }

    /// What the API makes of a request up to its first ask or answer, for a script that plays the shell's part itself.
    pub fn turn_of(&mut self, request: &ApiRequest) -> Turn {
        let nonce = self.shell.nonce();
        let now_ms = self.now_ms();
        self.shell.api.begin(request, now_ms, &nonce)
    }

    /// Moves a request on until it asks the gate, and comes back with what it asks, or the answer it got instead.
    pub fn up_to_the_gate(&mut self, first: Turn) -> Result<Result<temper_api::Admitting, ApiAnswer>, Stop> {
        let mut turn = first;
        for _ in 0..MOST_ASKS {
            match turn {
                Turn::Admit(asked) => return Ok(Ok(asked)),
                Turn::Done(answer) => return Ok(Err(answer)),
                Turn::Ask(asking) => turn = self.heard(asking)?,
            }
        }
        Err("a request asked more than any takes".into())
    }

    pub fn api(&self) -> &Api {
        &self.shell.api
    }

    /// How many commits this app's actors have made in this run, as each holder's transaction said so.
    pub fn commits_of_app(&self, app: &str) -> usize {
        self.shell
            .commits
            .iter()
            .filter(|(actor, _)| actor.contains(app))
            .map(|(_, commits)| *commits)
            .sum()
    }

    /// A tenant with a person-signing issuer bound to it, and the name it answered with.
    fn tenant_with(&mut self, issuer: &Issuer) -> Result<String, Stop> {
        let now = self.now_ms();
        let credential = self.platform.signed(&Claims::of("platform", "operator", now));
        let request = self.post("/tenants", Some(&credential), "{}");
        let answer = self.http(&request)?;
        goes(&answer, "a tenant")?;
        let tenant = text_at(&answer, "tenant").ok_or("a new tenant's answer names none")?;
        let path = format!("/tenants/{tenant}/issuers");
        let body = bind_body(issuer, "records", Marks::PEOPLE);
        let request = self.post(&path, Some(&credential), &body);
        goes(&self.http(&request)?, "a binding")?;
        Ok(tenant)
    }

    /// A tenant the platform makes, as its answer says it, and the platform's credential to go on with.
    pub fn a_tenant(&mut self) -> Result<(ApiAnswer, String), Stop> {
        let now = self.now_ms();
        let credential = self.platform.signed(&Claims::of("platform", "operator", now));
        let request = self.post("/tenants", Some(&credential), "{}");
        Ok((self.http(&request)?, credential))
    }

    /// Each node's copy of this actor's log, once a read of it has gone through a node's door by the one client, as a
    /// caller reads a log: a log whose holder was killed, taking its copy with it, is loaded from the bucket by the node
    /// that answers, so a log the bucket keeps is never missing here (DST-FINDINGS 163). A control actor is read for its
    /// pointer, a platform log for its issuer, which neither may write.
    pub fn copies_of_log(&mut self, actor: &str) -> Result<Vec<Vec<Link>>, Stop> {
        let read = if actor.ends_with(CONTROL_ACTOR) {
            ControlRequest::Pointer
                .to_bytes()
                .map_err(|why| format!("a control request has no form: {why:?}"))?
        } else {
            let touch = PlatformRequest {
                key: 0,
                action: PlatformAction::ReadPlatformIssuer,
                input: vec![],
                principal: the_platform(),
                verified_under: None,
            };
            touch.to_bytes().map_err(|why| format!("a request's form: {}", why.0))?
        };
        self.ask(actor, &read)?;
        self.copies_held(actor)
    }

    /// Each node's copy of this actor's log as it holds it now, as it stores its rows and as a tool walks them: a killed
    /// holder's copy is not among them.
    pub fn copies_held(&self, actor: &str) -> Result<Vec<Vec<Link>>, Stop> {
        let world = self.sim.world();
        let mut copies = Vec::new();
        for node in world.nodes() {
            let Some(rows) = node.rows(actor, LOG_PREFIX).map_err(Stop::Said)? else {
                continue;
            };
            let mut links = Vec::new();
            for (_, row) in &rows {
                let commit = CommitRecord::from_row(row).map_err(|why| format!("a row does not read: {why:?}"))?;
                links.push(Link {
                    position: commit.position,
                    previous: commit.previous_hash,
                    sealed: row.clone(),
                });
            }
            copies.push(links);
        }
        Ok(copies)
    }

    /// Two tenants, an app in the first under no bundle yet, and who the scripts act as.
    pub fn cast(&mut self, seed: u64) -> Result<Cast, Stop> {
        let site = Issuer::drawn(seed, "https://a.example/site", 1);
        let other = Issuer::drawn(seed, "https://b.example/site", 1);
        self.tenant_with(&site)?;
        self.tenant_with(&other)?;
        let now = self.now_ms();
        let ann = site.signed(&Claims::of("records", "subject-ann", now));
        let cara = site.signed(&Claims::of("records", "subject-cara", now));
        let bea = other.signed(&Claims::of("records", "subject-bea", now));
        let request = self.post("/apps", Some(&ann), r#"{"readable_name":"parcels"}"#);
        let answer = self.http(&request)?;
        goes(&answer, "the app")?;
        let app = text_at(&answer, "app").ok_or("a new app's answer names none")?;
        Ok(Cast {
            ann,
            cara,
            bea,
            app,
            hash: bundle_hash(parcels_bundle().as_bytes()),
        })
    }

    /// The owner deploys the app's bundle.
    pub fn deploy(&mut self, cast: &Cast) -> Result<(), Stop> {
        let bundles = cast.path("/bundles");
        let request = self.post(&bundles, Some(&cast.ann), &parcels_bundle());
        goes(&self.http(&request)?, "the owner's deploy")
    }

    /// The rest of the run, under the seed's faults, then with them over and whatever is still out answered.
    pub fn under_faults(&mut self, work: Vec<Work>) -> Result<(), Stop> {
        self.shell.work = work.into();
        self.sim.run(&mut self.shell)?;
        self.sim.quiet(&mut self.shell)?;
        // What is left goes one at a time by the one client, out of the workload's reach: the client's waits run the
        // schedule, which would otherwise hand the workload's next request out, and a request it took up then would
        // still be out, and never judged, when this ends.
        let rest = mem::take(&mut self.shell.work);
        if let Some(out) = self.shell.out.take() {
            let turn = self.heard(out.asking)?;
            let answer = self.run_out(turn)?;
            self.shell.judge(&out.holds, &answer);
        }
        for next in rest {
            let answer = self.http(&next.request)?;
            self.shell.judge(&next.holds, &answer);
        }
        self.shell.broken.take().map_or(Ok(()), |said| Err(Stop::Said(said)))
    }
}

/// A run of one script, as an ending.
pub fn ran(seed: u64, script: impl FnOnce(&mut World) -> Result<(), Stop>) -> Ending {
    let mut world = match World::start(seed) {
        Ok(world) => world,
        Err(stop) => return ending_of(String::new(), stop),
    };
    let went = script(&mut world);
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

/// The JSON of an answer's body, if it holds one.
pub fn json_of(answer: &ApiAnswer) -> Option<Json> {
    json_from_text(&answer.body, DepthLeft::of(RECURSION)).ok()
}

/// The field of a JSON object.
pub fn at<'a>(json: &'a Json, key: &str) -> Option<&'a Json> {
    match json {
        Json::Object(fields) => fields.iter().find(|(held, _)| held == key).map(|(_, value)| value),
        _ => None,
    }
}

/// The text an answer's JSON holds under this key.
pub fn text_at(answer: &ApiAnswer, key: &str) -> Option<String> {
    match at(&json_of(answer)?, key)? {
        Json::Text(text) => Some(text.clone()),
        _ => None,
    }
}

/// The value of a header an answer holds.
pub fn header<'a>(answer: &'a ApiAnswer, name: &str) -> Option<&'a str> {
    answer
        .headers
        .iter()
        .find(|(held, _)| held.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

pub fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// That this went through.
pub fn goes(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if (200..300).contains(&answer.status) {
        return Ok(());
    }
    Err(format!("{what} should have gone through, and got {}", shown(answer)).into())
}

/// That this was refused with this typed reason, naming this.
pub fn refused_naming(answer: &ApiAnswer, code: &str, names: &str, what: &str) -> Result<(), Stop> {
    let refused = (400..600).contains(&answer.status);
    let coded = text_at(answer, "code").as_deref() == Some(code);
    let named = text_at(answer, "names").as_deref() == Some(names);
    if refused && coded && named {
        return Ok(());
    }
    Err(format!(
        "{what} should have been refused as {code} naming {names}, and got {}",
        shown(answer)
    )
    .into())
}

/// That this was refused with this typed reason.
pub fn refused(answer: &ApiAnswer, code: &str, what: &str) -> Result<(), Stop> {
    if (400..600).contains(&answer.status) && text_at(answer, "code").as_deref() == Some(code) {
        return Ok(());
    }
    Err(format!("{what} should have been refused as {code}, and got {}", shown(answer)).into())
}

/// That this answer names the bundle it was served under.
pub fn names_bundle(answer: &ApiAnswer, hash: &str, what: &str) -> Result<(), Stop> {
    if header(answer, "x-temper-bundle") == Some(hash) {
        return Ok(());
    }
    Err(format!("{what} should name the bundle {hash}, and has {:?}", answer.headers).into())
}

/// What may answer a request under faults: its code, or that nothing could say.
pub fn this_or_an_outage(code: &'static str) -> Holds {
    Box::new(move |answer| {
        let said = text_at(answer, "code");
        if said.as_deref() == Some(code) || said.as_deref() == Some("unavailable") {
            return Ok(());
        }
        Err(format!(
            "under faults this should be {code} or an outage, and got {}",
            shown(answer)
        ))
    })
}

/// A workload of what must never go through, and what must be right whenever it answers, for any script's last part.
pub fn work_under_faults(world: &mut World, cast: &Cast, moves: u64) -> Vec<Work> {
    let mut work = Vec::new();
    let metadata = cast.path("/$metadata");
    let namespace = format!("Namespace=\"{}\"", cast.app);
    for made in 0..moves {
        work.push(Work {
            request: world.get(&metadata, Some(&cast.ann)),
            holds: {
                let namespace = namespace.clone();
                Box::new(move |answer| {
                    let is_it = answer.status == 200 && String::from_utf8_lossy(&answer.body).contains(&namespace);
                    let outage = text_at(answer, "code").as_deref() == Some("unavailable");
                    if is_it || outage {
                        return Ok(());
                    }
                    Err(format!("$metadata under faults: {}", shown(answer)))
                })
            },
        });
        let outside = cast.path(&format!("/tdata/Parcel('f{made}')/App.make?await_integration=true"));
        work.push(Work {
            request: world.post(&outside, Some(&cast.ann), "{}"),
            holds: this_or_an_outage("unknown_query_option"),
        });
        let path = cast.path(&format!("/tdata/Parcel('f{made}')/App.make"));
        let body = format!(r#"{{"label":"f{made}","kind":"Crate","weight":{made}}}"#);
        let request = world.post(&path, Some(&cast.ann), &body);
        work.push(Work {
            request,
            holds: Box::new(|answer| {
                let goes = answer.status == 200;
                let says = text_at(answer, "code");
                let outage = matches!(says.as_deref(), Some("unavailable" | "unknown"));
                if goes || outage {
                    return Ok(());
                }
                Err(format!("a move under faults: {}", shown(answer)))
            }),
        });
    }
    work
}
