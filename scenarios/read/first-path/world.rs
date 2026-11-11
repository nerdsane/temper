//! What the scenarios of the first path share: one real app, written in Quint and read by the one loader, real
//! nodes running the one machine, and a shell that moves the bytes the production API asks it to and nothing else.
//! All that is outside the production code here is what is outside v2 anyway: callers, and issuers, each a program
//! with a key of its own.
//!
//! An exchange is one HTTP request from arrival to answer. A request a script makes alone asks each actor its turns name
//! through a node's door by the scenarios' one client, which waits under the seed's faults as a real caller does, the
//! holder deaths the seed draws besides. Any number can be out at once, each at its own ask, so two that race reach the
//! same actors in the order the seed picks: those run with no fault but the holder deaths, and a script's last part
//! runs under the seed's faults.
use crate::Ending;
use crate::client::{self, Ask, Asks, Way};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem;
use temper_api::{Api, ApiAnswer, ApiRequest, Asking, Turn};
use temper_check::gate::{bundle_hash, verdict_on};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::{CommitRecord, MachineFrom, MoveTable, Serving};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::CallEnded;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, field};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::{MachineError, Row};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld};
use temper_step::TransitionTable;

/// Past the longest lease a seed can draw, and past the 20 s a caller's keepalive gives a silent peer.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its actor's holder has just died.
const REPLACED_ONE_IN: usize = 8;
/// More turns than any exchange takes.
const MOST_ROUNDS: usize = 256;
/// How many of a run's exchanges are out at once under its faults.
const MOST_OUT: usize = 4;
/// How many of the workload's turns an ask waits under its faults before it counts as lost: a node's death can take
/// a call and say nothing.
const MOST_TURNS_WAITING: usize = 100;
/// How long a credential here stays good, in seconds.
const GOOD_FOR_S: u64 = 3_600;
/// How long ago an expired one stopped being good, in seconds.
const EXPIRED_S_AGO: u64 = 5;
/// How many transitions a run's last part takes under its faults.
const STEPS_UNDER_FAULTS: usize = 3_000;

/// What every refusal of a credential's own worth says, which a good credential never hears.
const VERDICTS_ON_A_CREDENTIAL: [&str; 4] = ["bad_signature", "expired", "revoked", "unknown_issuer"];

/// What the record this app serves is called, which is its set in a route.
pub const NOTE_SET: &str = "Note";

/// The app every run serves, before its marked part is written. It states no rule, so the install gate needs no
/// solver to judge it, and a note's text is what no answer may hold.
const NOTES_SPEC: &str = r#"
module note_record {
  import temper.* from "./temper"

  type NoteId = Id
  type Phase = Open | Closed
  type Row = { phase: Phase, says: str }
  type Msg = NoMsgs
  type Ask = NoAsks
  type WriteIn = { says: str }

  pure val record: RecordDecl = { name: "Note", status: "phase" }
  pure val moves: List[MoveDecl[Phase]] = [
    { name: "write", from: FirstMove },
    { name: "amend", from: Statuses([Open]) },
    { name: "close", from: Statuses([Open]) },
  ]

  pure def write_guard(i: WriteIn, c: Ctx): bool = true
  pure def write_apply(i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { phase: Open, says: i.says }, follow: [] }
  pure def amend_guard(t: Row, i: WriteIn, c: Ctx): bool = true
  pure def amend_apply(t: Row, i: WriteIn, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, says: i.says }, follow: [] }
  pure def close_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def close_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, phase: Closed }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module notes {
  import temper.* from "./temper"
  import note_record as note_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Note", moves: ["write", "amend", "close"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Note", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

/// The app's whole spec, its marked part written by the real generator.
pub fn notes_bundle() -> String {
    generate_marked_part(NOTES_SPEC).expect("the notes spec is one the generator takes")
}

/// The app, through the one loader.
fn notes_table() -> TransitionTable {
    let files = [BundleFile {
        path: "spec.qnt".to_owned(),
        text: notes_bundle(),
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    TransitionTable::new(load(&files, &ceilings).expect("the one loader takes the notes spec").ir)
}

/// What a node makes machines from: the IR the one loader made of the notes spec, and its bundle's hash.
#[derive(Debug)]
pub struct Notes;
impl MoveTable for Notes {
    fn table() -> TransitionTable {
        notes_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(notes_bundle().as_bytes()),
            control_position: 0,
        }
    }
}
/// The one machine a node runs, for a run of these scenarios: every platform log and every actor of the app.
pub type Node = MachineFrom<Notes>;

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

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in these scenarios is a name")
}

/// What one answer may be, whatever the seed's faults did.
#[derive(Clone, Debug)]
pub enum Expect {
    /// A script says what it makes of this one.
    Anything,
    /// Its credential is good, so an outage is no verdict on it.
    GoodCredential,
    /// It never goes through. An outage may answer it too, with its own code.
    NeverGoes,
    /// One tenant's binding of one pair: only one tenant ever hears yes for that pair.
    OneTenantBinds { pair: String, tenant: String },
}

/// One request of a run's workload, with what its answer may be.
#[derive(Clone, Debug)]
pub struct Work {
    pub request: ApiRequest,
    pub expect: Expect,
}

enum At {
    Asking { asking: Asking, out: bool },
    Over(ApiAnswer),
    Abandoned,
}

struct Exchange {
    expect: Expect,
    at: At,
    tries: usize,
    /// How many of the workload's turns its ask has been out for.
    waited: usize,
    /// When on the run's clock its ask last went out.
    sent_ms: u64,
}

/// A shell's part of a run: it hears what the simulator says, moves each exchange on, and holds what must hold.
pub struct Shell {
    api: Api,
    draws: Schedule,
    out: Vec<Exchange>,
    work: VecDeque<Work>,
    unread: BTreeSet<(u64, String)>,
    /// What a transition's event found broken, for the next hook that can say so.
    broken: Option<String>,
    /// What no row of any log and no answer may ever hold.
    pub never_kept: Vec<String>,
    /// What no answer may hold, which a record does.
    pub never_answered: Vec<String>,
    /// What only this actor's rows may hold.
    pub kept_only_by: Vec<(String, String)>,
    /// Who holds each binding, whichever log's rows said so first.
    bound: BTreeMap<OpaqueId, String>,
    /// Which tenant heard yes for each pair.
    told_bound: BTreeMap<String, String>,
    /// How many commits were held to all that.
    pub commits_read: u64,
    /// The time as of the last transition, for what hears of none.
    clock_ms: u64,
}

impl Shell {
    fn new(seed: u64) -> Self {
        let mut keys = Schedule::stream(seed, "cluster-root-key");
        let mut bytes = [0; 32];
        for byte in &mut bytes {
            *byte = u8::try_from(keys.choose(256)).unwrap_or(0);
        }
        Self {
            api: Api::new(KeyMaterial::from_bytes(bytes)),
            draws: Schedule::stream(seed, "first-path-nonces"),
            out: Vec::new(),
            work: VecDeque::new(),
            unread: BTreeSet::new(),
            broken: None,
            never_kept: Vec::new(),
            never_answered: Vec::new(),
            kept_only_by: Vec::new(),
            bound: BTreeMap::new(),
            told_bound: BTreeMap::new(),
            commits_read: 0,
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

    /// A request arrives, and goes as far as it goes without an actor.
    fn open(&mut self, request: &ApiRequest, expect: Expect, now_ms: u64) -> Result<usize, String> {
        let nonce = self.nonce();
        let turn = self.api.begin(request, now_ms, &nonce);
        self.out.push(Exchange {
            expect,
            at: At::Abandoned,
            tries: 0,
            waited: 0,
            sent_ms: 0,
        });
        let index = self.out.len() - 1;
        self.settle(index, turn, now_ms)?;
        Ok(index)
    }

    /// Moves one exchange on as far as it goes without an actor. The install gate runs here as the program does, on
    /// the bytes it was given and nothing else, with no tools named.
    fn settle(&mut self, index: usize, mut turn: Turn, now_ms: u64) -> Result<(), String> {
        loop {
            match turn {
                Turn::Ask(asking) => {
                    self.out[index].at = At::Asking { asking, out: false };
                    return Ok(());
                }
                Turn::Admit(asked) => {
                    let verdict = verdict_on(&asked.bundle, Vec::new());
                    turn = self.api.admitted(asked, Some(&verdict), now_ms);
                }
                Turn::Done(answer) => {
                    self.judge(index, &answer)?;
                    self.out[index].at = At::Over(answer);
                    return Ok(());
                }
            }
        }
    }

    /// What any answer is held to, and this one by what its request said it may be.
    fn judge(&mut self, index: usize, answer: &ApiAnswer) -> Result<(), String> {
        let shown = String::from_utf8_lossy(&answer.body).into_owned();
        for held in self.never_kept.iter().chain(&self.never_answered) {
            if shown.contains(held.as_str()) {
                return Err(format!("an answer holds {held}: {shown}"));
            }
        }
        match &self.out[index].expect {
            Expect::Anything => {}
            Expect::GoodCredential => {
                if VERDICTS_ON_A_CREDENTIAL
                    .iter()
                    .any(|code| code_of(answer).as_deref() == Some(*code))
                {
                    return Err(format!("a good credential was told {shown}"));
                }
            }
            Expect::NeverGoes => {
                if goes_through(answer) {
                    return Err(format!("what must never go through was answered {shown}"));
                }
            }
            Expect::OneTenantBinds { pair, tenant } => {
                if goes_through(answer) {
                    let first = self.told_bound.entry(pair.clone()).or_insert_with(|| tenant.clone());
                    if first != tenant {
                        return Err(format!("{pair} was answered bound in {first} and in {tenant}"));
                    }
                }
            }
        }
        Ok(())
    }

    fn waiting_on(&self, actor: &str, body: &[u8]) -> Option<usize> {
        self.out.iter().position(
            |exchange| matches!(&exchange.at, At::Asking { asking, out: true } if asking.actor == actor && asking.body == body),
        )
    }

    fn reply_came(&mut self, actor: &str, body: &[u8], reply: Option<&[u8]>, now_ms: u64) -> Result<(), String> {
        let Some(index) = self.waiting_on(actor, body) else {
            return Ok(());
        };
        if let At::Asking { asking, .. } = mem::replace(&mut self.out[index].at, At::Abandoned) {
            let turn = self.api.heard(asking, reply, now_ms);
            self.settle(index, turn, now_ms)?;
        }
        Ok(())
    }

    /// An ask came to nothing: it goes again as it was, until it has gone too often, and then the API hears how it ended.
    fn no_reply(&mut self, index: usize, ended: CallEnded<'_>, now_ms: u64) -> Result<(), String> {
        self.out[index].tries += 1;
        if self.out[index].tries < ATTEMPTS {
            if let At::Asking { out, .. } = &mut self.out[index].at {
                *out = false;
            }
            return Ok(());
        }
        if let At::Asking { asking, .. } = mem::replace(&mut self.out[index].at, At::Abandoned) {
            let turn = self.api.heard(asking, ended, now_ms);
            self.settle(index, turn, now_ms)?;
        }
        Ok(())
    }

    fn ready(&self) -> Vec<usize> {
        let at_rest = |(index, exchange): (usize, &Exchange)| {
            matches!(exchange.at, At::Asking { out: false, .. }).then_some(index)
        };
        self.out.iter().enumerate().filter_map(at_rest).collect()
    }

    fn still_out(&self) -> Vec<usize> {
        let waiting = |(index, exchange): (usize, &Exchange)| {
            matches!(exchange.at, At::Asking { out: true, .. }).then_some(index)
        };
        self.out.iter().enumerate().filter_map(waiting).collect()
    }

    /// Sends this ask, as far as this shell knows: it is out from here on.
    fn going(&mut self, index: usize) -> Option<(String, Vec<u8>)> {
        let clock_ms = self.clock_ms;
        let exchange = &mut self.out[index];
        if let At::Asking { asking, out } = &mut exchange.at {
            *out = true;
            exchange.sent_ms = clock_ms;
            return Some((asking.actor.clone(), asking.body.clone()));
        }
        None
    }

    fn answered(&self, index: usize) -> Option<&ApiAnswer> {
        match &self.out[index].at {
            At::Over(answer) => Some(answer),
            At::Asking { .. } | At::Abandoned => None,
        }
    }

    /// This exchange's next ask is of an actor of this name, and has not gone.
    fn about_to_ask(&self, index: usize, actor: &str) -> bool {
        matches!(&self.out[index].at, At::Asking { asking, out: false } if asking.actor.contains(actor))
    }

    fn is_going(&self, index: usize) -> bool {
        matches!(self.out[index].at, At::Asking { .. })
    }

    /// What every row of an actor is held to, and every commit of its log.
    fn hold(&mut self, actor: &str, rows: &[Row]) -> Result<(), String> {
        let holds = |row: &[u8], held: &str| row.windows(held.len()).any(|bytes| bytes == held.as_bytes());
        for (key, row) in rows {
            let at = String::from_utf8_lossy(key);
            if let Some(held) = self.never_kept.iter().find(|held| holds(row, held.as_str())) {
                return Err(format!("{actor}: the row under {at} holds {held}"));
            }
            if let Some((held, owner)) = self
                .kept_only_by
                .iter()
                .find(|(held, owner)| owner != actor && holds(row, held.as_str()))
            {
                return Err(format!(
                    "{actor}: the row under {at} holds {held}, which only {owner} may"
                ));
            }
            if key.starts_with(LOG_PREFIX) {
                let commit = CommitRecord::from_row(row)
                    .map_err(|error| format!("{actor}: a row of its log does not read: {}", error.0))?;
                self.commits_read += 1;
                self.hold_commit(actor, &commit)?;
            }
        }
        Ok(())
    }

    fn hold_commit(&mut self, actor: &str, commit: &CommitRecord) -> Result<(), String> {
        let here = format!("{actor}, {} at position {}", commit.action.as_str(), commit.position);
        let kind = commit.principal.kind();
        match commit.action.as_str() {
            "record_platform_issuer" | "create_tenant" | "claim_pair" | "bind_issuer" => {
                if kind != CallerKind::Platform {
                    return Err(format!("{here}: the platform's own move ran as {:?}", commit.principal));
                }
            }
            "create_app" => hold_first_owner(&here, commit)?,
            _ => {}
        }
        for written in &commit.written {
            if written.record.as_str() == "binding" {
                let first = self.bound.entry(written.id.clone()).or_insert_with(|| actor.to_owned());
                if first != actor {
                    return Err(format!("{here}: a pair {first} holds is bound here too"));
                }
            }
        }
        Ok(())
    }
}

/// A new app's first owner is the person who made it, or for whom an agent did, and only such a caller makes one.
fn hold_first_owner(here: &str, commit: &CommitRecord) -> Result<(), String> {
    let principal = &commit.principal;
    let person = match principal.kind() {
        CallerKind::Person => principal.id(),
        CallerKind::AgentForPerson => principal
            .acting_for()
            .ok_or_else(|| format!("{here}: an agent for no one made an app"))?,
        CallerKind::App | CallerKind::Platform | CallerKind::Anonymous => {
            return Err(format!("{here}: {principal:?} made an app"));
        }
    };
    let owner = name(field::INSTALLING_OWNER);
    let named = commit.written.iter().find_map(|written| written.fields.get(&owner));
    if named != Some(&Value::User(person.clone())) {
        return Err(format!("{here}: {principal:?} made an app whose owner is {named:?}"));
    }
    Ok(())
}

impl Scenario for Shell {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        for index in self.still_out() {
            self.out[index].waited += 1;
            if self.out[index].waited >= MOST_TURNS_WAITING {
                self.out[index].waited = 0;
                if let Err(broken) = self.no_reply(index, CallEnded::MayHaveRun, self.clock_ms) {
                    self.broken = Some(broken);
                }
            }
        }
        let going = self
            .out
            .iter()
            .filter(|exchange| matches!(exchange.at, At::Asking { .. }))
            .count();
        if going < MOST_OUT
            && let Some(next) = self.work.pop_front()
            && let Err(broken) = self.open(&next.request, next.expect, self.clock_ms)
        {
            self.broken = Some(broken);
        }
        let ready = self.ready();
        let index = *ready.get(rng.choose(ready.len().max(1)))?;
        let (actor, body) = self.going(index)?;
        Some(Request { actor, body })
    }

    fn heard(&mut self, event: &Event, world: &SimWorld<'_>) -> Result<(), String> {
        let now_ms = world.elapsed_ms();
        match event {
            Event::Answered { actor, body, reply, .. } => {
                self.reply_came(actor, body, Some(reply), now_ms)?;
            }
            Event::NotAnswered { actor, body, .. } => {
                if let (Some(index), Some((_, ended))) = (self.waiting_on(actor, body), event.call_ended()) {
                    self.no_reply(index, ended, now_ms)?;
                }
            }
            Event::Finished { node, actor, .. } | Event::Restored { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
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
                self.hold(&actor, &rows)?;
            }
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &SimWorld<'_>) -> Result<(), String> {
        self.clock_ms = world.elapsed_ms();
        self.broken.take().map_or(Ok(()), Err)
    }

    fn done(&self, _world: &SimWorld<'_>) -> bool {
        self.work.is_empty() && !self.out.iter().any(|exchange| matches!(exchange.at, At::Asking { .. }))
    }
}

/// One run: a real cluster, and the shell that moves bytes through it.
pub struct World {
    pub sim: Sim<Node>,
    pub shell: Shell,
    turns: Schedule,
    next_key: u64,
    /// The platform's issuer, as a cluster's first start recorded it.
    pub platform: Issuer,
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
            turns: Schedule::stream(seed, "first-path"),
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
                (field::KEYS.to_owned(), world.platform.keys_value()),
            ],
            principal: the_platform(),
            verified_under: None,
        };
        let ended = world.ask(CLUSTER_LOG, &recorded.to_bytes()?)?;
        let Some((_, CallEnded::Replied(reply))) = ended.as_ref().and_then(Event::call_ended) else {
            return Err("the cluster's first start got no answer from the cluster's platform log".into());
        };
        match PlatformReply::from_bytes(reply)? {
            PlatformReply::Applied { .. } => Ok(world),
            other => Err(format!("the cluster's first start did not record its platform issuer: {other:?}").into()),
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

    /// This exchange's next ask, by the one client, its actor's holder dying first as the seed likes; then the API
    /// hears how it ended, as a node's shell tells it, at the time it ended: nothing heard may have run. While it is
    /// asked, the exchange is no ask of the workload's to send or to hear.
    fn ask_next(&mut self, index: usize) -> Result<(), Stop> {
        let At::Asking { asking, out: false } = mem::replace(&mut self.shell.out[index].at, At::Abandoned) else {
            return Err("an exchange was asked on with no ask of its own ready".into());
        };
        if self.turns.choose(REPLACED_ONE_IN) == 0 {
            self.holder_dies(&asking.actor)?;
        }
        let ended = self.ask(&asking.actor, &asking.body)?;
        let ended = ended
            .as_ref()
            .and_then(Event::call_ended)
            .map_or(CallEnded::MayHaveRun, |(_, ended)| ended);
        let now_ms = self.now_ms();
        let turn = self.shell.api.heard(asking, ended, now_ms);
        self.shell.settle(index, turn, now_ms).map_err(Stop::Said)
    }

    /// Runs this exchange to its answer, one ask at a time.
    fn answer_of(&mut self, index: usize) -> Result<ApiAnswer, Stop> {
        for _ in 0..MOST_ROUNDS {
            if let Some(answer) = self.shell.answered(index) {
                return Ok(answer.clone());
            }
            if !self.shell.is_going(index) {
                return Err("an exchange ended with no answer".into());
            }
            self.ask_next(index)?;
        }
        Err("a request asked more than any takes".into())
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
    pub fn holder_dies(&mut self, actor: &str) -> Result<(), Stop> {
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

    /// Time passes on every node, with nothing else asked of them.
    pub fn time_passes(&mut self, ms: u64) -> Result<(), Stop> {
        let up = self.up();
        self.sim.pass(ms, &up, &mut self.shell)?;
        Ok(())
    }

    /// Every node goes down, and stays down until [`Self::outage_ends`].
    pub fn outage_begins(&mut self) -> Result<Vec<u64>, Stop> {
        let nodes = self.up();
        for node in &nodes {
            self.sim.apply(Step::Crash(*node), &mut self.shell)?;
        }
        Ok(nodes)
    }

    pub fn outage_ends(&mut self, nodes: &[u64]) -> Result<(), Stop> {
        for node in nodes {
            self.sim.apply(Step::Boot(*node), &mut self.shell)?;
        }
        self.sim.pass(LEASE_PASSED_MS, nodes, &mut self.shell)?;
        Ok(())
    }

    /// Every node's disk has no room left, for as long as a run lasts.
    fn disks_fill(&mut self) -> Result<(), Stop> {
        for node in self.up() {
            self.sim.apply(Step::FillDisk(node, Some(0)), &mut self.shell)?;
        }
        Ok(())
    }

    /// Every node's disk has room again, as an operator who frees space gives it, once each fill has lasted as long as
    /// the run timed it, and the nodes have the time a lease takes to see it.
    pub fn disks_are_freed(&mut self) -> Result<(), Stop> {
        let up = self.up();
        let until_ms = up.iter().filter_map(|node| self.sim.disk_full_until(*node)).max();
        if let Some(wait_ms) = until_ms.map(|until_ms| until_ms.saturating_sub(self.now_ms())) {
            self.sim.pass(wait_ms.saturating_add(1), &up, &mut self.shell)?;
        }
        for node in &up {
            self.sim.apply(Step::FreeDisk(*node), &mut self.shell)?;
        }
        self.sim.pass(LEASE_PASSED_MS, &up, &mut self.shell)?;
        Ok(())
    }

    /// One request to its answer, with every node's disk filling as it is about to ask an actor of this name.
    pub fn http_with_disks_full_at(&mut self, request: &ApiRequest, actor: &str) -> Result<ApiAnswer, Stop> {
        let now_ms = self.now_ms();
        let index = self.shell.open(request, Expect::Anything, now_ms).map_err(Stop::Said)?;
        for _ in 0..MOST_ROUNDS {
            if self.shell.about_to_ask(index, actor) {
                self.disks_fill()?;
                return self.answer_of(index);
            }
            if !self.shell.is_going(index) {
                return Err(format!("a request ended before it asked {actor}").into());
            }
            self.ask_next(index)?;
        }
        Err("a request was still going after more turns than any takes".into())
    }

    /// One turn of each exchange ready to go, in the order the seed picks, a holder dying as the seed likes.
    fn round(&mut self) -> Result<(), Stop> {
        let mut ready = self.shell.ready();
        while !ready.is_empty() {
            let index = ready.remove(self.turns.choose(ready.len()));
            let Some((actor, body)) = self.shell.going(index) else {
                continue;
            };
            if self.turns.choose(REPLACED_ONE_IN) == 0 {
                self.holder_dies(&actor)?;
            }
            let up = self.up();
            if let Some(from) = up.get(self.turns.choose(up.len().max(1))).copied() {
                self.sim.send(from, &actor, &body, &mut self.shell)?;
            }
        }
        self.sim.drive(&mut self.shell, |_| true, |_| false)?;
        Ok(())
    }

    /// Runs these exchanges to their answers, with whatever else is out.
    fn run_out(&mut self, exchanges: &[usize]) -> Result<(), Stop> {
        for _ in 0..MOST_ROUNDS {
            if !exchanges.iter().any(|index| self.shell.is_going(*index)) {
                return Ok(());
            }
            if self.shell.ready().is_empty() {
                let up = self.up();
                self.sim.pass(LEASE_PASSED_MS, &up, &mut self.shell)?;
                let now_ms = self.now_ms();
                for index in self.shell.still_out() {
                    self.shell
                        .no_reply(index, CallEnded::MayHaveRun, now_ms)
                        .map_err(Stop::Said)?;
                }
            }
            self.round()?;
        }
        Err("an exchange was still going after more turns than any takes".into())
    }

    /// One request, to its answer.
    pub fn http(&mut self, request: &ApiRequest) -> Result<ApiAnswer, Stop> {
        let now_ms = self.now_ms();
        let index = self.shell.open(request, Expect::Anything, now_ms).map_err(Stop::Said)?;
        self.answer_of(index)
    }

    /// These requests, all out together, to their answers.
    pub fn at_once(&mut self, requests: &[ApiRequest]) -> Result<Vec<ApiAnswer>, Stop> {
        let now_ms = self.now_ms();
        let mut exchanges = Vec::new();
        for request in requests {
            let index = self.shell.open(request, Expect::Anything, now_ms).map_err(Stop::Said)?;
            exchanges.push(index);
        }
        self.run_out(&exchanges)?;
        let mut answers = Vec::new();
        for index in exchanges {
            let answer = self.shell.answered(index).cloned();
            answers.push(answer.ok_or("an exchange ended with no answer")?);
        }
        Ok(answers)
    }

    /// A request whose door goes away once `far_enough` holds of the cluster's log, with no answer to anyone.
    pub fn abandoned_once(
        &mut self,
        request: &ApiRequest,
        far_enough: impl Fn(&[CommitRecord]) -> bool,
    ) -> Result<(), Stop> {
        let now_ms = self.now_ms();
        let index = self.shell.open(request, Expect::Anything, now_ms).map_err(Stop::Said)?;
        for _ in 0..MOST_ROUNDS {
            if !self.shell.is_going(index) || far_enough(&self.commits(CLUSTER_LOG)?) {
                self.shell.out[index].at = At::Abandoned;
                return Ok(());
            }
            self.ask_next(index)?;
        }
        Err("a request was still going after more turns than any takes".into())
    }

    /// What the API does with a request before it has asked anything of anyone.
    pub fn at_the_door(&mut self, request: &ApiRequest) -> Turn {
        let nonce = self.shell.nonce();
        let now_ms = self.now_ms();
        self.shell.api.begin(request, now_ms, &nonce)
    }

    /// What a read of a log costs, which this makes sure a node holds. A read of what a log may not take, so it can
    /// never write.
    fn platform_touch() -> Result<Vec<u8>, Stop> {
        let touch = PlatformRequest {
            key: 0,
            action: PlatformAction::ReadPlatformIssuer,
            input: vec![],
            principal: the_platform(),
            verified_under: None,
        };
        Ok(touch.to_bytes()?)
    }

    /// A read of this actor by the one client, which must reach its handler before any node can be said to hold what it
    /// was asked of: one that never ran, may have run or was never heard of is said as it ended.
    fn read_reaches(&mut self, actor: &str, body: &[u8]) -> Result<(), Stop> {
        let ended = self.ask(actor, body)?;
        match ended.as_ref().and_then(Event::call_ended) {
            Some((_, CallEnded::Replied(_) | CallEnded::HandlerFailed)) => Ok(()),
            Some((_, how)) => Err(format!("a read of {actor} reached no handler: it ended {how:?}").into()),
            None => Err(format!("a read of {actor} was never heard of").into()),
        }
    }

    /// The commits of a platform log, as its holder has them.
    pub fn commits(&mut self, log: &str) -> Result<Vec<CommitRecord>, Stop> {
        self.read_reaches(log, &Self::platform_touch()?)?;
        let Some(holder) = self.holder(log)? else {
            return Err(format!("{log} answered and no node holds it").into());
        };
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(log, LOG_PREFIX))
            .transpose()
            .map_err(Stop::Said)?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// The commits of every record of this app, as the longest copy of each actor's log has them.
    pub fn commits_of_app(&self, app: &str) -> Result<Vec<CommitRecord>, Stop> {
        let world = self.sim.world();
        let mut longest: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for node in world.nodes() {
            for actor in node.actors() {
                if actor.contains(app) && !actor.ends_with("-control") {
                    let rows = node.rows(&actor, LOG_PREFIX).map_err(Stop::Said)?.unwrap_or_default();
                    let held = longest.entry(actor).or_default();
                    if rows.len() > held.len() {
                        *held = rows;
                    }
                }
            }
        }
        let mut commits = vec![];
        for (_, row) in longest.values().flatten() {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// How long this platform log is now.
    pub fn length(&mut self, log: &str) -> Result<usize, Stop> {
        Ok(self.commits(log)?.len())
    }

    /// That these logs are as long as they were when `before` was taken.
    pub fn unchanged(&mut self, logs: &[&str], before: &[usize], what: &str) -> Result<(), Stop> {
        for (log, was) in logs.iter().zip(before) {
            let now = self.length(log)?;
            if now != *was {
                return Err(format!("{what} changed {log}: it held {was} commits and holds {now}").into());
            }
        }
        Ok(())
    }

    /// How long each of these logs is now.
    pub fn lengths(&mut self, logs: &[&str]) -> Result<Vec<usize>, Stop> {
        logs.iter().map(|log| self.length(log)).collect()
    }

    /// A tenant, as the platform's credential makes one.
    pub fn tenant(&mut self) -> Result<Tenant, Stop> {
        let credential = self.platform_credential();
        let request = self.post("/tenants", Some(&credential), "{}");
        let answer = self.http(&request)?;
        goes(&answer, "a tenant, under the platform's credential")?;
        let id = said(&answer, "tenant").ok_or("a new tenant's answer names no tenant")?;
        let log = said(&answer, "log").ok_or("a new tenant's answer names no log")?;
        Ok(Tenant { id, log })
    }

    /// The platform's credential as an operator presents it.
    pub fn platform_credential(&self) -> String {
        self.platform.signed(&Claims::of("platform", "operator", self.now_ms()))
    }

    /// A binding's request, which sends only the marks that are set.
    pub fn bind_request(&mut self, tenant: &Tenant, issuer: &Issuer, audience: &str, marks: Marks) -> ApiRequest {
        let credential = self.platform_credential();
        let path = format!("/tenants/{}/issuers", tenant.id);
        self.post(&path, Some(&credential), &bind_body(issuer, audience, marks))
    }

    /// Binds a pair in a tenant.
    pub fn bind(&mut self, tenant: &Tenant, issuer: &Issuer, audience: &str, marks: Marks) -> Result<(), Stop> {
        let request = self.bind_request(tenant, issuer, audience, marks);
        let answer = self.http(&request)?;
        goes(&answer, &format!("{}'s binding of {audience}", issuer.name))
    }

    /// An app this credential makes, and its id.
    pub fn app_by(&mut self, credential: &str, readable: &str) -> Result<String, Stop> {
        let request = self.post(
            "/apps",
            Some(credential),
            &format!(r#"{{"readable_name":"{readable}"}}"#),
        );
        let answer = self.http(&request)?;
        goes(&answer, &format!("the app {readable}"))?;
        said(&answer, "app").ok_or_else(|| Stop::from("a new app's answer names no app"))
    }

    /// The rest of the run, under the seed's faults, then with them over and everything still out answered.
    pub fn under_faults(&mut self, work: Vec<Work>) -> Result<(), Stop> {
        self.shell.work = work.into();
        self.sim.run(&mut self.shell)?;
        self.sim.quiet(&mut self.shell)?;
        self.shell.work.clear();
        self.finish_what_is_out()
    }

    /// Each exchange still going, one at a time to its answer by the one client. The asks still out are first given
    /// the rest of a node's promise to their caller, from when each was sent, as the one client gives an ask
    /// (`client::hear_ends`), the seed's schedule running; one the one client would ask again after that end (a read
    /// after any failure, a write after it never ran, a write under its key after it may have) it asks again, by
    /// `client::ask`. Each exchange's API then hears its ask's last end, at the time it came, or that it may have run
    /// if none came. Meanwhile every exchange is out of the workload's reach, so none is sent but by the one client.
    fn finish_what_is_out(&mut self) -> Result<(), Stop> {
        let mut going = vec![];
        for index in 0..self.shell.out.len() {
            if self.shell.is_going(index) {
                going.push((index, mem::replace(&mut self.shell.out[index].at, At::Abandoned)));
            }
        }
        let sent: Vec<(String, Vec<u8>, u64)> = going
            .iter()
            .filter_map(|(index, at)| match at {
                At::Asking { asking, out: true } => {
                    Some((asking.actor.clone(), asking.body.clone(), self.shell.out[*index].sent_ms))
                }
                At::Asking { .. } | At::Over(_) | At::Abandoned => None,
            })
            .collect();
        let out: Vec<client::Out<'_>> = sent
            .iter()
            .map(|(actor, body, sent_ms)| (actor.as_str(), body.as_slice(), *sent_ms))
            .collect();
        let mut ends = client::hear_ends(&mut self.sim, &mut self.shell, &out)?.into_iter();
        for (index, at) in going {
            let At::Asking { asking, out } = at else {
                continue;
            };
            if out {
                let mut ended = ends.next().flatten();
                // What the one client would ask again, having heard that of its own try, it asks again.
                if client::may_ask_again(Asks::of(&asking.body), ended.as_ref().map(|(event, _)| event)) {
                    let again = self.ask(&asking.actor, &asking.body)?;
                    let now_ms = self.now_ms();
                    ended = again.map(|event| (event, now_ms));
                }
                let at_ms = ended.as_ref().map_or_else(|| self.now_ms(), |(_, at_ms)| *at_ms);
                let how = ended
                    .as_ref()
                    .and_then(|(event, _)| event.call_ended())
                    .map_or(CallEnded::MayHaveRun, |(_, how)| how);
                let turn = self.shell.api.heard(asking, how, at_ms);
                self.shell.settle(index, turn, at_ms).map_err(Stop::Said)?;
            } else {
                self.shell.out[index].at = At::Asking { asking, out: false };
            }
            self.answer_of(index)?;
        }
        Ok(())
    }
}

/// A run of one script, as an ending.
pub fn ran(seed: u64, script: impl FnOnce(&mut World) -> Result<(), Stop>) -> Ending {
    let table = notes_table();
    if table.app().action(&name("write")).is_none() {
        return Ending::failed(
            String::new(),
            "the one loader took the notes spec and lost its first move",
        );
    }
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

/// The platform, as what first starts a cluster runs as.
fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// A tenant, as its answer named it.
#[derive(Clone, Debug)]
pub struct Tenant {
    pub id: String,
    pub log: String,
}

/// A binding's marks. What is not set is not sent, and so is off.
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    pub people: bool,
    pub apps: bool,
}
impl Marks {
    pub const NONE: Self = Self {
        people: false,
        apps: false,
    };
    pub const PEOPLE: Self = Self {
        people: true,
        apps: false,
    };
    pub const APPS: Self = Self {
        people: false,
        apps: true,
    };
    pub const BOTH: Self = Self {
        people: true,
        apps: true,
    };
}

/// What binds a pair, as an operator's request says it.
pub fn bind_body(issuer: &Issuer, audience: &str, marks: Marks) -> String {
    let mut parts = vec![
        format!(r#""issuer":"{}""#, issuer.name),
        format!(r#""audience":"{audience}""#),
        format!(r#""keys":[{}]"#, issuer.key_json()),
    ];
    if marks.people {
        parts.push(format!(r#""{}":true"#, field::SIGNS_PEOPLE_IN));
    }
    if marks.apps {
        parts.push(format!(r#""{}":true"#, field::MANAGES_APPS));
    }
    format!("{{{}}}", parts.join(","))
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
    pub kid: String,
    signing: SigningKey,
}

impl Issuer {
    /// An issuer by this name, with a key the seed draws for this name and version.
    pub fn drawn(seed: u64, called: &str, version: u64) -> Self {
        let mut draws = Schedule::stream(seed, &format!("{called}/{version}"));
        loop {
            let mut bytes = [0; 32];
            for byte in &mut bytes {
                *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
            }
            if let Ok(signing) = SigningKey::from_slice(&bytes) {
                return Self {
                    name: called.to_owned(),
                    kid: format!("k{version}"),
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
        Value::List(vec![Value::Record(
            BTreeMap::from([
                (name("kid"), text(&self.kid)),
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
        format!(r#"{{"kid":"{}","crv":"P-256","x":"{x}","y":"{y}"}}"#, self.kid)
    }

    /// What it signs: header, then claims, then signature, under its own key.
    pub fn signed(&self, claims: &Claims) -> String {
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.kid);
        let payload = claims.json(&self.name);
        let signing_input = format!("{}.{}", base64url(header.as_bytes()), base64url(payload.as_bytes()));
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        format!("{signing_input}.{}", base64url(signature.to_bytes().as_slice()))
    }
}

/// A credential's claims. The issuer's name is always its `iss`.
#[derive(Clone, Debug)]
pub struct Claims {
    pub audience: String,
    pub subject: String,
    /// Seconds, on the clock a door reads in milliseconds.
    pub expires: u64,
    pub client_id: Option<String>,
    /// Any others it says, each as text.
    pub also: Vec<(String, String)>,
}

impl Claims {
    /// Good for a while from `now_ms`.
    pub fn of(audience: &str, subject: &str, now_ms: u64) -> Self {
        Self {
            audience: audience.to_owned(),
            subject: subject.to_owned(),
            expires: now_ms / 1_000 + GOOD_FOR_S,
            client_id: None,
            also: vec![],
        }
    }

    /// Gone a little before `now_ms`, which has to be on a clock that has been running that long.
    pub fn expired(audience: &str, subject: &str, now_ms: u64) -> Self {
        Self {
            expires: (now_ms / 1_000).saturating_sub(EXPIRED_S_AGO),
            ..Self::of(audience, subject, now_ms)
        }
    }

    pub fn by_program(mut self, client_id: &str) -> Self {
        self.client_id = Some(client_id.to_owned());
        self
    }

    pub fn saying(mut self, claim: &str, value: &str) -> Self {
        self.also.push((claim.to_owned(), value.to_owned()));
        self
    }

    fn json(&self, issuer: &str) -> String {
        let mut parts = vec![
            format!(r#""iss":"{issuer}""#),
            format!(r#""aud":"{}""#, self.audience),
            format!(r#""sub":"{}""#, self.subject),
            format!(r#""exp":{}"#, self.expires),
        ];
        if let Some(client_id) = &self.client_id {
            parts.push(format!(r#""client_id":"{client_id}""#));
        }
        parts.extend(self.also.iter().map(|(claim, value)| format!(r#""{claim}":"{value}""#)));
        format!("{{{}}}", parts.join(","))
    }
}

/// The same request, with this header as well.
pub fn with_header(mut request: ApiRequest, header: &str, value: &str) -> ApiRequest {
    request.headers.push((header.to_owned(), value.to_owned()));
    request
}

fn number_after<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!(r#""{key}""#);
    let after = &body[body.find(&needle)? + needle.len()..];
    Some(after.trim_start().strip_prefix(':')?.trim_start())
}

/// The text an answer's JSON holds under this key.
pub fn said(answer: &ApiAnswer, key: &str) -> Option<String> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let rest = number_after(body, key)?.strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_owned())
}

/// The number an answer's JSON holds under this key.
pub fn number(answer: &ApiAnswer, key: &str) -> Option<u64> {
    let body = std::str::from_utf8(&answer.body).ok()?;
    let rest = number_after(body, key)?;
    let digits = rest.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(rest.len());
    rest[..digits].parse().ok()
}

/// A refusal's typed reason.
pub fn code_of(answer: &ApiAnswer) -> Option<String> {
    said(answer, "code")
}

fn goes_through(answer: &ApiAnswer) -> bool {
    (200..300).contains(&answer.status)
}

fn shown(answer: &ApiAnswer) -> String {
    format!("{} {}", answer.status, String::from_utf8_lossy(&answer.body))
}

/// That this went through.
pub fn goes(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if goes_through(answer) {
        return Ok(());
    }
    Err(format!("{what} should have gone through, and got {}", shown(answer)).into())
}

/// That this was refused, in the caller's terms and with this typed reason.
pub fn refused(answer: &ApiAnswer, code: &str, what: &str) -> Result<(), Stop> {
    if (400..500).contains(&answer.status) && code_of(answer).as_deref() == Some(code) {
        return Ok(());
    }
    Err(format!("{what} should have been refused as {code}, and got {}", shown(answer)).into())
}

/// That this was refused with some typed reason, where which one is the kernel's to say.
pub fn refused_with_a_reason(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if (400..500).contains(&answer.status) && code_of(answer).is_some() {
        return Ok(());
    }
    Err(format!(
        "{what} should have been refused with a typed reason, and got {}",
        shown(answer)
    )
    .into())
}

/// That the kernel said it could not tell, which says nothing of the credential.
pub fn unavailable(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if answer.status == 503 && code_of(answer).as_deref() == Some("unavailable") {
        return Ok(());
    }
    Err(format!(
        "{what} should have been answered unavailable, and got {}",
        shown(answer)
    )
    .into())
}
