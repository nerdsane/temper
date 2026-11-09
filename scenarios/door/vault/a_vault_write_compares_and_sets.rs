//! covers = ["S-DOOR-03"]
//! route = "dst"
//!
//! A vault write is by compare-and-set. In v1 a vault PUT was a blind upsert (L2-150). A write that compares against
//! the version it read commits, and one that compares against any other is refused for what the key is at, changes
//! nothing and seals nothing, on both of two writers racing, when no one has written yet, and after a holder of the
//! log is replaced. The platform's older record of an entry can't write over a key either. A write sent again under its
//! key gets the first answer and moves nothing. What opens is always the value of the last answered write.
use super::world::{Canary, Going, Run, holds, person, run_with, the_platform};
use crate::Ending;
use temper_kernel::platform::{PlatformAction, PlatformRefusal, PlatformReply, PlatformRequest};
use temper_sim::Step;

const HANDLE: &str = "db_password";
const LEASE_PASSED_MS: u64 = 25_000;

fn is_stale_at(reason: &PlatformRefusal, version: u64) -> bool {
    *reason == PlatformRefusal::StaleVersion { current: version }
}

fn scenario(run: &mut Run) -> Going<()> {
    let tenant = run.tenant("acme")?;
    let app = run.app(&tenant, "records")?;
    let ann = person("ann", &tenant.people);
    let values: Vec<Canary> = ["one", "two", "three", "four", "five"]
        .into_iter()
        .map(|called| Canary::drawn(&mut run.rng, called))
        .collect();
    for value in &values {
        run.never_lets_out(value);
    }
    let [one, two, three, four, five] = values.as_slice() else {
        return Err("five values were drawn".to_owned().into());
    };

    // Nothing there yet: only a write that compares against nothing goes in.
    let reason = run.refused(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        app.write_input(None, HANDLE, 7),
    )?;
    holds(is_stale_at(&reason, 0), || {
        format!("a write comparing against a version of a key with none was refused as {reason:?}")
    })?;
    let first = run.write_key(&ann, &app, (None, HANDLE), 0, one)?;
    run.opens_as(&first, HANDLE, one)?;

    // A write that read nothing, or that has no compare at all, can't go over it.
    let reason = run.refused(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        app.write_input(None, HANDLE, 0),
    )?;
    holds(is_stale_at(&reason, first.version), || {
        format!(
            "a blind write over a key at {} was refused as {reason:?}",
            first.version
        )
    })?;
    let reason = run.refused(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        app.key_input(None, HANDLE),
    )?;
    holds(matches!(reason, PlatformRefusal::BadInput { .. }), || {
        format!("a write that compares against nothing was refused as {reason:?}")
    })?;
    let blind = run.refused(
        &tenant.log,
        &the_platform(),
        PlatformAction::RecordVaultEntry,
        app.key_input(None, HANDLE),
    )?;
    holds(!matches!(blind, PlatformRefusal::NotAllowed), || {
        format!("the platform's record of an entry over a key was refused as {blind:?}, as if it could not ask")
    })?;
    run.opens_as(&first, HANDLE, one)?;

    // The one that read the version goes in, and one that read the older does not.
    let second = run.write_key(&ann, &app, (None, HANDLE), first.version, two)?;
    holds(second.version > first.version, || {
        format!("a write at {} came after one at {}", second.version, first.version)
    })?;
    run.opens_as(&second, HANDLE, two)?;
    let reason = run.refused(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        app.write_input(None, HANDLE, first.version),
    )?;
    holds(is_stale_at(&reason, second.version), || {
        format!("a write comparing against an old version was refused as {reason:?}")
    })?;

    // Two writers read the same version and race: one goes in, and the other hears what the key is now.
    let replies = run.at_once(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        [
            app.write_input(None, HANDLE, second.version),
            app.write_input(None, HANDLE, second.version),
        ],
    )?;
    let positions: Vec<u64> = replies
        .iter()
        .filter_map(|reply| match reply {
            PlatformReply::Applied { position, .. } => Some(*position),
            _ => None,
        })
        .collect();
    let [won] = positions.as_slice() else {
        return Err(format!("two writers raced on one version, and got {replies:?}").into());
    };
    holds(
        replies.iter().any(|reply| {
            matches!(reply,
            PlatformReply::Refused { reason, .. } if is_stale_at(reason, *won))
        }),
        || format!("the loser of a race heard {replies:?}"),
    )?;
    let commit = run.commit_at(&tenant.log, *won)?;
    let third = run.seal_on_its_word(&commit, HANDLE, three)?;
    run.opens_as(&third, HANDLE, three)?;

    // A write sent again under its key gets the first answer, and neither commits nor moves the version.
    let request = PlatformRequest {
        key: 9_000_000,
        action: PlatformAction::WriteVaultKey,
        input: app.write_input(None, HANDLE, third.version),
        principal: ann.principal.clone(),
        verified_under: ann.verified_under.clone(),
    };
    let once = run.ask_as_written(&tenant.log, &request)?;
    let PlatformReply::Applied { position, .. } = once else {
        return Err(format!("a write comparing against the last version got {once:?}").into());
    };
    let before = run.commits(&tenant.log)?.len();
    let twice = run.ask_as_written(&tenant.log, &request)?;
    let PlatformReply::Applied { position: again, .. } = twice else {
        return Err(format!("a write sent again got {twice:?}").into());
    };
    holds(position == again, || {
        format!("a write sent again answered {again} after {position}")
    })?;
    let after = run.commits(&tenant.log)?.len();
    holds(before == after, || {
        format!("a write sent again took the log from {before} commits to {after}")
    })?;
    let commit = run.commit_at(&tenant.log, position)?;
    let fourth = run.seal_on_its_word(&commit, HANDLE, four)?;
    run.opens_as(&fourth, HANDLE, four)?;

    // The compare holds across a new holder of the log, whose fold is all it has.
    run.faults_over()?;
    if let Some(holder) = run.holder(&tenant.log)? {
        run.sim.apply(Step::Crash(holder), &mut run.checks)?;
        let others: Vec<u64> = [1, 2, 3].into_iter().filter(|other| *other != holder).collect();
        run.sim.pass(LEASE_PASSED_MS, &others, &mut run.checks)?;
        run.sim.apply(Step::Boot(holder), &mut run.checks)?;
        run.sim.drive(&mut run.checks, |_| true, |_| false)?;
    }
    holds(run.version_read(&app, None, HANDLE)? == fourth.version, || {
        "a new holder read another version than the last write's".to_owned()
    })?;
    let reason = run.refused(
        &tenant.log,
        &ann,
        PlatformAction::WriteVaultKey,
        app.write_input(None, HANDLE, third.version),
    )?;
    holds(is_stale_at(&reason, fourth.version), || {
        format!("after a new holder a stale write was refused as {reason:?}")
    })?;
    let fifth = run.write_key(&ann, &app, (None, HANDLE), fourth.version, five)?;
    run.opens_as(&fifth, HANDLE, five)?;
    run.look_at_everything()
}

pub fn run(seed: u64) -> Ending {
    run_with(seed, scenario)
}
