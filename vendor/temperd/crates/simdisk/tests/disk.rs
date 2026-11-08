//! Real SQLite in WAL mode on the simulated disk. Run with `--test-threads=1`.
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use temper_sdk::determinism::Clock;
use temperd_simdisk::{RunGuard, SimDisk, begin_run};

const DB: &str = "/sim/a.db";
const WAL: &str = "/sim/a.db-wal";

#[derive(Debug, Default)]
struct TestClock(AtomicU64);
impl Clock for TestClock {
    fn monotonic(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::Relaxed))
    }
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.0.load(Ordering::Relaxed))
    }
}

fn setup(seed: u64) -> (RunGuard, SimDisk) {
    let run = begin_run(seed).expect("run these tests with --test-threads=1");
    let clock = Arc::new(TestClock(AtomicU64::new(86_400_000)));
    (run, SimDisk::new("test-disk", seed, clock))
}

fn open(disk: &SimDisk) -> Connection {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
    let c = Connection::open_with_flags_and_vfs(DB, flags, disk.vfs()).unwrap();
    c.busy_timeout(Duration::ZERO).unwrap();
    c.execute_batch("PRAGMA wal_autocheckpoint=0; PRAGMA synchronous=NORMAL")
        .unwrap();
    c
}

fn rows(c: &Connection) -> Vec<i64> {
    let mut s = c.prepare("SELECT k FROM kv ORDER BY k").unwrap();
    let found = s.query_map([], |r| r.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

fn insert(c: &Connection, k: i64) {
    c.execute("INSERT INTO kv VALUES (?1, zeroblob(100))", [k])
        .unwrap();
}

fn pin(c: &Connection) {
    c.execute_batch("BEGIN").unwrap();
    let _: i64 = c
        .query_row("SELECT count(*) FROM kv", [], |r| r.get(0))
        .unwrap();
}

fn checkpoint(c: &Connection) -> (i64, i64, i64) {
    c.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
    .unwrap()
}

fn salts(disk: &SimDisk) -> Vec<u8> {
    disk.read(WAL)[16..24].to_vec()
}

#[derive(Debug, PartialEq, Eq)]
struct Report {
    salts_first: Vec<u8>,
    salts_second: Vec<u8>,
    hash: u64,
    time: String,
    random: i64,
}

/// Six committed rows and one rolled-back transaction, with a checkpoint and a WAL
/// reset between rows 3 and 4. Returns the connections so a fault can hit them.
fn scenario(disk: &SimDisk) -> (Report, Vec<Connection>) {
    let writer = open(disk);
    let mode: String = writer
        .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    writer
        .execute_batch("CREATE TABLE kv(k INTEGER PRIMARY KEY, v BLOB)")
        .unwrap();
    let reader = open(disk);
    let checkpointer = open(disk);

    pin(&reader);
    for k in 1..=3 {
        insert(&writer, k);
    }
    writer
        .execute_batch("BEGIN; INSERT INTO kv VALUES (99, zeroblob(100)); ROLLBACK")
        .unwrap();
    let first = salts(disk);
    let held = checkpoint(&checkpointer);
    assert!(held.2 < held.1, "a pinned reader holds it back: {held:?}");

    reader.execute_batch("COMMIT").unwrap();
    let done = checkpoint(&checkpointer);
    assert_eq!(done.1, done.2, "everything is backfilled");
    for k in 4..=6 {
        insert(&writer, k);
    }
    let second = salts(disk);
    assert_ne!(first, second, "a WAL reset changes the salts");

    let time = writer
        .query_row("SELECT datetime('now')", [], |r| r.get(0))
        .unwrap();
    let random = writer
        .query_row("SELECT random()", [], |r| r.get(0))
        .unwrap();
    let report = Report {
        salts_first: first,
        salts_second: second,
        hash: disk.content_hash(),
        time,
        random,
    };
    (report, vec![writer, reader, checkpointer])
}

fn integrity(c: &Connection) -> String {
    c.query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn wal_mode_runs_with_three_connections_and_no_real_files() {
    let (_run, disk) = setup(1);
    let (_, connections) = scenario(&disk);
    assert_eq!(rows(&connections[0]), [1, 2, 3, 4, 5, 6]);
    assert!(disk.paths().contains(&WAL.to_owned()));
    assert!(!std::path::Path::new("/sim").exists());
}

#[test]
fn a_crash_keeps_every_commit_and_fails_every_handle() {
    let (_run, disk) = setup(2);
    let (_, connections) = scenario(&disk);
    disk.crash();
    assert!(
        connections[0]
            .execute("INSERT INTO kv VALUES (100, zeroblob(1))", [])
            .is_err(),
        "a handle from before the crash must fail"
    );
    drop(connections);
    let c = open(&disk);
    assert_eq!(rows(&c), [1, 2, 3, 4, 5, 6]);
    assert_eq!(integrity(&c), "ok");
}

#[test]
fn power_loss_with_nothing_unsynced_kept_loses_the_unsynced_commits() {
    let (_run, disk) = setup(3);
    let (_, connections) = scenario(&disk);
    // The seed where every sector and length choice falls on "drop" is not known,
    // so drop the unsynced WAL tail directly: the synced image is the first reset's
    // header, and every synced row reached the database at the checkpoint.
    disk.crash();
    drop(connections);
    let wal = disk.read(WAL);
    disk.write(WAL, &wal[..32]).unwrap();
    let c = open(&disk);
    assert_eq!(rows(&c), [1, 2, 3], "rows 4 to 6 were never synced");
    assert_eq!(integrity(&c), "ok");
}

// SQLite promises nothing about which unsynced commits survive. It promises whole
// transactions, in order, with no corruption.
#[test]
fn any_subset_of_unsynced_sectors_recovers_whole_transactions_in_order() {
    let mut outcomes: BTreeMap<Vec<i64>, u32> = BTreeMap::new();
    for seed in 0..200 {
        let (_run, disk) = setup(seed);
        let (_, connections) = scenario(&disk);
        disk.power_loss(seed);
        drop(connections);
        let c = open(&disk);
        let found = rows(&c);
        assert_eq!(integrity(&c), "ok", "seed {seed}");
        assert!(
            found.len() >= 3,
            "synced rows lost at seed {seed}: {found:?}"
        );
        let expected: Vec<i64> = (1..=found.len() as i64).collect();
        assert_eq!(found, expected, "not a prefix at seed {seed}");
        *outcomes.entry(found).or_default() += 1;
    }
    assert!(
        outcomes.len() > 1,
        "sector choices made no difference: {outcomes:?}"
    );
}

#[test]
fn power_loss_also_cuts_a_large_transaction_cleanly() {
    let mut saw_loss = false;
    for seed in 0..50 {
        let (_run, disk) = setup(seed);
        let writer = open(&disk);
        let _: String = writer
            .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
            .unwrap();
        writer
            .execute_batch("CREATE TABLE kv(k INTEGER PRIMARY KEY, v BLOB)")
            .unwrap();
        for k in 1..=4 {
            writer
                .execute("INSERT INTO kv VALUES (?1, zeroblob(20000))", [k])
                .unwrap();
        }
        disk.power_loss(seed);
        drop(writer);
        let c = open(&disk);
        assert_eq!(integrity(&c), "ok", "seed {seed}");
        let tables: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'kv'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if tables == 0 {
            saw_loss = true;
            continue;
        }
        let found = rows(&c);
        let expected: Vec<i64> = (1..=found.len() as i64).collect();
        assert_eq!(found, expected, "seed {seed}");
        saw_loss |= found.len() < 4;
    }
    assert!(
        saw_loss,
        "no seed lost anything, so this test shows nothing"
    );
}

#[test]
fn the_same_seed_gives_the_same_bytes_salts_and_sql_results() {
    let run = |seed| {
        let (_run, disk) = setup(seed);
        scenario(&disk).0
    };
    let first = run(7);
    assert_eq!(first, run(7));
    let other = run(8);
    assert_ne!(first.salts_second, other.salts_second);
    assert_ne!(first.hash, other.hash);
}

#[test]
fn the_same_seed_chooses_the_same_sectors() {
    let run = |seed| {
        let (_run, disk) = setup(1);
        let (_, connections) = scenario(&disk);
        disk.power_loss(seed);
        drop(connections);
        disk.content_hash()
    };
    assert_eq!(run(5), run(5));
    assert!(
        (0..20)
            .map(run)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 1
    );
}

#[test]
fn sql_reads_the_disk_clock() {
    let (_run, disk) = setup(9);
    let c = open(&disk);
    let at: String = c
        .query_row("SELECT datetime('now')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(at, "1970-01-02 00:00:00");
}

#[test]
fn a_second_run_is_refused_until_the_first_ends() {
    let first = begin_run(1).expect("no other run");
    begin_run(2).expect_err("two runs would share SQLite's generator");
    drop(first);
    begin_run(2).expect("the first run ended");
}

#[test]
fn a_handle_from_before_a_restart_cannot_touch_the_file_after_it() {
    let (_run, disk) = setup(4);
    let (_, connections) = scenario(&disk);
    disk.crash();
    let fresh = open(&disk);
    insert(&fresh, 7);
    let before = disk.content_hash();
    drop(connections);
    assert_eq!(rows(&fresh), [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(
        before,
        disk.content_hash(),
        "closing old handles wrote nothing"
    );
}
