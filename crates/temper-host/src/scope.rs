//! Where a scope meets the pinned runtime (S-TENANT-01).
//!
//! The runtime tells a handler which actor it runs through [`Ctx`]. That name comes from the ownership
//! the runtime gave this node, never from a request or a record, so it is what the kernel mints from.
//!
//! The runtime writes a name's letters, digits and `-` to the bucket as they are, and keeps an actor's
//! files under `actors/<name>/`. A scope's key prefix starts the name of every actor in that scope, so
//! `actors/<prefix>` is what an app's state, and a tenant's, sits under in the bucket.

use temper_kernel::scope::{AppScope, InputError, RunningScope, ScopeHandle, TenantScope, mint_running};
use temperd_execution::actor::Ctx;
use temperd_ownership::actor_prefix;

/// The handle of the actor this handler runs. `checks/48-scope` holds this as the one call of the door.
pub fn running_scope(ctx: &Ctx) -> Result<RunningScope, InputError> {
    mint_running(ctx.actor())
}

/// What everything a tenant keeps in the bucket sits under.
pub fn tenant_bucket_prefix(tenant: &ScopeHandle<TenantScope>) -> String {
    actor_prefix(&tenant.tenant_key_prefix())
}

/// What everything an app keeps in the bucket sits under.
pub fn app_bucket_prefix(app: &ScopeHandle<AppScope>) -> String {
    actor_prefix(&app.app_key_prefix())
}
