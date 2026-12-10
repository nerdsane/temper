//! The scope types: what all state the kernel keeps for a tenant or an app is keyed by (S-TENANT-01).
//!
//! A tenant is an operator's customer, and its shared records are keyed by the tenant alone. Its apps
//! are told apart by the app in the scope, and an actor's state by the actor in it. What the cluster's own
//! platform log holds is no tenant's (S-LOG-11), so it has a scope of its own, the cluster's, of which there is one.
//!
//! A scope here is only a value. A request or a record can name one, and that reaches nothing: state is
//! reached through a scope handle, which only the kernel mints, and key text comes only from a handle
//! (`temper_kernel::scope`). `checks/48-scope` fails the build if a scope stops carrying what it must.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use core::fmt::Debug;

use crate::errors::InputError;
use crate::values::OpaqueId;

/// A tenant's id. It is opaque, so nothing reads a meaning out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TenantId(u128);

impl TenantId {
    pub const fn new(bits: u128) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u128 {
        self.0
    }

    /// This id as a request, a reply or a record holds it, which is a value and no key's text.
    pub fn as_value_text(self) -> String {
        format!("{:x}", self.0)
    }
}

/// An app's id. It is opaque, so nothing reads a meaning out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppId(u128);

impl AppId {
    pub const fn new(bits: u128) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u128 {
        self.0
    }

    /// This id as a request, a reply or a record holds it, which is a value and no key's text.
    pub fn as_value_text(self) -> String {
        format!("{:x}", self.0)
    }

    /// The id of this app's principal, the one spelling of an app as a caller: what a policy's `CallerApp` matches as
    /// the app itself (S-AUTH-07, v2-kernel a Forum post). It is the id's value text.
    pub fn principal_id(self) -> OpaqueId {
        OpaqueId::new(self.as_value_text())
    }
}

/// An actor inside one app.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorId(String);

impl ActorId {
    /// One or more letters, digits, `-` or `_`. Nothing else stays one segment in every key, so no id
    /// can hold a separator or a dot segment and climb out of the prefix it sits under.
    pub fn new(text: &str) -> Result<Self, InputError> {
        let stays_one_segment = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        if text.is_empty() || !text.bytes().all(stays_one_segment) {
            return Err(InputError::Malformed { reading: "an actor id" });
        }
        Ok(Self(String::from(text)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::TenantScope {}
    impl Sealed for super::AppScope {}
    impl Sealed for super::ActorScope {}
    impl Sealed for super::ClusterScope {}
}

/// The four scopes, and no others.
pub trait Scope: sealed::Sealed + Clone + Debug + Ord {}
impl Scope for TenantScope {}
impl Scope for AppScope {}
impl Scope for ActorScope {}
impl Scope for ClusterScope {}

/// What the cluster's own state is keyed by: what its platform log holds, which belongs to no tenant (S-LOG-11). There
/// is one cluster, so it carries nothing, and its one value is its default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClusterScope {
    cluster: (),
}

/// What a tenant's shared records and its platform log are keyed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TenantScope {
    tenant: TenantId,
}

impl TenantScope {
    pub const fn new(tenant: TenantId) -> Self {
        Self { tenant }
    }

    pub const fn tenant(&self) -> TenantId {
        self.tenant
    }
}

/// What an app's state is keyed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AppScope {
    tenant: TenantScope,
    app: AppId,
}

impl AppScope {
    pub const fn new(tenant: TenantScope, app: AppId) -> Self {
        Self { tenant, app }
    }

    pub const fn tenant_scope(&self) -> TenantScope {
        self.tenant
    }

    pub const fn app(&self) -> AppId {
        self.app
    }
}

/// What an actor's state is keyed by, its log included.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorScope {
    app: AppScope,
    actor: ActorId,
}

impl ActorScope {
    pub const fn new(app: AppScope, actor: ActorId) -> Self {
        Self { app, actor }
    }

    pub const fn app_scope(&self) -> AppScope {
        self.app
    }

    pub const fn actor(&self) -> &ActorId {
        &self.actor
    }
}
