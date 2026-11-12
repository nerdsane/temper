//! Pure request handling for the first routes: what a request is, who is calling, which moves it makes and what its
//! caller hears. Nothing here touches the network, a clock or a process. [`Api::begin`] looks at what arrived and
//! either answers or says what to do next, and whoever runs it moves the bytes and comes back with what happened, by
//! [`Api::heard`] for an actor's reply and [`Api::admitted`] for the install gate's verdict.
//!
//! The routes are `POST /tenants` and `POST /tenants/<id>/issuers`, under the platform's credential alone, and
//! `POST /apps`, `POST /apps/<id>/bundles`, `POST /apps/<id>/decisions`, `POST /apps/<id>/grants`,
//! `POST /apps/<id>/grants/take` and `POST /apps/<id>/tdata/<Set>('<id>')/<Namespace>.<Action>`, never under it.
//! The kernel's own are one list by route ([`kernel_routes`]). What an app's path says beyond its moves is generated from
//! the IR its program holds ([`Api::hold`]): its `$metadata`, its OpenAPI document, the client generated from that, its
//! policy sheet, and the options of its sets (S-READ-03). Anything else is a typed refusal that names what it refused. An
//! answer is a move's receipt or its typed outcome and holds no record data, and a read's holds only what the read door
//! minted for its caller, which this crate can't make: it has only the bytes that came back (S-READ-01). `GET /status` and
//! `GET /status/<id>` are the platform's alone ([`status`]).
//!
//! A move goes to its actor before the IR refuses anything of it, since a repeat of a committed key gets its first receipt
//! whatever the version now serving says (S-COMMIT-03), so what is refused here for what a version says asks that actor
//! first.
//!
//! Who a caller is comes from the door alone, `temper_kernel::caller`, and each scope's name comes from the platform
//! log that holds it, as the handle of its create move wrote it, so no text from a request picks a scope: an id a
//! caller's tenant has not made is no app to it.
//!
//! What is thin here, and which unit thickens it, is in `docs/NOT-WIRED.md`.
#![forbid(unsafe_code)]

mod clients;
mod described;
pub mod http;
mod json;
pub mod kernel_routes;
mod query;
pub mod refusal;
mod route;
pub mod shell;
pub mod source;
mod status;

use std::borrow::Cow;
use std::collections::BTreeMap;

use temper_ir::encoding::write_u64;
use temper_ir::hash::{bundle_hash, sha256};
use temper_ir::json::{Json, fields_to_json, from_json, to_json};
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{AppChange, AppPart, Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::{
    Bytes, Count, DEPLOY_ANSWER_ASK_AGAIN, DEPLOY_ANSWER_ASKS, DepthLeft, IDEMPOTENCY_KEY, Limit,
    MOVES_ONE_AUTHORIZE_ASKS, PROPOSALS_OF_ONE_REQUEST, RECURSION, REQUEST_BODY,
};
use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::asks::Asks;
use temper_kernel::caller::{
    ActsIn, Arrival, CallerDoor, CallerRefusal, Verification, VerifiedCaller, Verifying, VerifyingAsk, platform_asks,
    platform_read,
};
use temper_kernel::chain::{CommitRange, HeadNamed, Link, links_from_reply};
use temper_kernel::claims::{ClaimedMove, TaskStep, actor_at_the_door, created_id};
use temper_kernel::commit::{Conditional, MoveReply, MoveRequest, PlatformPosition, RefusedFor};
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest, GrantAsked};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::history::{
    HistoryCursor, HistoryOutcome, HistoryPage, HistoryRequest, history_outcome, refused_page_told,
};
use temper_kernel::outcome::{
    CallEnded, FailureCode, ReadOutcome, ReadRequest, WriteOutcome, chain_head_named, heard_refusal, read_outcome,
    write_outcome,
};
use temper_kernel::platform::{
    CLUSTER_LOG, PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest, app_in, app_value, field,
    is_a_key_set, is_a_kind_list, tenant_value,
};
use temper_kernel::policy::Authority;
use temper_kernel::refusal::{Asked, TypedRefusal};
use temper_kernel::seal::{KeyMaterial, Nonce, NonceBytes};
use temper_kernel::status::NodeReport;

use crate::clients::client_from;
use crate::described::{
    ASKED_MS_HEADER, BUNDLE_HEADER, IDEMPOTENCY_HEADER, IF_MATCH_HEADER, MIN_POSITION_HEADER, PIN_HEADER, is_internal,
    kernel_openapi, metadata, openapi, text_of as document_text,
};
use crate::json::{as_value, object, parse, quoted, written, written_object};
use crate::kernel_routes::{KERNEL_ROUTES, VAULT_EXPECTED_HEADER, VAULT_USER_HEADER};
use crate::query::{CHECK_ONLY, EXPAND, ListAsk, Options, PageAsked, SELECT};
use crate::refusal::{
    Status, answer, by_policy, document, failed, of_caller, of_control, of_move, of_platform, refused, refused_for,
    refused_naming, refused_past, telling, unavailable,
};
use crate::route::{Describing, actor_of};
pub use crate::route::{Route, route_of};
use crate::source::{CLAIMED_BUNDLE_HEADER, CLAIMED_HASH_DIFFERS};
pub use crate::status::{NodeAsk, NodeHeard};
use crate::status::{StatusAsked, StatusAt};

/// The chain head an answer names, as text a client keeps (S-LOG-07).
fn head_text(ended: CallEnded<'_>) -> String {
    let head = chain_head_named(ended).unwrap_or_default();
    head.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a body of each kind is, as its answer's header says it.
const XML_TYPE: &str = "application/xml";
const PYTHON_TYPE: &str = "text/x-python";
const JSON_TYPE: &str = "application/json";
/// The header a redirect names its path in.
const LOCATION: &str = "location";
/// What a list's route says of itself until the unit of its index actor lands (S-READ-04).
const LIST_NOT_SERVED: &str = "list_not_served";
/// What a bundle's answer says of whether every node has adopted its deploy, the barrier having answered it.
const CONFIRMED: &str = "true";
const NOT_YET_CONFIRMED: &str = "false";
/// A change of one grant, as its route asks it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct GrantChanging {
    gives: bool,
    grant: GrantAsked,
    key: String,
    principal: Principal,
}

/// Who a grant's route names as its holder: an id, or a subject of the issuer that verified its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HolderNamed {
    Id(OpaqueId),
    Subject(String),
}

/// The platform's give or take of a grant on an app of this tenant, whose holder a subject names under this issuer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlatformGrant {
    tenant: TenantId,
    issuer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PlatformGranting {
    principal: Principal,
    platform: PlatformGrant,
    app: AppId,
    gives: bool,
    holder: HolderNamed,
    grant: (Grantable, Option<Value>),
    key: String,
}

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
    /// How long its caller will wait for the gate, if it said. It bounds only the wait (S-READ-03): past it [`Api::waited_out`]
    /// says what the caller hears, and the gate runs on.
    pub wait_ms: Option<u64>,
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

    /// The apps a status asks the node's reports of, by what each of their actors' names starts with, for an ask of
    /// [`NodeAsk::Reports`]: the node says nothing of any other.
    pub fn status_apps(&self) -> Vec<String> {
        if let At::Status(StatusAt::Reports(reading)) = self.at.as_ref() {
            reading.app_prefixes()
        } else {
            Vec::new()
        }
    }

    /// Whether what a node heard can have moved what this wait reads, for an ask of [`NodeAsk::Change`].
    pub fn moved_by(&self, heard: &NodeHeard<'_>) -> bool {
        if let At::Status(StatusAt::Change(waiting)) = self.at.as_ref() {
            match heard {
                NodeHeard::Start(actor) => waiting.moved_by_start_of(actor),
                NodeHeard::Commit(actor) => waiting.moved_by_commit_of(actor),
                NodeHeard::Adopted(actors) => waiting.moved_by_adoption_of(actors),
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
    /// Holds no value: what the request's body holds is the node's to seal, on the word of the commit this makes.
    WriteVaultKey {
        key: u64,
        app: AppId,
        handle: String,
        expected: u64,
        user: Option<OpaqueId>,
    },
    Propose {
        app: AppId,
        key: String,
        bundle: Vec<u8>,
        check_only: bool,
        wait_ms: Option<u64>,
    },
    AskDecision {
        app: AppId,
        asked: Asked,
        record: OpaqueId,
    },
    ChangeGrant {
        app: AppId,
        gives: bool,
        holder: HolderNamed,
        grant: (Grantable, Option<Value>),
        key: String,
        platform: Option<PlatformGrant>,
    },
    Move {
        app: AppId,
        actor: ActorId,
        request: Vec<(String, Value)>,
        set: Name,
        record: String,
        action: Name,
        key: String,
        conditions: Conditions,
        /// Whether its id is one this request made, which its receipt says.
        made: bool,
    },
    /// A first move that names no id, which goes on as a move once its caller is known.
    Create {
        app: AppId,
        request: Vec<(String, Value)>,
        set: Name,
        action: Name,
        key: String,
        conditions: Conditions,
    },
    Read {
        app: AppId,
        actor: ActorId,
        set: Name,
        record: String,
        ask: ListAsk,
        pinned: Option<String>,
        least: Option<u64>,
        page: Option<PageAsked>,
    },
    Status(Box<StatusAsked>),
    AppStatus(Box<StatusAsked>),
    /// What needs the app and what it serves.
    OfApp {
        app: AppId,
        asked: OfApp,
    },
    Authorize {
        app: AppId,
        moves: Vec<AskedOne>,
    },
    ReadProposal {
        app: AppId,
        proposal: u64,
    },
    Named {
        owner: String,
        readable: String,
        rest: String,
    },
    Answer(ApiAnswer),
}

/// What a request adds to its write, or its read of a set (S-READ-03, S-LOG-03).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Conditions {
    if_match: Option<u64>,
    pinned: Option<String>,
}

/// What a route under an app's path answers from what the app serves.
#[derive(Clone, Debug, PartialEq, Eq)]
enum OfApp {
    Described(Describing),
    List {
        set: Name,
        ask: ListAsk,
        pinned: Option<String>,
    },
    Commits {
        actor: ActorId,
        from: u64,
    },
    NotServedYet {
        what: &'static str,
    },
}

/// One move a caller asks about, in the order it asked.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AskedOne {
    set: Name,
    id: String,
    actor: ActorId,
    action: Name,
    input: Vec<(String, Value)>,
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
    /// It runs the gate, journals nothing and moves no pointer (S-VERIFY-01).
    check_only: bool,
    wait_ms: Option<u64>,
    /// How many more times it asks whether the node has its deploy.
    answer_asks: Attempts,
    /// What the gate said it refused at, which this request's caller hears, and which no commit holds.
    refused_at: Option<String>,
}

/// What a reply goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Verifying {
        door: VerifyingAsk,
        job: Job,
        nonce: NonceBytes,
    },
    /// The door verified a person their tenant's log held no identity record of, and asked it to make one before what
    /// they asked goes on (S-AUTH-01).
    RecordingIdentity {
        caller: Box<VerifiedCaller>,
        job: Job,
    },
    MakingTenant,
    Claiming {
        key: u64,
        principal: Principal,
        binding: Binding,
    },
    Binding,
    /// A person's vault write, decided by the app's control actor and carried to the tenant's log as the platform (C1).
    KeyToWrite {
        writing: Box<KeyWriting>,
    },
    KeyWriteDecided {
        writing: Box<KeyWriting>,
    },
    WritingVaultKey,
    MakingApp {
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    },
    /// The tenant's log made the app: its maker goes on its control actor's log (S-POLICY-09, B1).
    RecordingOwner {
        first: ApiAnswer,
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    },
    RecordingMaker {
        first: ApiAnswer,
    },
    AppToChange {
        principal: Principal,
        key: String,
        bundle: Vec<u8>,
        check_only: bool,
        wait_ms: Option<u64>,
    },
    MayPropose {
        proposing: Box<Proposing>,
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
    HolderBySubject {
        caller: Box<VerifiedCaller>,
        subject: String,
        app: AppId,
        gives: bool,
        grant: (Grantable, Option<Value>),
        key: String,
    },
    AppToChangeGrant {
        change: Box<GrantChanging>,
    },
    TenantOfGrant {
        asked: Box<PlatformGranting>,
    },
    HolderInTenant {
        asked: Box<PlatformGranting>,
        log: String,
    },
    GrantChanged,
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
        ask: ReadAsked,
    },
    ReadingCommits {
        bundle: String,
    },
    ReadingHistory {
        actor: String,
        bundle: String,
        /// What every actor of its app is called under.
        actors: String,
        /// The record type it reads.
        set: Name,
    },
    Status(StatusAt),
    /// What the version serving refuses, unless it repeats a committed key.
    UnlessARepeat {
        actor: String,
        served: MoveServed,
        code: &'static str,
    },
    AppToServe {
        serving: Box<Serving>,
    },
    /// For the app's sheet, who holds what in its control actor's log comes before its pointer.
    GrantsToServe {
        serving: Box<Serving>,
        actors: String,
    },
    PointerToServe {
        serving: Box<Serving>,
        actors: String,
    },
    AppToAuthorize {
        authorizing: Box<Authorizing>,
    },
    PointerToAuthorize {
        authorizing: Box<Authorizing>,
        actors: String,
    },
    Authorizing {
        authorizing: Box<Authorizing>,
        actors: String,
    },
    AppToReadStatus {
        asked: Box<StatusAsked>,
        principal: Principal,
    },
    MayReadStatus {
        asked: Box<StatusAsked>,
    },
    ProposalToRead {
        proposal: u64,
        principal: Principal,
    },
    Proposal,
    AppNamed {
        rest: String,
    },
}

/// A vault key's write on its way: the tenant's log it goes to, the caller's key, what it names and who asks it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KeyWriting {
    log: String,
    key: u64,
    input: Vec<(String, Value)>,
    principal: Principal,
    /// The user of a per-user key, if it is one.
    user: Option<OpaqueId>,
}

/// What a move's answer names of what it ran under.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MoveServed {
    bundle: String,
    action: Name,
    pinned: Option<String>,
    /// The id this request made, which its caller hears from its receipt alone.
    made: Option<String>,
}

/// A route under an app's path on its way to what the app serves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Serving {
    principal: Principal,
    app: AppId,
    asked: OfApp,
    /// What the app's control actor's log gives its caller now, once that has been read for its sheet.
    readers: Authority,
}

/// A request to authorize on its way through the actors it asks: what is left of it, and what it has heard.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Authorizing {
    principal: Principal,
    read: Vec<PlatformPosition>,
    moves: Vec<AskedOne>,
    next: usize,
    answers: Vec<String>,
    bundle: String,
}

/// A move on its actor, as the node-local task that claims what it has to first and then commits it (S-COMMIT-04).
#[derive(Clone, Debug, PartialEq, Eq)]
struct MoveTask {
    task: ClaimedMove,
    /// What every actor of its app is called under.
    actors: String,
    /// What its caller's receipt names.
    actor: String,
    served: MoveServed,
}

/// A read on its way to its actor, which is where the door decides it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    principal: Principal,
    actor: ActorId,
    set: Name,
    record: String,
    ask: ListAsk,
    pinned: Option<String>,
    least: Option<u64>,
    /// A page of the record's history, if that is what this asks and not the record.
    page: Option<PageAsked>,
}

/// What a read's answer is held to once its actor has answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReadAsked {
    /// What every actor of its app is called under.
    actors: String,
    /// The record type it reads.
    set: Name,
    select: Vec<String>,
    least: Option<u64>,
}

/// A move on its way to its actor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Moving {
    principal: Principal,
    read: Vec<PlatformPosition>,
    actor: ActorId,
    request: Vec<(String, Value)>,
    set: Name,
    record: String,
    action: Name,
    key: String,
    conditions: Conditions,
    made: bool,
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

fn undeclared_route(method: &str, path: &str) -> Turn {
    done(refused_naming(
        Status::NotFound,
        "undeclared_route",
        &format!("{method} {path}"),
    ))
}

fn not_allowed() -> Turn {
    done(refused(Status::NotAllowed, "not_allowed"))
}

/// What goes into a digest, framed by its count so that two parts can't read as one.
fn frame(part: &[u8], framed: &mut Vec<u8>) {
    write_u64(u64::try_from(part.len()).unwrap_or(u64::MAX), framed);
    framed.extend_from_slice(part);
}

/// A key for a platform log: a digest of these parts, the caller's key alone for a request, so a repeat of it is the
/// same key, and the log compares what else it asks. A platform log's keys are numbers.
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

/// What a request says of the caller's key.
enum KeyOf {
    /// One key, which the limit takes.
    Key(String),
    /// No key: none, an empty one, or more than one, which is a request's only key.
    Missing,
    /// One key, past [`IDEMPOTENCY_KEY`], which a caller hears as that (S-TENANT-04).
    PastItsLimit,
}

/// The caller's key, of which one is a request's only key.
fn key_of(request: &ApiRequest) -> KeyOf {
    let mut values = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(IDEMPOTENCY_HEADER))
        .map(|(_, value)| value.trim());
    let Some(key) = values.next() else {
        return KeyOf::Missing;
    };
    if values.next().is_some() || key.is_empty() {
        return KeyOf::Missing;
    }
    let length = Bytes(u64::try_from(key.len()).unwrap_or(u64::MAX));
    if IDEMPOTENCY_KEY.within(length).is_err() {
        return KeyOf::PastItsLimit;
    }
    KeyOf::Key(key.to_owned())
}

/// The one value of this header, if it came, and a refusal if it came more than once.
fn one_header<'a>(request: &'a ApiRequest, header: &str) -> Result<Option<&'a str>, ApiAnswer> {
    let mut values = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(header))
        .map(|(_, value)| value.trim());
    let value = values.next();
    if values.next().is_some() {
        return Err(refused_naming(Status::Malformed, "repeated_header", header));
    }
    Ok(value)
}

/// A position as a header says it, in an ETag's quotes or none.
fn position_in(text: &str) -> Option<u64> {
    text.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text)
        .parse()
        .ok()
}

/// What a write adds to itself.
fn conditions_of(request: &ApiRequest) -> Result<Conditions, ApiAnswer> {
    let if_match = match one_header(request, IF_MATCH_HEADER)? {
        Some(text) => Some(position_in(text).ok_or_else(|| refused(Status::Malformed, "malformed_if_match"))?),
        None => None,
    };
    let pinned = pin_of(request)?;
    Ok(Conditions { if_match, pinned })
}

/// The hash a request says it was built for.
fn pin_of(request: &ApiRequest) -> Result<Option<String>, ApiAnswer> {
    match one_header(request, PIN_HEADER)? {
        Some("") => Err(refused(Status::Malformed, "malformed_pin")),
        Some(text) => Ok(Some(text.to_owned())),
        None => Ok(None),
    }
}

/// How long a proposal's caller will wait.
fn budget_of(request: &ApiRequest) -> Result<Option<u64>, ApiAnswer> {
    match one_header(request, ASKED_MS_HEADER)? {
        Some(text) => match text.parse() {
            Ok(wait) => Ok(Some(wait)),
            Err(_) => Err(refused_naming(Status::Malformed, "malformed_budget", ASKED_MS_HEADER)),
        },
        None => Ok(None),
    }
}

fn claim_holds(request: &ApiRequest) -> Result<(), ApiAnswer> {
    let Some(claimed) = one_header(request, CLAIMED_BUNDLE_HEADER)? else {
        return Ok(());
    };
    let computed = bundle_hash(&request.body);
    if claimed == computed {
        return Ok(());
    }
    Err(answer(
        Status::Refused,
        &[
            ("code", quoted(CLAIMED_HASH_DIFFERS)),
            ("bundle", quoted(&computed)),
            ("claimed", quoted(claimed)),
        ],
    ))
}

/// The same answer, naming the bundle it was served under (S-READ-03).
fn under_bundle(mut served: ApiAnswer, bundle: &str) -> ApiAnswer {
    served.headers.push((BUNDLE_HEADER.to_owned(), bundle.to_owned()));
    served
}

/// What a generated document comes to when it can't be written, as a type deeper than a value may go.
fn document_or_unavailable(kind: &str, body: Option<String>) -> ApiAnswer {
    body.map_or_else(unavailable, |body| document(kind, body))
}

fn json_array(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<String>>().join(","))
}

/// Bytes as an answer's text holds them.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// One entry of a range of commits.
fn link_answer(link: &Link) -> String {
    written_object(&[
        ("position", link.position.to_string()),
        ("previous", quoted(&hex(&link.previous))),
        ("sealed", quoted(&hex(&link.sealed))),
    ])
}

/// What a caller asks to authorize, if it is what that route takes.
fn authorize_ask(body: &[u8]) -> Option<(AppId, Vec<AskedOne>)> {
    let mut app = None;
    let mut moves = None;
    for (name, value) in fields_of(body)? {
        match (name.as_str(), value) {
            (field::APP, Json::Text(text)) => app = Some(app_in(&Value::Text(text.into()))?),
            ("moves", Json::Array(asked)) => {
                let read: Option<Vec<AskedOne>> = asked.into_iter().map(asked_one).collect();
                moves = Some(read?);
            }
            _ => return None,
        }
    }
    Some((app?, moves?))
}

fn asked_one(json: Json) -> Option<AskedOne> {
    let Json::Object(fields) = json else {
        return None;
    };
    let (mut set, mut id, mut action, mut input) = (None, None, None, Vec::new());
    for (name, value) in fields {
        match (name.as_str(), value) {
            ("set", Json::Text(text)) => set = Some(Name::parse(&text).ok()?),
            ("id", Json::Text(text)) => id = Some(text),
            ("action", Json::Text(text)) => action = Some(Name::parse(&text).ok()?),
            ("input", Json::Object(given)) => {
                input = given
                    .into_iter()
                    .map(|(key, value)| Some((key, as_value(value)?)))
                    .collect::<Option<Vec<(String, Value)>>>()?;
            }
            _ => return None,
        }
    }
    let (set, id) = (set?, id?);
    Some(AskedOne {
        actor: actor_of(&set, &id)?,
        set,
        id,
        action: action?,
        input,
    })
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

/// The kinds a binding lists (S-AUTH-08), if this is a list of them. No app declares what a binding holds, so this is
/// the type a platform log gives it.
fn kinds_of(value: &Json) -> Option<Value> {
    let kinds = Type::List(Box::new(Type::Text));
    from_json(value, &kinds, DepthLeft::of(RECURSION))
        .ok()
        .filter(is_a_kind_list)
}

/// What a binding's request says, checked as far as a binding is ever refused for what it holds, so what can't be
/// bound claims nothing (S-AUTH-02).
fn binding_of(body: &[u8]) -> Option<Binding> {
    let mut issuer = None;
    let mut audience = None;
    let mut keys = None;
    let mut kinds = None;
    let mut marks = Vec::new();
    for (name, value) in fields_of(body)? {
        match name.as_str() {
            field::ISSUER => issuer = Some(some_text(value)?),
            field::AUDIENCE => audience = Some(some_text(value)?),
            field::KEYS => keys = Some(as_value(value)?),
            field::AGENT_KINDS => kinds = Some(kinds_of(&value)?),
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
    input.extend(kinds.map(|kinds| (field::AGENT_KINDS.to_owned(), kinds)));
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

/// What a grant's route says: who holds it, as an id or a subject, and the one thing it gives, in the words its row holds
/// them by, and when it ends, if it does. How far it reaches short of the app, and its budget, are not read yet
/// (`docs/NOT-WIRED.md`).
/// What a grant gives, and when it ends, if it does.
type GrantOf = (Grantable, Option<Value>);

fn grant_of(body: &[u8]) -> Option<(HolderNamed, Option<String>, GrantOf)> {
    let (mut holder, mut gives, mut expiry, mut issuer) = (None, None, None, None);
    let (mut module, mut destination) = (None, None);
    for (key, value) in fields_of(body)? {
        match (key.as_str(), value) {
            ("holder", value) if holder.is_none() => holder = Some(HolderNamed::Id(OpaqueId::new(some_text(value)?))),
            ("subject", value) if holder.is_none() => holder = Some(HolderNamed::Subject(some_text(value)?)),
            ("issuer", value) if issuer.is_none() => issuer = Some(some_text(value)?),
            ("expiry", value) if expiry.is_none() => {
                let Value::Int(ends) = as_value(value)? else {
                    return None;
                };
                expiry = Some(Value::Time(Time(ends)));
            }
            ("group", value) if gives.is_none() => {
                gives = Some(Grantable::Group(GroupRef(Name::parse(&some_text(value)?).ok()?)));
            }
            ("role", value) if gives.is_none() => {
                gives = Some(Grantable::Role(RoleRef(Name::parse(&some_text(value)?).ok()?)));
            }
            ("class", value) if gives.is_none() => {
                gives = Some(Grantable::ConsequenceClass(Name::parse(&some_text(value)?).ok()?));
            }
            ("ownership", Json::Bool(true)) if gives.is_none() => gives = Some(Grantable::Ownership),
            ("approver", Json::Bool(true)) if gives.is_none() => gives = Some(Grantable::Approver),
            ("key_of_module", value) if module.is_none() => module = Some(Name::parse(&some_text(value)?).ok()?),
            ("key_for_destination", value) if destination.is_none() => {
                destination = Some(Name::parse(&some_text(value)?).ok()?);
            }
            _ => return None,
        }
    }
    let key_use = match (module, destination) {
        (Some(module), Some(destination)) => Some(Grantable::KeyUse { module, destination }),
        (None, None) => None,
        _ => return None,
    };
    let gives = match (gives, key_use) {
        (Some(gives), None) => gives,
        (None, Some(key_use)) => key_use,
        _ => return None,
    };
    Some((holder?, issuer, (gives, expiry)))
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

/// Where a platform log stands in its reply, if it says.
fn platform_head(reply: Option<&[u8]>) -> Option<HeadNamed> {
    PlatformReply::head_named(reply?).ok().flatten()
}

/// Where a control actor's log stands in its reply, if it says.
fn control_head(reply: Option<&[u8]>) -> Option<HeadNamed> {
    ControlReply::head_named(reply?).ok().flatten()
}

/// A receipt's position, and the chain head there if its log said it (S-LOG-07).
fn at_position(position: u64, head: Option<&HeadNamed>) -> Vec<(&'static str, String)> {
    let mut fields = vec![("position", position.to_string())];
    fields.extend(head.map(chain_head_field));
    fields
}

/// The chain head a log's answer names, in an answer's words.
fn chain_head_field(named: &HeadNamed) -> (&'static str, String) {
    let head: String = named.head.iter().map(|byte| format!("{byte:02x}")).collect();
    ("chain_head", quoted(&head))
}

/// What a caller keeps of where a log stands: the position and the chain head there (S-LOG-07).
fn head_fields(named: Option<&HeadNamed>) -> Vec<(&'static str, String)> {
    named.map_or_else(Vec::new, |named| {
        vec![("position", named.position.to_string()), chain_head_field(named)]
    })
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

/// A record's fields as an answer writes them, or `None` if a value goes deeper than a value may: by the IR serving it,
/// an optional field as what it holds or left out and a field that keeps a text form by that field's rule, so what a read
/// gives a move takes as it is (S-IR-06, `temper_ir::json::fields_to_json`). With no IR held, by the table alone.
fn fields_form(app: Option<&App>, record: &Name, fields: &BTreeMap<Name, Value>) -> Option<String> {
    written(&fields_to_json(app, record, fields).ok()?, DepthLeft::of(RECURSION))
}

/// A page of history as its answer says it, or `None` if a value goes deeper than a value may. Each value is written
/// from the top of that limit, so a move holds what a read of its record could, its fields by [`fields_form`].
fn page_answer(page: &HistoryPage, bundle: &str, app: Option<&App>, record: &Name) -> Option<ApiAnswer> {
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
            ("fields", fields_form(app, record, &one.fields)?),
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
            ("moves", json_array(moves.into_iter())),
            ("next", or_null(page.next.map(|next| next.after))),
            ("reach", reach),
            ("end_of_window", page.end_of_window.is_some().to_string()),
        ],
    ))
}

/// One bundle's IR, as what generates its API reads it, and the verdict that lets it serve.
#[derive(Clone)]
struct Held {
    app: App,
    verdict: Option<VerdictRecord>,
}

/// Where an API finds a bundle deployed since its program started.
pub trait FindsBundles: Send + Sync {
    /// The admitted IR of this bundle of the app whose actors' names start with this, and the verdict that lets it serve.
    fn found(&self, actors: &str, bundle: &str) -> Option<(App, Option<VerdictRecord>)>;
}

/// The API of one cluster. It holds nothing about a request between its turns, and of what it serves only the IR of each
/// bundle its program was started with, and where it finds any others.
pub struct Api {
    door: CallerDoor,
    held: BTreeMap<String, Held>,
    finds: Option<Box<dyn FindsBundles>>,
}

impl Api {
    pub const fn new(root_key: KeyMaterial) -> Self {
        Self {
            door: CallerDoor::new(root_key),
            held: BTreeMap::new(),
            finds: None,
        }
    }

    /// A bundle this program was not started with is found here.
    pub fn find_others_in(&mut self, finds: Box<dyn FindsBundles>) {
        self.finds = Some(finds);
    }

    /// The IR of this bundle of the app whose actors' names start with this, as it is held or as it can be found.
    fn held_of(&self, actors: &str, bundle: &str) -> Option<Cow<'_, Held>> {
        if let Some(held) = self.held.get(bundle) {
            return Some(Cow::Borrowed(held));
        }
        let (app, verdict) = self.finds.as_ref()?.found(actors, bundle)?;
        Some(Cow::Owned(Held { app, verdict }))
    }

    /// This program serves this bundle's admitted IR, as what the verdict says lets it (C-15), so an app under it has a
    /// generated API. An app under a bundle this does not hold still takes moves, each held to its own actor's schema, and
    /// has no description, and no option of a set's route goes through.
    pub fn hold(&mut self, bundle: &str, app: App, verdict: Option<VerdictRecord>) {
        self.held.insert(bundle.to_owned(), Held { app, verdict });
    }

    /// A request arrives, at this time, with a nonce for anything it may seal.
    pub fn begin(&self, request: &ApiRequest, now_ms: u64, nonce: &Nonce) -> Turn {
        let (path, query) = request
            .path
            .split_once('?')
            .map_or((request.path.as_str(), None), |(path, query)| (path, Some(query)));
        let route = route_of(&request.method, &request.path);
        // What a request to authorize asks about is in its body, and a credential bound to one app reaches no other.
        let named_app = match &route {
            Some(Route::Authorize) => authorize_ask(&request.body).map(|(app, _)| app),
            Some(other) => other.app(),
            None => None,
        };
        let arrival = Arrival {
            headers: request.headers.clone(),
            named_tenants: Vec::new(),
            route_owner: None,
            app: named_app,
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
            return undeclared_route(&request.method, path);
        };
        let body_bytes = Bytes(u64::try_from(request.body.len()).unwrap_or(u64::MAX));
        if REQUEST_BODY.within(body_bytes).is_err() {
            return done(refused_past(
                Status::Malformed,
                "body_past_its_limit",
                None,
                REQUEST_BODY,
            ));
        }
        let options = match Options::read(query) {
            Ok(options) => options,
            Err(refusal) => return done(refusal),
        };
        match Self::read_of(route, request, &options) {
            Ok(Read::Write(route)) => {
                let key = match key_of(request) {
                    KeyOf::Key(key) => key,
                    KeyOf::Missing => return done(refused(Status::Malformed, "no_idempotency_key")),
                    KeyOf::PastItsLimit => {
                        return done(refused_past(
                            Status::Malformed,
                            "key_past_its_limit",
                            None,
                            IDEMPOTENCY_KEY,
                        ));
                    }
                };
                match Self::job_of(route, key, request, nonce) {
                    Ok(job) => self.go_on_from(first, job, nonce.0),
                    Err(refusal) => done(refusal),
                }
            }
            Ok(Read::Job(job)) => self.go_on_from(first, job, nonce.0),
            Err(refusal) => done(refusal),
        }
    }

    /// What a request's options, and for what writes nothing its other parts, come to. A write goes on to its key, and
    /// its options are only what its route takes.
    fn read_of(route: Route, request: &ApiRequest, options: &Options) -> Result<Read, ApiAnswer> {
        let body_empty = || {
            if request.body.is_empty() {
                Ok(())
            } else {
                Err(refused(Status::Malformed, "malformed_body"))
            }
        };
        match route {
            Route::ProposeBundle { app } => {
                let wait_ms = budget_of(request)?;
                claim_holds(request)?;
                if !options.yes_or_no_alone(CHECK_ONLY)? {
                    return Ok(Read::Write(Route::ProposeBundle { app }));
                }
                if request.body.is_empty() {
                    return Err(refused(Status::Malformed, "malformed_body"));
                }
                Ok(Read::Job(Job::Propose {
                    app,
                    key: String::new(),
                    bundle: request.body.clone(),
                    check_only: true,
                    wait_ms,
                }))
            }
            Route::Read {
                app,
                set,
                record,
                actor,
            } => {
                body_empty()?;
                options.only(&[SELECT, EXPAND])?;
                let ask = ListAsk::of(options)?;
                let pinned = pin_of(request)?;
                let least = match one_header(request, MIN_POSITION_HEADER)? {
                    Some(text) => Some(position_in(text).ok_or_else(|| {
                        refused_naming(Status::Malformed, "malformed_min_position", MIN_POSITION_HEADER)
                    })?),
                    None => None,
                };
                Ok(Read::Job(Job::Read {
                    app,
                    actor,
                    set,
                    record,
                    ask,
                    pinned,
                    least,
                    page: None,
                }))
            }
            Route::History {
                app,
                set,
                record,
                actor,
            } => {
                body_empty()?;
                let page = Some(PageAsked::of(options)?);
                let pinned = pin_of(request)?;
                Ok(Read::Job(Job::Read {
                    app,
                    actor,
                    set,
                    record,
                    ask: ListAsk::default(),
                    pinned,
                    least: None,
                    page,
                }))
            }
            Route::Commits { app, actor } => {
                body_empty()?;
                let asked = OfApp::Commits {
                    actor,
                    from: options.position_from()?,
                };
                Ok(Read::Job(Job::OfApp { app, asked }))
            }
            Route::List { app, set } => {
                body_empty()?;
                let ask = ListAsk::of(options)?;
                let pinned = pin_of(request)?;
                let asked = OfApp::List { set, ask, pinned };
                Ok(Read::Job(Job::OfApp { app, asked }))
            }
            Route::Described { app, what } => {
                options.none()?;
                body_empty()?;
                let asked = OfApp::Described(what);
                Ok(Read::Job(Job::OfApp { app, asked }))
            }
            Route::NotServedYet { app, what } => {
                options.none()?;
                let asked = OfApp::NotServedYet { what };
                Ok(Read::Job(Job::OfApp { app, asked }))
            }
            Route::ProposalOf { app, proposal } => {
                options.none()?;
                body_empty()?;
                Ok(Read::Job(Job::ReadProposal { app, proposal }))
            }
            Route::Authorize => {
                options.none()?;
                let Some((app, moves)) = authorize_ask(&request.body) else {
                    return Err(refused(Status::Malformed, "malformed_body"));
                };
                let asked = Count(u64::try_from(moves.len()).unwrap_or(u64::MAX));
                if MOVES_ONE_AUTHORIZE_ASKS.within(asked).is_err() {
                    return Err(refused_past(
                        Status::Malformed,
                        "too_many_moves",
                        None,
                        MOVES_ONE_AUTHORIZE_ASKS,
                    ));
                }
                Ok(Read::Job(Job::Authorize { app, moves }))
            }
            // Its route has read its query.
            Route::Status { app, after } => {
                body_empty()?;
                let asked = StatusAsked {
                    app,
                    after,
                    request: request.clone(),
                };
                Ok(Read::Job(Job::Status(Box::new(asked))))
            }
            Route::AppStatus { app, after } => {
                body_empty()?;
                let request = request.clone();
                Ok(Read::Job(Job::AppStatus(Box::new(StatusAsked {
                    app: Some(app),
                    after,
                    request,
                }))))
            }
            Route::KernelRoutes => {
                options.none()?;
                body_empty()?;
                Ok(Read::Job(Job::Answer(routes_answer())))
            }
            Route::KernelOpenApi => {
                options.none()?;
                body_empty()?;
                let text = document_text(&kernel_openapi());
                Ok(Read::Job(Job::Answer(document_or_unavailable(JSON_TYPE, text))))
            }
            Route::KernelClient => {
                options.none()?;
                body_empty()?;
                let client = client_from(&kernel_openapi());
                Ok(Read::Job(Job::Answer(document_or_unavailable(PYTHON_TYPE, client))))
            }
            Route::Named { owner, readable, rest } => {
                options.none()?;
                Ok(Read::Job(Job::Named {
                    owner,
                    readable,
                    rest: path_after(&rest, request),
                }))
            }
            write @ (Route::MakeTenant
            | Route::BindIssuer { .. }
            | Route::MakeApp
            | Route::AskDecision { .. }
            | Route::WriteVaultKey { .. }
            | Route::ChangeGrant { .. }
            | Route::Move { .. }
            | Route::Create { .. }) => {
                options.none()?;
                Ok(Read::Write(write))
            }
        }
    }

    /// What a request asks for, if what it holds is what its route takes.
    fn job_of(route: Route, key: String, request: &ApiRequest, nonce: &Nonce) -> Result<Job, ApiAnswer> {
        let conditions = conditions_of(request)?;
        let wait_ms = budget_of(request)?;
        Self::job_with(route, key, request, nonce, conditions, wait_ms)
            .ok_or_else(|| refused(Status::Malformed, "malformed_body"))
    }

    fn job_with(
        route: Route,
        key: String,
        request: &ApiRequest,
        nonce: &Nonce,
        conditions: Conditions,
        wait_ms: Option<u64>,
    ) -> Option<Job> {
        let body = request.body.as_slice();
        // A platform log's key is the caller's key alone, and the log compares what else a repeat asks (S-COMMIT-03).
        // A vault write's body is the value, so nothing kept is worked out from it.
        let numbered = platform_key(&[key.as_bytes()]);
        Some(match route {
            Route::WriteVaultKey { app, handle } => {
                (!body.is_empty()).then_some(())?;
                let expected = one_header(request, VAULT_EXPECTED_HEADER).ok()??.parse().ok()?;
                let user = one_header(request, VAULT_USER_HEADER).ok()?;
                let user = match user {
                    Some(user) => Some(OpaqueId::parse(user).ok()?),
                    None => None,
                };
                Job::WriteVaultKey {
                    key: numbered,
                    app,
                    handle,
                    expected,
                    user,
                }
            }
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
                    check_only: false,
                    wait_ms,
                }
            }
            Route::AskDecision { app } => {
                let (asked, record) = ask_of(body)?;
                Job::AskDecision { app, asked, record }
            }
            Route::ChangeGrant { app, gives, tenant } => {
                let (holder, issuer, grant) = grant_of(body)?;
                let platform = match (tenant, &holder) {
                    (Some(_), HolderNamed::Subject(_)) if issuer.is_none() => return None,
                    (Some(tenant), _) => Some(PlatformGrant { tenant, issuer }),
                    (None, _) if issuer.is_some() => return None,
                    (None, _) => None,
                };
                Job::ChangeGrant {
                    app,
                    gives,
                    holder,
                    grant,
                    key,
                    platform,
                }
            }
            Route::Move {
                app,
                set,
                record,
                actor,
                action,
            } => Job::Move {
                app,
                actor,
                request: input_of(body)?,
                set,
                record,
                action,
                key,
                conditions,
                made: false,
            },
            Route::Create { app, set, action } => Job::Create {
                app,
                request: input_of(body)?,
                set,
                action,
                key,
                conditions,
            },
            Route::ProposalOf { .. }
            | Route::Described { .. }
            | Route::List { .. }
            | Route::Read { .. }
            | Route::History { .. }
            | Route::Commits { .. }
            | Route::NotServedYet { .. }
            | Route::Authorize
            | Route::KernelRoutes
            | Route::KernelOpenApi
            | Route::KernelClient
            | Route::Named { .. }
            | Route::Status { .. }
            | Route::AppStatus { .. } => return None,
        })
    }

    /// Goes on from what the door said so far.
    fn go_on_from(&self, verifying: Verifying, job: Job, nonce: NonceBytes) -> Turn {
        match verifying {
            Verifying::Ask(door) => {
                let (actor, body) = (door.log.clone(), door.body.clone());
                asking(actor, body, At::Verifying { door, job, nonce })
            }
            Verifying::Done(Verification::Refused(reason)) => done(of_caller(reason)),
            Verifying::Done(Verification::Unavailable) => done(unavailable()),
            Verifying::Done(Verification::Verified(caller)) => self.known(*caller, job, nonce),
        }
    }

    /// Who is calling is verified. A person whose tenant's log holds no identity record of them has it made now, the
    /// first time the door verifies them there, before anything they asked goes on, so whatever their move starts
    /// finds who it acts for (S-AUTH-01). The standing that verifying read anyway says whether it is held, so a person
    /// who has one costs no ask of it. A new app is the exception: its maker's record goes with it as their first
    /// write, after it, as its first owner does, so a maker the log refuses has made nothing (S-AUTH-02).
    fn known(&self, caller: VerifiedCaller, job: Job, nonce: NonceBytes) -> Turn {
        if !caller.lacks_identity_record() || matches!(job, Job::MakeApp { .. }) {
            return self.verified(caller, job);
        }
        let key = platform_key(&[&nonce, field::USER.as_bytes()]);
        let Some(ask) = self.door.identity_ask(&caller, key, &Nonce(nonce)) else {
            return done(unavailable());
        };
        let caller = Box::new(caller);
        asking(ask.log, ask.body, At::RecordingIdentity { caller, job })
    }

    /// The tenant's log made the caller's identity record, or holds it already: another request of theirs got there
    /// first, and the log, which decides one at a time, made one (S-AUTH-01). Then what they asked goes on.
    fn heard_identity(&self, reply: Option<PlatformReply>, caller: VerifiedCaller, job: Job) -> Turn {
        match reply {
            Some(
                PlatformReply::Applied { .. }
                | PlatformReply::Refused {
                    reason: PlatformRefusal::AlreadyRecorded,
                    ..
                },
            ) => self.verified(caller, job),
            Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => done(unavailable()),
        }
    }

    /// Who is calling is known: this request's first move or read.
    fn verified(&self, caller: VerifiedCaller, job: Job) -> Turn {
        match job {
            Job::Answer(answered) => done(answered),
            Job::Create {
                app,
                request,
                set,
                action,
                key,
                conditions,
            } => {
                let record = created_id(None, None, &caller.principal, &key).as_str().to_owned();
                let Some(actor) = actor_of(&set, &record) else {
                    return done(unavailable());
                };
                // A create is its first move, under the id it makes, decided as any move is.
                let moving = Moving {
                    principal: caller.principal.clone(),
                    read: caller.read.clone(),
                    actor,
                    request,
                    set,
                    record,
                    action,
                    key,
                    conditions,
                    made: true,
                };
                let at = At::AppToMove {
                    moving: Box::new(moving),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::OfApp { app, asked } => {
                let serving = Serving {
                    principal: caller.principal.clone(),
                    app,
                    asked,
                    readers: Authority::default(),
                };
                let at = At::AppToServe {
                    serving: Box::new(serving),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::Authorize { app, moves } => {
                let authorizing = Authorizing {
                    principal: caller.principal.clone(),
                    read: caller.read.clone(),
                    moves,
                    next: 0,
                    answers: Vec::new(),
                    bundle: String::new(),
                };
                let at = At::AppToAuthorize {
                    authorizing: Box::new(authorizing),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::ReadProposal { app, proposal } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let asked = PlatformRequest {
                    key: 0,
                    action: PlatformAction::ReadAppToChange,
                    input: vec![(field::APP.to_owned(), app_value(app))],
                    principal: caller.principal,
                    verified_under: caller.verified_under,
                };
                let principal = asked.principal.clone();
                Self::ask_log(&log, &asked, At::ProposalToRead { proposal, principal })
            }
            Job::Named { owner, readable, rest } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                let input = vec![
                    (field::INSTALLING_OWNER.to_owned(), Value::User(OpaqueId::new(owner))),
                    (field::READABLE_NAME.to_owned(), Value::Text(readable.into())),
                ];
                match platform_read(PlatformAction::ReadAppNamed, input) {
                    Some(body) => asking(log, body, At::AppNamed { rest }),
                    None => done(unavailable()),
                }
            }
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
            Job::WriteVaultKey {
                key,
                app,
                handle,
                expected,
                user,
            } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                // What can be no declared name names no key, as the log would say of a handle no app declares.
                let Ok(handle) = Name::parse(&handle) else {
                    return done(refused(Status::NotFound, "no_such"));
                };
                let mut input = vec![
                    (field::APP.to_owned(), app_value(app)),
                    (field::HANDLE.to_owned(), Value::Text(handle.as_str().into())),
                    (
                        field::EXPECTED.to_owned(),
                        Value::Int(Int::from_i128(i128::from(expected))),
                    ),
                ];
                if let Some(user) = &user {
                    input.push((field::USER.to_owned(), Value::User(user.clone())));
                }
                // The app's control actor decides it by its policy, and the platform carries it (S-DOOR-03, C1).
                let principal = caller.principal.clone();
                let writing = Box::new(KeyWriting {
                    log,
                    key,
                    input,
                    principal,
                    user,
                });
                Self::ask_its_log(&caller, app, At::KeyToWrite { writing })
            }
            Job::Propose {
                app,
                key,
                bundle,
                check_only,
                wait_ms,
            } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                // The platform log says whether this caller may change an app at all, and the app's control actor's
                // grants which of them owns this one now (S-POLICY-09).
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
                    check_only,
                    wait_ms,
                };
                Self::ask_log(&log, &asked, at)
            }
            Job::Move {
                app,
                actor,
                request,
                set,
                record,
                action,
                key,
                conditions,
                made,
            } => {
                let moving = Moving {
                    principal: caller.principal.clone(),
                    read: caller.read.clone(),
                    actor,
                    request,
                    set,
                    record,
                    action,
                    key,
                    conditions,
                    made,
                };
                let at = At::AppToMove {
                    moving: Box::new(moving),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::AskDecision { app, asked, record } => {
                let at = At::AppToAsk {
                    principal: caller.principal.clone(),
                    asked,
                    record,
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::ChangeGrant {
                app,
                gives,
                holder,
                grant,
                key,
                platform: Some(platform),
            } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let Some(body) = platform_read(PlatformAction::ReadTenants, Vec::new()) else {
                    return done(unavailable());
                };
                let asked = Box::new(PlatformGranting {
                    principal: caller.principal.clone(),
                    platform,
                    app,
                    gives,
                    holder,
                    grant,
                    key,
                });
                asking(CLUSTER_LOG.to_owned(), body, At::TenantOfGrant { asked })
            }
            Job::ChangeGrant {
                app,
                gives,
                holder,
                grant,
                key,
                platform: None,
            } => {
                let Some(log) = caller.tenant_log().map(str::to_owned) else {
                    return not_allowed();
                };
                match holder {
                    HolderNamed::Id(holder) => Self::app_to_change_grant(&caller, app, (gives, holder, grant), key),
                    HolderNamed::Subject(subject) => {
                        let Some(body) = self.door.ask_of_subject(&caller, &subject) else {
                            return done(unavailable());
                        };
                        let at = At::HolderBySubject {
                            caller: Box::new(caller),
                            subject,
                            app,
                            gives,
                            grant,
                            key,
                        };
                        asking(log, body, at)
                    }
                }
            }
            Job::Read {
                app,
                actor,
                set,
                record,
                ask,
                pinned,
                least,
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
                    ask,
                    pinned,
                    least,
                    page,
                };
                let at = At::AppToRead {
                    reading: Box::new(reading),
                };
                let read = platform_read(PlatformAction::ReadApp, vec![(field::APP.to_owned(), app_value(app))]);
                let Some(body) = read else {
                    return done(unavailable());
                };
                asking(log, body, at)
            }
            Job::Status(asked) => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                status::first_ask(*asked)
            }
            // Its app's policy decides, through its control actor's door, and the status is then read as the
            // platform's is (S-CLUSTER-07, decision 191 (o)).
            Job::AppStatus(asked) => match asked.app {
                Some(app) => {
                    let at = At::AppToReadStatus {
                        asked,
                        principal: caller.principal.clone(),
                    };
                    Self::ask_its_log(&caller, app, at)
                }
                None => done(unavailable()),
            },
        }
    }

    /// Asks the caller's tenant's log for this app, which holds it if this tenant does. A caller with no tenant has none.
    fn ask_its_log(caller: &VerifiedCaller, app: AppId, at: At) -> Turn {
        let Some(log) = caller.tenant_log().map(str::to_owned) else {
            return not_allowed();
        };
        Self::ask_log_of_app(log, app, at)
    }

    fn ask_log_of_app(log: String, app: AppId, at: At) -> Turn {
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
    pub fn heard<'a>(&self, asked: Asking, ended: impl Into<CallEnded<'a>>, now_ms: u64) -> Turn {
        let ended = ended.into();
        let reply = ended.reply();
        match *asked.at {
            At::Verifying { door, job, nonce } => self.go_on_from(self.door.heard(door, reply), job, nonce),
            At::RecordingIdentity { caller, job } => self.heard_identity(platform_reply(reply), *caller, job),
            At::MakingTenant => Self::heard_tenant(platform_reply(reply), platform_head(reply).as_ref()),
            At::Claiming {
                key,
                principal,
                binding,
            } => Self::heard_claim(platform_reply(reply), key, principal, binding),
            At::Binding => Self::heard_binding(platform_reply(reply), platform_head(reply).as_ref()),
            At::KeyToWrite { writing } => Self::heard_key_to_write(platform_reply(reply), writing),
            At::KeyWriteDecided { writing } => Self::heard_key_write_decided(control_reply(reply), *writing),
            At::WritingVaultKey => Self::heard_vault_write(platform_reply(reply)),
            At::MakingApp { caller, key, nonce } => {
                Self::heard_app(platform_reply(reply), platform_head(reply).as_ref(), caller, key, nonce)
            }
            At::RecordingOwner {
                first,
                caller,
                key,
                nonce,
            } => self.heard_owner(control_reply(reply), first, &caller, key, nonce),
            At::RecordingMaker { first } => done(first),
            At::AppToChange {
                principal,
                key,
                bundle,
                check_only,
                wait_ms,
            } => Self::heard_app_to_change(platform_reply(reply), principal, key, bundle, check_only, wait_ms),
            At::MayPropose { proposing } => Self::heard_may_propose(control_reply(reply), proposing),
            At::PointerOfProposal { proposing } => Self::heard_pointer_of_proposal(control_reply(reply), proposing),
            At::Proposed { proposing } => Self::heard_proposed(control_reply(reply), proposing),
            At::EndingAdmission { proposing } => Self::heard_admission(control_reply(reply), proposing),
            At::Deploying { proposing } => Self::heard_deploy(control_reply(reply), proposing),
            At::DeployAnswer { proposing } => {
                Self::heard_deploy_answer(control_reply(reply), control_head(reply).as_ref(), proposing)
            }
            At::AppToMove { moving } => Self::heard_app_to_move(platform_reply(reply), moving),
            At::PointerOfMove { moving, actors } => {
                self.heard_pointer_of_move(control_reply(reply), moving, &actors, now_ms)
            }
            At::Moving(moving) => Self::heard_of_task(ended, *moving),
            At::AppToAsk {
                principal,
                asked,
                record,
            } => Self::heard_app_to_ask(platform_reply(reply), principal, asked, record),
            At::AskedDecision => Self::heard_ask(control_reply(reply)),
            At::HolderBySubject {
                caller,
                subject,
                app,
                gives,
                grant,
                key,
            } => match platform_reply(reply) {
                Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
                told => match told.and_then(|told| self.door.id_of_subject(&caller, &subject, &told)) {
                    Some(holder) => Self::app_to_change_grant(&caller, app, (gives, holder, grant), key),
                    None => done(unavailable()),
                },
            },
            At::AppToChangeGrant { change } => Self::heard_app_to_change_grant(platform_reply(reply), change),
            At::TenantOfGrant { asked } => self.heard_tenant_of_grant(platform_reply(reply), asked),
            At::HolderInTenant { asked, log } => self.heard_holder_in_tenant(platform_reply(reply), asked, log),
            At::GrantChanged => Self::heard_grant_change(control_reply(reply), control_head(reply).as_ref()),
            At::UnlessARepeat { actor, served, code } => Self::heard_if_repeat(ended, &actor, &served, code),
            At::AppToRead { reading } => Self::heard_app_to_read(platform_reply(reply), reading),
            At::PointerOfRead { reading, actors } => {
                self.heard_pointer_of_read(control_reply(reply), *reading, &actors)
            }
            At::Reading { actor, bundle, ask } => self.heard_read(ended, &actor, &bundle, &ask),
            At::ReadingHistory {
                actor,
                bundle,
                actors,
                set,
            } => self.heard_history(ended, &actor, &bundle, &actors, &set),
            At::ReadingCommits { bundle } => Self::heard_commits(reply, &bundle),
            At::AppToServe { serving } => Self::heard_app_to_serve(platform_reply(reply), serving),
            At::GrantsToServe { serving, actors } => {
                Self::heard_grants_to_serve(control_reply(reply), serving, actors, now_ms)
            }
            At::PointerToServe { serving, actors } => {
                self.heard_pointer_to_serve(control_reply(reply), &serving, &actors)
            }
            At::AppToAuthorize { authorizing } => Self::heard_app_to_authorize(platform_reply(reply), authorizing),
            At::PointerToAuthorize { authorizing, actors } => {
                self.heard_pointer_to_authorize(control_reply(reply), authorizing, actors)
            }
            At::Authorizing { authorizing, actors } => self.heard_authorizing(reply, authorizing, actors),
            At::AppToReadStatus { asked, principal } => {
                let actors = match actors_named(platform_reply(reply)) {
                    Ok((actors, _)) => actors,
                    Err(turn) => return turn,
                };
                let may = ControlRequest::MayRead {
                    part: AppPart::Status,
                    principal,
                };
                Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &may, At::MayReadStatus { asked })
            }
            At::MayReadStatus { asked } => match control_reply(reply) {
                Some(ControlReply::Permitted) => status::first_ask(*asked),
                Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
                Some(_) | None => done(unavailable()),
            },
            At::ProposalToRead { proposal, principal } => {
                Self::heard_proposal_to_read(platform_reply(reply), proposal, principal)
            }
            At::Proposal => Self::heard_proposal(control_reply(reply), control_head(reply).as_ref()),
            At::AppNamed { rest } => Self::heard_app_named(platform_reply(reply), &rest),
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
    /// goes on under no decision made before it waited. A status seals nothing, so it needs no nonce of its own: it is
    /// the platform's alone, and the platform has no identity record to make.
    pub fn changed(&self, asked: Asking, now_ms: u64) -> Turn {
        self.changed_under(asked, now_ms, &Nonce(NonceBytes::default()))
    }

    /// The same, under the nonce the shell drew for this request, as a node's shell goes on with a wait: who waits on
    /// an app's status may be a person of its tenant, whose request may seal what any request of theirs seals.
    pub fn changed_under(&self, asked: Asking, now_ms: u64, nonce: &Nonce) -> Turn {
        if let At::Status(StatusAt::Change(waiting)) = asked.at.as_ref() {
            self.begin(&waiting.request, now_ms, nonce)
        } else {
            done(unavailable())
        }
    }

    fn heard_tenant(reply: Option<PlatformReply>, head: Option<&HeadNamed>) -> Turn {
        match reply {
            Some(PlatformReply::Applied { made, .. }) => {
                let (Some(tenant), Some(log)) = (text_of(&made, field::TENANT), text_of(&made, field::LOG)) else {
                    return done(unavailable());
                };
                let mut fields = vec![("tenant", quoted(&tenant)), ("log", quoted(&log))];
                fields.extend(head_fields(head));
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

    fn heard_binding(reply: Option<PlatformReply>, head: Option<&HeadNamed>) -> Turn {
        match reply {
            Some(PlatformReply::Applied { position, .. }) => done(answer(Status::Done, &at_position(position, head))),
            Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => done(unavailable()),
        }
    }

    /// The app's control actor decides a person's vault write by the policy of the version its pointer names (C1).
    fn heard_key_to_write(reply: Option<PlatformReply>, writing: Box<KeyWriting>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let asked = ControlRequest::Change {
            change: AppChange::WriteVaultKey,
            principal: writing.principal.clone(),
            key: control_key(&writing.key.to_string(), "vault", 0),
            user: writing.user.clone(),
        };
        Self::ask_control(
            &format!("{actors}{CONTROL_ACTOR}"),
            &asked,
            At::KeyWriteDecided { writing },
        )
    }

    /// What the control actor permitted, the platform carries to the tenant's log, naming the position that decided it.
    fn heard_key_write_decided(reply: Option<ControlReply>, mut writing: KeyWriting) -> Turn {
        let position = match reply {
            Some(ControlReply::Committed { position }) => position,
            Some(ControlReply::Refused { reason }) => return done(of_control(&reason)),
            Some(_) | None => return done(unavailable()),
        };
        let decided_at = Value::Int(Int::from_i128(i128::from(position)));
        writing.input.push((field::DECIDED_AT.to_owned(), decided_at));
        match platform_asks(writing.key, PlatformAction::WriteVaultKey, writing.input) {
            Some(body) => asking(writing.log, body, At::WritingVaultKey),
            None => done(unavailable()),
        }
    }

    /// A vault key's write: its version is its commit's position, and a key at another version is the writer's to read
    /// again (S-DOOR-03). A value the node could not seal reads as no answer, and the same request again seals it.
    fn heard_vault_write(reply: Option<PlatformReply>) -> Turn {
        match reply {
            Some(PlatformReply::Applied { position, .. }) => {
                done(answer(Status::Done, &[("version", position.to_string())]))
            }
            Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => done(unavailable()),
        }
    }

    /// The app is made. Its maker's identity record goes with it as their first write, if verifying found none
    /// (S-AUTH-01). Whether that lands or not, the app is made, and the door makes the record on their next request.
    fn heard_app(
        reply: Option<PlatformReply>,
        head: Option<&HeadNamed>,
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    ) -> Turn {
        let (position, made) = match reply {
            Some(PlatformReply::Applied { position, made, .. }) => (position, made),
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Found { .. }) | None => return done(unavailable()),
        };
        let (Some(app), Some(actors), Some(person)) = (
            text_of(&made, field::APP),
            text_of(&made, field::ACTORS),
            caller.principal.person().cloned(),
        ) else {
            return done(unavailable());
        };
        let mut fields = vec![("app", quoted(&app))];
        fields.extend(at_position(position, head));
        let first = answer(Status::Done, &fields);
        let at = At::RecordingOwner {
            first,
            caller,
            key,
            nonce,
        };
        let Ok(asked) = ControlRequest::maker(position, person) else {
            return done(unavailable());
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &asked, at)
    }

    /// The app has its first owner, so its maker's identity record, if their tenant's log held none when they were
    /// verified, is what is left of making it. A caller who hears otherwise asks again under its key, which is one app
    /// and one owner however often it comes.
    fn heard_owner(
        &self,
        reply: Option<ControlReply>,
        first: ApiAnswer,
        caller: &VerifiedCaller,
        key: u64,
        nonce: NonceBytes,
    ) -> Turn {
        match reply {
            Some(ControlReply::Committed { .. }) => {}
            Some(ControlReply::Refused { reason }) => return done(of_control(&reason)),
            Some(_) | None => return done(unavailable()),
        }
        if !caller.lacks_identity_record() {
            return done(first);
        }
        let identity_key = platform_key(&[&key.to_be_bytes(), field::USER.as_bytes()]);
        match self.door.identity_ask(caller, identity_key, &Nonce(nonce)) {
            Some(ask) => asking(ask.log, ask.body, At::RecordingMaker { first }),
            None => done(first),
        }
    }

    /// This caller may change this app, so the bundle goes to its control actor, whose name its log holds.
    fn heard_app_to_change(
        reply: Option<PlatformReply>,
        principal: Principal,
        key: String,
        bundle: Vec<u8>,
        check_only: bool,
        wait_ms: Option<u64>,
    ) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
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
            answer_asks: Attempts::of(DEPLOY_ANSWER_ASKS),
            ended_unknown: 0,
            check_only,
            wait_ms,
            refused_at: None,
        };
        let control = proposing.control.clone();
        let asked = ControlRequest::MayPropose {
            principal: proposing.principal.clone(),
        };
        Self::ask_control(
            &control,
            &asked,
            At::MayPropose {
                proposing: Box::new(proposing),
            },
        )
    }

    fn heard_may_propose(reply: Option<ControlReply>, proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Permitted) => {
                let control = proposing.control.clone();
                Self::ask_control(&control, &ControlRequest::Pointer, At::PointerOfProposal { proposing })
            }
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// Nothing is deployed at position zero, since a deploy follows its proposal in the log, and the same hash again is
    /// already served. Any other bundle is a version over the one the pointer names, its parent, which the gate's
    /// verdict must have compared it with (S-EVOLVE-02, S-EVOLVE-03).
    fn heard_pointer_of_proposal(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        let Some(ControlReply::Pointer { bundle, position }) = reply else {
            return done(unavailable());
        };
        if position > 0 && bundle == proposing.hash && !proposing.check_only {
            return Self::ask_the_answer(position, proposing, 0);
        }
        proposing.parent = bundle;
        if proposing.check_only {
            return Self::to_the_gate(proposing);
        }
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

    /// The bundle goes to the gate. Its store is the app's own place, since a bundle names no app and two apps must not
    /// share one.
    fn to_the_gate(proposing: Box<Proposing>) -> Turn {
        let store = proposing
            .control
            .strip_suffix(CONTROL_ACTOR)
            .unwrap_or(&proposing.control)
            .to_owned();
        Turn::Admit(Admitting {
            bundle: proposing.bundle.clone(),
            store,
            wait_ms: proposing.wait_ms,
            proposal: proposing,
        })
    }

    /// The proposal is journaled, and its admission begins.
    fn heard_proposed(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Proposed { position }) => {
                proposing.position = position;
                Self::to_the_gate(proposing)
            }
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// What its caller hears if the gate has not ended when the wait it asked for has: that it is under way, and where to
    /// read how it ended. The gate runs on, and the shell still brings its verdict to [`Self::admitted`] (S-READ-03).
    pub fn waited_out(&self, asked: &Admitting) -> ApiAnswer {
        let mut fields = vec![
            ("code", quoted("admission_running")),
            ("bundle", quoted(&asked.proposal.hash)),
        ];
        if !asked.proposal.check_only {
            fields.push(("proposal", asked.proposal.position.to_string()));
        }
        answer(Status::Accepted, &fields)
    }

    /// What a check-only proposal hears: the whole of what the gate said, with nothing journaled and no pointer moved.
    fn check_answer(proposing: &Proposing, verdict: Option<&VerdictRecord>) -> ApiAnswer {
        let Some(verdict) = verdict else {
            return refused(Status::Unavailable, "admission_unknown");
        };
        let quoted_list = |items: &[String]| json_array(items.iter().map(|item| quoted(item)));
        let rules = verdict.rules.iter().map(|rule| {
            String::from_utf8_lossy(&object(&[
                ("rule", quoted(&rule.rule)),
                ("outcome", quoted(rule.outcome.word())),
            ]))
            .into_owned()
        });
        let mut fields = vec![
            ("bundle", quoted(&proposing.hash)),
            ("admitted", verdict.is_admitting().to_string()),
            ("steps_not_run", quoted_list(&verdict.basis.steps_not_run)),
            ("rules", json_array(rules)),
        ];
        if let Some(why) = &verdict.refused_at {
            fields.push(("refused_at", quoted(why)));
        }
        answer(Status::Done, &fields)
    }

    /// What the install gate found, or `None` when it ended without a verdict. Its end goes in the control log whatever
    /// it found, but for a proposal that only checks, which journals nothing.
    pub fn admitted(&self, asked: Admitting, verdict: Option<&VerdictRecord>, _now_ms: u64) -> Turn {
        let mut proposing = asked.proposal;
        if verdict.is_some_and(|verdict| !Self::judged_over_its_parent(&proposing, verdict)) {
            return done(under_bundle(
                refused(Status::Refused, "new_version_not_checked_yet"),
                &proposing.parent,
            ));
        }
        if proposing.check_only {
            return done(Self::check_answer(&proposing, verdict));
        }
        proposing.refused_at = verdict.and_then(|verdict| verdict.refused_at.clone());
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

    /// Whether the gate judged this bundle as the version over the one the pointer named when it was proposed: its
    /// verdict compared the two, or, for a first version, names none (S-EVOLVE-03). Any other verdict, one admission
    /// wrote with no parent named or over another, was not checked against the version it would replace, so it is not
    /// this proposal's, and its end is not journaled. A check of what is served is answered by the verdict it is served
    /// under.
    fn judged_over_its_parent(proposing: &Proposing, verdict: &VerdictRecord) -> bool {
        proposing.parent == proposing.hash || verdict.is_over(&proposing.parent)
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
            AdmissionOutcome::Refused { why } => {
                let why = proposing.refused_at.as_deref().unwrap_or(&why);
                done(refused_for(Status::Refused, "refused_by_admission", why))
            }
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
            Some(ControlReply::Committed { position }) => Self::ask_the_answer(position, proposing, 0),
            Some(ControlReply::Conflict { .. }) => done(refused(Status::Conflict, "conflict")),
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// Asks whether the node has this deploy, once this long has passed.
    fn ask_the_answer(deploy: u64, proposing: Box<Proposing>, after_ms: u64) -> Turn {
        let Ok(body) = (ControlRequest::AnswerOf { deploy }).to_bytes() else {
            return done(unavailable());
        };
        Turn::Ask(Asking {
            actor: proposing.control.clone(),
            body,
            wait_ms: after_ms,
            at: Box::new(At::DeployAnswer { proposing }),
        })
    }

    /// The pointer has moved. A deploy is answered once its barrier has answered it, which on a node that follows the
    /// pointer takes moments, so `Waiting` asks again. A caller who has waited the longest it may hears that the deploy
    /// stands and no node has confirmed it yet.
    fn heard_deploy_answer(
        reply: Option<ControlReply>,
        head: Option<&HeadNamed>,
        mut proposing: Box<Proposing>,
    ) -> Turn {
        match reply {
            Some(ControlReply::Answered { position, bundle }) => {
                done(Self::bundle_answer(&bundle, position, CONFIRMED, head))
            }
            Some(ControlReply::Waiting { position }) => match proposing.answer_asks.spend() {
                Some(left) => {
                    proposing.answer_asks = left;
                    Self::ask_the_answer(position, proposing, DEPLOY_ANSWER_ASK_AGAIN.value().0)
                }
                None => done(Self::bundle_answer(&proposing.hash, position, NOT_YET_CONFIRMED, head)),
            },
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    fn bundle_answer(bundle: &str, position: u64, nodes_confirmed: &str, head: Option<&HeadNamed>) -> ApiAnswer {
        let mut fields = vec![
            ("bundle", quoted(bundle)),
            ("position", position.to_string()),
            ("nodes_confirmed", nodes_confirmed.to_owned()),
        ];
        fields.extend(head.map(chain_head_field));
        under_bundle(answer(Status::Done, &fields), bundle)
    }

    /// The caller's tenant holds this app, and its log says what its actors are called.
    fn heard_app_to_move(reply: Option<PlatformReply>, moving: Box<Moving>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let at = At::PointerOfMove {
            moving,
            actors: actors.clone(),
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ControlRequest::Pointer, at)
    }

    /// The caller's own ask goes to the app's control actor, which holds pending decisions (S-POLICY-06).
    fn heard_app_to_ask(reply: Option<PlatformReply>, principal: Principal, asked: Asked, record: OpaqueId) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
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

    /// Who holds this grant is known, so the next thing is the app the caller's tenant holds.
    fn app_to_change_grant(
        caller: &VerifiedCaller,
        app: AppId,
        (gives, holder, (what, expiry)): (bool, OpaqueId, (Grantable, Option<Value>)),
        key: String,
    ) -> Turn {
        if caller.tenant_log().is_none() {
            return not_allowed();
        }
        let grant = GrantAsked {
            expiry,
            ..GrantAsked::of(holder, what)
        };
        let change = Box::new(GrantChanging {
            gives,
            grant,
            key,
            principal: caller.principal.clone(),
        });
        Self::ask_its_log(caller, app, At::AppToChangeGrant { change })
    }

    /// Which log is the tenant's the platform names, as the cluster's log lists it. A subject is turned into its id
    /// there, as a person's own grant does it under its issuer.
    fn heard_tenant_of_grant(&self, reply: Option<PlatformReply>, asked: Box<PlatformGranting>) -> Turn {
        let fact = match reply {
            Some(PlatformReply::Found { fact, .. }) => fact,
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Applied { .. }) | None => return done(unavailable()),
        };
        let Some(log) = status::log_of_tenant(&fact, asked.platform.tenant) else {
            return done(of_platform(&PlatformRefusal::NoSuch));
        };
        let HolderNamed::Subject(subject) = &asked.holder else {
            return Self::platform_grant(asked, log);
        };
        let Some(issuer) = &asked.platform.issuer else {
            return done(refused(Status::Malformed, "malformed_body"));
        };
        match self.door.ask_of_subject_in(asked.platform.tenant, issuer, subject) {
            Some(body) => asking(log.clone(), body, At::HolderInTenant { asked, log }),
            None => done(unavailable()),
        }
    }

    fn heard_holder_in_tenant(
        &self,
        reply: Option<PlatformReply>,
        mut asked: Box<PlatformGranting>,
        log: String,
    ) -> Turn {
        let told = match reply {
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(told) => told,
            None => return done(unavailable()),
        };
        let (HolderNamed::Subject(subject), Some(issuer)) = (&asked.holder, &asked.platform.issuer) else {
            return done(unavailable());
        };
        match self
            .door
            .id_of_subject_in(asked.platform.tenant, issuer, subject, &told)
        {
            Some(holder) => {
                asked.holder = HolderNamed::Id(holder);
                Self::platform_grant(asked, log)
            }
            None => done(unavailable()),
        }
    }

    /// The platform's grant goes the way a person's does, from the app the tenant's log holds to its control actor,
    /// whose door decides it by the built-in statements under the app's own (S-POLICY-09).
    fn platform_grant(asked: Box<PlatformGranting>, log: String) -> Turn {
        let PlatformGranting {
            principal,
            app,
            gives,
            holder: HolderNamed::Id(holder),
            grant: (what, expiry),
            key,
            ..
        } = *asked
        else {
            return done(unavailable());
        };
        let grant = GrantAsked {
            expiry,
            ..GrantAsked::of(holder, what)
        };
        let change = Box::new(GrantChanging {
            gives,
            grant,
            key,
            principal,
        });
        Self::ask_log_of_app(log, app, At::AppToChangeGrant { change })
    }

    /// The caller's tenant holds this app. Its control actor decides the move, by the policy of the version its pointer
    /// names (S-POLICY-03, S-POLICY-09).
    fn heard_app_to_change_grant(reply: Option<PlatformReply>, change: Box<GrantChanging>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        Self::change_grant(*change, &format!("{actors}{CONTROL_ACTOR}"))
    }

    fn change_grant(change: GrantChanging, control: &str) -> Turn {
        let GrantChanging {
            gives,
            grant,
            key,
            principal,
        } = change;
        let asked = if gives {
            let key = control_key(&key, "give", 0);
            ControlRequest::Give { grant, principal, key }
        } else {
            let key = control_key(&key, "take", 0);
            ControlRequest::Take { grant, principal, key }
        };
        Self::ask_control(control, &asked, At::GrantChanged)
    }

    fn heard_grant_change(reply: Option<ControlReply>, head: Option<&HeadNamed>) -> Turn {
        match reply {
            Some(ControlReply::Committed { position }) => done(answer(Status::Done, &at_position(position, head))),
            Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
            Some(_) | None => done(unavailable()),
        }
    }

    /// What the version serving refuses of this move for what it says, whichever key it holds: an action that belongs to
    /// another set, whose id would then name a record in another's actor, and one no statement permits to a request.
    fn refused_by_version(&self, actors: &str, bundle: &str, moving: &Moving) -> Option<&'static str> {
        let held = self.held_of(actors, bundle)?;
        let app = &held.app;
        // An action is named by its set and its name, as the path names both (S-IR-05), so a name this set doesn't
        // declare is no move of it. One that only other sets declare is told so, and one no set does the machine refuses.
        if app.action(&moving.set, &moving.action).is_none() {
            let elsewhere = app.actions.iter().any(|one| one.name == moving.action);
            return elsewhere.then_some("action_of_another_set");
        }
        is_internal(&app.policy, (&moving.set, &moving.action)).then_some("internal_action")
    }

    /// The actor a record of this set and id is in, under the version serving. A set's parents are that version's to say, and
    /// a child of an entity group is in its root's actor (S-COMMIT-04). That version may be one this program was started
    /// with or one it finds as it runs, after a live deploy, and only a program that finds no IR for it has only what the
    /// path says.
    fn actor_serving(
        &self,
        (actors, bundle): (&str, &str),
        set: &Name,
        record: &str,
        by_its_path: &ActorId,
    ) -> ActorId {
        self.held_of(actors, bundle)
            .and_then(|held| ActorId::new(&actor_at_the_door(&held.app, set, &OpaqueId::new(record.to_owned()))).ok())
            .unwrap_or_else(|| by_its_path.clone())
    }

    /// With no deploy yet, no move has anything to run under.
    fn heard_pointer_of_move(
        &self,
        reply: Option<ControlReply>,
        moving: Box<Moving>,
        actors: &str,
        now_ms: u64,
    ) -> Turn {
        let (bundle, _) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let bare = self.actor_serving((actors, &bundle), &moving.set, &moving.record, &moving.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let by_version = self.refused_by_version(actors, &bundle, &moving);
        let Moving {
            principal,
            read,
            request,
            set,
            record,
            action,
            key,
            conditions,
            made,
            ..
        } = *moving;
        let made = made.then(|| record.clone());
        let asked = MoveRequest {
            set: set.clone(),
            action: action.clone(),
            record: OpaqueId::new(record),
            input: request,
            principal,
            key,
            trace_context: Vec::new(),
            platform_positions: read,
        };
        let served = MoveServed {
            bundle,
            action,
            pinned: conditions.pinned.clone(),
            made,
        };
        if let Some(code) = by_version {
            let unless = AskedMove {
                request: asked,
                repeat_only: true,
            };
            return match unless.to_bytes() {
                Ok(body) => asking(actor.clone(), body, At::UnlessARepeat { actor, served, code }),
                Err(_) => done(unavailable()),
            };
        }
        let asked = Conditional {
            request: asked,
            if_match: conditions.if_match,
            pinned: conditions.pinned,
        };
        // A clock's reading tells one attempt from this node's others, which is all an attempt's number is for.
        let Ok((task, first)) = ClaimedMove::start_by_route(bare.as_str(), set, asked, now_ms) else {
            return done(unavailable());
        };
        let moving = MoveTask {
            task,
            actors: actors.to_owned(),
            actor,
            served,
        };
        Self::next_of_task(first, moving, CallEnded::MayHaveRun)
    }

    /// The task hears how what it asked ended. A reply it can't read is what any caller hears of such a reply.
    fn heard_of_task(ended: CallEnded<'_>, mut moving: MoveTask) -> Turn {
        let reply = ended.reply();
        let step = match reply {
            Some(bytes) => match moving.task.heard(bytes) {
                Ok(step) => step,
                Err(_) => return Self::heard_move(ended, &moving.actor, &moving.served),
            },
            None => moving.task.not_heard(),
        };
        // A refusal the actor itself said, as it said it: that reply holds what its caller reads (S-POLICY-06).
        if let (TaskStep::Answer(said @ MoveReply::Refused { .. }), Some(bytes)) = (&step, reply)
            && MoveReply::from_bytes(bytes).as_ref() == Ok(said)
        {
            return Self::heard_move(ended, &moving.actor, &moving.served);
        }
        Self::next_of_task(step, moving, ended)
    }

    /// What the task does next: asks an actor of this app, or ends, and that answers the caller. If it has no answer to
    /// give, what its caller hears is how its last ask ended.
    fn next_of_task(step: TaskStep, moving: MoveTask, ended: CallEnded<'_>) -> Turn {
        match step {
            TaskStep::Ask { actor, body, after_ms } => Turn::Ask(Asking {
                actor: format!("{}{actor}", moving.actors),
                body,
                wait_ms: after_ms,
                at: Box::new(At::Moving(Box::new(moving))),
            }),
            TaskStep::Answer(reply) => {
                let bytes = reply.to_bytes(None).ok();
                Self::heard_move(bytes.as_deref().into(), &moving.actor, &moving.served)
            }
            TaskStep::NoAnswer => Self::heard_move(ended, &moving.actor, &moving.served),
        }
    }

    fn heard_app_to_read(reply: Option<PlatformReply>, reading: Box<Reading>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let at = At::PointerOfRead {
            reading,
            actors: actors.clone(),
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ControlRequest::Pointer, at)
    }

    /// With no deploy yet, no record has anything to be read under. What the read asks is held to what the version
    /// serving declares, which needs its IR for anything but the record itself. The caller's id goes to the actor, whose
    /// door decides on what its log holds.
    fn heard_pointer_of_read(&self, reply: Option<ControlReply>, reading: Reading, actors: &str) -> Turn {
        let (bundle, _) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let refused_here = self.read_refused_by_version(actors, &bundle, &reading);
        if let Some(refusal) = refused_here {
            let answered = Self::of_a_read(refusal, reading.pinned.as_deref(), &bundle);
            return done(under_bundle(answered, &bundle));
        }
        let bare = self.actor_serving((actors, &bundle), &reading.set, &reading.record, &reading.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let Reading {
            principal,
            set,
            record,
            ask,
            least,
            page,
            ..
        } = reading;
        if let Some(PageAsked { after, most }) = page {
            let asked = HistoryRequest {
                record: set.clone(),
                id: OpaqueId::new(record),
                principal,
                after: after.map(|after| HistoryCursor { after }),
                most,
            };
            return match asked.to_bytes() {
                Ok(body) => asking(
                    actor.clone(),
                    body,
                    At::ReadingHistory {
                        actor,
                        bundle,
                        actors: actors.to_owned(),
                        set,
                    },
                ),
                Err(_) => done(unavailable()),
            };
        }
        let asked = ReadRequest {
            record: set.clone(),
            id: OpaqueId::new(record),
            principal,
        };
        let ask = ReadAsked {
            actors: actors.to_owned(),
            set,
            select: ask.select().to_vec(),
            least,
        };
        match asked.to_bytes() {
            Ok(body) => asking(actor.clone(), body, At::Reading { actor, bundle, ask }),
            Err(_) => done(unavailable()),
        }
    }

    /// What the version serving refuses of a read for what it declares. With no IR held, a read that asks anything of it
    /// goes no further.
    fn read_refused_by_version(&self, actors: &str, bundle: &str, reading: &Reading) -> Option<ApiAnswer> {
        let Some(held) = self.held_of(actors, bundle) else {
            return (!reading.ask.is_plain()).then(|| refused(Status::Refused, "description_not_held"));
        };
        let Some(record) = held.app.record(&reading.set) else {
            return Some(refused_naming(Status::NotFound, "undeclared_set", reading.set.as_str()));
        };
        match reading.ask.held_to(&held.app, record) {
            Err(refusal) => Some(refusal),
            Ok(()) if reading.ask.expands() => Some(refused_naming(Status::Unavailable, "not_served_yet", EXPAND)),
            Ok(()) => None,
        }
    }

    /// What the actor's door lets this caller have of its log: each entry's position, previous hash and bytes as stored, in
    /// hex, for a tool to check against heads it kept (S-LOG-07). The app's anchor comes with the index actor it is built
    /// by.
    fn heard_commits(reply: Option<&[u8]>, bundle: &str) -> Turn {
        let links = reply.map(links_from_reply);
        let answered = match links {
            Some(Ok(Some(links))) => answer(Status::Done, &[("links", json_array(links.iter().map(link_answer)))]),
            Some(Ok(None)) => refused(Status::NotAllowed, "not_allowed"),
            Some(Err(_)) | None => unavailable(),
        };
        done(under_bundle(answered, bundle))
    }

    /// The page the door let this caller have, or the outcome that says why not. A page that can't be served is
    /// unavailable and may be asked again, and a page at the window's edge is a page, which says so.
    fn heard_history(&self, ended: CallEnded<'_>, actor: &str, bundle: &str, actors: &str, set: &Name) -> Turn {
        let held = self.held_of(actors, bundle);
        let app = held.as_ref().map(|held| &held.app);
        let answered = match history_outcome(actor, ended) {
            HistoryOutcome::Page(page) => page_answer(&page, bundle, app, set).unwrap_or_else(unavailable),
            HistoryOutcome::Absent { .. } => refused(Status::NotFound, "no_such_record"),
            HistoryOutcome::Refused { .. } => telling(
                Status::NotAllowed,
                vec![("code", quoted("not_allowed"))],
                refused_page_told(ended).as_ref(),
            ),
            HistoryOutcome::Unavailable { code, .. } => failed(code),
        };
        done(under_bundle(answered, bundle))
    }

    /// What the door let this caller have, at the position it names, of what the caller selected, or the outcome that says
    /// why not. A read that names a least position it is not at yet hears that, which it may ask again for (S-LOG-03).
    fn heard_read(&self, ended: CallEnded<'_>, actor: &str, bundle: &str, ask: &ReadAsked) -> Turn {
        let not_there_yet = |position: Option<u64>| ask.least.is_some_and(|least| position.is_none_or(|at| at < least));
        let answered = match read_outcome(actor, ended) {
            ReadOutcome::Found { reflects, .. } if not_there_yet(reflects.position) => {
                refused_naming(Status::Unavailable, "position_not_reached", &reflects.actor)
            }
            ReadOutcome::Absent { reflects } if not_there_yet(reflects.position) => {
                refused_naming(Status::Unavailable, "position_not_reached", &reflects.actor)
            }
            ReadOutcome::Found { mut fields, reflects } => {
                if !ask.select.is_empty() {
                    fields.retain(|name, _| ask.select.iter().any(|one| one == name.as_str()));
                }
                let held = self.held_of(&ask.actors, bundle);
                let form = fields_form(held.as_ref().map(|held| &held.app), &ask.set, &fields);
                match (form, reflects.position) {
                    (Some(form), Some(position)) => answer(
                        Status::Done,
                        &[
                            ("actor", quoted(&reflects.actor)),
                            ("position", position.to_string()),
                            ("chain_head", quoted(&head_text(ended))),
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
            ReadOutcome::Failed { code, .. } => failed(code),
        };
        done(under_bundle(answered, bundle))
    }

    /// A repeat of a committed move gets what it would have heard, and anything else the refusal it was going to get.
    fn heard_if_repeat(ended: CallEnded<'_>, actor: &str, served: &MoveServed, code: &str) -> Turn {
        let heard = ended.reply().map(AskedAnswer::from_bytes);
        match heard {
            Some(Ok(AskedAnswer::Repeat(first))) => {
                let bytes = first.to_bytes(None).ok();
                Self::heard_move(bytes.as_deref().into(), actor, served)
            }
            Some(Ok(AskedAnswer::NotARepeat)) => done(under_bundle(
                refused_naming(Status::NotAllowed, code, served.action.as_str()),
                &served.bundle,
            )),
            Some(Ok(AskedAnswer::Allowed { .. } | AskedAnswer::Refused { .. }) | Err(_)) => {
                Self::heard_move(CallEnded::MayHaveRun, actor, served)
            }
            None => Self::heard_move(ended, actor, served),
        }
    }

    /// What a caller hears of a refused move, under what it pinned: what the served version no longer takes is a typed
    /// reason naming what changed, while a request it still takes never comes here, so an additive version breaks none
    /// (S-READ-03, S-EVOLVE-06). This is after its actor's repeat check, so a repeat already had its first receipt.
    fn of_refused_move(reason: &RefusedFor, served: &MoveServed, told: Option<&TypedRefusal>) -> ApiAnswer {
        if by_policy(told) {
            return of_move(reason, told);
        }
        let undeclared = matches!(reason, RefusedFor::UndeclaredAction);
        let what_changed = if undeclared {
            Some(format!("no action {}", served.action.as_str()))
        } else if let RefusedFor::BadInput { why } = reason {
            Some(why.clone())
        } else {
            None
        };
        if let (Some(pinned), Some(what_changed)) = (&served.pinned, what_changed)
            && *pinned != served.bundle
        {
            let fields = vec![
                ("code", quoted("pinned_version_broken")),
                ("pinned", quoted(pinned)),
                ("served", quoted(&served.bundle)),
                ("what_changed", quoted(&what_changed)),
            ];
            return telling(Status::Refused, fields, told);
        }
        if undeclared {
            let fields = vec![
                ("code", quoted("undeclared_action")),
                ("names", quoted(served.action.as_str())),
            ];
            return telling(Status::NotFound, fields, told);
        }
        of_move(reason, told)
    }

    /// The app is there, so what the pointer names goes next, and for its sheet first what its control actor's log
    /// gives the caller, since its owners and its approver read all of it (S-POLICY-08).
    fn heard_app_to_serve(reply: Option<PlatformReply>, serving: Box<Serving>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let control = format!("{actors}{CONTROL_ACTOR}");
        if matches!(serving.asked, OfApp::Described(Describing::Sheet)) {
            let at = At::GrantsToServe { serving, actors };
            return Self::ask_control(&control, &ControlRequest::Grants, at);
        }
        let at = At::PointerToServe { serving, actors };
        Self::ask_control(&control, &ControlRequest::Pointer, at)
    }

    /// Who holds what now, by the grants the control actor's log holds that have not ended (S-POLICY-04), so an owner
    /// or an approver given later reads the whole sheet and one taken away no longer does.
    fn heard_grants_to_serve(
        reply: Option<ControlReply>,
        mut serving: Box<Serving>,
        actors: String,
        now_ms: u64,
    ) -> Turn {
        let Some(ControlReply::Grants { position, grants }) = reply else {
            return done(unavailable());
        };
        let now = Time(Int::from_i128(i128::from(now_ms)));
        serving.readers = AdoptedGrants { position, grants }.authority_at(&now);
        let control = format!("{actors}{CONTROL_ACTOR}");
        let at = At::PointerToServe { serving, actors };
        Self::ask_control(&control, &ControlRequest::Pointer, at)
    }

    /// What a route under an app's path answers from the IR of what the app serves.
    fn heard_pointer_to_serve(&self, reply: Option<ControlReply>, serving: &Serving, actors: &str) -> Turn {
        let (bundle, _) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        if let OfApp::Commits { actor, from } = &serving.asked {
            let actor = format!("{actors}{}", actor.as_str());
            let asked = CommitRange {
                principal: serving.principal.clone(),
                from: *from,
            };
            return match asked.to_bytes() {
                Ok(body) => asking(actor, body, At::ReadingCommits { bundle }),
                Err(_) => done(unavailable()),
            };
        }
        let answered = self.served(serving, actors, &bundle);
        done(under_bundle(answered, &bundle))
    }

    fn served(&self, serving: &Serving, actors: &str, bundle: &str) -> ApiAnswer {
        if let OfApp::NotServedYet { what } = &serving.asked {
            return refused_naming(Status::Unavailable, "not_served_yet", what);
        }
        let Some(held) = self.held_of(actors, bundle) else {
            return refused(Status::Unavailable, "description_not_held");
        };
        let id = serving.app.as_value_text();
        match &serving.asked {
            OfApp::Described(Describing::Metadata) => document_or_unavailable(XML_TYPE, metadata(&held.app, &id)),
            OfApp::Described(Describing::OpenApi) => {
                let document = openapi(&held.app, &id, bundle);
                document_or_unavailable(JSON_TYPE, document.as_ref().and_then(document_text))
            }
            OfApp::Described(Describing::Client) => {
                let document = openapi(&held.app, &id, bundle);
                document_or_unavailable(PYTHON_TYPE, document.as_ref().and_then(client_from))
            }
            OfApp::Described(Describing::Sheet) => Self::sheet_answer(&held, serving),
            OfApp::List { set, ask, pinned } => Self::list_answer(&held.app, set, ask, pinned.as_deref(), bundle),
            OfApp::Commits { .. } | OfApp::NotServedYet { .. } => unavailable(),
        }
    }

    /// What this caller may read of the app's policy sheet (S-POLICY-08): its owners and its approver, by its control
    /// actor's log, all of it, and anyone else what it publishes.
    fn sheet_answer(held: &Held, serving: &Serving) -> ApiAnswer {
        let Some(verdict) = &held.verdict else {
            return refused(Status::Unavailable, "description_not_held");
        };
        let lines = serving.readers.sheet_for(&serving.principal, verdict);
        answer(
            Status::Done,
            &[("lines", json_array(lines.iter().map(|line| quoted(line))))],
        )
    }

    /// A list's options held to the record it lists, under what the request pinned: every refusal comes before the list
    /// itself, which the app's index actor serves once it lands (S-READ-04).
    fn list_answer(app: &App, set: &Name, ask: &ListAsk, pinned: Option<&str>, bundle: &str) -> ApiAnswer {
        let Some(record) = app.record(set) else {
            return Self::of_a_read(
                refused_naming(Status::NotFound, "undeclared_set", set.as_str()),
                pinned,
                bundle,
            );
        };
        match ask.held_to(app, record) {
            Ok(()) => refused_naming(Status::Unavailable, LIST_NOT_SERVED, set.as_str()),
            Err(refusal) => Self::of_a_read(refusal, pinned, bundle),
        }
    }

    /// What the served version refuses of a read pinned to another is what changed for it.
    fn of_a_read(refusal: ApiAnswer, pinned: Option<&str>, bundle: &str) -> ApiAnswer {
        match pinned {
            Some(pinned) if pinned != bundle => answer(
                Status::Refused,
                &[
                    ("code", quoted("pinned_version_broken")),
                    ("pinned", quoted(pinned)),
                    ("served", quoted(bundle)),
                    ("what_changed", String::from_utf8_lossy(&refusal.body).into_owned()),
                ],
            ),
            _ => refusal,
        }
    }

    fn heard_app_to_authorize(reply: Option<PlatformReply>, authorizing: Box<Authorizing>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let at = At::PointerToAuthorize {
            authorizing,
            actors: actors.clone(),
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), &ControlRequest::Pointer, at)
    }

    fn heard_pointer_to_authorize(
        &self,
        reply: Option<ControlReply>,
        mut authorizing: Box<Authorizing>,
        actors: String,
    ) -> Turn {
        match deployed_pointer(reply) {
            Ok((bundle, _)) => authorizing.bundle = bundle,
            Err(turn) => return turn,
        }
        self.authorize_next(authorizing, actors)
    }

    /// The next move asked about goes to its actor. Once all have, the caller hears them in the order it asked, and who it
    /// is, since it may ask only about itself.
    fn authorize_next(&self, mut authorizing: Box<Authorizing>, actors: String) -> Turn {
        let Some(asked) = authorizing.moves.get(authorizing.next) else {
            let answers = json_array(authorizing.answers.iter().cloned());
            return done(under_bundle(
                answer(
                    Status::Done,
                    &[
                        ("caller", quoted(authorizing.principal.id().as_str())),
                        ("answers", answers),
                    ],
                ),
                &authorizing.bundle,
            ));
        };
        let request = MoveRequest {
            set: asked.set.clone(),
            action: asked.action.clone(),
            record: OpaqueId::new(asked.id.clone()),
            input: asked.input.clone(),
            principal: authorizing.principal.clone(),
            key: String::new(),
            trace_context: Vec::new(),
            platform_positions: authorizing.read.clone(),
        };
        let bare = self.actor_serving((&actors, &authorizing.bundle), &asked.set, &asked.id, &asked.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let asked = AskedMove {
            request,
            repeat_only: false,
        };
        match asked.to_bytes() {
            Ok(body) => {
                authorizing.next = authorizing.next.saturating_add(1);
                asking(actor, body, At::Authorizing { authorizing, actors })
            }
            Err(_) => done(unavailable()),
        }
    }

    /// One answer, as what its actor said of the move, for the move it asked about. An actor that said nothing is no
    /// verdict on it.
    fn heard_authorizing(&self, reply: Option<&[u8]>, mut authorizing: Box<Authorizing>, actors: String) -> Turn {
        let asked = authorizing.next.checked_sub(1).and_then(|at| authorizing.moves.get(at));
        let Some(asked) = asked else {
            return done(unavailable());
        };
        let mut fields = vec![
            ("set", quoted(asked.set.as_str())),
            ("id", quoted(&asked.id)),
            ("action", quoted(asked.action.as_str())),
        ];
        let position_of = |position: Option<u64>| position.map_or_else(|| "null".to_owned(), |at| at.to_string());
        match reply.map(AskedAnswer::from_bytes) {
            Some(Ok(AskedAnswer::Allowed { position })) => {
                fields.push(("allowed", "true".to_owned()));
                fields.push(("position", position_of(position)));
            }
            Some(Ok(AskedAnswer::Refused { reason, position })) => {
                fields.push(("allowed", "false".to_owned()));
                fields.push(("position", position_of(position)));
                let refusal = of_move(&reason, None);
                fields.push(("refusal", String::from_utf8_lossy(&refusal.body).into_owned()));
            }
            Some(Ok(AskedAnswer::Repeat(_) | AskedAnswer::NotARepeat) | Err(_)) | None => {
                fields.push(("unknown", "true".to_owned()));
            }
        }
        authorizing
            .answers
            .push(String::from_utf8_lossy(&object(&fields)).into_owned());
        self.authorize_next(authorizing, actors)
    }

    fn heard_proposal_to_read(reply: Option<PlatformReply>, proposal: u64, principal: Principal) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        // Who may read a proposal is the control actor's to decide, by the policy of the version its pointer names.
        let control = format!("{actors}{CONTROL_ACTOR}");
        Self::ask_control(
            &control,
            &ControlRequest::ProposalOf { proposal, principal },
            At::Proposal,
        )
    }

    fn heard_proposal(reply: Option<ControlReply>, head: Option<&HeadNamed>) -> Turn {
        done(match reply {
            Some(ControlReply::Admission { outcome }) => {
                let (word, why) = match &outcome {
                    AdmissionOutcome::Running => ("running", None),
                    AdmissionOutcome::Admitted => ("admitted", None),
                    AdmissionOutcome::Refused { why } => ("refused", Some(why.as_str())),
                    AdmissionOutcome::Unknown => ("unknown", None),
                };
                let mut fields = vec![("admission", quoted(word))];
                if let Some(why) = why {
                    fields.push(("why", quoted(why)));
                }
                fields.extend(head_fields(head));
                answer(Status::Done, &fields)
            }
            Some(ControlReply::Refused { reason }) => of_control(&reason),
            Some(_) | None => unavailable(),
        })
    }

    /// A readable name's redirect, to the same request at the path that carries the app's id.
    fn heard_app_named(reply: Option<PlatformReply>, rest: &str) -> Turn {
        let fact = match reply {
            Some(PlatformReply::Found { fact, .. }) => fact,
            Some(PlatformReply::Refused { reason, .. }) => return done(of_platform(&reason)),
            Some(PlatformReply::Applied { .. }) | None => return done(unavailable()),
        };
        let Some(app) = text_of(&fact, field::APP) else {
            return done(unavailable());
        };
        let mut moved = answer(Status::Elsewhere, &[("app", quoted(&app))]);
        moved.headers.push((LOCATION.to_owned(), format!("/apps/{app}{rest}")));
        done(moved)
    }

    /// The move's receipt, or its typed outcome, and never its record's data.
    fn heard_move(ended: CallEnded<'_>, actor: &str, served: &MoveServed) -> Turn {
        let bundle = served.bundle.as_str();
        done(under_bundle(
            // Every move through the API carries its caller's key (S-COMMIT-03), so one that never ran is unknown.
            match write_outcome(actor, Asks::UnderItsKey, ended) {
                WriteOutcome::Committed { receipt } => {
                    let replayed = ended.reply().and_then(|bytes| MoveReply::from_bytes(bytes).ok());
                    let mark = if matches!(replayed, Some(MoveReply::Replayed { .. })) {
                        "replayed"
                    } else {
                        "recorded"
                    };
                    let mut parts = vec![
                        ("actor", quoted(&receipt.actor)),
                        ("position", receipt.position.to_string()),
                        ("chain_head", quoted(&head_text(ended))),
                        ("bundle", quoted(bundle)),
                        ("mark", quoted(mark)),
                    ];
                    parts.extend(served.made.iter().map(|id| ("id", quoted(id))));
                    answer(Status::Done, &parts)
                }
                WriteOutcome::Refused { reason, .. } => {
                    Self::of_refused_move(&reason, served, heard_refusal(ended).as_ref())
                }
                WriteOutcome::Failed { code, .. } => failed(code),
                WriteOutcome::Unknown { .. } => refused(Status::Unavailable, "unknown"),
            },
            bundle,
        ))
    }
}

/// What a request's parts other than its route come to.
enum Read {
    /// It is a write, and goes on to its key.
    Write(Route),
    Job(Job),
}

/// The kernel's list by route, as its answer.
fn routes_answer() -> ApiAnswer {
    let rows = KERNEL_ROUTES.iter().map(|route| {
        let outcomes = json_array(route.outcomes.iter().map(|one| quoted(one)));
        String::from_utf8_lossy(&object(&[
            ("method", quoted(route.method)),
            ("path", quoted(route.path)),
            ("operation", quoted(route.operation)),
            ("principal", quoted(route.principal)),
            ("outcomes", outcomes),
        ]))
        .into_owned()
    });
    answer(Status::Done, &[("routes", json_array(rows))])
}

/// What a redirected request's path goes on with, and its query, which the route read as its own.
fn path_after(rest: &str, request: &ApiRequest) -> String {
    let query = request.path.split_once('?').map(|(_, query)| query);
    let path = if rest.is_empty() {
        String::new()
    } else {
        format!("/{rest}")
    };
    query.map_or_else(|| path.clone(), |query| format!("{path}?{query}"))
}

/// An app's fact and what its actors are called under it, or what its log said instead.
fn actors_named(reply: Option<PlatformReply>) -> Result<(String, BTreeMap<Name, Value>), Turn> {
    let fact = match reply {
        Some(PlatformReply::Found { fact, .. }) => fact,
        Some(PlatformReply::Refused { reason, .. }) => return Err(done(of_platform(&reason))),
        Some(PlatformReply::Applied { .. }) | None => return Err(done(unavailable())),
    };
    match text_of(&fact, field::ACTORS) {
        Some(actors) => Ok((actors, fact)),
        None => Err(done(unavailable())),
    }
}

/// What the pointer names, once a deploy has moved it. Nothing is deployed at position zero, since a deploy follows its
/// proposal in the log, and with none no route has anything to run under.
fn deployed_pointer(reply: Option<ControlReply>) -> Result<(String, u64), Turn> {
    let Some(ControlReply::Pointer { bundle, position }) = reply else {
        return Err(done(unavailable()));
    };
    if position == 0 {
        return Err(done(refused(Status::Refused, "no_bundle")));
    }
    Ok((bundle, position))
}
