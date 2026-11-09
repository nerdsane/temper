//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! Who may ask what of a platform log is one closed table, and every cell of it holds: each action the kernel has
//! against each kind of caller, on the log that takes it and on the log that does not. A caller the table does not name is refused
//! as not allowed and its log is as it was, whatever it sends. A caller the table names gets past the table, and the
//! input here, which no move takes, is what stops it, so nothing changes either way. Who counts as the platform, a
//! person or an agent comes from the principal and the marks of the binding it was verified under: a person under a
//! binding that does not sign people in is no person, an agent under one that does not manage apps is no agent, and
//! a principal that names itself the platform while it was verified under a tenant's binding is not it.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Caller, Script, Stop, agent_for, agent_for_nobody, an_app, anonymous, input, number, person,
    scripted_then_under_faults, the_platform,
};
use crate::Ending;
use temper_kernel::platform::{
    CLUSTER_LOG, CallerKind, IssuerAudience, OpaqueId, PlatformAction, PlatformRefusal, PlatformReply, Principal,
};
use temper_sim::Options;

/// Who the table reads a caller as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Platform,
    Person,
    Agent,
    Nobody,
}

/// What the table says of an action: whether the cluster's log takes it, whether a tenant's log does, and who may ask
/// it. It has no wildcard, so an action the kernel gains does not build until it has its row here.
const fn cell(action: PlatformAction) -> (bool, bool, &'static [Who]) {
    match action {
        PlatformAction::RecordPlatformIssuer
        | PlatformAction::ReadPlatformIssuer
        | PlatformAction::JoinNode
        | PlatformAction::ReadNode
        | PlatformAction::CreateTenant
        | PlatformAction::ReadTenants
        | PlatformAction::ClaimPair
        | PlatformAction::ResolveIssuer => (true, false, &[Who::Platform]),
        PlatformAction::ReadCommit => (true, true, &[Who::Platform]),
        PlatformAction::BindIssuer
        | PlatformAction::RotateKeys
        | PlatformAction::ReadBinding
        | PlatformAction::RecordIdentity
        | PlatformAction::ReadIdentity
        | PlatformAction::RevokeIdentity
        | PlatformAction::RecordVaultEntry
        | PlatformAction::ReadVaultEntry
        | PlatformAction::ReadApp
        | PlatformAction::ReadApps
        | PlatformAction::ReadAppNamed
        | PlatformAction::RecordImport
        | PlatformAction::DeleteTenant
        | PlatformAction::ReadStanding => (false, true, &[Who::Platform]),
        PlatformAction::CreateApp | PlatformAction::RenameApp | PlatformAction::ReadAppToChange => {
            (false, true, &[Who::Person, Who::Agent])
        }
        PlatformAction::DeleteApp => (false, true, &[Who::Platform, Who::Person, Who::Agent]),
        PlatformAction::EraseUser | PlatformAction::WriteVaultKey => (false, true, &[Who::Platform, Who::Person]),
    }
}

/// A key no move takes, so a caller the table lets by goes no further than its input.
fn nothing_it_takes() -> Vec<(String, temper_kernel::platform::Value)> {
    input([("no_move_takes_this", number(1))])
}

fn holds_for(
    script: &mut Script,
    log: &str,
    (caller, who): (&Caller, Who),
    (action, on_this_log, may_ask): (PlatformAction, bool, &[Who]),
) -> Result<(), Stop> {
    let let_by = on_this_log && may_ask.contains(&who);
    let before = script.commits(log)?.len();
    let reply = script.ask(log, caller, action, nothing_it_takes())?;
    let after = script.commits(log)?.len();
    if before != after {
        return Err(Stop::Said(format!(
            "{} by {who:?} on {log} with nothing it takes took its log from {before} to {after} commits",
            action.word()
        )));
    }
    match (&reply, let_by) {
        (
            PlatformReply::Refused {
                reason: PlatformRefusal::NotAllowed,
                ..
            },
            false,
        )
        | (
            PlatformReply::Refused {
                reason: PlatformRefusal::BadInput { .. },
                ..
            },
            true,
        ) => Ok(()),
        _ => Err(Stop::Said(format!(
            "{} by {who:?} on {log}: the table says {}, and it answered {reply:?}",
            action.word(),
            if let_by { "it gets past it" } else { "not allowed" }
        ))),
    }
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let the_platform_under = |pair: &IssuerAudience| Caller {
        principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
        verified_under: Some(pair.clone()),
    };
    let unknown = IssuerAudience {
        issuer: "https://nobody.example/none".to_owned(),
        audience: "records".to_owned(),
    };
    let callers = [
        (the_platform(), Who::Platform),
        (person("ann", &tenant.people), Who::Person),
        (agent_for("ann", &tenant.managing), Who::Agent),
        // Each of these says more than its binding lets it be.
        (person("ann", &tenant.managing), Who::Nobody),
        (person("ann", &tenant.plain), Who::Nobody),
        (person("ann", &unknown), Who::Nobody),
        (agent_for("ann", &tenant.people), Who::Nobody),
        (agent_for("ann", &tenant.plain), Who::Nobody),
        (agent_for("ann", &unknown), Who::Nobody),
        (agent_for_nobody(&tenant.managing), Who::Nobody),
        (the_platform_under(&tenant.people), Who::Nobody),
        (an_app(&tenant.managing), Who::Nobody),
        (anonymous(), Who::Nobody),
    ];
    for action in PlatformAction::ALL {
        let (on_the_cluster_log, on_a_tenant_log, may_ask) = cell(action);
        for (caller, who) in &callers {
            // On the cluster's log, no binding of it can say anything: only the platform's own credential reads there.
            let on_cluster = if *who == Who::Platform {
                Who::Platform
            } else {
                Who::Nobody
            };
            holds_for(
                script,
                CLUSTER_LOG,
                (caller, on_cluster),
                (action, on_the_cluster_log, may_ask),
            )?;
            holds_for(script, &tenant.log, (caller, *who), (action, on_a_tenant_log, may_ask))?;
        }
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
