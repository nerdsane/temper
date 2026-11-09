//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! A delete is one journaled move that destroys every key its data is sealed under, and only those, each once. An
//! app's delete destroys the keys its create made, however often it was renamed in between, and a tenant's destroys
//! its own two keys, the keys of its apps still live and those of its people not erased: what an earlier delete or an
//! erasure already destroyed is not destroyed again, and nothing else is.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, input, keys_destroyed, keys_made, person, scripted_then_under_faults, text, the_platform,
    user,
};
use crate::Ending;
use temper_kernel::keys::KeyId;
use temper_kernel::platform::{AppId, CLUSTER_LOG, PlatformAction, app_value, field};
use temper_kernel::scope::{RunningScope, mint_running};
use temper_sim::Options;

fn texts(keys: &[KeyId]) -> Vec<String> {
    let mut texts: Vec<String> = keys.iter().map(KeyId::text).collect();
    texts.sort();
    texts
}

/// The app's id and the keys its create move made.
fn app_with_keys(script: &mut Script, tenant: &TenantMade, name: &str) -> Result<(AppId, Vec<KeyId>), Stop> {
    let bob = person("bob", &tenant.people);
    let (id, made) = script.app(tenant, &bob, name)?;
    let commit = script.commit_at(&tenant.log, made.position)?;
    let keys = keys_made(&commit)?;
    if keys.is_empty() {
        return Err(Stop::Said(format!("the create of {name} made no key")));
    }
    Ok((id, keys))
}

fn recorded(script: &mut Script, log: &str, who: &str, issuer: &str) -> Result<(), Stop> {
    script.applied(
        log,
        &the_platform(),
        PlatformAction::RecordIdentity,
        input([(field::USER, user(who)), (field::ISSUER, text(issuer))]),
    )?;
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let log = tenant.log.clone();
    let bob = person("bob", &tenant.people);
    let tenants_own = keys_made(&script.commit_at(CLUSTER_LOG, tenant.made_at)?)?;

    // An app renamed before its delete: its keys are what its create made.
    let (renamed, keys_of_renamed) = app_with_keys(script, &tenant, "before")?;
    let rename = input([(field::APP, app_value(renamed)), (field::READABLE_NAME, text("after"))]);
    script.applied(&log, &bob, PlatformAction::RenameApp, rename)?;
    let deleted = script.applied(
        &log,
        &bob,
        PlatformAction::DeleteApp,
        input([(field::APP, app_value(renamed))]),
    )?;
    let destroyed = keys_destroyed(&script.commit_at(&log, deleted.position)?)?;
    if texts(&destroyed) != texts(&keys_of_renamed) {
        return Err(Stop::Said(format!(
            "an app made {:?} and was renamed, and its delete destroyed {:?}",
            texts(&keys_of_renamed),
            texts(&destroyed)
        )));
    }

    // Two people, one erased, and one app still live, one renamed too, for the tenant's delete.
    recorded(script, &log, "kept", &tenant.people.issuer)?;
    recorded(script, &log, "erased", &tenant.people.issuer)?;
    script.applied(
        &log,
        &the_platform(),
        PlatformAction::EraseUser,
        input([(field::USER, user("erased"))]),
    )?;
    let (live, keys_of_live) = app_with_keys(script, &tenant, "live")?;
    let rename = input([
        (field::APP, app_value(live)),
        (field::READABLE_NAME, text("still_live")),
    ]);
    script.applied(&log, &bob, PlatformAction::RenameApp, rename)?;

    let Ok(RunningScope::PlatformLog(handle)) = mint_running(&log) else {
        return Err(Stop::Said(format!("{log} is no tenant's log")));
    };
    let of_the_person = KeyId::of_user(&handle, temper_kernel::platform::OpaqueId::new("kept".to_owned()));
    let mut wanted: Vec<KeyId> = tenants_own;
    wanted.extend(keys_of_live);
    wanted.push(of_the_person);

    let gone = script.applied(&log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;
    let destroyed = keys_destroyed(&script.commit_at(&log, gone.position)?)?;
    if texts(&destroyed) != texts(&wanted) {
        return Err(Stop::Said(format!(
            "a tenant's delete had to destroy {:?}, and destroyed {:?}",
            texts(&wanted),
            texts(&destroyed)
        )));
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_deleted == 0 {
        Err("no tenant's delete was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
