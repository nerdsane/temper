//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! Who may do what in a platform log is one closed table. Only the platform binds an issuer, rotates one
//! or asks the cluster's log for anything that changes it. A person erases themselves, or the platform
//! does at the tenant's request. Anyone else is refused, and the log is as it was.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Caller, Script, Stop, agent_for, agent_for_nobody, an_app, anonymous, bind_input, claim_input, input,
    keys_destroyed, person, rotate_input, scripted_then_under_faults, text, the_platform, user,
};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, IssuerAudience, PlatformAction, field};
use temper_sim::Options;

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let others: [Caller; 5] = [
        person("ann", &tenant.people),
        agent_for("ann", &tenant.managing),
        agent_for_nobody(&tenant.managing),
        an_app(&tenant.managing),
        anonymous(),
    ];
    let pair = IssuerAudience {
        issuer: "https://acme.example/own".to_owned(),
        audience: "records".to_owned(),
    };
    for who in &others {
        script.refused(CLUSTER_LOG, who, PlatformAction::CreateTenant, vec![])?;
        script.refused(
            CLUSTER_LOG,
            who,
            PlatformAction::JoinNode,
            input([(field::NODE, text("rogue")), (field::CERTIFICATE, text("rogue"))]),
        )?;
        script.refused(
            CLUSTER_LOG,
            who,
            PlatformAction::ClaimPair,
            claim_input(&pair, tenant.id),
        )?;
        script.refused(
            &tenant.log,
            who,
            PlatformAction::BindIssuer,
            bind_input(&pair, 1, true, true, 0),
        )?;
        script.refused(
            &tenant.log,
            who,
            PlatformAction::RotateKeys,
            rotate_input(&tenant.people, 9),
        )?;
    }
    // A person erases themselves, and no one else may but the platform.
    let erase = |id: &str| input([(field::USER, user(id))]);
    for (who, target) in [
        (person("ann", &tenant.people), "bob"),
        (agent_for("bob", &tenant.managing), "bob"),
        (an_app(&tenant.managing), "bob"),
        (anonymous(), "bob"),
    ] {
        script.refused(&tenant.log, &who, PlatformAction::EraseUser, erase(target))?;
    }
    let by_herself = script.applied(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::EraseUser,
        erase("ann"),
    )?;
    if keys_destroyed(&script.commit_at(&tenant.log, by_herself.position)?)?.is_empty() {
        return Err("an erasure's commit destroyed no key".into());
    }
    let by_the_platform = script.applied(&tenant.log, &the_platform(), PlatformAction::EraseUser, erase("bob"))?;
    if keys_destroyed(&script.commit_at(&tenant.log, by_the_platform.position)?)?.is_empty() {
        return Err("an erasure's commit destroyed no key".into());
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
    if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
