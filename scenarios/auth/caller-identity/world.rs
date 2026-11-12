//! What the scenarios of who is calling share: real platform logs and a real app's actors on real nodes, and a
//! shell that moves the bytes the production door asks it to, and nothing else. All that is outside the
//! production code here is what is outside v2 anyway: issuers, each a program with a key of its own, and the seed.
//!
//! A run has up to two simulators, one after the other, since one holds platform logs and the other an app's
//! actors: first a caller is verified against what a tenant's log holds, then its moves are made on an app.
use crate::Ending;
use crate::workload::folded;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Int, Name, OpaqueId, Type, Value};
use temper_kernel::MachineError;
use temper_kernel::MakesMachine;
use temper_kernel::caller::{
    ActsIn, Arrival, AskedMove, CallerDoor, CallerRefusal, PendingAsk, Verification, VerifiedCaller, Verifying,
};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, MachineFrom, MoveReply, MoveTable, Serving};
use temper_kernel::keys::KeyId;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::ReadRequest;
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, TenantId,
    app_in, field, tenant_in, tenant_value,
};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World as SimWorld};
use temper_step::TransitionTable;

/// Past the longest lease a seed can draw, and past the 20 s a caller's keepalive gives a silent peer.
pub const LEASE_PASSED_MS: u64 = 25_000;
/// How many times one ask is sent, with time passing, before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its log's holder has just died. The seed's faults stall holders too.
const REPLACED_ONE_IN: usize = 8;
/// More asks than any one verification takes.
const MOST_ASKS: usize = 16;
/// How many different moves a seed's workload draws from.
const WORK: u64 = 16;
/// More keys than one script gives out.
const KEYS_OF_A_SCRIPT: u64 = 1_000_000;
/// One move in this many of a note's workload arms its timer.
const REMIND_ONE_IN: usize = 4;
/// How long a credential here stays good, in seconds.
const GOOD_FOR_S: u64 = 3_600;
/// How long after the move that arms it the notes' one timer comes due.
pub const NUDGE_MS: i128 = 2_000;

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

pub fn name(text: &str) -> Name {
    match Name::parse(text) {
        Ok(name) => name,
        Err(why) => panic!("{text} is no name: {why:?}"),
    }
}
pub fn text(text: &str) -> Value {
    Value::Text(text.into())
}
pub fn user(id: &OpaqueId) -> Value {
    Value::User(id.clone())
}
pub fn input<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

/// What every transition of a run is held to, on whichever log a node's view changed.
#[derive(Debug, Default)]
pub struct Checks {
    answers: BTreeMap<Vec<u8>, Vec<u8>>,
    unread: BTreeSet<(u64, String)>,
    /// What no row of any log may ever hold: raw credentials and subjects, as text or as the hex a row writes bytes in.
    pub secrets: Vec<String>,
    /// Who the door verified behind each key, which the commit holding that key must carry and no other.
    pub asked_as: BTreeMap<String, Principal>,
    /// What the seed's workload may send under its faults.
    pub work: Vec<Request>,
    /// How many commits of a run were held to all that.
    pub commits_read: u64,
}
impl Checks {
    fn hold(&mut self, actor: &str, rows: &[(Vec<u8>, Vec<u8>)]) -> Result<(), String> {
        let mut commits = BTreeMap::new();
        for (key, row) in rows {
            let holds = |what: &[u8]| row.windows(what.len()).any(|bytes| bytes == what);
            for secret in &self.secrets {
                if holds(secret.as_bytes()) || holds(hex(secret.as_bytes()).as_bytes()) {
                    return Err(format!(
                        "{actor}: the row under {} holds {secret}, in the clear",
                        String::from_utf8_lossy(key)
                    ));
                }
            }
            if key.starts_with(LOG_PREFIX) {
                let commit = CommitRecord::from_row(row)
                    .map_err(|error| format!("{actor}: a row of its log does not read: {}", error.0))?;
                commits.insert(commit.position, commit);
            }
        }
        for commit in commits.values() {
            self.commits_read += 1;
            hold_who(actor, commit, &commits, &self.asked_as)?;
        }
        Ok(())
    }
}

/// A commit runs as its request's verified caller, as what its cause stored, or as the platform, and no other.
fn hold_who(
    actor: &str,
    commit: &CommitRecord,
    commits: &BTreeMap<u64, CommitRecord>,
    asked_as: &BTreeMap<String, Principal>,
) -> Result<(), String> {
    let here = format!("{actor}, {} at position {}", commit.action.as_str(), commit.position);
    match commit.cause {
        CommitCause::Kernel(_) => {
            if commit.principal.kind() != CallerKind::Platform || commit.principal.acting_for().is_some() {
                return Err(format!(
                    "{here}: the kernel's own commit runs as {:?}",
                    commit.principal
                ));
            }
        }
        CommitCause::Move(Cause::Request) => {
            if let CommitKey::Caller(key) = &commit.key
                && let Some(verified) = asked_as.get(key)
                && *verified != commit.principal
            {
                return Err(format!(
                    "{here}: the door verified {verified:?} for key {key}, and the commit holds {:?}",
                    commit.principal
                ));
            }
        }
        CommitCause::Move(_) => {
            if let Some(cause) = commit.caused_by().and_then(|position| commits.get(&position))
                && cause.principal != commit.principal
            {
                return Err(format!(
                    "{here}: a follow-on of position {} runs as {:?}, and its cause stored {:?}",
                    cause.position, commit.principal, cause.principal
                ));
            }
        }
    }
    Ok(())
}

impl Scenario for Checks {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.work.is_empty() {
            return None;
        }
        Some(self.work[rng.choose(self.work.len())].clone())
    }
    fn heard(&mut self, event: &Event, _: &SimWorld<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                self.answers.insert(body.clone(), reply.clone());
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
}

/// One simulator, and the shell that moves bytes through it.
pub struct World<M: MakesMachine> {
    pub sim: Sim<M>,
    pub checks: Checks,
    turns: Schedule,
    paused: BTreeSet<u64>,
    next_key: u64,
}

impl<M: MakesMachine> World<M> {
    pub fn start(seed: u64, options: Options) -> Result<Self, Stop> {
        let mut checks = Checks::default();
        let sim = Sim::<M>::start(seed, options, &mut checks)?;
        Ok(Self {
            sim,
            checks,
            turns: Schedule::stream(seed, "caller-identity"),
            paused: BTreeSet::new(),
            next_key: 0,
        })
    }

    fn up(&self) -> Vec<u64> {
        let world = self.sim.world();
        let nodes = world.nodes();
        nodes
            .iter()
            .map(NodeView::id)
            .filter(|node| !self.paused.contains(node))
            .collect()
    }

    pub fn key(&mut self) -> u64 {
        self.next_key += 1;
        self.next_key
    }

    /// Where a workload's own keys start, past every key this script has given out or will.
    pub const fn next_key_from_here(&self) -> u64 {
        self.next_key + KEYS_OF_A_SCRIPT
    }

    pub fn now_ms(&self) -> u64 {
        self.sim.world().elapsed_ms()
    }

    /// A nonce from the seed, as a shell draws one from its randomness.
    pub fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        for byte in &mut bytes {
            *byte = u8::try_from(self.turns.choose(256)).unwrap_or(0);
        }
        Nonce(bytes)
    }

    /// The node that holds this actor, whose copy of its log is the longest.
    fn holder(&self, actor: &str) -> Result<Option<u64>, Stop> {
        let world = self.sim.world();
        let mut best = None;
        for node in world.nodes() {
            if node.ready(actor) {
                let held = node.rows(actor, LOG_PREFIX)?.map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    /// The commits of an actor as its holder has them, once this ask, whatever it answers, has made sure one does.
    pub fn commits(&mut self, actor: &str, touch: &[u8]) -> Result<Vec<CommitRecord>, Stop> {
        self.ask_now(actor, touch)?;
        let Some(holder) = self.holder(actor)? else {
            return Err(format!("{actor} answered and no node holds it").into());
        };
        let world = self.sim.world();
        let nodes = world.nodes();
        let rows = nodes
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(actor, LOG_PREFIX))
            .transpose()?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// The holder dies, its lease runs out on the others, and it comes back.
    pub fn holder_dies(&mut self, actor: &str) -> Result<(), Stop> {
        let Some(holder) = self.holder(actor)? else {
            return Ok(());
        };
        let others: Vec<u64> = self.up().into_iter().filter(|node| *node != holder).collect();
        self.sim.apply(Step::Crash(holder), &mut self.checks)?;
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.checks)?;
        self.sim.apply(Step::Boot(holder), &mut self.checks)?;
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        Ok(())
    }

    /// Asks one actor one thing, sent again as it was if time has to pass, and `None` if nothing ever answered.
    pub fn ask_now(&mut self, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Stop> {
        self.checks.answers.remove(body);
        for _ in 0..ATTEMPTS {
            let up = self.up();
            if let Some(from) = up.get(self.turns.choose(up.len().max(1))).copied() {
                self.sim.send(from, actor, body, &mut self.checks)?;
            }
            self.sim.drive(&mut self.checks, |_| true, |_| false)?;
            if let Some(reply) = self.checks.answers.remove(body) {
                return Ok(Some(reply));
            }
            self.sim.pass(LEASE_PASSED_MS, &up, &mut self.checks)?;
            if let Some(reply) = self.checks.answers.remove(body) {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    /// As [`Self::ask_now`], and the seed says if the actor's holder just died.
    pub fn ask(&mut self, actor: &str, body: &[u8]) -> Result<Option<Vec<u8>>, Stop> {
        if self.turns.choose(REPLACED_ONE_IN) == 0 {
            self.holder_dies(actor)?;
        }
        self.ask_now(actor, body)
    }

    /// Runs the door's steps to its answer, moving each ask's bytes and saying what came back.
    pub fn verify(&mut self, door: &CallerDoor, arrival: &Arrival) -> Result<Verification, Stop> {
        let now = self.now_ms();
        let mut at = door.begin(arrival, now);
        for _ in 0..MOST_ASKS {
            match at {
                Verifying::Done(verification) => return Ok(verification),
                Verifying::Ask(asked) => {
                    let reply = self.ask_now(&asked.log, &asked.body)?;
                    at = door.heard(asked, reply.as_deref());
                }
            }
        }
        Err("the door was still asking after more asks than a verification takes".into())
    }

    /// A verification that must find this caller.
    pub fn verified(&mut self, door: &CallerDoor, arrival: &Arrival, who: &str) -> Result<VerifiedCaller, Stop> {
        match self.verify(door, arrival)? {
            Verification::Verified(caller) => Ok(*caller),
            other => Err(format!("{who} should have verified, and got {other:?}").into()),
        }
    }

    /// A verification that must refuse, for this reason.
    pub fn refused(
        &mut self,
        door: &CallerDoor,
        arrival: &Arrival,
        who: &str,
        reason: CallerRefusal,
    ) -> Result<(), Stop> {
        match self.verify(door, arrival)? {
            Verification::Refused(said) if said == reason => Ok(()),
            other => Err(format!("{who} should have been refused as {reason:?}, and got {other:?}").into()),
        }
    }

    /// The rest of the run, under the seed's faults.
    pub fn under_faults(&mut self) -> Result<(), Stop> {
        self.sim.run(&mut self.checks)?;
        Ok(())
    }

    /// The faults end, every node is up, and leases left behind have run out.
    pub fn faults_over(&mut self) -> Result<(), Stop> {
        self.sim.quiet(&mut self.checks)?;
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        Ok(())
    }
}

/// What a run came to, as an ending.
fn ending_of(trace: String, stop: Stop) -> Ending {
    match stop {
        Stop::Said(said) => Ending::failed(trace, said),
        Stop::Sim(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// One simulator's run of a script, which is over when this returns, so another can start.
pub fn in_a_world<M: MakesMachine, T>(
    seed: u64,
    options: Options,
    traces: &mut Vec<String>,
    script: impl FnOnce(&mut World<M>) -> Result<T, Stop>,
) -> Result<T, Ending> {
    let mut world = World::<M>::start(seed, options).map_err(|stop| ending_of(String::new(), stop))?;
    let went = script(&mut world);
    let trace = world.sim.trace_hash();
    match went {
        Ok(kept) => {
            traces.push(trace);
            Ok(kept)
        }
        Err(stop) => Err(ending_of(trace, stop)),
    }
}

/// How a scenario of one or two worlds ends.
pub fn ended(traces: &[String], went: Result<(), Ending>) -> Ending {
    match went {
        Ok(()) => Ending::passed(folded(traces)),
        Err(ending) => ending,
    }
}

/// A run with every fault of the seed's on for its last part, and none while a script's asks are driven.
pub fn with_faults() -> Options {
    Options {
        steps: 3_000,
        ..Options::default()
    }
}

/// The door of a run, under a root key the seed draws, as a cluster's configuration holds one.
pub fn door_of(seed: u64) -> CallerDoor {
    let mut draws = Schedule::stream(seed, "cluster-root-key");
    let mut bytes = [0; 32];
    for byte in &mut bytes {
        *byte = u8::try_from(draws.choose(256)).unwrap_or(0);
    }
    CallerDoor::new(KeyMaterial::from_bytes(bytes))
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

pub fn hex(bytes: &[u8]) -> String {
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

    /// The one key it publishes, as a binding holds a key.
    pub fn key(&self) -> Value {
        let point = self.signing.verifying_key().to_sec1_point(false);
        let (x, y) = point.as_bytes()[1..].split_at(32);
        Value::Record(
            BTreeMap::from([
                (name("kid"), text(&self.kid)),
                (name("crv"), text("P-256")),
                (name("x"), text(&hex(x))),
                (name("y"), text(&hex(y))),
            ])
            .into(),
        )
    }

    pub fn keys(&self) -> Value {
        Value::List(vec![self.key()])
    }

    /// What it signs: header, then claims, then signature, under its own key.
    pub fn signed(&self, claims: &Claims) -> String {
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.kid);
        self.signed_with_header(&header, claims)
    }

    pub fn signed_with_header(&self, header: &str, claims: &Claims) -> String {
        self.signed_as_given(header, &claims.json(&self.name))
    }

    /// Whatever these two say, as they are, under its own key.
    pub fn signed_as_given(&self, header: &str, payload: &str) -> String {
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

/// A request that presents this credential and says nothing else.
pub fn presenting(credential: &str) -> Arrival {
    Arrival {
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        ..Arrival::default()
    }
}

/// The same, and this header too.
pub fn with_header(mut arrival: Arrival, header: &str, value: &str) -> Arrival {
    arrival.headers.push((header.to_owned(), value.to_owned()));
    arrival
}

/// An id here is one word of lower-case letters and digits, which holds nothing of what it was made from.
pub fn opaque(id: &OpaqueId, made_from: &[&str]) -> Result<(), Stop> {
    let word = id.as_str();
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    if !plain {
        return Err(format!("the principal id {word:?} is not lower-case letters and digits").into());
    }
    for part in made_from {
        if word.contains(part) {
            return Err(format!("the principal id {word:?} holds {part:?}").into());
        }
    }
    Ok(())
}

/// The platform, as the door verifies it. A cluster's first moves run as this.
pub fn the_platform() -> Principal {
    Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None)
}

/// A tenant, as the cluster's log made it.
#[derive(Clone, Debug)]
pub struct Tenant {
    pub id: TenantId,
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
}

pub fn pair_of(issuer: &Issuer, audience: &str) -> IssuerAudience {
    IssuerAudience {
        issuer: issuer.name.clone(),
        audience: audience.to_owned(),
    }
}

pub fn pair_input(pair: &IssuerAudience) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
    ])
}

/// Who a caller's request says it is to a platform log, as the door found.
pub fn asking(
    key: u64,
    caller: &VerifiedCaller,
    action: PlatformAction,
    input: Vec<(String, Value)>,
) -> PlatformRequest {
    PlatformRequest {
        key,
        action,
        input,
        principal: caller.principal.clone(),
        verified_under: caller.verified_under.clone(),
    }
}

/// What makes a holder of a platform log load it, whatever it answers.
pub fn platform_touch() -> Vec<u8> {
    let nobody = IssuerAudience {
        issuer: "nobody".to_owned(),
        audience: "nobody".to_owned(),
    };
    let asked = PlatformRequest {
        key: 0,
        action: PlatformAction::ReadBinding,
        input: pair_input(&nobody),
        principal: the_platform(),
        verified_under: None,
    };
    asked.to_bytes().unwrap_or_default()
}

/// What a platform log's scripts ask it.
impl World<PlatformMachine> {
    /// One ask of this log, and what it answered. A log that never answers stops the script.
    pub fn answer(&mut self, log: &str, asked: &PlatformRequest) -> Result<PlatformReply, Stop> {
        let body = asked.to_bytes()?;
        let Some(reply) = self.ask(log, &body)? else {
            return Err(format!("{} on {log} was never answered", asked.action.word()).into());
        };
        Ok(PlatformReply::from_bytes(&reply)?)
    }

    /// An ask by the platform itself, which must commit, and what it made and where.
    pub fn platform(
        &mut self,
        log: &str,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<(u64, BTreeMap<Name, Value>), Stop> {
        let key = self.key();
        let asked = PlatformRequest {
            key,
            action,
            input,
            principal: the_platform(),
            verified_under: None,
        };
        match self.answer(log, &asked)? {
            PlatformReply::Applied { position, made, .. } => Ok((position, made)),
            other => Err(format!("{} on {log} should have committed, and got {other:?}", action.word()).into()),
        }
    }

    /// An ask by a verified caller, as the door found it, and what it answered.
    pub fn by(
        &mut self,
        log: &str,
        caller: &VerifiedCaller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformReply, Stop> {
        let key = self.key();
        self.checks.asked_as.insert(key.to_string(), caller.principal.clone());
        self.answer(log, &asking(key, caller, action, input))
    }

    pub fn tenant(&mut self) -> Result<Tenant, Stop> {
        let (_, made) = self.platform(CLUSTER_LOG, PlatformAction::CreateTenant, vec![])?;
        let id = made
            .get(&name(field::TENANT))
            .and_then(tenant_in)
            .ok_or("a new tenant's reply names no tenant")?;
        let Some(Value::Text(log)) = made.get(&name(field::LOG)) else {
            return Err("a new tenant's reply names no log".into());
        };
        Ok(Tenant {
            id,
            log: log.to_string(),
        })
    }

    /// Records the platform issuer, as a cluster's first start does.
    pub fn platform_issuer(&mut self, issuer: &Issuer) -> Result<(), Stop> {
        self.platform(
            CLUSTER_LOG,
            PlatformAction::RecordPlatformIssuer,
            input([(field::ISSUER, text(&issuer.name)), (field::KEYS, issuer.keys())]),
        )?;
        Ok(())
    }

    /// Claims a pair for a tenant, and gives where the cluster's log holds that claim.
    pub fn claim(&mut self, tenant: &Tenant, pair: &IssuerAudience) -> Result<u64, Stop> {
        let mut asked = pair_input(pair);
        asked.push((field::TENANT.to_owned(), tenant_value(tenant.id)));
        let (position, _) = self.platform(CLUSTER_LOG, PlatformAction::ClaimPair, asked)?;
        Ok(position)
    }

    /// What binds a pair: its issuer's keys, its claim, and only the marks that are set.
    pub fn bind_input(&self, issuer: &Issuer, audience: &str, marks: Marks, claim: u64) -> Vec<(String, Value)> {
        let mut asked = pair_input(&pair_of(issuer, audience));
        asked.push((field::KEYS.to_owned(), issuer.keys()));
        asked.push((
            field::CLAIM_POSITION.to_owned(),
            Value::Int(Int::from_i128(i128::from(claim))),
        ));
        if marks.people {
            asked.push((field::SIGNS_PEOPLE_IN.to_owned(), Value::Bool(true)));
        }
        if marks.apps {
            asked.push((field::MANAGES_APPS.to_owned(), Value::Bool(true)));
        }
        asked
    }

    /// Claims and binds a pair in a tenant. A binding with no mark is sent with none.
    pub fn bind(&mut self, tenant: &Tenant, issuer: &Issuer, audience: &str, marks: Marks) -> Result<(), Stop> {
        let claim = self.claim(tenant, &pair_of(issuer, audience))?;
        let asked = self.bind_input(issuer, audience, marks, claim);
        self.platform(&tenant.log, PlatformAction::BindIssuer, asked)?;
        Ok(())
    }

    /// An app a verified caller makes, and its id.
    pub fn app_by(&mut self, tenant: &Tenant, caller: &VerifiedCaller, readable: &str) -> Result<AppId, Stop> {
        let asked = input([(field::READABLE_NAME, text(readable))]);
        match self.by(&tenant.log, caller, PlatformAction::CreateApp, asked)? {
            PlatformReply::Applied { made, .. } => made
                .get(&name(field::APP))
                .and_then(app_in)
                .ok_or_else(|| Stop::Said("a new app's reply names no app".to_owned())),
            other => Err(format!("{:?} should have made an app, and got {other:?}", caller.principal).into()),
        }
    }

    /// The commits of a platform log.
    pub fn log_of(&mut self, log: &str) -> Result<Vec<CommitRecord>, Stop> {
        self.commits(log, &platform_touch())
    }

    /// The rest of the run under the seed's faults, with this caller's moves on this tenant's log going on through
    /// it, each under a key of its own, sent again as the seed likes, and each held to who the door verified.
    pub fn under_faults_with(&mut self, tenant: &Tenant, caller: &VerifiedCaller) -> Result<(), Stop> {
        for at in 0..WORK {
            let key = self.key();
            let made = input([(field::READABLE_NAME, text(&format!("work_{at}")))]);
            self.checks.asked_as.insert(key.to_string(), caller.principal.clone());
            let body = asking(key, caller, PlatformAction::CreateApp, made).to_bytes()?;
            self.checks.work.push(Request {
                actor: tenant.log.clone(),
                body,
            });
        }
        self.under_faults()
    }

    /// Runs the door's identity ask for a caller, which must commit.
    pub fn first_write(&mut self, door: &CallerDoor, caller: &VerifiedCaller) -> Result<(), Stop> {
        let key = self.key();
        let nonce = self.nonce();
        let Some(PendingAsk { log, body }) = door.identity_ask(caller, key, &nonce) else {
            return Err(format!(
                "{:?} has a person behind it and the door asks for no identity",
                caller.principal
            )
            .into());
        };
        let Some(reply) = self.ask(&log, &body)? else {
            return Err("an identity ask was never answered".into());
        };
        match PlatformReply::from_bytes(&reply)? {
            PlatformReply::Applied { .. } => Ok(()),
            other => Err(format!("an identity ask should have committed, and got {other:?}").into()),
        }
    }
}

/// The keys a commit journaled as made, and as destroyed.
pub fn keys_of(commit: &CommitRecord) -> Result<(Vec<KeyId>, Vec<KeyId>), Stop> {
    let mut made = vec![];
    let mut destroyed = vec![];
    for journaled in commit.outside_changes()? {
        match journaled.change() {
            OutsideChange::KeyMade { key } => made.push(key.clone()),
            OutsideChange::KeyDestroyed { key } => destroyed.push(key.clone()),
            _ => {}
        }
    }
    Ok((made, destroyed))
}

/// The text of a user's key's id ends in this, for this id.
pub fn user_key_tail(id: &OpaqueId) -> String {
    format!("user/{}", hex(id.as_str().as_bytes()))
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

fn set(called: &str, value: Expr) -> Effect {
    Effect::Set {
        on: Target::This,
        field: name(called),
        value,
    }
}

fn opened() -> Expr {
    Expr::Variant {
        name: name("Open"),
        payload: None,
    }
}

fn writes_note() -> InputSchema {
    let key = |called: &str| InputKey {
        name: name(called),
        ty: Type::Text,
        source: InputSource::Caller,
    };
    InputSchema {
        keys: vec![key("acting_for"), key("note")],
    }
}

fn note_action(called: &str, sources: Sources, effects: Vec<Effect>, follow_ons: Vec<FollowOn>) -> Action {
    Action {
        name: name(called),
        record: name("Note"),
        sources,
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects,
        follow_ons,
        published: false,
        sentence: None,
    }
}

const FOR_ANY_CALLER: [&str; 4] = ["Write", "Edit", "Remind", "Nudged"];

fn notes_policy() -> Policy {
    let moves = |decision, who: CallerKind, actions: &[&str]| Statement {
        decision,
        who: Who::Caller(who),
        what: What::Moves {
            record: RecordRef(name("Note")),
            actions: actions.iter().map(|action| ActionRef(name(action))).collect(),
        },
        condition: None,
    };
    Policy {
        groups: vec![],
        roles: vec![],
        statements: vec![
            moves(Decision::Permit, CallerKind::Person, &FOR_ANY_CALLER),
            moves(Decision::Permit, CallerKind::AgentForPerson, &FOR_ANY_CALLER),
            moves(Decision::Permit, CallerKind::Person, &["Approve"]),
        ],
    }
}

/// A small real app: a note has a field named `acting_for` a caller may write, as any app's data, which must
/// never be taken for who acts. `Approve` is reserved for a person, and the platform has no statement at all.
pub fn notes() -> App {
    let status = Type::Sum([(name("Open"), None)].into());
    let from_input = |called: &str| set(called, Expr::Input(name(called)));
    let mut write = note_action(
        "Write",
        Sources::Absent,
        vec![set("status", opened()), from_input("acting_for"), from_input("note")],
        vec![],
    );
    write.input = writes_note();
    let open = || Sources::Statuses(vec![name("Open")]);
    let mut edit = note_action(
        "Edit",
        open(),
        vec![from_input("acting_for"), from_input("note")],
        vec![],
    );
    edit.input = writes_note();
    let nudge = FollowOn::ArmTimer {
        timer: name("nudge"),
        input: Default::default(),
    };
    let actions = vec![
        write,
        edit,
        note_action("Remind", open(), vec![], vec![nudge]),
        note_action(
            "Nudged",
            open(),
            vec![set("nudged", Expr::Literal(Value::Bool(true)))],
            vec![],
        ),
        note_action("Approve", open(), vec![], vec![]),
    ];
    App {
        records: vec![Record {
            name: name("Note"),
            fields: vec![
                field_of("status", status),
                field_of("acting_for", Type::Text),
                field_of("note", Type::Text),
                Field {
                    initial: Some(Value::Bool(false)),
                    ..field_of("nudged", Type::Bool)
                },
            ],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: notes_policy(),
        actions,
        rules: vec![],
        timers: vec![Timer {
            name: name("nudge"),
            record: name("Note"),
            when: TimerWhen::Wait {
                after: Expr::Literal(Value::Milliseconds(Int::from_i128(NUDGE_MS))),
            },
            fires: name("Nudged"),
        }],
        imports: vec![],
        doors: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

/// What a note's actors serve.
#[derive(Debug)]
pub struct NotesApp;
impl MoveTable for NotesApp {
    fn table() -> TransitionTable {
        TransitionTable::new(notes())
    }
    fn serving() -> Serving {
        Serving {
            bundle: "bundle-of-notes".to_owned(),
            control_position: 1,
        }
    }
}

/// The real machine serving that app, as a host makes one.
pub type Notes = MachineFrom<NotesApp>;

/// What makes a holder of a note's actor load it, whatever it answers.
pub fn note_touch(note: &str) -> Vec<u8> {
    let asked = ReadRequest {
        record: name("Note"),
        id: OpaqueId::new(note.to_owned()),
        principal: the_platform(),
    };
    asked.to_bytes().unwrap_or_default()
}

/// A move on a note, as a request gives it.
pub fn asked_move(action: &str, note: &str, key: &str, input: Vec<(String, Value)>) -> AskedMove {
    asked_move_of("Note", action, note, key, input)
}

/// A move of one record type's action on a record of that type, as a request gives it: an action is named by its record
/// type and its name, and a permit is for that pair (S-IR-05, S-POLICY-02).
pub fn asked_move_of(set: &str, action: &str, record: &str, key: &str, input: Vec<(String, Value)>) -> AskedMove {
    AskedMove {
        set: name(set),
        action: name(action),
        record: OpaqueId::new(record.to_owned()),
        input,
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
    }
}

/// What a note's scripts do.
impl World<Notes> {
    /// A move through the door by a verified caller on a note's actor, and what it answered.
    pub fn moved(
        &mut self,
        door: &CallerDoor,
        caller: &VerifiedCaller,
        arrival: &Arrival,
        asked: AskedMove,
    ) -> Result<MoveReply, Stop> {
        let note = asked.record.as_str().to_owned();
        let key = asked.key.clone();
        let request = door.move_from(caller, arrival, asked, &notes().policy).map_err(|why| {
            format!(
                "{:?} should have got through the door, and got {why:?}",
                caller.principal
            )
        })?;
        self.checks.asked_as.insert(key, caller.principal.clone());
        let body = request.to_bytes()?;
        let Some(reply) = self.ask(&note, &body)? else {
            return Err(format!("{note} never answered a move").into());
        };
        Ok(MoveReply::from_bytes(&reply)?)
    }

    pub fn committed(
        &mut self,
        door: &CallerDoor,
        caller: &VerifiedCaller,
        arrival: &Arrival,
        asked: AskedMove,
    ) -> Result<u64, Stop> {
        let action = asked.action.as_str().to_owned();
        match self.moved(door, caller, arrival, asked)? {
            MoveReply::Applied { position } => Ok(position),
            other => Err(format!(
                "{action} by {:?} should have committed, and got {other:?}",
                caller.principal
            )
            .into()),
        }
    }

    pub fn note_log(&mut self, note: &str) -> Result<Vec<CommitRecord>, Stop> {
        self.commits(note, &note_touch(note))
    }

    /// Queues more moves of these for the seed's faults, each under its own key, each through the door. Some arm
    /// the notes' timer, so a follow-on commits under the faults too.
    pub fn queue_work(
        &mut self,
        door: &CallerDoor,
        callers: &[(VerifiedCaller, Arrival)],
        notes_to_touch: &[&str],
    ) -> Result<(), Stop> {
        for (at, (caller, arrival)) in callers.iter().cycle().take(32).enumerate() {
            let note = notes_to_touch[at % notes_to_touch.len()];
            let key = format!("work-{at}");
            let asked = if at % REMIND_ONE_IN == 0 {
                asked_move("Remind", note, &key, vec![])
            } else {
                let edited = input([("acting_for", text("no one")), ("note", text("worked"))]);
                asked_move("Edit", note, &key, edited)
            };
            let request = door.move_from(caller, arrival, asked, &notes().policy).map_err(|why| {
                format!(
                    "{:?} should have got through the door, and got {why:?}",
                    caller.principal
                )
            })?;
            self.checks.asked_as.insert(key, caller.principal.clone());
            self.checks.work.push(Request {
                actor: note.to_owned(),
                body: request.to_bytes()?,
            });
        }
        Ok(())
    }
}

/// Where a verified caller acts must be this tenant.
pub fn acts_in_tenant(caller: &VerifiedCaller, tenant: &Tenant) -> Result<(), Stop> {
    if caller.acts_in == ActsIn::Tenant(tenant.id) {
        Ok(())
    } else {
        Err(format!(
            "{:?} acts in {:?}, not in {:?}",
            caller.principal, caller.acts_in, tenant.id
        )
        .into())
    }
}
