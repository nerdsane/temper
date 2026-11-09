//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! What a platform log records once it records once: its issuer, a node's join, a person's identity. A second ask is
//! refused as already recorded, and what the first said is still what it says, so nothing that asks after can replace
//! a key the cluster trusts, a node's certificate or who a person is. Reads of what was never recorded are told so.
use super::load::{LOOK_STEPS, Shown};
use super::script::{Script, Stop, get, input, keys, scripted_then_under_faults, text, the_platform, user};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformRefusal, field};
use temper_sim::Options;

fn already(
    script: &mut Script,
    log: &str,
    action: PlatformAction,
    keys: Vec<(String, temper_kernel::platform::Value)>,
) -> Result<(), Stop> {
    let reason = script.refused(log, &the_platform(), action, keys)?;
    if reason == PlatformRefusal::AlreadyRecorded {
        Ok(())
    } else {
        Err(Stop::Said(format!(
            "a second {} was refused for {reason:?}",
            action.word()
        )))
    }
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let platform = the_platform();
    let issuer = |name: &str, version: u64| input([(field::ISSUER, text(name)), (field::KEYS, keys(version))]);
    script.applied(
        CLUSTER_LOG,
        &platform,
        PlatformAction::RecordPlatformIssuer,
        issuer("https://first.example", 1),
    )?;
    already(
        script,
        CLUSTER_LOG,
        PlatformAction::RecordPlatformIssuer,
        issuer("https://second.example", 2),
    )?;
    let held = script.found(CLUSTER_LOG, &platform, PlatformAction::ReadPlatformIssuer, vec![])?;
    if get(&held, field::ISSUER)? != &text("https://first.example") {
        return Err(Stop::Said(format!(
            "a refused second issuer changed the first: {held:?}"
        )));
    }

    let join =
        |node: &str, certificate: &str| input([(field::NODE, text(node)), (field::CERTIFICATE, text(certificate))]);
    let read_node = |node: &str| input([(field::NODE, text(node))]);
    let reason = script.refused(CLUSTER_LOG, &platform, PlatformAction::ReadNode, read_node("alpha"))?;
    if reason != PlatformRefusal::NoSuch {
        return Err(Stop::Said(format!("a node that never joined read as {reason:?}")));
    }
    script.applied(
        CLUSTER_LOG,
        &platform,
        PlatformAction::JoinNode,
        join("alpha", "its certificate"),
    )?;
    already(
        script,
        CLUSTER_LOG,
        PlatformAction::JoinNode,
        join("alpha", "another certificate"),
    )?;
    let held = script.found(CLUSTER_LOG, &platform, PlatformAction::ReadNode, read_node("alpha"))?;
    if get(&held, field::CERTIFICATE)? != &text("its certificate") {
        return Err(Stop::Said(format!("a refused second join changed the first: {held:?}")));
    }

    let tenant = script.tenant("acme")?;
    let identity = |issuer: &str| input([(field::USER, user("ann")), (field::ISSUER, text(issuer))]);
    script.applied(
        &tenant.log,
        &platform,
        PlatformAction::RecordIdentity,
        identity(&tenant.people.issuer),
    )?;
    already(
        script,
        &tenant.log,
        PlatformAction::RecordIdentity,
        identity("https://another.example"),
    )?;
    let held = script.found(
        &tenant.log,
        &platform,
        PlatformAction::ReadIdentity,
        input([(field::USER, user("ann"))]),
    )?;
    if get(&held, field::ISSUER)? != &text(&tenant.people.issuer) {
        return Err(Stop::Said(format!(
            "a refused second identity changed the first: {held:?}"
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
    if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
