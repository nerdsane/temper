//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! Deleting an app is one journaled move by an owner, by an agent for an owner under a binding that manages
//! apps, or by the platform principal. It destroys the app's keys, retires its id for good and its readable
//! name for that owner alone. Anyone else is refused with the keys intact: an agent for the owner under a
//! binding that does not manage apps, whose token an upload or a run also holds, above all.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, agent_for, agent_for_nobody, an_app, anonymous, input, keys_destroyed, keys_made, person,
    scripted_then_under_faults, text, the_platform, vault_input,
};
use crate::Ending;
use temper_kernel::commit::CommitRecord;
use temper_kernel::platform::{AppId, PlatformAction, PlatformRefusal, app_value, field};
use temper_sim::{FaultKind, Options};

const SECRET: &str = "db_password";

fn at(app: AppId) -> Vec<(String, temper_kernel::platform::Value)> {
    input([(field::APP, app_value(app))])
}

/// Nothing in the log so far destroyed a key.
fn keys_intact(commits: &[CommitRecord]) -> Result<(), Stop> {
    for commit in commits {
        if !keys_destroyed(commit)?.is_empty() {
            return Err(format!("the commit at {} destroyed a key with no delete", commit.position).into());
        }
    }
    Ok(())
}

/// A deleted app is refused for everyone, and takes no more moves, its vault's among them.
fn app_is_gone(script: &mut Script, tenant: &TenantMade, app: AppId, owner: &str) -> Result<(), Stop> {
    for action in [PlatformAction::ReadVaultEntry, PlatformAction::RecordVaultEntry] {
        let reason = script.refused(&tenant.log, &the_platform(), action, vault_input(app, SECRET))?;
        if reason != PlatformRefusal::Gone {
            return Err(format!("{} on a deleted app was refused as {reason:?}", action.word()).into());
        }
    }
    let by_owner = person(owner, &tenant.people);
    script.refused(&tenant.log, &the_platform(), PlatformAction::ReadApp, at(app))?;
    script.refused(&tenant.log, &by_owner, PlatformAction::ReadApp, at(app))?;
    script.refused(
        &tenant.log,
        &by_owner,
        PlatformAction::RenameApp,
        input([(field::APP, app_value(app)), (field::READABLE_NAME, text("back"))]),
    )?;
    script.refused(&tenant.log, &by_owner, PlatformAction::DeleteApp, at(app))?;
    script.refused(&tenant.log, &the_platform(), PlatformAction::DeleteApp, at(app))?;
    script.refused(
        &tenant.log,
        &the_platform(),
        PlatformAction::RecordImport,
        input([(field::APP, app_value(app)), (field::IMPORTER, app_value(app))]),
    )?;
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let (app, made) = script.app(&tenant, &person("ann", &tenant.people), "tracker")?;
    let keys = keys_made(&script.commit_at(&tenant.log, made.position)?)?;
    if keys.is_empty() {
        return Err("a new app's commit made no key".into());
    }
    script.applied(
        &tenant.log,
        &the_platform(),
        PlatformAction::RecordVaultEntry,
        vault_input(app, SECRET),
    )?;
    script.found(
        &tenant.log,
        &the_platform(),
        PlatformAction::ReadVaultEntry,
        vault_input(app, SECRET),
    )?;

    // Each of these is refused, and leaves the app and its keys as they were.
    for who in [
        person("bob", &tenant.people),
        agent_for("ann", &tenant.plain),
        agent_for("bob", &tenant.managing),
        agent_for_nobody(&tenant.managing),
        an_app(&tenant.managing),
        anonymous(),
    ] {
        script.refused(&tenant.log, &who, PlatformAction::DeleteApp, at(app))?;
    }
    keys_intact(&script.commits(&tenant.log)?)?;
    script.found(&tenant.log, &the_platform(), PlatformAction::ReadApp, at(app))?;

    // The owner's delete destroys what the create made, in one commit of the tenant's log.
    let deleted = script.applied(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::DeleteApp,
        at(app),
    )?;
    let destroyed = keys_destroyed(&script.commit_at(&tenant.log, deleted.position)?)?;
    if let Some(left) = keys.iter().find(|key| !destroyed.contains(key)) {
        return Err(format!("an app's delete left its key {} whole", left.text()).into());
    }
    app_is_gone(script, &tenant, app, "ann")?;
    script.holder_dies(&tenant.log)?;
    app_is_gone(script, &tenant, app, "ann")?;
    script.holder_stalls(&tenant.log)?;
    app_is_gone(script, &tenant, app, "ann")?;
    script.every_node_dies()?;
    app_is_gone(script, &tenant, app, "ann")?;

    // Its name is retired for that owner alone, and its id for everyone.
    let reason = script.refused(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("tracker"))]),
    )?;
    if reason != PlatformRefusal::NameTaken {
        return Err(format!("a retired name was refused as {reason:?}").into());
    }
    let (his, _) = script.app(&tenant, &person("bob", &tenant.people), "tracker")?;
    if his == app {
        return Err("a deleted app's id came back".into());
    }

    // An agent for the owner under a binding that manages apps may, and so may the platform principal.
    let (by_agent, _) = script.app(&tenant, &person("ann", &tenant.people), "for_the_agent")?;
    let deleted = script.applied(
        &tenant.log,
        &agent_for("ann", &tenant.managing),
        PlatformAction::DeleteApp,
        at(by_agent),
    )?;
    if keys_destroyed(&script.commit_at(&tenant.log, deleted.position)?)?.is_empty() {
        return Err("a delete by an agent destroyed no key".into());
    }
    app_is_gone(script, &tenant, by_agent, "ann")?;
    let deleted = script.applied(&tenant.log, &the_platform(), PlatformAction::DeleteApp, at(his))?;
    if keys_destroyed(&script.commit_at(&tenant.log, deleted.position)?)?.is_empty() {
        return Err("a delete by the platform destroyed no key".into());
    }
    app_is_gone(script, &tenant, his, "bob")?;
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![(FaultKind::CrashRestart, 40), (FaultKind::StalledHolder, 40)],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.apps_deleted == 0 {
        Err("no app's delete was answered".to_owned())
    } else if shown.gone_refused == 0 {
        Err("nothing was refused after an answered delete".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
