//! What the vault's scenarios share: real platform logs on real nodes under the seed's faults, the real vault over
//! the kernel's one client to an object store off every node, and the real door to the world outside.
//!
//! A write is two things, each the production code's own. A person's or the platform's move commits on the tenant's
//! real platform log, by compare-and-set, naming the key and holding no value. The vault then seals the value on the
//! word of that commit, as a task of a node, taking turns with the seed's schedule. The only fakes are the simulator's
//! own, at the I/O boundary: the network, the store's far side, disks and clocks. Each use of the vault here is a new
//! [`Vault`] with only what a node's program is given, so nothing one use learned helps the next.
//!
//! The scan is what S-DOOR-02 asks of a run: every byte the run produced that can be read, on every event as it
//! happens and at each look over the rest, for a canary in plain text, hex, base64 at any alignment and URL escaping.
use crate::Ending;
use crate::workload::folded;
use core::net::{IpAddr, Ipv4Addr};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temper_egress::client::{Client, Method};
use temper_egress::door::{EffectDescriptor, EgressDoor, Outcome};
use temper_egress::secret::Secret;
use temper_egress::secret::inbound::{matches, presented};
use temper_egress::vault::{Vault, VaultFailed};
use temper_ir::kinds::door::{Destination, Door, Endpoint, KeyHandle, Reach, Scheme};
use temper_ir::limits::Milliseconds;
use temper_kernel::Row;
use temper_kernel::commit::CommitRecord;
use temper_kernel::keys::{KeyId, KeyTable, RootKey, VaultKey};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outside::{Journaled, OutsideChange};
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, CallerKind, Int, IssuerAudience, Name, OpaqueId, PlatformAction, PlatformMachine,
    PlatformRefusal, PlatformReply, PlatformRequest, Principal, TenantId, Value, app_in, app_value, field, tenant_in,
    tenant_value,
};
use temper_kernel::seal::KeyMaterial;
use temper_sim::outside::{Heard, Outside};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, World};

/// The store's address and where a vault finds it. A store sits on the operator's network, so only its address says.
pub const STORE_HOST: &str = "store.cluster.example";
pub const STORE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
/// A destination a key is bound to, and one it is not.
pub const API_HOST: &str = "api.declared.example";
pub const API_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34));
pub const OTHER_HOST: &str = "other.declared.example";
pub const OTHER_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 35));
pub const EVIL_HOST: &str = "evil.example";
pub const EVIL_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(6, 6, 6, 6));
/// Where a key goes: the one place its handle declares.
pub const KEY_HANDLE: &str = "api_token";
pub const KEY_HEADER: &str = "x-api-token";
pub const KEY_PREFIX: &str = "Bearer ";

/// How long one wait for an answer goes before it asks again.
const STEPS_PER_WAIT: usize = 300;
/// How many waits an ask gets. Half of them go by under the faults, and the faults then end, so every run gets to
/// test what it is for.
const WAITS: usize = 12;
/// How many times a step on the store is tried again, when a fault of the seed's or a node's death ended it.
const ATTEMPTS: usize = 64;
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many times a log's rows are read for a commit an answer named.
const READS: usize = 8;
/// A point on P-256, so a key set here is one any issuer could publish.
const POINT: (&str, &str) = (
    "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296",
    "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5",
);

pub fn name(text: &str) -> Name {
    Name::parse(text).expect("a scenario's name is a name")
}
pub fn text(text: &str) -> Value {
    Value::Text(text.into())
}
pub fn number(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}
pub fn input<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}
fn number_in(value: &Value) -> Option<u64> {
    let Value::Int(number) = value else { return None };
    if number.is_negative() || number.magnitude().len() > 8 {
        return None;
    }
    Some(
        number
            .magnitude()
            .iter()
            .fold(0, |total, byte| (total << 8) | u64::from(*byte)),
    )
}

/// Why a scenario stopped: the simulator's own checks, or the scenario's.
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
impl From<temper_kernel::MachineError> for Stop {
    fn from(error: temper_kernel::MachineError) -> Self {
        Self::Said(format!("a form did not read: {}", error.0))
    }
}
pub type Going<T> = Result<T, Stop>;

/// Stops a scenario with this, if it does not hold.
pub fn holds(holds: bool, said: impl FnOnce() -> String) -> Going<()> {
    if holds { Ok(()) } else { Err(Stop::Said(said())) }
}

// ---- the canary and its written forms ----

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn hex_of(bytes: &[u8], digits: &[u8; 16]) -> Vec<u8> {
    let each = bytes
        .iter()
        .flat_map(|byte| [digits[usize::from(byte >> 4)], digits[usize::from(byte & 0x0f)]]);
    each.collect()
}

/// These bytes in base64, with what a shorter tail would need left off.
fn base64_of(bytes: &[u8], letters: &[u8; 64]) -> Vec<u8> {
    let mut out = vec![];
    for three in bytes.chunks(3) {
        let at = |index: usize| usize::from(three.get(index).copied().unwrap_or(0));
        let whole = (at(0) << 16) | (at(1) << 8) | at(2);
        for digit in 0..=three.len() {
            out.push(letters[(whole >> (18 - 6 * digit)) & 0x3f]);
        }
    }
    out
}

/// These bytes with whatever a URL may not hold escaped, or with every byte escaped.
fn escaped(bytes: &[u8], digits: &[u8; 16], every_byte: bool) -> Vec<u8> {
    let mut out = vec![];
    for byte in bytes {
        if !every_byte && (byte.is_ascii_alphanumeric() || b"-._~".contains(byte)) {
            out.push(*byte);
        } else {
            out.push(b'%');
            out.extend(hex_of(&[*byte], digits));
        }
    }
    out
}

/// A value no run may let out, and each way it could be written: what a redaction by exact substring lets by.
#[derive(Clone)]
pub struct Canary {
    plain: Vec<u8>,
    forms: Vec<(&'static str, Vec<u8>)>,
}
impl Canary {
    pub fn of(plain: &[u8]) -> Self {
        let mut forms = vec![
            ("plain", plain.to_vec()),
            ("hex", hex_of(plain, HEX_LOWER)),
            ("upper hex", hex_of(plain, HEX_UPPER)),
            ("URL escapes", escaped(plain, HEX_LOWER, false)),
            ("upper URL escapes", escaped(plain, HEX_UPPER, false)),
            ("every byte escaped", escaped(plain, HEX_LOWER, true)),
            ("every byte in upper escapes", escaped(plain, HEX_UPPER, true)),
        ];
        // Base64 reads differently by where in the larger text the value starts, as in `user:password`. So each
        // alignment is looked for, without the letters at its two ends that the text around it also decides.
        for lead in 0..3 {
            let aligned: Vec<u8> = core::iter::repeat_n(0, lead).chain(plain.iter().copied()).collect();
            for (how, letters) in [("base64", BASE64), ("URL-safe base64", BASE64_URL)] {
                let written = base64_of(&aligned, letters);
                let inner = written.get(lead + 1..written.len().saturating_sub(2)).unwrap_or(&[]);
                forms.push((how, inner.to_vec()));
            }
        }
        Self {
            plain: plain.to_vec(),
            forms,
        }
    }

    /// A value drawn from the seed, in visible ASCII, with what URL escaping and hex each change. It holds what a
    /// header may carry, as a real key does.
    pub fn drawn(rng: &mut Schedule, called: &str) -> Self {
        let mut plain = format!("canary-{called}/").into_bytes();
        const KINDS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+/=&?%!";
        for _ in 0..32 {
            plain.push(KINDS[rng.choose(KINDS.len())]);
        }
        Self::of(&plain)
    }

    pub fn plain(&self) -> &[u8] {
        &self.plain
    }

    /// The text a header carries this value in.
    pub fn as_text(&self) -> String {
        String::from_utf8_lossy(&self.plain).into_owned()
    }

    /// Each written form of it.
    pub fn forms(&self) -> impl Iterator<Item = (&'static str, &[u8])> {
        self.forms.iter().map(|(how, bytes)| (*how, bytes.as_slice()))
    }

    /// How these bytes hold this value, if they do.
    pub fn found_in(&self, bytes: &[u8]) -> Option<&'static str> {
        let holds = |form: &[u8]| !form.is_empty() && bytes.windows(form.len()).any(|window| window == form);
        self.forms.iter().find(|(_, form)| holds(form)).map(|(how, _)| *how)
    }
}

// ---- what a run hears ----

/// What a run hears on every transition: the answers it waits for, and the scan of every event.
#[derive(Default)]
pub struct Checks {
    canaries: Vec<Canary>,
    asking: VecDeque<Request>,
    waiting: BTreeSet<Vec<u8>>,
    answers: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Each actor's log as its holder had it when a move on it was last answered.
    answered_logs: BTreeMap<String, Vec<Row>>,
}
impl Checks {
    fn look(&self, where_found: &str, bytes: &[u8]) -> Result<(), String> {
        for canary in &self.canaries {
            if let Some(how) = canary.found_in(bytes) {
                return Err(format!(
                    "{where_found} holds the secret {} as {how}",
                    String::from_utf8_lossy(&canary.plain)
                ));
            }
        }
        Ok(())
    }

    fn look_at_rows(&self, where_found: &str, rows: &[Row]) -> Result<(), String> {
        for (key, row) in rows {
            self.look(where_found, key)?;
            self.look(where_found, row)?;
        }
        Ok(())
    }

    /// Every event, as it happens, with the bytes it holds looked at as bytes.
    fn look_at_event(&self, event: &Event) -> Result<(), String> {
        self.look("an event of the run", format!("{event:?}").as_bytes())?;
        match event {
            Event::Answered { body, reply, .. } => {
                self.look("a request to a log", body)?;
                self.look("an answer", reply)
            }
            Event::NotAnswered { body, .. } | Event::Started { body, .. } | Event::Called { body, .. } => {
                self.look("a request to a log", body)
            }
            Event::Committing {
                request,
                rows,
                made,
                sends,
                ..
            } => {
                self.look("a request to a log", request.as_deref().unwrap_or(&[]))?;
                self.look_at_rows("a commit", rows.as_deref().unwrap_or(&[]))?;
                for bytes in made {
                    self.look("what a commit made", bytes)?;
                }
                for (_, bytes) in sends {
                    self.look("what a commit sent", bytes)?;
                }
                Ok(())
            }
            Event::Restored { rows, .. } => self.look_at_rows("a restore", rows),
            _ => Ok(()),
        }
    }
}
impl Scenario for Checks {
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        self.asking.pop_front()
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.look_at_event(event)?;
        match event {
            Event::Answered { actor, body, reply, .. } if self.waiting.contains(body) => {
                self.answers.entry(body.clone()).or_insert_with(|| reply.clone());
                let mut longest: Vec<Row> = vec![];
                for node in world.nodes() {
                    if node.ready(actor)
                        && let Ok(Some(rows)) = node.rows(actor, LOG_PREFIX)
                        && rows.len() > longest.len()
                    {
                        longest = rows;
                    }
                }
                if !longest.is_empty() {
                    self.answered_logs.insert(actor.clone(), longest);
                }
            }
            Event::NotAnswered { actor, body, .. }
                if self.waiting.contains(body) && !self.answers.contains_key(body) =>
            {
                self.asking.push_back(Request {
                    actor: actor.clone(),
                    body: body.clone(),
                });
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _world: &World<'_>) -> bool {
        !self.waiting.is_empty() && self.waiting.iter().all(|body| self.answers.contains_key(body))
    }
}

// ---- who asks ----

/// Who asks, as the door verified it.
#[derive(Clone, Debug)]
pub struct Caller {
    pub principal: Principal,
    pub verified_under: Option<IssuerAudience>,
}
fn verified(kind: CallerKind, id: &str, acting_for: Option<&str>, under: Option<&IssuerAudience>) -> Caller {
    Caller {
        principal: Principal::verified(
            kind,
            OpaqueId::new(id.to_owned()),
            acting_for.map(|person| OpaqueId::new(person.to_owned())),
        ),
        verified_under: under.cloned(),
    }
}
pub fn the_platform() -> Caller {
    verified(CallerKind::Platform, "platform", None, None)
}
/// A credential of a tenant's that names itself the platform, as v1 promoted a tenant's token (L2-147).
pub fn the_platform_under(pair: &IssuerAudience) -> Caller {
    verified(CallerKind::Platform, "platform", None, Some(pair))
}
pub fn person(id: &str, under: &IssuerAudience) -> Caller {
    verified(CallerKind::Person, id, None, Some(under))
}
pub fn agent_for(person: &str, under: &IssuerAudience) -> Caller {
    verified(
        CallerKind::AgentForPerson,
        &format!("agent-of-{person}"),
        Some(person),
        Some(under),
    )
}
/// An app's own move, or a module's: a module acts as its app.
pub fn an_app(under: &IssuerAudience) -> Caller {
    verified(CallerKind::App, "some-app", None, Some(under))
}
pub fn anonymous() -> Caller {
    verified(CallerKind::Anonymous, "anonymous", None, None)
}

/// A tenant with its three bindings: one that signs people in, one that manages apps, and one with neither mark.
#[derive(Clone, Debug)]
pub struct TenantMade {
    pub id: TenantId,
    pub log: String,
    pub people: IssuerAudience,
    pub managing: IssuerAudience,
    pub plain: IssuerAudience,
}

/// An app, with the data key its create move journaled.
#[derive(Clone, Debug)]
pub struct AppMade {
    pub id: AppId,
    pub data_key: KeyId,
    pub log: String,
}
impl AppMade {
    /// A key scoped to this app, or to one user of it.
    pub fn key(&self, user: Option<&str>, handle: &str) -> VaultKey {
        let key = match user {
            Some(user) => VaultKey::of_user(&self.data_key, OpaqueId::new(user.to_owned()), name(handle)),
            None => VaultKey::of_app(&self.data_key, name(handle)),
        };
        key.expect("an app's data key has an app to give")
    }

    /// What a move on this key says of it.
    pub fn key_input(&self, user: Option<&str>, handle: &str) -> Vec<(String, Value)> {
        let mut said = input([(field::APP, app_value(self.id)), (field::HANDLE, text(handle))]);
        if let Some(user) = user {
            said.push((field::USER.to_owned(), Value::User(OpaqueId::new(user.to_owned()))));
        }
        said
    }

    /// What a write of this key says of it, comparing against this version, and holding no value.
    pub fn write_input(&self, user: Option<&str>, handle: &str, expected: u64) -> Vec<(String, Value)> {
        let mut said = self.key_input(user, handle);
        said.push((field::EXPECTED.to_owned(), number(expected)));
        said
    }
}

/// A key's value on the store: the key, and the version a commit gave it.
#[derive(Clone, Debug)]
pub struct Written {
    pub key: VaultKey,
    pub version: u64,
}

// ---- the doors ----

fn endpoint(destination: &str, host: &str) -> Door {
    Door::Destination(Destination {
        name: name(destination),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: host.into(),
            port: 80,
            path_prefix: "/v1/".into(),
            streamed: None,
        }),
    })
}

/// An app's doors: two destinations, and a key bound to the first, in one header behind a fixed prefix. The second
/// destination's prefix holds what an expansion would read.
pub fn doors() -> Vec<Door> {
    let templated = Door::Destination(Destination {
        name: name("templated"),
        deadline: Milliseconds(5_000),
        honours_keys: true,
        may_carry_personal_data: false,
        keeps_keys_for: None,
        status_query: None,
        at_most_once: false,
        reach: Reach::Endpoint(Endpoint {
            scheme: Scheme::Http,
            host: OTHER_HOST.into(),
            port: 80,
            path_prefix: "/${TEMPER_VAULT_KEY}/{secret:api_token}/".into(),
            streamed: None,
        }),
    });
    vec![
        endpoint("api", API_HOST),
        endpoint("other", OTHER_HOST),
        templated,
        Door::KeyHandle(KeyHandle::in_header(
            name(KEY_HANDLE),
            name("api"),
            KEY_HEADER,
            KEY_PREFIX,
        )),
    ]
}

/// A GET of this path on this destination.
pub fn get<'a>(
    destination: &'a Name,
    path_and_query: &'a str,
    headers: &'a [(&'a str, &'a str)],
) -> EffectDescriptor<'a> {
    EffectDescriptor {
        destination,
        method: Method::Get,
        path_and_query,
        headers,
        body: &[],
    }
}

/// How a call through the door ended, as text a scan can read and a failure can say. It holds what the door gave
/// back, the far side's reply included, so whatever a call lets out is here.
pub fn said_of(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Answered(reply) => format!(
            "answered {} with {:?} and {}",
            reply.status,
            reply.headers,
            String::from_utf8_lossy(&reply.body)
        ),
        Outcome::Refused(refused) => format!("refused: {refused:?}"),
        Outcome::Failed(error) => format!("failed: {error:?}"),
        Outcome::Unknown(error) => format!("unknown: {error:?}"),
    }
}

// ---- the run ----

/// One seed's run: real platform logs under the seed's faults, the real vault and door, and the outside world.
pub struct Run {
    pub sim: Sim<PlatformMachine>,
    pub checks: Checks,
    pub outside: Outside,
    pub door: EgressDoor,
    /// The seed's workload.
    pub rng: Schedule,
    seed: u64,
    root: [u8; 32],
    next_key: u64,
    next_vault: u64,
    heard_looked_at: usize,
}

impl Run {
    pub fn start(seed: u64) -> Going<Self> {
        let outside = Outside::new(seed);
        for (host, address) in [
            (STORE_HOST, STORE_ADDRESS),
            (API_HOST, API_ADDRESS),
            (OTHER_HOST, OTHER_ADDRESS),
            (EVIL_HOST, EVIL_ADDRESS),
        ] {
            outside.name(host, vec![vec![address]]);
        }
        outside.keeps_objects(STORE_ADDRESS);
        let mut checks = Checks::default();
        let options = Options {
            steps: STEPS_PER_WAIT,
            keep_log: true,
            ..Options::default()
        };
        let sim = Sim::<PlatformMachine>::start(seed, options, &mut checks)?;
        let client = Client::over(Box::new(outside.clone()));
        let mut rng = Schedule::stream(seed, "vault-workload");
        let mut root = [0; 32];
        for byte in &mut root {
            *byte = u8::try_from(rng.choose(256)).unwrap_or(0);
        }
        Ok(Self {
            sim,
            checks,
            door: EgressDoor::new(client, &doors(), &[]),
            outside,
            rng,
            seed,
            root,
            next_key: 0,
            next_vault: 0,
            heard_looked_at: 0,
        })
    }

    /// From here on, no byte of this run may hold this value.
    pub fn never_lets_out(&mut self, canary: &Canary) {
        self.checks.canaries.push(canary.clone());
    }

    /// The vault as a node's program makes one: the store's address, the root key from configuration and the
    /// shell's randomness. It knows nothing another use of it learned.
    pub fn vault(&mut self) -> Vault<RootKey> {
        self.vault_under(self.root)
    }

    /// The same, under another root key than the cluster's.
    pub fn vault_under(&mut self, root: [u8; 32]) -> Vault<RootKey> {
        self.next_vault += 1;
        let mut draws = Schedule::stream(self.seed.wrapping_add(self.next_vault), "vault-randomness");
        let draw = Box::new(move || draws.choose(usize::MAX) as u64);
        let table = KeyTable::new(
            "the-cluster",
            RootKey::from_configuration(KeyMaterial::from_bytes(root)),
        )
        .expect("a cluster's name here is one segment");
        Vault::new(
            Client::over(Box::new(self.outside.clone())),
            &format!("http://{STORE_HOST}/"),
            table,
            draw,
        )
        .expect("a store's address here goes through the one parse")
    }

    // ---- asking a log ----

    fn request(&mut self, who: &Caller, action: PlatformAction, input: Vec<(String, Value)>) -> PlatformRequest {
        self.next_key += 1;
        PlatformRequest {
            key: self.next_key,
            action,
            input,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        }
    }

    /// These bodies at once on this log, each sent again until it is answered, and what each was answered.
    fn answers_to(&mut self, log: &str, bodies: &[Vec<u8>]) -> Going<Vec<Vec<u8>>> {
        for body in bodies {
            self.checks.answers.remove(body);
            self.checks.waiting.insert(body.clone());
            self.checks.asking.push_back(Request {
                actor: log.to_owned(),
                body: body.clone(),
            });
        }
        for wait in 0..WAITS {
            if wait == WAITS / 2 {
                self.sim.quiet(&mut self.checks)?;
            }
            self.sim.run(&mut self.checks)?;
            if bodies.iter().all(|body| self.checks.answers.contains_key(body)) {
                break;
            }
            for body in bodies.iter().filter(|body| !self.checks.answers.contains_key(*body)) {
                self.checks.asking.push_back(Request {
                    actor: log.to_owned(),
                    body: body.clone(),
                });
            }
        }
        self.checks.asking.clear();
        self.checks.waiting.clear();
        let answered: Option<Vec<Vec<u8>>> = bodies.iter().map(|body| self.checks.answers.remove(body)).collect();
        answered.ok_or_else(|| Stop::Said(format!("an ask of {log} was never answered, faults over and all")))
    }

    /// One request, sent again under the key it holds until it is answered.
    pub fn ask_as_written(&mut self, log: &str, request: &PlatformRequest) -> Going<PlatformReply> {
        let body = request.to_bytes()?;
        let answers = self.answers_to(log, &[body])?;
        let [answer] = answers.as_slice() else {
            return Err(Stop::Said("one ask had other than one answer".to_owned()));
        };
        Ok(PlatformReply::from_bytes(answer)?)
    }

    /// One ask, under a new key.
    pub fn ask(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Going<PlatformReply> {
        let request = self.request(who, action, input);
        self.ask_as_written(log, &request)
    }

    /// Two moves sent at once, each under a key of its own, and what each was answered.
    pub fn at_once(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        inputs: [Vec<(String, Value)>; 2],
    ) -> Going<Vec<PlatformReply>> {
        let [first, second] = inputs;
        let first = self.request(who, action, first).to_bytes()?;
        let second = self.request(who, action, second).to_bytes()?;
        let answers = self.answers_to(log, &[first, second])?;
        let mut replies = vec![];
        for answer in &answers {
            replies.push(PlatformReply::from_bytes(answer)?);
        }
        Ok(replies)
    }

    /// An ask that must commit: where, what it said it made, and the commit itself.
    pub fn applied(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Going<(CommitRecord, BTreeMap<Name, Value>)> {
        match self.ask(log, who, action, input)? {
            PlatformReply::Applied { position, made, .. } => Ok((self.commit_at(log, position)?, made)),
            other => Err(Stop::Said(format!(
                "{} by {:?} on {log} had to commit, and got {other:?}",
                action.word(),
                who.principal
            ))),
        }
    }

    /// The commits of a log as its holder has them.
    pub fn commits(&mut self, log: &str) -> Going<Vec<CommitRecord>> {
        // Any answer has the rows read at that moment, whatever it says.
        self.ask(log, &the_platform(), PlatformAction::ReadVaultEntry, vec![])?;
        let rows = self.checks.answered_logs.get(log).cloned().unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    /// The commit an answer named. A holder can stop or hand its log on right after it answers, so the rows are read
    /// again from whoever answers next.
    pub fn commit_at(&mut self, log: &str, position: u64) -> Going<CommitRecord> {
        for _ in 0..READS {
            let found = self
                .commits(log)?
                .into_iter()
                .find(|commit| commit.position == position);
            if let Some(commit) = found {
                return Ok(commit);
            }
        }
        Err(Stop::Said(format!(
            "{log} holds no commit at the position its answer named, {position}"
        )))
    }

    /// An ask that must be refused, with its log as it was, and why.
    pub fn refused(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Going<PlatformRefusal> {
        let before = self.commits(log)?.len();
        let reply = self.ask(log, who, action, input)?;
        let PlatformReply::Refused { reason, .. } = reply else {
            return Err(Stop::Said(format!(
                "{} by {:?} on {log} had to be refused, and got {reply:?}",
                action.word(),
                who.principal
            )));
        };
        let after = self.commits(log)?.len();
        holds(before == after, || {
            format!(
                "{} by {:?} was refused as {reason:?} and took {log} from {before} commits to {after}",
                action.word(),
                who.principal
            )
        })?;
        Ok(reason)
    }

    // ---- what a tenant and an app are made of ----

    /// A tenant, with its bindings, each claimed and bound as the platform does.
    pub fn tenant(&mut self, title: &str) -> Going<TenantMade> {
        let (_, made) = self.applied(CLUSTER_LOG, &the_platform(), PlatformAction::CreateTenant, vec![])?;
        let id = made.get(&name(field::TENANT)).and_then(tenant_in);
        let log = made.get(&name(field::LOG));
        let (Some(id), Some(Value::Text(log))) = (id, log) else {
            return Err(Stop::Said(format!(
                "a new tenant's answer names no id or no log: {made:?}"
            )));
        };
        let pair = |issuer: &str, audience: &str| IssuerAudience {
            issuer: format!("https://{title}.example/{issuer}"),
            audience: audience.to_owned(),
        };
        let tenant = TenantMade {
            id,
            log: log.to_string(),
            people: pair("people", "records"),
            managing: pair("control", "apps"),
            plain: pair("uploads", "records"),
        };
        self.bind(&tenant, &tenant.people.clone(), true, false)?;
        self.bind(&tenant, &tenant.managing.clone(), false, true)?;
        self.bind(&tenant, &tenant.plain.clone(), false, false)?;
        Ok(tenant)
    }

    fn bind(&mut self, tenant: &TenantMade, pair: &IssuerAudience, people: bool, manages: bool) -> Going<()> {
        let (claim, _) = self.applied(
            CLUSTER_LOG,
            &the_platform(),
            PlatformAction::ClaimPair,
            input([
                (field::ISSUER, text(&pair.issuer)),
                (field::AUDIENCE, text(&pair.audience)),
                (field::TENANT, tenant_value(tenant.id)),
            ]),
        )?;
        let key = Value::Record(temper_ir::sorted::SortedMap::from([
            (name("kid"), text("k1")),
            (name("crv"), text("P-256")),
            (name("x"), text(POINT.0)),
            (name("y"), text(POINT.1)),
        ]));
        self.applied(
            &tenant.log,
            &the_platform(),
            PlatformAction::BindIssuer,
            input([
                (field::ISSUER, text(&pair.issuer)),
                (field::AUDIENCE, text(&pair.audience)),
                (field::KEYS, Value::List(vec![key])),
                (field::SIGNS_PEOPLE_IN, Value::Bool(people)),
                (field::MANAGES_APPS, Value::Bool(manages)),
                (field::CLAIM_POSITION, number(claim.position)),
            ]),
        )?;
        Ok(())
    }

    /// An app a person of this tenant makes, with its data key in the key table on the store.
    pub fn app(&mut self, tenant: &TenantMade, readable: &str) -> Going<AppMade> {
        let (commit, made) = self.applied(
            &tenant.log,
            &person("ann", &tenant.people),
            PlatformAction::CreateApp,
            input([(field::READABLE_NAME, text(readable))]),
        )?;
        let id = made.get(&name(field::APP)).and_then(app_in);
        let Some(id) = id else {
            return Err(Stop::Said(format!("a new app's answer names no id: {made:?}")));
        };
        let journaled = commit.outside_changes()?;
        let journaled = journaled
            .iter()
            .find(|one| matches!(one.change(), OutsideChange::KeyMade { .. }));
        let Some(journaled) = journaled else {
            return Err(Stop::Said("a new app's commit journals no data key".to_owned()));
        };
        let OutsideChange::KeyMade { key } = journaled.change() else {
            return Err(Stop::Said("a new app's commit journals no data key".to_owned()));
        };
        let data_key = key.clone();
        let vault = self.vault();
        self.on_the_store("storing an app's data key", || vault.make_key(journaled))?;
        Ok(AppMade {
            id,
            data_key,
            log: tenant.log.clone(),
        })
    }

    /// The vault's step as a task of a node, tried again if a fault of the seed's or a node's death ended it. Each
    /// go is the same step, on the store as it now stands.
    fn on_the_store<T, F: Future<Output = Result<T, VaultFailed>>>(
        &mut self,
        what: &str,
        mut step: impl FnMut() -> F,
    ) -> Going<T> {
        for _ in 0..ATTEMPTS {
            let Some(ended) = self.sim.run_task(step(), &mut self.checks)? else {
                continue;
            };
            match ended {
                Ok(done) => return Ok(done),
                Err(VaultFailed::Store(_)) => {}
                Err(failed) => return Err(Stop::Said(format!("{what} had to work, and it said {failed:?}"))),
            }
        }
        Err(Stop::Said(format!("{what} ended in no go of {ATTEMPTS}")))
    }

    // ---- the vault ----

    /// A person's or the platform's write of a key: the move, and then the value sealed on its word.
    pub fn write_key(
        &mut self,
        who: &Caller,
        app: &AppMade,
        (user, handle): (Option<&str>, &str),
        expected: u64,
        value: &Canary,
    ) -> Going<Written> {
        let (commit, made) = self.applied(
            &app.log,
            who,
            PlatformAction::WriteVaultKey,
            app.write_input(user, handle, expected),
        )?;
        let version = made.get(&name(field::VERSION)).and_then(number_in);
        holds(version == Some(commit.position), || {
            format!("a write at {} said its version is {version:?}", commit.position)
        })?;
        self.seal_on_its_word(&commit, handle, value)
    }

    /// The value sealed on the word of the commit that names it.
    pub fn seal_on_its_word(&mut self, commit: &CommitRecord, handle: &str, value: &Canary) -> Going<Written> {
        let journaled = commit.outside_changes()?;
        let [journaled]: &[Journaled; 1] = journaled.as_slice().try_into().map_err(|_| {
            Stop::Said(format!(
                "a write's commit has to journal one change, and it journals {}",
                journaled.len()
            ))
        })?;
        let OutsideChange::VaultSealed { key } = journaled.change() else {
            return Err(Stop::Said(format!(
                "a write's commit journals {:?}",
                journaled.change()
            )));
        };
        let key = key.clone();
        let vault = self.vault();
        let secret = presented(name(handle), value.plain().to_vec());
        self.on_the_store("sealing a value", || vault.write(journaled, &secret))?;
        Ok(Written {
            key,
            version: commit.position,
        })
    }

    /// What a fresh vault says of this key at this version, tried again past the seed's faults.
    pub fn read_key(&mut self, key: &VaultKey, version: u64) -> Going<Result<Secret, VaultFailed>> {
        let vault = self.vault();
        self.read_by(&vault, key, version)
    }

    pub fn read_by(
        &mut self,
        vault: &Vault<RootKey>,
        key: &VaultKey,
        version: u64,
    ) -> Going<Result<Secret, VaultFailed>> {
        for _ in 0..ATTEMPTS {
            let Some(ended) = self.sim.run_task(vault.read(key, version), &mut self.checks)? else {
                continue;
            };
            if !matches!(ended, Err(VaultFailed::Store(_))) {
                return Ok(ended);
            }
        }
        Err(Stop::Said(format!(
            "a read of {} ended in no go of {ATTEMPTS}",
            key.text()
        )))
    }

    /// This key at this version opens as this value, under its name, and as no other.
    pub fn opens_as(&mut self, written: &Written, handle: &str, value: &Canary) -> Going<Secret> {
        let read = self.read_key(&written.key, written.version)?;
        let secret = read.map_err(|failed| {
            Stop::Said(format!(
                "{} at version {} had to open, and it said {failed:?}",
                written.key.text(),
                written.version
            ))
        })?;
        holds(secret.handle() == &name(handle), || {
            format!("{} opened under the handle {:?}", written.key.text(), secret.handle())
        })?;
        let same = matches(&presented(name(handle), value.plain().to_vec()), &secret);
        holds(same, || format!("{} opened as another value", written.key.text()))?;
        Ok(secret)
    }

    /// What this key at this version says, which must not be a value: with what `refusal` says it may say.
    pub fn does_not_open(
        &mut self,
        vault: &Vault<RootKey>,
        (key, version): (&VaultKey, u64),
        why: &str,
    ) -> Going<VaultFailed> {
        match self.read_by(vault, key, version)? {
            Ok(_) => Err(Stop::Said(format!("{} at {version} opened, and {why}", key.text()))),
            Err(failed) => Ok(failed),
        }
    }

    /// The version a log says this key is at.
    pub fn version_read(&mut self, app: &AppMade, user: Option<&str>, handle: &str) -> Going<u64> {
        let reply = self.ask(
            &app.log,
            &the_platform(),
            PlatformAction::ReadVaultEntry,
            app.key_input(user, handle),
        )?;
        let PlatformReply::Found { fact, .. } = reply else {
            return Err(Stop::Said(format!(
                "a read of the vault's {handle} had to find it, and got {reply:?}"
            )));
        };
        let version = fact.get(&name(field::VERSION)).and_then(number_in);
        version.ok_or_else(|| Stop::Said(format!("a read of the vault's {handle} names no version: {fact:?}")))
    }

    /// The node that holds this log, by its longest copy.
    pub fn holder(&self, log: &str) -> Going<Option<u64>> {
        let world = self.sim.world();
        let mut best: Option<(usize, u64)> = None;
        for node in world.nodes() {
            if node.ready(log) {
                let held = node
                    .rows(log, LOG_PREFIX)
                    .map_err(Stop::Said)?
                    .map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    /// The faults end, every node is up, and leases left behind have run out.
    pub fn faults_over(&mut self) -> Going<()> {
        self.sim.quiet(&mut self.checks)?;
        Ok(())
    }

    /// The node goes, its disk with it, and time passes until its lease has run out. It comes back blank.
    pub fn loses(&mut self, node: u64) -> Going<()> {
        self.sim.apply(Step::LoseNode(node), &mut self.checks)?;
        let others: Vec<u64> = [1, 2, 3].into_iter().filter(|other| *other != node).collect();
        self.sim.pass(LEASE_PASSED_MS, &others, &mut self.checks)?;
        self.sim.apply(Step::Boot(node), &mut self.checks)?;
        self.sim.drive(&mut self.checks, |_| true, |_| false)?;
        Ok(())
    }

    // ---- the door ----

    /// One keyed call through the door as a task of a node, however it ends, and what it gave back. A node's death
    /// ends it with nothing.
    pub fn with_key(&mut self, descriptor: &EffectDescriptor<'_>, key: &Secret) -> Going<Option<Outcome>> {
        let ended = self
            .sim
            .run_task(self.door.call_with_key(descriptor, key), &mut self.checks)?;
        if let Some(outcome) = &ended {
            self.checks
                .look("what a keyed call gave back", said_of(outcome).as_bytes())
                .map_err(Stop::Said)?;
        }
        self.look_at_everything()?;
        Ok(ended)
    }

    /// One call with no key through the door, and what it gave back. It is tried again past the seed's faults.
    pub fn without_key(&mut self, descriptor: &EffectDescriptor<'_>) -> Going<(Outcome, Vec<Heard>)> {
        for _ in 0..ATTEMPTS {
            let faults = self.outside.faults();
            let before = self.outside.heard().len();
            let Some(outcome) = self.sim.run_task(self.door.call(descriptor), &mut self.checks)? else {
                continue;
            };
            self.checks
                .look("what a call gave back", said_of(&outcome).as_bytes())
                .map_err(Stop::Said)?;
            if matches!(outcome, Outcome::Failed(_) | Outcome::Unknown(_)) && self.outside.faults() > faults {
                continue;
            }
            let mut heard = self.outside.heard();
            let heard = heard.split_off(before);
            return Ok((outcome, heard));
        }
        Err(Stop::Said(format!("no go at a call ended in {ATTEMPTS} attempts")))
    }

    // ---- the scan ----

    /// What a door or a log said on its way to an answer holds no form of a secret.
    pub fn scan_said(&self, said: &str) -> Going<()> {
        self.checks
            .look("what a door or a log said", said.as_bytes())
            .map_err(Stop::Said)
    }

    /// Every request a far side has read since the last look. A key is only where it was declared to go: on the
    /// destination it is bound to, in its one header, behind its prefix, and that header's value is the whole of
    /// what it may be in. Anything else any far side heard, the store included, holds no form of it.
    fn look_at_what_was_heard(&mut self) -> Going<()> {
        let heard = self.outside.heard();
        for request in heard.iter().skip(self.heard_looked_at) {
            let at = format!("what {} heard", request.reached);
            self.checks
                .look(&format!("the target {at}"), request.target.as_bytes())
                .map_err(Stop::Said)?;
            self.checks
                .look(&format!("the body {at}"), &request.body)
                .map_err(Stop::Said)?;
            for (header, value) in &request.headers {
                let declared = request.reached.ip() == API_ADDRESS && header == KEY_HEADER;
                if declared {
                    let rest = value.strip_prefix(KEY_PREFIX).unwrap_or(value);
                    let is_a_key = self
                        .checks
                        .canaries
                        .iter()
                        .any(|canary| canary.plain() == rest.as_bytes());
                    holds(is_a_key || self.checks.look("", value.as_bytes()).is_ok(), || {
                        format!("the declared header at {at} holds more than a key: {value}")
                    })?;
                    continue;
                }
                self.checks
                    .look(&format!("the header {header} {at}"), value.as_bytes())
                    .map_err(Stop::Said)?;
            }
        }
        self.heard_looked_at = heard.len();
        Ok(())
    }

    /// Every other byte the run can read: every row on every node, every object in the bucket, every object on the
    /// store, and the lines a log of the run holds.
    pub fn look_at_everything(&mut self) -> Going<()> {
        self.look_at_what_was_heard()?;
        let world = self.sim.world();
        for node in world.nodes() {
            for actor in node.actors() {
                if let Ok(Some(rows)) = node.rows(&actor, &[]) {
                    let at = format!("{actor} on node {}", node.id());
                    self.checks.look_at_rows(&at, &rows).map_err(Stop::Said)?;
                }
            }
        }
        for (object, bytes) in self.sim.stored_objects() {
            self.checks
                .look(&format!("the bucket's {object}"), &bytes)
                .map_err(Stop::Said)?;
        }
        for (target, bytes) in self.outside.objects() {
            self.checks
                .look(&format!("the store's {target}"), target.as_bytes())
                .map_err(Stop::Said)?;
            self.checks
                .look(&format!("the store's {target}"), &bytes)
                .map_err(Stop::Said)?;
        }
        for line in self.sim.protocol_log() {
            self.checks
                .look("a line of the run's log", line.as_bytes())
                .map_err(Stop::Said)?;
        }
        Ok(())
    }

    /// How the scenario went, with one last look over all of it.
    pub fn finish(mut self, went: Going<()>) -> Ending {
        let went = went
            .and_then(|()| self.look_at_everything())
            .and_then(|()| self.sim.self_check().map_err(Stop::Said));
        let trace = folded(&[self.sim.trace_hash(), self.outside.trace()]);
        match went {
            Ok(()) => Ending::passed(trace),
            Err(Stop::Said(said)) => Ending::failed(trace, said),
            Err(Stop::Sim(failure)) => {
                Ending::failed(trace, format!("transition {}: {}", failure.transition, failure.message))
            }
        }
    }
}

/// A run of this seed, or the ending of one that did not boot.
pub fn run_with(seed: u64, scenario: impl FnOnce(&mut Run) -> Going<()>) -> Ending {
    match Run::start(seed) {
        Ok(mut run) => {
            let went = scenario(&mut run);
            run.finish(went)
        }
        Err(Stop::Sim(failure)) => Ending::failed(failure.trace, format!("a run did not boot: {}", failure.message)),
        Err(Stop::Said(said)) => Ending::failed(String::new(), said),
    }
}
