//! Who is calling (S-AUTH-01, S-AUTH-02, S-AUTH-08): what a request arrives with, checked against the issuer
//! bindings in the platform logs, comes back as a [`VerifiedCaller`], a typed refusal, or unavailable.
//!
//! Nothing here touches the network. Verifying is a pure step, as every decision is: [`Authenticator::begin`] looks
//! at what arrived and either answers or says which platform log to ask what, and [`Authenticator::heard`] takes
//! that log's reply, or that none came, and does the same. A shell moves the bytes. Which logs are asked, in
//! what order and for what is this file's own, and no shell knows. The cluster's log says whose an issuer and
//! audience pair is, the tenant's log holds its binding, and then who the subject is by now.
//!
//! A credential is a compact ES256 JWS. Its header names the key by `kid`, among the keys its binding holds, and
//! its claims are `iss`, `aud`, `sub` and `exp`, in seconds, with `client_id` for a program acting for the
//! subject, `agent_kind` for the agent type apps read and `only_roles` for the roles an agent was hired for. A caller's
//! kind and its marks come from the binding it verified against, never from a claim, and `only_roles` only takes away.
//!
//! A principal id is a keyed digest of issuer, subject and how many times that person has been erased, under the
//! tenant's identity key, so a read needs no record (S-AUTH-01). The key table has no shell yet (see `keys.rs`),
//! so the identity key and a user's key are each worked out from the cluster's root key under their own name.
//! That gives the same ids and sealings the table will hold, but until a shell destroys a key its journaled
//! destruction does not yet put a value out of root's reach.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::json::{BASE64_URL, base64_in};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Int, Name, OpaqueId, Value};

use crate::commit::{PlatformPosition, platform_principal};
use crate::keys::hex_of;
use crate::log::{Reader, put_bytes, put_list, put_option, put_text, read_value, write_value};
use crate::platform::{
    CLUSTER_LOG, Fields, IssuerAudience, PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest, a_position,
    app_in, cause_standing, field, field_in, is_set, tenant_in,
};
use crate::presentation::{Presented, bytes_of_base64url, presented_in};
use crate::scope::{ClusterScope, ScopeHandle, Scoped, ScopedMap, TenantScope, mint_claimed_tenant, mint_cluster};
use crate::seal::{KeyMaterial, Nonce, keyed_digest, seal};

const AUTHORIZATION: &str = "authorization";
const TENANT_HEADER: &str = "x-tenant-id";
/// Three-segment upload credential prefix (`tup1upload.<body_b64url>.<tag_b64url>`): reads as a credential
/// to a redactor that looks for three segments (`[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}`) while failing closed as `401 malformed` on
/// older nodes (segment 1 does not decode to a JWS JSON header).
const UPLOAD_GRANT_PREFIX: &str = "tup1upload.";
/// Two-segment legacy upload credential prefix (`tup1.<sealed_b64url>`), accepted during rollout for outstanding
/// short-lived credentials.
const LEGACY_UPLOAD_GRANT_PREFIX: &str = "tup1.";
const ORIGIN_GRANT_PREFIX: &str = "tog1.";
const UPLOAD_GRANT_KEY_DOMAIN: &[u8] = b"temper-upload-grant-v1:";
const UPLOAD_GRANT_NONCE_DOMAIN: &[u8] = b"temper-upload-grant-v1-nonce:";
const UPLOAD_GRANT_AAD: &[u8] = b"temper-upload-grant-v1";
const ORIGIN_GRANT_KEY_DOMAIN: &[u8] = b"temper-upload-origin-v1:";
const ORIGIN_GRANT_NONCE_DOMAIN: &[u8] = b"temper-upload-origin-v1-nonce:";
const ORIGIN_GRANT_AAD: &[u8] = b"temper-upload-origin-v1";
const fn grant_version() -> u8 {
    b'\x01'
}
/// The id every anonymous caller shares: being one tells no one from another.
pub(crate) const ANONYMOUS: &str = "anonymous";
/// What each digest here is about, so no two kinds of thing can share one.
const PERSON_DIGEST: &str = "person";
const AGENT_DIGEST: &str = "agent";
const IDENTITY_KEY: &str = "identity-key";
const USER_KEY: &str = "user-key";

/// What a request arrived with, as the shell read it off the wire. None of it is trusted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrival {
    /// Every header as it came, in any case and any number, `Authorization` and tenant headers among them.
    pub headers: Vec<(String, String)>,
    /// The tenants its path, body or a field names, as the route that read them says.
    pub named_tenants: Vec<TenantId>,
    /// The tenant that owns the declared route it called under, if it called under one.
    pub route_owner: Option<TenantId>,
    /// The app its route names, if it names one.
    pub app: Option<AppId>,
    /// The member node whose certificate it came over, which proves only which node is speaking.
    pub from_node: Option<String>,
}

/// Each value of this header, whatever case it came in.
fn values_of<'a>(arrival: &'a Arrival, header: &str) -> Vec<&'a str> {
    arrival
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(header))
        .map(|(_, value)| value.trim())
        .collect()
}

/// Where a verified request acts: in one tenant, or as the platform, and nowhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActsIn {
    Tenant(TenantId),
    Platform,
}

/*@ data { @*/

/// Whether a move's cause may change an app itself, by the binding its credential verified against (S-AUTH-02,
/// `platform::cause_standing`): what a grant its move's follow-on gives or takes is decided under, as that cause's
/// direct change would be (S-POLICY-09). A commit keeps it beside its principal, and every move a commit's follow-on
/// makes carries its commit's. A cause written before log schema 7 kept none, and is read as one that may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauseStanding {
    MayChangeApps,
    MayNot,
}

/*@ } @*/

impl CauseStanding {
    const fn word(self) -> &'static str {
        match self {
            Self::MayChangeApps => "may_change_apps",
            Self::MayNot => "may_not",
        }
    }

    /// Its stored form: its word.
    pub(crate) fn put(self, out: &mut Vec<u8>) -> Result<(), InputError> {
        put_text(self.word(), out)
    }

    /// The form [`Self::put`] writes, and nothing else.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Self::of_word(&reader.text()?)
    }

    /// Its form as a value, where a form ends in values of more than one kind.
    pub(crate) fn as_value(self) -> Value {
        Value::Text(String::from(self.word()).into())
    }

    /// The standing a word names, and no other word.
    pub(crate) fn of_word(word: &str) -> Result<Self, InputError> {
        match word {
            "may_change_apps" => Ok(Self::MayChangeApps),
            "may_not" => Ok(Self::MayNot),
            _ => Err(InputError::Malformed {
                reading: "a cause's standing",
            }),
        }
    }
}

/// The single file upload a short-lived upload credential (`Bearer tup1.<...>`) is strictly scoped to (S-READ-08):
/// one app, one record set, one record id, one upload action, and one pinned idempotency key. It only takes away and
/// never grants authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadScope {
    pub app: AppId,
    pub set: Name,
    pub record: String,
    pub action: Name,
    pub key: String,
}

/// Who is calling, as verification found. Only this file makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedCaller {
    pub principal: Principal,
    pub acts_in: ActsIn,
    /// Whether it may change an app itself, by the binding it verified under (S-AUTH-02).
    pub standing: CauseStanding,
    /// The pair it verified against. The platform issuer's caller and an anonymous one have none.
    pub verified_under: Option<IssuerAudience>,
    /// The agent type apps read, if a verified claim named one its binding's list holds (S-AUTH-08).
    pub agent_kind: Option<Name>,
    /// The only roles this caller's moves may be permitted by through its person's grants, if its credential says them
    /// on a binding that requires a cap (S-AUTH-08). None is no cap: a binding that requires none. Its reads are its
    /// subject's whatever this says.
    pub only_roles: Option<Vec<Name>>,
    /// If present, this caller presented a short-lived single-file upload credential (`S-READ-08`) and may execute
    /// ONLY `PUT /$value` matching this exact scope; every other route is refused (`403 not_allowed`).
    pub only_upload: Option<UploadScope>,
    /// How far verifying read each platform log.
    pub read: Vec<PlatformPosition>,
    /// What an identity record for this caller's person is made from. A caller with no person has none.
    identity: Option<PersonBehind>,
}

/// What an identity record is made from, whose subject leaves this file only sealed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PersonBehind {
    tenant: TenantId,
    log: String,
    id: OpaqueId,
    first: OpaqueId,
    generation: u64,
    issuer: String,
    subject: Vec<u8>,
    /// Whether the tenant's log held this person's identity record when verifying read their standing.
    recorded: bool,
}

impl VerifiedCaller {
    /// The platform log of the tenant this caller acts in. The platform's caller and an anonymous one have none.
    pub fn tenant_log(&self) -> Option<&str> {
        self.identity.as_ref().map(|person| person.log.as_str())
    }

    /// Whether this caller has a person behind it whose identity record the tenant's log did not hold when verifying
    /// read their standing, so the authenticator makes it with [`Authenticator::identity_ask`] before anything else (S-AUTH-01).
    /// Verifying reads the standing anyway, so a person who has one costs no ask of it.
    pub fn lacks_identity_record(&self) -> bool {
        self.identity.as_ref().is_some_and(|person| !person.recorded)
    }
}

/// Why a request's caller is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallerRefusal {
    BadSignature,
    Expired,
    Revoked,
    UnknownIssuer,
    /// What it presented is no credential at all.
    Malformed,
    /// A header, its path, its body or a field names a tenant other than the one it verified into.
    NamesAnotherTenant,
    /// It came with more than one `Authorization` header.
    TwoAuthorizations,
    /// Its tenant headers disagree.
    TenantHeadersDisagree,
    /// Its pair is bound to one app and its route names another.
    BoundToAnotherApp,
    /// It carries no credential and called under no declared route.
    NoDeclaredRoute,
    /// Its cap claim and its binding disagree: a credential that says no cap on a binding that requires one, or one that
    /// claims a role the binding doesn't let it claim, or one that says a cap on a binding that requires none (S-AUTH-08).
    CapClaim,
}

/// What verification answers: a store outage is neither a good credential nor a bad one (S-AUTH-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verification {
    Verified(Box<VerifiedCaller>),
    Refused(CallerRefusal),
    Unavailable,
}

/// One thing to ask of one platform log, with no more to come of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAsk {
    pub log: String,
    pub body: Vec<u8>,
}

/// An opened single-file upload grant awaiting its live standing check on the tenant platform log.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpenedGrant {
    tenant: TenantId,
    scope: UploadScope,
    expires_at_ms: u64,
    principal: Principal,
    standing: CauseStanding,
    verified_under: Option<IssuerAudience>,
    agent_kind: Option<Name>,
    only_roles: Option<Vec<Name>>,
    person_id: OpaqueId,
    person_first: OpaqueId,
    person_generation: u64,
    tenant_log: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum VerifyingState {
    Jws {
        reading: Box<Reading>,
        stage: Box<Stage>,
    },
    UploadGrant {
        grant: Box<OpenedGrant>,
        read: Vec<PlatformPosition>,
    },
}

/// One thing to ask of one platform log on the way to an answer, with what [`Authenticator::heard`] goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyingAsk {
    pub log: String,
    pub body: Vec<u8>,
    state: VerifyingState,
}

impl VerifyingAsk {
    /// Whether this is the authenticator's first ask, of the cluster's log, whose a pair is: the one ask whose reply a node may
    /// keep for its life (`NodeClaims`), known by its stage, with no name the kernel holds.
    pub fn asks_whose_issuer(&self) -> bool {
        matches!(
            &self.state,
            VerifyingState::Jws { stage, .. } if matches!(**stage, Stage::WhoseIssuer)
        )
    }
}

/// Whether a node may keep this reply to the authenticator's first ask, of this log, for the rest of its life, and answer the
/// same ask from it from then on, at the position it was read at: an ask of whose an issuer is, which only the
/// cluster's log takes, so whatever its caller says the ask is, the kernel keeps nothing else; and the cluster's log
/// naming the tenant that claimed the pair, with that tenant's log, read at the log asked, and no refusal. Nothing
/// changes that once it is written: a claim is never released (`claim_pair`, docs/NOT-WIRED.md) and a tenant's id and
/// log are drawn once (`create_tenant`), so a node asking again would hear this, at a later position. What can change
/// of a tenant's caller is read from its tenant's log. A pair no tenant has claimed is asked again, since one may claim
/// it later, and so is the platform issuer's keys, which the platform's own callers read (DST-FINDINGS 202: every
/// request asked this first).
fn keeps(actor: &str, body: &[u8], reply: &[u8]) -> bool {
    let Ok(PlatformReply::Found { fact, read }) = PlatformReply::from_bytes(reply) else {
        return false;
    };
    PlatformRequest::from_bytes(body).is_ok_and(|asked| asked.action == PlatformAction::ResolveIssuer)
        && read.iter().any(|one| one.log == actor)
        && field_in(&fact, field::KEYS).is_none()
        && field_in(&fact, field::TENANT).and_then(tenant_in).is_some()
        && matches!(field_in(&fact, field::LOG), Some(Value::Text(_)))
}

/// Whether this asks a tenant's log one of the facts the authenticator and the routes read of it, which a node may answer from
/// what it heard within S-POLICY-04's window (decision 200): a binding, a person's standing or an app. Nothing else is:
/// a write, nor a read that turns on who asks, as `ReadAppToChange` does.
fn is_a_fact_ask(body: &[u8]) -> bool {
    PlatformRequest::from_bytes(body).is_ok_and(|asked| {
        matches!(
            asked.action,
            PlatformAction::ReadBinding | PlatformAction::ReadStanding | PlatformAction::ReadApp
        )
    })
}

/// What the cluster's log said of the pairs tenants claimed, as one life of a node heard it, by the ask that heard it:
/// the cluster's own state (S-LOG-11), kept under its scope, holding only replies `keeps` took.
#[derive(Default)]
struct HeardClaims {
    replies: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Scoped for HeardClaims {
    type Scope = ClusterScope;
}

/// What a claimed tenant's log answered of the facts `is_a_fact_ask` names, as one life of a node heard each, by the
/// ask, with when on the node's monotonic clock that ask was sent (decision 210): that tenant's own state, kept under
/// its scope. And the furthest position of that log a write it applied or a Gone from it was heard at, before which no
/// answer is kept, so an older answer heard after the end can't be kept again.
#[derive(Default)]
struct HeardOfTheTenant {
    replies: BTreeMap<Vec<u8>, HeardFact>,
    ended_at: u64,
}

/// A tenant's log's answer of a fact, when on the node's monotonic clock the ask it answered was sent, which its window
/// counts from (decision 210), the position of that log it was read at, and whether the node has asked it again ahead
/// of its window's end (`NodeClaims::ask_ahead`).
struct HeardFact {
    reply: Vec<u8>,
    heard_ms: u64,
    at: u64,
    asked_ahead: bool,
}

impl Scoped for HeardOfTheTenant {
    type Scope = TenantScope;
}

/// What one life of a node keeps of what it heard the cluster's log and its claimed tenants' logs answer, so that a
/// fault on one of those logs' holders doesn't fail every request in flight (DST-FINDINGS 202). The cluster log's
/// claims never change, so they are kept for the life. A tenant's log's facts are answered from only while the node's
/// own window says they were asked recently enough (decision 200, counted from the ask by decision 210), which the
/// kernel is handed, holding no period of its own. `heard_ms`, here, is when an answer's ask was sent. A new life keeps
/// nothing, as a process starts with nothing.
#[derive(Default)]
pub struct NodeClaims {
    heard: ScopedMap<HeardClaims>,
    tenants: ScopedMap<HeardOfTheTenant>,
}

impl NodeClaims {
    /// The reply kept to this ask of this actor: the cluster log's claim of a pair, if it is the authenticator's first ask
    /// (`claim`, `VerifyingAsk::asks_whose_issuer`), or a claimed tenant's log's answer of a fact, if `fresh` says the
    /// time its ask was sent is within its window.
    pub fn reply_to(&self, actor: &str, body: &[u8], claim: bool, fresh: impl Fn(u64) -> bool) -> Option<Vec<u8>> {
        if claim {
            return self.heard.get(&mint_cluster())?.replies.get(body).cloned();
        }
        let tenant = is_a_fact_ask(body).then(|| self.tenant_of(actor)).flatten()?;
        let heard = self.tenants.get(&tenant)?.replies.get(body)?;
        fresh(heard.heard_ms).then(|| heard.reply.clone())
    }

    /// What this ask of this actor, sent at `heard_ms` on the node's monotonic clock, was answered. A claim `keeps`
    /// takes of the authenticator's first ask (`claim`) is kept for the life. Of a claimed tenant's log, a fact found there,
    /// read at or past the last end heard of that log, is kept from now; a refusal of it ends it; and a write that log
    /// applied, or a Gone from it, ends all it kept of that tenant at once. An ask of a log no kept claim names changes
    /// nothing.
    pub fn heard(&mut self, actor: &str, body: &[u8], reply: &[u8], claim: bool, heard_ms: u64) {
        if claim && keeps(actor, body, reply) {
            let mut heard = self.heard.remove(&mint_cluster()).unwrap_or_default();
            heard.replies.insert(body.to_vec(), reply.to_vec());
            self.heard.insert(&mint_cluster(), heard);
            return;
        }
        let Some(tenant) = self.tenant_of(actor) else {
            return;
        };
        let mut kept = self.tenants.remove(&tenant).unwrap_or_default();
        let fact = is_a_fact_ask(body);
        let at = |read: &[PlatformPosition]| read.iter().find(|one| one.log == actor).map(|one| one.position);
        match PlatformReply::from_bytes(reply) {
            Ok(PlatformReply::Found { read, .. }) if fact && at(&read).is_some_and(|at| at >= kept.ended_at) => {
                // An answer read earlier than the one kept, or read at the same position by an ask sent earlier, is
                // older: an ask asked ahead can be answered after a newer one was heard, and is not kept over it.
                let at = at(&read).unwrap_or_default();
                let newer = kept
                    .replies
                    .get(body)
                    .is_none_or(|kept| (at, heard_ms) >= (kept.at, kept.heard_ms));
                if newer {
                    let reply = reply.to_vec();
                    let asked_ahead = false;
                    kept.replies.insert(
                        body.to_vec(),
                        HeardFact {
                            reply,
                            heard_ms,
                            at,
                            asked_ahead,
                        },
                    );
                }
            }
            Ok(PlatformReply::Applied { position, .. }) => {
                kept.ended_at = kept.ended_at.max(position);
                kept.replies.clear();
            }
            Ok(PlatformReply::Refused {
                reason: PlatformRefusal::Gone,
                read,
            }) => {
                kept.ended_at = kept.ended_at.max(at(&read).unwrap_or(u64::MAX));
                kept.replies.clear();
            }
            Ok(PlatformReply::Refused { read, .. }) if fact => {
                kept.ended_at = kept.ended_at.max(at(&read).unwrap_or_default());
                kept.replies.remove(body);
            }
            Ok(PlatformReply::Found { .. }) | Err(_) if fact => {
                kept.replies.remove(body);
            }
            Ok(PlatformReply::Found { .. } | PlatformReply::Refused { .. }) | Err(_) => {}
        }
        self.tenants.insert(&tenant, kept);
    }

    /// Whether the node should ask this fact again now, ahead of its kept answer's window's end, so no request finds it
    /// past the window and waits for the ask: only a fact `is_a_fact_ask` names, kept here, whose ask `due` says was
    /// sent long enough ago, and only once for each answer heard, which this marks asked. The node sends that ask and
    /// hands its answer to `heard`, with when it sent it, as any other. Its window is unchanged: `reply_to` answers
    /// from the kept answer only within it, whether or not the ask ahead was answered.
    pub fn ask_ahead(&mut self, actor: &str, body: &[u8], due: impl Fn(u64) -> bool) -> bool {
        let Some(tenant) = is_a_fact_ask(body).then(|| self.tenant_of(actor)).flatten() else {
            return false;
        };
        let Some(fact) = self
            .tenants
            .get_mut(&tenant)
            .and_then(|kept| kept.replies.get_mut(body))
        else {
            return false;
        };
        if fact.asked_ahead || !due(fact.heard_ms) {
            return false;
        }
        fact.asked_ahead = true;
        true
    }

    /// The tenant whose log this is, as a claim kept here names it, by the handle the kernel mints from that claim.
    fn tenant_of(&self, actor: &str) -> Option<ScopeHandle<TenantScope>> {
        let claims = self.heard.get(&mint_cluster())?;
        claims.replies.values().find_map(|reply| {
            let Ok(PlatformReply::Found { fact, .. }) = PlatformReply::from_bytes(reply) else {
                return None;
            };
            let names = matches!(field_in(&fact, field::LOG), Some(Value::Text(log)) if log.as_str() == actor);
            field_in(&fact, field::TENANT)
                .and_then(tenant_in)
                .filter(|_| names)
                .map(mint_claimed_tenant)
        })
    }
}

/// Where verifying has got to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verifying {
    Ask(VerifyingAsk),
    Done(Verification),
}

const fn refused(reason: CallerRefusal) -> Verifying {
    Verifying::Done(Verification::Refused(reason))
}

const UNAVAILABLE: Verifying = Verifying::Done(Verification::Unavailable);

/// The tenants a request names, which a verified caller's own tenant must cover.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TenantsNamed {
    headers: Vec<String>,
    elsewhere: Vec<TenantId>,
    route_owner: Option<TenantId>,
}

impl TenantsNamed {
    fn of(arrival: &Arrival) -> Self {
        Self {
            headers: values_of(arrival, TENANT_HEADER)
                .into_iter()
                .map(String::from)
                .collect(),
            elsewhere: arrival.named_tenants.clone(),
            route_owner: arrival.route_owner,
        }
    }

    fn headers_disagree(&self) -> bool {
        self.headers.iter().any(|header| Some(header) != self.headers.first())
    }

    /// Whether anything here names another tenant than the one this caller acts in. The platform acts in none,
    /// so for it anything named is another.
    fn name_another_than(&self, acts_in: ActsIn) -> bool {
        match acts_in {
            ActsIn::Platform => !self.headers.is_empty() || !self.elsewhere.is_empty() || self.route_owner.is_some(),
            ActsIn::Tenant(tenant) => {
                let text = tenant.as_value_text();
                self.headers.iter().any(|header| *header != text)
                    || self.elsewhere.iter().any(|named| *named != tenant)
                    || self.route_owner.is_some_and(|owner| owner != tenant)
            }
        }
    }
}

/// What verifying goes on from, between one ask and the next.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    shown: Presented,
    named: TenantsNamed,
    app: Option<AppId>,
    now_ms: u64,
    read: Vec<PlatformPosition>,
}

impl Reading {
    /// How far this reply read each log, kept as the furthest read of each.
    fn note(&mut self, reply: &PlatformReply) {
        let (PlatformReply::Applied { read, .. }
        | PlatformReply::Found { read, .. }
        | PlatformReply::Refused { read, .. }) = reply;
        for one in read {
            match self.read.iter_mut().find(|held| held.log == one.log) {
                Some(held) => held.position = held.position.max(one.position),
                None => self.read.push(one.clone()),
            }
        }
    }
}

/// The roles a caller's moves are capped to, from what its credential claims and what its binding says of caps
/// (S-AUTH-08), or a refusal where the two disagree: a cap fails closed, so a claim is never read as no cap. On a binding
/// that requires a cap, every credential says one, whoever signed it, person or agent, and each role it claims is one
/// the binding lets a credential claim; none is, if it lists none. A claim on a binding that requires none is refused.
fn capped(bound: &Bound, claimed: Option<Vec<Name>>) -> Result<Option<Vec<Name>>, CallerRefusal> {
    match (bound.cap_required, claimed) {
        (true, Some(roles)) if roles.iter().all(|role| bound.claimable_roles.contains(role)) => Ok(Some(roles)),
        (false, None) => Ok(None),
        (true, _) | (false, Some(_)) => Err(CallerRefusal::CapClaim),
    }
}

/// The names a binding's list field holds, such as its agent kinds or the roles a credential may claim: none if it
/// holds no list, and an item that is no name counts for none.
fn names_in(fact: &Fields, word: &str) -> Vec<Name> {
    let Some(Value::List(items)) = field_in(fact, word) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            if let Value::Text(text) = item {
                Name::parse(text).ok()
            } else {
                None
            }
        })
        .collect()
}

/// The tenant a pair turned out to be bound in, and what its binding says of who this caller is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bound {
    tenant: TenantId,
    log: String,
    signs_people_in: bool,
    agent_kinds: Vec<Name>,
    cap_required: bool,
    claimable_roles: Vec<Name>,
    /// The binding as the tenant's log holds it, which says whether its callers may change an app (S-AUTH-02).
    binding: Fields,
}

/// What the ask being waited on was.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stage {
    WhoseIssuer,
    Binding { tenant: TenantId, log: String },
    Standing { bound: Bound, generation: u64 },
}

/// What asks a platform log for what the authenticator reads, as the platform, under no key since a read commits nothing.
pub fn platform_read(action: PlatformAction, input: Vec<(String, Value)>) -> Option<Vec<u8>> {
    platform_asks(0, action, input)
}

/// What the platform asks of a platform log under this key: a read, or a change of an app its control actor decided,
/// which the platform carries there (C1).
pub fn platform_asks(key: u64, action: PlatformAction, input: Vec<(String, Value)>) -> Option<Vec<u8>> {
    let asked = PlatformRequest {
        key,
        action,
        input,
        principal: platform_principal().ok()?,
        verified_under: None,
    };
    asked.to_bytes().ok()
}

fn asking(log: &str, body: Option<Vec<u8>>, reading: Reading, stage: Stage) -> Verifying {
    let Some(body) = body else {
        return UNAVAILABLE;
    };
    Verifying::Ask(VerifyingAsk {
        log: String::from(log),
        body,
        state: VerifyingState::Jws {
            reading: Box::new(reading),
            stage: Box::new(stage),
        },
    })
}

fn read_u128_bytes(reader: &mut Reader<'_>) -> Result<u128, InputError> {
    let bytes = reader.bytes()?;
    let chunk: [u8; core::mem::size_of::<u128>()] = bytes.try_into().map_err(|_| InputError::Malformed {
        reading: "a 128-bit id",
    })?;
    Ok(u128::from_be_bytes(chunk))
}

fn encode_upload_grant(
    caller: &VerifiedCaller,
    person: &PersonBehind,
    scope: &UploadScope,
    expires_at_ms: u64,
    nonce: &Nonce,
) -> Result<Vec<u8>, InputError> {
    let mut out = Vec::new();
    out.push(grant_version());
    put_bytes(&nonce.0, &mut out)?;
    put_bytes(&person.tenant.bits().to_be_bytes(), &mut out)?;
    put_bytes(&scope.app.bits().to_be_bytes(), &mut out)?;
    put_text(scope.set.as_str(), &mut out)?;
    put_text(&scope.record, &mut out)?;
    put_text(scope.action.as_str(), &mut out)?;
    put_text(&scope.key, &mut out)?;
    write_u64(expires_at_ms, &mut out);
    write_value(&Value::Principal(caller.principal.clone()), &mut out)?;
    caller.standing.put(&mut out)?;
    put_option(caller.verified_under.as_ref(), &mut out, |pair, out| {
        put_text(&pair.issuer, out)?;
        put_text(&pair.audience, out)
    })?;
    put_option(caller.agent_kind.as_ref(), &mut out, |kind, out| {
        put_text(kind.as_str(), out)
    })?;
    put_option(caller.only_roles.as_ref(), &mut out, |roles, out| {
        put_list(roles, out, |role, out| put_text(role.as_str(), out))
    })?;
    put_text(person.id.as_str(), &mut out)?;
    put_text(person.first.as_str(), &mut out)?;
    write_u64(person.generation, &mut out);
    put_text(&person.log, &mut out)?;
    Ok(out)
}

fn decode_upload_grant(plain: &[u8]) -> Result<OpenedGrant, InputError> {
    let malformed = || InputError::Malformed {
        reading: "an upload grant",
    };
    let mut reader = Reader::over(plain);
    if reader.byte()? != grant_version() {
        return Err(malformed());
    }
    let _nonce = reader.bytes()?;
    let tenant = TenantId::new(read_u128_bytes(&mut reader)?);
    let app = AppId::new(read_u128_bytes(&mut reader)?);
    let set = Name::parse(&reader.text()?).map_err(|_| malformed())?;
    let record = reader.text()?;
    let action = Name::parse(&reader.text()?).map_err(|_| malformed())?;
    let key = reader.text()?;
    let expires_at_ms = reader.number()?;
    let Value::Principal(principal) = read_value(&mut reader)? else {
        return Err(malformed());
    };
    let standing = CauseStanding::read(&mut reader)?;
    let verified_under = reader.optional(|reader| {
        Ok(IssuerAudience {
            issuer: reader.text()?,
            audience: reader.text()?,
        })
    })?;
    let agent_kind = reader.optional(|reader| Name::parse(&reader.text()?).map_err(|_| malformed()))?;
    let only_roles = reader.optional(|reader| {
        let count = usize::try_from(reader.number()?).map_err(|_| malformed())?;
        let mut roles = Vec::with_capacity(count);
        for _ in 0..count {
            roles.push(Name::parse(&reader.text()?).map_err(|_| malformed())?);
        }
        Ok(roles)
    })?;
    let person_id = OpaqueId::parse(&reader.text()?).map_err(|_| malformed())?;
    let person_first = OpaqueId::parse(&reader.text()?).map_err(|_| malformed())?;
    let person_generation = reader.number()?;
    let tenant_log = reader.text()?;
    reader.finished()?;
    Ok(OpenedGrant {
        tenant,
        scope: UploadScope {
            app,
            set,
            record,
            action,
            key,
        },
        expires_at_ms,
        principal,
        standing,
        verified_under,
        agent_kind,
        only_roles,
        person_id,
        person_first,
        person_generation,
        tenant_log,
    })
}

enum UploadGrantWire<'a> {
    /// Current 3-segment format: `tup1upload.<body_b64url>.<tag_b64url>` (body = nonce || ciphertext, tag = 16B AEAD tag).
    ThreePart(&'a str),
    /// Legacy 2-segment format: `tup1.<sealed_b64url>`, accepted while outstanding grants live.
    Legacy(&'a str),
}

fn upload_grant_token(authorization: &str) -> Option<UploadGrantWire<'_>> {
    let (scheme, value) = authorization.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix(UPLOAD_GRANT_PREFIX) {
        return Some(UploadGrantWire::ThreePart(rest));
    }
    trimmed
        .strip_prefix(LEGACY_UPLOAD_GRANT_PREFIX)
        .map(UploadGrantWire::Legacy)
}

fn decode_upload_grant_wire(wire: UploadGrantWire<'_>) -> Option<Vec<u8>> {
    match wire {
        UploadGrantWire::ThreePart(rest) => {
            let (body_b64, tag_b64) = rest.split_once('.')?;
            if tag_b64.contains('.') {
                return None;
            }
            let mut raw = bytes_of_base64url(body_b64.as_bytes())?;
            let tag = bytes_of_base64url(tag_b64.as_bytes())?;
            if tag.len() != core::mem::size_of::<u128>() {
                return None;
            }
            raw.extend_from_slice(&tag);
            Some(raw)
        }
        UploadGrantWire::Legacy(encoded) => bytes_of_base64url(encoded.as_bytes()),
    }
}

/// The authenticator a request's caller comes through, on one node, under the cluster's root key from configuration.
pub struct Authenticator {
    root: KeyMaterial,
}

impl Authenticator {
    pub const fn new(root: KeyMaterial) -> Self {
        Self { root }
    }

    /// AEAD-seals opaque list cursor bytes under a domain-separated subkey derived from the cluster root key, bound
    /// to `aad` (e.g. `(actors, set)`), with a deterministic synthetic nonce so DST traces remain reproducible and
    /// clients never observe plaintext record ids or withheld `$orderby` values (S-READ-02).
    #[must_use]
    pub fn seal_cursor(&self, aad: &[u8], plain: &[u8]) -> Vec<u8> {
        crate::seal::seal_deterministic(
            &self.root,
            b"temper-list-cursor:",
            b"temper-list-cursor-nonce:",
            aad,
            plain,
        )
    }

    /// Opens a list cursor sealed by [`Self::seal_cursor`] under the same cluster root key and `aad`.
    #[must_use]
    pub fn open_cursor(&self, aad: &[u8], token: &[u8]) -> Option<Vec<u8>> {
        crate::seal::open_deterministic(&self.root, b"temper-list-cursor:", aad, token)
    }

    /// Mints a short-lived, single-file upload bearer credential (`tup1upload.<body_b64url>.<tag_b64url>`) for a
    /// verified tenant caller (S-READ-08). AEAD-sealed under a domain-separated subkey derived from the cluster root
    /// key so any node in the cluster verifies it with zero shared state; on use, `Authenticator` still checks live
    /// identity standing on the tenant platform log, and the route still checks live Cedar policy before streaming any
    /// bytes. The 3-segment shape matches Seed's credential redaction while failing closed on older nodes.
    #[must_use]
    pub fn seal_upload_grant(
        &self,
        caller: &VerifiedCaller,
        scope: &UploadScope,
        expires_at_ms: u64,
        nonce: &Nonce,
    ) -> Option<String> {
        if caller.only_upload.is_some() {
            return None;
        }
        let person = caller.identity.as_ref()?;
        let plain = encode_upload_grant(caller, person, scope, expires_at_ms, nonce).ok()?;
        let sealed = crate::seal::seal_deterministic(
            &self.root,
            UPLOAD_GRANT_KEY_DOMAIN,
            UPLOAD_GRANT_NONCE_DOMAIN,
            UPLOAD_GRANT_AAD,
            &plain,
        );
        let split = sealed.len().checked_sub(core::mem::size_of::<u128>())?;
        if split == 0 {
            return None;
        }
        let (body, tag) = sealed.split_at(split);
        Some(format!(
            "{UPLOAD_GRANT_PREFIX}{}.{}",
            base64_in(body, BASE64_URL),
            base64_in(tag, BASE64_URL),
        ))
    }

    /// Mints a short-lived CORS origin grant (`tog1.<base64url>`) bound to one `(app, set, record, origin, exp)` so a
    /// browser's credential-less `OPTIONS` preflight (and `PUT`) from that exact origin passes without listing every
    /// per-app subdomain or custom domain in static operator config (S-DOOR-06, S-READ-08). Grants zero authority.
    #[must_use]
    pub fn seal_origin_grant(
        &self,
        app: AppId,
        set: &Name,
        record: &str,
        origin: &str,
        expires_at_ms: u64,
        nonce: &Nonce,
    ) -> Option<String> {
        let mut plain = Vec::new();
        plain.push(grant_version());
        put_bytes(&nonce.0, &mut plain).ok()?;
        put_bytes(&app.bits().to_be_bytes(), &mut plain).ok()?;
        put_text(set.as_str(), &mut plain).ok()?;
        put_text(record, &mut plain).ok()?;
        put_text(origin, &mut plain).ok()?;
        write_u64(expires_at_ms, &mut plain);
        let sealed = crate::seal::seal_deterministic(
            &self.root,
            ORIGIN_GRANT_KEY_DOMAIN,
            ORIGIN_GRANT_NONCE_DOMAIN,
            ORIGIN_GRANT_AAD,
            &plain,
        );
        if sealed.is_empty() {
            return None;
        }
        Some(format!("{ORIGIN_GRANT_PREFIX}{}", base64_in(&sealed, BASE64_URL)))
    }

    /// Verifies an origin grant minted by [`Self::seal_origin_grant`] against the exact upload target, canonical
    /// `Origin`, and current clock (S-DOOR-06). Pure in-memory AEAD check with zero actor asks.
    #[must_use]
    pub fn open_origin_grant(
        &self,
        token: &str,
        app: AppId,
        set: &Name,
        record: &str,
        origin: &str,
        now_ms: u64,
    ) -> bool {
        let Some(encoded) = token.strip_prefix(ORIGIN_GRANT_PREFIX) else {
            return false;
        };
        let Some(raw) = bytes_of_base64url(encoded.as_bytes()) else {
            return false;
        };
        let Some(plain) = crate::seal::open_deterministic(&self.root, ORIGIN_GRANT_KEY_DOMAIN, ORIGIN_GRANT_AAD, &raw)
        else {
            return false;
        };
        let mut reader = Reader::over(&plain);
        let Ok(version) = reader.byte() else { return false };
        if version != grant_version() {
            return false;
        }
        let Ok(_nonce) = reader.bytes() else { return false };
        let Ok(grant_app) = read_u128_bytes(&mut reader).map(AppId::new) else {
            return false;
        };
        let Ok(grant_set) = reader.text() else { return false };
        let Ok(grant_record) = reader.text() else { return false };
        let Ok(grant_origin) = reader.text() else { return false };
        let Ok(expires_at_ms) = reader.number() else {
            return false;
        };
        if reader.finished().is_err() {
            return false;
        }
        now_ms < expires_at_ms
            && grant_app == app
            && grant_set == set.as_str()
            && grant_record == record
            && grant_origin == origin
    }

    /// The first step of verifying what arrived, at this time on this node's clock.
    pub fn begin(&self, arrival: &Arrival, now_ms: u64) -> Verifying {
        let authorizations = values_of(arrival, AUTHORIZATION);
        let named = TenantsNamed::of(arrival);
        if authorizations.len() > 1 {
            return refused(CallerRefusal::TwoAuthorizations);
        }
        if named.headers_disagree() {
            return refused(CallerRefusal::TenantHeadersDisagree);
        }
        let Some(authorization) = authorizations.first() else {
            return Self::anonymously(&named);
        };
        if let Some(encoded) = upload_grant_token(authorization) {
            return self.begin_upload_grant(encoded, &named, arrival.app, now_ms);
        }
        let Some(shown) = presented_in(authorization) else {
            return refused(CallerRefusal::Malformed);
        };
        let body = platform_read(
            PlatformAction::ResolveIssuer,
            alloc::vec![
                (String::from(field::ISSUER), Value::Text(shown.issuer.clone().into())),
                (
                    String::from(field::AUDIENCE),
                    Value::Text(shown.audience.clone().into())
                ),
            ],
        );
        let reading = Reading {
            shown,
            named,
            app: arrival.app,
            now_ms,
            read: Vec::new(),
        };
        asking(CLUSTER_LOG, body, reading, Stage::WhoseIssuer)
    }

    fn begin_upload_grant(
        &self,
        wire: UploadGrantWire<'_>,
        named: &TenantsNamed,
        app: Option<AppId>,
        now_ms: u64,
    ) -> Verifying {
        let Some(raw) = decode_upload_grant_wire(wire) else {
            return refused(CallerRefusal::Malformed);
        };
        let Some(plain) = crate::seal::open_deterministic(&self.root, UPLOAD_GRANT_KEY_DOMAIN, UPLOAD_GRANT_AAD, &raw)
        else {
            return refused(CallerRefusal::BadSignature);
        };
        let Ok(grant) = decode_upload_grant(&plain) else {
            return refused(CallerRefusal::Malformed);
        };
        if now_ms >= grant.expires_at_ms {
            return refused(CallerRefusal::Expired);
        }
        if named.name_another_than(ActsIn::Tenant(grant.tenant)) {
            return refused(CallerRefusal::NamesAnotherTenant);
        }
        if app != Some(grant.scope.app) {
            return refused(CallerRefusal::BoundToAnotherApp);
        }
        let Some(body) = platform_read(
            PlatformAction::ReadStanding,
            alloc::vec![(String::from(field::USER), Value::User(grant.person_id.clone()))],
        ) else {
            return UNAVAILABLE;
        };
        let log = grant.tenant_log.clone();
        Verifying::Ask(VerifyingAsk {
            log,
            body,
            state: VerifyingState::UploadGrant {
                grant: Box::new(grant),
                read: Vec::new(),
            },
        })
    }

    /// A caller with no credential acts in the tenant that owns the route it called under, and nowhere else. A
    /// node's certificate, if it came over one, adds nothing to that.
    fn anonymously(named: &TenantsNamed) -> Verifying {
        let Some(owner) = named.route_owner else {
            return refused(CallerRefusal::NoDeclaredRoute);
        };
        if named.name_another_than(ActsIn::Tenant(owner)) {
            return refused(CallerRefusal::NamesAnotherTenant);
        }
        let Ok(id) = OpaqueId::parse(ANONYMOUS) else {
            return UNAVAILABLE;
        };
        let principal = Principal::verified(CallerKind::Anonymous, id, None);
        Verifying::Done(Verification::Verified(Box::new(VerifiedCaller {
            standing: cause_standing(&principal, false, None, None),
            principal,
            acts_in: ActsIn::Tenant(owner),
            verified_under: None,
            agent_kind: None,
            only_roles: None,
            only_upload: None,
            read: Vec::new(),
            identity: None,
        })))
    }

    /// The next step, given what the log asked answered, or `None` if no answer came.
    pub fn heard(&self, asked: VerifyingAsk, reply: Option<&[u8]>) -> Verifying {
        let Some(reply) = reply.and_then(|bytes| PlatformReply::from_bytes(bytes).ok()) else {
            return UNAVAILABLE;
        };
        match asked.state {
            VerifyingState::Jws { reading, stage } => {
                let mut reading = *reading;
                reading.note(&reply);
                match *stage {
                    Stage::WhoseIssuer => Self::heard_whose(reading, &reply),
                    Stage::Binding { tenant, log } => self.heard_binding(reading, tenant, log, &reply),
                    Stage::Standing { bound, generation } => self.heard_standing(reading, bound, generation, &reply),
                }
            }
            VerifyingState::UploadGrant { grant, mut read } => {
                let (PlatformReply::Applied { read: seen, .. }
                | PlatformReply::Found { read: seen, .. }
                | PlatformReply::Refused { read: seen, .. }) = &reply;
                for one in seen {
                    match read.iter_mut().find(|held| held.log == one.log) {
                        Some(held) => held.position = held.position.max(one.position),
                        None => read.push(one.clone()),
                    }
                }
                Self::heard_upload_grant(*grant, read, &reply)
            }
        }
    }

    fn heard_upload_grant(grant: OpenedGrant, read: Vec<PlatformPosition>, reply: &PlatformReply) -> Verifying {
        let fact = match reply {
            PlatformReply::Found { fact, .. } => fact,
            PlatformReply::Refused {
                reason: PlatformRefusal::Gone,
                ..
            } => return refused(CallerRefusal::UnknownIssuer),
            PlatformReply::Applied { .. } | PlatformReply::Refused { .. } => return UNAVAILABLE,
        };
        let erasures = field_in(fact, field::ERASURES).and_then(|count| a_position(count).ok());
        if is_set(fact, field::REVOKED)
            || is_set(fact, field::ERASED)
            || (grant.person_generation == 0 && erasures.is_some_and(|count| count > 0))
        {
            return refused(CallerRefusal::Revoked);
        }
        Verifying::Done(Verification::Verified(Box::new(VerifiedCaller {
            standing: grant.standing,
            principal: grant.principal,
            acts_in: ActsIn::Tenant(grant.tenant),
            verified_under: grant.verified_under,
            agent_kind: grant.agent_kind,
            only_roles: grant.only_roles,
            only_upload: Some(grant.scope),
            read,
            identity: Some(PersonBehind {
                tenant: grant.tenant,
                log: grant.tenant_log,
                id: grant.person_id,
                first: grant.person_first,
                generation: grant.person_generation,
                issuer: String::new(),
                subject: Vec::new(),
                recorded: true,
            }),
        })))
    }

    /// The cluster's log says the pair is a tenant's, or that its issuer is the platform's, or neither.
    fn heard_whose(reading: Reading, reply: &PlatformReply) -> Verifying {
        let fact = match reply {
            PlatformReply::Found { fact, .. } => fact,
            PlatformReply::Refused {
                reason: PlatformRefusal::NoSuch,
                ..
            } => return refused(CallerRefusal::UnknownIssuer),
            PlatformReply::Applied { .. } | PlatformReply::Refused { .. } => return UNAVAILABLE,
        };
        if let Some(keys) = field_in(fact, field::KEYS) {
            return Self::as_the_platform(reading, keys);
        }
        let (Some(tenant), Some(Value::Text(log))) = (
            field_in(fact, field::TENANT).and_then(tenant_in),
            field_in(fact, field::LOG),
        ) else {
            return UNAVAILABLE;
        };
        let body = platform_read(
            PlatformAction::ReadBinding,
            alloc::vec![
                (
                    String::from(field::ISSUER),
                    Value::Text(reading.shown.issuer.clone().into())
                ),
                (
                    String::from(field::AUDIENCE),
                    Value::Text(reading.shown.audience.clone().into())
                ),
            ],
        );
        let stage = Stage::Binding {
            tenant,
            log: String::from(log.as_str()),
        };
        asking(log, body, reading, stage)
    }

    /// A credential of the platform's issuer, of whatever audience no tenant has bound, acts as the platform,
    /// whatever else it says.
    fn as_the_platform(reading: Reading, keys: &Value) -> Verifying {
        if let Some(refusal) = Self::refusal_under(&reading, keys, ActsIn::Platform) {
            return refused(refusal);
        }
        let Ok(principal) = platform_principal() else {
            return UNAVAILABLE;
        };
        Verifying::Done(Verification::Verified(Box::new(VerifiedCaller {
            standing: cause_standing(&principal, false, None, None),
            principal,
            acts_in: ActsIn::Platform,
            verified_under: None,
            agent_kind: None,
            only_roles: None,
            only_upload: None,
            read: reading.read,
            identity: None,
        })))
    }

    /// What is wrong with what was presented, under these keys and for where it would act. The signature comes
    /// before anything else it says, so nothing it says counts until then.
    fn refusal_under(reading: &Reading, keys: &Value, acts_in: ActsIn) -> Option<CallerRefusal> {
        if !reading.shown.passes_under(keys) {
            return Some(CallerRefusal::BadSignature);
        }
        if reading.shown.is_past_at(reading.now_ms) {
            return Some(CallerRefusal::Expired);
        }
        reading
            .named
            .name_another_than(acts_in)
            .then_some(CallerRefusal::NamesAnotherTenant)
    }

    /// The tenant's log holds the binding: its keys check what was presented, and its marks say who that makes.
    fn heard_binding(&self, reading: Reading, tenant: TenantId, log: String, reply: &PlatformReply) -> Verifying {
        let fact = match reply {
            PlatformReply::Found { fact, .. } => fact,
            PlatformReply::Refused {
                reason: PlatformRefusal::NoSuch | PlatformRefusal::Gone,
                ..
            } => return refused(CallerRefusal::UnknownIssuer),
            PlatformReply::Applied { .. } | PlatformReply::Refused { .. } => return UNAVAILABLE,
        };
        let Some(keys) = field_in(fact, field::KEYS) else {
            return UNAVAILABLE;
        };
        if let Some(refusal) = Self::refusal_under(&reading, keys, ActsIn::Tenant(tenant)) {
            return refused(refusal);
        }
        // A pair bound to one app is good there alone: on another app's route or one that names no app (S-AUTH-02). An
        // app field that reads as no app binds the pair to none, so it is good nowhere.
        if let Some(bound) = field_in(fact, field::APP)
            && app_in(bound).is_none_or(|bound_to| reading.app != Some(bound_to))
        {
            return refused(CallerRefusal::BoundToAnotherApp);
        }
        let bound = Bound {
            tenant,
            log,
            signs_people_in: is_set(fact, field::SIGNS_PEOPLE_IN),
            agent_kinds: names_in(fact, field::AGENT_KINDS),
            cap_required: is_set(fact, field::CAP_REQUIRED),
            claimable_roles: names_in(fact, field::CLAIMABLE_ROLES),
            binding: fact.clone(),
        };
        self.ask_standing(reading, bound, 0)
    }

    /// Asks who the person is at this many erasures: the first time of the first id, which holds the count.
    fn ask_standing(&self, reading: Reading, bound: Bound, generation: u64) -> Verifying {
        let Some(id) = self.person_id(bound.tenant, &reading.shown, generation) else {
            return UNAVAILABLE;
        };
        let body = platform_read(
            PlatformAction::ReadStanding,
            alloc::vec![(String::from(field::USER), Value::User(id))],
        );
        let log = bound.log.clone();
        asking(&log, body, reading, Stage::Standing { bound, generation })
    }

    /// What the log holds of the person at this many erasures. The first id's count says how far to go at once,
    /// and an id erased before it was ever recorded, which the count can't know of, is passed one at a time.
    fn heard_standing(&self, reading: Reading, bound: Bound, generation: u64, reply: &PlatformReply) -> Verifying {
        let fact = match reply {
            PlatformReply::Found { fact, .. } => fact,
            PlatformReply::Refused {
                reason: PlatformRefusal::Gone,
                ..
            } => return refused(CallerRefusal::UnknownIssuer),
            PlatformReply::Applied { .. } | PlatformReply::Refused { .. } => return UNAVAILABLE,
        };
        let erasures = field_in(fact, field::ERASURES).and_then(|count| a_position(count).ok());
        if generation == 0
            && let Some(count) = erasures.filter(|count| *count > 0)
        {
            return self.ask_standing(reading, bound, count);
        }
        if is_set(fact, field::ERASED) {
            return self.ask_standing(reading, bound, generation.saturating_add(1));
        }
        if is_set(fact, field::REVOKED) {
            return refused(CallerRefusal::Revoked);
        }
        self.found(reading, bound, generation, is_set(fact, field::RECORDED))
    }

    /// Who this makes the caller. With no mark that its binding signs people in, or with a client id, it is an
    /// agent, whatever it claims, acting for its subject (S-AUTH-08). `recorded` is whether the log holds the person's
    /// identity record.
    fn found(&self, reading: Reading, bound: Bound, generation: u64, recorded: bool) -> Verifying {
        let shown = reading.shown;
        let Some(person) = self.person_id(bound.tenant, &shown, generation) else {
            return UNAVAILABLE;
        };
        let agent = shown.client_id.as_ref().or(if bound.signs_people_in {
            None
        } else {
            Some(&shown.audience)
        });
        let only_roles = match capped(&bound, shown.only_roles.clone()) {
            Ok(only_roles) => only_roles,
            Err(refusal) => return refused(refusal),
        };
        let agent_kind = agent.and(shown.agent_kind.as_ref()).and_then(|claimed| {
            bound
                .agent_kinds
                .iter()
                .find(|listed| listed.as_str() == claimed.as_str())
                .cloned()
        });
        let principal = match agent {
            None => Principal::verified(CallerKind::Person, person.clone(), None),
            Some(program) => {
                let Some(id) = self.agent_id(bound.tenant, &shown.issuer, program) else {
                    return UNAVAILABLE;
                };
                Principal::verified_agent(id, person.clone(), agent_kind.clone())
            }
        };
        let Some(first) = self.person_id(bound.tenant, &shown, 0) else {
            return UNAVAILABLE;
        };
        let pair = IssuerAudience {
            issuer: shown.issuer.clone(),
            audience: shown.audience,
        };
        Verifying::Done(Verification::Verified(Box::new(VerifiedCaller {
            standing: cause_standing(&principal, true, Some(&bound.binding), only_roles.as_deref()),
            principal,
            acts_in: ActsIn::Tenant(bound.tenant),
            verified_under: Some(pair),
            agent_kind,
            only_roles,
            only_upload: None,
            read: reading.read,
            identity: Some(PersonBehind {
                tenant: bound.tenant,
                log: bound.log,
                id: person,
                first,
                generation,
                issuer: shown.issuer,
                subject: shown.subject,
                recorded,
            }),
        })))
    }

    /// The person's id at this many erasures: a keyed digest of issuer and subject, in lower-case letters and
    /// digits (S-AUTH-01).
    fn person_id(&self, tenant: TenantId, shown: &Presented, generation: u64) -> Option<OpaqueId> {
        self.id_of_person(tenant, (&shown.issuer, &shown.subject), generation)
    }

    /// The id of the person this issuer's subject names, at this many erasures.
    fn id_of_person(&self, tenant: TenantId, (issuer, subject): (&str, &[u8]), generation: u64) -> Option<OpaqueId> {
        let mut framed = Vec::new();
        put_text(PERSON_DIGEST, &mut framed).ok()?;
        put_text(issuer, &mut framed).ok()?;
        put_bytes(subject, &mut framed).ok()?;
        write_u64(generation, &mut framed);
        OpaqueId::parse(&keyed_digest(&self.identity_key_of(tenant)?, &framed).hex()).ok()
    }

    /// An agent's own id, which says which program it is and for no one: the person is who it acts for.
    fn agent_id(&self, tenant: TenantId, issuer: &str, program: &str) -> Option<OpaqueId> {
        let mut framed = Vec::new();
        put_text(AGENT_DIGEST, &mut framed).ok()?;
        put_text(issuer, &mut framed).ok()?;
        put_text(program, &mut framed).ok()?;
        OpaqueId::parse(&keyed_digest(&self.identity_key_of(tenant)?, &framed).hex()).ok()
    }

    /// The tenant's identity key, which keys every principal id in it.
    fn identity_key_of(&self, tenant: TenantId) -> Option<KeyMaterial> {
        let mut framed = Vec::new();
        put_text(IDENTITY_KEY, &mut framed).ok()?;
        put_text(&tenant.as_value_text(), &mut framed).ok()?;
        Some(KeyMaterial::from_bytes(keyed_digest(&self.root, &framed).0))
    }

    /// A user's key, which their identity record is sealed under.
    fn user_key_of(&self, tenant: TenantId, user: &OpaqueId) -> Option<KeyMaterial> {
        let mut framed = Vec::new();
        put_text(USER_KEY, &mut framed).ok()?;
        put_text(&tenant.as_value_text(), &mut framed).ok()?;
        put_text(&user.to_string(), &mut framed).ok()?;
        Some(KeyMaterial::from_bytes(keyed_digest(&self.root, &framed).0))
    }

    /// What makes this caller's identity record and user key, for the authenticator to ask the first time it verifies them in
    /// their tenant, before anything else they asked goes on (S-AUTH-01; [`VerifiedCaller::lacks_identity_record`] says
    /// when), under a key that tells this ask from another and a nonce the shell drew. The subject goes in
    /// only sealed under that person's key, and the record says where the count of erasures is held, under the
    /// person's first id. A caller with no person behind it needs none.
    pub fn identity_ask(&self, caller: &VerifiedCaller, key: u64, nonce: &Nonce) -> Option<PendingAsk> {
        let person = caller.identity.as_ref()?;
        let sealed = seal(
            &self.user_key_of(person.tenant, &person.id)?,
            nonce,
            person.id.to_string().as_bytes(),
            &person.subject,
        );
        let mut held = nonce.0.to_vec();
        held.extend(sealed);
        let generation = Int::from_i128(i128::from(person.generation));
        let asked = PlatformRequest {
            key,
            action: PlatformAction::RecordIdentity,
            input: alloc::vec![
                (String::from(field::USER), Value::User(person.id.clone())),
                (String::from(field::ISSUER), Value::Text(person.issuer.clone().into())),
                (String::from(field::SEALED_SUBJECT), Value::Text(hex_of(&held).into())),
                (String::from(field::FIRST_ID), Value::User(person.first.clone())),
                (String::from(field::GENERATION), Value::Int(generation)),
            ],
            principal: platform_principal().ok()?,
            verified_under: None,
        };
        Some(PendingAsk {
            log: person.log.clone(),
            body: asked.to_bytes().ok()?,
        })
    }

    /// What to ask this caller's tenant's log of another person, by the subject the issuer that verified this caller
    /// knows them by, on the way to their id (S-AUTH-01): where the count of their erasures is held. A site knows its
    /// people by subject, and the authenticator alone can turn one into an id.
    #[must_use]
    pub fn ask_of_subject(&self, caller: &VerifiedCaller, subject: &str) -> Option<Vec<u8>> {
        let person = caller.identity.as_ref()?;
        self.ask_of_subject_in(person.tenant, &person.issuer, subject)
    }

    /// The same, for the platform, of a person this tenant's issuer knows by this subject.
    #[must_use]
    pub fn ask_of_subject_in(&self, tenant: TenantId, issuer: &str, subject: &str) -> Option<Vec<u8>> {
        let first = self.id_of_person(tenant, (issuer, subject.as_bytes()), 0)?;
        platform_read(
            PlatformAction::ReadStanding,
            alloc::vec![(String::from(field::USER), Value::User(first))],
        )
    }

    /// The id that subject goes by now, from what the tenant's log said to [`Self::ask_of_subject`].
    #[must_use]
    pub fn id_of_subject(&self, caller: &VerifiedCaller, subject: &str, reply: &PlatformReply) -> Option<OpaqueId> {
        let person = caller.identity.as_ref()?;
        self.id_of_subject_in(person.tenant, &person.issuer, subject, reply)
    }

    /// The same, from what the tenant's log said to [`Self::ask_of_subject_in`].
    #[must_use]
    pub fn id_of_subject_in(
        &self,
        tenant: TenantId,
        issuer: &str,
        subject: &str,
        reply: &PlatformReply,
    ) -> Option<OpaqueId> {
        let PlatformReply::Found { fact, .. } = reply else {
            return None;
        };
        let erasures = field_in(fact, field::ERASURES).and_then(|count| a_position(count).ok());
        self.id_of_person(tenant, (issuer, subject.as_bytes()), erasures.unwrap_or(0))
    }
}
