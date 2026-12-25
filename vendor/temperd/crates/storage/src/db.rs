//! The real database of one actor, and the capturer that copies commits out of it.
//!
//! Three connections share the file. The writer runs handlers. The reader is the
//! capturer's: it keeps a read transaction open, which stops SQLite resetting the
//! log under frames it has not copied. The third runs checkpoints, because SQLite
//! refuses a checkpoint from a connection with a transaction open.
//!
//! [`Writer`] and [`Capturer`] are separate values, so that a long pass of the capturer
//! leaves handlers running. [`ActorDb`] holds both, for code on one thread. With threads
//! see [`crate::local`], which holds the rule they share: no commit may land during
//! [`Capturer::acquire`] or [`Capturer::checkpoint`].
//!
//! Everything goes through [`LocalDisk`]: the SQLite disk layer (VFS) by name, and
//! the same files as plain bytes. Production passes SQLite's default and `std::fs`.
//! Tests pass an in-memory disk.
use crate::{
    Config, Vacuum,
    failure::{Failure, FailureKind},
    ltx::{ChangeFile, PAGE_SIZE, PageSums, image_pages, rebuild},
    wal::Wal,
    written::{Damage, Written, corrupt},
};
use rusqlite::{
    Connection, MAIN_DB, OpenFlags, OptionalExtension,
    hooks::{AuthAction, Authorization},
    params,
    types::Value,
};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    ffi::c_int,
    fmt, fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

type Result<T = ()> = std::result::Result<T, Failure>;
const RESERVED: &str = "_temperd_";
const SCHEMA: &str = "BEGIN;
    CREATE TABLE IF NOT EXISTS _temperd_kv(key BLOB PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS _temperd_meta(id INTEGER PRIMARY KEY CHECK (id = 1), seq INTEGER NOT NULL);
    INSERT OR IGNORE INTO _temperd_meta VALUES (1, 0);
    CREATE TABLE IF NOT EXISTS _temperd_timers(
      name TEXT PRIMARY KEY, deadline_ms INTEGER NOT NULL, payload BLOB NOT NULL,
      retries_left INTEGER NOT NULL, attempt INTEGER NOT NULL, generation INTEGER NOT NULL,
      gave_up INTEGER NOT NULL DEFAULT 0
    ) WITHOUT ROWID;
    CREATE INDEX IF NOT EXISTS _temperd_timers_due ON _temperd_timers(deadline_ms, name);
    CREATE TABLE IF NOT EXISTS _temperd_wake(
      id INTEGER PRIMARY KEY CHECK (id = 1), current TEXT, next_generation INTEGER NOT NULL
    );
    INSERT OR IGNORE INTO _temperd_wake VALUES (1, NULL, 1);
    COMMIT;";

/// One row of `sqlite_master`: its type, its name, its table's name and the statement that made it.
type SchemaRow = (String, String, String, Option<String>);

/// A row of temperd's own in a database's schema that `SCHEMA` does not make, if there is one: what this process never
/// wrote, as a byte a disk changed in `sqlite_master` makes it. A statement SQLite parses still differs (`key` read as
/// `kdy`), and SQLite calls nothing corrupt then (belfry seed 8, t-v2-temperd-schema-damage). Each row of temperd's own
/// is one `SCHEMA` makes, for only `SCHEMA` makes them and its actors may not touch them (`permitted`). A row may be
/// missing: a database from before a table existed gains it at its open. The actor's own tables are its own, and are
/// not compared.
pub fn foreign_schema(c: &Connection) -> rusqlite::Result<Option<String>> {
    let made = Connection::open_in_memory()?;
    made.execute_batch(SCHEMA)?;
    let own = schema_rows(&made)?;
    Ok(schema_rows(c)?
        .into_iter()
        .find(|row| reserved(row) && !own.contains(row))
        .map(|(kind, name, _, sql)| {
            format!("its schema holds {kind} {name} as {sql:?}, which temperd never makes")
        }))
}

/// Every row of `sqlite_master`.
fn schema_rows(c: &Connection) -> rusqlite::Result<BTreeSet<SchemaRow>> {
    let mut query = c.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master")?;
    let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

/// Whether a row of `sqlite_master` names temperd's own, by its name or its table's.
fn reserved((_, name, table, _): &SchemaRow) -> bool {
    [name, table]
        .iter()
        .any(|name| name.to_ascii_lowercase().starts_with(RESERVED))
}

/// SQL that would stop the capturer seeing commits, or change what it relies on.
const FORBIDDEN_PRAGMAS: &[&str] = &[
    "journal_mode",
    "locking_mode",
    "synchronous",
    "wal_autocheckpoint",
    "wal_checkpoint",
    "writable_schema",
    "page_size",
    "max_page_count",
    "cache_size",
    "cache_spill",
    "temp_store",
    "mmap_size",
];

fn text(e: impl Into<Failure>) -> Failure {
    e.into()
}

thread_local! {
    /// What SQLite last said about the log on this thread. A commit reads it straight after
    /// the call that made SQLite say it, with nothing in between.
    static LOG_FRAMES: Cell<Option<u64>> = const { Cell::new(None) };
}
fn note_log_frames(_: &rusqlite::hooks::Wal, frames: c_int) -> rusqlite::Result<()> {
    LOG_FRAMES.set(Some(u64::try_from(frames).unwrap_or(0)));
    Ok(())
}

/// The files under a [`LocalDisk`], for what SQLite does not do itself.
pub trait LocalFiles: fmt::Debug + Send + Sync {
    /// A file's bytes. Empty if it does not exist.
    fn read(&self, path: &str) -> Vec<u8>;
    /// Read a log, distinguishing absence from I/O failure. Legacy adapters
    /// retain their original read semantics until they override this method.
    fn try_read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        Ok(Some(self.read(path)))
    }
    /// `len` bytes of a file from `offset`, or fewer where it ends.
    fn read_range(&self, path: &str, offset: usize, len: usize) -> Vec<u8> {
        let bytes = self.read(path);
        bytes
            .get(offset..)
            .map_or_else(Vec::new, |rest| rest[..rest.len().min(len)].to_vec())
    }
    /// As [`Self::read_range`], with a read the disk refused told apart from a file that ends there or is not there.
    fn try_read_range(&self, path: &str, offset: usize, len: usize) -> Result<Vec<u8>> {
        let bytes = self.try_read(path)?.unwrap_or_default();
        Ok(bytes
            .get(offset..)
            .map_or_else(Vec::new, |rest| rest[..rest.len().min(len)].to_vec()))
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result;
    fn create_dir_all(&self, path: &str) -> Result;
    /// Remove a directory and everything in it. Fine if it does not exist.
    fn remove_all(&self, path: &str) -> Result;
}

/// Files on the machine's real disk.
#[derive(Debug)]
pub struct RealFiles;

impl LocalFiles for RealFiles {
    fn read(&self, path: &str) -> Vec<u8> {
        fs::read(path).unwrap_or_default()
    }
    fn try_read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Failure::new(
                FailureKind::DiskRefused,
                format!("reading {path}: {e}"),
            )),
        }
    }
    fn read_range(&self, path: &str, offset: usize, len: usize) -> Vec<u8> {
        self.try_read_range(path, offset, len).unwrap_or_default()
    }
    fn try_read_range(&self, path: &str, offset: usize, len: usize) -> Result<Vec<u8>> {
        use std::io::{ErrorKind, Read, Seek, SeekFrom};
        let refused = |e| Failure::new(FailureKind::DiskRefused, format!("reading {path}: {e}"));
        let mut file = match fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(refused(e)),
        };
        // Sized once from what the file holds there, so a read of a long log does not grow its buffer by doubling.
        let held = file
            .metadata()
            .map_or(0, |meta| meta.len().saturating_sub(offset as u64));
        let mut bytes = Vec::with_capacity(usize::try_from(held.min(len as u64)).unwrap_or(0));
        file.seek(SeekFrom::Start(offset as u64))
            .and_then(|_| file.take(len as u64).read_to_end(&mut bytes))
            .map_err(refused)?;
        Ok(bytes)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result {
        fs::write(path, bytes).map_err(text)
    }
    fn create_dir_all(&self, path: &str) -> Result {
        fs::create_dir_all(path).map_err(text)
    }
    fn remove_all(&self, path: &str) -> Result {
        match fs::remove_dir_all(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(text(e)),
            _ => Ok(()),
        }
    }
}

/// Where an actor's files live. `vfs` is `None` for SQLite's default disk layer.
#[derive(Clone, Debug)]
pub struct LocalDisk {
    pub vfs: Option<String>,
    pub files: Arc<dyn LocalFiles>,
}

impl LocalDisk {
    #[must_use]
    pub fn real() -> Self {
        Self {
            vfs: None,
            files: Arc::new(RealFiles),
        }
    }
}

/// What one pass of the capturer produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub file: ChangeFile,
    /// The commit this file brings the database up to. It is not a field of the file:
    /// it is `_temperd_meta.seq` in the file's pages, read here from the same read
    /// transaction that the pages come from.
    pub seq: u64,
}

/// How many pages an actor's database holds, free pages included, and the most a transaction may grow it to: what its
/// node reports of its size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    pub held: u64,
    pub cap: u64,
}

/// The connection handlers use.
pub struct Writer {
    connection: Connection,
    /// True while the writer is running something the actor's author wrote.
    guarded: Arc<AtomicBool>,
    open: bool,
    wrote: bool,
    /// The most pages a transaction may grow the database to: `Config::max_db_bytes`, or its size when it was opened
    /// if that was more.
    page_limit: u64,
    /// The database's pages, free ones included, as of the last commit that wrote, or its open.
    pages: u64,
    /// Whether a writing commit gives free pages back, on a database made with pointer maps.
    vacuum: bool,
    /// The newest committed sequence number.
    seq: u64,
    /// Frames in the log as of the last commit.
    log_frames: u64,
    /// A handler that wrote has rolled back since the last commit SQLite counted: SQLite may have reset the log for
    /// the frames it spilled, which the count then no longer says.
    log_may_be_reset: bool,
    /// What this process wrote of the tables this crate owns, which each read is held to (`crate::written`).
    written: Written,
    damage: Damage,
    /// An observer's read met what this process never wrote, since `Self::take_seen` last asked.
    seen: Cell<bool>,
}

/// The connections the capturer uses, and what it has copied so far.
pub struct Capturer {
    disk: LocalDisk,
    dir: String,
    reader: Connection,
    checkpointer: Connection,
    reading: bool,
    /// Log frames, and the sequence number, the capturer's read transaction sees.
    mark: usize,
    mark_seq: u64,
    /// Frames of this log generation already copied into change files.
    captured: usize,
    salts: Option<(u32, u32)>,
    /// What the files so far make the database. A restored database starts from the image its install wrote, and a
    /// reused local file from what its final snapshot held, which its local actors kept. A new one starts with
    /// `None`, until this connection's first snapshot.
    sums: Option<PageSums>,
    damage: Damage,
    /// The salts of the log whose committed frames `held_to` last found equal to the writer's count. The writer counts
    /// frames at a commit, so with a handler's transaction open the count is the log's only while no reset has come
    /// since: and the handler's own spill may reset it, after which every read sees the new log, not just the first
    /// (storm seed 1499).
    held_salts: Option<(u32, u32)>,
    /// How many frames of the log before this one were copied, when this one is a new log with a valid header. SQLite
    /// resets the log only once every frame is checkpointed, and the capturer lets only frames it copied be
    /// checkpointed, so a reset is SQLite's only once that count reaches the writer's last commit.
    copied_before: Option<usize>,
    /// The page of the database file the next scrub starts at (`Capturer::scrub`).
    scrub_next: u32,
}

/// How many pages of the database file each pass and each checkpoint hold to the chain's sums, round robin, so a byte
/// changed where it lay in a page no read and no rewrite reaches is found within a bounded number of passes.
pub const SCRUB_PAGES: u32 = 4;

/// One actor's database, for code on one thread.
pub struct ActorDb {
    writer: Writer,
    capturer: Capturer,
}

impl fmt::Debug for Writer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Writer")
            .field("seq", &self.seq)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Capturer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Capturer")
            .field("dir", &self.dir)
            .field("reading", &self.reading)
            .field("mark", &self.mark)
            .field("captured", &self.captured)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for ActorDb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActorDb")
            .field("writer", &self.writer)
            .field("capturer", &self.capturer)
            .finish()
    }
}

impl ActorDb {
    #[must_use]
    pub fn path(dir: &str) -> String {
        format!("{dir}/db.sqlite")
    }
    /// Replace whatever is on disk with the database these files describe, or with
    /// an empty one when there are none. Local files are never read.
    pub fn install(
        disk: &LocalDisk,
        dir: &str,
        files: &[ChangeFile],
        config: &Config,
    ) -> Result<Self> {
        Self::install_with_vacuum(disk, dir, files, config, Vacuum::Off)
    }
    /// Install with explicit space reclamation. Only a new database gets
    /// pointer maps. A restored image keeps its layout and checksum.
    pub fn install_with_vacuum(
        disk: &LocalDisk,
        dir: &str,
        files: &[ChangeFile],
        config: &Config,
        vacuum: Vacuum,
    ) -> Result<Self> {
        disk.files.remove_all(dir)?;
        disk.files.create_dir_all(dir)?;
        let mut installed = None;
        if !files.is_empty() {
            let image = rebuild(files)?;
            disk.files.write(&Self::path(dir), &image)?;
            installed = Some(image);
        }
        let mut db = Self::open(disk, dir, config, vacuum, files.is_empty())?;
        // What the files make the database is what every later page is held to, from the first snapshot on.
        if let Some(image) = installed {
            let (db_pages, pages) = image_pages(&image);
            let mut sums = PageSums::default();
            sums.apply(db_pages, &pages);
            db.capturer.sums = Some(sums);
        }
        let check: String = db
            .writer
            .connection
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .map_err(|e| db.writer.damage.of_sqlite(e))?;
        if check != "ok" {
            return Err(format!("restored database failed its check: {check}").into());
        }
        Ok(db)
    }
    /// Open what is on disk. Everything in it was already captured by the final
    /// snapshot that made it eligible for reuse, whose pages `kept` holds: the first
    /// snapshot holds the file to them, so a byte changed while it lay is found there.
    pub fn reopen(
        disk: &LocalDisk,
        dir: &str,
        config: &Config,
        kept: Option<PageSums>,
    ) -> Result<Self> {
        Self::reopen_with_vacuum(disk, dir, config, kept, Vacuum::Off)
    }
    /// Reuse an existing file without changing its auto-vacuum mode.
    pub fn reopen_with_vacuum(
        disk: &LocalDisk,
        dir: &str,
        config: &Config,
        kept: Option<PageSums>,
        vacuum: Vacuum,
    ) -> Result<Self> {
        disk.files.create_dir_all(dir)?;
        let mut db = Self::open(disk, dir, config, vacuum, false)?;
        let wal = db.capturer.read_wal()?;
        db.capturer.salts = wal.salts;
        db.capturer.captured = wal.committed();
        db.capturer.sums = kept;
        Ok(db)
    }
    fn open(
        disk: &LocalDisk,
        dir: &str,
        config: &Config,
        vacuum: Vacuum,
        fresh: bool,
    ) -> Result<Self> {
        let path = Self::path(dir);
        // A database whose files SQLite reads as corrupt fails its open as damage, as a read of it would.
        let damage = Damage::default();
        let failed = |error| damage.of_sqlite(error);
        let writer = connect(disk, &path, config, &damage)?;
        writer
            .pragma_update(None, "page_size", PAGE_SIZE as i64)
            .map_err(failed)?;
        if fresh && vacuum == Vacuum::Incremental {
            writer
                .pragma_update(None, "auto_vacuum", "INCREMENTAL")
                .map_err(failed)?;
        }
        let vacuum = vacuum == Vacuum::Incremental
            && writer
                .pragma_query_value(None, "auto_vacuum", |r| r.get::<_, u32>(0))
                .map_err(failed)?
                == 2;
        {
            // SQLite returns the mode before it commits the switch. Step to DONE
            // so a late write or sync error cannot leave us in rollback mode.
            let mut switch = writer.prepare("PRAGMA journal_mode=WAL").map_err(failed)?;
            let mut rows = switch.query([]).map_err(failed)?;
            let mode: String = rows
                .next()
                .map_err(failed)?
                .ok_or("no journal mode")?
                .get(0)
                .map_err(failed)?;
            if rows.next().map_err(failed)?.is_some() || mode != "wal" {
                return Err(format!("could not enter WAL mode: {mode}").into());
            }
        }
        // So does one whose schema is not temperd's own, before `SCHEMA` makes any table it lacks.
        if let Some(what) = foreign_schema(&writer).map_err(failed)? {
            return Err(damage.found(what));
        }
        writer.execute_batch(SCHEMA).map_err(failed)?;
        let seq = writer
            .query_row("SELECT seq FROM _temperd_meta", [], |r| r.get::<_, i64>(0))
            .map_err(failed)? as u64;
        let pages = page_count(&writer).map_err(failed)?;
        let page_limit = pages_in(config.max_db_bytes).max(pages);
        let guarded = Arc::new(AtomicBool::new(false));
        let flag = guarded.clone();
        writer.authorizer(Some(move |context: rusqlite::hooks::AuthContext<'_>| {
            if flag.load(Ordering::Relaxed) {
                permitted(context.action)
            } else {
                Authorization::Allow
            }
        }));
        let log = format!("{path}-wal");
        let log_frames = Wal::parse(&Wal::counted_bytes(|at, len| {
            disk.files.try_read_range(&log, at, len)
        })?)
        .committed() as u64;
        writer.wal_hook(Some(note_log_frames));
        let written = Written::read(&writer, timer_query(&writer).map_err(failed)?, &damage)?;
        Ok(Self {
            capturer: Capturer {
                reader: connect(disk, &path, config, &damage)?,
                checkpointer: connect(disk, &path, config, &damage)?,
                disk: disk.clone(),
                dir: dir.to_owned(),
                reading: false,
                mark: 0,
                mark_seq: seq,
                captured: 0,
                salts: None,
                sums: None,
                damage: damage.clone(),
                held_salts: None,
                copied_before: None,
                scrub_next: 1,
            },
            writer: Writer {
                connection: writer,
                guarded,
                open: false,
                wrote: false,
                page_limit,
                pages,
                vacuum,
                seq,
                log_frames,
                log_may_be_reset: false,
                written,
                damage,
                seen: Cell::new(false),
            },
        })
    }
    /// The two halves, for a caller that gives each its own lock.
    #[must_use]
    pub fn split(self) -> (Writer, Capturer) {
        (self.writer, self.capturer)
    }
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.writer.seq()
    }
    pub fn begin(&mut self) -> Result {
        self.writer.begin()
    }
    #[must_use]
    pub const fn in_handler(&self) -> bool {
        self.writer.in_handler()
    }
    pub fn txn(&mut self) -> Result<Txn<'_>> {
        self.writer.txn()
    }
    pub fn commit(&mut self) -> Result<u64> {
        self.writer.commit()
    }
    pub fn rollback(&mut self) -> Result {
        self.writer.rollback()
    }
    pub fn release(&mut self) -> Result {
        self.capturer.release()
    }
    pub fn acquire(&mut self) -> Result {
        self.capturer.acquire()?;
        self.capturer.held_to(
            self.writer.seq(),
            (self.writer.log_frames(), self.writer.log_may_be_reset()),
            self.writer.in_handler(),
        )
    }
    pub fn pass(
        &mut self,
        txid: u64,
        snapshot: bool,
        timestamp_ms: u64,
    ) -> Result<Option<Capture>> {
        self.capturer.pass(txid, snapshot, timestamp_ms)
    }
    pub fn checkpoint(&mut self) -> Result<bool> {
        self.capturer.checkpoint()
    }
    #[must_use]
    pub const fn log_pages(&self) -> usize {
        self.capturer.log_pages()
    }
    #[must_use]
    pub const fn reading(&self) -> bool {
        self.capturer.reading()
    }
    #[must_use]
    pub const fn read_seq(&self) -> u64 {
        self.capturer.read_seq()
    }
    #[must_use]
    pub fn wal_path(&self) -> String {
        self.capturer.wal_path()
    }
}

impl Writer {
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.seq
    }
    /// Frames in the log as of the last commit. A reset shows up here as a smaller number.
    #[must_use]
    pub const fn log_frames(&self) -> u64 {
        self.log_frames
    }
    /// The database's pages as of the last commit that wrote, and the most a transaction may grow it to.
    #[must_use]
    pub const fn pages(&self) -> Pages {
        Pages {
            held: self.pages,
            cap: self.page_limit,
        }
    }
    /// A handler that wrote has rolled back since the last commit SQLite counted, so the log may have been reset.
    #[must_use]
    pub const fn log_may_be_reset(&self) -> bool {
        self.log_may_be_reset
    }

    // ---- Handlers. One transaction per handler. ----

    pub fn begin(&mut self) -> Result {
        if self.open {
            return Err("a handler is already running".into());
        }
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| self.failed(e))?;
        self.open = true;
        self.wrote = false;
        self.written.drop_staged();
        Ok(())
    }
    /// What a call to SQLite failed with. One that says the database is corrupt is damage (`crate::written`).
    fn failed(&self, error: rusqlite::Error) -> Failure {
        self.damage.of_sqlite(error)
    }
    /// A read held to what this process wrote: one that differs is damage, and so is any read of a damaged database.
    fn held(&self, read: impl FnOnce(&Written) -> std::result::Result<(), String>) -> Result {
        self.damage.refused()?;
        read(&self.written).map_err(|what| self.damage.found(what))
    }
    #[must_use]
    pub const fn in_handler(&self) -> bool {
        self.open
    }
    /// This database has read back what this process never wrote to it (`crate::written`).
    #[must_use]
    pub fn damaged(&self) -> bool {
        self.damage.is_found()
    }
    /// Whether these rows, which an observer read from the database's committed files outside every connection
    /// (decision 217), each by its key and its value's sum (`crate::written::sum`), are what this process committed
    /// under `prefix`: a failure where they are not, which marks nothing (`crate::written`).
    pub fn holds_committed(&self, prefix: &[u8], rows: &[(&[u8], u64)]) -> Result {
        self.written
            .check_committed(prefix, rows)
            .map_err(|what| self.damage.seen(&what))
    }
    /// Whether an observer's read met what this process never wrote since this was last asked, which marks nothing.
    pub fn take_seen(&self) -> bool {
        self.seen.replace(false)
    }
    pub fn txn(&mut self) -> Result<Txn<'_>> {
        if !self.open {
            return Err("no handler is running".into());
        }
        self.still_open()?;
        Ok(Txn {
            db: self,
            read_only: false,
            observing: false,
            unheld: false,
        })
    }
    /// What this connection has cached goes, so that its next read is of the disk. Nothing but what a read would
    /// put back is lost, and a transaction it is in the middle of keeps the pages it needs.
    pub fn forget_cached_pages(&mut self) -> Result {
        self.connection
            .execute_batch("PRAGMA shrink_memory")
            .map_err(text)
    }
    /// Reads with no transaction and no write lock. Anything that would change state
    /// returns an error. An activation hook uses this: it runs on every rebuild, and a
    /// rebuild must leave state as it was.
    pub const fn reader(&mut self) -> Txn<'_> {
        Txn {
            db: self,
            read_only: true,
            observing: false,
            unheld: false,
        }
    }
    /// Reads as [`Self::reader`]'s, for an observer of the node rather than the node itself: one that meets what this
    /// process never wrote fails, and marks nothing (`crate::written`).
    pub const fn observer(&mut self) -> Txn<'_> {
        Txn {
            db: self,
            read_only: true,
            observing: true,
            unheld: false,
        }
    }
    /// Reads as an observer's, but held to nothing: what the database holds, as a reader read it before reads were held
    /// to what this process wrote. For an observer that judges the files themselves, a row this process never wrote
    /// among them (the trace check, C-11).
    pub const fn unheld_observer(&mut self) -> Txn<'_> {
        Txn {
            db: self,
            read_only: true,
            observing: true,
            unheld: true,
        }
    }
    /// Save the handler's changes together and return the sequence number its reply
    /// has to wait for. A handler that wrote nothing commits nothing.
    pub fn commit(&mut self) -> Result<u64> {
        if !self.open {
            return Err("no handler is running".into());
        }
        let result = (|| {
            self.still_open()?;
            // A damaged database commits nothing: its rollback then fails, and so its activation.
            self.damage.refused()?;
            if self.wrote {
                self.connection
                    .execute("UPDATE _temperd_meta SET seq = seq + 1", [])
                    .map_err(|e| self.failed(e))?;
                if self.vacuum {
                    // The pragma yields one row per page. Step it to completion
                    // inside the writing transaction so capture sees one commit.
                    let mut stmt = self
                        .connection
                        .prepare_cached("PRAGMA incremental_vacuum(16)")
                        .map_err(|e| self.failed(e))?;
                    let mut rows = stmt.query([]).map_err(|e| self.failed(e))?;
                    while rows.next().map_err(|e| self.failed(e))?.is_some() {}
                }
                self.within_its_cap()?;
            }
            self.connection
                .execute_batch("COMMIT")
                .map_err(|e| self.failed(e))
        })();
        match result {
            Ok(()) => {
                self.open = false;
                self.written.keep();
                self.seq += self.wrote as u64;
                // Only a commit that wrote can change the count. One that can't be read keeps the last: it is told, and
                // decides nothing.
                if self.wrote {
                    self.pages = page_count(&self.connection).unwrap_or(self.pages);
                }
                if let Some(frames) = LOG_FRAMES.take() {
                    self.log_frames = frames;
                    self.log_may_be_reset = false;
                }
                Ok(self.seq)
            }
            Err(e) => {
                self.rollback()?;
                Err(e)
            }
        }
    }
    /// Roll the handler's transaction back. A damaged database rolls back and then fails, so the engine gives up
    /// its activation and the next claim restores it from the bucket.
    pub fn rollback(&mut self) -> Result {
        self.written.drop_staged();
        if self.open {
            self.log_may_be_reset |= self.wrote;
            self.open = false;
            if !self.connection.is_autocommit() {
                self.connection
                    .execute_batch("ROLLBACK")
                    .map_err(|e| self.failed(e))?;
            }
        }
        self.damage.refused()
    }
    /// SQLite rolls the whole transaction back by itself on some errors, such as a full
    /// disk, and [`Self::within_its_cap`] does so at the size cap. Anything the handler ran
    /// after that would commit on its own, outside any transaction, so every later step of
    /// the handler must fail instead.
    fn still_open(&self) -> Result {
        if self.connection.is_autocommit() {
            return Err("this handler's transaction was rolled back".into());
        }
        Ok(())
    }
    /// Called after each statement that writes. A transaction that has grown the database past its cap is rolled back
    /// here and now, and nothing else is. `PRAGMA page_count` counts the pages this transaction added, and free pages
    /// too, so a database exactly at its cap may still be written on the pages it frees.
    fn within_its_cap(&self) -> Result {
        let pages = page_count(&self.connection).map_err(|e| self.failed(e))?;
        if pages <= self.page_limit {
            return Ok(());
        }
        self.connection
            .execute_batch("ROLLBACK")
            .map_err(|e| self.failed(e))?;
        Err(Failure::new(
            FailureKind::AtItsCap,
            format!(
                "this actor's database is at its cap: {pages} pages, and it may hold {}",
                self.page_limit
            ),
        ))
    }
}

impl Capturer {
    /// End the read transaction. SQLite may now reset the log, but only if every
    /// frame has been checkpointed, which the capturer allows only for frames it copied.
    pub fn release(&mut self) -> Result {
        if self.reading {
            self.reading = false;
            self.reader
                .execute_batch("COMMIT")
                .map_err(|e| self.damage.of_sqlite(e))?;
        }
        Ok(())
    }
    /// Start a read transaction and note what it can see. In production no commit
    /// may land during this call: hold the same lock handlers take.
    pub fn acquire(&mut self) -> Result {
        let log = self.begin_read()?;
        self.note_log(&log);
        Ok(())
    }
    /// The part of `acquire` no commit may land during: start the read transaction and read
    /// the log as it stands. Parsing what was read takes time in proportion to the log, so it
    /// happens in `note_log`, after the lock handlers take is free again.
    pub fn begin_read(&mut self) -> Result<Vec<u8>> {
        self.damage.refused()?;
        if self.reading {
            return Err("the capturer is already reading".into());
        }
        self.reader
            .execute_batch("BEGIN")
            .map_err(|e| self.damage.of_sqlite(e))?;
        self.reading = true;
        let pinned = self
            .reader
            .query_row("SELECT seq FROM _temperd_meta", [], |r| r.get::<_, i64>(0))
            .map_err(|e| self.damage.of_sqlite(e))
            .and_then(|seq| self.log_bytes().map(|log| (seq, log)));
        match pinned {
            Ok((seq, log)) => {
                self.mark_seq = seq as u64;
                Ok(log)
            }
            Err(error) => {
                self.release()?;
                Err(error)
            }
        }
    }
    /// What `acquire` saw, held to what the writer, under the same lock, knows it committed: the commit number in the
    /// database, and, with no handler's transaction open, the log's committed frames, which SQLite counted at the last
    /// commit. A log or a commit number that reads otherwise was changed where it lay. A handler that wrote and then
    /// rolled back may have had SQLite reset the log for the frames it spilled (`may_be_reset`): a new log with a valid
    /// header and no frame committed is then the reset's only when the log before it was copied up to the writer's
    /// last commit (storm seed 115); a log that lost frames nothing copied was changed where it lay.
    pub fn held_to(
        &mut self,
        seq: u64,
        (log_frames, may_be_reset): (u64, bool),
        in_handler: bool,
    ) -> Result {
        if self.mark_seq != seq {
            return Err(self.damage.found(format!(
                "the database's commit number reads as {}, and its writer committed {seq}",
                self.mark_seq
            )));
        }
        // A handler's transaction can spill frames past the last commit, which no count of committed frames sees, and
        // SQLite may reset the log for them: so with one open the count is held only on the log it was last found
        // equal on (same salts), where commits since only added frames the count saw. A reset, by a commit or a
        // spill, gives the log new salts; the next read with no handler open holds the count to it again.
        let reset = may_be_reset
            && self.mark == 0
            && self
                .copied_before
                .is_some_and(|copied| copied as u64 >= log_frames);
        let held = !in_handler || (self.salts.is_some() && self.salts == self.held_salts);
        if held && self.mark as u64 != log_frames && !reset {
            return Err(self.damage.found(format!(
                "the log reads as {} committed frames, and SQLite wrote {log_frames}",
                self.mark
            )));
        }
        if held && self.mark as u64 == log_frames {
            self.held_salts = self.salts;
        }
        Ok(())
    }
    /// Note what the read transaction can see, from the log `begin_read` returned.
    pub fn note_log(&mut self, log: &[u8]) {
        let wal = Wal::parse(log);
        if wal.salts != self.salts {
            self.copied_before = wal.salts.is_some().then_some(self.captured);
            self.captured = 0;
        }
        self.salts = wal.salts;
        self.mark = wal.committed();
    }
    /// One pass: a file holding what changed since the previous pass. None when
    /// nothing did and no snapshot was asked for, which uses up no TXID.
    ///
    /// `timestamp_ms` goes into the file, and must come from the caller's clock sample.
    pub fn pass(
        &mut self,
        txid: u64,
        snapshot: bool,
        timestamp_ms: u64,
    ) -> Result<Option<Capture>> {
        if !self.reading {
            return Err("a pass needs a read transaction".into());
        }
        if txid == 1 && !snapshot {
            return Err("in LTX a file starting at TXID 1 is a snapshot".into());
        }
        self.damage.refused()?;
        let bytes = self.log_bytes()?;
        let wal = Wal::parse(&bytes);
        // With frames still to copy, the read transaction holds the log: SQLite resets it under no frame it can see.
        // So a log that now parses to fewer committed frames, or under other salts, than it did as the read began was
        // changed where it lay, and nothing after the change is copied. (A read that began on a log copied whole holds
        // nothing back, and a commit may reset the log under it; it has nothing to copy.)
        if self.captured < self.mark && (wal.salts != self.salts || wal.committed() < self.mark) {
            return Err(self.damage.found(format!(
                "the log parses to {} committed frames, and the read began on {}",
                wal.committed(),
                self.mark
            )));
        }
        self.scrub(&wal)?;
        let end = self.mark.min(wal.frames.len());
        let frames = wal.frames.get(self.captured..end).unwrap_or(&[]);
        if frames.is_empty() && !snapshot {
            return Ok(None);
        }
        let before = self.sums.as_ref().map_or(0, PageSums::pages);
        let mut smallest = before;
        let mut pages = BTreeMap::new();
        for f in frames {
            let page = bytes[f.data_at..f.data_at + PAGE_SIZE].to_vec();
            pages.insert(f.page, page);
            if f.commit_size != 0 {
                // Every commit truncates the logical image, even when a later
                // commit in this same pass grows it back.
                smallest = smallest.min(f.commit_size);
                if pages
                    .last_key_value()
                    .is_some_and(|(&n, _)| n > f.commit_size)
                {
                    pages.split_off(&(f.commit_size + 1));
                }
            }
        }
        if let Some(last) = frames.last() {
            // LTX applies a single final resize. Explicitly clear any regrown
            // holes it would otherwise inherit from the pre-shrink baseline.
            for n in smallest..before.min(last.commit_size) {
                if n + 1 != crate::ltx::LOCK_PAGE {
                    pages.entry(n + 1).or_insert_with(|| vec![0; PAGE_SIZE]);
                }
            }
        }
        let file = if snapshot {
            let (db_pages, whole) = self.snapshot_pages()?;
            let mut sums = PageSums::default();
            sums.apply(db_pages, &whole);
            // A snapshot is the one place the files so far meet the database itself. A page that differs was changed
            // where it lay: page by page, so two changes can't cancel in the rolling checksum.
            if let Some(chain) = &mut self.sums {
                chain.apply(db_pages, &pages);
                if *chain != sums {
                    return Err(self.damage.found(format!(
                        "the files through TXID {} do not add up to the database",
                        txid - 1
                    )));
                }
            }
            let post_apply = sums.rolling();
            self.sums = Some(sums);
            ChangeFile {
                min_txid: 1,
                txid,
                timestamp_ms,
                db_pages,
                pre_apply: 0,
                post_apply,
                pages: whole,
            }
        } else {
            let db_pages = wal.frames[..end]
                .iter()
                .rev()
                .map(|f| f.commit_size)
                .find(|&s| s != 0)
                .ok_or("a change file with no database size")?;
            self.rewritten_from_the_file(&wal, frames)?;
            let sums = self
                .sums
                .as_mut()
                .ok_or("a change file with no snapshot before it")?;
            let pre_apply = sums.rolling();
            sums.apply(db_pages, &pages);
            ChangeFile {
                min_txid: txid,
                txid,
                timestamp_ms,
                db_pages,
                pre_apply,
                post_apply: sums.rolling(),
                pages,
            }
        };
        self.captured = self.mark;
        Ok(Some(Capture {
            file,
            seq: self.mark_seq,
        }))
    }
    /// Copy pages into the database file. Only ever pages the capturer has copied:
    /// SQLite stops at the oldest reader, and the capturer is that reader.
    /// Returns whether a checkpoint ran.
    ///
    /// A reader that started on a fully copied log reads the database file and holds
    /// nothing back, and the next commit resets the log under it. A checkpoint would
    /// then copy frames the capturer has not seen, and the commit after that could
    /// overwrite them. So a reset since `acquire` also refuses.
    pub fn checkpoint(&mut self) -> Result<bool> {
        self.damage.refused()?;
        if !self.reading || self.captured < self.mark {
            return Ok(false);
        }
        let wal = self.read_wal()?;
        if wal.salts != self.salts {
            return Ok(false);
        }
        // SQLite copies frames into the database file without checking them: none changed where it lay may go.
        if wal.committed() < self.mark {
            return Err(self.damage.found(format!(
                "the log parses to {} committed frames, and the read began on {}",
                wal.committed(),
                self.mark
            )));
        }
        self.scrub(&wal)?;
        self.checkpointer
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))
            .map_err(|e| self.damage.of_sqlite(e))?;
        Ok(true)
    }
    /// Clear the way for the next commit to start the log over. No commit may land during
    /// this call, and the caller has seen that no handler is running.
    ///
    /// SQLite restarts the log at the next commit only when every frame is checkpointed
    /// and no reader holds a frame back. The first read here lets the checkpoint reach the
    /// end of the log, and the second reads the database file and so holds nothing back.
    /// Returns false, having changed nothing that matters, when there are commits the
    /// capturer has not copied yet, since a reset would lose them.
    pub fn compact(&mut self, seq: u64, log_frames: (u64, bool)) -> Result<bool> {
        self.release()?;
        self.acquire()?;
        // No handler runs (the caller has seen), so the log holds exactly what SQLite counted at the last commit.
        self.held_to(seq, log_frames, false)?;
        if !self.checkpoint()? {
            return Ok(false);
        }
        self.release()?;
        self.acquire()?;
        Ok(true)
    }
    /// Pages the capturer's read transaction sees in the log.
    #[must_use]
    pub const fn log_pages(&self) -> usize {
        self.mark
    }
    /// What the files so far make the database, if a snapshot or an install began them.
    #[must_use]
    pub const fn pages(&self) -> Option<&PageSums> {
        self.sums.as_ref()
    }
    #[must_use]
    pub const fn reading(&self) -> bool {
        self.reading
    }
    /// The commit the capturer's read transaction sees.
    #[must_use]
    pub const fn read_seq(&self) -> u64 {
        self.mark_seq
    }

    /// The log's file, for tests and the capturer.
    #[must_use]
    pub fn wal_path(&self) -> String {
        format!("{}-wal", ActorDb::path(&self.dir))
    }
    /// sqlite3_serialize can zero a page whose read failed. Back up the pinned
    /// read transaction first: SQLite's backup step propagates pager errors.
    /// The copy goes as soon as its bytes are out, before they are split into pages, so a snapshot holds the database
    /// twice at most, as it did before the backup. SQLite's `memdb` would share its bytes, but a commit there rewrites
    /// the header's change counter, and a file's first page would no longer be the database's.
    fn snapshot_pages(&self) -> Result<(u32, BTreeMap<u32, Vec<u8>>)> {
        use rusqlite::backup::{Backup, StepResult};
        use rusqlite::serialize::Data;
        let failed = |e| self.damage.of_sqlite(e);
        let cookie: i32 = self
            .reader
            .pragma_query_value(None, "schema_version", |r| r.get(0))
            .map_err(failed)?;
        let mut copy = Connection::open_in_memory().map_err(failed)?;
        {
            let backup = Backup::new(&self.reader, &mut copy).map_err(failed)?;
            if !matches!(backup.step(-1).map_err(failed)?, StepResult::Done) {
                return Err("SQLite snapshot backup did not finish".into());
            }
        }
        // Backup increments the destination schema cookie to invalidate cached
        // statements. LTX needs the source bytes, including this header field.
        let image = match copy.serialize(MAIN_DB).map_err(failed)? {
            Data::Owned(image) => Data::Owned(image),
            Data::Shared(_) => return Err("SQLite lent the snapshot's bytes".into()),
        };
        drop(copy);
        let (db_pages, mut pages) = image_pages(&image);
        pages
            .get_mut(&1)
            .and_then(|first| first.get_mut(40..44))
            .ok_or("short SQLite backup")?
            .copy_from_slice(&cookie.to_be_bytes());
        Ok((db_pages, pages))
    }
    /// The log's bytes as far as its frames count (`Wal::counted_bytes`), not a file's tail of earlier generations. A
    /// read the disk refused fails, since read as no log it would say every frame had been copied.
    fn log_bytes(&self) -> Result<Vec<u8>> {
        let path = self.wal_path();
        Wal::counted_bytes(|at, len| self.disk.files.try_read_range(&path, at, len))
    }
    fn read_wal(&self) -> Result<Wal> {
        Ok(Wal::parse(&self.log_bytes()?))
    }
    /// The next `SCRUB_PAGES` pages of the database file, from where the last scrub stopped, held to what the files so
    /// far say each holds, as `rewritten_from_the_file` holds a page a commit rewrites: a byte changed where it lay in a
    /// page that no read and no rewrite reaches is found here, not only at the next snapshot. A page whose newest
    /// version is in a frame of the log already copied is the log's, which a checkpoint may or may not have copied into
    /// the file yet, and is passed over; one past the file's end is in the log alone. Nothing here is read before the
    /// files so far say what the database holds (`sums`).
    fn scrub(&mut self, wal: &Wal) -> Result {
        let Some(sums) = &self.sums else {
            return Ok(());
        };
        let pages = sums.pages();
        if pages == 0 {
            return Ok(());
        }
        let first = if self.scrub_next == 0 || self.scrub_next > pages {
            1
        } else {
            self.scrub_next
        };
        let count = SCRUB_PAGES.min(pages - first + 1);
        let in_the_log: BTreeSet<u32> = wal.frames[..self.captured.min(wal.frames.len())]
            .iter()
            .map(|f| f.page)
            .collect();
        let at = (first as usize - 1).saturating_mul(PAGE_SIZE);
        let bytes =
            self.disk
                .files
                .read_range(&ActorDb::path(&self.dir), at, count as usize * PAGE_SIZE);
        // A torn read's last part page is no page: it is left for the next scrub, as `reached` says below.
        let (whole, _torn) = bytes.as_chunks::<PAGE_SIZE>();
        for (number, page) in (first..first + count).zip(whole) {
            if !in_the_log.contains(&number) && sums.holds(number, page) == Some(false) {
                return Err(self.damage.found(format!(
                    "page {number} of the database file does not hold what the files so far say"
                )));
            }
        }
        // The pages this read reached are checked: the next scrub starts past them, or over from the first page when it
        // reached none (the file ends before them, so they are in the log alone, or the read was torn).
        let reached = u32::try_from(bytes.len() / PAGE_SIZE)
            .unwrap_or(count)
            .min(count);
        self.scrub_next = if reached == 0 { 1 } else { first + reached };
        Ok(())
    }
    /// Each page these frames write whose newest version before them is the database file's, held to what the files
    /// so far say it holds. SQLite read it from the file to write it again whole, so a byte changed where it lay
    /// would leave in this file as though committed.
    fn rewritten_from_the_file(&self, wal: &Wal, frames: &[crate::wal::Frame]) -> Result {
        let Some(sums) = &self.sums else {
            return Ok(());
        };
        let mut in_the_log: BTreeSet<u32> = wal.frames[..self.captured.min(wal.frames.len())]
            .iter()
            .map(|f| f.page)
            .collect();
        let path = ActorDb::path(&self.dir);
        for f in frames {
            if !in_the_log.insert(f.page) {
                continue;
            }
            let at = (f.page as usize)
                .saturating_sub(1)
                .saturating_mul(PAGE_SIZE);
            let page = self.disk.files.read_range(&path, at, PAGE_SIZE);
            if page.len() == PAGE_SIZE && sums.holds(f.page, &page) == Some(false) {
                return Err(self.damage.found(format!(
                    "page {} of the database file does not hold what the files so far say",
                    f.page
                )));
            }
        }
        Ok(())
    }
}

/// Read a stored database image without touching any disk.
pub fn open_image(mut image: Vec<u8>) -> Result<Connection> {
    // The header marks the image as WAL mode. An in-memory database has no log.
    if image.len() < 100 {
        return Err("database image too short".into());
    }
    image[18] = 1;
    image[19] = 1;
    let mut c = Connection::open_in_memory().map_err(text)?;
    let size = image.len();
    c.deserialize_read_exact(MAIN_DB, image.as_slice(), size, true)
        .map_err(text)?;
    let check: String = c
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(text)?;
    if check != "ok" {
        return Err(format!("stored database failed its check: {check}").into());
    }
    Ok(c)
}

/// A timer that ran out of retries, as the runtime recorded it under [`GAVE_UP_PREFIX`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveUp {
    pub timer: String,
    /// How many runs of the timer failed.
    pub attempts: u32,
    /// The commit that recorded it, so a reader can tell whether that is durable yet.
    pub seq: u64,
}

impl GiveUp {
    /// Read one row under [`GAVE_UP_PREFIX`].
    #[must_use]
    pub fn parse(key: &[u8], value: &[u8]) -> Option<Self> {
        let timer = std::str::from_utf8(key.strip_prefix(GAVE_UP_PREFIX)?).ok()?;
        let (attempts, seq) = std::str::from_utf8(value).ok()?.split_once(' ')?;
        Some(Self {
            timer: timer.to_owned(),
            attempts: attempts.parse().ok()?,
            seq: seq.parse().ok()?,
        })
    }
}

/// One page of a list: its rows, and how many rows the read went through to give them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub rows: Vec<(Vec<u8>, Vec<u8>)>,
    pub rows_read: u64,
}

/// One timer, as its row holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimerRow {
    pub name: String,
    pub deadline_ms: u64,
    pub payload: Vec<u8>,
    pub retries_left: u32,
    /// How many times this timer has failed so far.
    pub attempt: u32,
    /// Numbers one setting of this name, so a handler that sets its own name keeps the new row.
    pub generation: u64,
    /// It has spent its retries, and the actor has not yet been told.
    pub gave_up: bool,
}

const TIMER_COLUMNS: &str =
    "name, deadline_ms, payload, retries_left, attempt, generation, gave_up";
/// What a give-up's record is kept under, in the actor's own rows: this, and the timer's name. Its value
/// is how many runs failed and the commit that recorded it, which [`GiveUp::parse`] reads.
pub const GAVE_UP_PREFIX: &[u8] = b"gave-up/";

fn gave_up_key(name: &str) -> Vec<u8> {
    [GAVE_UP_PREFIX, name.as_bytes()].concat()
}

fn timer_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TimerRow> {
    Ok(TimerRow {
        name: r.get(0)?,
        deadline_ms: r.get::<_, i64>(1)? as u64,
        payload: r.get(2)?,
        retries_left: r.get::<_, i64>(3)? as u32,
        attempt: r.get::<_, i64>(4)? as u32,
        generation: r.get::<_, i64>(5)? as u64,
        gave_up: r.get::<_, i64>(6)? != 0,
    })
}

fn timer_rows(c: &Connection) -> Result<Vec<TimerRow>> {
    timer_query(c).map_err(text)
}

fn timer_query(c: &Connection) -> rusqlite::Result<Vec<TimerRow>> {
    let mut query = c.prepare(&format!(
        "SELECT {TIMER_COLUMNS} FROM _temperd_timers ORDER BY deadline_ms, name"
    ))?;
    let rows = query.query_map([], timer_row)?;
    rows.collect()
}

/// Every timer in a stored database image, in firing order, and the current entry.
pub fn image_timers(c: &Connection) -> Result<(Vec<TimerRow>, Option<String>)> {
    let current = c
        .query_row("SELECT current FROM _temperd_wake", [], |r| r.get(0))
        .map_err(text)?;
    Ok((timer_rows(c)?, current))
}

/// Every key-value pair under a prefix in a stored database image.
pub fn image_kv(c: &Connection, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    kv_list(c, prefix)
}

fn kv_list(c: &Connection, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    kv_rows(c, prefix).map_err(text)
}

fn kv_rows(c: &Connection, prefix: &[u8]) -> rusqlite::Result<Vec<(Vec<u8>, Vec<u8>)>> {
    let mut query = c.prepare("SELECT key, value FROM _temperd_kv WHERE key >= ?1 ORDER BY key")?;
    let rows = query.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut out = vec![];
    for row in rows {
        let (key, value): (Vec<u8>, Vec<u8>) = row?;
        if !key.starts_with(prefix) {
            break;
        }
        out.push((key, value));
    }
    Ok(out)
}

fn connect(disk: &LocalDisk, path: &str, config: &Config, damage: &Damage) -> Result<Connection> {
    let failed = |error| damage.of_sqlite(error);
    let c = match &disk.vfs {
        Some(vfs) => Connection::open_with_flags_and_vfs(path, OpenFlags::default(), vfs.as_str()),
        None => Connection::open(path),
    }
    .map_err(failed)?;
    // Handlers and the capturer take turns. A lock conflict is a bug, not a wait.
    c.busy_timeout(Duration::ZERO).map_err(failed)?;
    c.pragma_update(None, "synchronous", "NORMAL")
        .map_err(failed)?;
    c.pragma_update(None, "wal_autocheckpoint", 0)
        .map_err(failed)?;
    // 256 KiB, as the execution layer's capacity numbers assume.
    c.pragma_update(None, "cache_size", -256).map_err(failed)?;
    // The cap itself is `Writer::within_its_cap`'s to hold.
    let limit = pages_in(config.sqlite_max_db_bytes.max(config.max_db_bytes)) as i64;
    c.query_row(&format!("PRAGMA max_page_count={limit}"), [], |_| Ok(()))
        .map_err(failed)?;
    Ok(c)
}

const fn pages_in(bytes: u64) -> u64 {
    let pages = bytes / PAGE_SIZE as u64;
    if pages == 0 { 1 } else { pages }
}

/// The database's size in pages, with those the open transaction added. It runs after every write, so its statement
/// is kept prepared.
fn page_count(c: &Connection) -> rusqlite::Result<u64> {
    c.prepare_cached("PRAGMA page_count")?
        .query_row([], |r| r.get::<_, i64>(0))
        .map(|pages| pages as u64)
}

/// What an actor's own SQL may do.
fn permitted(action: AuthAction<'_>) -> Authorization {
    let reserved = |table: &str| table.to_ascii_lowercase().starts_with(RESERVED);
    let allowed = match action {
        AuthAction::Attach { .. } | AuthAction::Detach { .. } | AuthAction::Transaction { .. } => {
            false
        }
        AuthAction::Pragma { pragma_name, .. } => {
            !FORBIDDEN_PRAGMAS.contains(&pragma_name.to_ascii_lowercase().as_str())
        }
        AuthAction::Function { function_name } => {
            !function_name.eq_ignore_ascii_case("load_extension")
        }
        AuthAction::Read { table_name, .. }
        | AuthAction::Update { table_name, .. }
        | AuthAction::Insert { table_name }
        | AuthAction::Delete { table_name }
        | AuthAction::CreateTable { table_name }
        | AuthAction::DropTable { table_name }
        | AuthAction::CreateTempTable { table_name }
        | AuthAction::DropTempTable { table_name }
        | AuthAction::CreateIndex { table_name, .. }
        | AuthAction::DropIndex { table_name, .. }
        | AuthAction::CreateTrigger { table_name, .. }
        | AuthAction::DropTrigger { table_name, .. }
        | AuthAction::AlterTable { table_name, .. } => !reserved(table_name),
        _ => true,
    };
    if allowed {
        Authorization::Allow
    } else {
        Authorization::Deny
    }
}

/// What a handler sees: the key-value store and the actor's own SQL, in one transaction.
#[derive(Debug)]
pub struct Txn<'a> {
    db: &'a mut Writer,
    read_only: bool,
    /// An observer's read, the harness's: it fails on what this process never wrote, as any read does, but leaves the
    /// database as it was, so what finds damage is production's own reads alone. It reads a database those reads found
    /// damaged too, each read held to what this process wrote, so what it judges is what was written.
    observing: bool,
    /// An observer's read held to nothing (`Writer::unheld_observer`).
    unheld: bool,
}

impl Txn<'_> {
    /// A read held to what this process wrote (`Writer::held`), an observer's marking nothing.
    fn held(&self, read: impl FnOnce(&Written) -> std::result::Result<(), String>) -> Result {
        if self.unheld {
            return Ok(());
        }
        if !self.observing {
            return self.db.held(read);
        }
        read(&self.db.written).map_err(|what| {
            self.db.seen.set(true);
            self.db.damage.seen(&what)
        })
    }
    /// What a call to SQLite failed with (`Writer::failed`), an observer's marking nothing.
    fn failed(&self, error: rusqlite::Error) -> Failure {
        if self.observing {
            if corrupt(&error) {
                self.db.seen.set(true);
            }
            return error.into();
        }
        self.db.failed(error)
    }
    /// A read may start: not on a damaged database, but an observer's reads each meet what they meet, held to what
    /// this process wrote as any read is, whatever the node's own reads found before.
    fn usable(&self) -> Result {
        if !self.observing {
            self.db.damage.refused()?;
        }
        if self.read_only {
            Ok(())
        } else {
            self.db.still_open()
        }
    }
    fn writable(&self) -> Result {
        if self.read_only {
            return Err("this context is read-only".into());
        }
        self.db.damage.refused()?;
        self.db.still_open()
    }
    pub fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.usable()?;
        let found: Option<Vec<u8>> = self
            .db
            .connection
            .query_row("SELECT value FROM _temperd_kv WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| self.failed(e))?;
        self.held(|written| written.check_get(key, found.as_deref()))?;
        Ok(found)
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute(
                "INSERT INTO _temperd_kv(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        self.db.written.put(key, value);
        Ok(())
    }
    pub fn delete(&mut self, key: &[u8]) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute("DELETE FROM _temperd_kv WHERE key = ?1", [key])
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        self.db.written.delete(key);
        Ok(())
    }
    pub fn list(&mut self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.usable()?;
        let rows = kv_rows(&self.db.connection, prefix).map_err(|e| self.failed(e))?;
        self.held(|written| written.check_list(prefix, b"", None, &rows))?;
        Ok(rows)
    }

    /// At most `limit` rows under a prefix, from `start` on. A page costs what it returns, however
    /// many rows the prefix holds, and says what it cost.
    pub fn list_page(&mut self, prefix: &[u8], start: &[u8], limit: usize) -> Result<Page> {
        self.usable()?;
        let mut page = Page::default();
        if limit == 0 {
            return Ok(page);
        }
        let mut query = self
            .db
            .connection
            .prepare_cached("SELECT key, value FROM _temperd_kv WHERE key >= ?1 ORDER BY key")
            .map_err(|e| self.failed(e))?;
        let from = start.max(prefix);
        let mut rows = query.query([from]).map_err(|e| self.failed(e))?;
        while let Some(row) = rows.next().map_err(|e| self.failed(e))? {
            page.rows_read += 1;
            let key: Vec<u8> = row.get(0).map_err(|e| self.failed(e))?;
            if !key.starts_with(prefix) {
                break;
            }
            page.rows
                .push((key, row.get(1).map_err(|e| self.failed(e))?));
            if page.rows.len() == limit {
                break;
            }
        }
        drop(rows);
        drop(query);
        self.held(|written| written.check_list(prefix, start, Some(limit), &page.rows))?;
        Ok(page)
    }

    // ---- Timers. Every write here sets the flag a commit reads, so a file carries it. ----
    // Each read is held to the record of what was written (`crate::written`), and each write kept in it.

    /// Set a timer, replacing any row of this name. It joins this handler's transaction.
    pub fn set_timer(
        &mut self,
        name: &str,
        deadline_ms: u64,
        payload: &[u8],
        retries: u32,
    ) -> Result {
        self.writable()?;
        self.db.wrote = true;
        let generation: i64 = self
            .db
            .connection
            .query_row("SELECT next_generation FROM _temperd_wake", [], |r| {
                r.get(0)
            })
            .map_err(|e| self.failed(e))?;
        self.db.damage.refused()?;
        if let Err(what) = self.db.written.take_generation(generation) {
            return Err(self.db.damage.found(what));
        }
        let c = &self.db.connection;
        c.execute(
            "UPDATE _temperd_wake SET next_generation = next_generation + 1",
            [],
        )
        .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        c.execute(
            "INSERT INTO _temperd_timers(name, deadline_ms, payload, retries_left, attempt, generation)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(name) DO UPDATE SET deadline_ms = excluded.deadline_ms,
               payload = excluded.payload, retries_left = excluded.retries_left, attempt = 0,
               generation = excluded.generation, gave_up = 0",
            params![name, deadline_ms as i64, payload, i64::from(retries), generation],
        )
        .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        self.db.written.set_timer(TimerRow {
            name: name.to_owned(),
            deadline_ms: deadline_ms as i64 as u64,
            payload: payload.to_vec(),
            retries_left: retries,
            attempt: 0,
            generation: generation as u64,
            gave_up: false,
        });
        self.forget_give_up(name)
    }
    /// Cancel a timer. Nothing happens if no row has this name.
    pub fn cancel_timer(&mut self, name: &str) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute("DELETE FROM _temperd_timers WHERE name = ?1", [name])
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        self.db.written.remove_timer(name);
        self.forget_give_up(name)
    }
    /// This setting has spent its retries. Its row stays, so that its actor still gets to run, and
    /// says so, and from here on a run of it is a run of `on_give_up`. A row the actor can read names
    /// the timer, and it stays until the actor has journaled it or set the name again. Returns whether
    /// a row changed.
    pub fn timer_give_up(
        &mut self,
        name: &str,
        generation: u64,
        attempts: u32,
        deadline_ms: u64,
    ) -> Result<bool> {
        self.writable()?;
        self.db.wrote = true;
        let changed = self
            .db
            .connection
            .execute(
                "UPDATE _temperd_timers SET gave_up = 1, deadline_ms = ?3
                 WHERE name = ?1 AND generation = ?2",
                params![name, generation as i64, deadline_ms as i64],
            )
            .map(|changed| changed > 0)
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        let written = self.db.written.timer_of(name, generation);
        if changed != written.is_some() {
            return Err(self.db.damage.found(format!(
                "a give-up of timer {name:?} at generation {generation} changed {changed} rows' worth, and this \
                 process wrote {written:?}"
            )));
        }
        if let Some(row) = written {
            self.db.written.set_timer(TimerRow {
                gave_up: true,
                deadline_ms: deadline_ms as i64 as u64,
                ..row
            });
            let seq = self.db.seq() + 1;
            self.put(&gave_up_key(name), format!("{attempts} {seq}").as_bytes())?;
        }
        Ok(changed)
    }
    /// The record of a give-up goes, since the actor's own commit holds it now.
    pub fn forget_give_up(&mut self, name: &str) -> Result {
        self.delete(&gave_up_key(name))
    }
    /// The timer to fire next: the earliest deadline at or before `now_ms`, then the first name.
    pub fn next_due_timer(&mut self, now_ms: u64) -> Result<Option<TimerRow>> {
        self.usable()?;
        let found = self
            .db
            .connection
            .query_row(
                &format!(
                    "SELECT {TIMER_COLUMNS} FROM _temperd_timers WHERE deadline_ms <= ?1
                     ORDER BY deadline_ms, name LIMIT 1"
                ),
                [now_ms as i64],
                timer_row,
            )
            .optional()
            .map_err(|e| self.failed(e))?;
        self.held(|written| written.check_next_due(now_ms, found.as_ref()))?;
        Ok(found)
    }
    /// One row, whichever setting it is.
    pub fn timer(&mut self, name: &str) -> Result<Option<TimerRow>> {
        self.usable()?;
        let found = self
            .db
            .connection
            .query_row(
                &format!("SELECT {TIMER_COLUMNS} FROM _temperd_timers WHERE name = ?1"),
                [name],
                timer_row,
            )
            .optional()
            .map_err(|e| self.failed(e))?;
        self.held(|written| written.check_timer(name, found.as_ref()))?;
        Ok(found)
    }
    /// Every timer, in firing order.
    pub fn timers(&mut self) -> Result<Vec<TimerRow>> {
        self.usable()?;
        let found = timer_rows(&self.db.connection).map_err(|e| self.db.damage.of(e, false))?;
        self.held(|written| written.check_timers(&found))?;
        Ok(found)
    }
    /// A timer's handler succeeded. Its row goes, unless the handler set the name again.
    pub fn timer_fired(&mut self, name: &str, generation: u64) -> Result {
        self.writable()?;
        self.db.wrote = true;
        let changed = self
            .db
            .connection
            .execute(
                "DELETE FROM _temperd_timers WHERE name = ?1 AND generation = ?2",
                params![name, generation as i64],
            )
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        let written = self.db.written.timer_of(name, generation);
        if (changed > 0) != written.is_some() {
            return Err(self.db.damage.found(format!(
                "a fire of timer {name:?} at generation {generation} deleted {changed} rows, and this process wrote \
                 {written:?}"
            )));
        }
        if written.is_some() {
            self.db.written.remove_timer(name);
        }
        Ok(())
    }
    /// Spend one retry and move the deadline, for this setting. Returns whether a row changed.
    pub fn timer_retry(&mut self, name: &str, generation: u64, deadline_ms: u64) -> Result<bool> {
        self.writable()?;
        self.db.wrote = true;
        let changed = self
            .db
            .connection
            .execute(
                "UPDATE _temperd_timers SET retries_left = retries_left - 1, attempt = attempt + 1,
                   deadline_ms = ?3 WHERE name = ?1 AND generation = ?2",
                params![name, generation as i64, deadline_ms as i64],
            )
            .map(|changed| changed > 0)
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        let written = self.db.written.timer_of(name, generation);
        if changed != written.is_some() {
            return Err(self.db.damage.found(format!(
                "a retry of timer {name:?} at generation {generation} changed {changed} rows' worth, and this \
                 process wrote {written:?}"
            )));
        }
        if let Some(row) = written {
            self.db.written.set_timer(TimerRow {
                retries_left: (i64::from(row.retries_left) - 1) as u32,
                attempt: (i64::from(row.attempt) + 1) as u32,
                deadline_ms: deadline_ms as i64 as u64,
                ..row
            });
        }
        Ok(changed)
    }
    /// The earliest deadline left in the table and the name of the current entry.
    pub fn timer_summary(&mut self) -> Result<(Option<u64>, Option<String>)> {
        self.usable()?;
        let c = &self.db.connection;
        let earliest: Option<i64> = c
            .query_row("SELECT MIN(deadline_ms) FROM _temperd_timers", [], |r| {
                r.get(0)
            })
            .map_err(|e| self.failed(e))?;
        let current: Option<String> = c
            .query_row("SELECT current FROM _temperd_wake", [], |r| r.get(0))
            .map_err(|e| self.failed(e))?;
        let earliest = earliest.map(|e| e as u64);
        self.held(|written| written.check_summary(earliest, current.as_deref()))?;
        Ok((earliest, current))
    }
    /// Name the entry this state relies on. The commit makes it take effect.
    pub fn set_current_entry(&mut self, current: Option<&str>) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute("UPDATE _temperd_wake SET current = ?1", [current])
            .map_err(|e| self.failed(e))?;
        self.db.within_its_cap()?;
        self.db.written.set_current(current);
        Ok(())
    }

    /// Run the actor's own statement, with `values` bound to its parameters in order, so a
    /// message's contents never become SQL. Returns the rows it produced.
    /// Rejected if it touches reserved tables, changes the journal mode, attaches a
    /// database, loads an extension, tries to end the handler's transaction, or has a
    /// different number of parameters than `values`.
    pub fn sql(&mut self, statement: &str, values: &[Value]) -> Result<Vec<Vec<Value>>> {
        self.usable()?;
        self.db.guarded.store(true, Ordering::Relaxed);
        let result = run_sql(
            &self.db.connection,
            statement,
            values,
            &mut self.db.wrote,
            self.read_only,
        );
        self.db.guarded.store(false, Ordering::Relaxed);
        if result.is_ok() && !self.read_only && self.db.wrote {
            self.db.within_its_cap()?;
        }
        result
    }
}

fn run_sql(
    c: &Connection,
    statement: &str,
    values: &[Value],
    wrote: &mut bool,
    read_only: bool,
) -> Result<Vec<Vec<Value>>> {
    let mut query = c.prepare(statement).map_err(text)?;
    if read_only && !query.readonly() {
        return Err("this context is read-only".into());
    }
    *wrote |= !query.readonly();
    let columns = query.column_count();
    let mut rows = query
        .query(rusqlite::params_from_iter(values))
        .map_err(text)?;
    let mut out = vec![];
    while let Some(row) = rows.next().map_err(text)? {
        let mut cells = vec![];
        for i in 0..columns {
            cells.push(row.get::<_, Value>(i).map_err(text)?);
        }
        out.push(cells);
    }
    Ok(out)
}
