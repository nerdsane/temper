//! The SQLite behaviour the capturer depends on, on the simulated disk and on real
//! files. Faults run on the simulated disk only.
use rusqlite::types::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use temper_sdk::determinism::{Clock, time};
use temperd_dst::local_disk;
use temperd_ownership::{Activation, Process};
use temperd_simdisk::{RunGuard, SimDisk, begin_run};
use temperd_storage::Config;
use temperd_storage::db::{ActorDb, Capture, LocalDisk, image_kv, image_timers, open_image};
use temperd_storage::failure::{Failure, FailureKind};
use temperd_storage::local::LocalActors;
use temperd_storage::ltx::{ChangeFile, PageSums, image_pages, rebuild};

#[derive(Debug)]
struct FixedClock;
impl Clock for FixedClock {
    fn monotonic(&self) -> Duration {
        Duration::ZERO
    }
    fn now(&self) -> SystemTime {
        UNIX_EPOCH
    }
}

/// A place for databases, removed when the test ends.
struct Bed {
    disk: LocalDisk,
    root: String,
    sim: Option<SimDisk>,
    _run: Option<RunGuard>,
}

impl Bed {
    fn simulated() -> Self {
        let run = begin_run(1).expect("run these tests with --test-threads=1");
        let sim = SimDisk::new("actor-db-test", 1, Arc::new(FixedClock));
        Self {
            disk: local_disk(&sim),
            root: "/db".into(),
            sim: Some(sim),
            _run: Some(run),
        }
    }
    fn real() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let started = time::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let root: PathBuf = std::env::temp_dir().join(format!(
            "temperd-db-test-{}-{}",
            started.as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut disk = LocalDisk::real();
        // Named, because another test in this process may have changed the default.
        disk.vfs = Some("unix".into());
        Self {
            disk,
            root: root.to_str().expect("a UTF-8 temp folder").into(),
            sim: None,
            _run: None,
        }
    }
    fn dir(&self, name: &str) -> String {
        format!("{}/{name}", self.root)
    }
    fn fresh(&self) -> ActorDb {
        ActorDb::install(&self.disk, &self.dir("a"), &[], &Config::default()).unwrap()
    }
    fn restored(&self, files: &[ChangeFile]) -> Result<ActorDb, Failure> {
        ActorDb::install(&self.disk, &self.dir("b"), files, &Config::default())
    }
}

impl Drop for Bed {
    fn drop(&mut self) {
        if self.sim.is_none() {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

fn both(test: impl Fn(&Bed)) {
    test(&Bed::simulated());
    test(&Bed::real());
}

fn write(db: &mut ActorDb, key: &str, value: &[u8]) {
    db.begin().unwrap();
    db.txn().unwrap().put(key.as_bytes(), value).unwrap();
    db.commit().unwrap();
}
const WHEN: u64 = 1_750_000_000_000;

fn capture(db: &mut ActorDb, txid: u64, snapshot: bool) -> Option<Capture> {
    db.release().unwrap();
    db.acquire().unwrap();
    db.pass(txid, snapshot, WHEN).unwrap()
}
fn pass(db: &mut ActorDb, txid: u64, snapshot: bool) -> Option<ChangeFile> {
    capture(db, txid, snapshot).map(|c| c.file)
}
fn keys(files: &[ChangeFile]) -> Vec<String> {
    let image = rebuild(files).unwrap();
    let c = open_image(image).unwrap();
    image_kv(&c, b"")
        .unwrap()
        .into_iter()
        .map(|(k, _)| String::from_utf8(k).unwrap())
        .collect()
}

#[test]
fn a_handler_that_outlives_its_actor_can_no_longer_touch_the_database() {
    both(|bed| {
        let local = LocalActors::new(bed.disk.clone(), bed.root.clone(), Config::default());
        let a = Activation {
            actor: "a".into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        local.install(&a, None, &[], WHEN).unwrap();
        let held = local.slot("a").unwrap();
        held.begin().unwrap();
        held.call(false, |txn| txn.put(b"k", b"before")).unwrap();
        local.close("a");
        let late = held.call(false, |txn| txn.put(b"k", b"after"));
        assert_eq!(late, Err("this actor has left the node".into()));
        let late_read = held.call(true, |txn| txn.get(b"k"));
        assert_eq!(late_read, Err("this actor has left the node".into()));
    });
}

#[test]
fn files_rebuild_the_database_at_each_pass() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        assert!(
            pass(&mut db, 2, false).is_none(),
            "nothing new, no TXID used"
        );
        write(&mut db, "a", b"1");
        files.push(pass(&mut db, 2, false).unwrap());
        write(&mut db, "b", b"2");
        write(&mut db, "c", b"3");
        let batched = capture(&mut db, 3, false).unwrap();
        assert_eq!(batched.seq, 3, "two commits share one file");
        files.push(batched.file);
        assert_eq!(keys(&files[..1]), Vec::<String>::new());
        assert_eq!(keys(&files[..2]), ["a"]);
        assert_eq!(keys(&files), ["a", "b", "c"]);
        // A later snapshot stands on its own, and files can follow it.
        let snapshot = capture(&mut db, 4, true).unwrap();
        assert_eq!(snapshot.seq, 3);
        let snapshot = snapshot.file;
        write(&mut db, "d", b"4");
        let after = pass(&mut db, 5, false).unwrap();
        assert_eq!(
            keys(&[snapshot.clone(), after.clone()]),
            ["a", "b", "c", "d"]
        );
        // Encoding is exact, and a restored database carries the sequence number on.
        let decoded: Vec<_> = [snapshot, after]
            .iter()
            .map(|f| ChangeFile::decode(&f.encode()).unwrap())
            .collect();
        let mut restored = bed.restored(&decoded).unwrap();
        assert_eq!(restored.seq(), 4);
        write(&mut restored, "e", b"5");
        assert_eq!(restored.seq(), 5);
    });
}

/// Each file starts where the one before it ended, and the files rebuild.
fn assert_follows_on(files: &[ChangeFile]) {
    for pair in files.windows(2) {
        assert_eq!(pair[1].min_txid, pair[0].txid + 1);
        assert_eq!(
            pair[1].pre_apply, pair[0].post_apply,
            "TXID {}",
            pair[1].txid
        );
    }
    rebuild(files).unwrap();
}

#[test]
fn the_rolling_checksum_carries_across_passes_checkpoints_and_a_log_reset() {
    both(|bed| {
        let mut db = bed.fresh();
        let first = pass(&mut db, 1, true).unwrap();
        assert_eq!((first.min_txid, first.txid, first.pre_apply), (1, 1, 0));
        let mut files = vec![first];
        write(&mut db, "a", b"1");
        write(&mut db, "b", b"2");
        files.push(pass(&mut db, 2, false).unwrap());
        assert_follows_on(&files);
        assert!(db.checkpoint().unwrap());
        write(&mut db, "c", b"3");
        files.push(pass(&mut db, 3, false).unwrap());
        assert_follows_on(&files);
        // The log restarts under new salts. The checksum is about the pages, not the log.
        assert!(db.checkpoint().unwrap());
        db.release().unwrap();
        let salts = bed.disk.files.read(&db.wal_path())[16..24].to_vec();
        write(&mut db, "d", b"4");
        assert_ne!(bed.disk.files.read(&db.wal_path())[16..24], salts);
        db.acquire().unwrap();
        files.push(db.pass(4, false, WHEN).unwrap().unwrap().file);
        assert_follows_on(&files);
        assert_eq!(keys(&files), ["a", "b", "c", "d"]);
        // A later snapshot reads the whole database, and has to come to the same place.
        let later = pass(&mut db, 5, true).unwrap();
        assert_eq!((later.min_txid, later.txid, later.pre_apply), (1, 5, 0));
        assert!(later.snapshot());
        assert_eq!(later.post_apply, files.last().unwrap().post_apply);
        write(&mut db, "e", b"5");
        let after = pass(&mut db, 6, false).unwrap();
        assert_eq!(after.pre_apply, later.post_apply);
        assert_follows_on(&[later, after]);
    });
}

#[test]
fn a_new_owner_and_a_reused_file_each_start_their_own_checksum_chain() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut old = vec![pass(&mut db, 1, true).unwrap()];
        write(&mut db, "a", b"1");
        old.push(pass(&mut db, 2, false).unwrap());
        write(&mut db, "b", b"2");
        // No commits since the last pass matter here: a snapshot closes the epoch.
        old.push(pass(&mut db, 3, true).unwrap());
        drop(db);

        // A new owner's first file is a snapshot of what it restored, with no pre-apply
        // checksum: nothing ties it to the epoch before, except the pages themselves.
        let mut restored = bed.restored(&old[2..]).unwrap();
        let first = pass(&mut restored, 1, true).unwrap();
        assert_eq!((first.txid, first.pre_apply), (1, 0));
        write(&mut restored, "c", b"3");
        let next = pass(&mut restored, 2, false).unwrap();
        assert_eq!(next.pre_apply, first.post_apply);
        assert_eq!(keys(&[first.clone(), next]), ["a", "b", "c"]);

        // A reused local file is not trusted either. Its first file reads every page.
        let mut reused =
            ActorDb::reopen(&bed.disk, &bed.dir("a"), &Config::default(), None).unwrap();
        let again = pass(&mut reused, 1, true).unwrap();
        assert_eq!((again.txid, again.pre_apply), (1, 0));
        // It need not equal the last epoch's snapshot, as SQLite may have written since.
        assert_eq!(keys(std::slice::from_ref(&again)), ["a", "b"]);
        write(&mut reused, "d", b"4");
        let next = pass(&mut reused, 2, false).unwrap();
        assert_eq!(next.pre_apply, again.post_apply);
        assert_follows_on(&[again, next]);
    });
}

#[test]
fn a_plain_file_needs_a_snapshot_before_it() {
    both(|bed| {
        let mut db = bed.fresh();
        write(&mut db, "a", b"1");
        db.release().unwrap();
        db.acquire().unwrap();
        assert!(
            db.pass(1, false, WHEN)
                .unwrap_err()
                .said
                .contains("snapshot")
        );
        assert!(
            db.pass(2, false, WHEN)
                .unwrap_err()
                .said
                .contains("snapshot")
        );
        let snapshot = db.pass(1, true, WHEN).unwrap().unwrap();
        assert!(snapshot.file.snapshot());
    });
}

#[test]
fn a_file_carries_the_clock_sample_it_was_given_and_nothing_else_from_outside() {
    both(|bed| {
        let mut db = bed.fresh();
        db.release().unwrap();
        db.acquire().unwrap();
        let file = db.pass(1, true, 1234).unwrap().unwrap().file;
        assert_eq!(file.timestamp_ms, 1234);
        let later = ChangeFile {
            timestamp_ms: 1234,
            ..ChangeFile::decode(&file.encode()).unwrap()
        };
        assert_eq!(later.encode(), file.encode());
        // The header holds no WAL salts, which SQLite makes up at random.
        assert_eq!(file.encode()[48..100], [0; 52]);
    });
}

#[test]
fn a_database_sqlite_wrote_and_the_reference_encoded_restores_and_opens() {
    both(|bed| {
        let file = ChangeFile::decode(include_bytes!("vectors/real.ltx")).unwrap();
        let mut db = bed.restored(&[file]).unwrap();
        db.begin().unwrap();
        let rows = db
            .txn()
            .unwrap()
            .sql("SELECT name FROM fruit WHERE id = 7", &[]);
        assert_eq!(rows.unwrap(), [[Value::Text("pear7".into())]]);
        db.rollback().unwrap();
    });
}

#[test]
fn a_rolled_back_transaction_never_reaches_a_file_even_after_spilling() {
    both(|bed| {
        let mut db = bed.fresh();
        let first = pass(&mut db, 1, true).unwrap();
        write(&mut db, "before", b"x");
        // Far more than the page cache holds, so SQLite pushes pages into the log early.
        db.begin().unwrap();
        for i in 0..200 {
            let key = format!("big/{i}");
            db.txn().unwrap().put(key.as_bytes(), &[7; 4000]).unwrap();
        }
        let log = bed.disk.files.read(&db.wal_path()).len();
        assert!(
            log > 100 * 4096,
            "expected spilled frames, log is {log} bytes"
        );
        // A pass during the open transaction sees only the commit before it.
        let during = capture(&mut db, 2, false).unwrap();
        assert_eq!(during.seq, 1);
        let during = during.file;
        assert!(during.pages.len() < 10, "{} pages", during.pages.len());
        assert_eq!(keys(&[first.clone(), during.clone()]), ["before"]);
        db.rollback().unwrap();
        assert_eq!(
            pass(&mut db, 3, false),
            None,
            "the rollback left nothing to copy"
        );
        write(&mut db, "after", b"y");
        let later = pass(&mut db, 3, false).unwrap();
        assert_eq!(keys(&[first, during, later]), ["after", "before"]);
    });
}

// SQLite resets the log only once every frame is checkpointed, and the capturer lets only what it copied be
// checkpointed. So after a handler that spilled and rolled back, a new log with no frame committed is SQLite's reset
// only when the log before it was copied up to the writer's last commit; one that lost a commit nothing copied was
// changed where it lay (review of 38570b342f).
#[test]
fn a_log_that_lost_frames_nothing_copied_after_a_rollback_is_damage() {
    let bed = Bed::simulated();
    let mut db = bed.fresh();
    pass(&mut db, 1, true).unwrap();
    write(&mut db, "a", b"1");
    pass(&mut db, 2, false).unwrap();
    // A header SQLite wrote, under salts the next log will not have.
    let older = bed.disk.files.read(&db.wal_path())[..32].to_vec();
    assert!(db.checkpoint().unwrap());
    db.release().unwrap();
    write(&mut db, "b", b"2");
    assert_ne!(bed.disk.files.read(&db.wal_path())[..32], older[..]);
    db.acquire().unwrap();
    db.pass(3, false, WHEN).unwrap().unwrap();
    // Committed after the last read, so not copied.
    write(&mut db, "c", b"3");
    db.begin().unwrap();
    for i in 0..200 {
        let key = format!("big/{i}");
        db.txn().unwrap().put(key.as_bytes(), &[7; 4000]).unwrap();
    }
    db.rollback().unwrap();
    // The log now begins with a valid header under other salts, so it parses as a new log with no frame.
    let mut log = bed.disk.files.read(&db.wal_path());
    log[..32].copy_from_slice(&older);
    bed.disk.files.write(&db.wal_path(), &log).unwrap();
    db.release().unwrap();
    let held = db.acquire();
    assert!(
        held.is_err(),
        "a log that lost commit c, which nothing copied, passed as SQLite's reset"
    );
}

// `pass` refuses a page past the end of the database, because LTX cannot hold one. That
// is only safe if nothing a handler can do makes a real database shrink.
#[test]
fn a_handler_cannot_make_the_database_shrink() {
    both(|bed| {
        let mut db = bed.fresh();
        let first = pass(&mut db, 1, true).unwrap();
        db.begin().unwrap();
        let mut t = db.txn().unwrap();
        t.sql("PRAGMA auto_vacuum=FULL", &[]).unwrap();
        t.sql("CREATE TABLE big(x)", &[]).unwrap();
        t.sql("INSERT INTO big VALUES (zeroblob(200000))", &[])
            .unwrap();
        db.commit().unwrap();
        let grown = pass(&mut db, 2, false).unwrap();
        assert!(grown.db_pages > first.db_pages);

        db.begin().unwrap();
        let mut t = db.txn().unwrap();
        t.sql("DELETE FROM big", &[]).unwrap();
        t.sql("PRAGMA incremental_vacuum", &[]).unwrap();
        assert!(t.sql("VACUUM", &[]).is_err());
        t.sql("DROP TABLE big", &[]).unwrap();
        db.commit().unwrap();
        let emptied = pass(&mut db, 3, false).unwrap();
        assert_eq!(emptied.db_pages, grown.db_pages);
        rebuild(&[first, grown, emptied]).unwrap();
    });
}

#[test]
fn a_committed_transaction_that_spilled_arrives_whole() {
    both(|bed| {
        let mut db = bed.fresh();
        let first = pass(&mut db, 1, true).unwrap();
        db.begin().unwrap();
        for i in 0..200 {
            let key = format!("big/{i:03}");
            db.txn().unwrap().put(key.as_bytes(), &[7; 4000]).unwrap();
        }
        db.commit().unwrap();
        let file = pass(&mut db, 2, false).unwrap();
        assert_eq!(keys(&[first, file]).len(), 200);
    });
}

#[test]
fn a_checkpoint_stops_at_the_capturers_read_and_commits_after_it_survive_a_reset() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        write(&mut db, "a", b"1");
        write(&mut db, "b", b"2");
        files.push(pass(&mut db, 2, false).unwrap());
        write(&mut db, "c", b"3");
        assert!(
            db.checkpoint().unwrap(),
            "everything visible has been copied"
        );
        // "c" is past the reader, so it is still in the log, and no reset can occur.
        write(&mut db, "d", b"4");
        files.push(pass(&mut db, 3, false).unwrap());
        assert_eq!(keys(&files), ["a", "b", "c", "d"]);
        // Copy everything into the database file, then drop the reader, so the next
        // commit restarts the log from its first frame under new salts.
        assert!(db.checkpoint().unwrap());
        db.release().unwrap();
        write(&mut db, "e", b"5");
        db.acquire().unwrap();
        files.push(db.pass(4, false, WHEN).unwrap().unwrap().file);
        assert_eq!(keys(&files), ["a", "b", "c", "d", "e"]);
        // The capturer's old position is meaningless now. It starts again at frame one.
        assert!(db.log_pages() < 10, "{} frames", db.log_pages());
    });
}

#[test]
fn a_checkpoint_is_refused_until_the_capturer_has_copied_what_it_can_see() {
    both(|bed| {
        let mut db = bed.fresh();
        pass(&mut db, 1, true).unwrap();
        write(&mut db, "a", b"1");
        db.release().unwrap();
        assert!(!db.checkpoint().unwrap(), "no reader");
        db.acquire().unwrap();
        assert!(!db.checkpoint().unwrap(), "seen but not copied");
        db.pass(2, false, WHEN).unwrap().unwrap();
        assert!(db.checkpoint().unwrap());
    });
}

// A reader that starts on a fully copied log reads the database file, so SQLite does
// not stop a checkpoint at it, and commits reset the log under it. If a checkpoint ran
// here, the next commit could reset the log over a frame no file holds.
#[test]
fn a_reader_on_a_fully_copied_log_holds_nothing_back_so_no_checkpoint_runs_under_it() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        write(&mut db, "a", b"1");
        files.push(pass(&mut db, 2, false).unwrap());
        assert!(db.checkpoint().unwrap());
        db.release().unwrap();
        db.acquire().unwrap();

        write(&mut db, "b", b"2");
        assert!(
            !db.checkpoint().unwrap(),
            "the log reset under the reader, and 'b' is not in a file yet"
        );
        write(&mut db, "c", b"3");
        files.push(pass(&mut db, 3, false).unwrap());
        assert_eq!(keys(&files), ["a", "b", "c"]);
    });
}

#[test]
fn a_handler_is_all_or_nothing_and_sees_its_own_writes() {
    both(|bed| {
        let mut db = bed.fresh();
        db.begin().unwrap();
        let mut t = db.txn().unwrap();
        t.put(b"a", b"1").unwrap();
        t.put(b"b", b"2").unwrap();
        assert_eq!(t.get(b"a").unwrap().unwrap(), b"1");
        assert_eq!(t.list(b"").unwrap().len(), 2);
        db.rollback().unwrap();
        assert_eq!(db.seq(), 0);
        db.begin().unwrap();
        assert_eq!(db.txn().unwrap().get(b"a").unwrap(), None);
        assert_eq!(db.commit().unwrap(), 0, "a read commits nothing new");
        db.begin().unwrap();
        db.txn().unwrap().put(b"a", b"1").unwrap();
        db.txn().unwrap().delete(b"a").unwrap();
        assert_eq!(db.commit().unwrap(), 1);
    });
}

#[test]
fn an_actors_own_sql_cannot_touch_what_capture_relies_on() {
    both(|bed| {
        let mut db = bed.fresh();
        db.begin().unwrap();
        let mut t = db.txn().unwrap();
        t.sql("CREATE TABLE mine(x)", &[]).unwrap();
        t.sql("INSERT INTO mine VALUES (1)", &[]).unwrap();
        assert_eq!(t.sql("SELECT x FROM mine", &[]).unwrap().len(), 1);
        for bad in [
            "SELECT * FROM _temperd_kv",
            "DELETE FROM _temperd_meta",
            "DROP TABLE _temperd_kv",
            "PRAGMA journal_mode=DELETE",
            "PRAGMA wal_checkpoint",
            "ATTACH DATABASE ':memory:' AS other",
            "SELECT load_extension('x')",
            "COMMIT",
            "ROLLBACK",
        ] {
            assert!(t.sql(bad, &[]).is_err(), "{bad}");
        }
        // A rejected statement leaves the handler running, and the library's own tables work.
        t.put(b"k", b"v").unwrap();
        assert_eq!(db.commit().unwrap(), 1);
        // Raw SQL counts as a write by itself.
        db.begin().unwrap();
        db.txn()
            .unwrap()
            .sql("INSERT INTO mine VALUES (2)", &[])
            .unwrap();
        assert_eq!(db.commit().unwrap(), 2);
    });
}

#[test]
fn bound_values_stay_values_and_keep_the_guards() {
    both(|bed| {
        let mut db = bed.fresh();
        db.begin().unwrap();
        let mut t = db.txn().unwrap();
        t.sql("CREATE TABLE mine(id INTEGER, name TEXT)", &[])
            .unwrap();
        // Text that would be SQL if it were pasted in.
        let hostile = "x'); DROP TABLE mine; --";
        t.sql(
            "INSERT INTO mine VALUES (?1, ?2)",
            &[Value::Integer(7), Value::Text(hostile.into())],
        )
        .unwrap();
        assert_eq!(
            t.sql("SELECT name FROM mine WHERE id = ?1", &[Value::Integer(7)])
                .unwrap(),
            [[Value::Text(hostile.into())]]
        );
        // The wrong number of values is an error, either way.
        assert!(t.sql("SELECT ?1, ?2", &[Value::Integer(1)]).is_err());
        assert!(t.sql("SELECT 1", &[Value::Integer(1)]).is_err());
        // A value cannot name a table, so the guard on reserved tables still decides.
        assert!(
            t.sql("SELECT * FROM _temperd_kv WHERE key = ?1", &[Value::Null])
                .is_err()
        );
        t.sql("INSERT INTO mine VALUES (?1, NULL)", &[Value::Integer(8)])
            .unwrap();
        assert_eq!(db.commit().unwrap(), 1);
        // A bound write on a read-only context is still refused.
        let (mut writer, _capturer) = db.split();
        let mut reader = writer.reader();
        assert!(
            reader
                .sql("INSERT INTO mine VALUES (?1, NULL)", &[Value::Integer(9)])
                .is_err()
        );
        assert_eq!(
            reader.sql("SELECT COUNT(*) FROM mine", &[]).unwrap(),
            [[Value::Integer(2)]]
        );
    });
}

#[test]
fn a_transaction_past_the_size_cap_fails_and_changes_nothing() {
    both(|bed| {
        let config = Config {
            max_db_bytes: 64 * 4096,
            ..Config::default()
        };
        let mut db = ActorDb::install(&bed.disk, &bed.dir("a"), &[], &config).unwrap();
        db.begin().unwrap();
        let mut failed = false;
        for i in 0..200 {
            let key = format!("big/{i}");
            if db.txn().unwrap().put(key.as_bytes(), &[7; 4000]).is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed, "the cap never applied");
        // SQLite has already rolled back. The handler must not be able to carry on
        // outside a transaction, where each statement would commit by itself.
        assert!(db.txn().is_err());
        assert!(db.commit().is_err());
        assert!(!db.in_handler());
        assert_eq!(db.seq(), 0);
        write(&mut db, "small", b"ok");
        assert_eq!(db.seq(), 1);
    });
}

/// The cap is a size a database may have, so one exactly at it goes on being written on the pages it frees. A check
/// that refused a database at its cap, and not only one past it, would refuse each of its writes for good
/// (t-v2-actor-at-its-cap-stops).
#[test]
fn a_database_exactly_at_its_cap_replaces_a_large_row_on_the_pages_it_frees() {
    fn pages(db: &mut ActorDb) -> Vec<Vec<Value>> {
        db.begin().unwrap();
        let pages = db.txn().unwrap().sql("PRAGMA page_count", &[]).unwrap();
        db.rollback().unwrap();
        pages
    }
    both(|bed| {
        let mut measured = bed.fresh();
        write(&mut measured, "large", &[1; 400_000]);
        let size = pages(&mut measured);
        let [Value::Integer(count)] = size[0][..] else {
            panic!("{size:?}")
        };
        let config = Config {
            max_db_bytes: count as u64 * 4096,
            ..Config::default()
        };
        let mut db = ActorDb::install(&bed.disk, &bed.dir("b"), &[], &config).unwrap();
        // The same write takes this database to its cap exactly, and commits.
        write(&mut db, "large", &[1; 400_000]);
        assert_eq!(pages(&mut db), size);

        db.begin().unwrap();
        db.txn().unwrap().delete(b"large").unwrap();
        db.txn().unwrap().put(b"large", &[2; 400_000]).unwrap();
        assert_eq!(db.commit().unwrap(), 2);
        assert_eq!(pages(&mut db), size);

        // With a cap one page smaller, that first write is one page over it, and is refused.
        let config = Config {
            max_db_bytes: (count as u64 - 1) * 4096,
            ..Config::default()
        };
        let mut one_over = ActorDb::install(&bed.disk, &bed.dir("c"), &[], &config).unwrap();
        let before = pages(&mut one_over);
        one_over.begin().unwrap();
        let refused = one_over
            .txn()
            .unwrap()
            .put(b"large", &[1; 400_000])
            .unwrap_err();
        assert_eq!(refused.kind, FailureKind::AtItsCap);
        one_over.rollback().unwrap();
        assert_eq!(pages(&mut one_over), before);
        assert_eq!(one_over.seq(), 0);

        // Past the cap, only the transaction that went there is rolled back.
        db.begin().unwrap();
        let refused = db.txn().unwrap().put(b"more", &[3; 400_000]).unwrap_err();
        assert_eq!(refused.kind, FailureKind::AtItsCap);
        db.rollback().unwrap();
        assert_eq!(pages(&mut db), size);
        db.begin().unwrap();
        assert_eq!(
            db.txn().unwrap().get(b"large").unwrap(),
            Some(vec![2; 400_000])
        );
        assert_eq!(db.txn().unwrap().get(b"more").unwrap(), None);
        db.rollback().unwrap();
    });
}

#[test]
fn a_restore_refuses_a_damaged_image() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut snapshot = pass(&mut db, 1, true).unwrap();
        for page in snapshot.pages.values_mut().skip(1) {
            page.fill(0xAB);
        }
        assert!(
            bed.restored(&[snapshot.clone()])
                .unwrap_err()
                .said
                .contains("post-apply")
        );

        // With checksums to match, as a writer who was wrong about SQLite would leave
        // them, the damage is still caught, by SQLite's own check of what it was given.
        let mut sums = PageSums::default();
        sums.apply(snapshot.db_pages, &snapshot.pages);
        snapshot.post_apply = sums.rolling();
        let bytes = snapshot.encode();
        let decoded = ChangeFile::decode(&bytes).unwrap();
        let error = bed.restored(&[decoded]).unwrap_err();
        assert!(!error.said.contains("checksum"), "{error}");
    });
}

#[test]
fn a_clean_close_then_a_reopen_keeps_everything_and_copies_nothing_again() {
    both(|bed| {
        let mut db = bed.fresh();
        pass(&mut db, 1, true).unwrap();
        write(&mut db, "a", b"1");
        pass(&mut db, 2, false).unwrap();
        drop(db);
        let mut db = ActorDb::reopen(&bed.disk, &bed.dir("a"), &Config::default(), None).unwrap();
        assert_eq!(db.seq(), 1);
        assert_eq!(pass(&mut db, 3, false), None, "already in a file");
        let first = pass(&mut db, 1, true).unwrap();
        assert_eq!(keys(&[first]), ["a"]);
    });
}

fn rows(db: &mut ActorDb) -> (u64, Vec<String>) {
    db.begin().unwrap();
    let found = db
        .txn()
        .unwrap()
        .list(b"")
        .unwrap()
        .into_iter()
        .map(|(k, _)| String::from_utf8(k).unwrap())
        .collect();
    db.rollback().unwrap();
    (db.seq(), found)
}

#[test]
fn a_crash_keeps_commits_and_the_sequence_number_together() {
    let bed = Bed::simulated();
    let mut db = bed.fresh();
    for k in ["a", "b", "c"] {
        write(&mut db, k, b"1");
    }
    bed.sim.as_ref().unwrap().crash();
    drop(db);
    let mut db = ActorDb::reopen(&bed.disk, &bed.dir("a"), &Config::default(), None).unwrap();
    assert_eq!(rows(&mut db), (3, vec!["a".into(), "b".into(), "c".into()]));
}

// The sequence number commits in the same transaction as the data, so on every disk
// that SQLite can recover from, the two agree.
#[test]
fn power_loss_keeps_commits_and_the_sequence_number_together() {
    let names: Vec<String> = (0..12).map(|k| format!("k{k:02}")).collect();
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..60 {
        let bed = Bed::simulated();
        let mut db = bed.fresh();
        let mut kept_at_checkpoint = 0;
        for (i, k) in names.iter().enumerate() {
            write(&mut db, k, &[1; 3000]);
            if i == 5 {
                pass(&mut db, 1, true).unwrap();
                assert!(db.checkpoint().unwrap());
                kept_at_checkpoint = 6;
            }
        }
        bed.sim.as_ref().unwrap().power_loss(seed);
        drop(db);
        let mut db = ActorDb::reopen(&bed.disk, &bed.dir("a"), &Config::default(), None).unwrap();
        let (seq, found) = rows(&mut db);
        assert_eq!(found.as_slice(), &names[..found.len()], "seed {seed}");
        assert_eq!(seq as usize, found.len(), "seed {seed}");
        assert!(found.len() >= kept_at_checkpoint, "seed {seed}: {found:?}");
        outcomes.insert(found.len());
    }
    assert!(outcomes.len() > 1, "sector choices changed nothing");
}

// ---- Timers ----

fn in_handler<T>(
    db: &mut ActorDb,
    f: impl FnOnce(&mut temperd_storage::db::Txn<'_>) -> Result<T, Failure>,
) -> T {
    db.begin().unwrap();
    let out = f(&mut db.txn().unwrap()).unwrap();
    db.commit().unwrap();
    out
}

#[test]
fn timers_fire_in_deadline_then_name_order_and_only_when_due() {
    both(|bed| {
        let mut db = bed.fresh();
        in_handler(&mut db, |txn| {
            txn.set_timer("b", 10, b"", 0)?;
            txn.set_timer("a", 10, b"", 0)?;
            txn.set_timer("c", 5, b"", 0)
        });
        db.begin().unwrap();
        let mut txn = db.txn().unwrap();
        assert!(txn.next_due_timer(4).unwrap().is_none());
        assert_eq!(txn.next_due_timer(5).unwrap().unwrap().name, "c");
        txn.cancel_timer("c").unwrap();
        assert_eq!(txn.next_due_timer(10).unwrap().unwrap().name, "a");
        assert_eq!(txn.timer_summary().unwrap(), (Some(10), None));
        db.rollback().unwrap();
    });
}

#[test]
fn a_rollback_undoes_a_timer_and_a_generation_differs_within_saved_rows() {
    both(|bed| {
        let mut db = bed.fresh();
        in_handler(&mut db, |txn| txn.set_timer("a", 10, b"1", 2));
        db.begin().unwrap();
        db.txn().unwrap().set_timer("b", 10, b"", 0).unwrap();
        db.txn().unwrap().cancel_timer("a").unwrap();
        db.rollback().unwrap();
        let rows = in_handler(&mut db, |txn| txn.timers());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "a");
        let first = rows[0].generation;
        // A handler that sets its own name keeps the new row when its firing ends.
        in_handler(&mut db, |txn| txn.set_timer("a", 20, b"2", 1));
        let row = in_handler(&mut db, |txn| txn.timer("a")).unwrap();
        assert_ne!(row.generation, first);
        assert_eq!((row.deadline_ms, row.attempt, row.retries_left), (20, 0, 1));
        in_handler(&mut db, |txn| txn.timer_fired("a", first));
        assert!(
            in_handler(&mut db, |txn| txn.timer("a")).is_some(),
            "the new setting stays"
        );
        in_handler(&mut db, |txn| txn.timer_fired("a", row.generation));
        assert!(in_handler(&mut db, |txn| txn.timer("a")).is_none());
    });
}

#[test]
fn a_retry_spends_one_and_moves_the_deadline_for_its_own_setting_alone() {
    both(|bed| {
        let mut db = bed.fresh();
        in_handler(&mut db, |txn| txn.set_timer("a", 10, b"", 2));
        let row = in_handler(&mut db, |txn| txn.timer("a")).unwrap();
        assert!(in_handler(&mut db, |txn| txn.timer_retry(
            "a",
            row.generation,
            99
        )));
        let after = in_handler(&mut db, |txn| txn.timer("a")).unwrap();
        assert_eq!(
            (after.deadline_ms, after.attempt, after.retries_left),
            (99, 1, 1)
        );
        assert!(!in_handler(&mut db, |txn| txn.timer_retry(
            "a",
            row.generation + 7,
            5
        )));
    });
}

/// A run that changes only the name of the current entry has to reach a file like any other, or
/// its ticket would pass before the name is stored and the old entry would be retired too early.
#[test]
fn a_write_of_the_current_entry_alone_raises_seq_and_reaches_a_file() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        let before = db.seq();
        in_handler(&mut db, |txn| txn.set_current_entry(Some("wake/k")));
        assert_eq!(db.seq(), before + 1);
        files.push(pass(&mut db, 2, false).expect("the name is in a file"));
        let image = rebuild(&files).unwrap();
        let c = open_image(image).unwrap();
        assert_eq!(
            image_timers(&c).unwrap(),
            (vec![], Some("wake/k".to_owned()))
        );
        // A cleanup writes nothing, and relies on seq staying where it is.
        in_handler(&mut db, |txn| txn.timer_summary());
        assert_eq!(db.seq(), before + 1);
    });
}

#[test]
fn a_timer_reaches_another_owner_through_the_same_files() {
    both(|bed| {
        let mut db = bed.fresh();
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        in_handler(&mut db, |txn| {
            txn.set_timer("a", 10, b"payload", 3)?;
            txn.set_current_entry(Some("wake/k"))
        });
        files.push(pass(&mut db, 2, false).unwrap());
        let mut other = bed.restored(&files).unwrap();
        let row = in_handler(&mut other, |txn| txn.timer("a")).unwrap();
        assert_eq!(row.payload, b"payload");
        assert_eq!(row.retries_left, 3);
        assert_eq!(
            in_handler(&mut other, |txn| txn.timer_summary()),
            (Some(10), Some("wake/k".to_owned()))
        );
    });
}

#[test]
fn an_actors_own_sql_cannot_touch_the_timer_tables() {
    both(|bed| {
        let mut db = bed.fresh();
        db.begin().unwrap();
        let mut txn = db.txn().unwrap();
        for statement in [
            "SELECT * FROM _temperd_timers",
            "DELETE FROM _temperd_timers",
            "SELECT * FROM _temperd_wake",
            "UPDATE _temperd_wake SET current = 'x'",
        ] {
            assert!(txn.sql(statement, &[]).is_err(), "{statement}");
        }
        db.rollback().unwrap();
    });
}

/// An image made before these tables existed opens, gains them, and keeps what it held.
#[test]
fn a_database_from_before_the_timer_tables_restores_and_gains_them() {
    both(|bed| {
        let old = rusqlite::Connection::open_in_memory().unwrap();
        old.pragma_update(None, "page_size", 4096).unwrap();
        old.execute_batch(
            "CREATE TABLE _temperd_kv(key BLOB PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;
             CREATE TABLE _temperd_meta(id INTEGER PRIMARY KEY CHECK (id = 1), seq INTEGER NOT NULL);
             INSERT INTO _temperd_meta VALUES (1, 7);
             INSERT INTO _temperd_kv VALUES (CAST('a' AS BLOB), CAST('1' AS BLOB));",
        )
        .unwrap();
        let image = old.serialize(rusqlite::MAIN_DB).unwrap().to_vec();
        let (db_pages, pages) = image_pages(&image);
        let mut sums = PageSums::default();
        sums.apply(db_pages, &pages);
        let file = ChangeFile {
            min_txid: 1,
            txid: 1,
            timestamp_ms: 0,
            db_pages,
            pre_apply: 0,
            post_apply: sums.rolling(),
            pages,
        };
        let mut restored = bed.restored(&[file]).unwrap();
        assert_eq!(restored.seq(), 7);
        assert_eq!(
            in_handler(&mut restored, |txn| txn.get(b"a")),
            Some(b"1".to_vec())
        );
        in_handler(&mut restored, |txn| txn.set_timer("t", 10, b"", 0));
        assert_eq!(restored.seq(), 8);
        assert!(in_handler(&mut restored, |txn| txn.timer("t")).is_some());
    });
}

/// A byte a disk changed in temperd's own schema is damage at the open, though SQLite parses the statement and calls
/// nothing corrupt (belfry seed 8): `key` read as `kdy`.
#[test]
fn a_database_whose_own_schema_reads_otherwise_is_damage_at_its_open() {
    both(|bed| {
        let changed = rusqlite::Connection::open_in_memory().unwrap();
        changed.pragma_update(None, "page_size", 4096).unwrap();
        changed
            .execute_batch(
                "CREATE TABLE _temperd_kv(kdy BLOB PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;
                 CREATE TABLE _temperd_meta(id INTEGER PRIMARY KEY CHECK (id = 1), seq INTEGER NOT NULL);
                 INSERT INTO _temperd_meta VALUES (1, 7);",
            )
            .unwrap();
        let image = changed.serialize(rusqlite::MAIN_DB).unwrap().to_vec();
        let (db_pages, pages) = image_pages(&image);
        let mut sums = PageSums::default();
        sums.apply(db_pages, &pages);
        let file = ChangeFile {
            min_txid: 1,
            txid: 1,
            timestamp_ms: 0,
            db_pages,
            pre_apply: 0,
            post_apply: sums.rolling(),
            pages,
        };
        let error = bed.restored(&[file]).unwrap_err();
        assert_eq!(error.kind, FailureKind::DiskRefused, "{error}");
        assert!(error.said.contains("kdy"), "{error}");
    });
}

#[test]
fn failed_log_read_is_not_an_empty_pass_or_a_reset() {
    let bed = Bed::simulated();
    let mut db = bed.fresh();
    let first = pass(&mut db, 1, true).unwrap();
    let disk = bed.sim.as_ref().unwrap();
    disk.refuse_next_read(true);
    assert_eq!(
        db.pass(2, false, WHEN).unwrap_err().kind,
        FailureKind::DiskRefused
    );
    disk.refuse_next_read(true);
    assert_eq!(db.checkpoint().unwrap_err().kind, FailureKind::DiskRefused);
    write(&mut db, "survives", b"v");
    let second = pass(&mut db, 2, false).unwrap();
    assert_eq!(keys(&[first, second]), ["survives"]);
}

#[test]
fn first_snapshot_refuses_an_unreadable_sqlite_page() {
    let bed = Bed::simulated();
    let mut db = bed.fresh();
    write(&mut db, "uncached", &[42; 400_000]);
    db.acquire().unwrap();
    let disk = bed.sim.as_ref().unwrap();
    disk.refuse_sqlite_page();
    let result = db.pass(1, true, WHEN);
    assert_eq!(disk.take_failed_reads(), 1);
    assert!(result.is_err(), "snapshot accepted a failed page read");
}

#[test]
fn a_transient_header_write_error_aborts_the_mode_switch() {
    let bed = Bed::simulated();
    bed.sim.as_ref().unwrap().refuse_header_write();
    let open = ActorDb::install(&bed.disk, &bed.dir("a"), &[], &Config::default());
    assert!(open.is_err(), "started after a failed WAL switch");
    let mut db = bed.fresh();
    assert!(pass(&mut db, 1, true).is_some());
}

#[test]
fn backup_matches_every_source_byte_after_schema_changes() {
    both(|bed| {
        let mut db = bed.fresh();
        db.begin().unwrap();
        db.txn().unwrap().sql("CREATE TABLE extra(n)", &[]).unwrap();
        db.commit().unwrap();
        let first = pass(&mut db, 1, true).unwrap();
        let source = rusqlite::Connection::open_with_flags_and_vfs(
            ActorDb::path(&bed.dir("a")),
            rusqlite::OpenFlags::default(),
            bed.disk.vfs.as_deref().unwrap(),
        )
        .unwrap();
        let expected = source.serialize(rusqlite::MAIN_DB).unwrap();
        assert_eq!(rebuild(&[first]).unwrap(), expected.to_vec());
    });
}

#[test]
fn incremental_vacuum_round_trips_shrink_and_regrowth_in_one_pass() {
    use temperd_storage::Vacuum;
    both(|bed| {
        let mut db = ActorDb::install_with_vacuum(
            &bed.disk,
            &bed.dir("a"),
            &[],
            &Config::default(),
            Vacuum::Incremental,
        )
        .unwrap();
        write(&mut db, "old", &[1; 48_000]);
        let mut files = vec![pass(&mut db, 1, true).unwrap()];
        write(&mut db, "old", &[2; 48_000]);
        db.begin().unwrap();
        db.txn().unwrap().delete(b"old").unwrap();
        db.commit().unwrap();
        write(&mut db, "new", &[3; 12_000]);
        files.push(pass(&mut db, 2, false).unwrap());
        assert!(files[1].db_pages < files[0].db_pages);
        let whole = pass(&mut db, 3, true).unwrap();
        assert_eq!(rebuild(&files).unwrap(), rebuild(&[whole]).unwrap());
        assert!(db.checkpoint().unwrap());
        write(&mut db, "larger", &[4; 80_000]);
        files.push(pass(&mut db, 3, false).unwrap());
        let whole = pass(&mut db, 4, true).unwrap();
        let image = rebuild(&files).unwrap();
        assert_eq!(image, rebuild(&[whole]).unwrap());
        let mut restored = bed.restored(&files).unwrap();
        assert_eq!(
            image,
            rebuild(&[pass(&mut restored, 1, true).unwrap()]).unwrap()
        );
        assert_eq!(keys(&files), ["larger", "new"]);
    });
}

#[test]
fn opting_in_keeps_legacy_images_unchanged() {
    both(|bed| {
        let mut db = bed.fresh();
        write(&mut db, "kept", &[1; 16_000]);
        let first = pass(&mut db, 1, true).unwrap();
        let mut restored = ActorDb::install_with_vacuum(
            &bed.disk,
            &bed.dir("b"),
            std::slice::from_ref(&first),
            &Config::default(),
            temperd_storage::Vacuum::Incremental,
        )
        .unwrap();
        assert_eq!(pass(&mut restored, 1, true).unwrap(), first);
    });
}
