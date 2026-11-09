//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! Deleting a tenant is one journaled move by the platform principal, which destroys its keys and its apps'.
//! A delete that only removes a registry entry, so a new tenant can come back to the old state, is L2-010.
//! After it no reader returns what the tenant held, its log takes nothing more, across every change of
//! holder, and a new tenant has a new id and none of the old credentials, grants, secrets or records. The script
//! holds that across holders it stops itself, and the look holds it while the seed's faults are still on: the log of a
//! tenant whose delete was answered, asked for a read or a move, answers that it is gone, and it was asked.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, agent_for, an_app, anonymous, holds, input, keys_destroyed, keys_made, pair_input,
    person, rotate_input, scripted_then_under_faults, text, the_platform, user, vault_input,
};
use crate::Ending;
use temper_kernel::platform::{AppId, CLUSTER_LOG, PlatformAction, Value, app_value, field};
use temper_sim::{FaultKind, Options};

const SECRET: &str = "db_password";
const WHO: &str = "ann-principal";

fn every_read(tenant: &TenantMade, app: AppId) -> [(PlatformAction, Vec<(String, Value)>); 4] {
    [
        (PlatformAction::ReadBinding, pair_input(&tenant.people)),
        (PlatformAction::ReadIdentity, input([(field::USER, user(WHO))])),
        (PlatformAction::ReadVaultEntry, vault_input(app, SECRET)),
        (PlatformAction::ReadApp, input([(field::APP, app_value(app))])),
    ]
}

/// Nothing a tenant held can be read, or changed, from its log.
fn log_is_gone(script: &mut Script, tenant: &TenantMade, app: AppId) -> Result<(), Stop> {
    for (action, ask) in every_read(tenant, app) {
        script.refused(&tenant.log, &the_platform(), action, ask.clone())?;
        script.refused(&tenant.log, &person("ann", &tenant.people), action, ask)?;
    }
    script.refused(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("again"))]),
    )?;
    script.refused(
        &tenant.log,
        &the_platform(),
        PlatformAction::RotateKeys,
        rotate_input(&tenant.people, 2),
    )?;
    script.refused(&tenant.log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let old = script.tenant("old")?;
    script.applied(
        &old.log,
        &the_platform(),
        PlatformAction::RecordIdentity,
        input([(field::USER, user(WHO)), (field::ISSUER, text(&old.people.issuer))]),
    )?;
    let (app, made) = script.app(&old, &person("ann", &old.people), "tracker")?;
    script.applied(
        &old.log,
        &the_platform(),
        PlatformAction::RecordVaultEntry,
        vault_input(app, SECRET),
    )?;

    // Only the platform principal may, and a refusal leaves everything readable.
    for who in [
        person("ann", &old.people),
        agent_for("ann", &old.managing),
        an_app(&old.managing),
        anonymous(),
    ] {
        script.refused(&old.log, &who, PlatformAction::DeleteTenant, vec![])?;
    }
    for (action, ask) in every_read(&old, app) {
        script.found(&old.log, &the_platform(), action, ask)?;
    }

    // One move, and it destroys every key the tenant and its apps were made with.
    let mut owed = keys_made(&script.commit_at(CLUSTER_LOG, old.made_at)?)?;
    if owed.is_empty() {
        return Err("a new tenant's commit made no key".into());
    }
    let app_keys = keys_made(&script.commit_at(&old.log, made.position)?)?;
    if app_keys.is_empty() {
        return Err("a new app's commit made no key".into());
    }
    owed.extend(app_keys);
    let deleted = script.applied(&old.log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;
    let destroyed = keys_destroyed(&script.commit_at(&old.log, deleted.position)?)?;
    if let Some(left) = owed.iter().find(|key| !destroyed.contains(key)) {
        return Err(format!("a tenant's delete left its key {} whole", left.text()).into());
    }

    log_is_gone(script, &old, app)?;
    script.holder_dies(&old.log)?;
    log_is_gone(script, &old, app)?;
    script.holder_stalls(&old.log)?;
    log_is_gone(script, &old, app)?;
    script.every_node_dies()?;
    log_is_gone(script, &old, app)?;

    // A new tenant has none of it, however it asks.
    let new = script.tenant("new")?;
    if new.id == old.id || new.log == old.log {
        return Err(format!("a new tenant came back as {:?}", old.id).into());
    }
    for (action, ask) in every_read(&old, app) {
        script.refused(&new.log, &the_platform(), action, ask)?;
    }
    script.refused(
        &new.log,
        &person("ann", &old.people),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("with_an_old_credential"))]),
    )?;
    script.refused(
        &new.log,
        &the_platform(),
        PlatformAction::RotateKeys,
        rotate_input(&old.people, 2),
    )?;
    // Its log begins empty of the old tenant's records.
    for commit in script.commits(&new.log)? {
        if holds(&commit, field::APP, &app_value(app))
            || holds(&commit, field::USER, &user(WHO))
            || holds(&commit, field::ISSUER, &text(&old.people.issuer))
        {
            return Err(format!("a new tenant's log holds an old tenant's fact at {}", commit.position).into());
        }
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![(FaultKind::CrashRestart, 40), (FaultKind::Takeover, 40)],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_deleted == 0 {
        Err("no tenant's delete was answered".to_owned())
    } else if shown.gone_refused == 0 {
        Err("nothing was refused after an answered delete".to_owned())
    } else if shown.deleted_tenant_refused_under_faults == 0 {
        Err("no deleted tenant's log was asked, and refused as gone, while the faults were on".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
