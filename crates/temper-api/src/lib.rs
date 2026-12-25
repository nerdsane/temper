#![forbid(unsafe_code)]

mod clients;
mod cors;
mod described;
pub mod drawn;
mod hooks;
pub mod http;
pub mod json;
pub mod kernel_routes;
mod query;
pub mod refusal;
mod route;
pub mod shell;
pub mod source;
mod status;

use std::collections::BTreeMap;

use temper_ir::bundle::SOURCE_BUNDLE_FILE;
use temper_ir::encoding::{Canonical, read_stored, write_u64};
use temper_ir::errors::NotSimulable;
use temper_ir::hash::{bundle_hash, hex_of, sha256};
use temper_ir::json::{
    BASE64_URL, Json, base64_in, bytes_of_base64, fields_to_json, from_json, held_by_option, to_json,
};
use temper_ir::kinds::action::{Action, FollowOn, Paths, Sources};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{AppChange, AppPart, Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::Field;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::kinds::{App, BundleLimit};
use temper_ir::limits::{
    ASK_BODY, ASKS_ONE_AUTHORIZE_MAKES, BLOB_SIZE_CEILING, Bytes, Caps, Count, DepthLeft, HYDRATION_READS_AT_ONCE,
    IDEMPOTENCY_KEY, Limit, PARTIAL_CONTENT_WINDOW, PROPOSALS_OF_ONE_REQUEST, READS_ONE_SIMULATION_MAKES, RECURSION,
    REQUEST_BODY, STATUS_WAIT_HELD, UPLOAD_GRANT_DEFAULT_WINDOW, UPLOAD_GRANT_EXPIRY_LIMIT,
    proposal_keys_of_one_request,
};
use temper_ir::schema::{InputKey, InputSource, ServerSource};
use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::serving_verdict;
use temper_kernel::asked::{AskedAnswer, AskedMove};
use temper_kernel::asks::Asks;
use temper_kernel::caller::{
    ActsIn, Arrival, Authenticator, CallerRefusal, CauseStanding, UploadScope, Verification, VerifiedCaller, Verifying,
    VerifyingAsk, platform_asks, platform_read,
};
use temper_kernel::chain::{CommitRange, HeadNamed, Link, links_from_reply};
use temper_kernel::claims::{ClaimedMove, TaskStep, actor_name_of, created_id};
use temper_kernel::commit::index::{
    EventsAsked, Filter, INDEX_ACTOR, ListAsked, ListReply, ListedRow, app_supports_per_record_indexes, index_actor,
};
use temper_kernel::commit::{Conditional, MoveReply, MoveRequest, PlatformPosition, RefusedFor};
use temper_kernel::control::{
    AdmissionOutcome, CONTROL_ACTOR, ControlRefusal, ControlReply, ControlRequest, GrantAsked,
};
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
    is_a_key_set, is_a_kind_list, tenant_in, tenant_value,
};
use temper_kernel::policy::Authority;
use temper_kernel::refusal::{Asked, TypedRefusal};
use temper_kernel::seal::{KeyMaterial, Nonce, NonceBytes};
use temper_kernel::served::{LoadedBundle, share_app};
use temper_kernel::snapshot::{SnapshotAsk, SnapshotReply};
use temper_kernel::status::NodeReport;
use temper_load::loader::load_verified_source;
use temper_load::loader_checks::sheet_reads::{FromState, ToState, status_writes, transitions_of};
use temper_load::receipt::{Receipt, receipt_of};

use crate::clients::client_from;
pub use crate::cors::BrowserOrigin;
use crate::cors::{attach_upload_cors, origin_of, preflight_allowed, preflight_method_allowed, preflight_refused};
use crate::described::{
    ACTION_HEADER, ASKED_MS_HEADER, BUNDLE_HEADER, IDEMPOTENCY_HEADER, IF_MATCH_HEADER, INPUT_HEADER,
    MIN_POSITION_HEADER, PIN_HEADER, TRACEPARENT_HEADER, is_internal, kernel_openapi, metadata, openapi,
    text_of as document_text,
};
use crate::json::{as_value, object, parse, quoted, written, written_object};
use crate::kernel_routes::{KERNEL_ROUTES, VAULT_EXPECTED_HEADER, VAULT_USER_HEADER};
use crate::query::{CHECK_ONLY, EXPAND, IndexAsk, ListAsk, ORIGIN_GRANT, Options, PageAsked, SELECT};
use crate::refusal::{
    Status, answer, by_policy, document, failed, file as file_answer, file_head, file_partial,
    file_range_unsatisfiable, of_caller, of_control, of_move, of_platform, refused, refused_naming, refused_past,
    telling, unavailable, written_answer,
};
use crate::route::{Describing, actor_of};
pub use crate::route::{Route, route_of};
pub use crate::shell::HookCheck;
use crate::source::{CLAIMED_BUNDLE_HEADER, CLAIMED_HASH_DIFFERS, MALFORMED_SOURCE, SOURCE_HEADER, names_a_pin};
pub use crate::status::{NodeAsk, NodeHeard, StatusHeard, StatusMoved, newly_served};
use crate::status::{StatusAsked, StatusAt};

fn head_text(ended: CallEnded<'_>) -> String {
    let head = chain_head_named(ended).unwrap_or_default();
    head.iter().map(|byte| format!("{byte:02x}")).collect()
}

const XML_TYPE: &str = "application/xml";
const PYTHON_TYPE: &str = "text/x-python";
const JSON_TYPE: &str = "application/json";
const LOCATION: &str = "location";
const CONFIRMED: &str = "true";
const NOT_YET_CONFIRMED: &str = "false";
#[derive(Clone, Debug, PartialEq, Eq)]
enum HolderNamed {
    Id(OpaqueId),
    Subject(String),
}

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiAnswer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub actor: String,
    pub body: Vec<u8>,
    pub wait_ms: u64,
    at: Box<At>,
}

/// What a shell's ask of its node is for, as the route that made it knows: the same ask of a tenant's log for a person's
/// standing is both the authenticator's last step in verifying the caller's credential and how a route finds who a person the
/// request names by subject is (`Authenticator::ask_of_subject`), and its bytes can't tell which. The node decides nothing
/// by it; it tells whoever records a shell's asks what each one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedFor {
    /// The authenticator verifying the request's caller by their credential.
    TheCaller,
    /// Who a person the request names by subject is.
    ANamedPerson,
    /// Anything else the route asks.
    TheRoute,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitting {
    pub bundle: Vec<u8>,
    pub store: String,
    pub wait_ms: Option<u64>,
    proposal: Box<Proposing>,
}

impl Asking {
    pub fn of_the_node(&self) -> Option<NodeAsk> {
        if let At::Status(at) = self.at.as_ref() {
            return at.of_the_node();
        }
        if self.hook_check().is_some() {
            return Some(NodeAsk::Verify);
        }
        if matches!(self.at.as_ref(), At::Simulating { .. }) {
            return Some(NodeAsk::Simulate);
        }
        if matches!(self.at.as_ref(), At::ReadingUpload { .. }) {
            return Some(NodeAsk::ReadUpload);
        }
        matches!(self.at.as_ref(), At::Held { .. }).then_some(NodeAsk::Change)
    }

    /// The byte budget a `NodeAsk::ReadUpload` ask allows the streamed body to reach before refusing `413` (S-READ-08).
    #[must_use]
    pub fn upload_budget(&self) -> Bytes {
        let At::ReadingUpload { budget, .. } = self.at.as_ref() else {
            return Bytes(0);
        };
        *budget
    }

    /// What the node is asked to check of a delivery to an inbound route: the control actor of its app and the check.
    pub fn hook_check(&self) -> Option<(String, &HookCheck)> {
        let At::Hook(at) = self.at.as_ref() else {
            return None;
        };
        let hooks::HookAt::Verify(checking) = at.as_ref() else {
            return None;
        };
        Some(checking.asked())
    }

    /// Whether this ask's answer is kept for its request alone, never by the node: who a person named by subject is
    /// (`Subjects`), so a request naming many leaves nothing behind it, and an answer a sign-in left speeds no lookup.
    pub fn for_the_request_alone(&self) -> bool {
        matches!(self.at.as_ref(), At::Subjects { .. })
    }

    /// Whether this is a served request's or a read's ask of its app's pointer, which the node's own adopted pointer
    /// answers (`ShellsNode::adopted_pointer`): what the app's actors on this node run under. A deploy is answered only
    /// once its node has adopted it (the barrier), so whoever heard a deploy answered is served and read under it. A
    /// read's `least` is the record actor's position (`heard_read`), not the control actor's, so it asks nothing more.
    pub fn serves_under_the_adopted_pointer(&self) -> bool {
        matches!(
            self.at.as_ref(),
            At::PointerToServe { .. } | At::PointerOfRead { .. } | At::PointerOfUploadGrant { .. }
        )
    }

    /// What this ask is for (`AskedFor`): the authenticator verifying the request's caller, who a person the request names by
    /// subject is, or the route's own work.
    pub fn asked_for(&self) -> AskedFor {
        let at = self.at.as_ref();
        if matches!(at, At::Verifying { .. }) {
            AskedFor::TheCaller
        } else if matches!(
            at,
            At::Subjects { .. } | At::HolderBySubject { .. } | At::HolderInTenant { .. }
        ) {
            AskedFor::ANamedPerson
        } else {
            AskedFor::TheRoute
        }
    }

    /// Whether this is the authenticator's first ask, whose a pair is (`VerifyingAsk::asks_whose_issuer`).
    pub fn asks_whose_issuer(&self) -> bool {
        matches!(self.at.as_ref(), At::Verifying { verification, .. } if verification.asks_whose_issuer())
    }

    pub fn status_apps(&self) -> Vec<String> {
        if let At::Status(StatusAt::Reports(reading)) = self.at.as_ref() {
            reading.app_prefixes()
        } else {
            Vec::new()
        }
    }

    /// The app a held wait on its status has its node ask, by the prefix of its actors' names: none for a wait on the
    /// list, whose asks would take up every app in it (DST-FINDINGS 308), or for any other wait. A status wait is held
    /// only once its whole read was answered, so only after the route's own check let its caller read the app: the
    /// platform's, or the app's policy's for its own tenant's caller (`ControlRequest::MayRead`), decision 221's (b).
    pub fn status_waits_on(&self) -> &[String] {
        let At::Status(StatusAt::Change(waiting)) = self.at.as_ref() else {
            return &[];
        };
        &waiting.asked
    }

    pub fn moved_by(&self, heard: &NodeHeard<'_>) -> bool {
        if let At::Held { wakes, .. } = self.at.as_ref() {
            return match heard {
                NodeHeard::Start(actor) | NodeHeard::Commit(actor) => *actor == wakes.as_str(),
                NodeHeard::Adopted(_) => false,
                NodeHeard::NodeWent => true,
            };
        }
        matches!(self.at.as_ref(), At::Status(StatusAt::Change(waiting)) if waiting.moved_by(heard))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    Ask(Asking),
    Admit(Admitting),
    /// A file's bytes, for the node to put on the store under this name before the move that names them (S-READ-08).
    Store(Storing),
    /// A file a read was let through to, for the node to read off the store under this name (S-READ-08).
    Fetch(Fetching),
    /// Reads a page's rows' out-of-line fields need of their record actors, which the node may ask at once
    /// (`ShellsNode::ask_all`), each heard in the page's row order (`Api::heard_all`) (S-READ-04).
    AskAll(AskingAll),
    Done(ApiAnswer),
}

/// The reads one turn of a page's hydration asks: reads alone, never a move, of record actors, at most
/// [`HYDRATION_READS_AT_ONCE`] of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskingAll {
    asks: Vec<(String, Vec<u8>)>,
    page: Box<HydratingPage>,
}

impl AskingAll {
    /// Each read's actor and body, in the page's row order.
    #[must_use]
    pub fn asks(&self) -> &[(String, Vec<u8>)] {
        &self.asks
    }
}

/// Outcome of the node streaming and hashing a `PUT /$value` request body up to its field budget (S-READ-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UploadRead {
    /// Whole body received within the field budget, hashed on the fly, ready to be streamed to the store.
    Ready(Blob),
    /// Body exceeded the field budget while streaming; any local spool was discarded.
    TooLarge,
    /// Body framing was malformed or cut short before its declared length; any local spool was discarded.
    Malformed,
    /// Local spool I/O failed; nothing was written to the store.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storing {
    pub object: String,
    pub blob: Blob,
    writing: Box<Writing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetching {
    pub object: String,
    file: Box<FileRead>,
}

impl Fetching {
    /// Inclusive byte range `[start, end_inclusive]` requested for a `206 Partial Content` fetch, or `None` for a
    /// full-object `200 OK` read (S-READ-08, RFC 9110).
    #[must_use]
    pub fn range(&self) -> Option<(u64, u64)> {
        self.file.range
    }

    /// The size and hash of the file the record names, which what the store holds must match (S-READ-08).
    #[must_use]
    pub fn named(&self) -> (u64, &[u8]) {
        (self.file.blob.size.0, &self.file.blob.hash)
    }
}

/// What a node that streams a file read's body itself found on the store, before any of the body is read (S-READ-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOpened {
    /// The store could not be read.
    Unread,
    /// Nothing under this name.
    Missing,
    /// Bytes of another size than the record names.
    Differs,
    /// The bytes asked for, held by the node to send after the answer's head.
    Held,
}

/// A parsed single RFC 9110 `Range: bytes=...` specifier (S-READ-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ByteRangeSpec {
    Closed { start: u64, end: u64 },
    From { start: u64 },
    Suffix { length: u64 },
}

/// What a `/$value` file route asks once the record's read authorization lets its blob field through (S-READ-08).
#[derive(Clone, Debug, PartialEq, Eq)]
enum FileAsked {
    Head,
    Get {
        range: Option<ByteRangeSpec>,
        if_range: Option<String>,
    },
}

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
    /// The platform sets one part of a pair this tenant has bound, its agent kinds or its keys: the input is its issuer,
    /// audience and that part, in that order.
    ChangeBinding {
        key: u64,
        tenant: TenantId,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    },
    /// The platform reads back a pair this tenant has bound: its marks, its kinds and its cap, never its keys.
    ReadBinding {
        tenant: TenantId,
        issuer: String,
        audience: String,
    },
    MakeApp {
        key: u64,
        readable: String,
        nonce: NonceBytes,
    },
    WriteVaultKey {
        key: u64,
        app: AppId,
        handle: String,
        expected: u64,
        user: Option<OpaqueId>,
        tenant: Option<TenantId>,
        remove: bool,
    },
    /// The platform holds an app of this tenant, or releases it (S-EVOLVE-15).
    HoldApp {
        app: AppId,
        tenant: TenantId,
        release: bool,
        key: String,
    },
    /// The platform deletes an app of this tenant (S-TENANT-09). A retry under the same key once the delete is done
    /// answers 410 gone, not its 200 again: the app is read as retired before the key is, and a caller reads 410 as done.
    DeleteApp {
        app: AppId,
        tenant: TenantId,
        key: u64,
    },
    Propose {
        app: AppId,
        key: String,
        bundle: Vec<u8>,
        check_only: bool,
        wait_ms: Option<u64>,
        source: Option<String>,
    },
    AskDecision {
        app: AppId,
        asked: Asked,
        record: OpaqueId,
    },
    /// Moves to simulate (S-READ-10): the caller's body, which only the simulation program reads.
    Simulate {
        app: AppId,
        asked: Vec<u8>,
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
        action: MoveOf,
        key: String,
        conditions: Conditions,
        made: bool,
    },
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
        /// It asks for the record's file (full, ranged, or HEAD), not its fields (S-READ-08).
        file: Option<FileAsked>,
    },
    Status(Box<StatusAsked>),
    AppStatus(Box<StatusAsked>),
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
    UploadGrant {
        app: AppId,
        actor: ActorId,
        set: Name,
        record: String,
        upload_path: String,
        requested_action: Option<Name>,
        key: String,
        ttl_ms: u64,
        origin: Option<BrowserOrigin>,
        input: Vec<(String, Value)>,
        input_header: Option<String>,
        nonce: NonceBytes,
    },
    Answer(ApiAnswer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GrantingUpload {
    caller: Box<VerifiedCaller>,
    app: AppId,
    actor: ActorId,
    set: Name,
    record: String,
    upload_path: String,
    requested_action: Option<Name>,
    key: String,
    ttl_ms: u64,
    origin: Option<BrowserOrigin>,
    input: Vec<(String, Value)>,
    input_header: Option<String>,
    nonce: NonceBytes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Conditions {
    if_match: Option<u64>,
    pinned: Option<String>,
    /// The request's traceparent, which the commit keeps if it is one (the kernel reads it) so the move joins its trace.
    trace: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum OfApp {
    Described(Describing),
    List {
        set: Name,
        ask: ListAsk,
        pinned: Option<String>,
        least: Vec<(String, u64)>,
    },
    Events {
        set: Name,
        ask: ListAsk,
        after: Option<u64>,
    },
    Commits {
        actor: ActorId,
        from: u64,
    },
    NotServedYet {
        what: &'static str,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AskedOne {
    set: Name,
    id: String,
    actor: ActorId,
    action: Name,
    input: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Binding {
    issuer: Value,
    audience: Value,
    input: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Proposing {
    control: String,
    principal: Principal,
    key: String,
    hash: String,
    bundle: Vec<u8>,
    parent: String,
    position: u64,
    tries: Attempts,
    ended_unknown: u64,
    check_only: bool,
    wait_ms: Option<u64>,
    refused_at: Option<String>,
    /// The ref an app source pinned the bundle from, journaled beside the proposal (decision 190).
    source: Option<String>,
    /// What the deploy's answer tells of its verdict's vacuity search: the actions not shown and those skipped
    /// (`vacuity_told`), none until admission has a verdict.
    told: Vec<(&'static str, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    /// A delivery to an inbound route on its way (S-DOOR-05).
    Hook(Box<hooks::HookAt>),
    Verifying {
        verification: VerifyingAsk,
        job: Job,
        nonce: NonceBytes,
    },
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
    /// A binding read back for the platform.
    BindingRead,
    /// Whose a pair is, by its claim in the cluster's log, before a part of its binding is set there by `asked`.
    TenantOfPair {
        tenant: TenantId,
        asked: PlatformRequest,
    },
    KeyToWrite {
        writing: Box<KeyWriting>,
    },
    KeyWriteDecided {
        writing: Box<KeyWriting>,
    },
    WritingVaultKey,
    TenantOfKey {
        writing: Box<KeyWriting>,
        tenant: TenantId,
        app: AppId,
    },
    /// The platform's hold of an app or its release, asked of the app's control actor once the cluster's log names the
    /// tenant's log (S-EVOLVE-15).
    TenantOfHold {
        asked: Box<ControlRequest>,
        tenant: TenantId,
        app: AppId,
    },
    /// The platform's delete of an app, asked of the app's control actor once the cluster's log names the tenant's log
    /// (S-TENANT-09).
    TenantOfDelete {
        asked: Box<ControlRequest>,
        key: u64,
        tenant: TenantId,
        app: AppId,
    },
    /// The app's control actor's answer to its delete, which the tenant's log `log` then takes from the platform naming
    /// the position it rests on (S-TENANT-09, S-LOG-11).
    DeleteDecided {
        log: String,
        key: u64,
        app: AppId,
    },
    /// The tenant's log taking an app's delete, which destroys its keys and retires its id (S-TENANT-09).
    DeletingApp,
    MakingApp {
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    },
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
        source: Option<String>,
    },
    MayPropose {
        proposing: Box<Proposing>,
    },
    PointerOfProposal {
        proposing: Box<Proposing>,
    },
    OwnProposal {
        proposing: Box<Proposing>,
        deploy: u64,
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
    /// The people a request's `User` inputs name by subject, on the way to their ids (S-AUTH-01), and the route they
    /// go back to.
    Subjects {
        resuming: Resuming,
        subjects: Subjects,
    },
    Moving(Box<MoveTask>),
    /// A request of the app's control actor, once the platform log names the app's actors, and what hears its answer.
    AppToControl {
        asked: Box<ControlRequest>,
        then: Box<At>,
    },
    ControlAsked,
    HolderBySubject {
        caller: Box<VerifiedCaller>,
        subject: String,
        app: AppId,
        gives: bool,
        grant: (Grantable, Option<Value>),
        key: String,
    },
    TenantOfGrant {
        asked: Box<PlatformGranting>,
    },
    HolderInTenant {
        asked: Box<PlatformGranting>,
        log: String,
    },
    /// A change the app's control actor journals, a grant's or a hold's, answered done at its position.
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
    Listing(Box<Listing>),
    Changes(Box<Changes>),
    /// A wait held on the node until this actor commits, or for as long as a wait is held, and then this ask again.
    Held {
        wakes: String,
        body: Vec<u8>,
        then: Box<At>,
    },
    ReadingCommits {
        bundle: String,
    },
    ReadingHistory {
        actor: String,
        bundle: String,
        actors: String,
        set: Name,
    },
    Status(StatusAt),
    UnlessARepeat {
        actor: String,
        served: MoveServed,
        code: &'static str,
    },
    /// Pre-body policy & state check on `PUT /$value` before reading any body bytes (S-READ-08).
    UploadHeadDecided {
        writing: Box<Writing>,
        budget: Bytes,
        repeat_only: Option<&'static str>,
    },
    /// Node streams and hashes the `PUT /$value` body up to `budget` bytes (`NodeAsk::ReadUpload`, S-READ-08).
    ReadingUpload {
        writing: Box<Writing>,
        budget: Bytes,
        repeat_only: Option<&'static str>,
    },
    UploadDecided {
        writing: Box<Writing>,
        blob: Blob,
        object: String,
    },
    AppToUploadGrant {
        granting: Box<GrantingUpload>,
    },
    PointerOfUploadGrant {
        granting: Box<GrantingUpload>,
        actors: String,
    },
    UploadGrantDecided {
        granting: Box<GrantingUpload>,
        action: Name,
        budget: Bytes,
        bundle: String,
        include_action_header: bool,
    },
    AppToServe {
        serving: Box<Serving>,
    },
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
    AppToSimulate {
        simulating: Box<Simulating>,
    },
    GrantsToSimulate {
        simulating: Box<Simulating>,
    },
    MayReadToSimulate {
        simulating: Box<Simulating>,
    },
    PointerToSimulate {
        simulating: Box<Simulating>,
    },
    /// The simulation program asked of the node, with all the route has read so far (`NodeAsk::Simulate`).
    Simulating {
        simulating: Box<Simulating>,
    },
    /// This actor's snapshot asked, and these still to ask, before the program runs again.
    SnapshotToSimulate {
        simulating: Box<Simulating>,
        actor: String,
        wanted: Vec<String>,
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct KeyWriting {
    log: String,
    key: u64,
    input: Vec<(String, Value)>,
    principal: Principal,
    user: Option<OpaqueId>,
    remove: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MoveServed {
    bundle: String,
    action: Name,
    pinned: Option<String>,
    made: Option<String>,
}

/// What a move's path asks: the action it names, or a blob field's upload, these bytes, whose action is one of its
/// record type's that take stored bytes, as the version serving it declares: the one the upload names, or the only one
/// (S-READ-08).
#[derive(Clone, Debug, PartialEq, Eq)]
enum MoveOf {
    Action(Name),
    Upload {
        declared_length: Option<u64>,
        action: Option<Name>,
    },
}

/// A move's write, as its route starts it on the record's actor once all it waits on is done.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Writing {
    bare: String,
    asked: Conditional,
    actors: String,
    actor: String,
    served: MoveServed,
}

/// A read of a file the authenticator let through: the bytes its record names, and the names they may stand under on the store,
/// the one they are moved to first.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FileRead {
    blob: Blob,
    names: Vec<String>,
    bundle: String,
    /// The position of the read that let it through, its answer's ETag, which an upload's If-Match names.
    position: u64,
    /// Inclusive `[start, end_inclusive]` byte range when answering `206 Partial Content`, or `None` for full `200`.
    range: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Serving {
    principal: Principal,
    /// The roles its credential caps it to (S-AUTH-08), which keep it to what anyone holding the app's id reads of the
    /// sheet.
    only_roles: Option<Vec<Name>>,
    app: AppId,
    asked: OfApp,
    readers: Authority,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Authorizing {
    principal: Principal,
    /// Who asked, under whose issuer a person its moves' `User` inputs name by subject is found, as a move's are.
    caller: Box<VerifiedCaller>,
    read: Vec<PlatformPosition>,
    moves: Vec<AskedOne>,
    /// Each move's answer, by its place in `moves`, once its actor has answered it.
    answers: Vec<Option<String>>,
    /// The places in `moves` of the moves the ask in flight asks, all of one actor.
    asking: Vec<usize>,
    bundle: String,
    /// The position of its app's control log the pointer was read at, which each move it asks about is built under.
    under: u64,
}

/// A simulation the route gathers for the program (S-READ-10, docs/design/sim-anywhere.md section 8): what its caller
/// asked, and what the route has read of the app for it so far. The snapshots are the kernel's bytes, which only the
/// program reads (S-READ-01).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Simulating {
    app: AppId,
    principal: Principal,
    /// Who asked, under whose issuer a person its moves' `User` inputs name by subject is found, as a move's are.
    caller: Box<VerifiedCaller>,
    asked: Vec<u8>,
    /// The first asked move whose `as` names a person other than the caller: a run that reads as someone else, which
    /// needs the policy to let the caller read the app's grants and every record the run reads, whole.
    as_another: Option<usize>,
    actors: String,
    grants: Vec<u8>,
    now_ms: u64,
    bundle: String,
    verdict: String,
    /// Raw bundle source bytes (`source.bundle`) when present beside the verdict so `temper-simulate` loads via
    /// `temper-load` without stored IR; `None` falls back to legacy `verdict.stored` during Wave 1.
    source: Option<String>,
    /// What admission compiled of each module the verdict names, in the file its line names (`<hash>.artefact`), as hex:
    /// what serving loads the app's modules from. A file that is not there is left out, and the program names the module
    /// it can't load.
    artefacts: Vec<(String, String)>,
    snapshots: BTreeMap<String, Vec<u8>>,
    /// The id each person its moves name by subject goes by, as the tenant's log said before the program ran
    /// (`Subjects`): the program puts each in place of its subject, so no run asks anyone.
    subjects: Vec<(String, OpaqueId)>,
}

impl Simulating {
    /// The program's request: section 8's JSON, with the caller's body as it sent it, which `read_of` found an object.
    fn request(&self) -> Option<Vec<u8>> {
        let principal = to_json(&Value::Principal(self.principal.clone()), DepthLeft::of(RECURSION)).ok()?;
        let principal = written(&principal, DepthLeft::of(RECURSION))?;
        let snapshots: Vec<(&str, String)> = self
            .snapshots
            .iter()
            .map(|(actor, bytes)| (actor.as_str(), quoted(&hex_of(bytes))))
            .collect();
        let artefacts: Vec<(&str, String)> = self
            .artefacts
            .iter()
            .map(|(file, hex)| (file.as_str(), quoted(hex)))
            .collect();
        let subjects: Vec<(&str, String)> = self
            .subjects
            .iter()
            .map(|(subject, id)| (subject.as_str(), quoted(id.as_str())))
            .collect();
        let issuer = own_issuer(Some(&self.caller)).map_or_else(|| String::from("null"), quoted);
        let mut fields = vec![
            ("asked", String::from_utf8(self.asked.clone()).ok()?),
            ("bundle", quoted(&self.bundle)),
            ("verdict", quoted(&self.verdict)),
            ("artefacts", written_object(&artefacts)),
            ("principal", principal),
            ("grants", quoted(&hex_of(&self.grants))),
            ("now_ms", self.now_ms.to_string()),
            ("actors", written_object(&snapshots)),
            ("subjects", written_object(&subjects)),
            ("issuer", issuer),
        ];
        if let Some(source) = &self.source {
            fields.push(("source", quoted(source)));
        }
        Some(written_object(&fields).into_bytes())
    }

    fn control(&self) -> String {
        format!("{}{CONTROL_ACTOR}", self.actors)
    }

    /// The refusal of a run as another person this caller may not see as: which move, and why.
    fn not_your_move(&self, why: &str) -> ApiAnswer {
        let at = self.as_another.unwrap_or_default();
        answer(
            Status::NotAllowed,
            &[
                ("code", quoted("not_your_move")),
                ("move", at.to_string()),
                ("why", quoted(why)),
            ],
        )
    }
}

/// The first move of a simulation's body that runs as someone other than this caller (S-READ-10), by `runs_as`: the
/// route's one gate on simulating as another person. A body `read_of` did not find an object, or a move whose `as` is
/// malformed, names none: the program refuses what is malformed.
fn as_another(asked: &[u8], caller: &Principal) -> Option<usize> {
    let Some(Json::Object(fields)) = parse(asked) else {
        return None;
    };
    let moves = fields.iter().find(|(key, _)| key == "moves").map(|(_, moves)| moves);
    let Some(Json::Array(moves)) = moves else {
        return None;
    };
    moves.iter().position(|one| {
        let Json::Object(one) = one else { return false };
        let said_as = one.iter().find(|(key, _)| key == "as").map(|(_, said_as)| said_as);
        matches!(runs_as(caller, said_as), Ok(Some(Runs::Other(_))))
    })
}

/// Who a simulated move runs as (S-READ-10).
pub enum Runs {
    /// The caller, or, for a person, one of its own agents.
    Own(Principal),
    /// Anyone else: allowed only to a caller who may read the app's grants and every record the run reads.
    Other(Principal),
}

impl Runs {
    #[must_use]
    pub fn principal(&self) -> &Principal {
        match self {
            Self::Own(principal) | Self::Other(principal) => principal,
        }
    }
}

/// Who a simulated move's `as` names, by the ids the app's grants name people and agents by; none when it names nothing
/// this caller may run as. A person runs as itself and its own agents, and an agent only as itself, so its own person
/// and the person's other agents are others to it.
///
/// # Errors
///
/// Why `as` is no caller: not an object, a field it can't hold, or an agent kind that is no name.
pub fn runs_as(caller: &Principal, said_as: Option<&Json>) -> Result<Option<Runs>, NotSimulable> {
    let Some(said_as) = said_as else {
        return Ok(Some(Runs::Own(caller.clone())));
    };
    let Json::Object(fields) = said_as else {
        return Err("as is an object".into());
    };
    if let Some((unknown, _)) = fields
        .iter()
        .find(|(name, _)| !["person", "client_id", "agent_kind"].contains(&name.as_str()))
    {
        return Err(format!("as holds no field {unknown}").into());
    }
    let text = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .and_then(|(_, value)| match value {
                Json::Text(value) => Some(value.as_str()),
                Json::Null | Json::Bool(_) | Json::Number(_) | Json::Array(_) | Json::Object(_) => None,
            })
    };
    let person = text("person").map(|person| OpaqueId::new(person.to_owned()));
    let client = text("client_id").map(|client| OpaqueId::new(client.to_owned()));
    let kind = text("agent_kind")
        .map(|kind| Name::parse(kind).map_err(|_| format!("{kind} is no agent kind")))
        .transpose()?;
    let own = caller.person();
    let Some(person) = person.or_else(|| own.cloned()) else {
        return Ok(None);
    };
    let is_own_person = own == Some(&person);
    let runs = match client {
        None => Principal::verified(CallerKind::Person, person, None),
        Some(client) => Principal::verified_agent(client, person, kind),
    };
    let own_run = is_own_person
        && match caller.kind() {
            CallerKind::Person => true,
            CallerKind::AgentForPerson => runs == *caller,
            CallerKind::App | CallerKind::Platform | CallerKind::Anonymous | CallerKind::Hook => false,
        };
    Ok(Some(if own_run { Runs::Own(runs) } else { Runs::Other(runs) }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MoveTask {
    task: ClaimedMove,
    actors: String,
    actor: String,
    served: MoveServed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    principal: Principal,
    actor: ActorId,
    set: Name,
    record: String,
    ask: ListAsk,
    pinned: Option<String>,
    least: Option<u64>,
    page: Option<PageAsked>,
    file: Option<FileAsked>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReadAsked {
    actors: String,
    set: Name,
    select: Vec<String>,
    least: Option<u64>,
    /// It asks for the record's file, which its actor's read lets through only if it lets its blob field through.
    file: Option<FileAsked>,
    /// The read's request, which a read held past its least position asks again once its actor moves (S-WORK-04).
    body: Vec<u8>,
    /// When a held read stops waiting, on the node's clock, once it has been held.
    until_ms: Option<u64>,
}

/// A list asked of its app's index, and what its answer is shown with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Listing {
    bundle: String,
    under: u64,
    actors: String,
    index: String,
    set: Name,
    filter: Option<Filter>,
    order: Vec<(String, bool)>,
    principal: Principal,
    select: Vec<String>,
    next_before: String,
    /// The encoded `ListAsked`, which a list held past a minimum position asks again once the index commits (S-WORK-04).
    body: Vec<u8>,
    /// When a held list stops waiting, on the node's clock, once it has been held.
    until_ms: Option<u64>,
}

/// A page of changes asked of its app's index, and what a held one asks again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Changes {
    bundle: String,
    under: u64,
    actors: String,
    index: String,
    set: Name,
    filter: Option<Filter>,
    principal: Principal,
    after: Option<u64>,
    body: Vec<u8>,
    until_ms: Option<u64>,
}

/// Which index-backed surface is hydrating out-of-line rows from their record actors.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HydratingTarget {
    Listing {
        listing: Listing,
        next: Option<Vec<u8>>,
        count: Option<u64>,
        index_at: Option<u64>,
    },
    Changes {
        changes: Changes,
        index_at: Option<u64>,
    },
}

/// Page state while `temper-api` hydrates out-of-line fields via normal `ReadRequest` calls to each row's record
/// actor (S-READ-01, S-READ-02, S-READ-04).
#[derive(Clone, Debug, PartialEq, Eq)]
struct HydratingPage {
    target: HydratingTarget,
    rows: Vec<ListedRow>,
    cursor: usize,
    resolved: Vec<ListedRow>,
}

struct HydrateContext<'a> {
    bundle: &'a str,
    under: u64,
    actors: &'a str,
    set: &'a Name,
    filter: Option<&'a Filter>,
    principal: &'a Principal,
    select: &'a [String],
}

impl HydratingPage {
    fn context(&self) -> HydrateContext<'_> {
        match &self.target {
            HydratingTarget::Listing { listing, .. } => HydrateContext {
                bundle: listing.bundle.as_str(),
                under: listing.under,
                actors: listing.actors.as_str(),
                set: &listing.set,
                filter: listing.filter.as_ref(),
                principal: &listing.principal,
                select: listing.select.as_slice(),
            },
            HydratingTarget::Changes { changes, .. } => HydrateContext {
                bundle: changes.bundle.as_str(),
                under: changes.under,
                actors: changes.actors.as_str(),
                set: &changes.set,
                filter: changes.filter.as_ref(),
                principal: &changes.principal,
                select: &[],
            },
        }
    }
}

fn row_needs_hydration(row: &ListedRow, select: &[String], filter: Option<&Filter>) -> bool {
    row.needs_hydration(select) || (filter.is_some() && !row.omitted.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Moving {
    principal: Principal,
    /// Who asked, under whose issuer a person its `User` inputs name by subject is found (S-AUTH-01); none for a hook,
    /// whose moves name no one by subject.
    caller: Option<Box<VerifiedCaller>>,
    read: Vec<PlatformPosition>,
    actor: ActorId,
    request: Vec<(String, Value)>,
    set: Name,
    record: String,
    action: MoveOf,
    key: String,
    conditions: Conditions,
    made: bool,
    /// The input as it was asked, once a person named by subject in no `User` input has been turned for the request's
    /// digest (`MoveRequest::asked`); none until then, or when there is none.
    asked: Option<Vec<(String, Value)>>,
}

/// One of a route's moves as its subjects are found in it: its record's set, its action and its input.
type OneMove = (Name, Name, Vec<(String, Value)>);

/// A request's people named by subject, turned in one step (S-AUTH-01's default, S-EVOLVE-05's subject table): each
/// distinct subject is asked of the caller's tenant's log once, its answer kept for this request alone and never by the
/// node (`Asking::for_the_request_alone`), and once each is answered every id is put in place at once, so no subject is
/// stored and the field reads back as the id. A move one of its own subjects refuses is refused by that code, and the
/// others go on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Subjects {
    /// Each distinct subject, in the order the moves first name it, with its id once the log has said.
    named: Vec<(String, Option<OpaqueId>)>,
    /// Where each id goes: the move's place among the request's, its input's key and its subject's place in `named`.
    places: Vec<(usize, String, usize)>,
    /// Where each id goes in the move's input as asked, which its digest takes, of a person named by subject in an input
    /// the bundle does not type `User` (a move's own route only, `MoveRequest::asked`), as `places` holds them.
    asked: Vec<(usize, String, usize)>,
    /// Each move one of its own subjects refuses: its place and the code.
    refused: Vec<(usize, &'static str)>,
    /// Whether a move names someone by subject at the top of its input while the authorizer can't read its bundle: what the
    /// authorizer can't turn it into is not sent on as text, and the request is asked again later (503).
    unread: bool,
}

impl Subjects {
    /// Every subject these moves give a `User` input, each with its place among the request's, in one pass, and, `as_asked`,
    /// every one they give an input of another type in the form a `User` input takes, for the digest of the move as
    /// asked. A move whose bundle the authorizer can't read is left for its schema to judge, unless it names someone by subject
    /// at the top of its input (`unread`). A move whose action the bundle lacks is left for its schema to judge.
    fn of(
        held: Option<&LoadedBundle>,
        moves: impl IntoIterator<Item = (usize, OneMove)>,
        caller: Option<&VerifiedCaller>,
        as_asked: bool,
    ) -> Self {
        let mut subjects = Self::default();
        let own = own_issuer(caller);
        for (of, (set, action, request)) in moves {
            let Some(held) = held else {
                subjects.unread |= request.iter().any(|(_, given)| names_a_subject(given));
                continue;
            };
            let Some(declared) = held.app().action(&set, &action) else {
                continue;
            };
            let mut these = Vec::new();
            for (key, given) in &request {
                match subject_named(declared, key, given, own) {
                    Ok(Some(subject)) => these.push((key.clone(), subject, true)),
                    Ok(None) => {
                        let asked = as_asked.then(|| subject_as_asked(given, own)).flatten();
                        these.extend(asked.map(|subject| (key.clone(), subject, false)));
                    }
                    Err(code) => {
                        subjects.refused.push((of, code));
                        these.clear();
                        break;
                    }
                }
            }
            for (key, subject, turned) in these {
                let at = match subjects.named.iter().position(|(named, _)| *named == subject) {
                    Some(at) => at,
                    None => {
                        subjects.named.push((subject, None));
                        subjects.named.len().saturating_sub(1)
                    }
                };
                if turned {
                    subjects.places.push((of, key, at));
                } else {
                    subjects.asked.push((of, key, at));
                }
            }
        }
        subjects
    }

    /// The first subject the tenant's log has not yet said of.
    fn unasked(&self) -> Option<&str> {
        let (subject, _) = self.named.iter().find(|(_, id)| id.is_none())?;
        Some(subject)
    }

    /// The id the tenant's log said the subject `unasked` names goes by; false when every one was answered.
    fn heard(&mut self, id: OpaqueId) -> bool {
        let Some((_, slot)) = self.named.iter_mut().find(|(_, id)| id.is_none()) else {
            return false;
        };
        *slot = Some(id);
        true
    }
}

/// The route a request's ids go back to once the tenant's log has said who each person is: a move (S-AUTH-01) or a
/// probe of moves (`POST /api/authorize`, S-READ-03) or a simulation (S-READ-10), each turning its subjects by the one
/// step (`Subjects`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Resuming {
    Move {
        moving: Box<Moving>,
        actors: String,
        pointer: (String, u64),
    },
    Authorize {
        authorizing: Box<Authorizing>,
        actors: String,
    },
    /// A simulation, whose moves are filled by each run from its seed (`drawn`): the program puts each id in place.
    Simulate { simulating: Box<Simulating> },
}

impl Resuming {
    fn caller(&self) -> Option<&VerifiedCaller> {
        match self {
            Self::Move { moving, .. } => moving.caller.as_deref(),
            Self::Authorize { authorizing, .. } => Some(&authorizing.caller),
            Self::Simulate { simulating } => Some(&simulating.caller),
        }
    }

    fn bundle(&self) -> &str {
        match self {
            Self::Move { pointer, .. } => &pointer.0,
            Self::Authorize { authorizing, .. } => &authorizing.bundle,
            Self::Simulate { simulating } => &simulating.bundle,
        }
    }

    /// Puts each id in place of the subject it was found for, at once; false when one is not there to replace. A
    /// simulation is given every id, for its runs to put in place of what each fills.
    fn place(&mut self, subjects: &Subjects) -> bool {
        if let Self::Simulate { simulating } = self {
            let named: Option<Vec<(String, OpaqueId)>> = subjects
                .named
                .iter()
                .map(|(subject, id)| Some((subject.clone(), id.clone()?)))
                .collect();
            let Some(named) = named else {
                return false;
            };
            simulating.subjects = named;
            return true;
        }
        for (of, key, at) in &subjects.places {
            let input = match self {
                Self::Move { moving, .. } if *of == 0 => &mut moving.request,
                Self::Move { .. } | Self::Simulate { .. } => return false,
                Self::Authorize { authorizing, .. } => match authorizing.moves.get_mut(*of) {
                    Some(asked) => &mut asked.input,
                    None => return false,
                },
            };
            let id = subjects.named.get(*at).and_then(|(_, id)| id.clone());
            let (Some(id), Some((_, given))) = (id, input.iter_mut().find(|(named, _)| named == key)) else {
                return false;
            };
            *given = Value::User(id);
        }
        if subjects.asked.is_empty() {
            return true;
        }
        let Self::Move { moving, .. } = self else {
            return false;
        };
        let mut asked = moving.request.clone();
        for (of, key, at) in &subjects.asked {
            let id = subjects.named.get(*at).and_then(|(_, id)| id.clone());
            let (0, Some(id), Some((_, given))) = (*of, id, asked.iter_mut().find(|(named, _)| named == key)) else {
                return false;
            };
            *given = Value::User(id);
        }
        moving.asked = Some(asked);
        true
    }
}

/// Whether this value names someone by subject: a record with a `subject`, as a `User` input given by subject is.
fn names_a_subject(given: &Value) -> bool {
    matches!(given, Value::Record(fields) if fields.iter().any(|(field, _)| field.as_str() == "subject"))
}

/// The subject this value names a person by, in the form a `User` input takes one (`{"subject": "<s>"}`, under the
/// caller's own issuer if it names one), whatever the input's type: a move's digest takes the id that person goes by in
/// its place, as a `User` input's (`MoveRequest::asked`).
fn subject_as_asked(given: &Value, own: Option<&str>) -> Option<String> {
    let Value::Record(fields) = given else {
        return None;
    };
    let mut subject = None;
    for (field, held) in fields.iter() {
        match (field.as_str(), held) {
            ("subject", Value::Text(text)) => subject = Some(text.as_str().to_owned()),
            ("issuer", Value::Text(issuer)) if Some(issuer.as_str()) == own => {}
            _ => return None,
        }
    }
    subject
}

/// The subject a move's input at this key gives a person by, if it is a `User` input given as `{"subject": "<s>"}`, an
/// option's as its value's (S-IR-06). One naming another issuer, which may be another tenant's, is refused
/// `subject_of_another_issuer`, and one holding anything else `subject_not_named`. A record with no subject is no
/// person's, `{"Some": v}` among them, and is left for the schema to refuse as a wrong type naming its key. The route
/// reads it of a move as given, and the simulation program of each run's filled move, under the issuer the route says.
///
/// # Errors
///
/// The code the move is refused by.
pub fn subject_named(
    declared: &Action,
    key: &str,
    given: &Value,
    own: Option<&str>,
) -> Result<Option<String>, &'static str> {
    let input = declared.input.keys.iter().find(|input| input.name.as_str() == key);
    let is_user = input.is_some_and(|input| input.ty == Type::User || held_by_option(&input.ty) == Some(&Type::User));
    let (true, Value::Record(fields)) = (is_user, given) else {
        return Ok(None);
    };
    let named = |name: &str| {
        fields
            .iter()
            .find(|(field, _)| field.as_str() == name)
            .map(|(_, held)| held)
    };
    let Some(subject) = named("subject") else {
        return Ok(None);
    };
    let issuer_holds = match named("issuer") {
        None => true,
        Some(Value::Text(issuer)) => Some(issuer.as_str()) == own,
        Some(_) => return Err("subject_not_named"),
    };
    let Value::Text(subject) = subject else {
        return Err("subject_not_named");
    };
    if !issuer_holds {
        return Err("subject_of_another_issuer");
    }
    if fields
        .iter()
        .any(|(field, _)| !matches!(field.as_str(), "subject" | "issuer"))
    {
        return Err("subject_not_named");
    }
    Ok(Some(subject.as_str().to_owned()))
}

/// The issuer a caller was verified under, which a person it names by subject is found under (S-AUTH-01's default).
fn own_issuer(caller: Option<&VerifiedCaller>) -> Option<&str> {
    caller
        .and_then(|caller| caller.verified_under.as_ref())
        .map(|under| under.issuer.as_str())
}

/// Each simulated move's inputs as its subjects are found in them: for each value an input may take once a run fills it
/// (`drawn::may_be`), the move at its place, giving that input alone. A move the program will refuse is skipped, for
/// it to refuse.
fn simulated_moves(asked: &[u8]) -> Vec<(usize, OneMove)> {
    let Some(Json::Object(fields)) = parse(asked) else {
        return Vec::new();
    };
    let Some(Json::Array(moves)) = fields.iter().find(|(key, _)| key == "moves").map(|(_, moves)| moves) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (at, one) in moves.iter().enumerate() {
        let Json::Object(one) = one else { continue };
        let field = |name: &str| one.iter().find(|(key, _)| key == name).map(|(_, held)| held);
        let (Some(Json::Text(record)), Some(Json::Text(action)), Some(input)) =
            (field("record"), field("action"), field("input"))
        else {
            continue;
        };
        let (Ok((set, _)), Ok(action)) = (drawn::record_named(record), Name::parse(action)) else {
            continue;
        };
        for whole in drawn::may_be(input) {
            let Json::Object(keys) = whole else { continue };
            for (key, given) in keys {
                for value in drawn::may_be(given) {
                    if let Some(value) = as_value(value.clone()) {
                        found.push((at, (set.clone(), action.clone(), vec![(key.clone(), value)])));
                    }
                }
            }
        }
    }
    found
}

fn asking(actor: String, body: Vec<u8>, at: At) -> Turn {
    Turn::Ask(Asking {
        actor,
        body,
        wait_ms: 0,
        at: Box::new(at),
    })
}

/// An ask of `actor` whose body is this, which is unavailable if it could not be written.
fn asking_of<E>(actor: String, body: Result<Vec<u8>, E>, at: At) -> Turn {
    body.map_or_else(|_| done(unavailable()), |body| asking(actor, body, at))
}

/// A wait the node holds until this actor commits, or for as long as a wait is held, and then this ask of it again.
fn held(actor: &str, body: Vec<u8>, then: At) -> Turn {
    asking(
        String::from(actor),
        Vec::new(),
        At::Held {
            wakes: String::from(actor),
            body,
            then: Box::new(then),
        },
    )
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

fn frame(part: &[u8], framed: &mut Vec<u8>) {
    write_u64(u64::try_from(part.len()).unwrap_or(u64::MAX), framed);
    framed.extend_from_slice(part);
}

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

enum KeyOf {
    Key(String),
    Missing,
    PastItsLimit,
    /// A key under the hook verifier's own prefix, which only a hook's move is kept under.
    Reserved,
}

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
    // A caller's Idempotency-Key could collide with a key the hook verifier reserves; keys under the authenticator's prefix are
    // refused (S-DOOR-05, S-COMMIT-03).
    if key.starts_with(hooks::HOOK_KEYS) {
        return KeyOf::Reserved;
    }
    KeyOf::Key(key.to_owned())
}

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

fn position_in(text: &str) -> Option<u64> {
    text.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text)
        .parse()
        .ok()
}

/// The position a read waits for its record's actor to reach (`x-temper-min-position`), if its caller names one.
fn least_of(request: &ApiRequest) -> Result<Option<u64>, ApiAnswer> {
    one_header(request, MIN_POSITION_HEADER)?
        .map(|text| {
            position_in(text)
                .ok_or_else(|| refused_naming(Status::Malformed, "malformed_min_position", MIN_POSITION_HEADER))
        })
        .transpose()
}

/// The per-actor minimum positions a list waits for its app's index to reach (`x-temper-min-position`, S-LOG-03):
/// comma-separated `<actor>@<position>` pairs (bare actor id, full write-receipt actor name, or `index@<position>`).
/// A bare integer without an actor name is refused (S-READ-03).
fn list_least_of(request: &ApiRequest) -> Result<Vec<(String, u64)>, ApiAnswer> {
    let Some(header) = one_header(request, MIN_POSITION_HEADER)? else {
        return Ok(Vec::new());
    };
    let malformed = || refused_naming(Status::Malformed, "malformed_min_position", MIN_POSITION_HEADER);
    if header.is_empty() {
        return Err(malformed());
    }
    let mut parsed = Vec::new();
    for part in header.split(',') {
        let part = part.trim();
        let Some((actor, pos)) = part.split_once('@') else {
            return Err(malformed());
        };
        let (actor, pos) = (actor.trim(), pos.trim());
        if ActorId::new(actor).is_err() {
            return Err(malformed());
        }
        let pos: u64 = pos.parse().map_err(|_| malformed())?;
        parsed.push((actor.to_owned(), pos));
    }
    Ok(parsed)
}

/// Whether `text` carries a runtime tenant prefix (`t<32 hex>-`), so a prefixed actor name of another tenant or app is
/// refused rather than taken as a bare actor id of this app (S-TENANT-01).
fn looks_like_runtime_name(text: &str) -> bool {
    text.strip_prefix('t')
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(hex, _)| hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn conditions_of(request: &ApiRequest) -> Result<Conditions, ApiAnswer> {
    let if_match = one_header(request, IF_MATCH_HEADER)?
        .map(|text| position_in(text).ok_or_else(|| refused(Status::Malformed, "malformed_if_match")))
        .transpose()?;
    let pinned = pin_of(request)?;
    let trace = trace_of(&request.headers);
    Ok(Conditions {
        if_match,
        pinned,
        trace,
    })
}

/// A request's traceparent. Two or more are ignored rather than refused, as W3C's Trace Context says a receiver does
/// with one it can't use, so the move starts a trace of its own.
pub fn trace_of(headers: &[(String, String)]) -> Vec<u8> {
    let mut found = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(TRACEPARENT_HEADER));
    match (found.next(), found.next()) {
        (Some((_, value)), None) => value.trim().as_bytes().to_vec(),
        _ => Vec::new(),
    }
}

fn pin_of(request: &ApiRequest) -> Result<Option<String>, ApiAnswer> {
    match one_header(request, PIN_HEADER)? {
        Some("") => Err(refused(Status::Malformed, "malformed_pin")),
        Some(text) => Ok(Some(text.to_owned())),
        None => Ok(None),
    }
}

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

/// The pinned ref a proposal names, if it names one: only beside a claim of its bytes' hash, which is what binds the ref
/// to these bytes, and only a ref to an immutable id (decision 190).
fn source_of(request: &ApiRequest) -> Result<Option<String>, ApiAnswer> {
    let Some(source) = one_header(request, SOURCE_HEADER)? else {
        return Ok(None);
    };
    if !names_a_pin(source) || one_header(request, CLAIMED_BUNDLE_HEADER)?.is_none() {
        return Err(refused_naming(Status::Malformed, MALFORMED_SOURCE, SOURCE_HEADER));
    }
    Ok(Some(source.to_owned()))
}

/// Where a file's bytes stand on the store: unnamed, as an upload puts them, and named, once the move that names them
/// has committed (S-READ-08).
const UNNAMED: &str = "up";
const NAMED: &str = "named";

/// A file's name on the store: under its app's prefix, the actors' (kernel ids only, of fixed width and ending in `-`, so
/// that no app's is the start of another's: S-TENANT-09), where it stands, its record's actor and the hash of its bytes.
/// One listing of `files/<prefix>` finds every byte of an app.
fn file_object(actors: &str, under: &str, bare: &str, blob: &Blob) -> String {
    format!("files/{actors}/{under}/{bare}/{}", hex_of(&blob.hash))
}

/// The action of this record type that takes stored bytes which its upload route runs, and its file's size budget: the
/// one its blob field declares, or else a request body's, which bounds every budget while the shell reads a whole
/// request into memory (C-04). When the upload names its action (`X-Temper-Action`), any stored-bytes action of the
/// type matches, an import (`Sources::Imported`) included. When it names none, only non-import stored-bytes actions
/// count: one runs, none is `no_upload_route` (404), and several is `upload_action_unnamed` (400).
fn upload_of(app: &App, set: &Name, named: Option<&Name>, caps: Caps) -> Result<(Name, Bytes), ApiAnswer> {
    let no_route = || refused(Status::NotFound, "no_upload_route");
    let field = &file_field(app, set).ok_or_else(no_route)?.name;
    let stored = |key: &InputKey| key.source == InputSource::Server(ServerSource::StoredBytes);
    let takes: Vec<&Action> = app
        .actions
        .iter()
        .filter(|one| one.record == *set && one.input.keys.iter().any(stored))
        .collect();
    let action: &Action = if let Some(named) = named {
        takes
            .iter()
            .copied()
            .find(|one| one.name == *named)
            .ok_or_else(no_route)?
    } else {
        let ordinary: Vec<&Action> = takes
            .iter()
            .copied()
            .filter(|one| one.sources != Sources::Imported)
            .collect();
        match ordinary.as_slice() {
            [one] => one,
            [] => return Err(no_route()),
            many => {
                let choices: Vec<&str> = many.iter().map(|one| one.name.as_str()).collect();
                return Err(refused_naming(
                    Status::Malformed,
                    "upload_action_unnamed",
                    &choices.join(", "),
                ));
            }
        }
    };
    let declared = app.limits.iter().find_map(|limit| {
        if let BundleLimit::BlobSize {
            record,
            field: named,
            size,
        } = limit
            && record == set
            && named == field
        {
            Some(*size)
        } else {
            None
        }
    });
    let ceiling = BLOB_SIZE_CEILING.under(caps).value();
    let budget = declared.map_or(ceiling, |limit| Bytes(limit.0.min(ceiling.0)));
    Ok((action.name.clone(), budget))
}

/// The body length an upload request declares in its head, or `None` when framed with `Transfer-Encoding: chunked`
/// (S-READ-08). For fronts that pass a buffered `ApiRequest` with no `Content-Length` header (such as DST's front),
/// falls back to `request.body.len()`.
fn upload_declared_length(request: &ApiRequest) -> Option<Option<u64>> {
    let mut length = None;
    let mut chunked = false;
    for (name, value) in &request.headers {
        if name.eq_ignore_ascii_case("content-length") {
            let parsed = value.trim().parse::<u64>().ok()?;
            if length.replace(parsed).is_some() {
                return None;
            }
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if chunked || !value.trim().eq_ignore_ascii_case("chunked") {
                return None;
            }
            chunked = true;
        }
    }
    if chunked && length.is_some() {
        return None;
    }
    if chunked {
        return Some(None);
    }
    if let Some(length) = length {
        return Some(Some(length));
    }
    Some(Some(u64::try_from(request.body.len()).unwrap_or(u64::MAX)))
}

/// The action an upload names, if it names one, and its move's input.
type UploadAsks = (Option<Name>, Vec<(String, Value)>);

/// What an upload asks beside its bytes (S-READ-08): the action it names, in its own header and never in its input, and
/// its move's input, as a move request's JSON body in base64url in a header of its own, so the head carries both before
/// any byte of the body. The input is checked as any move's is: a server-derived key in it, the stored bytes among
/// them, is refused (InputRefusalReason::ServerDerived), so no caller names bytes it did not upload. None if either is
/// malformed.
fn upload_asks(request: &ApiRequest) -> Option<UploadAsks> {
    let action = match one_header(request, ACTION_HEADER).ok()? {
        Some(text) => Some(Name::parse(text).ok()?),
        None => None,
    };
    let input = match one_header(request, INPUT_HEADER).ok()? {
        Some(text) => input_of(&bytes_of_base64_url(text)?)?,
        None => Vec::new(),
    };
    Some((action, input))
}

/// The bytes this base64url holds (RFC 4648 section 5, unpadded), if it is the one form `base64_in` writes of them.
fn bytes_of_base64_url(text: &str) -> Option<Vec<u8>> {
    // Base64's own letters for the two base64url changes, and one in neither alphabet for base64's own two and its
    // padding, so that text in base64's form is no base64url.
    let mut standard: String = text
        .chars()
        .map(|letter| match letter {
            '-' => '+',
            '_' => '/',
            '+' | '/' | '=' => '!',
            other => other,
        })
        .collect();
    while standard.len().checked_rem(4).is_some_and(|left| left > 0) {
        standard.push('=');
    }
    let bytes = bytes_of_base64(&standard)?;
    (base64_in(&bytes, BASE64_URL) == text).then_some(bytes)
}

/// The one blob field of this record type, which its `$value` reads.
pub(crate) fn file_field<'a>(app: &'a App, set: &Name) -> Option<&'a Field> {
    let record = app.records.iter().find(|one| one.name == *set)?;
    let mut blobs = record.fields.iter().filter(|field| field.ty == Type::Blob);
    let (Some(one), None) = (blobs.next(), blobs.next()) else {
        return None;
    };
    Some(one)
}

/// A personal file, which neither `$value` route serves yet: nothing seals a file under its user's key (S-LOG-08).
fn personal_file(app: &App, set: &Name, bundle: &str) -> Option<Turn> {
    let personal = file_field(app, set)?.personal_to.is_some();
    let not_yet = refused_naming(Status::Unavailable, "not_served_yet", "a personal file");
    personal.then(|| done(under_bundle(not_yet, bundle)))
}

fn under_bundle(mut served: ApiAnswer, bundle: &str) -> ApiAnswer {
    served.headers.push((BUNDLE_HEADER.to_owned(), bundle.to_owned()));
    served
}

fn document_or_unavailable(kind: &str, body: Option<String>) -> ApiAnswer {
    body.map_or_else(unavailable, |body| document(kind, body))
}

fn json_array(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<String>>().join(","))
}

/// The proof receipt as JSON, beside the sheet's lines for whoever reads all of them (t-temper-v2-proof-receipt).
fn receipt_json(receipt: &Receipt) -> String {
    let or_null = |said: Option<String>| said.unwrap_or_else(|| "null".to_owned());
    let rules = receipt.rules.iter().map(|rule| {
        written_object(&[
            ("name", quoted(rule.name.as_str())),
            ("sentence", quoted(&rule.sentence)),
            ("form", quoted(rule.form)),
            ("outcome", or_null(rule.outcome.map(|outcome| quoted(outcome.word())))),
        ])
    });
    let fields = receipt.fields.iter().map(|of| {
        written_object(&[
            ("record", quoted(of.record.as_str())),
            ("field", quoted(of.field.as_str())),
            ("read", or_null(of.read.map(|read| read.to_string()))),
            ("changed", of.changed.to_string()),
        ])
    });
    let modules = receipt.modules.iter().map(|module| {
        written_object(&[
            ("name", quoted(module.name.as_str())),
            ("form", quoted(module.form)),
            ("admitted", module.admitted.to_string()),
        ])
    });
    let texts = |lines: &[String]| json_array(lines.iter().map(|line| quoted(line)));
    let basis = &receipt.basis;
    written_object(&[
        ("rules", json_array(rules)),
        ("fields", json_array(fields)),
        ("modules", json_array(modules)),
        ("bounds", texts(&basis.bounds)),
        ("not_yet_proven", texts(&basis.not_yet_proven)),
        ("steps_not_run", texts(&basis.steps_not_run)),
        ("trusted_base", texts(&basis.trusted_base)),
        ("kernel_facts", texts(&basis.kernel_facts)),
    ])
}

/// What each action asks for after its commit, for whoever reads the whole sheet: each follow-on's kind, what it names,
/// and the moves each of its outcomes goes on to, so a chart can draw a module or a call between a move and its answers.
/// It is worked out from the app this node holds on each read, so an app admitted before it shows it too.
fn follow_ons_json(app: &App) -> String {
    let outcomes = |paths: &Paths<Option<Name>>| outcome_fields(paths, |path| names_json(path.iter()));
    let candidates = |paths: &Paths<Vec<Name>>| outcome_fields(paths, |path| names_json(path.iter()));
    let none = || outcome_fields(&Paths::<Option<Name>>::default(), |path| names_json(path.iter()));
    let shown = |kind: &str, record: Option<&Name>, asks: String, paths: [(&str, String); 4]| {
        let mut fields = vec![
            ("kind", quoted(kind)),
            (
                "record",
                record.map_or_else(|| "null".to_owned(), |record| quoted(record.as_str())),
            ),
            ("asks", asks),
        ];
        fields.extend(paths);
        written_object(&fields)
    };
    let one = |follow_on: &FollowOn| match follow_on {
        FollowOn::Intent { action, .. } => shown("intent", None, quoted(action.as_str()), none()),
        FollowOn::Message {
            record, action, paths, ..
        } => shown("message", Some(record), quoted(action.as_str()), outcomes(paths)),
        FollowOn::ToOtherApp(message) => shown(
            "other_app",
            None,
            quoted(&format!("{}.{}", message.alias.as_str(), message.action.as_str())),
            outcomes(&message.paths),
        ),
        FollowOn::ArmTimer { timer, .. } => shown("arm_timer", None, quoted(timer.as_str()), none()),
        FollowOn::CancelTimer { timer } => shown("cancel_timer", None, quoted(timer.as_str()), none()),
        FollowOn::OutsideCall { destination, paths, .. } => {
            shown("outside_call", None, quoted(destination.as_str()), outcomes(paths))
        }
        FollowOn::ModuleCall { module, paths, .. } => shown("module", None, quoted(module.as_str()), candidates(paths)),
        FollowOn::Grant(_) => shown("grant", None, "null".to_owned(), none()),
        FollowOn::Make {
            record, action, paths, ..
        } => shown("make", Some(record), quoted(action.as_str()), outcomes(paths)),
        FollowOn::WhenLeft { statuses } => shown("when_left", None, names_json(statuses.iter()), none()),
        FollowOn::WhenHolds { variant, .. } => shown("when_holds", None, quoted(variant.as_str()), none()),
    };
    let asking = app.actions.iter().filter(|action| !action.follow_ons.is_empty());
    json_array(asking.map(|action| {
        written_object(&[
            ("record", quoted(action.record.as_str())),
            ("action", quoted(action.name.as_str())),
            ("follow_ons", json_array(action.follow_ons.iter().map(one))),
        ])
    }))
}

fn names_json<'a>(names: impl Iterator<Item = &'a Name>) -> String {
    json_array(names.map(|name| quoted(name.as_str())))
}

/// The moves each outcome of a follow-on goes on to, by outcome.
fn outcome_fields<T>(paths: &Paths<T>, moves: impl Fn(&T) -> String) -> [(&'static str, String); 4] {
    [
        ("applied", moves(&paths.applied)),
        ("failed", moves(&paths.failed)),
        ("unknown", moves(&paths.unknown)),
        ("refused", moves(&paths.refused)),
    ]
}

/// Each timer of the app, for whoever reads the whole sheet: its record, the move it fires and when, a delay shown in
/// milliseconds only where the app writes it as one constant.
fn timers_json(app: &App) -> String {
    let delay = |after: &Expr| {
        if let Expr::Literal(Value::Milliseconds(milliseconds)) = after {
            milliseconds.to_decimal()
        } else {
            "null".to_owned()
        }
    };
    json_array(app.timers.iter().map(|timer| {
        let mut fields = vec![
            ("record", quoted(timer.record.as_str())),
            ("name", quoted(timer.name.as_str())),
            ("fires", quoted(timer.fires.as_str())),
        ];
        match &timer.when {
            TimerWhen::Wait { after } => {
                fields.extend([("when", quoted("wait")), ("after_ms", delay(after))]);
            }
            TimerWhen::Cron { schedule, zone } => fields.extend([
                ("when", quoted("cron")),
                ("schedule", quoted(schedule.as_str())),
                ("zone", quoted(zone.as_str())),
            ]),
            TimerWhen::WhileIn { status, after } => fields.extend([
                ("when", quoted("while_in")),
                ("status", quoted(status.as_str())),
                ("after_ms", delay(after)),
            ]),
        }
        written_object(&fields)
    }))
}

/// Each move that writes another record's status: the record it moves, the action, and the record the action belongs
/// to, so that a state diagram's line names its owner where two records have actions of one name.
fn moved_by_json(app: &App) -> String {
    let mut moved = Vec::new();
    for action in &app.actions {
        for write in status_writes(app, action).iter().filter(|write| !write.own_record) {
            let entry = (
                write.record.name.as_str(),
                action.name.as_str(),
                action.record.as_str(),
                write.spawned,
            );
            if !moved.contains(&entry) {
                moved.push(entry);
            }
        }
    }
    json_array(moved.into_iter().map(|(record, action, of, spawned)| {
        written_object(&[
            ("record", quoted(record)),
            ("action", quoted(action)),
            ("of", quoted(of)),
            ("makes_it", spawned.to_string()),
        ])
    }))
}

/// Each move of each record, as its state diagram draws it: from a status, or null before the record exists, to a
/// status, or null where the move computes it.
fn transitions_json(app: &App) -> String {
    let edges = app
        .records
        .iter()
        .flat_map(|record| transitions_of(app, record).into_iter().map(move |edge| (record, edge)));
    json_array(edges.map(|(record, edge)| {
        let from = match &edge.from {
            FromState::Absent => "null".to_owned(),
            FromState::Status(status) => quoted(status.as_str()),
        };
        let to = match &edge.to {
            ToState::Status(status) => quoted(status.as_str()),
            ToState::Computed => "null".to_owned(),
        };
        written_object(&[
            ("record", quoted(record.name.as_str())),
            ("from", from),
            ("action", quoted(edge.action.as_str())),
            ("to", to),
        ])
    }))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn link_answer(link: &Link) -> String {
    written_object(&[
        ("position", link.position.to_string()),
        ("previous", quoted(&hex(&link.previous))),
        ("sealed", quoted(&hex(&link.sealed))),
    ])
}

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

fn fields_of(body: &[u8]) -> Option<Vec<(String, Json)>> {
    match parse(body)? {
        Json::Object(fields) => Some(fields),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

fn some_text(value: Json) -> Option<String> {
    match value {
        Json::Text(text) if !text.trim().is_empty() => Some(text),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => None,
    }
}

fn kinds_of(value: &Json) -> Option<Value> {
    let kinds = Type::List(Box::new(Type::Text));
    from_json(value, &kinds, DepthLeft::of(RECURSION))
        .ok()
        .filter(is_a_kind_list)
}

fn binding_of(body: &[u8]) -> Option<Binding> {
    let mut issuer = None;
    let mut audience = None;
    let mut keys = None;
    let mut kinds = None;
    let mut app = None;
    let mut marks = Vec::new();
    for (name, value) in fields_of(body)? {
        match name.as_str() {
            field::ISSUER => issuer = Some(some_text(value)?),
            // An app is read here so a malformed one is refused before the pair is claimed for this tenant.
            field::APP => {
                let named = Value::Text(some_text(value)?.into());
                app_in(&named)?;
                app = Some(named);
            }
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
    input.extend(app.map(|app| (field::APP.to_owned(), app)));
    Some(Binding {
        issuer,
        audience,
        input,
    })
}

/// A pair and one part its binding is to hold, whole (its agent kinds or its keys), as the platform's request says them.
fn binding_part_of(body: &[u8], part: &str, value_of: fn(Json) -> Option<Value>) -> Option<Vec<(String, Value)>> {
    let (mut issuer, mut audience, mut held) = (None, None, None);
    for (name, value) in fields_of(body)? {
        match name.as_str() {
            field::ISSUER => issuer = Some(some_text(value)?),
            field::AUDIENCE => audience = Some(some_text(value)?),
            named if named == part => held = Some(value_of(value)?),
            _ => return None,
        }
    }
    Some(vec![
        (field::ISSUER.to_owned(), Value::Text(issuer?.into())),
        (field::AUDIENCE.to_owned(), Value::Text(audience?.into())),
        (part.to_owned(), held?),
    ])
}

/// A pair and its cap, whole, as the platform's request says them (S-AUTH-08): whether every credential on it must say
/// one, and the roles one may claim. Both are named, so a change of one never keeps the other unseen.
fn binding_cap_of(body: &[u8]) -> Option<Vec<(String, Value)>> {
    let (mut issuer, mut audience, mut required, mut roles) = (None, None, None, None);
    for (name, value) in fields_of(body)? {
        match name.as_str() {
            field::ISSUER => issuer = Some(some_text(value)?),
            field::AUDIENCE => audience = Some(some_text(value)?),
            field::CAP_REQUIRED => match value {
                Json::Bool(set) => required = Some(Value::Bool(set)),
                Json::Null | Json::Number(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => return None,
            },
            field::CLAIMABLE_ROLES => roles = Some(kinds_of(&value)?),
            _ => return None,
        }
    }
    Some(vec![
        (field::ISSUER.to_owned(), Value::Text(issuer?.into())),
        (field::AUDIENCE.to_owned(), Value::Text(audience?.into())),
        (field::CAP_REQUIRED.to_owned(), required?),
        (field::CLAIMABLE_ROLES.to_owned(), roles?),
    ])
}

fn readable_name_of(body: &[u8]) -> Option<String> {
    let mut fields = fields_of(body)?;
    let (name, value) = fields.pop()?;
    (fields.is_empty() && name == field::READABLE_NAME).then_some(())?;
    some_text(value)
}

fn input_of(body: &[u8]) -> Option<Vec<(String, Value)>> {
    fields_of(body)?
        .into_iter()
        .map(|(name, value)| Some((name, as_value(value)?)))
        .collect()
}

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

/// A request of the app's control actor, asked once the platform log names its actors, and what hears its answer.
fn to_control(asked: Box<ControlRequest>, then: At) -> At {
    At::AppToControl {
        asked,
        then: Box::new(then),
    }
}

/// A grant given or taken in the app's control actor, under its caller's key.
fn grant_change(gives: bool, grant: GrantAsked, key: String, principal: Principal) -> Box<ControlRequest> {
    Box::new(if gives {
        let key = control_key(&key, "give", 0);
        ControlRequest::Give { grant, principal, key }
    } else {
        let key = control_key(&key, "take", 0);
        ControlRequest::Take { grant, principal, key }
    })
}

fn platform_reply(reply: Option<&[u8]>) -> Option<PlatformReply> {
    PlatformReply::from_bytes(reply?).ok()
}

fn control_reply(reply: Option<&[u8]>) -> Option<ControlReply> {
    ControlReply::from_bytes(reply?).ok()
}

fn platform_head(reply: Option<&[u8]>) -> Option<HeadNamed> {
    PlatformReply::head_named(reply?).ok().flatten()
}

fn control_head(reply: Option<&[u8]>) -> Option<HeadNamed> {
    ControlReply::head_named(reply?).ok().flatten()
}

fn at_position(position: u64, head: Option<&HeadNamed>) -> Vec<(&'static str, String)> {
    let mut fields = vec![("position", position.to_string())];
    fields.extend(head.map(chain_head_field));
    fields
}

fn chain_head_field(named: &HeadNamed) -> (&'static str, String) {
    let head: String = named.head.iter().map(|byte| format!("{byte:02x}")).collect();
    ("chain_head", quoted(&head))
}

fn head_fields(named: Option<&HeadNamed>) -> Vec<(&'static str, String)> {
    named.map_or_else(Vec::new, |named| {
        vec![("position", named.position.to_string()), chain_head_field(named)]
    })
}

fn control_key(key: &str, what: &str, attempt: u64) -> String {
    let mut framed = Vec::new();
    frame(key.as_bytes(), &mut framed);
    frame(what.as_bytes(), &mut framed);
    write_u64(attempt, &mut framed);
    sha256(&framed).hex()
}

fn fields_form(app: Option<&App>, record: &Name, fields: &BTreeMap<Name, Value>) -> Option<String> {
    written(&fields_to_json(app, record, fields).ok()?, DepthLeft::of(RECURSION))
}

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
            (
                "from_position",
                page.taken_out.map_or(0, |taken| taken.from_position).to_string(),
            ),
            (
                "earlier",
                page.taken_out.map_or_else(|| "null".to_owned(), |_| quoted("trimmed")),
            ),
        ],
    ))
}

/// Where a node's store holds what admission wrote on a bundle: its verdict records, which the API reads a bundle's
/// description from for an app deployed since the node started. It does I/O only; which verdict serves, and the app it
/// holds, are the API's (`held_of`). A host that shares a per-life bundle cache may also hand back its cached
/// [`LoadedBundle`] via [`Self::loaded`].
pub trait FindsBundles: Send + Sync {
    fn verdicts(&self, actors: &str, bundle: &str) -> Vec<VerdictRecord>;
    /// A file admission wrote beside the verdicts on this bundle of this app, by its name there, such as a module's
    /// compiled bytes in hex (`<hash>.artefact`), if it is there.
    fn beside(&self, actors: &str, bundle: &str, file: &str) -> Option<Vec<u8>>;
    fn loaded(&self, _actors: &str, _bundle: &str) -> Option<LoadedBundle> {
        None
    }
}

struct ParsedGrantInput {
    values: Vec<(String, Value)>,
    header: Option<String>,
}

struct ParsedUploadGrant {
    action: Option<Name>,
    key: String,
    ttl_ms: u64,
    origin: Option<BrowserOrigin>,
    input: Vec<(String, Value)>,
    input_header: Option<String>,
}

/// Parses the optional JSON body of `POST /apps/{app}/tdata/{Set}('{id}')/$value` (S-READ-08, S-DOOR-06).
/// Empty body or `{}` uses the record's sole non-imported upload action, a freshly drawn idempotency key, the default
/// 5-minute TTL, no per-upload origin grant, and empty input.
fn parse_upload_grant_request(request: &ApiRequest, nonce: &Nonce) -> Result<ParsedUploadGrant, ApiAnswer> {
    let malformed = || refused(Status::Malformed, "malformed_body");
    let mut action: Option<Name> = None;
    let mut key: Option<String> = None;
    let mut ttl_ms: Option<u64> = None;
    let mut origin: Option<BrowserOrigin> = None;
    let mut input: Option<ParsedGrantInput> = None;

    if !request.body.is_empty() {
        let Some(fields) = fields_of(&request.body) else {
            return Err(malformed());
        };
        for (name, value) in fields {
            match name.as_str() {
                "action" => {
                    if action.is_some() {
                        return Err(malformed());
                    }
                    let Json::Text(text) = value else {
                        return Err(malformed());
                    };
                    action = Some(Name::parse(&text).map_err(|_| malformed())?);
                }
                "idempotency_key" => {
                    if key.is_some() {
                        return Err(malformed());
                    }
                    let Json::Text(text) = value else {
                        return Err(malformed());
                    };
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        return Err(malformed());
                    }
                    let length = Bytes(u64::try_from(trimmed.len()).unwrap_or(u64::MAX));
                    if IDEMPOTENCY_KEY.within(length).is_err() {
                        return Err(refused_past(
                            Status::Malformed,
                            "key_past_its_limit",
                            None,
                            IDEMPOTENCY_KEY,
                        ));
                    }
                    if trimmed.starts_with(hooks::HOOK_KEYS) {
                        return Err(refused(Status::Malformed, "reserved_idempotency_key"));
                    }
                    key = Some(trimmed.to_owned());
                }
                "expires_in" => {
                    if ttl_ms.is_some() {
                        return Err(malformed());
                    }
                    let Json::Number(secs) = value else {
                        return Err(malformed());
                    };
                    let secs: u64 = secs.to_decimal().parse().map_err(|_| malformed())?;
                    if secs == 0 {
                        return Err(malformed());
                    }
                    let ms = secs
                        .checked_mul(1_000)
                        .filter(|&ms| ms <= UPLOAD_GRANT_EXPIRY_LIMIT.value().0)
                        .ok_or_else(|| {
                            refused_past(
                                Status::Malformed,
                                "expires_in_past_its_limit",
                                Some("expires_in"),
                                UPLOAD_GRANT_EXPIRY_LIMIT,
                            )
                        })?;
                    ttl_ms = Some(ms);
                }
                "origin" => {
                    if origin.is_some() {
                        return Err(malformed());
                    }
                    let Json::Text(text) = value else {
                        return Err(malformed());
                    };
                    let parsed = BrowserOrigin::parse(&text)
                        .ok_or_else(|| refused_naming(Status::Malformed, "malformed_origin", "origin"))?;
                    origin = Some(parsed);
                }
                "input" => {
                    if input.is_some() {
                        return Err(malformed());
                    }
                    let Json::Object(given) = value else {
                        return Err(malformed());
                    };
                    if given.is_empty() {
                        input = Some(ParsedGrantInput {
                            values: Vec::new(),
                            header: None,
                        });
                    } else {
                        let encoded_json =
                            written(&Json::Object(given.clone()), DepthLeft::of(RECURSION)).ok_or_else(malformed)?;
                        let header = base64_in(encoded_json.as_bytes(), BASE64_URL);
                        let values = given
                            .into_iter()
                            .map(|(k, v)| Some((k, as_value(v)?)))
                            .collect::<Option<Vec<(String, Value)>>>()
                            .ok_or_else(malformed)?;
                        input = Some(ParsedGrantInput {
                            values,
                            header: Some(header),
                        });
                    }
                }
                _ => return Err(malformed()),
            }
        }
    }

    let ParsedGrantInput {
        values: input,
        header: input_header,
    } = input.unwrap_or(ParsedGrantInput {
        values: Vec::new(),
        header: None,
    });
    Ok(ParsedUploadGrant {
        action,
        key: key.unwrap_or_else(|| format!("up-{}", hex_of(&nonce.0))),
        ttl_ms: ttl_ms.unwrap_or(UPLOAD_GRANT_DEFAULT_WINDOW.value().0),
        origin,
        input,
        input_header,
    })
}

pub struct Api {
    authenticator: Authenticator,
    held: BTreeMap<String, LoadedBundle>,
    /// The files admission wrote beside each held bundle's verdict that this node was started with, by bundle and then
    /// name: each module's compiled bytes, in hex, as serving loads them.
    held_beside: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    finds: Option<Box<dyn FindsBundles>>,
    /// The profile of limits its node runs under: production's, unless the simulator hands it its small-cap profile.
    caps: Caps,
    /// Browser origins statically allowed by operator configuration (`--allow-origin`) for CORS preflight and `PUT /$value`
    /// uploads (S-DOOR-06).
    allowed_origins: Vec<BrowserOrigin>,
}

impl Api {
    pub const fn new(root_key: KeyMaterial) -> Self {
        Self {
            authenticator: Authenticator::new(root_key),
            held: BTreeMap::new(),
            held_beside: BTreeMap::new(),
            finds: None,
            caps: Caps::Production,
            allowed_origins: Vec::new(),
        }
    }

    /// This API under this profile of limits.
    #[must_use]
    pub fn under_caps(mut self, caps: Caps) -> Self {
        self.caps = caps;
        self
    }

    /// Browser origins statically allowed by operator configuration (`--allow-origin`) for CORS preflight and `PUT /$value`
    /// uploads (S-DOOR-06).
    #[must_use]
    pub fn with_allowed_origins(mut self, origins: Vec<BrowserOrigin>) -> Self {
        self.allowed_origins = origins;
        self
    }

    /// Whether `request`'s `Origin` header is allowed for a `PUT /$value` upload to `(app, set, record)` at `now_ms`:
    /// either statically configured via `--allow-origin` or authorised by a matching, unexpired `?origin_grant=tog1.<...>`
    /// query parameter bound to this exact `(app, set, record, origin)` (S-DOOR-06, S-READ-08).
    fn allowed_upload_origin(
        &self,
        request: &ApiRequest,
        app: AppId,
        set: &Name,
        record: &str,
        origin_grant: Option<&str>,
        now_ms: u64,
    ) -> Option<BrowserOrigin> {
        let origin = origin_of(request)?;
        if self.allowed_origins.iter().any(|allowed| allowed == &origin) {
            return Some(origin);
        }
        let token = origin_grant?;
        self.authenticator
            .open_origin_grant(token, app, set, record, origin.as_str(), now_ms)
            .then_some(origin)
    }

    /// Attaches CORS headers to a completed `PUT /$value` answer when the request carried an allowed browser `Origin`
    /// (S-DOOR-06). Non-upload routes and disallowed origins are left untouched; `Access-Control-Allow-Credentials` is
    /// never emitted.
    pub fn apply_upload_cors(&self, request: &ApiRequest, now_ms: u64, answer: &mut ApiAnswer) {
        let Some(Route::Upload { app, set, record, .. }) = route_of(&request.method, &request.path) else {
            return;
        };
        let query = request.path.split_once('?').map(|(_, query)| query);
        let origin_grant = Options::read(query)
            .ok()
            .and_then(|options| options.value(ORIGIN_GRANT).map(str::to_owned));
        if let Some(origin) = self.allowed_upload_origin(request, app, &set, &record, origin_grant.as_deref(), now_ms) {
            attach_upload_cors(&origin, answer);
        }
    }

    pub fn find_others_in(&mut self, finds: Box<dyn FindsBundles>) {
        self.finds = Some(finds);
    }

    fn held_of(&self, actors: &str, bundle: &str) -> Option<LoadedBundle> {
        if let Some(held) = self.held.get(bundle) {
            return Some(held.clone());
        }
        let finds = self.finds.as_ref()?;
        if let Some(loaded) = finds.loaded(actors, bundle) {
            return Some(loaded);
        }
        let records = finds.verdicts(actors, bundle);
        let verdict = serving_verdict(bundle, &THIS_RELEASE, records)?;
        let app = match finds.beside(actors, bundle, SOURCE_BUNDLE_FILE) {
            Some(source_bytes) => load_verified_source(bundle, &source_bytes).ok()?,
            None => read_stored(verdict.stored.as_ref()?, DepthLeft::of(RECURSION)).ok()?,
        };
        Some(share_app(app, Some(verdict)))
    }

    /// A bundle this node was started with: its app, the verdict it serves under, and the files admission wrote beside
    /// that verdict, by name.
    pub fn hold(&mut self, bundle: &str, app: App, verdict: Option<VerdictRecord>, beside: BTreeMap<String, Vec<u8>>) {
        self.held.insert(bundle.to_owned(), share_app(app, verdict));
        self.held_beside.insert(bundle.to_owned(), beside);
    }

    /// The loaded bundle and its serving verdict for `(actors, bundle)`, if held or found in the node's store.
    pub fn held_bundle(&self, actors: &str, bundle: &str) -> Option<LoadedBundle> {
        self.held_of(actors, bundle)
    }

    /// A file admission wrote beside this bundle's verdict, by its name there: held with the bundle, if this node was
    /// started with it, or read where the node finds others.
    pub fn beside_file(&self, actors: &str, bundle: &str, file: &str) -> Option<Vec<u8>> {
        self.beside(actors, bundle, file)
    }

    /// A file admission wrote beside this bundle's verdict, by its name there: held with the bundle, if this node was
    /// started with it, or read where the node finds others.
    fn beside(&self, actors: &str, bundle: &str, file: &str) -> Option<Vec<u8>> {
        if let Some(held) = self.held_beside.get(bundle) {
            return held.get(file).cloned();
        }
        self.finds.as_ref()?.beside(actors, bundle, file)
    }

    pub fn begin(&self, request: &ApiRequest, now_ms: u64, nonce: &Nonce) -> Turn {
        let (path, query) = request
            .path
            .split_once('?')
            .map_or((request.path.as_str(), None), |(path, query)| (path, Some(query)));
        let route = route_of(&request.method, &request.path);
        // CORS preflight (`OPTIONS`) on a declared upload route carries no caller credential and makes zero actor asks
        // (S-DOOR-06, S-READ-08): only statically configured origins or a valid `?origin_grant=tog1.<...>` pass.
        if let Some(Route::UploadPreflight { app, set, record, .. }) = &route {
            let body_bytes = Bytes(u64::try_from(request.body.len()).unwrap_or(u64::MAX));
            let body_limit = REQUEST_BODY.under(self.caps);
            if body_limit.within(body_bytes).is_err() {
                return done(refused_past(Status::Malformed, "body_past_its_limit", None, body_limit));
            }
            if !request.body.is_empty() {
                return done(refused(Status::Malformed, "malformed_body"));
            }
            let options = match Options::read(query) {
                Ok(options) => options,
                Err(refusal) => return done(refusal),
            };
            if let Err(refusal) = options.only(&[ORIGIN_GRANT]) {
                return done(refusal);
            }
            if !preflight_method_allowed(request) {
                return done(preflight_refused());
            }
            let origin_grant = options.value(ORIGIN_GRANT);
            return match self.allowed_upload_origin(request, *app, set, record, origin_grant, now_ms) {
                Some(origin) => done(preflight_allowed(&origin)),
                None => done(preflight_refused()),
            };
        }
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
        let first = self.authenticator.begin(&arrival, now_ms);
        if let Verifying::Done(Verification::Refused(
            reason @ (CallerRefusal::TwoAuthorizations | CallerRefusal::TenantHeadersDisagree),
        )) = first
        {
            return done(of_caller(reason));
        }
        let Some(route) = route else {
            return undeclared_route(&request.method, path);
        };
        if !matches!(route, Route::Upload { .. }) {
            let body_bytes = Bytes(u64::try_from(request.body.len()).unwrap_or(u64::MAX));
            let body_limit = REQUEST_BODY.under(self.caps);
            if body_limit.within(body_bytes).is_err() {
                return done(refused_past(Status::Malformed, "body_past_its_limit", None, body_limit));
            }
        }
        let options = match Options::read(query) {
            Ok(options) => options,
            Err(refusal) => return done(refusal),
        };
        match Self::read_of(route, path, request, &options, nonce) {
            Ok(Read::Write(route)) => {
                let key = match key_of(request) {
                    KeyOf::Key(key) => key,
                    KeyOf::Missing => return done(refused(Status::Malformed, "no_idempotency_key")),
                    KeyOf::Reserved => return done(refused(Status::Malformed, "reserved_idempotency_key")),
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
            Ok(Read::Hook { tenant, app, path }) => Self::begin_hook(tenant, app, path, request, now_ms),
            Err(refusal) => done(refusal),
        }
    }

    /// What the node said of a delivery's signature ([`Asking::hook_check`]): `None` is that it could not read the key.
    /// What the simulation program answered the ask's body, or none if it did not end (S-READ-10): asked again with the
    /// snapshots of the actors it says it needs, or answered as it answered.
    pub fn simulated(&self, asked: Asking, answered: Option<Vec<u8>>) -> Turn {
        let At::Simulating { simulating } = *asked.at else {
            return done(unavailable());
        };
        let Some(Json::Object(fields)) = answered.as_deref().and_then(parse) else {
            return done(unavailable());
        };
        let said = |key: &str| fields.iter().find(|(name, _)| name == key).map(|(_, value)| value);
        if let Some(Json::Array(needs)) = said("needs") {
            let wanted: Vec<String> = needs
                .iter()
                .filter_map(|actor| match actor {
                    Json::Text(actor) => (!simulating.snapshots.contains_key(actor)).then(|| actor.clone()),
                    Json::Null | Json::Bool(_) | Json::Number(_) | Json::Array(_) | Json::Object(_) => None,
                })
                .collect();
            // A program that needs only what it was sent would be asked the same again, for ever.
            if wanted.is_empty() {
                return done(unavailable());
            }
            let reads = simulating
                .snapshots
                .len()
                .saturating_add(wanted.len())
                .saturating_add(simulating.subjects.len());
            if READS_ONE_SIMULATION_MAKES
                .within(Count(u64::try_from(reads).unwrap_or(u64::MAX)))
                .is_err()
            {
                return done(refused_past(
                    Status::BodyTooLong,
                    "too_much",
                    Some("reads"),
                    READS_ONE_SIMULATION_MAKES,
                ));
            }
            return Self::ask_snapshot_to_simulate(simulating, wanted);
        }
        let status = match said("status") {
            Some(Json::Number(status)) => status.to_decimal().parse::<u16>().ok(),
            Some(Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_)) | None => None,
        };
        let body = said("body").and_then(|body| written(body, DepthLeft::of(RECURSION)));
        let answer = status
            .zip(body)
            .and_then(|(status, body)| written_answer(status, body.into_bytes()));
        done(answer.unwrap_or_else(unavailable))
    }

    pub fn hook_checked(&self, asked: Asking, said: Option<bool>) -> Turn {
        let At::Hook(at) = *asked.at else {
            return done(unavailable());
        };
        let hooks::HookAt::Verify(checking) = *at else {
            return done(unavailable());
        };
        self.heard_hook_checked(said, *checking)
    }

    fn read_of(
        route: Route,
        path: &str,
        request: &ApiRequest,
        options: &Options,
        nonce: &Nonce,
    ) -> Result<Read, ApiAnswer> {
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
                let source = source_of(request)?;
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
                    source,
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
                let least = least_of(request)?;
                Ok(Read::Job(Job::Read {
                    app,
                    actor,
                    set,
                    record,
                    ask,
                    pinned,
                    least,
                    page: None,
                    file: None,
                }))
            }
            Route::FileOf {
                app,
                set,
                record,
                actor,
                head,
            } => {
                body_empty()?;
                options.none()?;
                let file = if head {
                    FileAsked::Head
                } else {
                    FileAsked::Get {
                        range: parse_range_header(request),
                        if_range: parse_if_range_header(request),
                    }
                };
                Ok(Read::Job(Job::Read {
                    app,
                    actor,
                    set,
                    record,
                    ask: ListAsk::default(),
                    pinned: pin_of(request)?,
                    least: least_of(request)?,
                    page: None,
                    file: Some(file),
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
                    file: None,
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
                let least = list_least_of(request)?;
                let asked = OfApp::List {
                    set,
                    ask,
                    pinned,
                    least,
                };
                Ok(Read::Job(Job::OfApp { app, asked }))
            }
            Route::Events { app } => {
                body_empty()?;
                let (set, ask, after) = ListAsk::of_changes(options)?;
                let asked = OfApp::Events { set, ask, after };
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
                if ASKS_ONE_AUTHORIZE_MAKES.within(asked).is_err() {
                    return Err(refused_past(
                        Status::Malformed,
                        "too_many_asks",
                        None,
                        ASKS_ONE_AUTHORIZE_MAKES,
                    ));
                }
                Ok(Read::Job(Job::Authorize { app, moves }))
            }
            Route::Simulate { app } => {
                options.none()?;
                if !matches!(parse(&request.body), Some(Json::Object(_))) {
                    return Err(refused(Status::Malformed, "malformed_body"));
                }
                Ok(Read::Job(Job::Simulate {
                    app,
                    asked: request.body.clone(),
                }))
            }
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
            Route::ReadBinding { tenant } => {
                body_empty()?;
                let (issuer, audience) = options.pair()?;
                Ok(Read::Job(Job::ReadBinding {
                    tenant,
                    issuer,
                    audience,
                }))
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
            Route::Hook { tenant, app, path } => {
                options.none()?;
                Ok(Read::Hook { tenant, app, path })
            }
            Route::UploadGrant {
                app,
                set,
                record,
                actor,
            } => {
                options.none()?;
                let parsed = parse_upload_grant_request(request, nonce)?;
                Ok(Read::Job(Job::UploadGrant {
                    app,
                    actor,
                    set,
                    record,
                    upload_path: path.to_owned(),
                    requested_action: parsed.action,
                    key: parsed.key,
                    ttl_ms: parsed.ttl_ms,
                    origin: parsed.origin,
                    input: parsed.input,
                    input_header: parsed.input_header,
                    nonce: nonce.0,
                }))
            }
            Route::UploadPreflight { .. } => Err(preflight_refused()),
            upload @ Route::Upload { .. } => {
                options.only(&[ORIGIN_GRANT])?;
                Ok(Read::Write(upload))
            }
            write @ (Route::MakeTenant
            | Route::BindIssuer { .. }
            | Route::ChangeBinding { .. }
            | Route::MakeApp
            | Route::AskDecision { .. }
            | Route::WriteVaultKey { .. }
            | Route::HoldApp { .. }
            | Route::DeleteApp { .. }
            | Route::ChangeGrant { .. }
            | Route::Move { .. }
            | Route::Create { .. }) => {
                options.none()?;
                Ok(Read::Write(write))
            }
        }
    }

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
        let numbered = platform_key(&[key.as_bytes()]);
        Some(match route {
            Route::WriteVaultKey {
                app,
                handle,
                tenant,
                remove,
            } => {
                if remove {
                    body.is_empty().then_some(())?;
                } else {
                    (!body.is_empty()).then_some(())?;
                }
                let expected = one_header(request, VAULT_EXPECTED_HEADER).ok()??.parse().ok()?;
                let user = one_header(request, VAULT_USER_HEADER).ok()?;
                let user = user.map(OpaqueId::parse).transpose().ok()?;
                Job::WriteVaultKey {
                    key: numbered,
                    app,
                    handle,
                    expected,
                    user,
                    tenant,
                    remove,
                }
            }
            Route::MakeTenant => {
                fields_of(body)?.is_empty().then_some(())?;
                Job::MakeTenant { key: numbered }
            }
            Route::HoldApp { app, tenant, release } => {
                fields_of(body)?.is_empty().then_some(())?;
                Job::HoldApp {
                    app,
                    tenant,
                    release,
                    key,
                }
            }
            Route::DeleteApp { app, tenant } => {
                body.is_empty().then_some(())?;
                Job::DeleteApp {
                    app,
                    tenant,
                    key: numbered,
                }
            }
            Route::BindIssuer { tenant } => Job::Bind {
                key: numbered,
                tenant,
                binding: binding_of(body)?,
            },
            // The route names only these three actions.
            Route::ChangeBinding { tenant, action } => Job::ChangeBinding {
                key: numbered,
                tenant,
                action,
                input: if action == PlatformAction::RotateKeys {
                    binding_part_of(body, field::KEYS, |value| as_value(value).filter(is_a_key_set))
                } else if action == PlatformAction::SetCap {
                    binding_cap_of(body)
                } else {
                    binding_part_of(body, field::AGENT_KINDS, |value| kinds_of(&value))
                }?,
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
                    source: one_header(request, SOURCE_HEADER).ok()?.map(str::to_owned),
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
                action: MoveOf::Action(action),
                key,
                conditions,
                made: false,
            },
            Route::Upload {
                app,
                set,
                record,
                actor,
            } => {
                let (named, input) = upload_asks(request)?;
                let declared_length = upload_declared_length(request)?;
                Job::Move {
                    app,
                    actor,
                    request: input,
                    set,
                    record,
                    action: MoveOf::Upload {
                        declared_length,
                        action: named,
                    },
                    key,
                    conditions,
                    made: false,
                }
            }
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
            | Route::Events { .. }
            | Route::Read { .. }
            | Route::FileOf { .. }
            | Route::History { .. }
            | Route::Commits { .. }
            | Route::NotServedYet { .. }
            | Route::Authorize
            | Route::Simulate { .. }
            | Route::KernelRoutes
            | Route::KernelOpenApi
            | Route::KernelClient
            | Route::ReadBinding { .. }
            | Route::Named { .. }
            | Route::Status { .. }
            | Route::AppStatus { .. }
            | Route::Hook { .. }
            | Route::UploadGrant { .. }
            | Route::UploadPreflight { .. } => return None,
        })
    }

    fn go_on_from(&self, verifying: Verifying, job: Job, nonce: NonceBytes) -> Turn {
        match verifying {
            Verifying::Ask(verification) => {
                let (actor, body) = (verification.log.clone(), verification.body.clone());
                asking(
                    actor,
                    body,
                    At::Verifying {
                        verification,
                        job,
                        nonce,
                    },
                )
            }
            Verifying::Done(Verification::Refused(reason)) => done(of_caller(reason)),
            Verifying::Done(Verification::Unavailable) => done(unavailable()),
            Verifying::Done(Verification::Verified(caller)) => self.known(*caller, job, nonce),
        }
    }

    fn known(&self, caller: VerifiedCaller, job: Job, nonce: NonceBytes) -> Turn {
        if !caller.lacks_identity_record() || matches!(job, Job::MakeApp { .. }) {
            return self.verified(caller, job);
        }
        let key = platform_key(&[&nonce, field::USER.as_bytes()]);
        let Some(ask) = self.authenticator.identity_ask(&caller, key, &Nonce(nonce)) else {
            return done(unavailable());
        };
        let caller = Box::new(caller);
        asking(ask.log, ask.body, At::RecordingIdentity { caller, job })
    }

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

    fn verified(&self, caller: VerifiedCaller, job: Job) -> Turn {
        // A short-lived single-file upload credential (`Bearer tup1.<...>`) may execute ONLY `PUT /$value` matching
        // its exact `(app, set, record, action, key)` scope; every other route and every mismatched upload target is
        // refused (`403 not_allowed`) (S-READ-08).
        let job = if let Some(scope) = &caller.only_upload {
            let Job::Move {
                app,
                actor,
                request,
                set,
                record,
                action:
                    MoveOf::Upload {
                        declared_length,
                        action: named,
                    },
                key,
                conditions,
                made,
            } = job
            else {
                return not_allowed();
            };
            if app != scope.app
                || set != scope.set
                || record != scope.record
                || key != scope.key
                || !named.as_ref().is_none_or(|action| action == &scope.action)
            {
                return not_allowed();
            }
            Job::Move {
                app,
                actor,
                request,
                set,
                record,
                action: MoveOf::Upload {
                    declared_length,
                    action: Some(scope.action.clone()),
                },
                key,
                conditions,
                made,
            }
        } else {
            job
        };
        // An agent hired for only some roles changes nothing of an app, its bundles, its grants or a vault key: those
        // are no move a role's statement permits it (S-AUTH-08), and its cap only narrows, so it fails closed.
        let changes_an_app = matches!(
            job,
            Job::Propose { .. }
                | Job::ChangeGrant { .. }
                | Job::WriteVaultKey { .. }
                | Job::HoldApp { .. }
                | Job::DeleteApp { .. }
        );
        if changes_an_app && caller.only_roles.is_some() {
            return not_allowed();
        }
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
                let moving = Moving {
                    principal: caller.principal.clone(),
                    caller: Some(Box::new(caller.clone())),
                    read: caller.read.clone(),
                    actor,
                    request,
                    set,
                    record,
                    action: MoveOf::Action(action),
                    key,
                    conditions,
                    made: true,
                    asked: None,
                };
                let at = At::AppToMove {
                    moving: Box::new(moving),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::OfApp { app, asked } => {
                let serving = Serving {
                    principal: caller.principal.clone(),
                    only_roles: caller.only_roles.clone(),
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
                    caller: Box::new(caller.clone()),
                    read: caller.read.clone(),
                    answers: vec![None; moves.len()],
                    moves,
                    asking: Vec::new(),
                    bundle: String::new(),
                    under: 0,
                };
                let at = At::AppToAuthorize {
                    authorizing: Box::new(authorizing),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::Simulate { app, asked } => {
                let simulating = Simulating {
                    app,
                    principal: caller.principal.clone(),
                    caller: Box::new(caller.clone()),
                    as_another: as_another(&asked, &caller.principal),
                    asked,
                    actors: String::new(),
                    grants: Vec::new(),
                    now_ms: 0,
                    bundle: String::new(),
                    verdict: String::new(),
                    source: None,
                    artefacts: Vec::new(),
                    snapshots: BTreeMap::new(),
                    subjects: Vec::new(),
                };
                let at = At::AppToSimulate {
                    simulating: Box::new(simulating),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::ReadProposal { app, proposal } => {
                let principal = caller.principal.clone();
                Self::ask_its_log_to_change(&caller, app, At::ProposalToRead { proposal, principal })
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
            Job::ChangeBinding {
                key,
                tenant,
                action,
                input,
            } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let pair = input.iter().take(2).cloned().collect();
                let Some(body) = platform_read(PlatformAction::ResolveIssuer, pair) else {
                    return done(unavailable());
                };
                let asked = PlatformRequest {
                    key,
                    action,
                    input,
                    principal: caller.principal,
                    verified_under: None,
                };
                asking(CLUSTER_LOG.to_owned(), body, At::TenantOfPair { tenant, asked })
            }
            Job::ReadBinding {
                tenant,
                issuer,
                audience,
            } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let pair = vec![
                    (field::ISSUER.to_owned(), Value::Text(issuer.into())),
                    (field::AUDIENCE.to_owned(), Value::Text(audience.into())),
                ];
                let Some(body) = platform_read(PlatformAction::ResolveIssuer, pair.clone()) else {
                    return done(unavailable());
                };
                let asked = PlatformRequest {
                    key: 0,
                    action: PlatformAction::ReadBinding,
                    input: pair,
                    principal: caller.principal,
                    verified_under: None,
                };
                asking(CLUSTER_LOG.to_owned(), body, At::TenantOfPair { tenant, asked })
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
                tenant,
                remove,
            } => {
                let log = match (tenant, caller.tenant_log()) {
                    (Some(_), _) if caller.acts_in != ActsIn::Platform => return not_allowed(),
                    (Some(_), _) => String::new(),
                    (None, Some(log)) => log.to_owned(),
                    (None, None) => return not_allowed(),
                };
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
                let principal = caller.principal.clone();
                let writing = Box::new(KeyWriting {
                    log,
                    key,
                    input,
                    principal,
                    user,
                    remove,
                });
                if let Some(tenant) = tenant {
                    let Some(body) = platform_read(PlatformAction::ReadTenants, Vec::new()) else {
                        return done(unavailable());
                    };
                    return asking(CLUSTER_LOG.to_owned(), body, At::TenantOfKey { writing, tenant, app });
                }
                Self::ask_its_log(&caller, app, At::KeyToWrite { writing })
            }
            Job::HoldApp {
                app,
                tenant,
                release,
                key,
            } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let Some(body) = platform_read(PlatformAction::ReadTenants, Vec::new()) else {
                    return done(unavailable());
                };
                let asked = Box::new(ControlRequest::Change {
                    change: AppChange::Hold,
                    principal: caller.principal.clone(),
                    key: control_key(&key, if release { "serve" } else { "hold" }, 0),
                    user: None,
                    release,
                });
                asking(CLUSTER_LOG.to_owned(), body, At::TenantOfHold { asked, tenant, app })
            }
            Job::DeleteApp { app, tenant, key } => {
                if caller.acts_in != ActsIn::Platform {
                    return not_allowed();
                }
                let Some(body) = platform_read(PlatformAction::ReadTenants, Vec::new()) else {
                    return done(unavailable());
                };
                let asked = Box::new(ControlRequest::Change {
                    change: AppChange::Delete,
                    principal: caller.principal.clone(),
                    key: control_key(&key.to_string(), "delete", 0),
                    user: None,
                    release: false,
                });
                let at = At::TenantOfDelete {
                    asked,
                    key,
                    tenant,
                    app,
                };
                asking(CLUSTER_LOG.to_owned(), body, at)
            }
            Job::Propose {
                app,
                key,
                bundle,
                check_only,
                wait_ms,
                source,
            } => {
                let at = At::AppToChange {
                    principal: caller.principal.clone(),
                    key,
                    bundle,
                    check_only,
                    wait_ms,
                    source,
                };
                Self::ask_its_log_to_change(&caller, app, at)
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
                    caller: Some(Box::new(caller.clone())),
                    read: caller.read.clone(),
                    actor,
                    request,
                    set,
                    record,
                    action,
                    key,
                    conditions,
                    made,
                    asked: None,
                };
                let at = At::AppToMove {
                    moving: Box::new(moving),
                };
                Self::ask_its_log(&caller, app, at)
            }
            Job::AskDecision { app, asked, record } => {
                let principal = caller.principal.clone();
                let asked = Box::new(ControlRequest::AskDecision {
                    asked,
                    record,
                    principal,
                });
                Self::ask_its_log(&caller, app, to_control(asked, At::ControlAsked))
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
                        let Some(body) = self.authenticator.ask_of_subject(&caller, &subject) else {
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
                file,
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
                    file,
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
            Job::UploadGrant {
                app,
                actor,
                set,
                record,
                upload_path,
                requested_action,
                key,
                ttl_ms,
                origin,
                input,
                input_header,
                nonce,
            } => {
                if !matches!(caller.acts_in, ActsIn::Tenant(_)) || caller.only_upload.is_some() {
                    return not_allowed();
                }
                let granting = GrantingUpload {
                    caller: Box::new(caller.clone()),
                    app,
                    actor,
                    set,
                    record,
                    upload_path,
                    requested_action,
                    key,
                    ttl_ms,
                    origin,
                    input,
                    input_header,
                    nonce,
                };
                Self::ask_its_log(
                    &caller,
                    app,
                    At::AppToUploadGrant {
                        granting: Box::new(granting),
                    },
                )
            }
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
        asking_of(log.to_owned(), asked.to_bytes(), at)
    }

    fn ask_control(control: &str, asked: &ControlRequest, at: At) -> Turn {
        asking_of(control.to_owned(), asked.to_bytes(), at)
    }

    pub fn heard<'a>(&self, asked: Asking, ended: impl Into<CallEnded<'a>>, now_ms: u64) -> Turn {
        let ended = ended.into();
        let reply = ended.reply();
        match *asked.at {
            At::Verifying {
                verification,
                job,
                nonce,
            } => self.go_on_from(self.authenticator.heard(verification, reply), job, nonce),
            At::RecordingIdentity { caller, job } => self.heard_identity(platform_reply(reply), *caller, job),
            At::MakingTenant => Self::heard_tenant(platform_reply(reply), platform_head(reply).as_ref()),
            At::Claiming {
                key,
                principal,
                binding,
            } => Self::heard_claim(platform_reply(reply), key, principal, binding),
            At::Binding => Self::heard_binding(platform_reply(reply), platform_head(reply).as_ref()),
            At::BindingRead => Self::heard_binding_read(platform_reply(reply)),
            At::TenantOfPair { tenant, asked } => Self::heard_tenant_of_pair(platform_reply(reply), tenant, &asked),
            At::KeyToWrite { writing } => Self::heard_key_to_write(platform_reply(reply), writing),
            At::KeyWriteDecided { writing } => Self::heard_key_write_decided(control_reply(reply), *writing),
            At::WritingVaultKey => Self::heard_vault_write(platform_reply(reply)),
            At::TenantOfKey { writing, tenant, app } => {
                Self::heard_tenant_of_key(platform_reply(reply), writing, (tenant, app))
            }
            At::TenantOfHold { asked, tenant, app } => {
                Self::heard_tenant_of_hold(platform_reply(reply), asked, (tenant, app))
            }
            At::TenantOfDelete {
                asked,
                key,
                tenant,
                app,
            } => Self::heard_tenant_of_delete(platform_reply(reply), asked, key, (tenant, app)),
            At::DeleteDecided { log, key, app } => Self::heard_delete_decided(control_reply(reply), log, key, app),
            At::DeletingApp => Self::heard_binding(platform_reply(reply), platform_head(reply).as_ref()),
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
                source,
            } => Self::heard_app_to_change(
                platform_reply(reply),
                (principal, key),
                bundle,
                check_only,
                wait_ms,
                source,
            ),
            At::MayPropose { proposing } => Self::heard_may_propose(control_reply(reply), proposing),
            At::PointerOfProposal { proposing } => Self::heard_pointer_of_proposal(control_reply(reply), proposing),
            At::OwnProposal { proposing, deploy } => Self::heard_own_proposal(control_reply(reply), deploy, proposing),
            At::Proposed { proposing } => Self::heard_proposed(control_reply(reply), proposing),
            At::Hook(at) => self.heard_hook(*at, reply),
            At::EndingAdmission { proposing } => Self::heard_admission(control_reply(reply), proposing),
            At::Deploying { proposing } => Self::heard_deploy(control_reply(reply), proposing),
            At::DeployAnswer { proposing } => {
                Self::heard_deploy_answer(control_reply(reply), control_head(reply).as_ref(), proposing)
            }
            At::AppToMove { moving } => {
                Self::ask_pointer_of_app(platform_reply(reply), |actors| At::PointerOfMove { moving, actors })
            }
            At::PointerOfMove { moving, actors } => {
                self.heard_pointer_of_move(control_reply(reply), moving, &actors, now_ms)
            }
            At::Subjects { resuming, mut subjects } => match platform_reply(reply) {
                Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
                told => {
                    let id = told
                        .zip(resuming.caller())
                        .zip(subjects.unasked())
                        .and_then(|((told, caller), subject)| self.authenticator.id_of_subject(caller, subject, &told));
                    if let Some(id) = id
                        && subjects.heard(id)
                    {
                        self.subjects_next(resuming, subjects, now_ms)
                    } else {
                        done(unavailable())
                    }
                }
            },
            At::Moving(moving) => Self::heard_of_task(ended, *moving),
            At::AppToControl { asked, then } => Self::heard_app_to_control(platform_reply(reply), &asked, *then),
            At::ControlAsked => Self::heard_asked(control_reply(reply)),
            At::HolderBySubject {
                caller,
                subject,
                app,
                gives,
                grant,
                key,
            } => match platform_reply(reply) {
                Some(PlatformReply::Refused { reason, .. }) => done(of_platform(&reason)),
                told => match told.and_then(|told| self.authenticator.id_of_subject(&caller, &subject, &told)) {
                    Some(holder) => Self::app_to_change_grant(&caller, app, (gives, holder, grant), key),
                    None => done(unavailable()),
                },
            },
            At::TenantOfGrant { asked } => self.heard_tenant_of_grant(platform_reply(reply), asked),
            At::HolderInTenant { asked, log } => self.heard_holder_in_tenant(platform_reply(reply), asked, log),
            At::GrantChanged => Self::heard_grant_change(control_reply(reply), control_head(reply).as_ref()),
            At::UnlessARepeat { actor, served, code } => Self::heard_if_repeat(ended, &actor, &served, code),
            At::UploadHeadDecided {
                writing,
                budget,
                repeat_only,
            } => Self::heard_upload_head_decided(ended, writing, budget, repeat_only),
            At::ReadingUpload { .. } => done(unavailable()),
            At::UploadDecided { writing, blob, object } => Self::heard_upload_decided(ended, writing, blob, object),
            At::AppToUploadGrant { granting } => Self::ask_pointer_of_app(platform_reply(reply), |actors| {
                At::PointerOfUploadGrant { granting, actors }
            }),
            At::PointerOfUploadGrant { granting, actors } => {
                self.heard_pointer_of_upload_grant(control_reply(reply), granting, &actors)
            }
            At::UploadGrantDecided {
                granting,
                action,
                budget,
                bundle,
                include_action_header,
            } => self.heard_upload_grant_decided(
                ended,
                *granting,
                (action, budget, include_action_header),
                &bundle,
                now_ms,
            ),
            At::AppToRead { reading } => {
                Self::ask_pointer_of_app(platform_reply(reply), |actors| At::PointerOfRead { reading, actors })
            }
            At::PointerOfRead { reading, actors } => {
                self.heard_pointer_of_read(control_reply(reply), *reading, &actors)
            }
            At::Reading { actor, bundle, ask } => self.heard_read(ended, (&actor, &bundle), ask, now_ms),
            At::Listing(listing) => self.heard_listing(reply, *listing, now_ms),
            At::Changes(changes) => self.heard_changes(reply, *changes, now_ms),
            At::Held { .. } => done(unavailable()),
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
            At::AppToAuthorize { authorizing } => Self::ask_pointer_of_app(platform_reply(reply), |actors| {
                At::PointerToAuthorize { authorizing, actors }
            }),
            At::PointerToAuthorize { authorizing, actors } => {
                self.heard_pointer_to_authorize(control_reply(reply), authorizing, actors, now_ms)
            }
            At::Authorizing { authorizing, actors } => self.heard_authorizing(reply, authorizing, actors),
            At::AppToSimulate { simulating } => Self::heard_app_to_simulate(platform_reply(reply), simulating),
            At::GrantsToSimulate { simulating } => Self::heard_grants_to_simulate(reply, simulating, now_ms),
            At::MayReadToSimulate { simulating } => Self::heard_may_read_to_simulate(control_reply(reply), simulating),
            At::PointerToSimulate { simulating } => {
                self.heard_pointer_to_simulate(control_reply(reply), simulating, now_ms)
            }
            // The program is asked by `simulated`, never as an actor.
            At::Simulating { .. } => done(unavailable()),
            At::SnapshotToSimulate {
                simulating,
                actor,
                wanted,
            } => Self::heard_snapshot_to_simulate(reply, simulating, actor, wanted),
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
                other => unheard(other),
            },
            At::ProposalToRead { proposal, principal } => {
                Self::heard_proposal_to_read(platform_reply(reply), proposal, principal)
            }
            At::Proposal => Self::heard_proposal(control_reply(reply), control_head(reply).as_ref()),
            At::AppNamed { rest } => Self::heard_app_named(platform_reply(reply), &rest),
            At::Status(at) => status::heard(at, reply),
        }
    }

    pub fn reported(&self, asked: Asking, nodes: &[NodeReport], _now_ms: u64) -> Turn {
        if let At::Status(StatusAt::Reports(reading)) = asked.at.as_ref() {
            status::reported(reading, nodes)
        } else {
            done(unavailable())
        }
    }

    pub fn changed(&self, asked: Asking, now_ms: u64) -> Turn {
        self.changed_under(asked, now_ms, &Nonce(NonceBytes::default()))
    }

    pub fn changed_under(&self, asked: Asking, now_ms: u64, nonce: &Nonce) -> Turn {
        if let At::Status(StatusAt::Change(waiting)) = asked.at.as_ref() {
            return self.begin(&waiting.request, now_ms, nonce);
        }
        if let At::Held { wakes, body, then } = *asked.at {
            return asking(wakes, body, *then);
        }
        done(unavailable())
    }

    fn heard_tenant(reply: Option<PlatformReply>, head: Option<&HeadNamed>) -> Turn {
        let (_, made) = match applied(reply) {
            Ok(applied) => applied,
            Err(turn) => return turn,
        };
        let (Some(tenant), Some(log)) = (text_of(&made, field::TENANT), text_of(&made, field::LOG)) else {
            return done(unavailable());
        };
        let mut fields = vec![("tenant", quoted(&tenant)), ("log", quoted(&log))];
        fields.extend(head_fields(head));
        done(answer(Status::Done, &fields))
    }

    fn heard_claim(reply: Option<PlatformReply>, key: u64, principal: Principal, binding: Binding) -> Turn {
        let (position, made) = match applied(reply) {
            Ok(applied) => applied,
            Err(turn) => return turn,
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

    /// A part of the pair's binding set in the log of the tenant that claimed it, only when that is the tenant the route
    /// names: a pair another tenant claimed, or none, has no binding here (S-AUTH-02).
    fn heard_tenant_of_pair(reply: Option<PlatformReply>, tenant: TenantId, asked: &PlatformRequest) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let claimed = Name::parse(field::TENANT)
            .ok()
            .and_then(|name| fact.get(&name))
            .and_then(tenant_in);
        let (Some(claimed), Some(log)) = (claimed, text_of(&fact, field::LOG)) else {
            return done(of_platform(&PlatformRefusal::NoSuch));
        };
        if claimed != tenant {
            return done(of_platform(&PlatformRefusal::NoSuch));
        }
        let at = if asked.action == PlatformAction::ReadBinding {
            At::BindingRead
        } else {
            At::Binding
        };
        Self::ask_log(&log, asked, at)
    }

    /// A binding read back for the platform (S-AUTH-08): its pair, marks, kinds, cap and app, never its keys. A field it
    /// doesn't hold reads as its default: no mark, no kinds, no cap, no role, no app.
    fn heard_binding_read(reply: Option<PlatformReply>) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let text = |word: &str| text_of(&fact, word).map_or_else(|| "null".to_owned(), |text| quoted(&text));
        let held = |word: &str| Name::parse(word).ok().and_then(|name| fact.get(&name));
        let mark = |word: &str| (held(word) == Some(&Value::Bool(true))).to_string();
        let names = |word: &str| {
            let Some(Value::List(items)) = held(word) else {
                return "[]".to_owned();
            };
            let texts = items.iter().filter_map(|item| {
                let Value::Text(text) = item else { return None };
                Some(quoted(&text.to_string()))
            });
            json_array(texts)
        };
        let binding = object(&[
            ("issuer", text(field::ISSUER)),
            ("audience", text(field::AUDIENCE)),
            ("signs_people_in", mark(field::SIGNS_PEOPLE_IN)),
            ("manages_apps", mark(field::MANAGES_APPS)),
            ("agent_kinds", names(field::AGENT_KINDS)),
            ("cap_required", mark(field::CAP_REQUIRED)),
            ("claimable_roles", names(field::CLAIMABLE_ROLES)),
            ("app", text(field::APP)),
        ]);
        done(answer(
            Status::Done,
            &[("binding", String::from_utf8_lossy(&binding).into_owned())],
        ))
    }

    fn heard_binding(reply: Option<PlatformReply>, head: Option<&HeadNamed>) -> Turn {
        match applied(reply) {
            Ok((position, _)) => done(answer(Status::Done, &at_position(position, head))),
            Err(turn) => turn,
        }
    }

    fn heard_key_to_write(reply: Option<PlatformReply>, writing: Box<KeyWriting>) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let tag = if writing.remove { "vault_delete" } else { "vault" };
        let asked = ControlRequest::Change {
            change: AppChange::WriteVaultKey,
            principal: writing.principal.clone(),
            key: control_key(&writing.key.to_string(), tag, 0),
            user: writing.user.clone(),
            release: false,
        };
        Self::ask_control(
            &format!("{actors}{CONTROL_ACTOR}"),
            &asked,
            At::KeyWriteDecided { writing },
        )
    }

    fn heard_key_write_decided(reply: Option<ControlReply>, mut writing: KeyWriting) -> Turn {
        let position = match reply {
            Some(ControlReply::Committed { position }) => position,
            other => return unheard(other),
        };
        let decided_at = Value::Int(Int::from_i128(i128::from(position)));
        writing.input.push((field::DECIDED_AT.to_owned(), decided_at));
        let action = if writing.remove {
            PlatformAction::DeleteVaultKey
        } else {
            PlatformAction::WriteVaultKey
        };
        match platform_asks(writing.key, action, writing.input) {
            Some(body) => asking(writing.log, body, At::WritingVaultKey),
            None => done(unavailable()),
        }
    }

    /// The platform's own write of an app's key, in the log of the tenant it names as the cluster's log lists it, goes the
    /// way a person's does from there: the app's control actor decides it by its one rule of who writes a vault key and
    /// the authenticator's built-in statements, and the tenant's log takes it from the platform naming that decision
    /// (S-DOOR-03, S-LOG-11).
    fn heard_tenant_of_key(
        reply: Option<PlatformReply>,
        mut writing: Box<KeyWriting>,
        (tenant, app): (TenantId, AppId),
    ) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let Some(log) = status::log_of_tenant(&fact, tenant) else {
            return done(of_platform(&PlatformRefusal::NoSuch));
        };
        writing.log = log.clone();
        Self::ask_log_of_app(log, app, At::KeyToWrite { writing })
    }

    /// The platform's hold of an app, or its release, in the log of the tenant it names as the cluster's log lists it:
    /// the app's control actor decides it by the authorizer's built-in statements and journals it, and it is answered done at
    /// that position (S-EVOLVE-15).
    fn heard_tenant_of_hold(
        reply: Option<PlatformReply>,
        asked: Box<ControlRequest>,
        (tenant, app): (TenantId, AppId),
    ) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let Some(log) = status::log_of_tenant(&fact, tenant) else {
            return done(of_platform(&PlatformRefusal::NoSuch));
        };
        Self::ask_log_of_app(log, app, to_control(asked, At::GrantChanged))
    }

    /// The platform's delete of an app, in the log of the tenant it names as the cluster's log lists it: the app's control
    /// actor decides it by the authorizer's built-in statements and journals it, and the tenant's log takes it from the
    /// platform naming that decision, destroying the app's keys and retiring its id (S-TENANT-09, S-LOG-11). A retired
    /// app's read answers gone.
    fn heard_tenant_of_delete(
        reply: Option<PlatformReply>,
        asked: Box<ControlRequest>,
        key: u64,
        (tenant, app): (TenantId, AppId),
    ) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let Some(log) = status::log_of_tenant(&fact, tenant) else {
            return done(of_platform(&PlatformRefusal::NoSuch));
        };
        let then = At::DeleteDecided {
            log: log.clone(),
            key,
            app,
        };
        Self::ask_log_of_app(log, app, to_control(asked, then))
    }

    fn heard_delete_decided(reply: Option<ControlReply>, log: String, key: u64, app: AppId) -> Turn {
        let position = match reply {
            Some(ControlReply::Committed { position }) => position,
            other => return unheard(other),
        };
        let input = vec![
            (field::APP.to_owned(), app_value(app)),
            (
                field::DECIDED_AT.to_owned(),
                Value::Int(Int::from_i128(i128::from(position))),
            ),
        ];
        match platform_asks(key, PlatformAction::DeleteApp, input) {
            Some(body) => asking(log, body, At::DeletingApp),
            None => done(unavailable()),
        }
    }

    fn heard_vault_write(reply: Option<PlatformReply>) -> Turn {
        match applied(reply) {
            Ok((position, _)) => done(answer(Status::Done, &[("version", position.to_string())])),
            Err(turn) => turn,
        }
    }

    fn heard_app(
        reply: Option<PlatformReply>,
        head: Option<&HeadNamed>,
        caller: Box<VerifiedCaller>,
        key: u64,
        nonce: NonceBytes,
    ) -> Turn {
        let (position, made) = match applied(reply) {
            Ok(applied) => applied,
            Err(turn) => return turn,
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
            other => return unheard(other),
        }
        if !caller.lacks_identity_record() {
            return done(first);
        }
        let identity_key = platform_key(&[&key.to_be_bytes(), field::USER.as_bytes()]);
        match self.authenticator.identity_ask(caller, identity_key, &Nonce(nonce)) {
            Some(ask) => asking(ask.log, ask.body, At::RecordingMaker { first }),
            None => done(first),
        }
    }

    fn heard_app_to_change(
        reply: Option<PlatformReply>,
        (principal, key): (Principal, String),
        bundle: Vec<u8>,
        check_only: bool,
        wait_ms: Option<u64>,
        source: Option<String>,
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
            ended_unknown: 0,
            check_only,
            wait_ms,
            refused_at: None,
            source,
            told: Vec::new(),
        };
        let control = proposing.control.clone();
        let asked = ControlRequest::MayPropose {
            principal: proposing.principal.clone(),
            key: control_key(&proposing.key, "propose", 0),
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
            other => unheard(other),
        }
    }

    fn heard_pointer_of_proposal(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        let Some((bundle, position)) = reply.as_ref().and_then(ControlReply::pointer_named) else {
            return done(unavailable());
        };
        if position > 0 && bundle == proposing.hash && !proposing.check_only {
            return Self::ask_own_proposal(position, proposing);
        }
        proposing.parent = bundle.to_owned();
        if proposing.check_only {
            return Self::to_the_gate(proposing);
        }
        Self::propose(proposing)
    }

    /// The pointer already names this request's bundle, at this deploy: an earlier try of this request deployed it, its
    /// answer lost, or another request did. The control actor is asked which proposal this caller made under this
    /// request's keys, so a retry hears its first try's proposal and ref, and one that made none hears decision 190's
    /// answer (DST-FINDINGS 277).
    fn ask_own_proposal(deploy: u64, proposing: Box<Proposing>) -> Turn {
        let keys = (0..proposal_keys_of_one_request())
            .map(|attempt| control_key(&proposing.key, "propose", attempt))
            .collect();
        let asked = ControlRequest::ProposedUnder {
            principal: proposing.principal.clone(),
            keys,
        };
        let control = proposing.control.clone();
        Self::ask_control(&control, &asked, At::OwnProposal { proposing, deploy })
    }

    /// Which proposal this request made of the bundle the pointer names: an unknown answer is no answer, since taking it
    /// for none would tell a retry its own deploy was another's.
    fn heard_own_proposal(reply: Option<ControlReply>, deploy: u64, mut proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Proposed { position }) => {
                proposing.position = position;
                Self::ask_the_answer(deploy, proposing)
            }
            Some(ControlReply::Refused {
                reason: ControlRefusal::NoSuchProposal,
            }) => Self::ask_the_answer(deploy, proposing),
            Some(_) | None => done(unavailable()),
        }
    }

    fn propose(proposing: Box<Proposing>) -> Turn {
        let asked = ControlRequest::Propose {
            bundle: proposing.hash.clone(),
            parent: proposing.parent.clone(),
            principal: proposing.principal.clone(),
            key: control_key(&proposing.key, "propose", proposing.ended_unknown),
            source: proposing.source.clone(),
        };
        let control = proposing.control.clone();
        Self::ask_control(&control, &asked, At::Proposed { proposing })
    }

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

    fn heard_proposed(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Proposed { position }) => {
                proposing.position = position;
                Self::to_the_gate(proposing)
            }
            other => unheard(other),
        }
    }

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
        let told = match Self::vacuity_told(verdict) {
            Ok(told) => told,
            Err(unreadable) => return unreadable,
        };
        let mut fields = vec![
            ("bundle", quoted(&proposing.hash)),
            ("admitted", verdict.is_admitting().to_string()),
            ("steps_not_run", quoted_list(&verdict.basis.steps_not_run)),
            ("rules", json_array(rules)),
        ];
        fields.extend(told);
        if let Some(why) = &verdict.refused_at {
            fields.push(("refused_at", quoted(why)));
        }
        answer(Status::Done, &fields)
    }

    /// Each action this verdict's vacuity search showed neither enabled nor dead, and those of them it skipped as past
    /// their budget, as the fields of an answer, so the author hears them in the check's answer and the deploy's (B-04).
    /// A line of either list that does not read is a record this node can't answer for, never a shorter list.
    fn vacuity_told(verdict: &VerdictRecord) -> Result<Vec<(&'static str, String)>, ApiAnswer> {
        let (Ok(not_shown), Ok(skipped)) = (verdict.not_shown(), verdict.skipped()) else {
            return Err(refused(Status::Unavailable, "admission_unreadable"));
        };
        let skipped_items = skipped.iter().map(|skipped| {
            let assignments = skipped
                .assignments
                .map_or_else(|| quoted("uncountable"), |count| count.to_string());
            String::from_utf8_lossy(&object(&[
                ("action", quoted(&skipped.action)),
                ("assignments", assignments),
            ]))
            .into_owned()
        });
        Ok(vec![
            ("not_shown_count", not_shown.len().to_string()),
            ("not_shown", json_array(not_shown.iter().map(|action| quoted(action)))),
            ("skipped_count", skipped.len().to_string()),
            ("skipped", json_array(skipped_items)),
        ])
    }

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
        // The caller hears the whole refusal: the step that refused the bundle, or the rule it rejected by its name.
        proposing.refused_at = verdict.and_then(VerdictRecord::refusal);
        // And what its vacuity search could not show, read here from the whole record, which the control actor's
        // deciding part leaves out.
        if let Some(verdict) = verdict {
            proposing.told = match Self::vacuity_told(verdict) {
                Ok(told) => told,
                Err(unreadable) => return done(unreadable),
            };
        }
        // What the control actor decides the end on, a text its making bounds (`VerdictRecord::deciding`); the whole
        // record stays in the admission store, and the caller hears the whole refusal (`refused_at` above).
        let text = verdict.map(|verdict| verdict.deciding().text());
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

    fn judged_over_its_parent(proposing: &Proposing, verdict: &VerdictRecord) -> bool {
        proposing.parent == proposing.hash || verdict.is_over(&proposing.parent)
    }

    fn heard_admission(reply: Option<ControlReply>, mut proposing: Box<Proposing>) -> Turn {
        let outcome = match reply {
            Some(ControlReply::Admission { outcome, .. }) => outcome,
            other => return unheard(other),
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
                let mut fields = vec![("code", quoted("refused_by_admission")), ("why", quoted(why))];
                fields.extend(proposing.told.iter().cloned());
                done(answer(Status::Refused, &fields))
            }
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
            Some(ControlReply::Committed { position }) => Self::ask_the_answer(position, proposing),
            Some(ControlReply::Conflict { .. }) => done(refused(Status::Conflict, "conflict")),
            other => unheard(other),
        }
    }

    fn ask_the_answer(deploy: u64, proposing: Box<Proposing>) -> Turn {
        let control = proposing.control.clone();
        Self::ask_control(
            &control,
            &ControlRequest::AnswerOf { deploy },
            At::DeployAnswer { proposing },
        )
    }

    fn heard_deploy_answer(reply: Option<ControlReply>, head: Option<&HeadNamed>, proposing: Box<Proposing>) -> Turn {
        match reply {
            Some(ControlReply::Answered { position, bundle }) => {
                done(Self::bundle_answer(&bundle, (position, &proposing), CONFIRMED, head))
            }
            Some(ControlReply::Waiting { position }) => done(Self::bundle_answer(
                &proposing.hash,
                (position, &proposing),
                NOT_YET_CONFIRMED,
                head,
            )),
            other => unheard(other),
        }
    }

    /// A deploy's answer. It names the proposal this request journaled, and the ref its source pinned, when it journaled
    /// one: a request that found its bundle already deployed journaled nothing of its own (decision 190).
    fn bundle_answer(
        bundle: &str,
        (position, proposing): (u64, &Proposing),
        nodes_confirmed: &str,
        head: Option<&HeadNamed>,
    ) -> ApiAnswer {
        let mut fields = vec![
            ("bundle", quoted(bundle)),
            ("position", position.to_string()),
            ("nodes_confirmed", nodes_confirmed.to_owned()),
        ];
        if proposing.position > 0 {
            fields.push(("proposal", proposing.position.to_string()));
            fields.extend(proposing.source.as_deref().map(|source| ("source", quoted(source))));
        }
        fields.extend(proposing.told.iter().cloned());
        fields.extend(head.map(chain_head_field));
        under_bundle(answer(Status::Done, &fields), bundle)
    }

    /// What the platform log said of the app a request is for: its control actor is asked its pointer, for `at`, which
    /// the request goes on with under the actors' names the log gave.
    fn ask_pointer_of_app(reply: Option<PlatformReply>, at: impl FnOnce(String) -> At) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let control = format!("{actors}{CONTROL_ACTOR}");
        Self::ask_control(&control, &ControlRequest::Pointer, at(actors))
    }

    /// What the platform log said of the app a request is for: its control actor is asked this.
    fn heard_app_to_control(reply: Option<PlatformReply>, asked: &ControlRequest, then: At) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        Self::ask_control(&format!("{actors}{CONTROL_ACTOR}"), asked, then)
    }

    /// A decision filed, or an answer to a hold journaled (whose proposal's own caller deploys it, asking again under
    /// its key): its id, or its position.
    fn heard_asked(reply: Option<ControlReply>) -> Turn {
        match reply {
            Some(ControlReply::DecisionWaits { decision }) => {
                done(answer(Status::Done, &[("decision", decision.to_string())]))
            }
            Some(ControlReply::Committed { position }) => {
                done(answer(Status::Done, &[("answered", position.to_string())]))
            }
            other => unheard(other),
        }
    }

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
        let change = grant_change(gives, grant, key, caller.principal.clone());
        Self::ask_its_log_to_change(caller, app, to_control(change, At::GrantChanged))
    }

    /// The app read as its caller changes it (`ReadAppToChange`): only a caller whose standing may change an app, a
    /// person or an agent under a binding that manages apps, is answered, so a credential of a pair bound to one app
    /// proposes no bundle, reads no proposal and changes no grant (S-AUTH-02: such a pair can't make or change an app),
    /// though it acts in that app.
    fn ask_its_log_to_change(caller: &VerifiedCaller, app: AppId, at: At) -> Turn {
        let Some(log) = caller.tenant_log().map(str::to_owned) else {
            return not_allowed();
        };
        let asked = PlatformRequest {
            key: 0,
            action: PlatformAction::ReadAppToChange,
            input: vec![(field::APP.to_owned(), app_value(app))],
            principal: caller.principal.clone(),
            verified_under: caller.verified_under.clone(),
        };
        Self::ask_log(&log, &asked, at)
    }

    fn heard_tenant_of_grant(&self, reply: Option<PlatformReply>, asked: Box<PlatformGranting>) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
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
        match self
            .authenticator
            .ask_of_subject_in(asked.platform.tenant, issuer, subject)
        {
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
            .authenticator
            .id_of_subject_in(asked.platform.tenant, issuer, subject, &told)
        {
            Some(holder) => {
                asked.holder = HolderNamed::Id(holder);
                Self::platform_grant(asked, log)
            }
            None => done(unavailable()),
        }
    }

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
        let change = grant_change(gives, grant, key, principal);
        Self::ask_log_of_app(log, app, to_control(change, At::GrantChanged))
    }

    fn heard_grant_change(reply: Option<ControlReply>, head: Option<&HeadNamed>) -> Turn {
        match reply {
            Some(ControlReply::Committed { position }) => done(answer(Status::Done, &at_position(position, head))),
            other => unheard(other),
        }
    }

    fn refused_by_version(held: Option<&LoadedBundle>, (set, action): (&Name, &Name)) -> Option<&'static str> {
        let app = held?.app();
        if app.action(set, action).is_none() {
            let elsewhere = app.actions.iter().any(|one| one.name == *action);
            return elsewhere.then_some("action_of_another_set");
        }
        is_internal(&app.policy, (set, action)).then_some("internal_action")
    }

    fn actor_serving(held: Option<&LoadedBundle>, set: &Name, record: &str, by_its_path: &ActorId) -> ActorId {
        held.and_then(|held| ActorId::new(&actor_name_of(held.app(), set, &OpaqueId::new(record.to_owned()))).ok())
            .unwrap_or_else(|| by_its_path.clone())
    }

    fn heard_pointer_of_move(
        &self,
        reply: Option<ControlReply>,
        moving: Box<Moving>,
        actors: &str,
        now_ms: u64,
    ) -> Turn {
        match deployed_pointer(reply) {
            Ok(pointer) => self.move_under(actors, pointer, moving, now_ms),
            Err(turn) => turn,
        }
    }

    /// A move under the app's deployed bundle, at the position of its control log the pointer was read at, by the actors'
    /// names its tenant's log gave. The move carries that position, so a holder that serves an older deploy runs none of
    /// it (`Conditional::under`, DST findings 296).
    fn move_under(&self, actors: &str, (bundle, under): (String, u64), moving: Box<Moving>, now_ms: u64) -> Turn {
        let held = self.held_of(actors, &bundle);
        let bare = Self::actor_serving(held.as_ref(), &moving.set, &moving.record, &moving.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let (action, upload_budget) = match &moving.action {
            MoveOf::Action(action) => (action.clone(), None),
            MoveOf::Upload {
                declared_length,
                action: named,
            } => {
                let app = held.as_ref().map(LoadedBundle::app);
                if let Some(turn) = app.and_then(|app| personal_file(app, &moving.set, &bundle)) {
                    return turn;
                }
                let no_route = || refused(Status::NotFound, "no_upload_route");
                match app.map_or_else(
                    || Err(no_route()),
                    |app| upload_of(app, &moving.set, named.as_ref(), self.caps),
                ) {
                    Ok((_, Bytes(budget))) if declared_length.is_some_and(|length| length > budget) => {
                        let past = refused_naming(Status::BodyTooLong, "file_past_its_budget", moving.set.as_str());
                        return done(under_bundle(past, &bundle));
                    }
                    Ok((action, budget)) => (action, Some((*declared_length, budget))),
                    Err(refusal) => return done(under_bundle(refusal, &bundle)),
                }
            }
        };
        let this = [(0, (moving.set.clone(), action.clone(), moving.request.clone()))];
        let subjects = Subjects::of(held.as_ref(), this, moving.caller.as_deref(), moving.asked.is_none());
        if subjects.unread {
            return done(unavailable());
        }
        if let Some((_, code)) = subjects.refused.first() {
            return done(under_bundle(refused(Status::Malformed, code), &bundle));
        }
        if !subjects.named.is_empty() {
            let (actors, pointer) = (actors.to_owned(), (bundle, under));
            let resuming = Resuming::Move {
                moving,
                actors,
                pointer,
            };
            return self.subjects_next(resuming, subjects, now_ms);
        }
        let by_version = Self::refused_by_version(held.as_ref(), (&moving.set, &action));
        let only_roles = moving.caller.as_ref().and_then(|caller| caller.only_roles.clone());
        // A hook's move has no verified caller, and a hook can't change an app (S-AUTH-02).
        let standing = moving
            .caller
            .as_ref()
            .map_or(CauseStanding::MayNot, |caller| caller.standing);
        let Moving {
            principal,
            read,
            request,
            set,
            record,
            key,
            conditions,
            made,
            asked: as_asked,
            ..
        } = *moving;
        let made = made.then(|| record.clone());
        let stored_bytes = upload_budget.map(|(declared_length, _)| Blob {
            hash: sha256(&[]).0.to_vec(),
            size: Bytes(declared_length.unwrap_or(0)),
        });
        let asked = MoveRequest {
            set: set.clone(),
            action: action.clone(),
            record: OpaqueId::new(record),
            input: request,
            principal,
            key,
            trace_context: conditions.trace.clone(),
            platform_positions: read,
            stored_bytes,
            only_roles,
            standing,
            asked: as_asked,
        };
        let served = MoveServed {
            bundle,
            action,
            pinned: conditions.pinned.clone(),
            made,
        };
        if let Some(code) = by_version
            && upload_budget.is_none()
        {
            // It reads only its key, which no deploy changes, so it is built under none.
            let unless = AskedMove {
                requests: vec![asked],
                repeat_only: true,
                under: 0,
            };
            return asking_of(
                actor.clone(),
                unless.to_bytes(),
                At::UnlessARepeat { actor, served, code },
            );
        }
        let asked = Conditional {
            request: asked,
            if_match: conditions.if_match,
            pinned: conditions.pinned,
            under,
        };
        let writing = Writing {
            bare: bare.as_str().to_owned(),
            asked,
            actors: actors.to_owned(),
            actor,
            served,
        };
        match upload_budget {
            Some((_, budget)) => Self::decide_upload_head(writing, budget, by_version),
            None => Self::write(writing, now_ms),
        }
    }

    /// A move's write, started on its record's actor.
    fn write(writing: Writing, now_ms: u64) -> Turn {
        let Writing {
            bare,
            asked,
            actors,
            actor,
            served,
        } = writing;
        let set = asked.request.set.clone();
        let Ok((task, first)) = ClaimedMove::start_by_route(&bare, set, asked, now_ms) else {
            return done(unavailable());
        };
        let moving = MoveTask {
            task,
            actors,
            actor,
            served,
        };
        Self::next_of_task(first, moving, CallEnded::MayHaveRun)
    }

    /// Pre-body policy & state check for `PUT /$value`: asks the record's actor before reading any body bytes so
    /// unpermitted, wrong-status, invalid-input, or non-repeat rolling-upgrade uploads are refused before streaming
    /// (S-READ-08).
    fn decide_upload_head(writing: Writing, budget: Bytes, repeat_only: Option<&'static str>) -> Turn {
        let asked = AskedMove {
            requests: vec![writing.asked.request.clone()],
            repeat_only: repeat_only.is_some(),
            under: if repeat_only.is_some() { 0 } else { writing.asked.under },
        };
        let Ok(body) = asked.to_bytes() else {
            return done(unavailable());
        };
        let actor = writing.actor.clone();
        let at = At::UploadHeadDecided {
            writing: Box::new(writing),
            budget,
            repeat_only,
        };
        asking(actor, body, at)
    }

    /// Result of the pre-body upload check: `Allowed` or `Repeat` (key already committed — must hash body to
    /// distinguish an identical retry `200` from a different-bytes conflict `409`) proceeds to `NodeAsk::ReadUpload`;
    /// `Refused` (or `NotARepeat` under rolling-upgrade `repeat_only`) refuses immediately without reading the body.
    fn heard_upload_head_decided(
        ended: CallEnded<'_>,
        writing: Box<Writing>,
        budget: Bytes,
        repeat_only: Option<&'static str>,
    ) -> Turn {
        if let Some(code) = repeat_only {
            return match ended.reply().map(AskedAnswer::only_from_bytes) {
                Some(Ok(AskedAnswer::Repeat(_))) => asking(
                    String::new(),
                    Vec::new(),
                    At::ReadingUpload {
                        writing,
                        budget,
                        repeat_only: Some(code),
                    },
                ),
                Some(Ok(AskedAnswer::NotARepeat)) => done(under_bundle(
                    refused_naming(Status::NotAllowed, code, writing.served.action.as_str()),
                    &writing.served.bundle,
                )),
                Some(Ok(AskedAnswer::Allowed { .. } | AskedAnswer::Refused { .. }) | Err(_)) => {
                    Self::heard_move(CallEnded::MayHaveRun, &writing.actor, &writing.served)
                }
                None => Self::heard_move(ended, &writing.actor, &writing.served),
            };
        }
        let heard = match ended.reply().map(AskedAnswer::only_from_bytes) {
            Some(Ok(AskedAnswer::Allowed { .. } | AskedAnswer::Repeat(_))) => {
                return asking(
                    String::new(),
                    Vec::new(),
                    At::ReadingUpload {
                        writing,
                        budget,
                        repeat_only: None,
                    },
                );
            }
            Some(Ok(AskedAnswer::Refused { reason, .. })) => MoveReply::Refused { reason }.to_bytes(None),
            Some(Ok(AskedAnswer::NotARepeat) | Err(_)) | None => return done(unavailable()),
        };
        Self::heard_move(heard.ok().as_deref().into(), &writing.actor, &writing.served)
    }

    /// The node has finished streaming and hashing the `PUT /$value` body (or refused it for oversize/malformed/I/O):
    /// re-checks the move on the record's actor with the real server-computed `Blob { hash, size }` before storing any
    /// bytes on the object store (S-READ-08).
    pub fn upload_read(&self, asked: Asking, read: UploadRead, _now_ms: u64) -> Turn {
        let At::ReadingUpload {
            mut writing,
            repeat_only,
            ..
        } = *asked.at
        else {
            return done(unavailable());
        };
        match read {
            UploadRead::Ready(blob) => {
                writing.asked.request.stored_bytes = Some(blob.clone());
                if let Some(code) = repeat_only {
                    let unless = AskedMove {
                        requests: vec![writing.asked.request],
                        repeat_only: true,
                        under: 0,
                    };
                    return asking_of(
                        writing.actor.clone(),
                        unless.to_bytes(),
                        At::UnlessARepeat {
                            actor: writing.actor,
                            served: writing.served,
                            code,
                        },
                    );
                }
                Self::decide_upload(*writing, blob)
            }
            UploadRead::TooLarge => {
                let past = refused_naming(
                    Status::BodyTooLong,
                    "file_past_its_budget",
                    writing.asked.request.set.as_str(),
                );
                done(under_bundle(past, &writing.served.bundle))
            }
            UploadRead::Malformed => done(refused(Status::Malformed, "malformed_request")),
            UploadRead::Failed => done(unavailable()),
        }
    }

    /// An upload's move, asked of its record's actor with the real server-computed `Blob { hash, size }`, decided as
    /// its commit would be and with nothing written, so that no bytes go on the store for a caller the authenticator refuses,
    /// an identical retry returns its receipt without re-uploading, and a key conflict returns 409 (S-READ-08).
    fn decide_upload(writing: Writing, blob: Blob) -> Turn {
        let asked = AskedMove {
            requests: vec![writing.asked.request.clone()],
            repeat_only: false,
            under: writing.asked.under,
        };
        let object = file_object(&writing.actors, UNNAMED, &writing.bare, &blob);
        let Ok(body) = asked.to_bytes() else {
            return done(unavailable());
        };
        let actor = writing.actor.clone();
        let at = At::UploadDecided {
            writing: Box::new(writing),
            blob,
            object,
        };
        asking(actor, body, at)
    }

    /// An upload its actor allows has its bytes streamed under their unnamed name, and then its write runs. One whose
    /// key a commit already took hears that commit's receipt (200) or conflict (409) with no store write; one it
    /// refuses hears that refusal with no store write.
    fn heard_upload_decided(ended: CallEnded<'_>, writing: Box<Writing>, blob: Blob, object: String) -> Turn {
        let heard = match ended.reply().map(AskedAnswer::only_from_bytes) {
            Some(Ok(AskedAnswer::Allowed { .. })) => return Turn::Store(Storing { object, blob, writing }),
            Some(Ok(AskedAnswer::Repeat(first))) => first.to_bytes(None),
            Some(Ok(AskedAnswer::Refused { reason, .. })) => MoveReply::Refused { reason }.to_bytes(None),
            Some(Ok(AskedAnswer::NotARepeat) | Err(_)) | None => return done(unavailable()),
        };
        Self::heard_move(heard.ok().as_deref().into(), &writing.actor, &writing.served)
    }

    /// The node has put an upload's bytes on the store, or could not: its write runs only once they are there.
    pub fn stored(&self, storing: Storing, stored: bool, now_ms: u64) -> Turn {
        if stored {
            Self::write(*storing.writing, now_ms)
        } else {
            done(unavailable())
        }
    }

    /// Checks whether the caller's live Cedar policy and the record's current state permit an upload move before
    /// minting a short-lived single-file upload credential (`POST /$value`, S-READ-08).
    fn heard_pointer_of_upload_grant(
        &self,
        reply: Option<ControlReply>,
        granting: Box<GrantingUpload>,
        actors: &str,
    ) -> Turn {
        let (bundle, under) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let held = self.held_of(actors, &bundle);
        let app = held.as_ref().map(LoadedBundle::app);
        if let Some(turn) = app.and_then(|app| personal_file(app, &granting.set, &bundle)) {
            return turn;
        }
        let no_route = || refused(Status::NotFound, "no_upload_route");
        let (action, budget) = match app.map_or_else(
            || Err(no_route()),
            |app| upload_of(app, &granting.set, granting.requested_action.as_ref(), self.caps),
        ) {
            Ok(resolved) => resolved,
            Err(refusal) => return done(under_bundle(refusal, &bundle)),
        };
        if let Some(code) = Self::refused_by_version(held.as_ref(), (&granting.set, &action)) {
            return done(under_bundle(
                refused_naming(Status::NotAllowed, code, action.as_str()),
                &bundle,
            ));
        }
        let include_action_header = granting.requested_action.is_some();
        let bare = Self::actor_serving(held.as_ref(), &granting.set, &granting.record, &granting.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let asked = MoveRequest {
            set: granting.set.clone(),
            action: action.clone(),
            record: OpaqueId::new(granting.record.clone()),
            input: granting.input.clone(),
            principal: granting.caller.principal.clone(),
            key: granting.key.clone(),
            trace_context: Vec::new(),
            platform_positions: granting.caller.read.clone(),
            stored_bytes: Some(Blob {
                hash: sha256(&[]).0.to_vec(),
                size: Bytes(0),
            }),
            only_roles: granting.caller.only_roles.clone(),
            standing: granting.caller.standing,
            asked: None,
        };
        let asked = AskedMove {
            requests: vec![asked],
            repeat_only: false,
            under,
        };
        let Ok(body) = asked.to_bytes() else {
            return done(unavailable());
        };
        asking(
            actor,
            body,
            At::UploadGrantDecided {
                granting,
                action,
                budget,
                bundle,
                include_action_header,
            },
        )
    }

    /// Mints the AEAD-sealed single-file upload credential (`Bearer tup1.<...>`) and optional per-upload CORS origin
    /// grant (`?origin_grant=tog1.<...>`) once the record actor confirms the upload move is permitted (S-READ-08,
    /// S-DOOR-06).
    fn heard_upload_grant_decided(
        &self,
        ended: CallEnded<'_>,
        granting: GrantingUpload,
        (action, budget, include_action_header): (Name, Bytes, bool),
        bundle: &str,
        now_ms: u64,
    ) -> Turn {
        match ended.reply().map(AskedAnswer::only_from_bytes) {
            Some(Ok(AskedAnswer::Allowed { .. } | AskedAnswer::Repeat(_))) => {}
            Some(Ok(AskedAnswer::Refused { reason, .. })) => {
                return done(under_bundle(of_move(&reason, heard_refusal(ended).as_ref()), bundle));
            }
            Some(Ok(AskedAnswer::NotARepeat) | Err(_)) | None => return done(unavailable()),
        }
        let expires_at_ms = now_ms.saturating_add(granting.ttl_ms);
        let scope = UploadScope {
            app: granting.app,
            set: granting.set.clone(),
            record: granting.record.clone(),
            action: action.clone(),
            key: granting.key.clone(),
        };
        let nonce = Nonce(granting.nonce);
        let Some(token) = self
            .authenticator
            .seal_upload_grant(&granting.caller, &scope, expires_at_ms, &nonce)
        else {
            return not_allowed();
        };
        let upload_path = match &granting.origin {
            Some(origin) => {
                let Some(origin_token) = self.authenticator.seal_origin_grant(
                    granting.app,
                    &granting.set,
                    &granting.record,
                    origin.as_str(),
                    expires_at_ms,
                    &nonce,
                ) else {
                    return done(unavailable());
                };
                format!("{}?{ORIGIN_GRANT}={origin_token}", granting.upload_path)
            }
            None => granting.upload_path,
        };
        let mut headers = vec![
            ("authorization", quoted(&format!("Bearer {token}"))),
            (IDEMPOTENCY_HEADER, quoted(&granting.key)),
        ];
        if include_action_header {
            headers.push((ACTION_HEADER, quoted(action.as_str())));
        }
        if let Some(input_b64) = &granting.input_header {
            headers.push((INPUT_HEADER, quoted(input_b64)));
        }
        let answered = answer(
            Status::Done,
            &[
                ("upload_path", quoted(&upload_path)),
                ("headers", written_object(&headers)),
                ("action", quoted(action.as_str())),
                ("expires_at_ms", expires_at_ms.to_string()),
                ("most_bytes", budget.0.to_string()),
            ],
        );
        done(under_bundle(answered, bundle))
    }

    /// A let-through file read's next name to read on the store, or, with none left, that none of them holds the bytes
    /// a committed move names.
    fn fetch(file: FileRead) -> Turn {
        match file.names.first() {
            Some(object) => Turn::Fetch(Fetching {
                object: object.clone(),
                file: Box::new(file),
            }),
            None => done(under_bundle(
                refused(Status::Unavailable, "stored_bytes_missing"),
                &file.bundle,
            )),
        }
    }

    /// What the store held under the name the node read: the bytes, answered only if they are the ones the record
    /// names, by hash and size; nothing there, and the next name is read; or none if the store could not be read.
    pub fn fetched(&self, fetching: Fetching, got: Option<Option<Vec<u8>>>) -> Turn {
        let mut file = *fetching.file;
        let bytes = match got {
            Some(Some(bytes)) => bytes,
            Some(None) => {
                file.names.remove(0);
                return Self::fetch(file);
            }
            None => return done(under_bundle(unavailable(), &file.bundle)),
        };
        let size = u64::try_from(bytes.len()).ok();
        if sha256(&bytes).0.as_slice() != file.blob.hash.as_slice() || size != Some(file.blob.size.0) {
            return done(under_bundle(
                refused(Status::Unavailable, "stored_bytes_differ"),
                &file.bundle,
            ));
        }
        done(under_bundle(
            file_answer(bytes, file.position, &file.blob.hash),
            &file.bundle,
        ))
    }

    /// What the store held for a requested inclusive byte range `[start, end_inclusive]` under the content-addressed
    /// object name: verifies exact returned length and upstream total (when reported) against the record's committed
    /// `blob.size`, failing closed on mismatch (S-READ-08, RFC 9110).
    pub fn fetched_range(&self, fetching: Fetching, got: Option<Option<(Vec<u8>, Option<u64>)>>) -> Turn {
        let mut file = *fetching.file;
        let Some((start, end_inclusive)) = file.range else {
            return done(under_bundle(unavailable(), &file.bundle));
        };
        let (bytes, upstream_total) = match got {
            Some(Some(pair)) => pair,
            Some(None) => {
                file.names.remove(0);
                return Self::fetch(file);
            }
            None => return done(under_bundle(unavailable(), &file.bundle)),
        };
        let expected_len = end_inclusive.checked_sub(start).and_then(|span| span.checked_add(1));
        let size = u64::try_from(bytes.len()).ok();
        let total_matches = upstream_total.is_none_or(|total| total == file.blob.size.0);
        if size != expected_len || !total_matches {
            return done(under_bundle(
                refused(Status::Unavailable, "stored_bytes_differ"),
                &file.bundle,
            ));
        }
        done(under_bundle(
            file_partial(
                bytes,
                start,
                end_inclusive,
                file.blob.size.0,
                file.position,
                &file.blob.hash,
            ),
            &file.bundle,
        ))
    }

    /// What a node that streams a file read found on the store under the name it opened: the answer's head, its body
    /// the bytes the node holds open, sent after it; nothing there, and the next name is read; or a refusal. The node
    /// checks the bytes against the record's hash as they pass and cuts the body short if they differ (S-READ-08).
    pub fn opened(&self, fetching: Fetching, opened: FileOpened) -> Turn {
        let mut file = *fetching.file;
        let size = file.blob.size.0;
        let answered = match opened {
            FileOpened::Held => match file.range {
                Some((start, end)) => file_partial(Vec::new(), start, end, size, file.position, &file.blob.hash),
                None => file_answer(Vec::new(), file.position, &file.blob.hash),
            },
            FileOpened::Missing => {
                file.names.remove(0);
                return Self::fetch(file);
            }
            FileOpened::Differs => refused(Status::Unavailable, "stored_bytes_differ"),
            FileOpened::Unread => unavailable(),
        };
        let mut answered = under_bundle(answered, &file.bundle);
        if opened == FileOpened::Held {
            let length = file
                .range
                .map_or(size, |(start, end)| end.saturating_sub(start).saturating_add(1));
            answered.headers.push(("content-length".to_owned(), length.to_string()));
        }
        done(answered)
    }

    fn heard_of_task(ended: CallEnded<'_>, mut moving: MoveTask) -> Turn {
        let reply = ended.reply();
        let step = match reply {
            Some(bytes) => match moving.task.heard(bytes) {
                Ok(step) => step,
                Err(_) => return Self::heard_move(ended, &moving.actor, &moving.served),
            },
            None => moving.task.not_heard(),
        };
        if let (TaskStep::Answer(said @ MoveReply::Refused { .. }), Some(bytes)) = (&step, reply)
            && MoveReply::from_bytes(bytes).as_ref() == Ok(said)
        {
            return Self::heard_move(ended, &moving.actor, &moving.served);
        }
        Self::next_of_task(step, moving, ended)
    }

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

    fn heard_pointer_of_read(&self, reply: Option<ControlReply>, reading: Reading, actors: &str) -> Turn {
        let (bundle, under) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let held = self.held_of(actors, &bundle);
        let refused_here = Self::read_refused_by_version(held.as_ref(), &reading);
        if let Some(refusal) = refused_here {
            let answered = Self::of_a_read(refusal, reading.pinned.as_deref(), &bundle);
            return done(under_bundle(answered, &bundle));
        }
        let bare = Self::actor_serving(held.as_ref(), &reading.set, &reading.record, &reading.actor);
        let actor = format!("{actors}{}", bare.as_str());
        let Reading {
            principal,
            set,
            record,
            ask,
            least,
            page,
            file,
            ..
        } = reading;
        if let Some(PageAsked { after, most }) = page {
            let asked = HistoryRequest {
                record: set.clone(),
                id: OpaqueId::new(record),
                principal,
                after: after.map(|after| HistoryCursor { after }),
                most,
                under,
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
            under,
        };
        let Ok(body) = asked.to_bytes() else {
            return done(unavailable());
        };
        let ask = ReadAsked {
            actors: actors.to_owned(),
            set,
            select: ask.select().to_vec(),
            least,
            file,
            body: body.clone(),
            until_ms: None,
        };
        asking(actor.clone(), body, At::Reading { actor, bundle, ask })
    }

    fn read_refused_by_version(held: Option<&LoadedBundle>, reading: &Reading) -> Option<ApiAnswer> {
        let Some(held) = held else {
            return (!reading.ask.is_plain()).then(|| refused(Status::Refused, "description_not_held"));
        };
        let Some(record) = held.app().record(&reading.set) else {
            return Some(refused_naming(Status::NotFound, "undeclared_set", reading.set.as_str()));
        };
        match reading.ask.held_to(held.app(), record) {
            Err(refusal) => Some(refusal),
            Ok(()) if reading.ask.expands() => Some(refused_naming(Status::Unavailable, "not_served_yet", EXPAND)),
            Ok(()) => None,
        }
    }

    fn heard_commits(reply: Option<&[u8]>, bundle: &str) -> Turn {
        let links = reply.map(links_from_reply);
        let answered = match links {
            Some(Ok(Some(links))) => answer(Status::Done, &[("links", json_array(links.iter().map(link_answer)))]),
            Some(Ok(None)) => refused(Status::NotAllowed, "not_allowed"),
            Some(Err(_)) | None => unavailable(),
        };
        done(under_bundle(answered, bundle))
    }

    fn heard_history(&self, ended: CallEnded<'_>, actor: &str, bundle: &str, actors: &str, set: &Name) -> Turn {
        let held = self.held_of(actors, bundle);
        let app = held.as_ref().map(LoadedBundle::app);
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

    fn heard_read(&self, ended: CallEnded<'_>, (actor, bundle): (&str, &str), mut ask: ReadAsked, now_ms: u64) -> Turn {
        let not_there_yet = |position: Option<u64>| ask.least.is_some_and(|least| position.is_none_or(|at| at < least));
        // A read past where its record's log stands is held on the node until that actor commits, and then asked
        // again, for as long as a wait is held (S-WORK-04): nothing asks in between.
        let reflects = match read_outcome(actor, ended) {
            ReadOutcome::Found { reflects, .. } | ReadOutcome::Absent { reflects } => Some(reflects.position),
            ReadOutcome::Failed { .. } => None,
        };
        let until_ms = *ask
            .until_ms
            .get_or_insert(now_ms.saturating_add(STATUS_WAIT_HELD.value().0));
        if reflects.is_some_and(not_there_yet) && now_ms < until_ms {
            let body = ask.body.clone();
            let then = At::Reading {
                actor: actor.to_owned(),
                bundle: bundle.to_owned(),
                ask,
            };
            return held(actor, body, then);
        }
        let ask = &ask;
        let answered = match read_outcome(actor, ended) {
            ReadOutcome::Found { reflects, .. } if not_there_yet(reflects.position) => {
                refused_naming(Status::Unavailable, "position_not_reached", &reflects.actor)
            }
            ReadOutcome::Absent { reflects } if not_there_yet(reflects.position) => {
                refused_naming(Status::Unavailable, "position_not_reached", &reflects.actor)
            }
            ReadOutcome::Found { fields, reflects } if ask.file.is_some() => {
                let held = self.held_of(&ask.actors, bundle);
                let app = held.as_ref().map(LoadedBundle::app);
                if let Some(turn) = app.and_then(|app| personal_file(app, &ask.set, bundle)) {
                    return turn;
                }
                let field = app.and_then(|app| file_field(app, &ask.set));
                let Some(Value::Blob(blob)) = field.and_then(|field| fields.get(&field.name)) else {
                    // The actor's read let the field through only if the authenticator lets its caller read it (S-READ-01).
                    return done(under_bundle(refused(Status::NotAllowed, "not_allowed"), bundle));
                };
                let Some(position) = reflects.position else {
                    return done(under_bundle(unavailable(), bundle));
                };
                let range = match ask.file.as_ref() {
                    Some(FileAsked::Head) => {
                        return done(under_bundle(file_head(blob.size.0, position, &blob.hash), bundle));
                    }
                    Some(FileAsked::Get { range, if_range }) => {
                        let etag = format!("\"{position}\"");
                        let if_range_matches = if_range.as_deref().is_none_or(|value| value == etag);
                        match (range, if_range_matches) {
                            (Some(spec), true) => match resolve_byte_range(*spec, blob.size.0) {
                                Some(resolved) => Some(resolved),
                                None => {
                                    return done(under_bundle(file_range_unsatisfiable(blob.size.0, position), bundle));
                                }
                            },
                            (Some(_), false) | (None, _) => None,
                        }
                    }
                    None => return done(under_bundle(unavailable(), bundle)),
                };
                let bare = actor.strip_prefix(ask.actors.as_str()).unwrap_or(actor);
                let names = [NAMED, UNNAMED].map(|under| file_object(&ask.actors, under, bare, blob));
                let file = FileRead {
                    blob: blob.clone(),
                    names: names.to_vec(),
                    bundle: bundle.to_owned(),
                    position,
                    range,
                };
                return Self::fetch(file);
            }
            ReadOutcome::Found { mut fields, reflects } => {
                if !ask.select.is_empty() {
                    fields.retain(|name, _| ask.select.iter().any(|one| one == name.as_str()));
                }
                let held = self.held_of(&ask.actors, bundle);
                let form = fields_form(held.as_ref().map(LoadedBundle::app), &ask.set, &fields);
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

    fn heard_if_repeat(ended: CallEnded<'_>, actor: &str, served: &MoveServed, code: &str) -> Turn {
        let heard = ended.reply().map(AskedAnswer::only_from_bytes);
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

    fn heard_pointer_to_serve(&self, reply: Option<ControlReply>, serving: &Serving, actors: &str) -> Turn {
        let (bundle, under) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        if let OfApp::List {
            set,
            ask,
            pinned,
            least,
        } = &serving.asked
        {
            return self.ask_the_index_for_a_list(
                serving,
                (actors, &bundle, under),
                (set, ask, pinned.as_deref(), least),
            );
        }
        if let OfApp::Events { set, ask, after } = &serving.asked {
            return self.ask_the_index_for_changes(serving, (actors, &bundle, under), (set, ask, *after));
        }
        if let OfApp::Commits { actor, from } = &serving.asked {
            let actor = format!("{actors}{}", actor.as_str());
            let asked = CommitRange {
                principal: serving.principal.clone(),
                from: *from,
            };
            return asking_of(actor, asked.to_bytes(), At::ReadingCommits { bundle });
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
            OfApp::Described(Describing::Metadata) => document_or_unavailable(XML_TYPE, metadata(held.app(), &id)),
            OfApp::Described(Describing::OpenApi) => {
                let document = openapi(held.app(), &id, bundle);
                document_or_unavailable(JSON_TYPE, document.as_ref().and_then(document_text))
            }
            OfApp::Described(Describing::Client) => {
                let document = openapi(held.app(), &id, bundle);
                document_or_unavailable(PYTHON_TYPE, document.as_ref().and_then(client_from))
            }
            OfApp::Described(Describing::Sheet) => Self::sheet_answer(&held, serving),
            OfApp::List { .. } | OfApp::Events { .. } | OfApp::Commits { .. } | OfApp::NotServedYet { .. } => {
                unavailable()
            }
        }
    }

    fn sheet_answer(held: &LoadedBundle, serving: &Serving) -> ApiAnswer {
        let Some(verdict) = held.verdict() else {
            return refused(Status::Unavailable, "description_not_held");
        };
        let (who, only_roles) = (&serving.principal, serving.only_roles.as_deref());
        let lines = serving.readers.sheet_for(who, only_roles, verdict);
        let mut said = vec![("lines", json_array(lines.iter().map(|line| quoted(line))))];
        if serving.readers.sees_whole_sheet(who, only_roles) {
            said.push(("receipt", receipt_json(&receipt_of(held.app(), verdict))));
            said.push(("follow_ons", follow_ons_json(held.app())));
            said.push(("timers", timers_json(held.app())));
            said.push(("moved_by", moved_by_json(held.app())));
            said.push(("transitions", transitions_json(held.app())));
        }
        answer(Status::Done, &said)
    }

    /// What a list asks of its app's index (S-READ-04), once what this node holds of the bundle has held it to the IR,
    /// if it holds that bundle's IR; the index holds it to its own as well.
    fn ask_the_index_for_a_list(
        &self,
        serving: &Serving,
        (actors, bundle, under): (&str, &str, u64),
        (set, ask, pinned, raw_least): (&Name, &ListAsk, Option<&str>, &[(String, u64)]),
    ) -> Turn {
        let mut normalized: BTreeMap<String, u64> = BTreeMap::new();
        for (raw_actor, pos) in raw_least {
            let bare = if let Some(bare) = raw_actor.strip_prefix(actors) {
                bare
            } else if looks_like_runtime_name(raw_actor) {
                return done(under_bundle(
                    refused_naming(Status::Malformed, "malformed_min_position", MIN_POSITION_HEADER),
                    bundle,
                ));
            } else {
                raw_actor.as_str()
            };
            if ActorId::new(bare).is_err() {
                return done(under_bundle(
                    refused_naming(Status::Malformed, "malformed_min_position", MIN_POSITION_HEADER),
                    bundle,
                ));
            }
            normalized
                .entry(bare.to_owned())
                .and_modify(|prev| *prev = (*prev).max(*pos))
                .or_insert(*pos);
        }
        let least: Vec<(String, u64)> = normalized.into_iter().collect();
        let Some(held) = self.held_of(actors, bundle) else {
            if ask.expands() {
                return done(under_bundle(
                    refused_naming(Status::Unavailable, "not_served_yet", EXPAND),
                    bundle,
                ));
            }
            return done(under_bundle(
                refused(Status::Unavailable, "description_not_held"),
                bundle,
            ));
        };
        let refusal = match held.app().record(set) {
            None => Some(refused_naming(Status::NotFound, "undeclared_set", set.as_str())),
            Some(record) => match ask.held_to(held.app(), record) {
                Err(refusal) => Some(refusal),
                Ok(()) if ask.expands() => Some(refused_naming(Status::Unavailable, "not_served_yet", EXPAND)),
                Ok(()) => None,
            },
        };
        if let Some(refusal) = refusal {
            return done(under_bundle(Self::of_a_read(refusal, pinned, bundle), bundle));
        }
        let record = held.app().record(set);
        // A search of every text field names them from the record type's IR, which this node does not hold yet: as
        // `served` answers it, a try again will find it.
        let Some(IndexAsk {
            filter,
            order,
            top,
            count,
            after,
            next_before,
        }) = ask.of_the_index(record)
        else {
            return done(under_bundle(
                refused(Status::Unavailable, "description_not_held"),
                bundle,
            ));
        };
        let after = match after {
            Some(sealed) => {
                let Some(aad) = cursor_aad(actors, set, &order, &serving.principal) else {
                    return done(under_bundle(unavailable(), bundle));
                };
                let Some(plain) = self.authenticator.open_cursor(&aad, &sealed) else {
                    let refusal = refused_naming(Status::Malformed, "invalid_cursor", query::CURSOR);
                    return done(under_bundle(Self::of_a_read(refusal, pinned, bundle), bundle));
                };
                Some(plain)
            }
            None => None,
        };
        let asked = ListAsked {
            principal: serving.principal.clone(),
            record: set.clone(),
            filter: filter.clone(),
            order: order.clone(),
            top,
            after,
            count,
            least,
        };
        let Ok(body) = asked.to_bytes_with_select(ask.select()) else {
            return done(unavailable());
        };
        let index = index_actor_for(actors, &held, set);
        let listing = Listing {
            bundle: bundle.to_owned(),
            under,
            actors: actors.to_owned(),
            index: index.clone(),
            set: set.clone(),
            filter,
            order,
            principal: serving.principal.clone(),
            select: ask.select().to_vec(),
            next_before,
            body: body.clone(),
            until_ms: None,
        };
        asking(index, body, At::Listing(Box::new(listing)))
    }

    /// What a page of changes asks of its app's index (S-READ-06): the rows of records of its type that changed after
    /// the position it names, each as it stands, for its caller.
    fn ask_the_index_for_changes(
        &self,
        serving: &Serving,
        (actors, bundle, under): (&str, &str, u64),
        (set, ask, after): (&Name, &ListAsk, Option<u64>),
    ) -> Turn {
        let Some(held) = self.held_of(actors, bundle) else {
            return done(under_bundle(
                refused(Status::Unavailable, "description_not_held"),
                bundle,
            ));
        };
        let refusal = match held.app().record(set) {
            None => Some(refused_naming(Status::NotFound, "undeclared_set", set.as_str())),
            Some(record) => ask.held_to(held.app(), record).err(),
        };
        if let Some(refusal) = refusal {
            return done(under_bundle(refusal, bundle));
        }
        let record = held.app().record(set);
        // A search of every text field names them from the record type's IR, which this node does not hold yet: as
        // `served` answers it, a try again will find it.
        let Some(IndexAsk { filter, top, .. }) = ask.of_the_index(record) else {
            return done(under_bundle(
                refused(Status::Unavailable, "description_not_held"),
                bundle,
            ));
        };
        let asked = EventsAsked {
            principal: serving.principal.clone(),
            record: set.clone(),
            filter: filter.clone(),
            after,
            top,
        };
        let Ok(body) = asked.to_bytes() else {
            return done(unavailable());
        };
        let index = index_actor_for(actors, &held, set);
        let changes = Changes {
            bundle: bundle.to_owned(),
            under,
            actors: actors.to_owned(),
            index: index.clone(),
            set: set.clone(),
            filter,
            principal: serving.principal.clone(),
            after,
            body: body.clone(),
            until_ms: None,
        };
        asking(index, body, At::Changes(Box::new(changes)))
    }

    /// One listed row as an answer shows it: its actor, id, the position it reflects there, that actor's chain head at
    /// it and the fields the authenticator let through, in the form a single read shows them.
    fn row_form(
        &self,
        (actors, bundle): (&str, &str),
        set: &Name,
        select: &[String],
        row: &ListedRow,
    ) -> Option<String> {
        let mut fields = row.fields.clone();
        if !select.is_empty() {
            fields.retain(|name, _| select.iter().any(|one| one == name.as_str()));
        }
        let held = self.held_of(actors, bundle);
        let form = fields_form(held.as_ref().map(LoadedBundle::app), set, &fields)?;
        let head: String = row.head.iter().map(|byte| format!("{byte:02x}")).collect();
        Some(written_object(&[
            ("actor", quoted(&row.actor)),
            ("id", quoted(&row.id)),
            ("position", row.position.to_string()),
            ("chain_head", quoted(&head)),
            ("fields", form),
        ]))
    }

    fn finish_listing(
        &self,
        listing: &Listing,
        rows: &[ListedRow],
        next: Option<&[u8]>,
        count: Option<u64>,
        index_at: Option<u64>,
    ) -> Turn {
        let place = (listing.actors.as_str(), listing.bundle.as_str());
        let forms: Option<Vec<String>> = rows
            .iter()
            .map(|row| self.row_form(place, &listing.set, &listing.select, row))
            .collect();
        let answered = match forms {
            Some(forms) => {
                let mut fields = vec![("rows", json_array(forms.into_iter()))];
                if let Some(count) = count {
                    fields.push(("count", count.to_string()));
                }
                if let Some(next) = next {
                    let Some(aad) = cursor_aad(&listing.actors, &listing.set, &listing.order, &listing.principal)
                    else {
                        return done(under_bundle(unavailable(), &listing.bundle));
                    };
                    let sealed = self.authenticator.seal_cursor(&aad, next);
                    if sealed.is_empty() {
                        return done(under_bundle(unavailable(), &listing.bundle));
                    }
                    let token: String = sealed.iter().map(|byte| format!("{byte:02x}")).collect();
                    fields.push(("next", quoted(&format!("{}{token}", listing.next_before))));
                }
                if let Some(index_at) = index_at {
                    fields.push(("index_position", index_at.to_string()));
                }
                fields.push(("several_actors", String::from("true")));
                answer(Status::Done, &fields)
            }
            None => unavailable(),
        };
        done(under_bundle(answered, &listing.bundle))
    }

    fn finish_changes(&self, changes: &Changes, rows: &[ListedRow], index_at: Option<u64>) -> Turn {
        let place = (changes.actors.as_str(), changes.bundle.as_str());
        let forms: Option<Vec<String>> = rows
            .iter()
            .map(|row| self.row_form(place, &changes.set, &[], row))
            .collect();
        let answered = match forms {
            Some(forms) => {
                let after = index_at.or(changes.after).unwrap_or_default();
                answer(
                    Status::Done,
                    &[
                        ("rows", json_array(forms.into_iter())),
                        ("after", after.to_string()),
                        ("several_actors", String::from("true")),
                    ],
                )
            }
            None => unavailable(),
        };
        done(under_bundle(answered, &changes.bundle))
    }

    /// The reads the next rows past the cursor need, at most [`HYDRATION_READS_AT_ONCE`] of them, asked in one turn; or the
    /// finished page, once no row past the cursor needs one.
    fn advance_hydration(&self, mut page: HydratingPage) -> Turn {
        let most = usize::try_from(HYDRATION_READS_AT_ONCE.value().0).unwrap_or(usize::MAX);
        let mut asks = Vec::new();
        {
            let ctx = page.context();
            let needing = page.rows.iter().skip(page.cursor);
            for row in needing
                .filter(|row| row_needs_hydration(row, ctx.select, ctx.filter))
                .take(most)
            {
                let asked = ReadRequest {
                    record: ctx.set.clone(),
                    id: OpaqueId::new(row.id.clone()),
                    principal: ctx.principal.clone(),
                    under: ctx.under,
                };
                let Ok(body) = asked.to_bytes() else {
                    return done(under_bundle(unavailable(), ctx.bundle));
                };
                asks.push((format!("{}{}", ctx.actors, row.actor), body));
            }
        }
        if !asks.is_empty() {
            return Turn::AskAll(AskingAll {
                asks,
                page: Box::new(page),
            });
        }
        let rest = page.rows.get(page.cursor..).unwrap_or_default().to_vec();
        page.resolved.extend(rest);
        match page.target {
            HydratingTarget::Listing {
                listing,
                next,
                count,
                index_at,
            } => self.finish_listing(&listing, &page.resolved, next.as_deref(), count, index_at),
            HydratingTarget::Changes { changes, index_at } => self.finish_changes(&changes, &page.resolved, index_at),
        }
    }

    /// What a turn's reads were answered, each heard against its row in the page's order, the rows between kept as
    /// they were: the first row that fails fails the page, as it did when each was asked alone.
    pub fn heard_all<'a>(&self, asked: AskingAll, ended: impl IntoIterator<Item = CallEnded<'a>>) -> Turn {
        let mut page = *asked.page;
        let mut ended = ended.into_iter();
        while let Some(row) = page.rows.get(page.cursor) {
            let needs = {
                let ctx = page.context();
                row_needs_hydration(row, ctx.select, ctx.filter)
            };
            let hydrated = if needs {
                let Some(one) = ended.next() else {
                    break;
                };
                match self.hydrated_row(&page, row, one) {
                    Ok(hydrated) => hydrated,
                    Err(()) => return done(under_bundle(unavailable(), page.context().bundle)),
                }
            } else {
                Some(row.clone())
            };
            match hydrated {
                Some(hydrated) => page.resolved.push(hydrated),
                None => {
                    if let HydratingTarget::Listing { count: Some(total), .. } = &mut page.target {
                        *total = total.saturating_sub(1);
                    }
                }
            }
            page.cursor = page.cursor.saturating_add(1);
        }
        self.advance_hydration(page)
    }

    /// What one row's read was answered: the row with its fields, none if it is gone, refused to its reader or no
    /// longer matches the filter, or an error if the page can't be answered.
    fn hydrated_row(
        &self,
        page: &HydratingPage,
        row: &ListedRow,
        ended: CallEnded<'_>,
    ) -> Result<Option<ListedRow>, ()> {
        let ctx = page.context();
        let actor = format!("{}{}", ctx.actors, row.actor);
        let outcome = read_outcome(&actor, ended);
        match outcome {
            ReadOutcome::Found { fields, reflects } => match reflects.position {
                Some(position) => {
                    let still_matches = if let Some(filter) = ctx.filter {
                        match self.held_of(ctx.actors, ctx.bundle) {
                            Some(held) => match held.app().record(ctx.set) {
                                Some(record) => Ok(filter.matches(record, &row.id, &fields)),
                                None => Err(()),
                            },
                            None => Err(()),
                        }
                    } else {
                        Ok(true)
                    };
                    match still_matches {
                        Ok(true) => Ok(Some(ListedRow {
                            actor: row.actor.clone(),
                            id: row.id.clone(),
                            position,
                            head: chain_head_named(ended).unwrap_or_default(),
                            fields,
                            omitted: Vec::new(),
                        })),
                        Ok(false) => Ok(None),
                        Err(()) => Err(()),
                    }
                }
                None => Err(()),
            },
            ReadOutcome::Absent { .. }
            | ReadOutcome::Failed {
                code: FailureCode::ReadRefused,
                ..
            } => Ok(None),
            ReadOutcome::Failed { .. } => Err(()),
        }
    }

    fn heard_listing(&self, reply: Option<&[u8]>, mut listing: Listing, now_ms: u64) -> Turn {
        let answered = match reply.map(ListReply::from_bytes) {
            Some(Ok(ListReply::Page {
                rows,
                next,
                count,
                index_at,
            })) => {
                if rows
                    .iter()
                    .any(|row| row_needs_hydration(row, &listing.select, listing.filter.as_ref()))
                {
                    let resolved = Vec::with_capacity(rows.len());
                    return self.advance_hydration(HydratingPage {
                        target: HydratingTarget::Listing {
                            listing,
                            next,
                            count,
                            index_at,
                        },
                        rows,
                        cursor: 0,
                        resolved,
                    });
                }
                return self.finish_listing(&listing, &rows, next.as_deref(), count, index_at);
            }
            Some(Ok(ListReply::NotReached { actor })) => {
                // A list past a named actor's position in the index is held on the node until the index commits, and
                // then asked again, for as long as a wait is held (S-LOG-03, S-WORK-04): nothing polls in between.
                let until_ms = *listing
                    .until_ms
                    .get_or_insert(now_ms.saturating_add(STATUS_WAIT_HELD.value().0));
                if now_ms < until_ms {
                    let index = listing.index.clone();
                    let body = listing.body.clone();
                    return held(&index, body, At::Listing(Box::new(listing)));
                }
                let full_actor = format!("{}{actor}", listing.actors);
                refused_naming(Status::Unavailable, "position_not_reached", &full_actor)
            }
            Some(Ok(ListReply::Refused { code, named })) => refused_naming(Status::Malformed, &code, &named),
            Some(Ok(ListReply::PolicyRefused)) => return not_allowed(),
            Some(Err(_)) | None => unavailable(),
        };
        done(under_bundle(answered, &listing.bundle))
    }

    fn heard_changes(&self, reply: Option<&[u8]>, mut changes: Changes, now_ms: u64) -> Turn {
        let answered = match reply.map(ListReply::from_bytes) {
            Some(Ok(ListReply::Page { rows, index_at, .. })) => {
                // Nothing after the position it names: held until the index commits, for as long as a wait is held.
                let until_ms = *changes
                    .until_ms
                    .get_or_insert(now_ms.saturating_add(STATUS_WAIT_HELD.value().0));
                let nothing_new = changes.after.is_some() && index_at.is_none_or(|at| Some(at) <= changes.after);
                if nothing_new && now_ms < until_ms {
                    let index = changes.index.clone();
                    let body = changes.body.clone();
                    return held(&index, body, At::Changes(Box::new(changes)));
                }
                if rows.iter().any(|row| row.needs_hydration(&[])) {
                    let resolved = Vec::with_capacity(rows.len());
                    return self.advance_hydration(HydratingPage {
                        target: HydratingTarget::Changes { changes, index_at },
                        rows,
                        cursor: 0,
                        resolved,
                    });
                }
                return self.finish_changes(&changes, &rows, index_at);
            }
            Some(Ok(ListReply::Refused { code, named })) => refused_naming(Status::Malformed, &code, &named),
            Some(Ok(ListReply::PolicyRefused)) => return not_allowed(),
            Some(Ok(ListReply::NotReached { .. }) | Err(_)) | None => unavailable(),
        };
        done(under_bundle(answered, &changes.bundle))
    }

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

    /// The pointer a request to authorize is asked under, then its subjects in one step (`Subjects`): each counts with
    /// the moves against the asks one request makes, refused before any is asked, and a move one of its own subjects
    /// refuses is answered so, named by its place, while the rest are asked.
    fn heard_pointer_to_authorize(
        &self,
        reply: Option<ControlReply>,
        mut authorizing: Box<Authorizing>,
        actors: String,
        now_ms: u64,
    ) -> Turn {
        match deployed_pointer(reply) {
            Ok((bundle, under)) => (authorizing.bundle, authorizing.under) = (bundle, under),
            Err(turn) => return turn,
        }
        let held = self.held_of(&actors, &authorizing.bundle);
        let moves = authorizing
            .moves
            .iter()
            .map(|asked| (asked.set.clone(), asked.action.clone(), asked.input.clone()))
            .enumerate();
        let subjects = Subjects::of(held.as_ref(), moves, Some(&authorizing.caller), false);
        if subjects.unread {
            return done(unavailable());
        }
        let asks = authorizing.moves.len().saturating_add(subjects.named.len());
        if ASKS_ONE_AUTHORIZE_MAKES
            .within(Count(u64::try_from(asks).unwrap_or(u64::MAX)))
            .is_err()
        {
            let past = refused_past(Status::Malformed, "too_many_asks", None, ASKS_ONE_AUTHORIZE_MAKES);
            return done(under_bundle(past, &authorizing.bundle));
        }
        for (of, code) in &subjects.refused {
            let refusal = authorizing
                .moves
                .get(*of)
                .map(|asked| refused_by_subject(asked, *of, code));
            if let (Some(refusal), Some(slot)) = (refusal, authorizing.answers.get_mut(*of)) {
                *slot = Some(refusal);
            }
        }
        if subjects.named.is_empty() {
            return self.authorize_next(authorizing, actors);
        }
        self.subjects_next(Resuming::Authorize { authorizing, actors }, subjects, now_ms)
    }

    /// The next step of a request's subjects: ask the caller's tenant's log about the next one, or, once each has its id,
    /// put every id in place at once and go on with the route. A caller that is no one's person (a hook, the platform,
    /// no one) has no issuer to find anyone under, and is refused `subject_needs_a_person`.
    fn subjects_next(&self, mut resuming: Resuming, subjects: Subjects, now_ms: u64) -> Turn {
        if let Some(subject) = subjects.unasked() {
            let caller = resuming.caller();
            let log = caller.and_then(VerifiedCaller::tenant_log).map(str::to_owned);
            let body = caller.and_then(|caller| self.authenticator.ask_of_subject(caller, subject));
            let (Some(log), Some(body)) = (log, body) else {
                let needs = refused(Status::Malformed, "subject_needs_a_person");
                return done(under_bundle(needs, resuming.bundle()));
            };
            return asking(log, body, At::Subjects { resuming, subjects });
        }
        if !resuming.place(&subjects) {
            return done(unavailable());
        }
        match resuming {
            Resuming::Move {
                moving,
                actors,
                pointer,
            } => self.move_under(&actors, pointer, moving, now_ms),
            Resuming::Authorize { authorizing, actors } => self.authorize_next(authorizing, actors),
            Resuming::Simulate { simulating } => Self::ask_the_program(simulating),
        }
    }

    /// The next ask of a request to authorize: every move it names of the first actor with a move still unanswered, in
    /// its order, asked at once, so one turn of that actor answers them all on one reading of its log. Past what one ask
    /// carries (`ASK_BODY`) it asks the first half, and the rest go in an ask of their own after it. Once every move has
    /// its answer, the answers, in the order the request named the moves.
    fn authorize_next(&self, mut authorizing: Box<Authorizing>, actors: String) -> Turn {
        let held = self.held_of(&actors, &authorizing.bundle);
        let actor_of = |asked: &AskedOne| {
            let bare = Self::actor_serving(held.as_ref(), &asked.set, &asked.id, &asked.actor);
            format!("{actors}{}", bare.as_str())
        };
        let unanswered: Vec<usize> = (0..authorizing.answers.len())
            .filter(|at| authorizing.answers.get(*at).is_some_and(Option::is_none))
            .collect();
        let Some(actor) = unanswered
            .first()
            .and_then(|at| authorizing.moves.get(*at))
            .map(actor_of)
        else {
            let answers = json_array(authorizing.answers.iter().flatten().cloned());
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
        let mut these: Vec<usize> = unanswered
            .into_iter()
            .filter(|at| authorizing.moves.get(*at).map(actor_of).as_ref() == Some(&actor))
            .collect();
        let most = usize::try_from(ASK_BODY.under(self.caps).value().0).unwrap_or(usize::MAX);
        loop {
            let requests = these
                .iter()
                .filter_map(|at| authorizing.moves.get(*at))
                .map(|asked| MoveRequest {
                    set: asked.set.clone(),
                    action: asked.action.clone(),
                    record: OpaqueId::new(asked.id.clone()),
                    input: asked.input.clone(),
                    principal: authorizing.principal.clone(),
                    key: String::new(),
                    trace_context: Vec::new(),
                    platform_positions: authorizing.read.clone(),
                    stored_bytes: None,
                    only_roles: authorizing.caller.only_roles.clone(),
                    standing: authorizing.caller.standing,
                    asked: None,
                })
                .collect();
            let asked = AskedMove {
                requests,
                repeat_only: false,
                under: authorizing.under,
            };
            match asked.to_bytes() {
                // One move past what an ask carries is asked as it always was, and its ask fails as any other does.
                Ok(body) if body.len() <= most || these.len() == 1 => {
                    authorizing.asking = these;
                    return asking(actor, body, At::Authorizing { authorizing, actors });
                }
                Ok(_) => these.truncate(these.len().div_ceil(2)),
                Err(_) => return done(unavailable()),
            }
        }
    }

    /// What an actor said of the moves of a request to authorize it was asked: each move's answer, in the ask's order.
    /// A reply that is no answer to each of them, or none, decided none of them at a position (S-READ-02), so the
    /// request is unavailable.
    fn heard_authorizing(&self, reply: Option<&[u8]>, mut authorizing: Box<Authorizing>, actors: String) -> Turn {
        let asking = core::mem::take(&mut authorizing.asking);
        let Some(heard) = reply
            .and_then(|reply| AskedAnswer::all_from_bytes(reply).ok())
            .filter(|answers| !asking.is_empty() && answers.len() == asking.len())
        else {
            return done(unavailable());
        };
        for (answered, at) in heard.iter().zip(&asking) {
            let (Some(asked), Some(slot)) = (authorizing.moves.get(*at), authorizing.answers.get_mut(*at)) else {
                return done(unavailable());
            };
            *slot = Some(authorize_answer(asked, answered));
        }
        self.authorize_next(authorizing, actors)
    }

    fn heard_app_to_simulate(reply: Option<PlatformReply>, mut simulating: Box<Simulating>) -> Turn {
        match actors_named(reply) {
            Ok((actors, _)) => simulating.actors = actors,
            Err(turn) => return turn,
        }
        let control = simulating.control();
        Self::ask_control(&control, &ControlRequest::Grants, At::GrantsToSimulate { simulating })
    }

    /// The grants as the control actor answered them, which go to the program as they are (section 8).
    fn heard_grants_to_simulate(reply: Option<&[u8]>, mut simulating: Box<Simulating>, now_ms: u64) -> Turn {
        let Some(grants) =
            reply.filter(|reply| matches!(control_reply(Some(reply)), Some(ControlReply::Grants { .. })))
        else {
            return done(unavailable());
        };
        simulating.grants = grants.to_vec();
        simulating.now_ms = now_ms;
        let may = ControlRequest::MayRead {
            part: AppPart::Grants,
            principal: simulating.principal.clone(),
        };
        let control = simulating.control();
        Self::ask_control(&control, &may, At::MayReadToSimulate { simulating })
    }

    /// Whether the policy lets the caller read the app's grants, which a move simulated as another person needs.
    fn heard_may_read_to_simulate(reply: Option<ControlReply>, simulating: Box<Simulating>) -> Turn {
        let reads_grants = match reply {
            Some(ControlReply::Permitted) => true,
            Some(ControlReply::Refused { .. }) => false,
            Some(_) | None => return done(unavailable()),
        };
        if simulating.as_another.is_some() && !reads_grants {
            return done(simulating.not_your_move(
                "a move as another person needs the app's policy to let you read its grants, and it does not",
            ));
        }
        let control = simulating.control();
        Self::ask_control(&control, &ControlRequest::Pointer, At::PointerToSimulate { simulating })
    }

    /// The pointer a simulation runs under, then its subjects in one step (`Subjects`), before the program runs: each
    /// value a run may fill an input with that names a person by subject is found once, each counts with the actors the
    /// runs read against the reads one simulation makes, refused before any is asked, and a move one of its own subjects
    /// refuses is the program's to refuse, in the run whose draw gives it.
    fn heard_pointer_to_simulate(
        &self,
        reply: Option<ControlReply>,
        mut simulating: Box<Simulating>,
        now_ms: u64,
    ) -> Turn {
        let (bundle, _) = match deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let held = self.held_of(&simulating.actors, &bundle);
        let source = match self.beside(&simulating.actors, &bundle, SOURCE_BUNDLE_FILE) {
            Some(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Some(text),
                Err(_) => return done(unavailable()),
            },
            None => None,
        };
        if held.is_none() && source.is_some() {
            return done(unavailable());
        }
        let verdict = held.as_ref().and_then(LoadedBundle::verdict).cloned().or_else(|| {
            let finds = self.finds.as_ref()?;
            serving_verdict(&bundle, &THIS_RELEASE, finds.verdicts(&simulating.actors, &bundle))
        });
        let Some(verdict) = verdict else {
            return done(unavailable());
        };
        let Ok(text) = verdict.text() else {
            return done(unavailable());
        };
        simulating.artefacts = verdict
            .modules
            .iter()
            .filter_map(|line| {
                let file = format!("{}.artefact", line.split_once(' ')?.1);
                let held = self.beside(&simulating.actors, &bundle, &file)?;
                let hex = String::from_utf8(held).ok()?.trim().to_owned();
                Some((file, hex))
            })
            .collect();
        simulating.source = source;
        simulating.bundle = bundle;
        simulating.verdict = text;
        let subjects = Subjects::of(
            held.as_ref(),
            simulated_moves(&simulating.asked),
            Some(&simulating.caller),
            false,
        );
        if READS_ONE_SIMULATION_MAKES
            .within(Count(u64::try_from(subjects.named.len()).unwrap_or(u64::MAX)))
            .is_err()
        {
            let past = refused_past(
                Status::BodyTooLong,
                "too_much",
                Some("reads"),
                READS_ONE_SIMULATION_MAKES,
            );
            return done(under_bundle(past, &simulating.bundle));
        }
        if subjects.named.is_empty() {
            return Self::ask_the_program(simulating);
        }
        self.subjects_next(Resuming::Simulate { simulating }, subjects, now_ms)
    }

    fn ask_the_program(simulating: Box<Simulating>) -> Turn {
        match simulating.request() {
            Some(body) => asking(String::new(), body, At::Simulating { simulating }),
            None => done(unavailable()),
        }
    }

    fn ask_snapshot_to_simulate(simulating: Box<Simulating>, mut wanted: Vec<String>) -> Turn {
        let Some(actor) = wanted.pop() else {
            return Self::ask_the_program(simulating);
        };
        let named = format!("{}{actor}", simulating.actors);
        // Who each snapshot is read for: the caller, when a move is simulated as another person, so the actor's machine
        // answers it only if the caller may read every record of it whole; otherwise the program alone, whose answer
        // passes the authenticator (S-READ-10).
        let reader = simulating.as_another.map(|_| simulating.principal.clone());
        let Ok(ask) = SnapshotAsk { reader }.to_bytes() else {
            return done(unavailable());
        };
        asking(
            named,
            ask,
            At::SnapshotToSimulate {
                simulating,
                actor,
                wanted,
            },
        )
    }

    fn heard_snapshot_to_simulate(
        reply: Option<&[u8]>,
        mut simulating: Box<Simulating>,
        actor: String,
        wanted: Vec<String>,
    ) -> Turn {
        let snapshot = match reply.map(SnapshotReply::snapshot_bytes) {
            Some(Ok(Some(snapshot))) => snapshot,
            Some(Ok(None)) => {
                return done(simulating.not_your_move(
                    "a move as another person needs the app's policy to let you read every record the run reads, \
                     whole, and it does not",
                ));
            }
            Some(Err(_)) | None => return done(unavailable()),
        };
        simulating.snapshots.insert(actor, snapshot.to_vec());
        Self::ask_snapshot_to_simulate(simulating, wanted)
    }

    fn heard_proposal_to_read(reply: Option<PlatformReply>, proposal: u64, principal: Principal) -> Turn {
        let actors = match actors_named(reply) {
            Ok((actors, _)) => actors,
            Err(turn) => return turn,
        };
        let control = format!("{actors}{CONTROL_ACTOR}");
        Self::ask_control(
            &control,
            &ControlRequest::ProposalOf { proposal, principal },
            At::Proposal,
        )
    }

    fn heard_proposal(reply: Option<ControlReply>, head: Option<&HeadNamed>) -> Turn {
        done(match reply {
            Some(ControlReply::Admission { outcome, source }) => {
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
                fields.extend(source.map(|source| ("source", quoted(&source))));
                fields.extend(head_fields(head));
                answer(Status::Done, &fields)
            }
            Some(ControlReply::Refused { reason }) => of_control(&reason),
            Some(_) | None => unavailable(),
        })
    }

    fn heard_app_named(reply: Option<PlatformReply>, rest: &str) -> Turn {
        let fact = match found(reply) {
            Ok(fact) => fact,
            Err(turn) => return turn,
        };
        let Some(app) = text_of(&fact, field::APP) else {
            return done(unavailable());
        };
        let mut moved = answer(Status::Elsewhere, &[("app", quoted(&app))]);
        moved.headers.push((LOCATION.to_owned(), format!("/apps/{app}{rest}")));
        done(moved)
    }

    fn heard_move(ended: CallEnded<'_>, actor: &str, served: &MoveServed) -> Turn {
        let bundle = served.bundle.as_str();
        done(under_bundle(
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

enum Read {
    Write(Route),
    Job(Job),
    /// A delivery to an inbound route, which goes its own way from here (`hooks`).
    Hook {
        tenant: TenantId,
        app: AppId,
        path: String,
    },
}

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

fn path_after(rest: &str, request: &ApiRequest) -> String {
    let query = request.path.split_once('?').map(|(_, query)| query);
    let path = if rest.is_empty() {
        String::new()
    } else {
        format!("/{rest}")
    };
    query.map_or_else(|| path.clone(), |query| format!("{path}?{query}"))
}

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

fn unheard(reply: Option<ControlReply>) -> Turn {
    match reply {
        Some(ControlReply::Refused { reason }) => done(of_control(&reason)),
        Some(_) | None => done(unavailable()),
    }
}

fn applied(reply: Option<PlatformReply>) -> Result<(u64, BTreeMap<Name, Value>), Turn> {
    match reply {
        Some(PlatformReply::Applied { position, made, .. }) => Ok((position, made)),
        Some(PlatformReply::Refused { reason, .. }) => Err(done(of_platform(&reason))),
        Some(PlatformReply::Found { .. }) | None => Err(done(unavailable())),
    }
}

fn found(reply: Option<PlatformReply>) -> Result<BTreeMap<Name, Value>, Turn> {
    match reply {
        Some(PlatformReply::Found { fact, .. }) => Ok(fact),
        Some(PlatformReply::Refused { reason, .. }) => Err(done(of_platform(&reason))),
        Some(PlatformReply::Applied { .. }) | None => Err(done(unavailable())),
    }
}

fn deployed_pointer(reply: Option<ControlReply>) -> Result<(String, u64), Turn> {
    let Some((bundle, position)) = reply.as_ref().and_then(ControlReply::pointer_named) else {
        return Err(done(unavailable()));
    };
    if position == 0 {
        return Err(done(refused(Status::Refused, "no_bundle")));
    }
    Ok((bundle.to_owned(), position))
}

/// A move of a request to authorize that one of its own subjects refuses, as the move itself is refused (`Subjects`),
/// with its place among the request's moves named, unasked of its actor.
fn refused_by_subject(asked: &AskedOne, of: usize, code: &str) -> String {
    let refusal = object(&[("code", quoted(code)), ("move", of.to_string())]);
    let fields = [
        ("set", quoted(asked.set.as_str())),
        ("id", quoted(&asked.id)),
        ("action", quoted(asked.action.as_str())),
        ("allowed", "false".to_owned()),
        ("position", "null".to_owned()),
        ("refusal", String::from_utf8_lossy(&refusal).into_owned()),
    ];
    String::from_utf8_lossy(&object(&fields)).into_owned()
}

/// One move's answer to a request to authorize: allowed or refused at a position, with why, or unknown.
fn authorize_answer(asked: &AskedOne, answered: &AskedAnswer) -> String {
    let mut fields = vec![
        ("set", quoted(asked.set.as_str())),
        ("id", quoted(&asked.id)),
        ("action", quoted(asked.action.as_str())),
    ];
    let position_of = |position: Option<u64>| position.map_or_else(|| "null".to_owned(), |at| at.to_string());
    match answered {
        AskedAnswer::Allowed { position } => {
            fields.push(("allowed", "true".to_owned()));
            fields.push(("position", position_of(*position)));
        }
        AskedAnswer::Refused { reason, position } => {
            fields.push(("allowed", "false".to_owned()));
            fields.push(("position", position_of(*position)));
            let refusal = of_move(reason, None);
            fields.push(("refusal", String::from_utf8_lossy(&refusal.body).into_owned()));
        }
        AskedAnswer::Repeat(_) | AskedAnswer::NotARepeat => {
            fields.push(("unknown", "true".to_owned()));
        }
    }
    String::from_utf8_lossy(&object(&fields)).into_owned()
}

/// Target index actor for a list or events read of `set`: `<actors>index-<Set>` when the app supports per-record-type
/// index actors (Design A Release 1.5), or `<actors>index` when the app declares a record literally named `"index"`.
fn index_actor_for(actors: &str, held: &LoadedBundle, set: &Name) -> String {
    if app_supports_per_record_indexes(held.app()) {
        format!("{actors}{}", index_actor(set))
    } else {
        format!("{actors}{INDEX_ACTOR}")
    }
}

/// Associated data binding a sealed `$skiptoken` cursor to one `(tenant, app, record_set, order, principal)` so
/// cursors cannot be replayed across apps, record types, `$orderby` shapes, or callers (S-READ-02).
fn cursor_aad(actors: &str, set: &Name, order: &[(String, bool)], principal: &Principal) -> Option<Vec<u8>> {
    let mut aad = Vec::new();
    let put_bytes = |out: &mut Vec<u8>, bytes: &[u8]| {
        write_u64(u64::try_from(bytes.len()).unwrap_or(u64::MAX), out);
        out.extend_from_slice(bytes);
    };
    put_bytes(&mut aad, actors.as_bytes());
    put_bytes(&mut aad, set.as_str().as_bytes());
    write_u64(u64::try_from(order.len()).unwrap_or(u64::MAX), &mut aad);
    for (field, down) in order {
        put_bytes(&mut aad, field.as_bytes());
        aad.push(u8::from(*down));
    }
    let mut principal_bytes = Vec::new();
    principal.encode(&mut principal_bytes, DepthLeft::of(RECURSION)).ok()?;
    put_bytes(&mut aad, &principal_bytes);
    Some(aad)
}

/// Parses a single RFC 9110 `Range: bytes=...` header value (S-READ-08). Non-`bytes` units, multi-range headers,
/// duplicate `Range` headers, and syntactically invalid headers return `None` so the route ignores `Range` and serves
/// the full `200` representation per RFC 9110 section 14.1.2.
fn parse_range_header(request: &ApiRequest) -> Option<ByteRangeSpec> {
    let mut headers = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("range"));
    let (_, raw) = headers.next()?;
    if headers.next().is_some() {
        return None;
    }
    let trimmed = raw.trim();
    let prefix = "bytes=";
    if !trimmed.get(..prefix.len())?.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let spec = trimmed.get(prefix.len()..)?.trim();
    if spec.contains(',') {
        return None;
    }
    let (left, right) = spec.split_once('-')?;
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit());
    let parse_sat = |s: &str| s.parse::<u64>().unwrap_or(u64::MAX);
    match (left.is_empty(), right.is_empty()) {
        (true, false) if is_digits(right) => Some(ByteRangeSpec::Suffix {
            length: parse_sat(right),
        }),
        (false, true) if is_digits(left) => Some(ByteRangeSpec::From { start: parse_sat(left) }),
        (false, false) if is_digits(left) && is_digits(right) => {
            let (start, end) = (parse_sat(left), parse_sat(right));
            (start <= end).then_some(ByteRangeSpec::Closed { start, end })
        }
        _ => None,
    }
}

/// Reads an optional `If-Range` header for strong ETag matching (RFC 9110 section 13.1.5). Duplicate headers yield
/// `Some(empty)` which never matches any strong ETag, causing `Range` to be ignored cleanly.
fn parse_if_range_header(request: &ApiRequest) -> Option<String> {
    let mut headers = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("if-range"));
    let (_, raw) = headers.next()?;
    if headers.next().is_some() {
        return Some(String::new());
    }
    Some(raw.trim().to_owned())
}

/// Resolves a parsed single byte range against `total`, returning `Some((start, end_inclusive))` or `None` for
/// `416 Range Not Satisfiable`. Open-ended `bytes=start-` ranges are capped to [`PARTIAL_CONTENT_WINDOW`] per RFC 9110
/// section 14.2 so browser video probes never buffer an entire multi-megabyte blob in memory.
fn resolve_byte_range(spec: ByteRangeSpec, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let last = total.saturating_sub(1);
    match spec {
        ByteRangeSpec::Closed { start, end } => {
            if start > end || start >= total {
                return None;
            }
            Some((start, end.min(last)))
        }
        ByteRangeSpec::From { start } => {
            if start >= total {
                return None;
            }
            let window = PARTIAL_CONTENT_WINDOW.value().0;
            let capped_end = start.saturating_add(window.saturating_sub(1)).min(last);
            Some((start, capped_end))
        }
        ByteRangeSpec::Suffix { length } => {
            if length == 0 {
                return None;
            }
            Some((total.saturating_sub(length), last))
        }
    }
}
