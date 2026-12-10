//! The scope handle: the only way to the state the kernel keeps for a tenant or an app (S-TENANT-01).
//!
//! The kernel mints a handle itself, at the one scope parser [`mint_running`], from the name the runtime holds
//! the running actor under. A value from a request or a record can't become one, since nothing else
//! makes a handle, but for a tenant or an app the kernel has just created and so has no actor of yet:
//! `mint_drawn_tenant` and `mint_drawn_app`, private to this crate, take the id the create move drew; and
//! the two mints only `caller::NodeClaims` uses, below, one of them from the cluster log's own claim.
//! A handle gives only its own scope and the wider scopes around it, never a sibling's,
//! so kernel code that holds app A's handle has no way to app B's state. `checks/48-scope` fails the
//! build if any of that changes.
//!
//! Key text comes only from a handle, and every key of a scope starts with its prefix:
//!
//! - a tenant: `t<tenant>-`
//! - an app: `t<tenant>-a<app>-`
//! - an actor: `t<tenant>-a<app>-<actor>/`, and the runtime holds it under the same text with no `/`
//! - a tenant's platform log: the runtime holds it under `t<tenant>-platform`
//!
//! The cluster's own state, what its platform log holds, belongs to no tenant (S-LOG-11) and writes no key here. Its
//! handle comes from `mint_cluster`, which takes nothing, so no request or record picks it, and which only a node's
//! keeping of what that log said of claimed pairs calls (`caller::NodeClaims`). That keeping also keys what a claimed
//! tenant's log answered under that tenant's handle, from `mint_claimed_tenant`: the one mint whose scope a record
//! picks, the cluster log's own committed claim, which the authenticator already asks that tenant's log by (the lead's reading
//! of decision 200), and which only `NodeClaims` calls, its handle going no further.
//!
//! Tenant and app ids are written at one width, so one tenant's or app's prefix never starts another's.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;

pub use temper_ir::errors::InputError;
pub use temper_ir::scope::{ActorId, ActorScope, AppId, AppScope, ClusterScope, Scope, TenantId, TenantScope};

/// What follows a tenant's prefix in the name of its platform log. An app's name has `a` there.
const PLATFORM_LOG: &str = "platform";

/// The right to reach one scope's state. Only this file can make one.
#[derive(Clone, Debug)]
pub struct ScopeHandle<S: Scope> {
    scope: S,
}

impl<S: Scope> ScopeHandle<S> {
    pub const fn scope(&self) -> &S {
        &self.scope
    }
}

impl ScopeHandle<TenantScope> {
    pub fn tenant_key_prefix(&self) -> String {
        format!("t{:032x}-", self.scope.tenant().bits())
    }

    /// The name the runtime holds this tenant's platform log under.
    pub fn platform_log_name(&self) -> String {
        format!("{}{PLATFORM_LOG}", self.tenant_key_prefix())
    }

    /// The name the runtime holds `actor` of `app` in this tenant under, for a message to it (S-LOG-06). It is text
    /// to send to and never a handle, so nothing it gives reads or writes that app's state.
    pub fn message_to(&self, app: AppId, actor: &ActorId) -> String {
        format!("{}a{:032x}-{}", self.tenant_key_prefix(), app.bits(), actor.as_str())
    }
}

impl ScopeHandle<AppScope> {
    /// The tenant this app belongs to.
    pub fn tenant(&self) -> ScopeHandle<TenantScope> {
        ScopeHandle {
            scope: self.scope.tenant_scope(),
        }
    }

    pub fn app_key_prefix(&self) -> String {
        format!(
            "{}a{:032x}-",
            self.tenant().tenant_key_prefix(),
            self.scope.app().bits()
        )
    }
}

impl ScopeHandle<ActorScope> {
    /// The app this actor belongs to.
    pub fn app(&self) -> ScopeHandle<AppScope> {
        ScopeHandle {
            scope: self.scope.app_scope(),
        }
    }

    /// The name the runtime holds this actor under.
    pub fn runtime_name(&self) -> String {
        format!("{}{}", self.app().app_key_prefix(), self.scope.actor().as_str())
    }

    pub fn actor_key_prefix(&self) -> String {
        format!("{}/", self.runtime_name())
    }
}

/// The scope of what the runtime is running: an actor of an app, or a tenant's platform log, which is
/// keyed by the tenant alone.
#[derive(Clone, Debug)]
pub enum RunningScope {
    Actor(ScopeHandle<ActorScope>),
    PlatformLog(ScopeHandle<TenantScope>),
}

/// The one scope parser: the handle of the actor the runtime holds under this name. The runtime's name for its
/// own actor is the only thing it takes, so no request or record picks a scope, and a name not written
/// by [`ScopeHandle::runtime_name`] or [`ScopeHandle::platform_log_name`] is refused.
pub fn mint_running(runtime_name: &str) -> Result<RunningScope, InputError> {
    let malformed = InputError::Malformed {
        reading: "a runtime actor name",
    };
    let (tenant, rest) = runtime_name
        .strip_prefix('t')
        .and_then(|name| name.split_once('-'))
        .ok_or(malformed)?;
    let tenant = TenantScope::new(TenantId::new(id_bits(tenant).ok_or(malformed)?));
    if rest == PLATFORM_LOG {
        return Ok(RunningScope::PlatformLog(ScopeHandle { scope: tenant }));
    }
    let (app, actor) = rest
        .strip_prefix('a')
        .and_then(|name| name.split_once('-'))
        .ok_or(malformed)?;
    let app = AppScope::new(tenant, AppId::new(id_bits(app).ok_or(malformed)?));
    Ok(RunningScope::Actor(ScopeHandle {
        scope: ActorScope::new(app, ActorId::new(actor)?),
    }))
}

/// The handle of a tenant the kernel is creating, which has no running actor to mint from yet. Only the
/// two create moves may call this or [`mint_drawn_app`], with an id that same move drew, so no request or
/// record picks a scope. It stays private to this crate, and `checks/48-scope` lists it whole and holds that one call.
pub(crate) fn mint_drawn_tenant(tenant: TenantId) -> ScopeHandle<TenantScope> {
    ScopeHandle {
        scope: TenantScope::new(tenant),
    }
}

/// The handle of an app the kernel is creating under a tenant it already holds the handle of. Only the two
/// create moves may call this or [`mint_drawn_tenant`], with an id that same move drew, so no request or
/// record picks a scope. It stays private to this crate, and `checks/48-scope` lists it whole and holds that one call.
pub(crate) fn mint_drawn_app(tenant: &ScopeHandle<TenantScope>, app: AppId) -> ScopeHandle<AppScope> {
    ScopeHandle {
        scope: AppScope::new(tenant.scope, app),
    }
}

/// The handle of the cluster's own state. There is one cluster, so this takes nothing, and no request or record picks
/// it. It stays private to this crate, and `checks/48-scope` lists it whole and holds its calls to what a node keeps of
/// the cluster log's claims (`caller::NodeClaims`).
pub(crate) fn mint_cluster() -> ScopeHandle<ClusterScope> {
    ScopeHandle {
        scope: ClusterScope::default(),
    }
}

/// The handle of a tenant the cluster's log has claimed a pair for, from that claim as a node kept it: the kernel's own
/// committed fact, which the authenticator already asks that tenant's log by. It stays private to this crate, and
/// `checks/48-scope` lists it whole and holds its one call to `caller::NodeClaims`, which keys only what that tenant's
/// log answered under it (the lead's reading of decision 200).
pub(crate) fn mint_claimed_tenant(tenant: TenantId) -> ScopeHandle<TenantScope> {
    ScopeHandle {
        scope: TenantScope::new(tenant),
    }
}

/// An id's bits, only from the one text that writes them, so one scope has one name.
pub(crate) fn id_bits(text: &str) -> Option<u128> {
    let bits = u128::from_str_radix(text, 16).ok()?;
    (format!("{bits:032x}") == text).then_some(bits)
}

/// A kind of state, saying which scope keys it: the tenant, the app or the actor.
pub trait Scoped {
    type Scope: Scope;
}

/// State keyed by its full scope: the form a process-wide map, cache, catalog or queue takes. One scope
/// at a time, through its handle, and with no way to walk the whole, so nothing can serve one tenant
/// another's entries.
pub struct ScopedMap<V: Scoped> {
    entries: BTreeMap<V::Scope, V>,
}

impl<V: Scoped> ScopedMap<V> {
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn get(&self, scope: &ScopeHandle<V::Scope>) -> Option<&V> {
        self.entries.get(&scope.scope)
    }

    pub fn get_mut(&mut self, scope: &ScopeHandle<V::Scope>) -> Option<&mut V> {
        self.entries.get_mut(&scope.scope)
    }

    pub fn insert(&mut self, scope: &ScopeHandle<V::Scope>, value: V) -> Option<V> {
        self.entries.insert(scope.scope.clone(), value)
    }

    pub fn remove(&mut self, scope: &ScopeHandle<V::Scope>) -> Option<V> {
        self.entries.remove(&scope.scope)
    }
}

impl<V: Scoped> Default for ScopedMap<V> {
    fn default() -> Self {
        Self::new()
    }
}
