//! Who is calling (S-AUTH-01, S-AUTH-02, S-AUTH-08): what a request arrives with, checked against the issuer
//! bindings in the platform logs, comes back as a [`VerifiedCaller`], a typed refusal, or unavailable.
//!
//! Nothing here touches the network. Verifying is a pure step, as every decision is: [`CallerDoor::begin`] looks
//! at what arrived and either answers or says which platform log to ask what, and [`CallerDoor::heard`] takes
//! that log's reply, or that none came, and does the same. A shell moves the bytes. Which logs are asked, in
//! what order and for what is this file's own, and no shell knows.
//!
//! A credential is a compact ES256 JWS. Its header names the key by `kid`, among the keys its binding holds, and
//! its claims are `iss`, `aud`, `sub` and `exp`, in seconds, with `client_id` for a program acting for the
//! subject and `agent_kind` for the agent type apps read. A caller's kind and its marks come from the binding it
//! verified against, never from a claim.
//!
//! Not built yet: every body here is unfinished, and answers as if no store could be read.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::policy::Policy;
use temper_ir::kinds::principal::Principal;
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Name, OpaqueId, Value};

use crate::commit::{MoveRequest, PlatformPosition};
use crate::platform::IssuerAudience;
use crate::seal::{KeyMaterial, Nonce};

/// What a request arrived with, as the shell read it off the wire. None of it is trusted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arrival {
    /// Every header as it came, in any case and any number, `Authorization` and tenant headers among them.
    pub headers: Vec<(String, String)>,
    /// The tenants its path, body or a field names, as the route that read them says.
    pub named_tenants: Vec<TenantId>,
    /// The tenant that owns the declared route or link grant it called under, if it called under one.
    pub route_owner: Option<TenantId>,
    /// The app its route names, if it names one.
    pub app: Option<AppId>,
    /// The member node whose certificate it came over, which proves only which node is speaking.
    pub from_node: Option<String>,
}

/// Where a verified request acts: in one tenant, or as the platform, and nowhere else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActsIn {
    Tenant(TenantId),
    Platform,
}

/// Who is calling, as verification found. Only this file makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedCaller {
    pub principal: Principal,
    pub acts_in: ActsIn,
    /// The pair it verified against. The platform issuer's caller and an anonymous one have none.
    pub verified_under: Option<IssuerAudience>,
    /// The agent type apps read, if a verified claim named one its binding's list holds (S-AUTH-08).
    pub agent_kind: Option<Name>,
    /// How far verifying read each platform log.
    pub read: Vec<PlatformPosition>,
    /// What an identity record for this caller is made from, which no field outside this file reads.
    identity: Vec<u8>,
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
    /// It carries no credential and called under no declared route or link grant.
    NoDeclaredRoute,
    /// The served policy holds no permit for this caller's kind on this action.
    NoPermitForKind,
}

/// What verification answers: a store outage is neither a good credential nor a bad one (S-AUTH-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verification {
    Verified(Box<VerifiedCaller>),
    Refused(CallerRefusal),
    Unavailable,
}

/// One thing to ask of one platform log on the way to an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAsk {
    pub log: String,
    pub body: Vec<u8>,
}

/// Where verifying has got to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verifying {
    Ask(PendingAsk),
    Done(Verification),
}

/// A move as the request gave it, before the door says who runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedMove {
    pub action: Name,
    pub record: OpaqueId,
    pub input: Vec<(String, Value)>,
    pub key: String,
    pub trace_context: Vec<u8>,
}

/// The door a request's caller comes through, on one node, under the cluster's root key from configuration.
pub struct CallerDoor {
    root: KeyMaterial,
}

impl CallerDoor {
    pub const fn new(root: KeyMaterial) -> Self {
        Self { root }
    }

    /// The first step of verifying what arrived, at this time on this node's clock.
    pub fn begin(&self, _arrival: &Arrival, _now_ms: u64) -> Verifying {
        let _ = &self.root;
        Verifying::Done(Verification::Unavailable)
    }

    /// The next step, given what the log asked answered, or `None` if no answer came.
    pub fn heard(&self, _asked: PendingAsk, _reply: Option<&[u8]>) -> Verifying {
        Verifying::Done(Verification::Unavailable)
    }

    /// What makes this caller's identity record and user key, for the door to ask before its first write
    /// (S-AUTH-01), under a key that tells this ask from another and a nonce the shell drew. A caller with no
    /// person behind it needs none.
    pub fn identity_ask(&self, caller: &VerifiedCaller, _key: u64, _nonce: &Nonce) -> Option<PendingAsk> {
        let _ = &caller.identity;
        None
    }

    /// The move a verified caller's request makes: who it runs as comes from the verification alone, never from
    /// what arrived or what the move's input says, and the served policy must hold a permit for its kind.
    pub fn move_from(
        &self,
        _caller: &VerifiedCaller,
        _arrival: &Arrival,
        _asked: AskedMove,
        _served: &Policy,
    ) -> Result<MoveRequest, CallerRefusal> {
        Err(CallerRefusal::NoPermitForKind)
    }
}
