//! Pure request handling for the first routes: what a request is, who is calling, which moves it makes and what its
//! caller hears. Nothing here touches the network, a clock or a process. [`Api::begin`] looks at what arrived and
//! either answers or says what to do next, and whoever runs it moves the bytes and comes back with what happened, by
//! [`Api::heard`] for an actor's reply and [`Api::admitted`] for the install gate's verdict.
//!
//! The routes are `POST /tenants` and `POST /tenants/<id>/issuers`, under the platform's credential alone, and
//! `POST /apps`, `POST /apps/<id>/bundles`, `POST /apps/<id>/decisions` and
//! `POST /apps/<id>/tdata/<Set>('<id>')/App.<Action>`, never under it.
//! `GET /apps/<id>/tdata/<Set>('<id>')` reads one record, and `GET /apps/<id>/tdata/<Set>('<id>')/history`, with
//! `after` and `most` in its query, one page of its history (S-READ-05). Anything else is a typed refusal. A move's
//! answer is its receipt or its typed outcome and holds no record data, and a read's holds only what the read door
//! minted for its caller, which this crate can't make: it has only the bytes that came back (S-READ-01). `GET /status`
//! and `GET /status/<id>` are the platform's alone ([`status`]).
//!
//! Who a caller is comes from the door alone, `temper_kernel::caller`, and each scope's name comes from the platform
//! log that holds it, as the handle of its create move wrote it, so no text from a request picks a scope: an id a
//! caller's tenant has not made is no app to it.
//!
//! What is thin here, and which unit thickens it, is in `docs/NOT-WIRED.md`.
#![forbid(unsafe_code)]

pub mod http;
mod json;
mod refusal;
mod route;
mod status;

use temper_ir::encoding::write_u64;
use temper_ir::hash::{bundle_hash, sha256};
use temper_ir::json::{Json, to_json};
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::{
    Bytes, Count, DepthLeft, IDEMPOTENCY_KEY, Limit, PROPOSALS_OF_ONE_REQUEST, RECURSION, REQUEST_BODY,
};
use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::caller::{
    ActsIn, Arrival, CallerDoor, CallerRefusal, Verification, VerifiedCaller, Verifying, VerifyingAsk, platform_read,
};
use temper_kernel::claims::{ClaimedMove, TaskStep};
use temper_kernel::commit::{MoveReply, MoveRequest, PlatformPosition};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlRefusal, ControlReply, ControlRequest};
use temper_kernel::history::{HistoryCursor, HistoryOutcome, HistoryPage, HistoryRequest, history_outcome};
use temper_kernel::outcome::{
    CallEnded, FailureCode, ReadOutcome, ReadRequest, WriteOutcome, heard_refusal, read_outcome, write_outcome,
};
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformReply, PlatformRequest, app_value, field, is_a_key_set, tenant_value,
};
use temper_kernel::refusal::Asked;
use temper_kernel::seal::{KeyMaterial, Nonce, NonceBytes};
use temper_kernel::status::NodeReport;

use crate::json::{as_value, object, parse, quoted, written};
use crate::refusal::{Status, answer, of_caller, of_move, of_platform, refused, refused_for, telling, unavailable};
use crate::route::{PageAsked, Route, route_of};
pub use crate::status::{NodeAsk, NodeHeard};
use crate::status::{StatusAsked, StatusAt};

/// The header a write's key comes in (S-COMMIT-03).
const IDEMPOTENCY_HEADER: &str = "idempotency-key";
/// What a bundle's answer says of whether every node has adopted its deploy, the barrier having answered it.
const CONFIRMED: &str = "true";
const NOT_YET_CONFIRMED: &str = "false";
/// What is left of a bounded retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Attempts {
    left: u64,
}

impl Attempts {
    const fn of(limit: Limit<Count>) -> Self {
        Self { left: limit.value().0 }
    }

    fn spend(self) -> Option<Self> {
        self.left.checked_sub(1).map(|left| Self { left })
    }
}

/// What the shell read off the wire. None of it is trusted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: String,
    /// The path as it came, percent-encoding and all.
    pub path: String,
    /// Every header as it came, in any case and any number.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What the caller hears. A refusal's body is a JSON object with its typed `code`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiAnswer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// One thing to ask of one actor on the way to an answer, sent as these bytes to the actor by this name, once this long
/// has passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub actor: String,
    pub body: Vec<u8>,
    pub wait_ms: u64,
    at: Box<At>,
}

/// A bundle for the install gate, which runs outside this program (C-15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitting {
    pub bundle: Vec<u8>,
    /// Where the gate's store for this app is: what every name of the app starts with, since a bundle names no app.
    pub store: String,
    proposal: Box<Proposing>,
}

impl Asking {
    /// What this asks of the node that runs this API, if that is who it asks. A shell answers it by [`Api::reported`] or
    /// [`Api::changed`], and every other ask by sending it to its actor.
    pub fn of_the_node(&self) -> Option<NodeAsk> {
        if let At::Status(at) = self.at.as_ref() {
            at.of_the_node()
        } else {
            None
        }
    }

    /// Whether what a node heard can have moved what this wait reads, for an ask of [`NodeAsk::Change`].
    pub fn moved_by(&self, heard: &NodeHeard<'_>) -> bool {
        if let At::Status(StatusAt::Change(waiting)) = self.at.as_ref() {
            match heard {
                NodeHeard::Start(actor) => waiting.moved_by_start_of(actor),
                NodeHeard::Commit(actor) => waiting.moved_by_commit_of(actor),
                NodeHeard::NodeWent => true,
            }
        } else {
            false
        }
    }
}

/// What happens next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    Ask(Asking),
    Admit(Admitting),
    Done(ApiAnswer),
}

/// What a request asks for, once its shape has been read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Job {
    MakeTenant {
        key: u64,
    },
    Bind {
        key: u64,
        tenant: TenantId,
        binding: Binding,
    },
    MakeApp {
        key: u64,
        readable: String,
        nonce: NonceBytes,
    },
    Propose {
        app: AppId,
        key: String,
        bundle: Vec<u8>,
    },
    AskDecision {
        app: AppId,
        asked: Asked,
        record: OpaqueId,
    },
    Move {
        app: AppId,
        actor: ActorId,
        request: Vec<(String, Value)>,
        record: String,
        action: Name,
        key: String,
    },
    Read {
        app: AppId,
        actor: ActorId,
        set: Name,
        record: String,
        page: Option<PageAsked>,
    },
    Status(Box<StatusAsked>),
}

/// What binds a pair: what the tenant's log takes beside the claim's position.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Binding {
    issuer: Value,
    audience: Value,
    input: Vec<(String, Value)>,
}

/// A proposal on its way through the gate.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Proposing {
    control: String,
    principal: Principal,
    key: String,
    hash: String,
    bundle: Vec<u8>,
    /// What this proposal is built on.
    parent: String,
    /// The position of its row in the control log, once it has one.
    position: u64,
    tries: Attempts,
    /// How many proposals of this request have ended unknown, which names the next.
    ended_unknown: u64,
}

/// What a reply goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Verifying {
        door: VerifyingAsk,
        job: Job,
    },
    MakingTenant,
    Claiming {
        key: u64,
        principal: Principal,
        binding: Binding,
    },
    Binding,
    MakingApp {
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    },
    RecordingIdentity {
        first: ApiAnswer,
    },
    AppToChange {
        principal: Principal,
        key: String,
        bundle: Vec<u8>,
    },
    PointerOfProposal {
        proposing: Box<Proposing>,
    },
    Proposed {
        proposing: Box<Proposing>,
    },
    EndingAdmission {
        proposing: Box<Proposing>,
    },
    Deploying {
        proposing: Box<Proposing>,
    },
    DeployAnswer {
        proposing: Box<Proposing>,
    },
    AppToMove {
        moving: Box<Moving>,
    },
    PointerOfMove {
        moving: Box<Moving>,
        actors: String,
    },
    Moving(Box<MoveTask>),
    AppToAsk {
        principal: Principal,
        asked: Asked,
        record: OpaqueId,
    },
    AskedDecision,
    AppToRead {
        reading: Box<Reading>,
    },
    PointerOfRead {
        reading: Box<Reading>,
        actors: String,
    },
    Reading {
        actor: String,
        bundle: String,
    },
    ReadingHistory {
        actor: String,
        bundle: String,
    },
    Status(StatusAt),
}

/// A move on its actor, as the node-local task that claims what it has to first and then commits it (S-COMMIT-04).
#[derive(Clone, Debug, PartialEq, Eq)]
struct MoveTask {
    task: ClaimedMove,
    /// What every actor of its app is called under.
    actors: String,
    /// What its caller's receipt names.
    actor: String,
    bundle: String,
}

/// A read on its way to its actor, which is where the door decides it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    principal: Principal,
    actor: ActorId,
    set: Name,
    record: String,
    page: Option<PageAsked>,
}

/// A move on its way to its actor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Moving {
    principal: Principal,
    read: Vec<PlatformPosition>,
    actor: ActorId,
    request: Vec<(String, Value)>,
    record: String,
    action: Name,
    key: String,
}

fn asking(actor: String, body: Vec<u8>, at: At) -> Turn {
    Turn::Ask(Asking {
        actor,
        body,
        wait_ms: 0,
        at: Box::new(at),
    })
}

fn done(answer: ApiAnswer) -> Turn {
    Turn::Done(answer)
}

fn undeclared_route() -> Turn {
    done(refused(Status::NotFound, "undeclared_route"))
}

fn malformed_body() -> Turn {
    done(refused(Status::Malformed, "malformed_body"))
}

fn not_allowed() -> Turn {
    done(refused(Status::NotAllowed, "not_allowed"))
}

/// What goes into a digest, framed by its count so that two parts can't read as one.
fn frame(part: &[u8], framed: &mut Vec<u8>) {
    write_u64(u64::try_from(part.len()).unwrap_or(u64::MAX), framed);
    framed.extend_from_slice(part);
}

/// A key for a platform log: a digest of what a request asks, so a repeat of it is the same move. A platform log's
/// keys are numbers.
fn platform_key(what: &[&[u8]]) -> u64 {
    let mut framed = Vec::new();
    for part in what {
        frame(part, &mut framed);
    }
    let digest = sha256(&framed).0;
    let mut bytes = [0; size_of::<u64>()];
    for (to, from) in bytes.iter_mut().zip(digest) {
        *to = from;
    }
    u64::from_be_bytes(bytes)
}

/// The caller's key, of which one is a request's only key, if it came with one the limit takes.
fn key_of(request: &ApiRequest) -> Option<String> {
    let mut values = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(IDEMPOTENCY_HEADER))
        .map(|(_, value)| value.trim());
    let key = values.next()?;
    let length = Bytes(u64::try_from(key.len()).unwrap_or(u64::MAX));
    (values.next().is_none() && !key.is_empty() && IDEMPOTENCY_KEY.within(length).is_ok()).then(|| key.to_owned())
}

/// The fields of a request's JSON object, if it is one.
fn fields_of(body: &[u8]) -> Option<Vec<(String, Json)>> {
    match parse(body)? {
        Json::Object(fields) => Some(fields),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

/// Text with something in it.
fn some_text(value: Json) -> Option<String> {
    match value {
        Json::Text(text) if !text.trim().is_empty() => Some(text),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => None,
    }
}

/// What a binding's request says, checked as far as a binding is ever refused for what it holds, so what can't be
/// bound claims nothing (S-AUTH-02).
fn binding_of(body: &[u8]) -> Option<Binding> {
    let mut issuer = None;
    let mut audience = None;
    let mut keys = None;
    let mut marks = Vec::new();
    for (name, value) in fields_of(body)? {
        match name.as_str() {
            field::ISSUER => issuer = Some(some_text(value)?),
            field::AUDIENCE => audience = Some(some_text(value)?),
            field::KEYS => keys = Some(as_value(value)?),
            field::SIGNS_PEOPLE_IN | field::MANAGES_APPS => match value {
                Json::Bool(set) => marks.push((name, Value::Bool(set))),
                Json::Null | Json::Number(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => return None,
            },
            _ => return None,
        }
    }
    let keys = keys.filter(is_a_key_set)?;
    let (issuer, audience) = (Value::Text(issuer?.into()), Value::Text(audience?.into()));
    let mut input = vec![
        (field::ISSUER.to_owned(), issuer.clone()),
        (field::AUDIENCE.to_owned(), audience.clone()),
        (field::KEYS.to_owned(), keys),
    ];
    input.extend(marks);
    Some(Binding {
        issuer,
        audience,
        input,
    })
}

/// A new app's one input, which names no owner: its readable name, and nothing else is taken (S-TENANT-09).
fn readable_name_of(body: &[u8]) -> Option<String> {
    let mut fields = fields_of(body)?;
    let (name, value) = fields.pop()?;
    (fields.is_empty() && name == field::READABLE_NAME).then_some(())?;
    some_text(value)
}

/// A move's input, as its action's schema will read it.
fn input_of(body: &[u8]) -> Option<Vec<(String, Value)>> {
    fields_of(body)?
        .into_iter()
        .map(|(name, value)| Some((name, as_value(value)?)))
        .collect()
}

/// What an ask names: a move of one action or a read of one record type, and one record. Nothing else is an ask.
fn ask_of(body: &[u8]) -> Option<(Asked, OpaqueId)> {
    let (mut asked, mut record) = (None, None);
    for (key, value) in fields_of(body)? {
        let text = some_text(value)?;
        match (key.as_str(), &asked, &record) {
            ("action", None, _) => {
                asked = Some(Asked::Move {
                    action: Name::parse(&text).ok()?,
                })
            }
            ("read", None, _) => {
                asked = Some(Asked::Read {
                    record: Name::parse(&text).ok()?,
                })
            }
            ("record", _, None) => record = Some(OpaqueId::new(text)),
            _ => return None,
        }
    }
    Some((asked?, record?))
}

fn text_of(fact: &std::collections::BTreeMap<Name, Value>, word: &str) -> Option<String> {
    if let Value::Text(text) = fact.get(&Name::parse(word).ok()?)? {
        Some(text.to_string())
    } else {
        None
    }
}

/// A platform log's reply, or `None` if none came or it does not read.
fn platform_reply(reply: Option<&[u8]>) -> Option<PlatformReply> {
    PlatformReply::from_bytes(reply?).ok()
}

/// A control actor's reply, or `None` if none came or it does not read.
fn control_reply(reply: Option<&[u8]>) -> Option<ControlReply> {
    ControlReply::from_bytes(reply?).ok()
}

/// What a caller hears of a control actor's refusal.
fn of_control(reason: &ControlRefusal) -> ApiAnswer {
    match reason {
        ControlRefusal::Caller => refused(Status::NotAllowed, "not_allowed"),
        ControlRefusal::NoSuchProposal => refused(Status::NotFound, "no_such_proposal"),
        ControlRefusal::NotAdmitted => refused(Status::Refused, "not_admitted"),
        ControlRefusal::NotCompiled => refused(Status::Refused, "not_compiled"),
        ControlRefusal::KeyConflict => refused(Status::Conflict, "key_conflict"),
        ControlRefusal::CouldNotRun { .. } => unavailable(),
    }
}

/// A key for the control log, which holds it whole: a digest of the caller's key and what this is the key of, so a
/// caller's key that names a proposal names no deploy, and a retry of either finds it.
fn control_key(key: &str, what: &str, attempt: u64) -> String {
    let mut framed = Vec::new();
    frame(key.as_bytes(), &mut framed);
    frame(what.as_bytes(), &mut framed);
    write_u64(attempt, &mut framed);
    sha256(&framed).hex()
}

/// A page of history as its answer says it, or `None` if a value goes deeper than a value may. Each value is written
/// from the top of that limit, so a move holds what a read of its record could.
fn page_answer(page: &HistoryPage, bundle: &str) -> Option<ApiAnswer> {
    let form = |value: Value| {
        written(
            &to_json(&value, DepthLeft::of(RECURSION)).ok()?,
            DepthLeft::of(RECURSION),
        )
    };
    let or_null = |position: Option<u64>| position.map_or_else(|| "null".to_owned(), |position| position.to_string());
    let mut moves = Vec::new();
    for one in &page.moves {
        let parts = object(&[
            ("position", one.position.to_string()),
            ("action", quoted(one.action.as_str())),
            ("time", form(Value::Time(one.time.clone()))?),
            ("fields", form(Value::Record(one.fields.clone().into()))?),
        ]);
        moves.push(String::from_utf8(parts).ok()?);
    }
    let reach = match &page.reach {
        Some(reach) => String::from_utf8(object(&[
            ("since", form(Value::Time(reach.since.clone()))?),
            ("oldest", or_null(reach.oldest)),
        ]))
        .ok()?,
        None => "null".to_owned(),
    };
    Some(answer(
        Status::Done,
        &[
            ("actor", quoted(&page.reflects.actor)),
            ("position", page.reflects.position?.to_string()),
            ("bundle", quoted(bundle)),
            ("moves", format!("[{}]", moves.join(","))),
            ("next", or_null(page.next.map(|next| next.after))),
            ("reach", reach),
            ("end_of_window", page.end_of_window.is_some().to_string()),
        ],
    ))
}

/// The API of one cluster. It holds nothing about a request between its turns.
pub struct Api {
    door: CallerDoor,
}

impl Api {
    pub const fn new(root_key: KeyMaterial) -> Self {
        Self {
            door: CallerDoor::new(root_key),
        }
    }

    /// A request arrives, at this time, with a nonce for anything it may seal.
    pub fn begin(&self, request: &ApiRequest, now_ms: u64, nonce: &Nonce) -> Turn {
        let route = route_of(&request.method, &request.path);
        let arrival = Arrival {
            headers: request.headers.clone(),
            named_tenants: Vec::new(),
            route_owner: None,
            app: route.as_ref().and_then(Route::app),
            from_node: None,
        };
        let first = self.door.begin(&arrival, now_ms);
        // What a request's headers can't all mean is refused on any route.
        if let Verifying::Done(Verification::Refused(
            reason @ (CallerRefusal::TwoAuthorizations | CallerRefusal::TenantHeadersDisagree),
        )) = first
        {
            return done(of_caller(reason));
        }
        let Some(route) = route else {
            return undeclared_route();
        };
        let body_bytes = Bytes(u64::try_from(request.body.len()).unwrap_or(u64::MAX));
        if REQUEST_BODY.within(body_bytes).is_err() {
            return done(refused(Status::Malformed, "body_past_its_limit"));
        }
        if let Route::Status { app, after } = route {
            if !request.body.is_empty() {
                return malformed_body();
            }
            let asked = StatusAsked {
                app,
                after,
                request: request.clone(),
            };
            return self.go_on_from(first, Job::Status(Box::new(asked)), now_ms);
        }
        // A read is no write, and has no key to repeat under.
        let key = if matches!(route, Route::Read { .. }) {
            Some(String::new())
        } else {
            key_of(request)
        };
        let Some(key) = key else {
            return done(refused(Status::Malformed, "no_idempotency_key"));
        };
        let Some(job) = Self::job_of(route, key, request, nonce) else {
            return malformed_body();
        };
        self.go_on_from(first, job, now_ms)
    }

    /// What a request asks for, if what it holds is what its route takes.
    fn job_of(route: Route, key: String, request: &ApiRequest, nonce: &Nonce) -> Option<Job> {
        let body = request.body.as_slice();
        let numbered = platform_key(&[key.as_bytes(), request.path.as_bytes(), body]);
        Some(match route {
            Route::MakeTenant => {
                fields_of(body)?.is_empty().then_some(())?;
                Job::MakeTenant { key: numbered }
            }
            Route::BindIssuer { tenant } => Job::Bind {
                key: numbered,
                tenant,
                binding: binding_of(body)?,
            },
            Route::MakeApp => Job::MakeApp {
                key: numbered,
                readable: readable_name_of(body)?,
                nonce: nonce.0,
            },
            Route::ProposeBundle { app } => {
                (!body.is_empty()).then_some(())?;
                Job::Propose {
                    app,
                    key,
                    bundle: body.to_vec(),
                }
            }
            Route::AskDecision { app } => {
                let (asked, record) = ask_of(body)?;
                Job::AskDecision { app, asked, record }
            }
            Route::Move {
                app,
                record,
                actor,
                action,
            } => Job::Move {
                app,
                actor,
                request: input_of(body)?,
                record,
                action,
                key,
            },
            Route::Read {
                app,
                set,
                record,
                actor,
                page,
            } => {
                body.is_empty().then_some(())?;
                Job::Read {
                    app,
                    actor,
                    set,
                    record,
                    page,
                }
            }
            Route::Status { .. } => return None,
        })
    }

    /// Goes on from what the door said so far.
    fn go_on_from(&self, verifying: Verifying, job: Job, now_ms: u64) -> Turn {
        match verifying {
            Verifying::Ask(door) => {
                let (actor, body) = (door.log.clone(), door.body.clone());
                asking(actor, body, At::Verifying { door, job })
            }
            Verifying::Done(Verification::Refused(reason)) => done(of_caller(reason)),
            Verifying::Done(Verification::Unavailable) => done(unavailable()),
            Verifying::Done(Verification::Verified(caller)) => self.verified(*caller, job, now_ms),
        }
    }

    /// Who is calling is known: this request's first move or read.
    fn verified(&self, caller: VerifiedCaller, job: Job, _now_ms: u64) -> Turn {
        match job {
            Job::MakeTenant { key } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let asked = PlatformRequest {
                    key,
                    action: PlatformAction::CreateTenant,
                    input: Vec::new(),
                    principal: caller.principal,
                    verified_under: None,
                };
                Self::ask_log(CLUSTER_LOG, &asked, At::MakingTenant)
            }
            Job::Bind { key, tenant, binding } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let asked = PlatformRequest {
                    key,
                    action: PlatformAction::ClaimPair,
                    input: vec![
                        (field::ISSUER.to_owned(), binding.issuer.clone()),
                        (field::AUDIENCE.to_owned(), binding.audience.clone()),
                        (field::TENANT.to_owned(), tenant_value(tenant)),
                    ],
                    principal: caller.principal.clone(),
                    verified_under: None,
                };
                let at = At::Claiming {
                    key,
                    principal: caller.principal,
                    binding,
                };
                Self::ask_log(CLUSTER_LOG, &asked, at)
            }
            Job::MakeApp { key, readable, nonce } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let asked = PlatformRequest {
                    key,
                    action: PlatformAction::CreateApp,
                    input: vec![(field::READABLE_NAME.to_owned(), Value::Text(readable.into()))],
                    principal: caller.principal.clone(),
                    verified_under: caller.verified_under.clone(),
                };
                let at = At::MakingApp {
                    caller: Box::new(caller),
                    key,
                    nonce,
                };
                Self::ask_log(&log, &asked, at)
            }
            Job::Propose { app, key, bundle } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let asked = PlatformRequest {
                    key: 0,
                    action: PlatformAction::ReadAppToChange,
                    input: vec![(field::APP.to_owned(), app_value(app))],
                    principal: caller.principal.clone(),
                    verified_under: caller.verified_under,
                };
                let at = At::AppToChange {
                    principal: caller.principal,
                    key,
                    bundle,
                };
                Self::ask_log(&log, &asked, at)
            }
            Job::Move {
                app,
                actor,
                request,
                record,
                action,
                key,
            } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let moving = Moving {
                    principal: caller.principal,
                    read: caller.read,
                    actor,
                    request,
                    record,
                    action,
                    key,
                };
                let at = At::AppToMove {
                    moving: Box::new(moving),
                };
                Self::read_app(log, app, at)
            }
            Job::AskDecision { app, asked, record } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let at = At::AppToAsk {
                    principal: caller.principal,
                    asked,
                    record,
                };
                Self::read_app(log, app, at)
            }
            Job::Read {
                app,
                actor,
                set,
                record,
                page,
            } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let reading = Reading {
                    principal: caller.principal,
                    actor,
                    set,
                    record,
                    page,
                };
                let at = At::AppToRead {
                    reading: Box::new(reading),
                };
                Self::read_app(log, app, at)
            }
            Job::Status(asked) => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                status::first_ask(*asked)
            }
        }
    }

    /// Asks the caller's tenant's log about this app, which it holds only if the tenant made it.
    fn read_app(log: String, app: AppId, at: At) -> Turn {
        let read = platform_read(PlatformAction::ReadApp, vec![(field::APP.to_owned(), app_value(app))]);
        let Some(body) = read else {
            return done(unavailable());
        };
        asking(log, body, at)
    }

    fn ask_log(log: &str, asked: &PlatformRequest, at: At) -> Turn {
        match asked.to_bytes() {
            Ok(body) => asking(log.to_owned(), body, at),
            Err(_) => done(unavailable()),
        }
    }

    fn ask_control(control: &str, asked: &ControlRequest, at: At) -> Turn {
        match asked.to_bytes() {
            Ok(body) => asking(control.to_owned(), body, at),
            Err(_) => done(unavailable()),
        }
    }

    /// What the actor answered, or `None` when no answer came.
    pub fn heard(&self, asked: Asking, reply: Option<&[u8]>, now_ms: u64) -> Turn {
        match *asked.at {
            At::Verifying { door, job } => self.go_on_from(self.door.heard(door, reply), job, now_ms),
            At::MakingTenant => Self::heard_tenant(platform_reply(reply)),
            At::Claiming {
                key,
                principal,
                binding,
            } => Self::heard_claim(platform_reply(reply), key, principal, binding),
            At::Binding => Self::heard_binding(platform_reply(reply)),
            At::MakingApp { caller, key, nonce } => self.heard_app(platform_reply(reply), &caller, key, nonce),
            At::RecordingIdentity { first } => done(first),
            At::AppToChange { principal, key, bundle } => {
                Self::heard_app_to_change(platform_reply(reply), principal, key, bundle)
            }
            At::PointerOfProposal { proposing } => Self::heard_pointer_of_proposal(control_reply(reply), proposing),
            At::Proposed { proposing } => Self::heard_proposed(control_reply(reply), proposing),
            At::EndingAdmission { proposing } => Self::heard_admission(control_reply(reply), proposing),
            At::Deploying { proposing } => Self::heard_deploy(control_reply(reply), proposing),
            At::DeployAnswer { proposing } => Self::heard_deploy_answer(control_reply(reply), &proposing),
            At::AppToMove { moving } => Self::heard_app_to_move(platform_reply(reply), moving),
            At::PointerOfMove { moving, actors } => {
                Self::heard_pointer_of_move(control_reply(reply), moving, &actors, now_ms)
            }
            At::Moving(moving) => Self::heard_of_task(reply, *moving),
            At::AppToAsk {
                principal,
                asked,
                record,
            } => Self::heard_app_to_ask(platform_reply(reply), principal, asked, record),
            At::AskedDecision => Self::heard_ask(control_reply(reply)),
            At::AppToRead { reading } => Self::heard_app_to_read(platform_reply(reply), reading),
            At::PointerOfRead { reading, actors } => {
                Self::heard_pointer_of_read(control_reply(reply), *reading, &actors)
            }
            At::Reading { actor, bundle } => Self::heard_read(reply, &actor, &bundle),
            At::ReadingHistory { actor, bundle } => Self::heard_history(reply, &actor, &bundle),
            At::Status(at) => status::heard(at, reply),
        }
    }

    /// What each node says of itself, for an ask of [`NodeAsk::Reports`].
    pub fn reported(&self, asked: Asking, nodes: &[NodeReport], _now_ms: u64) -> Turn {
        if let At::Status(StatusAt::Reports(reading)) = asked.at.as_ref() {
            status::reported(reading, nodes)
        } else {
            done(unavailable())
        }
    }

    /// What a status says may have moved, for an ask of [`NodeAsk::Change`]: it starts again, from who is asking, so it
    /// goes on under no decision made before it waited. A status seals nothing, so it needs no nonce of its own.
    pub fn changed(&self, asked: Asking, now_ms: u64) -> Turn {
        if let At::Status(StatusAt::Change(waiting)) = asked.at.as_ref() {
            self.begin(&waiting.request, now_ms, &Nonce(NonceBytes::default()))
        } else {
            done(unavailable())
        }
    }

    fn heard_tenant(reply: Option<PlatformReply>) -> Turn {
        match reply {
            Some(PlatformReply::Applied { made, .. }) => {
                let (Some(tenant), Some(log)) = (text_of(&made, field::TENANT), text_of(&made, field::LOG)) else {
                    return done(unavailable());
                };
                let fields = [("tenant", quoted(&tenant)), ("log", quoted(&log))];
                done(answer(Status::Done, &fields))
            }
            Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => done(unavailable()),
        }
    }

    /// The pair is claimed, by this or by a first delivery of it: the binding goes on the tenant's log, naming where.
    fn heard_claim(reply: Option<PlatformReply>, key: u64, principal: Principal, binding: Binding) -> Turn {
        let (position, made) = match reply {
            Some(PlatformReply::Applied { position, made, .. }) => (position, made),
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => return done(unavailable()),
        };
        let Some(log) = text_of(&made, field::LOG) else {
            return done(unavailable());
        };
        let mut input = binding.input;
        let claim = Value::Int(Int::from_i128(i128::from(position)));
        input.push((field::CLAIM_POSITION.to_owned(), claim));
        let asked = PlatformRequest {
            key,
            action: PlatformAction::BindIssuer,
            input,
            principal,
            verified_under: None,
        };
        Self::ask_log(&log, &asked, At::Binding)
    }

    fn heard_binding(reply: Option<PlatformReply>) -> Turn {
        match reply {
            Some(PlatformReply::Applied { position, .. }) => {
                done(answer(Status::Done, &[("position", position.to_string())]))
            }
            Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => done(unavailable()),
        }
    }

    /// The app is made. Its maker's identity record goes with their first write, and once they have one this is
    /// refused and costs nothing (S-AUTH-01). Whether that lands or not, the app is made.
    fn heard_app(&self, reply: Option<PlatformReply>, caller: &VerifiedCaller, key: u64, nonce: NonceBytes) -> Turn {
        let (position, made) = match reply {
            Some(PlatformReply::Applied { position, made, .. }) => (position, made),
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => return done(unavailable()),
        };
        let Some(app) = text_of(&made, field::APP) else {
            return done(unavailable());
        };
        let first = answer(
            Status::Done,
            &[("app", quoted(&app)), ("position", position.to_string())],
        );
        let identity_key = platform_key(&[&key.to_be_bytes(), field::USER.as_bytes()]);
        match self.door.identity_ask(caller, identity_key, &Nonce(nonce)) {
            Some(ask) => asking(ask.log, ask.body, At::RecordingIdentity { first }),
            None => done(first),
        }
    }

    /// This caller may change this app, so the bundle goes to its control actor, whose name its log holds.
    fn heard_app_to_change(reply: Option<PlatformReply>, principal: Principal, key: String, bundle: Vec<u8>) -> Turn {
        let fact = match reply {
            Some(PlatformReply::Found { fact, .. }) => fact,
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Applied { .. }) | None => return done(unavailable()),
        };
        let Some(actors) = text_of(&fact, field::ACTORS) else {
            return done(unavailable());
        };
        let proposing = Proposing {
            control: format!("{actors}{CONTROL_ACTOR}"),
            principal,
            key,
            hash: bundle_hash(&bundle),
            bundle,
            parent: String::new(),
            position: 0,
            tries: Attempts::of(PROPOSALS_OF_ONE_REQUEST),
            ended_unknown: 0,
        };
        let control = proposing.control.clone();
        Self::ask_control(
            &control,
            &ControlRequest::Pointer,
            At::PointerOfProposal {
                proposing: Box::new(proposing),
            },
        )
    }

    /// Nothing is deployed at position zero, since a deploy follows its proposal in the log. A new version over what
    /// is stored is refused until the evolution check lands, and the same hash again is already served.
    fn heard_pointer_of_proposal(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        let Some(ControlReply::Pointer { bundle, position }) = reply else {
            return done(unavailable());
        };
        if position > 0 {
            if bundle == proposing.hash {
                return done(Self::bundle_answer(&bundle, position, NOT_YET_CONFIRMED));
            }
            return done(refused(Status::Refused, "new_version_not_checked_yet"));
        }
        proposing.parent = bundle;
        Self::propose(proposing)
    }

    fn propose(proposing: Box<Proposing>) -> Turn {
        let asked = ControlRequest::Propose {
            bundle: proposing.hash.clone(),
            parent: proposing.parent.clone(),
            principal: proposing.principal.clone(),
            key: control_key(&proposing.key, "propose", proposing.ended_unknown),
        };
        let control = proposing.control.clone();
        Self::ask_control(&control, &asked, At::Proposed { proposing })
    }

    /// The proposal is journaled, and its admission begins. Its store is the app's own place, since a bundle names no
    /// app and two apps must not share one.
    fn heard_proposed(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Proposed { position }) => {
                proposing.position = position;
                let store = proposing
                    .control
                    .strip_suffix(CONTROL_ACTOR)
                    .unwrap_or(&proposing.control)
                    .to_owned();
                Turn::Admit(Admitting {
                    bundle: proposing.bundle.clone(),
                    store,
                    proposal: proposing,
                })
            }
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// What the install gate found, or `None` when it ended without a verdict. Its end goes in the control log whatever
    /// it found.
    pub fn admitted(&self, asked: Admitting, verdict: Option<&VerdictRecord>, _now_ms: u64) -> Turn {
        let proposing = asked.proposal;
        let text = verdict.map(VerdictRecord::text);
        let Some(Ok(verdict)) = text else {
            return done(refused(Status::Unavailable, "admission_unknown"));
        };
        let end = ControlRequest::EndAdmission {
            proposal: proposing.position,
            verdict,
        };
        let control = proposing.control.clone();
        Self::ask_control(&control, &end, At::EndingAdmission { proposing })
    }

    fn heard_admission(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        let outcome = match reply {
            Some(ControlReply::Admission { outcome }) => outcome,
            Some(ControlReply::Refused { reason }) => return done(of_control(&reason)),
            Some(_) | None => return done(unavailable()),
        };
        match outcome {
            AdmissionOutcome::Admitted => {
                let deploy = ControlRequest::Deploy {
                    proposal: proposing.position,
                    principal: proposing.principal.clone(),
                    key: control_key(&proposing.key, "deploy", proposing.ended_unknown),
                };
                let control = proposing.control.clone();
                Self::ask_control(&control, &deploy, At::Deploying { proposing })
            }
            AdmissionOutcome::Refused { why } => done(refused_for(Status::Refused, "refused_by_admission", &why)),
            // Its holder went before its end came, which refuses that proposal. This request's own turn goes on.
            AdmissionOutcome::Running | AdmissionOutcome::Unknown => {
                let Some(tries) = proposing.tries.spend() else {
                    return done(refused(Status::Unavailable, "admission_unknown"));
                };
                proposing.tries = tries;
                proposing.ended_unknown = proposing.ended_unknown.saturating_add(1);
                Self::propose(proposing)
            }
        }
    }

    fn heard_deploy(reply: Option<ControlReply>, proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Committed { position }) => {
                let control = proposing.control.clone();
                let asked = ControlRequest::AnswerOf { deploy: position };
                Self::ask_control(&control, &asked, At::DeployAnswer { proposing })
            }
            Some(ControlReply::Conflict { .. }) => done(refused(Status::Conflict, "conflict")),
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// The pointer has moved. A deploy is answered once its barrier has answered it, and no node follows the pointer yet,
    /// so `Waiting` is what a moved pointer says, and the caller hears that no node has confirmed it (`docs/NOT-WIRED.md`).
    fn heard_deploy_answer(reply: Option<ControlReply>, proposing: &Proposing) -> Turn {
        match reply {
            Some(ControlReply::Answered { position, bundle }) => {
                done(Self::bundle_answer(&bundle, position, CONFIRMED))
            }
            Some(ControlReply::Waiting { position }) => {
                done(Self::bundle_answer(&proposing.hash, position, NOT_YET_CONFIRMED))
            }
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    fn bundle_answer(bundle: &str, position: u64, nodes_confirmed: &str) -> ApiAnswer {
        answer(
            Status::Done,
            &[
                ("bundle", quoted(bundle)),
                ("position", position.to_string()),
                ("nodes_confirmed", nodes_confirmed.to_owned()),
            ],
        )
    }

    /// What the caller's tenant's log says this app's actors are called, or what the caller hears if it says otherwise.
    fn actors_in(reply: Option<PlatformReply>) -> Result<String, Turn> {
        let fact = match reply {
            Some(PlatformReply::Found { fact, .. }) => fact,
            Some(PlatformReply::Refused { reason, .. }) => return Err(done(of_platform(&reason))),
            Some(PlatformReply::Applied { .. }) | None => return Err(done(unavailable())),
        };
        text_of(&fact, field::ACTORS).ok_or_else(|| done(unavailable()))
    }

    /// The caller's tenant holds this app, and its log says what its actors are called.
    fn heard_app_to_move(reply: Option<PlatformReply>, moving: Box<Moving>) -> Turn {
        let actors = match Self::actors_in(reply) {
            Ok(actors) => actors,
            Err(said) => return said,
        };
        let at = At::PointerOfMove {
            moving,
            actors: actors.clone(),
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ControlRequest::Pointer, at)
    }

    /// The caller's own ask goes to the app's control actor, which holds pending decisions (S-POLICY-06).
    fn heard_app_to_ask(reply: Option<PlatformReply>, principal: Principal, asked: Asked, record: OpaqueId) -> Turn {
        let actors = match Self::actors_in(reply) {
            Ok(actors) => actors,
            Err(said) => return said,
        };
        let ask = ControlRequest::AskDecision {
            asked,
            record,
            principal,
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ask, At::AskedDecision)
    }

    fn heard_ask(reply: Option<ControlReply>) -> Turn {
        match reply {
            Some(ControlReply::DecisionWaits { decision }) => {
                done(answer(Status::Done, &[("decision", decision.to_string())]))
            }
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// With no deploy yet, no move has anything to run under.
    fn heard_pointer_of_move(reply: Option<ControlReply>, moving: Box<Moving>, actors: &str, now_ms: u64) -> Turn {
        let Some(ControlReply::Pointer { bundle, position }) = reply else {
            return done(unavailable());
        };
        if position == 0 {
            return done(refused(Status::Refused, "no_bundle"));
        }
        let bare = moving.actor.clone();
        let Moving {
            principal,
            read,
            request,
            record,
            action,
            key,
            ..
        } = *moving;
        let asked = MoveRequest {
            action,
            record: OpaqueId::new(record),
            input: request,
            principal,
            key,
            trace_context: Vec::new(),
            platform_positions: read,
        };
        // A clock's reading tells one attempt from this node's others, which is all an attempt's number is for.
        let Ok((task, first)) = ClaimedMove::start(bare.as_str(), asked, now_ms) else {
            return done(unavailable());
        };
        let moving = MoveTask {
            task,
            actors: actors.to_owned(),
            actor: format!("{actors}{}", bare.as_str()),
            bundle,
        };
        Self::next_of_task(first, moving)
    }

    /// The task hears how what it asked ended. A reply it can't read is what any caller hears of such a reply.
    fn heard_of_task(reply: Option<&[u8]>, mut moving: MoveTask) -> Turn {
        let step = match reply {
            Some(bytes) => match moving.task.heard(bytes) {
                Ok(step) => step,
                Err(_) => return Self::heard_move(reply, &moving.actor, &moving.bundle),
            },
            None => moving.task.not_heard(),
        };
        // A refusal the actor itself said, as it said it: that reply holds what its caller reads (S-POLICY-06).
        if let (TaskStep::Answer(said @ MoveReply::Refused { .. }), Some(bytes)) = (&step, reply)
            && MoveReply::from_bytes(bytes).as_ref() == Ok(said)
        {
            return Self::heard_move(reply, &moving.actor, &moving.bundle);
        }
        Self::next_of_task(step, moving)
    }

    /// What the task does next: asks an actor of this app, or ends, and that answers the caller.
    fn next_of_task(step: TaskStep, moving: MoveTask) -> Turn {
        match step {
            TaskStep::Ask { actor, body, after_ms } => Turn::Ask(Asking {
                actor: format!("{}{actor}", moving.actors),
                body,
                wait_ms: after_ms,
                at: Box::new(At::Moving(Box::new(moving))),
            }),
            TaskStep::Answer(reply) => {
                Self::heard_move(reply.to_bytes(None).ok().as_deref(), &moving.actor, &moving.bundle)
            }
            TaskStep::NoAnswer => Self::heard_move(None, &moving.actor, &moving.bundle),
        }
    }

    fn heard_app_to_read(reply: Option<PlatformReply>, reading: Box<Reading>) -> Turn {
        let fact = match reply {
            Some(PlatformReply::Found { fact, .. }) => fact,
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Applied { .. }) | None => return done(unavailable()),
        };
        let Some(actors) = text_of(&fact, field::ACTORS) else {
            return done(unavailable());
        };
        let at = At::PointerOfRead {
            reading,
            actors: actors.clone(),
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ControlRequest::Pointer, at)
    }

    /// With no deploy yet, no record has anything to be read under. The caller's id goes to the actor, whose door
    /// decides on what its log holds.
    fn heard_pointer_of_read(reply: Option<ControlReply>, reading: Reading, actors: &str) -> Turn {
        let Some(ControlReply::Pointer { bundle, position }) = reply else {
            return done(unavailable());
        };
        if position == 0 {
            return done(refused(Status::Refused, "no_bundle"));
        }
        let actor = format!("{actors}{}", reading.actor.as_str());
        let Reading {
            principal,
            set,
            record,
            page,
            ..
        } = reading;
        let id = OpaqueId::new(record);
        let (body, at) = match page {
            None => {
                let asked = ReadRequest {
                    record: set,
                    id,
                    principal,
                };
                let at = At::Reading {
                    actor: actor.clone(),
                    bundle,
                };
                (asked.to_bytes(), at)
            }
            Some(PageAsked { after, most }) => {
                let asked = HistoryRequest {
                    record: set,
                    id,
                    principal,
                    after: after.map(|after| HistoryCursor { after }),
                    most,
                };
                let at = At::ReadingHistory {
                    actor: actor.clone(),
                    bundle,
                };
                (asked.to_bytes(), at)
            }
        };
        match body {
            Ok(body) => asking(actor, body, at),
            Err(_) => done(unavailable()),
        }
    }

    /// The page the door let this caller have, or the outcome that says why not. A page that can't be served is
    /// unavailable and may be asked again, and a page at the window's edge is a page, which says so.
    fn heard_history(reply: Option<&[u8]>, actor: &str, bundle: &str) -> Turn {
        let ended = reply.map_or(CallEnded::MayHaveRun, CallEnded::Replied);
        done(match history_outcome(actor, ended) {
            HistoryOutcome::Page(page) => page_answer(&page, bundle).unwrap_or_else(unavailable),
            HistoryOutcome::Absent { .. } => refused(Status::NotFound, "no_such_record"),
            HistoryOutcome::Refused { .. } => refused(Status::NotAllowed, "not_allowed"),
            HistoryOutcome::Unavailable { .. } => unavailable(),
        })
    }

    /// What the door let this caller have, at the position it names, or the outcome that says why not.
    fn heard_read(reply: Option<&[u8]>, actor: &str, bundle: &str) -> Turn {
        let ended = reply.map_or(CallEnded::MayHaveRun, CallEnded::Replied);
        done(match read_outcome(actor, ended) {
            ReadOutcome::Found { fields, reflects } => {
                let form = to_json(&Value::Record(fields.into()), DepthLeft::of(RECURSION)).ok();
                let form = form.and_then(|form| written(&form, DepthLeft::of(RECURSION)));
                match (form, reflects.position) {
                    (Some(form), Some(position)) => answer(
                        Status::Done,
                        &[
                            ("actor", quoted(&reflects.actor)),
                            ("position", position.to_string()),
                            ("bundle", quoted(bundle)),
                            ("fields", form),
                        ],
                    ),
                    (Some(_) | None, _) => unavailable(),
                }
            }
            ReadOutcome::Absent { .. } => refused(Status::NotFound, "no_such_record"),
            ReadOutcome::Failed {
                code: FailureCode::ReadRefused,
                ..
            } => telling(
                Status::NotAllowed,
                vec![("code", quoted("not_allowed"))],
                heard_refusal(ended).as_ref(),
            ),
            ReadOutcome::Failed { .. } => unavailable(),
        })
    }

    /// The move's receipt, or its typed outcome, and never its record's data.
    fn heard_move(reply: Option<&[u8]>, actor: &str, bundle: &str) -> Turn {
        let ended = reply.map_or(CallEnded::MayHaveRun, CallEnded::Replied);
        done(match write_outcome(actor, ended) {
            WriteOutcome::Committed { receipt } => {
                let replayed = reply.and_then(|bytes| MoveReply::from_bytes(bytes).ok());
                let mark = if matches!(replayed, Some(MoveReply::Replayed { .. })) {
                    "replayed"
                } else {
                    "recorded"
                };
                answer(
                    Status::Done,
                    &[
                        ("actor", quoted(&receipt.actor)),
                        ("position", receipt.position.to_string()),
                        ("bundle", quoted(bundle)),
                        ("mark", quoted(mark)),
                    ],
                )
            }
            WriteOutcome::Refused { reason, .. } => of_move(&reason, heard_refusal(ended).as_ref()),
            WriteOutcome::Failed { .. } => unavailable(),
            WriteOutcome::Unknown { .. } => refused(Status::Unavailable, "unknown"),
        })
    }
}
