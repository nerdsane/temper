//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! An app's readable name is unique per the owner who installed it, so two people's "tracker" do not collide
//! in one tenant, and its owner may change it while its id stays. A rename moves no old reference: the id
//! goes on reaching the same app, and a later app under the old name has an id of its own.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, agent_for, get, input, person, scripted_then_under_faults, text, the_platform, user,
};
use crate::Ending;
use temper_kernel::platform::{AppId, PlatformAction, PlatformRefusal, PlatformReply, Value, app_in, app_value, field};
use temper_sim::Options;

fn reads_as(script: &mut Script, tenant: &TenantMade, app: AppId, readable: &str, owner: &str) -> Result<(), Stop> {
    let fact = script.found(
        &tenant.log,
        &the_platform(),
        PlatformAction::ReadApp,
        input([(field::APP, app_value(app))]),
    )?;
    if *get(&fact, field::READABLE_NAME)? != text(readable) {
        return Err(format!("the app named {readable} reads {fact:?}").into());
    }
    if *get(&fact, field::INSTALLING_OWNER)? != user(owner) {
        return Err(format!("{owner}'s app reads {fact:?}").into());
    }
    Ok(())
}

fn rename(app: AppId, readable: &str) -> Vec<(String, Value)> {
    input([(field::APP, app_value(app)), (field::READABLE_NAME, text(readable))])
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let ann = person("ann", &tenant.people);
    let bob = person("bob", &tenant.people);

    // Two owners, one name, and it is two apps.
    let (hers, _) = script.app(&tenant, &ann, "tracker")?;
    let (his, _) = script.app(&tenant, &bob, "tracker")?;
    if hers == his {
        return Err("two owners' apps of one name have one id".into());
    }
    reads_as(script, &tenant, hers, "tracker", "ann")?;
    reads_as(script, &tenant, his, "tracker", "bob")?;

    // One owner, one name, and the second is refused.
    let taken = script.refused(
        &tenant.log,
        &ann,
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("tracker"))]),
    )?;
    if taken != PlatformRefusal::NameTaken {
        return Err(format!("an owner's second tracker was refused as {taken:?}").into());
    }

    // Its owner renames it, and it is the same app.
    script.refused(&tenant.log, &bob, PlatformAction::RenameApp, rename(hers, "by_bob"))?;
    script.refused(
        &tenant.log,
        &agent_for("ann", &tenant.plain),
        PlatformAction::RenameApp,
        rename(hers, "by_an_upload"),
    )?;
    reads_as(script, &tenant, hers, "tracker", "ann")?;
    script.applied(&tenant.log, &ann, PlatformAction::RenameApp, rename(hers, "ledger"))?;
    reads_as(script, &tenant, hers, "ledger", "ann")?;
    script.applied(
        &tenant.log,
        &agent_for("ann", &tenant.managing),
        PlatformAction::RenameApp,
        rename(hers, "books"),
    )?;
    reads_as(script, &tenant, hers, "books", "ann")?;
    reads_as(script, &tenant, his, "tracker", "bob")?;

    // Nor may a rename take a name the owner has in use.
    let (other, _) = script.app(&tenant, &ann, "notes")?;
    let taken = script.refused(&tenant.log, &ann, PlatformAction::RenameApp, rename(other, "books"))?;
    if taken != PlatformRefusal::NameTaken {
        return Err(format!("a rename to a name in use was refused as {taken:?}").into());
    }

    // Whatever a later app is called, the id goes on reaching the app it always did.
    let later = script.ask(
        &tenant.log,
        &ann,
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("tracker"))]),
    )?;
    if let PlatformReply::Applied { made, .. } = &later
        && app_in(get(made, field::APP)?) == Some(hers)
    {
        return Err("a later app under an old name took the old app's id".into());
    }
    reads_as(script, &tenant, hers, "books", "ann")?;
    script.holder_dies(&tenant.log)?;
    reads_as(script, &tenant, hers, "books", "ann")?;
    reads_as(script, &tenant, his, "tracker", "bob")?;
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.apps_made == 0 {
        Err("no app was made".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
