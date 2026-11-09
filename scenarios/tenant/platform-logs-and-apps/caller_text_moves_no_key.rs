//! covers = ["S-TENANT-09"]
//! route = "dst"
//!
//! Every store and object key is built from scope ids, so no caller text, a slash or a dot segment above all,
//! can move a key into another scope (L2-L02; nerdsane F-11; upstream lead 30). What a caller may name here, a
//! readable name, an issuer, an audience, a vault handle, goes in values and never in a key. So no row's key
//! on any node, no actor's name and no key table id holds any of it, and it can't reach another scope's
//! facts. A name of this kind may be refused or kept as written, and either way the app's id is its own.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, bind_input, claim_input, get, input, keys_made, pair_input, person, scripted_then_under_faults, text,
    the_platform, users_vault_input, vault_input, vault_keys_sealed,
};
use crate::Ending;
use temper_kernel::platform::{CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformReply, app_in, app_value, field};
use temper_sim::Options;

/// Each holds this, so anything of it that reached a key can be found.
const MARK: &str = "escape";
const HOSTILE: [&str; 6] = [
    "../../escape",
    "escape/../..",
    "..%2f..%2fescape",
    "./escape",
    "..\\..\\escape",
    "/escape/commit",
];

/// A vault key a commit journals names nothing a caller wrote as a path. Its one user's id goes in hex.
fn sealed_key_holds_no_caller_text(script: &mut Script, log: &str, position: u64) -> Result<(), Stop> {
    for key in vault_keys_sealed(&script.commit_at(log, position)?)? {
        let text = key.text();
        if text.contains(MARK) || text.contains("..") || text.contains('\\') {
            return Err(format!("a vault key holds a caller's text: {text}").into());
        }
    }
    Ok(())
}

/// No key, actor or stored name holds what a caller wrote.
fn no_key_holds_caller_text(script: &Script) -> Result<(), Stop> {
    let world = script.sim.world();
    for node in world.nodes() {
        for actor in node.actors() {
            if actor.contains(MARK) || actor.contains('/') || actor.contains("..") {
                return Err(format!("node {} holds an actor named {actor}", node.id()).into());
            }
            for (key, _) in node.rows(&actor, b"")?.unwrap_or_default() {
                let key = String::from_utf8_lossy(&key);
                if key.contains(MARK) {
                    return Err(format!("{actor} has a row under {key}").into());
                }
            }
        }
    }
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    let tenant = script.tenant("acme")?;
    let other = script.tenant("other")?;
    let (kept, _) = script.app(&other, &person("ann", &other.people), "kept")?;
    let ann = person("ann", &tenant.people);
    let (own, _) = script.app(&tenant, &ann, "own")?;

    for hostile in HOSTILE {
        // As a readable name.
        let reply = script.ask(
            &tenant.log,
            &ann,
            PlatformAction::CreateApp,
            input([(field::READABLE_NAME, text(hostile))]),
        )?;
        if let PlatformReply::Applied { position, made, .. } = &reply {
            let app = app_in(get(made, field::APP)?).ok_or_else(|| Stop::Said(format!("{made:?} names no app")))?;
            if app_value(app) == text(hostile) {
                return Err(format!("an app's id is the name {hostile}").into());
            }
            for key in keys_made(&script.commit_at(&tenant.log, *position)?)? {
                if key.text().contains(MARK) {
                    return Err(format!("a key's id holds a caller's name: {}", key.text()).into());
                }
            }
            let fact = script.found(
                &tenant.log,
                &the_platform(),
                PlatformAction::ReadApp,
                input([(field::APP, app_value(app))]),
            )?;
            if *get(&fact, field::READABLE_NAME)? != text(hostile) {
                return Err(format!("the name {hostile} came back as {fact:?}").into());
            }
        }
        no_key_holds_caller_text(script)?;

        // As an issuer and an audience, and as a vault handle.
        let pair = IssuerAudience {
            issuer: format!("https://acme.example/{hostile}"),
            audience: hostile.to_owned(),
        };
        let claimed = script.ask(
            CLUSTER_LOG,
            &the_platform(),
            PlatformAction::ClaimPair,
            claim_input(&pair, tenant.id),
        )?;
        if let PlatformReply::Applied { position, .. } = claimed {
            script.ask(
                &tenant.log,
                &the_platform(),
                PlatformAction::BindIssuer,
                bind_input(&pair, 1, true, false, position),
            )?;
        }
        no_key_holds_caller_text(script)?;
        let handle = script.ask(
            &tenant.log,
            &the_platform(),
            PlatformAction::RecordVaultEntry,
            vault_input(own, hostile),
        )?;
        if let PlatformReply::Applied { position, .. } = handle {
            sealed_key_holds_no_caller_text(script, &tenant.log, position)?;
        }
        no_key_holds_caller_text(script)?;
        // A user's id is the caller's text too, and a key may be scoped to it.
        let for_a_user = script.applied(
            &tenant.log,
            &the_platform(),
            PlatformAction::RecordVaultEntry,
            users_vault_input(own, hostile, "db_password"),
        )?;
        sealed_key_holds_no_caller_text(script, &tenant.log, for_a_user.position)?;
        no_key_holds_caller_text(script)?;

        // None of it reached the other tenant, whose facts read as they did.
        let fact = script.found(
            &other.log,
            &the_platform(),
            PlatformAction::ReadApp,
            input([(field::APP, app_value(kept))]),
        )?;
        if *get(&fact, field::READABLE_NAME)? != text("kept") {
            return Err(format!("another tenant's app reads {fact:?}").into());
        }
    }

    // The same after a restore, in what a holder comes back with.
    script.every_node_dies()?;
    script.found(
        &tenant.log,
        &the_platform(),
        PlatformAction::ReadBinding,
        pair_input(&tenant.people),
    )?;
    no_key_holds_caller_text(script)?;
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_made == 0 {
        Err("no tenant was made".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
