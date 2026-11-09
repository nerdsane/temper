//! covers = ["S-DOOR-03"]
//! route = "dst"
//!
//! A vault key resolves only in the scope it was written in, with no fallback to another app, another tenant, the
//! other scope or the platform (upstream falls back to platform secrets key by key). What a log says of a key and what
//! the store gives for it agree: a name nobody wrote in a scope is no such key there and no value, even with the same
//! name in the scope next door. A deleted app's keys are gone with it, and a tenant's come back with no later tenant,
//! since its id never does and the key that sealed them is destroyed (L2-010). The cluster's own log holds no key at
//! all.
use super::world::{AppMade, Canary, Going, Run, holds, person, run_with, the_platform};
use crate::Ending;
use temper_egress::vault::VaultFailed;
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformRefusal, PlatformReply};

const HANDLE: &str = "db_password";
const ONLY_A_USERS: &str = "personal_token";
const ANN: &str = "user-ann";
const BEA: &str = "user-bea";

/// No such key in this scope: not in the log, and not on the store at the version another scope's has.
fn is_no_such(run: &mut Run, app: &AppMade, (user, handle): (Option<&str>, &str), version: u64) -> Going<()> {
    let reason = run.refused(
        &app.log,
        &the_platform(),
        PlatformAction::ReadVaultEntry,
        app.key_input(user, handle),
    )?;
    holds(reason == PlatformRefusal::NoSuch, || {
        format!("a read of {handle} where it was not written was refused as {reason:?}")
    })?;
    let key = app.key(user, handle);
    let vault = run.vault();
    let failed = run.does_not_open(&vault, (&key, version), "nobody wrote it in this scope")?;
    holds(failed == VaultFailed::NoSuchValue, || {
        format!("{} that nobody wrote said {failed:?}", key.text())
    })
}

fn scenario(run: &mut Run) -> Going<()> {
    let first = run.tenant("first")?;
    let second = run.tenant("second")?;
    let (here, there) = (run.app(&first, "here")?, run.app(&first, "there")?);
    let abroad = run.app(&second, "abroad")?;
    let ann = person("ann", &first.people);
    let value = Canary::drawn(&mut run.rng, "scoped");
    let users_value = Canary::drawn(&mut run.rng, "users");
    run.never_lets_out(&value);
    run.never_lets_out(&users_value);

    // One app's key, in no other scope.
    let written = run.write_key(&ann, &here, (None, HANDLE), 0, &value)?;
    run.opens_as(&written, HANDLE, &value)?;
    holds(run.version_read(&here, None, HANDLE)? == written.version, || {
        "a log's version of a key is not the version its write said".to_owned()
    })?;
    is_no_such(run, &there, (None, HANDLE), written.version)?;
    is_no_such(run, &abroad, (None, HANDLE), written.version)?;
    is_no_such(run, &here, (Some(ANN), HANDLE), written.version)?;

    // One user's key, in no other scope.
    let users = run.write_key(&ann, &here, (Some(ANN), ONLY_A_USERS), 0, &users_value)?;
    run.opens_as(&users, ONLY_A_USERS, &users_value)?;
    is_no_such(run, &here, (None, ONLY_A_USERS), users.version)?;
    is_no_such(run, &here, (Some(BEA), ONLY_A_USERS), users.version)?;
    is_no_such(run, &there, (Some(ANN), ONLY_A_USERS), users.version)?;
    is_no_such(run, &abroad, (Some(ANN), ONLY_A_USERS), users.version)?;

    // The same name in another app is that app's own, and neither is the other's.
    let elsewhere_value = Canary::drawn(&mut run.rng, "elsewhere");
    run.never_lets_out(&elsewhere_value);
    let elsewhere = run.write_key(&ann, &there, (None, HANDLE), 0, &elsewhere_value)?;
    run.opens_as(&elsewhere, HANDLE, &elsewhere_value)?;
    run.opens_as(&written, HANDLE, &value)?;

    // The platform's own log holds no key: a tenant's name has no fallback there, and no write can put one there.
    for action in [PlatformAction::ReadVaultEntry, PlatformAction::WriteVaultKey] {
        let reply = run.ask(CLUSTER_LOG, &the_platform(), action, here.write_input(None, HANDLE, 0))?;
        holds(matches!(reply, PlatformReply::Refused { .. }), || {
            format!("{} on the cluster's log got {reply:?}", action.word())
        })?;
    }

    // A deleted app takes its keys with it: the log says gone, and the key that sealed them is destroyed.
    let (deleted, _) = run.applied(
        &there.log,
        &ann,
        PlatformAction::DeleteApp,
        super::world::input([(
            temper_kernel::platform::field::APP,
            temper_kernel::platform::app_value(there.id),
        )]),
    )?;
    let changes = deleted.outside_changes()?;
    let destroyed = changes
        .iter()
        .find(|one| matches!(one.change(), OutsideChange::KeyDestroyed { .. }));
    let Some(destroyed) = destroyed else {
        return Err("a deleted app's commit destroys no key".to_owned().into());
    };
    let vault = run.vault();
    let mut done = false;
    for _ in 0..16 {
        if let Some(Ok(())) = run.sim.run_task(vault.destroy_key(destroyed), &mut run.checks)? {
            done = true;
            break;
        }
    }
    holds(done, || "destroying a deleted app's key never ended".to_owned())?;
    let reason = run.refused(
        &there.log,
        &the_platform(),
        PlatformAction::ReadVaultEntry,
        there.key_input(None, HANDLE),
    )?;
    holds(reason == PlatformRefusal::Gone, || {
        format!("a read of a deleted app's key was refused as {reason:?}")
    })?;
    let fresh = run.vault();
    run.does_not_open(
        &fresh,
        (&elsewhere.key, elsewhere.version),
        "its app and its key are gone",
    )?;
    // A tenant's other app is as it was.
    run.opens_as(&written, HANDLE, &value)?;

    // A tenant deleted and another made after it share nothing: no id and no key.
    let gone = run.tenant("gone")?;
    let gone_app = run.app(&gone, "gone_app")?;
    let gone_value = Canary::drawn(&mut run.rng, "gone");
    run.never_lets_out(&gone_value);
    run.write_key(&person("ann", &gone.people), &gone_app, (None, HANDLE), 0, &gone_value)?;
    let (ended, _) = run.applied(&gone.log, &the_platform(), PlatformAction::DeleteTenant, vec![])?;
    let changes = ended.outside_changes()?;
    holds(
        changes
            .iter()
            .any(|one| matches!(one.change(), OutsideChange::KeyDestroyed { .. })),
        || "a deleted tenant's commit destroys no key".to_owned(),
    )?;
    let later = run.tenant("later")?;
    holds(later.id != gone.id && later.log != gone.log, || {
        "a later tenant has a deleted tenant's id".to_owned()
    })?;
    let later_app = run.app(&later, "gone_app")?;
    is_no_such(run, &later_app, (None, HANDLE), 1)?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
