//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! An app's id comes from a create-app move in the tenant's platform log, before its first bundle, made by a
//! person or by an agent for a person under a binding that manages apps, and that person is its first owner.
//! No input names an owner, so a credential acting for one person can't make another the owner, and a platform
//! credential can't make an app for someone by naming them. Whatever is refused makes no id and no row.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Caller, Script, Stop, TenantMade, agent_for, agent_for_nobody, an_app, anonymous, get, input, keys_made, person,
    scripted_then_under_faults, text, the_platform, user,
};
use crate::Ending;
use temper_kernel::platform::{AppId, PlatformAction, app_value, field};
use temper_sim::{FaultKind, Options};

fn create(readable: &str) -> Vec<(String, temper_kernel::platform::Value)> {
    input([(field::READABLE_NAME, text(readable))])
}
fn naming_owner(readable: &str, owner: &str) -> Vec<(String, temper_kernel::platform::Value)> {
    input([(field::READABLE_NAME, text(readable)), ("owner", user(owner))])
}

fn first_owner_is(script: &mut Script, tenant: &TenantMade, app: AppId, owner: &str) -> Result<(), Stop> {
    let fact = script.found(
        &tenant.log,
        &the_platform(),
        PlatformAction::ReadApp,
        input([(field::APP, app_value(app))]),
    )?;
    if *get(&fact, field::INSTALLING_OWNER)? == user(owner) {
        Ok(())
    } else {
        Err(format!("{owner} made an app that reads {fact:?}").into())
    }
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let other = script.tenant("other")?;

    // A person makes one, and is its first owner, before any bundle.
    let (his, made) = script.app(&tenant, &person("ann", &tenant.people), "hers")?;
    first_owner_is(script, &tenant, his, "ann")?;
    if keys_made(&script.commit_at(&tenant.log, made.position)?)?.is_empty() {
        return Err("a new app's commit made no data key".into());
    }

    // An agent under a binding that manages apps makes one for the person it acts for.
    let (agents, _) = script.app(&tenant, &agent_for("bob", &tenant.managing), "bobs")?;
    first_owner_is(script, &tenant, agents, "bob")?;
    if agents == his {
        return Err("two apps have one id".into());
    }

    // Each of these is refused, with no id made and no row added.
    let refused: [(Caller, Vec<(String, _)>); 9] = [
        // An agent under a binding that does not manage apps.
        (agent_for("bob", &tenant.plain), create("no_a")),
        // An agent for no person, and an app, and no one at all.
        (agent_for_nobody(&tenant.managing), create("no_b")),
        (an_app(&tenant.managing), create("no_c")),
        (anonymous(), create("no_d")),
        // The platform has no person behind it, whoever it names.
        (the_platform(), create("no_e")),
        (the_platform(), naming_owner("no_f", "ann")),
        // A credential acting for one person can't make another the owner.
        (person("ann", &tenant.people), naming_owner("no_g", "bob")),
        (agent_for("bob", &tenant.managing), naming_owner("no_h", "ann")),
        // A credential from another tenant's issuer acts in that tenant and nowhere else.
        (person("ann", &other.people), create("no_i")),
    ];
    for (who, ask) in refused {
        script.refused(&tenant.log, &who, PlatformAction::CreateApp, ask)?;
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
    if shown.apps_made == 0 {
        Err("no app was made".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
