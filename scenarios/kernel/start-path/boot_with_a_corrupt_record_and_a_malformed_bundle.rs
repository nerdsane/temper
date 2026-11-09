//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! One tenant's bad row stopped serve for all (L2-188), and one unreadable record left its type's healthy records
//! unarmed (L2-053), and one failing app held the rest down.
//!
//! The cluster boots with one corrupt record and one malformed bundle, the bad ones asked for first, and the seed's
//! faults run through the boot. The record goes bad where a stored record can with every node down: the bucket's copy
//! of its files rots, so no restore of it can read them. The bundle is bad where a bundle can be: what the node's
//! store holds of it is bytes that don't read as one.
//!
//! Each failure stays in its actor or app and is a typed status there. Every other actor of the corrupt record's app
//! serves and its timer fires, as do the apps beside the bad ones, in this tenant and another, each ready on its own.
//! An app stands as its control actor does: the malformed app has failed, and the corrupt record's app, whose control
//! actor is well, has not.
use std::collections::BTreeMap;

use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, IDLE_MS, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app, app_prefix, move_of, name,
    on_the_seam, read_of, scripted,
};
use crate::Ending;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::Serving;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_kernel::start::{AppStatus, StartFailure, StartStatus};
use temper_sim::{Failure, Options, Request, Schedule, Step};

const TENANT: u128 = 3;
const OTHER_TENANT: u128 = 4;
/// Holds the corrupt record.
const CORRUPT_APP: u128 = 11;
const MALFORMED_APP: u128 = 12;
const HEALTHY_APP: u128 = 14;
/// What an app's control actor is called, under its prefix.
const CONTROL: &str = "control";
/// What a node's store holds of the malformed app's bundle.
const NOT_A_BUNDLE: &[u8] = b"these bytes were never a bundle";
/// As long as a healthy actor's read may take with its node's lease to wait out.
const MOST_LATE_MS: u64 = 2 * PAST_ANY_LEASE_MS;
/// Past a held order's due time.
const PAST_DUE_MS: u64 = 5 * 60_000;
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;

type Script = Run<ServedMachine>;

fn serving() -> Serving {
    Serving {
        bundle: BUNDLE.to_owned(),
        control_position: CONTROL_POSITION,
    }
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

/// Some node says exactly this of the actor's start. What else any node said of it, a fault made.
fn is_failed(run: &Script, actor: &str, why: StartFailure) -> Result<(), Failure> {
    let statuses = run.statuses(actor);
    if !statuses.iter().any(|(_, status)| *status == StartStatus::Failed { why }) {
        return run.fail(format!(
            "{actor}'s start can't succeed for {why:?}, and the nodes say {statuses:?}"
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
    let on = run.a_node_up();
    run.sim.apply(Step::Load(on, control), &mut run.heard)?;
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
    let healthy = actor_of(OTHER_TENANT, HEALTHY_APP, "order");
    let corrupt_app = app_prefix(TENANT, CORRUPT_APP);
    let malformed_app = app_prefix(TENANT, MALFORMED_APP);
    let healthy_app = app_prefix(OTHER_TENANT, HEALTHY_APP);

    run.committed(NODES[0], &corrupt, "Open")?;
    run.committed(NODES[0], &corrupt, "Note")?;
    run.committed(NODES[1], &beside, "Open")?;
    run.committed(NODES[2], &healthy, "Open")?;
    run.committed(NODES[0], &timed, "Hold")?;

    run.every_node_dies()?;
    if run.sim.rot_stored_files(&corrupt) == 0 {
        return run.fail(format!(
            "{corrupt} had no files in the bucket to rot, so nothing is tested"
        ));
    }
    run.heard.damaged(&corrupt, StartFailure::CorruptRecord);
    run.heard.damaged(&malformed, StartFailure::MalformedBundle);
    let its_control = format!("{malformed_app}{CONTROL}");
    run.heard.damaged(&its_control, StartFailure::MalformedBundle);
    let files_before = run.sim.world().stored_files(&corrupt);
    run.every_node_boots_after(PAST_ANY_LEASE_MS)?;

    // The bad ones first, as the first thing any node is asked for, and the good ones behind them. Which node asks is
    // the seed's, and its faults run from here.
    let mut turns = Schedule::stream(run.seed, "asker");
    let from = NODES[turns.choose(NODES.len())];
    for actor in [&corrupt, &malformed, &beside, &healthy, &timed] {
        run.send_now(from, actor, &read_of(actor))?;
    }
    for at in 0..WORKLOAD {
        let actor = [&beside, &healthy][at % 2];
        run.heard.sends(Request {
            actor: actor.clone(),
            body: move_of("Note", actor, &format!("work-{at}")),
        });
    }
    run.under_the_seeds_faults()?;

    run.ask_once(from, &corrupt, &read_of(&corrupt))?;
    run.ask_once(from, &malformed, &read_of(&malformed))?;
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

    serves(run, from, &beside)?;
    serves(run, from, &healthy)?;
    is_ready(run, &beside)?;
    is_ready(run, &healthy)?;
    is_ready(run, &timed)?;
    is_failed(run, &corrupt, StartFailure::CorruptRecord)?;
    is_failed(run, &malformed, StartFailure::MalformedBundle)?;

    for app in [&corrupt_app, &malformed_app, &healthy_app] {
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
    )
}

pub fn run(seed: u64) -> Ending {
    let held = || HeldBundle::of(app(), serving());
    let options = Options {
        idle_ms: IDLE_MS,
        apps: vec![
            (actor_of(TENANT, CORRUPT_APP, "any"), held()),
            (actor_of(OTHER_TENANT, HEALTHY_APP, "any"), held()),
        ],
        stored_apps: vec![(
            actor_of(TENANT, MALFORMED_APP, "any"),
            NOT_A_BUNDLE.to_vec(),
            serving(),
        )],
        ..on_the_seam()
    };
    scripted::<ServedMachine>(seed, options, Heard::holding_ready_to_its_word(), script)
}
