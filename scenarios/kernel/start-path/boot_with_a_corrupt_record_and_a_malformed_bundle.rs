//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! One tenant's bad row stopped serve for all (L2-188), an install panicked holding the global lock (L2-187), one
//! unreadable record left its type's healthy records unarmed (L2-053), and one failing app held the rest down.
//!
//! The cluster boots with one corrupt record, one malformed bundle and one app whose start panics, the bad ones asked
//! for first. The corrupt row goes bad where a row can: on its holder's disk, under the page that holder has cached,
//! so the final snapshot it stores when it goes idle holds that page, and from then on every restore holds that row.
//!
//! Each failure stays in its actor or app and is a typed status there. Every other actor of the corrupt record's app
//! serves and its timer fires, as do the apps beside the bad ones, in this tenant and another, each ready on its own.
//! An app stands as its control actor does: the malformed app and the panicking one have failed, and the corrupt
//! record's app, whose control actor is well, has not.
use std::collections::BTreeMap;

use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, IDLE_MS, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app_prefix, move_of, name,
    read_of, say_of, scripted, the_table,
};
use crate::Ending;
use temper_ir::values::{Name, Value};
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::scope::AppId;
use temper_kernel::start::{AppStatus, BundleUnreadable, StartFailure, StartStatus};
use temper_sim::{Failure, FaultKind, NodeView, Options, Schedule, Step};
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
/// The position of the row that goes bad, with a row before it that a lenient replay could answer from.
const BAD_ROW: u64 = 1;
/// How many long notes come after that row, and how long each is, so the page that holds it fills and no later commit
/// writes to it again.
const NOTES_AFTER: u64 = 12;
const NOTE_BYTES: usize = 4 * 1024;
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

/// The bytes this node's database holds that start the row at this position, up to the end of its version.
fn start_of_row(run: &Script, node: u64, actor: &str, position: u64) -> Result<Vec<u8>, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let rows = nodes
        .iter()
        .find(|view| NodeView::id(view) == node)
        .map(|view| view.rows(actor, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return run.fail(format!("node {node} has no log of {actor} to damage"));
    };
    let key = log_key(position);
    let Some((_, value)) = rows.iter().find(|(row, _)| *row == key) else {
        return run.fail(format!("node {node} holds no row at position {position}"));
    };
    let at = value
        .windows(LOG_SCHEMA_VERSION.len())
        .position(|bytes| bytes == LOG_SCHEMA_VERSION);
    let Some(at) = at else {
        return run.fail("a commit row holds no version of the log's schema");
    };
    Ok([&key[..], &value[..at + LOG_SCHEMA_VERSION.len()]].concat())
}

/// One byte of the row's version changes on this node's disk, wherever the row lies, until no copy is left.
fn goes_bad(run: &mut Script, node: u64, start: &[u8]) -> Result<(), Failure> {
    let landed = |run: &Script| {
        let landed = run.sim.landed();
        landed.get(&FaultKind::DiskCorrupted).map_or(0, |landed| landed.times)
    };
    let before = landed(run);
    let mut last = before;
    loop {
        run.sim
            .apply(Step::CorruptDiskBytes(node, start.to_vec()), &mut run.heard)?;
        let now = landed(run);
        if now == last {
            break;
        }
        last = now;
    }
    if last == before {
        return run.fail(format!("no byte changed on node {node}'s disk, so nothing is tested"));
    }
    Ok(())
}

/// A record with a bad row in every restore of it. The row goes bad on its holder's disk while the holder runs on
/// what it has cached. When it goes idle its final snapshot stores the page as the disk holds it.
fn a_corrupt_record(run: &mut Script, order: &str) -> Result<(), Failure> {
    run.committed(NODES[0], order, "Open")?;
    run.committed(NODES[0], order, "Note")?;
    let long = "x".repeat(NOTE_BYTES);
    for note in 0..NOTES_AFTER {
        let key = run.next_key();
        run.committed_body(NODES[0], order, &say_of(&format!("{note}{long}"), order, &key))?;
    }
    let start = start_of_row(run, NODES[0], order, BAD_ROW)?;
    goes_bad(run, NODES[0], &start)?;
    run.pass(4 * IDLE_MS)?;
    if !run.heard.unloaded.contains(order) {
        return run.fail(format!(
            "{order} never unloaded, so no final snapshot holds its bad row"
        ));
    }
    Ok(())
}

fn the_failure(run: &Script, actor: &str) -> Option<StartFailure> {
    let statuses = run.statuses(actor);
    statuses.iter().find_map(|(_, status)| match status {
        StartStatus::Failed { why } => Some(*why),
        StartStatus::Starting | StartStatus::Ready { .. } => None,
    })
}

/// A healthy actor answers with no wait beyond its own start, and reports ready.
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
    if !run.is_ready(order) {
        return run.fail(format!(
            "{order} answered beside the failures and no node reports it ready: {:?}",
            run.statuses(order)
        ));
    }
    Ok(())
}

/// A bad actor's call ends in a typed failure, never an answer from it.
fn fails_typed(run: &mut Script, from: u64, actor: &str, why: Option<StartFailure>) -> Result<(), Failure> {
    let ended = run.ask(from, actor, &read_of(actor))?;
    let outcome = ended.read_outcome();
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!("{actor} can't start, and a read of it was told {outcome:?}"));
    }
    let key = format!("first-of-{actor}");
    let moved = run.ask(from, actor, &move_of("Note", actor, &key))?;
    let outcome = moved.write_outcome();
    if !matches!(outcome, Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!("{actor} can't start, and a move on it was told {outcome:?}"));
    }
    let failure = the_failure(run, actor);
    let typed = match why {
        Some(why) => failure == Some(why),
        None => failure.is_some(),
    };
    if !typed {
        return run.fail(format!(
            "{actor}'s start can't succeed, and the nodes say {:?}",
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

    a_corrupt_record(run, &corrupt)?;
    run.committed(NODES[1], &beside, "Open")?;
    run.committed(NODES[2], &healthy, "Open")?;
    run.committed(NODES[0], &timed, "Hold")?;

    run.every_node_restarts()?;

    // A bad one first, as the first thing any node is asked for. Which node asks is the seed's.
    let mut turns = Schedule::stream(run.seed, "asker");
    let from = NODES[turns.choose(NODES.len())];
    run.ask_once(from, &corrupt, &read_of(&corrupt))?;
    run.ask_once(from, &malformed, &read_of(&malformed))?;
    run.ask_once(from, &panicking, &read_of(&panicking))?;

    serves(run, from, &beside)?;
    serves(run, from, &healthy)?;

    let told = run.read(NODES[1], &corrupt)?;
    if matches!(told, ReadOutcome::Found { .. } | ReadOutcome::Absent { .. }) {
        return run.fail(format!(
            "{corrupt} holds a row that does not read, and a read was told {told:?}"
        ));
    }
    fails_typed(run, from, &corrupt, Some(StartFailure::CorruptRecord))?;
    fails_typed(run, from, &malformed, Some(StartFailure::MalformedBundle))?;
    fails_typed(run, from, &panicking, None)?;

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
