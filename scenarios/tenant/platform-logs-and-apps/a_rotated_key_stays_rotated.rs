//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! A restart must not bring a rotated key back (L2-103). An issuer's binding is a record of the tenant's
//! platform log, so each rotation is a commit there, and whatever happens to the log's holder after the
//! answer, by a death, a stall past its lease or every node going at once, the keys read next are the
//! rotation's. A table beside the log would keep what it held before the log moved on.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, get, holds, keys, pair_input, rotate_input, scripted_then_under_faults, the_platform,
};
use crate::Ending;
use temper_kernel::platform::{PlatformAction, Value, field};
use temper_sim::{FaultKind, Options};

fn keys_are(script: &mut Script, tenant: &TenantMade, version: u64) -> Result<(), Stop> {
    let fact = script.found(
        &tenant.log,
        &the_platform(),
        PlatformAction::ReadBinding,
        pair_input(&tenant.people),
    )?;
    let read = get(&fact, field::KEYS)?;
    if *read != keys(version) {
        return Err(format!("the binding reads {read:?}, and the last answered rotation gave k{version}").into());
    }
    if *get(&fact, field::SIGNS_PEOPLE_IN)? != Value::Bool(true) {
        return Err("a rotation lost the binding's mark".into());
    }
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    keys_are(script, &tenant, 1)?;
    for version in 2..=4 {
        let rotated = script.applied(
            &tenant.log,
            &the_platform(),
            PlatformAction::RotateKeys,
            rotate_input(&tenant.people, version),
        )?;
        let commit = script.commit_at(&tenant.log, rotated.position)?;
        if !holds(&commit, field::KEYS, &keys(version)) {
            return Err(format!("the commit of rotation k{version} does not hold its keys").into());
        }
        keys_are(script, &tenant, version)?;
        match version {
            2 => script.holder_dies(&tenant.log)?,
            3 => script.holder_stalls(&tenant.log)?,
            _ => script.every_node_dies()?,
        }
        keys_are(script, &tenant, version)?;
    }
    if script.heard.watch.restores_checked == 0 {
        return Err("no restore looked for an answered rotation: nothing tested".into());
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![
            (FaultKind::CrashRestart, 40),
            (FaultKind::CrashInCommit, 20),
            (FaultKind::StalledHolder, 40),
        ],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.rotated == 0 {
        Err("no rotation was answered".to_owned())
    } else if shown.keys_read_after_rotation == 0 {
        Err("no binding was read after a rotation was answered".to_owned())
    } else if shown.restores_checked == 0 {
        Err("no restore looked for an answered move".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
