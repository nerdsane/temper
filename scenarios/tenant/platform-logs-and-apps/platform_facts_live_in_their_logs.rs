//! covers = ["S-LOG-11"]
//! route = "dst"
//!
//! Facts that belong to no single app live in platform logs, one per tenant and one for the cluster, each
//! the log of one kernel-run actor. The cluster's holds every node join, the platform issuer recorded once
//! and the claims on issuer and audience pairs. A tenant's holds its issuer bindings, identity records
//! (not an index in memory, L2-093), vault metadata and app registry: each app's id, readable name,
//! installing owner, which never changes, and the imports that name it. Each is a commit of the one
//! schema, at the next position, and each is still there after every kind of holder change. Under faults,
//! every answered move is in every later restore, and no two answered moves share a position.
use super::load::{LOOK_STEPS, Shown};
use super::script::{
    Script, Stop, TenantMade, claim_input, get, holds, input, keys, keys_made, pair_input, person,
    scripted_then_under_faults, text, the_platform, user,
};
use crate::Ending;
use std::collections::BTreeMap;
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, IssuerAudience, Name, PlatformAction, PlatformRefusal, TenantId, Value, app_value, field,
    tenant_value,
};
use temper_sim::{FaultKind, Options};

const NODE: &str = "node-4";
const FIRST_ISSUER: &str = "https://operator.example/first";
const AN_IDENTITY: &str = "ann-principal";

/// What happens to a log's holder before a look at what the log still holds.
type Look = fn(&mut Script, &str) -> Result<(), Stop>;

/// The cluster's log: the platform issuer once, node joins, tenants and claims.
fn cluster_facts(script: &mut Script) -> Result<(), Stop> {
    let issuer = input([(field::ISSUER, text(FIRST_ISSUER)), (field::KEYS, keys(1))]);
    let recorded = script.applied(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::RecordPlatformIssuer,
        issuer,
    )?;
    if !holds(
        &script.commit_at(CLUSTER_LOG, recorded.position)?,
        field::ISSUER,
        &text(FIRST_ISSUER),
    ) {
        return Err("the first-start record does not hold the issuer it records".into());
    }
    script.refused(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::RecordPlatformIssuer,
        input([
            (field::ISSUER, text("https://operator.example/changed")),
            (field::KEYS, keys(2)),
        ]),
    )?;
    let joined = script.applied(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::JoinNode,
        input([(field::NODE, text(NODE)), (field::CERTIFICATE, text("cert-of-node-4"))]),
    )?;
    if !holds(
        &script.commit_at(CLUSTER_LOG, joined.position)?,
        field::NODE,
        &text(NODE),
    ) {
        return Err("a node's join is not in the cluster's log".into());
    }
    script.holder_dies(CLUSTER_LOG)?;
    let first = script.found(CLUSTER_LOG, &the_platform(), PlatformAction::ReadPlatformIssuer, vec![])?;
    if *get(&first, field::ISSUER)? != text(FIRST_ISSUER) {
        return Err(format!("the platform issuer reads {first:?}").into());
    }
    let node = script.found(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::ReadNode,
        input([(field::NODE, text(NODE))]),
    )?;
    if *get(&node, field::CERTIFICATE)? != text("cert-of-node-4") {
        return Err(format!("the joined node reads {node:?}").into());
    }
    Ok(())
}

/// A pair goes to one tenant, its claim is in the cluster's log, and its binding in that tenant's alone.
fn claims(script: &mut Script, one: &TenantMade, other: &TenantMade) -> Result<(), Stop> {
    let pair = IssuerAudience {
        issuer: "https://shared.example/".to_owned(),
        audience: "records".to_owned(),
    };
    let (claimed, bound) = script.bind(one, &pair, true, false)?;
    let claim_commit = script.commit_at(CLUSTER_LOG, claimed.position)?;
    if !holds(&claim_commit, field::ISSUER, &text(&pair.issuer))
        || !holds(&claim_commit, field::TENANT, &tenant_value(one.id))
    {
        return Err("a claim's commit does not name its pair and tenant".into());
    }
    if !holds(&script.commit_at(&one.log, bound.position)?, field::KEYS, &keys(1)) {
        return Err("a binding is not in its tenant's log".into());
    }
    let refused = script.refused(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::ClaimPair,
        claim_input(&pair, other.id),
    )?;
    if refused != PlatformRefusal::PairClaimed {
        return Err(format!("a second tenant's claim on a pair was refused as {refused:?}").into());
    }
    script.refused(
        CLUSTER_LOG,
        &the_platform(),
        PlatformAction::ClaimPair,
        claim_input(
            &IssuerAudience {
                issuer: "https://never.example/".to_owned(),
                audience: "records".to_owned(),
            },
            TenantId::new(0x5eed),
        ),
    )?;
    // A binding sits in its own tenant's log, and in no other's.
    script.refused(
        &other.log,
        &the_platform(),
        PlatformAction::ReadBinding,
        pair_input(&pair),
    )?;
    let in_the_cluster_log = script.commits(CLUSTER_LOG)?;
    if in_the_cluster_log
        .iter()
        .any(|commit| holds(commit, field::KEYS, &keys(1)) && commit.position == claimed.position)
    {
        return Err("a binding's keys went into the cluster's log".into());
    }
    Ok(())
}

fn read_app_named(script: &mut Script, log: &str, app: AppId) -> Result<BTreeMap<Name, Value>, Stop> {
    script.found(
        log,
        &the_platform(),
        PlatformAction::ReadApp,
        input([(field::APP, app_value(app))]),
    )
}

/// A tenant's log: identity records, vault metadata and the app registry.
fn tenant_facts(script: &mut Script, tenant: &TenantMade) -> Result<(), Stop> {
    let identity = script.applied(
        &tenant.log,
        &the_platform(),
        PlatformAction::RecordIdentity,
        input([
            (field::USER, user(AN_IDENTITY)),
            (field::ISSUER, text(&tenant.people.issuer)),
        ]),
    )?;
    if !holds(
        &script.commit_at(&tenant.log, identity.position)?,
        field::USER,
        &user(AN_IDENTITY),
    ) {
        return Err("an identity record is not in the tenant's log".into());
    }
    let vault = script.applied(
        &tenant.log,
        &the_platform(),
        PlatformAction::RecordVaultEntry,
        input([(field::HANDLE, text("db_password"))]),
    )?;
    let sealed = script.commit_at(&tenant.log, vault.position)?.outside_changes()?;
    if !sealed
        .iter()
        .any(|journaled| matches!(journaled.change(), OutsideChange::VaultSealed { handle } if handle.as_str() == "db_password"))
    {
        return Err("a vault entry's commit names no sealed handle".into());
    }
    // Two apps have their ids before either has a bundle, so each can import the other.
    let (first, made) = script.app(tenant, &person("ann", &tenant.people), "tracker")?;
    if keys_made(&script.commit_at(&tenant.log, made.position)?)?.is_empty() {
        return Err("a new app's commit made no data key".into());
    }
    if !holds(
        &script.commit_at(&tenant.log, made.position)?,
        field::APP,
        &app_value(first),
    ) {
        return Err("a new app's commit does not hold its id".into());
    }
    let (second, _) = script.app(tenant, &person("bob", &tenant.people), "ledger")?;
    for (imported, importer) in [(first, second), (second, first)] {
        script.applied(
            &tenant.log,
            &the_platform(),
            PlatformAction::RecordImport,
            input([
                (field::APP, app_value(imported)),
                (field::IMPORTER, app_value(importer)),
            ]),
        )?;
    }
    // The registry says who installed it, and a rename moves no fact but the name.
    script.applied(
        &tenant.log,
        &person("ann", &tenant.people),
        PlatformAction::RenameApp,
        input([(field::APP, app_value(first)), (field::READABLE_NAME, text("tracker2"))]),
    )?;
    let check = |fact: &BTreeMap<Name, Value>, owner: &str, importer: AppId| -> Result<(), Stop> {
        if *get(fact, field::INSTALLING_OWNER)? != user(owner) {
            return Err(format!("an app of {owner}'s reads {fact:?}").into());
        }
        if *get(fact, field::IMPORTED_BY)? != Value::List(vec![app_value(importer)]) {
            return Err(format!("an app's imports read {fact:?}").into());
        }
        Ok(())
    };
    let looks: [Look; 3] = [
        |script, log| script.holder_dies(log),
        |script, log| script.holder_stalls(log),
        |script, _| script.every_node_dies(),
    ];
    for look in looks {
        look(script, &tenant.log)?;
        let fact = read_app_named(script, &tenant.log, first)?;
        check(&fact, "ann", second)?;
        if *get(&fact, field::READABLE_NAME)? != text("tracker2") {
            return Err(format!("a renamed app reads {fact:?}").into());
        }
        check(&read_app_named(script, &tenant.log, second)?, "bob", first)?;
        let who = script.found(
            &tenant.log,
            &the_platform(),
            PlatformAction::ReadIdentity,
            input([(field::USER, user(AN_IDENTITY))]),
        )?;
        if *get(&who, field::ISSUER)? != text(&tenant.people.issuer) {
            return Err(format!("an identity reads {who:?}").into());
        }
        script.found(
            &tenant.log,
            &the_platform(),
            PlatformAction::ReadVaultEntry,
            input([(field::HANDLE, text("db_password"))]),
        )?;
        script.found(
            &tenant.log,
            &the_platform(),
            PlatformAction::ReadBinding,
            pair_input(&tenant.people),
        )?;
    }
    Ok(())
}

fn script(script: &mut Script) -> Result<(), Stop> {
    cluster_facts(script)?;
    let one = script.tenant("one")?;
    let other = script.tenant("other")?;
    claims(script, &one, &other)?;
    tenant_facts(script, &one)?;
    // What one tenant's log holds is not in another's.
    script.refused(
        &other.log,
        &the_platform(),
        PlatformAction::ReadIdentity,
        input([(field::USER, user(AN_IDENTITY))]),
    )?;
    script.refused(
        &other.log,
        &the_platform(),
        PlatformAction::ReadVaultEntry,
        input([(field::HANDLE, text("db_password"))]),
    )?;
    if script.heard.watch.restores_checked == 0 {
        return Err("no restore looked for an answered move: nothing tested".into());
    }
    Ok(())
}

fn options() -> Options {
    Options {
        steps: LOOK_STEPS,
        rates: vec![
            (FaultKind::StalledHolder, 60),
            (FaultKind::Takeover, 40),
            (FaultKind::NodeLost, 10),
        ],
        ..Options::default()
    }
}

fn enough(shown: &Shown) -> Result<(), String> {
    if shown.tenants_made == 0 {
        Err("no tenant was made".to_owned())
    } else if shown.bound == 0 {
        Err("no binding was answered".to_owned())
    } else if shown.apps_made == 0 {
        Err("no app was made".to_owned())
    } else if shown.restores_checked == 0 {
        Err("no restore looked for an answered move".to_owned())
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    scripted_then_under_faults(seed, script, options, enough)
}
