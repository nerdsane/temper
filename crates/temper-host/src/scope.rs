//! Where a scope meets the pinned runtime (S-TENANT-01).
//!
//! The runtime tells a handler which actor it runs through [`Ctx`]. That name comes from the ownership
//! the runtime gave this node, never from a request or a record, so it is what the kernel mints from.
//!
//! The runtime writes a name's letters, digits and `-` to the bucket as they are, and keeps an actor's
//! files under `actors/<name>/`. A scope's key prefix starts the name of every actor in that scope, so
//! `actors/<prefix>` is what an app's state, and a tenant's, sits under in the bucket.

use temper_kernel::MachineError;
use temper_kernel::scope::{
    ActorId, AppId, AppScope, InputError, RunningScope, ScopeHandle, TenantScope, mint_running,
};
use temperd_execution::actor::Ctx;
use temperd_ownership::actor_prefix;

/// The handle of the actor this handler runs. `checks/48-scope` holds this as the one call of the scope parser.
pub fn running_scope(ctx: &Ctx) -> Result<RunningScope, InputError> {
    mint_running(ctx.actor())
}

/// The name the runtime holds `to` under, for a bare name written by what this handle runs. An actor's sits
/// under its app and a platform log's under its tenant, so no name it writes takes it out of there.
pub(crate) fn name_under(scope: &RunningScope, to: &str) -> String {
    match scope {
        RunningScope::Actor(actor) => format!("{}{to}", actor.app().app_key_prefix()),
        RunningScope::PlatformLog(tenant) => format!("{}{to}", tenant.tenant_key_prefix()),
    }
}

/// The name the runtime holds `to` of another app under, for a message what this handle runs sends there (S-LOG-06).
/// It sits under the sender's own tenant, so no message leaves it, and a platform log belongs to no app and sends to
/// none.
pub(crate) fn name_in_app(
    scope: &Result<RunningScope, InputError>,
    app: AppId,
    to: &ActorId,
) -> Result<String, MachineError> {
    match scope {
        Ok(RunningScope::Actor(actor)) => Ok(actor.app().tenant().message_to(app, to)),
        Ok(RunningScope::PlatformLog(_)) | Err(_) => Err(MachineError(String::from(
            "only an app's actor sends a message to another app",
        ))),
    }
}

/// What everything a tenant keeps in the bucket sits under.
pub fn tenant_bucket_prefix(tenant: &ScopeHandle<TenantScope>) -> String {
    actor_prefix(&tenant.tenant_key_prefix())
}

/// What everything an app keeps in the bucket sits under.
pub fn app_bucket_prefix(app: &ScopeHandle<AppScope>) -> String {
    actor_prefix(&app.app_key_prefix())
}
