//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! The kernel generates each tenant and app id, one opaque segment that no caller chooses and that is never
//! reused (L2-010; nerdsane F-10): not by a request that names one, not after a delete, not after the log
//! that drew it changes holder or restarts, so nothing kept in memory can draw one twice. Ids can't be
//! guessed from one another. Every id any run answers is checked against all earlier ones at each answer,
//! under the seed's faults too, crashes inside a commit among them.
use super::load::{LOOK_STEPS, Shown};
use super::script::{Script, Stop, TenantMade, get, input, person, scripted_then_under_faults, text, the_platform};
use crate::Ending;
use std::collections::BTreeSet;
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, PlatformAction, PlatformReply, TenantId, Value, app_in, app_value, field, tenant_in,
    tenant_value,
};
use temper_sim::{FaultKind, Options};

/// Two ids nearer than this were counted out, not drawn.
const FAR_APART: u128 = 1 << 32;

fn apart(one: u128, other: u128, what: &str) -> Result<(), Stop> {
    if one.abs_diff(other) < FAR_APART {
        return Err(format!("two {what} ids can be told from each other: {one:x} and {other:x}").into());
    }
    Ok(())
}

fn fresh_tenant(script: &mut Script, title: &str, seen: &mut BTreeSet<TenantId>) -> Result<TenantMade, Stop> {
    let tenant = script.tenant(title)?;
    if tenant.log.contains('/') || tenant.log.contains("..") {
        return Err(format!("a tenant's log has a name of more than one segment: {}", tenant.log).into());
    }
    for earlier in seen.iter() {
        apart(earlier.bits(), tenant.id.bits(), "tenant")?;
    }
    if !seen.insert(tenant.id) {
        return Err(format!("tenant id {:?} came back", tenant.id).into());
    }
    Ok(tenant)
}

fn fresh_app(
    script: &mut Script,
    tenant: &TenantMade,
    readable: &str,
    seen: &mut BTreeSet<AppId>,
) -> Result<AppId, Stop> {
    let (app, _) = script.app(tenant, &person("ann", &tenant.people), readable)?;
    for earlier in seen.iter() {
        apart(earlier.bits(), app.bits(), "app")?;
    }
    if !seen.insert(app) {
        return Err(format!("app id {app:?} came back").into());
    }
    Ok(app)
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let mut tenants = BTreeSet::new();
    let mut apps = BTreeSet::new();
    let first = fresh_tenant(script, "first", &mut tenants)?;

    // A caller who asks for an id does not get it.
    let chosen_tenant = TenantId::new(0xc0ffee);
    let reply = script.ask(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::CreateTenant,
        input([(field::TENANT, tenant_value(chosen_tenant))]),
    )?;
    if let PlatformReply::Applied { made, .. } = &reply
        && tenant_in(get(made, field::TENANT)?) == Some(chosen_tenant)
    {
        return Err("a caller chose a tenant's id".into());
    }
    let chosen_app = AppId::new(0xc0ffee);
    let reply = script.ask(
        &first.log,
        &person("ann", &first.people),
        PlatformAction::CreateApp,
        input([
            (field::READABLE_NAME, text("mine")),
            (field::APP, app_value(chosen_app)),
        ]),
    )?;
    if let PlatformReply::Applied { made, .. } = &reply
        && app_in(get(made, field::APP)?) == Some(chosen_app)
    {
        return Err("a caller chose an app's id".into());
    }

    // Each round has a create, a delete and a change of holder, and nothing that was drawn comes back.
    for round in 0..4 {
        let app = fresh_app(script, &first, &format!("round{round}"), &mut apps)?;
        script.applied(
            &first.log,
            &the_platform(),
            PlatformAction::DeleteApp,
            input([(field::APP, app_value(app))]),
        )?;
        match round {
            0 => script.holder_dies(&first.log)?,
            1 => script.holder_stalls(&first.log)?,
            2 => script.every_node_dies()?,
            _ => script.holder_dies(CLUSTER_LOG)?,
        }
        fresh_app(script, &first, &format!("after{round}"), &mut apps)?;
        let tenant = fresh_tenant(script, &format!("doomed{round}"), &mut tenants)?;
        script.applied(&tenant.log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;
        match round {
            0 => script.holder_dies(CLUSTER_LOG)?,
            1 => script.holder_stalls(CLUSTER_LOG)?,
            _ => script.every_node_dies()?,
        }
    }

    // An app's id is not its name.
    let named = fresh_app(script, &first, "by_a_name", &mut apps)?;
    if app_value(named) == Value::Text("by_a_name".to_owned()) {
        return Err("an app's id is its name".into());
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![
            (FaultKind::CrashInCommit, 40),
            (FaultKind::CrashRestart, 40),
            (FaultKind::NodeLost, 20),
            (FaultKind::StoreReplyLost, 40),
        ],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_made < 2 {
        Err("fewer than two tenants were made".to_owned())
    } else if shown.apps_made < 2 {
        Err("fewer than two apps were made".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
