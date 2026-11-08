//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! A decision that reads a platform log names every log position it read. A binding names the claim it
//! commits under, in the cluster's log. A decision in a tenant's log, granted or refused, names the
//! position of that log it read, which is the log's tip: an older position, such as one kept in memory
//! across a change of holder, would name a state the decision did not hold against.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, agent_for, input, pair_input, person, rotate_input, scripted_then_under_faults, text, the_platform,
};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, IssuerAudience, LogPosition, PlatformAction, PlatformReply, field};
use temper_sim::{FaultKind, Options};

fn read_of(reply: &PlatformReply) -> &[LogPosition] {
    match reply {
        PlatformReply::Applied { read, .. }
        | PlatformReply::Found { read, .. }
        | PlatformReply::Refused { read, .. } => read,
    }
}

fn names_position(reply: &PlatformReply, log: &str, position: u64, what: &str) -> Result<(), Stop> {
    let named = read_of(reply)
        .iter()
        .any(|read| read.log == log && read.position == position);
    if named {
        Ok(())
    } else {
        Err(format!(
            "{what} read {log} at {position} and its reply names {:?}",
            read_of(reply)
        )
        .into())
    }
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    // A binding read the cluster's log for its claim.
    let pair = IssuerAudience {
        issuer: "https://acme.example/more".to_owned(),
        audience: "records".to_owned(),
    };
    let (claimed, bound) = script.bind(&tenant, &pair, true, false)?;
    let bound_reply = PlatformReply::Applied {
        position: bound.position,
        read: bound.read.clone(),
        made: bound.made.clone(),
    };
    names_position(&bound_reply, CLUSTER_LOG, claimed.position, "a binding")?;
    let tip = bound
        .position
        .checked_sub(1)
        .ok_or_else(|| Stop::Said("a binding after three others committed at position 0".to_owned()))?;
    names_position(&bound_reply, &tenant.log, tip, "a binding")?;

    // A read names the tip it read, across a change of holder too.
    for round in 0..3 {
        let tip = script
            .tip(&tenant.log)?
            .ok_or_else(|| Stop::Said("a tenant's log with bindings has no tip".to_owned()))?;
        let reply = script.ask(
            &tenant.log,
            &the_platform(),
            PlatformAction::ReadBinding,
            pair_input(&tenant.people),
        )?;
        names_position(&reply, &tenant.log, tip, "a read of a binding")?;
        match round {
            0 => script.holder_dies(&tenant.log)?,
            1 => script.holder_stalls(&tenant.log)?,
            _ => script.every_node_dies()?,
        }
    }

    // A decision that reads a binding's mark names the position, whichever way it goes.
    let tip = script
        .tip(&tenant.log)?
        .ok_or_else(|| Stop::Said("a tenant's log with bindings has no tip".to_owned()))?;
    let refused = script.ask(
        &tenant.log,
        &agent_for("ann", &tenant.plain),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("not_this"))]),
    )?;
    if !matches!(refused, PlatformReply::Refused { .. }) {
        return Err(format!("an agent under a binding that does not manage apps got {refused:?}").into());
    }
    names_position(&refused, &tenant.log, tip, "a refused create-app")?;
    let granted = script.ask(
        &tenant.log,
        &agent_for("ann", &tenant.managing),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("this_one"))]),
    )?;
    if !matches!(granted, PlatformReply::Applied { .. }) {
        return Err(format!("an agent under a binding that manages apps got {granted:?}").into());
    }
    names_position(&granted, &tenant.log, tip, "a granted create-app")?;

    // After a change of what it reads, the next decision names the new tip.
    script.applied(
        &tenant.log,
        &the_platform(),
        PlatformAction::RotateKeys,
        rotate_input(&tenant.people, 2),
    )?;
    let tip = script
        .tip(&tenant.log)?
        .ok_or_else(|| Stop::Said("a tenant's log with bindings has no tip".to_owned()))?;
    let after = script.ask(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::CreateApp,
        input([(field::READABLE_NAME, text("after_the_rotation"))]),
    )?;
    names_position(&after, &tenant.log, tip, "a create-app after a rotation")?;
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
    if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
