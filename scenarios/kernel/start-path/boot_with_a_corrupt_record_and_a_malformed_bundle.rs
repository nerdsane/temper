//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! One tenant's bad row stopped serve for all (L2-188), an install panicked holding the global lock (L2-187), one
//! unreadable record left its type's healthy records unarmed (L2-053), and one failing app held the rest down.
//!
//! The cluster boots with one corrupt record, one malformed bundle and one app whose start panics, the bad ones asked
//! for first. The record goes bad where a stored record can with every node down: the bucket's copy of its files rots,
//! so no restore of it can read them.
//!
//! Each failure stays in its actor or app and is a typed status there. Every other actor of the corrupt record's app
//! serves and its timer fires, as do the apps beside the bad ones, in this tenant and another, each ready on its own.
//! An app stands as its control actor does: the malformed app and the panicking one have failed, and the corrupt
//! record's app, whose control actor is well, has not.
use std::collections::BTreeMap;

use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, IDLE_MS, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app_prefix, move_of, name,
    read_of, scripted, the_table,
};
use crate::Ending;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::scope::AppId;
use temper_kernel::start::{AppStatus, BundleUnreadable, StartFailure, StartStatus};
use temper_sim::{Failure, Options, Schedule, Step};
use temper_step::TransitionTable;

const TENANT: u128 = 3;
const OTHER_TENANT: u128 = 4;
/// Holds the corrupt record.
const CORRUPT_APP: u128 = 11;
const MALFORMED_APP: u128 = 12;
/// In the other tenant, beside a healthy app.
const PANICKING_APP: u128 = 13;
const HEALTHY_APP: u128 = 14;
/// What an app's control actor is called, under its prefix.
const CONTROL: &str = "control";
/// As long as a healthy actor's read may take with its node's lease to wait out.
const MOST_LATE_MS: u64 = 2 * PAST_ANY_LEASE_MS;
/// Past a held order's due time.
const PAST_DUE_MS: u64 = 5 * 60_000;

#[derive(Debug)]
pub struct ManyApps;
impl MoveTable for ManyApps {
    fn table() -> TransitionTable {
        the_table()
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
    fn bundle_of(app: AppId) -> Result<TransitionTable, BundleUnreadable> {
        if app == AppId::new(MALFORMED_APP) {
            return Err(BundleUnreadable::Malformed);
        }
        assert!(app != AppId::new(PANICKING_APP), "this app's start panics");
        Ok(the_table())
    }
}
type Orders = MachineFrom<ManyApps>;
type Script = Run<Orders>;

fn the_failure(run: &Script, actor: &str) -> Option<StartFailure> {
    let statuses = run.statuses(actor);
    statuses.iter().find_map(|(_, status)| match status {
        StartStatus::Failed { why } => Some(*why),
        StartStatus::Starting | StartStatus::Ready { .. } => None,
    })
}

/// A healthy actor answers with no wait beyond its own start.
fn serves(run: &mut Script, from: u64, order: &str) -> Result<(), Failure> {
    let asked_ms = run.sim.world().elapsed_ms();
    let told = run.read(from, order)?;
    let took_ms = run.sim.world().elapsed_ms() - asked_ms;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!(
            "{order} stands beside the failures, and a read was told {told:?}"
        ));
    }
    if took_ms > MOST_LATE_MS {
        return run.fail(format!(
            "{order} stands beside the failures, and took {took_ms} ms to read"
        ));
    }
    Ok(())
}

/// A bad actor's calls end in a typed failure, never an answer from it.
fn calls_fail(run: &mut Script, from: u64, actor: &str) -> Result<(), Failure> {
    let ended = run.ask(from, actor, &read_of(actor))?;
    let outcome = ended.read_outcome();
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!("{actor} can't start, and a read of it was told {outcome:?}"));
    }
    let key = run.next_key();
    let moved = run.ask(from, actor, &move_of("Note", actor, &key))?;
    let outcome = moved.write_outcome();
    if !matches!(outcome, Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!("{actor} can't start, and a move on it was told {outcome:?}"));
    }
    Ok(())
}

fn is_failed(run: &Script, actor: &str, why: Option<StartFailure>) -> Result<(), Failure> {
    let failure = the_failure(run, actor);
    let typed = why.map_or(failure.is_some(), |why| failure == Some(why));
    if !typed {
        return run.fail(format!(
            "{actor}'s start can't succeed, and the nodes say {:?}",
            run.statuses(actor)
        ));
    }
    Ok(())
}

fn is_ready(run: &Script, actor: &str) -> Result<(), Failure> {
    if !run.is_ready(actor) {
        return run.fail(format!(
            "{actor} answered beside the failures and no node reports it ready: {:?}",
            run.statuses(actor)
        ));
    }
    Ok(())
}

fn loads_its_control_actor(run: &mut Script, app: &str) -> Result<(), Failure> {
    let control = format!("{app}{CONTROL}");
    run.sim.apply(Step::Load(NODES[0], control), &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    Ok(())
}

fn app_stands(run: &mut Script, app: &str, wanted: AppStatus) -> Result<(), Failure> {
    let got = run.sim.world().app_status(app);
    if got != wanted {
        return run.fail(format!("app {app} stands as {got:?}, and should stand as {wanted:?}"));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let corrupt = actor_of(TENANT, CORRUPT_APP, "corrupt");
    let beside = actor_of(TENANT, CORRUPT_APP, "beside");
    let timed = actor_of(TENANT, CORRUPT_APP, "timed");
    let malformed = actor_of(TENANT, MALFORMED_APP, "order");
    let panicking = actor_of(OTHER_TENANT, PANICKING_APP, "order");
    let healthy = actor_of(OTHER_TENANT, HEALTHY_APP, "order");

    run.committed(NODES[0], &corrupt, "Open")?;
    run.committed(NODES[0], &corrupt, "Note")?;
    run.committed(NODES[1], &beside, "Open")?;
    run.committed(NODES[2], &healthy, "Open")?;
    run.committed(NODES[0], &timed, "Hold")?;

    for node in NODES {
        run.sim.apply(Step::Crash(node), &mut run.heard)?;
    }
    if run.sim.rot_stored_files(&corrupt) == 0 {
        return run.fail(format!(
            "{corrupt} had no files in the bucket to rot, so nothing is tested"
        ));
    }
    let files_before = run.sim.world().stored_files(&corrupt);
    run.sim.pass(PAST_ANY_LEASE_MS, &[], &mut run.heard)?;
    for node in NODES {
        run.sim.apply(Step::Boot(node), &mut run.heard)?;
    }
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;

    // The bad ones first, as the first thing any node is asked for. Which node asks is the seed's.
    let mut turns = Schedule::stream(run.seed, "asker");
    let from = NODES[turns.choose(NODES.len())];
    run.ask_once(from, &corrupt, &read_of(&corrupt))?;
    run.ask_once(from, &malformed, &read_of(&malformed))?;
    run.ask_once(from, &panicking, &read_of(&panicking))?;

    serves(run, from, &beside)?;
    serves(run, from, &healthy)?;
    calls_fail(run, from, &corrupt)?;
    // A failed load deletes nothing: what the record held may still be mended by hand.
    let files_after = run.sim.world().stored_files(&corrupt);
    if let Some(gone) = files_before.iter().find(|file| !files_after.contains(file)) {
        return run.fail(format!("a failed start of {corrupt} took {gone:?} out of the bucket"));
    }

    // What stands beside a failure keeps serving, its timer included, and takes new actors.
    run.pass(PAST_DUE_MS)?;
    serves(run, from, &timed)?;
    let told = run.read(from, &timed)?;
    let expired = |fields: &BTreeMap<Name, Value>| matches!(fields.get(&name("status")), Some(Value::Sum { variant, .. }) if *variant == name("Expired"));
    if !matches!(&told, ReadOutcome::Found { fields, .. } if expired(fields)) {
        return run.fail(format!("{timed} was due beside the failures, and reads {told:?}"));
    }
    let fresh = actor_of(TENANT, CORRUPT_APP, "fresh");
    run.committed(from, &fresh, "Open")?;

    calls_fail(run, from, &malformed)?;
    calls_fail(run, from, &panicking)?;

    serves(run, from, &beside)?;
    serves(run, from, &healthy)?;
    is_ready(run, &beside)?;
    is_ready(run, &healthy)?;
    is_ready(run, &timed)?;
    is_failed(run, &corrupt, Some(StartFailure::CorruptRecord))?;
    is_failed(run, &malformed, Some(StartFailure::MalformedBundle))?;
    is_failed(run, &panicking, None)?;

    let corrupt_app = app_prefix(TENANT, CORRUPT_APP);
    let malformed_app = app_prefix(TENANT, MALFORMED_APP);
    let panicking_app = app_prefix(OTHER_TENANT, PANICKING_APP);
    let healthy_app = app_prefix(OTHER_TENANT, HEALTHY_APP);
    for app in [&corrupt_app, &malformed_app, &panicking_app, &healthy_app] {
        loads_its_control_actor(run, app)?;
    }
    app_stands(run, &corrupt_app, AppStatus::Ready)?;
    app_stands(run, &healthy_app, AppStatus::Ready)?;
    app_stands(
        run,
        &malformed_app,
        AppStatus::Failed {
            why: StartFailure::MalformedBundle,
        },
    )?;
    if !matches!(run.sim.world().app_status(&panicking_app), AppStatus::Failed { .. }) {
        return run.fail(format!(
            "app {panicking_app}'s control actor can't start, and the app stands as {:?}",
            run.sim.world().app_status(&panicking_app)
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    scripted::<Orders>(seed, options, Heard::default(), script)
}
