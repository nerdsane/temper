//! covers = ["S-COMMIT-02", "S-COMMIT-05"]
//! route = "dst"
//!
//! A log with a row in it that does not read fails what needs it. A lenient replay that went on past such a row
//! served a credential already revoked (L2-073), so a read is failed, never what the rows before it say and
//! never absent, and a move is failed and never committed. Here the row goes bad where a row can: one byte of it
//! changes on the holder's disk, and it no longer says a version of the log's schema. The bucket's copy is whole,
//! so the node that takes over reads the row and answers. When that node's own copy goes bad, it fails the same
//! way, on a row it restored. The failure is the store's, and says so.
//!
//! This run stays clear of the seed's faults: the pinned runtime keeps none of its facts on a disk gone bad, and a
//! stored file with a row its owner never committed ends a run as a harness's audit failure. What a restore does
//! under the seed's faults is `replay_folds_under_the_seeds_faults`.
use super::truth::{Caller, Run, note, number_of, read, said_of_read, scripted, write};
use crate::Ending;
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::outcome::{FailureCode, ReadOutcome, WriteOutcome};
use temper_sim::{Failure, FaultKind, NodeView, Options, Step};

const ORDER: &str = "damaged";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
/// The position of the row that goes bad. A row before it says something a lenient replay could answer from.
const BAD_ROW: u64 = 1;
/// How many notes come after that row, and how long each is, so the page that holds it fills and no later commit
/// writes to it again.
const NOTES: u64 = 12;
const NOTE_BYTES: usize = 4 * 1024;
/// How long a note must be for a move that writes it to push every other page out of a database's page cache,
/// 256 KiB. The next read then goes to the disk for the page that holds the bad row. A read would not: SQLite reads
/// a long value past the cache.
const NOTE_THAT_FILLS_THE_CACHE: usize = 300 * 1024;

fn stays_failed(run: &mut Run<Caller>, node: u64, value: i128) -> Result<(), Failure> {
    let outcome = run.read(node, ORDER, &read(ORDER))?;
    if !matches!(
        outcome,
        Some(ReadOutcome::Failed {
            code: FailureCode::Store,
            ..
        })
    ) {
        return run.fail(format!(
            "on node {node} a read of a log with a bad row was told {}",
            said_of_read(&outcome)
        ));
    }
    let outcome = run.write(node, ORDER, &write("Close", ORDER, value))?;
    if !matches!(
        outcome,
        Some(WriteOutcome::Failed {
            code: FailureCode::Store,
            ..
        })
    ) {
        return run.fail(format!(
            "on node {node} a move on a log with a bad row was told {outcome:?}"
        ));
    }
    Ok(())
}

/// The bytes this node's database file holds that start the row at this position, up to the end of its version.
fn start_of_row(run: &Run<Caller>, node: u64, position: u64) -> Result<Vec<u8>, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let rows = nodes
        .iter()
        .find(|view| NodeView::id(view) == node)
        .map(|view| view.rows(ORDER, LOG_PREFIX));
    let Some(Ok(Some(rows))) = rows else {
        return run.fail(format!("node {node} has no log of {ORDER} to damage"));
    };
    let key = log_key(position);
    let found = rows.iter().find(|(row, _)| *row == key);
    let Some((_, value)) = found else {
        return run.fail(format!("node {node} holds no row at position {position}"));
    };
    let Some(at) = value
        .windows(LOG_SCHEMA_VERSION.len())
        .position(|bytes| bytes == LOG_SCHEMA_VERSION)
    else {
        return run.fail("a commit row holds no version of the log's schema");
    };
    let end = at + LOG_SCHEMA_VERSION.len();
    Ok([&key[..], &value[..end]].concat())
}

/// One byte of the bad row's version changes on this node's disk, wherever the row lies. A page keeps old copies of
/// what moved to another, and only one copy is the row, so this goes on until no copy is left.
fn goes_bad(run: &mut Run<Caller>, node: u64) -> Result<(), Failure> {
    let landed_so_far = |run: &Run<Caller>| {
        let landed = run.sim.landed();
        landed.get(&FaultKind::DiskCorrupted).map_or(0, |landed| landed.times)
    };
    let start = start_of_row(run, node, BAD_ROW)?;
    let before = landed_so_far(run);
    let mut last = before;
    loop {
        run.sim
            .apply(Step::CorruptDiskBytes(node, start.clone()), &mut run.checks)?;
        let now = landed_so_far(run);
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

/// A move that leaves every page but its own to be read from the disk, and all the work it leaves done.
fn fills_the_cache(run: &mut Run<Caller>, node: u64, value: i128) -> Result<(), Failure> {
    let long = "x".repeat(NOTE_THAT_FILLS_THE_CACHE);
    run.committed(node, ORDER, &note(ORDER, value, &long))?;
    run.settle()
}

fn script(run: &mut Run<Caller>) -> Result<(), Failure> {
    run.committed(1, ORDER, &write("Open", ORDER, 1))?;
    run.committed(1, ORDER, &note(ORDER, 2, "the row that goes bad"))?;
    let long = "x".repeat(NOTE_BYTES);
    let notes = i128::from(NOTES);
    for next in 1..=notes {
        run.committed(1, ORDER, &note(ORDER, 2 + next, &long))?;
    }
    let value = 3 + notes;
    fills_the_cache(run, 1, value)?;
    goes_bad(run, 1)?;
    stays_failed(run, 1, value + 1)?;

    run.sim.apply(Step::Crash(1), &mut run.checks)?;
    run.pass(LEASE_PASSED_MS, &[2, 3])?;
    let (fields, reflects) = run.found(2, ORDER, &read(ORDER))?;
    let last_position = BAD_ROW + 1 + NOTES;
    if number_of(&fields, "last") != Some(value) || reflects.position != Some(last_position) {
        return run.fail(format!(
            "the bucket's whole copy of the log reads as last {:?} at {reflects:?}",
            number_of(&fields, "last")
        ));
    }
    fills_the_cache(run, 2, value + 2)?;
    goes_bad(run, 2)?;
    stays_failed(run, 2, value + 3)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    scripted(seed, options, Caller::default(), script)
}
