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
    Config,
    failure::Failure,
    ltx::{ChangeFile, PAGE_SIZE, PageSums, image_pages, rebuild},
    wal::Wal,
};
use rusqlite::{
    Connection, MAIN_DB, OpenFlags, OptionalExtension,
    hooks::{AuthAction, Authorization},
    params,
    types::Value,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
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

/// The connection handlers use.
pub struct Writer {
    connection: Connection,
    /// True while the writer is running something the actor's author wrote.
    guarded: Arc<AtomicBool>,
    open: bool,
    wrote: bool,
    /// The newest committed sequence number.
    seq: u64,
    /// Frames in the log as of the last commit.
    log_frames: u64,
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
    /// What the files so far make the database. `None` until this connection's first
    /// snapshot, which every activation starts with. Nothing older is ever trusted, so
    /// a restored database and a reused local file start in the same way.
    sums: Option<PageSums>,
}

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
        disk.files.remove_all(dir)?;
        disk.files.create_dir_all(dir)?;
        if !files.is_empty() {
            let image = rebuild(files)?;
            disk.files.write(&Self::path(dir), &image)?;
        }
        let db = Self::open(disk, dir, config)?;
        let check: String = db
            .writer
            .connection
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .map_err(text)?;
        if check != "ok" {
            return Err(format!("restored database failed its check: {check}").into());
        }
        Ok(db)
    }
    /// Open what is on disk. Everything in it was already captured by the final
    /// snapshot that made it eligible for reuse.
    pub fn reopen(disk: &LocalDisk, dir: &str, config: &Config) -> Result<Self> {
        disk.files.create_dir_all(dir)?;
        let mut db = Self::open(disk, dir, config)?;
        let wal = db.capturer.read_wal();
        db.capturer.salts = wal.salts;
        db.capturer.captured = wal.committed();
        Ok(db)
    }
    fn open(disk: &LocalDisk, dir: &str, config: &Config) -> Result<Self> {
        let path = Self::path(dir);
        let writer = connect(disk, &path, config)?;
        writer
            .pragma_update(None, "page_size", PAGE_SIZE as i64)
            .map_err(text)?;
        let mode: String = writer
            .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
            .map_err(text)?;
        if mode != "wal" {
            return Err(format!("could not enter WAL mode: {mode}").into());
        }
        writer.execute_batch(SCHEMA).map_err(text)?;
        let seq = writer
            .query_row("SELECT seq FROM _temperd_meta", [], |r| r.get::<_, i64>(0))
            .map_err(text)? as u64;
        let guarded = Arc::new(AtomicBool::new(false));
        let flag = guarded.clone();
        writer.authorizer(Some(move |context: rusqlite::hooks::AuthContext<'_>| {
            if flag.load(Ordering::Relaxed) {
                permitted(context.action)
            } else {
                Authorization::Allow
            }
        }));
        let log_frames = Wal::parse(&disk.files.read(&format!("{path}-wal"))).committed() as u64;
        writer.wal_hook(Some(note_log_frames));
        Ok(Self {
            capturer: Capturer {
                reader: connect(disk, &path, config)?,
                checkpointer: connect(disk, &path, config)?,
                disk: disk.clone(),
                dir: dir.to_owned(),
                reading: false,
                mark: 0,
                mark_seq: seq,
                captured: 0,
                salts: None,
                sums: None,
            },
            writer: Writer {
                connection: writer,
                guarded,
                open: false,
                wrote: false,
                seq,
                log_frames,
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
        self.capturer.acquire()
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

    // ---- Handlers. One transaction per handler. ----

    pub fn begin(&mut self) -> Result {
        if self.open {
            return Err("a handler is already running".into());
        }
        run(&self.connection, "BEGIN IMMEDIATE", []).map_err(text)?;
        self.open = true;
        self.wrote = false;
        Ok(())
    }
    #[must_use]
    pub const fn in_handler(&self) -> bool {
        self.open
    }
    pub fn txn(&mut self) -> Result<Txn<'_>> {
        if !self.open {
            return Err("no handler is running".into());
        }
        self.still_open()?;
        Ok(Txn {
            db: self,
            read_only: false,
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
            if self.wrote {
                run(
                    &self.connection,
                    "UPDATE _temperd_meta SET seq = seq + 1",
                    [],
                )
                .map_err(text)?;
            }
            run(&self.connection, "COMMIT", []).map(drop).map_err(text)
        })();
        match result {
            Ok(()) => {
                self.open = false;
                self.seq += self.wrote as u64;
                if let Some(frames) = LOG_FRAMES.take() {
                    self.log_frames = frames;
                }
                Ok(self.seq)
            }
            Err(e) => {
                self.rollback()?;
                Err(e)
            }
        }
    }
    pub fn rollback(&mut self) -> Result {
        if self.open {
            self.open = false;
            if !self.connection.is_autocommit() {
                run(&self.connection, "ROLLBACK", []).map_err(text)?;
            }
        }
        Ok(())
    }
    /// SQLite rolls the whole transaction back by itself on some errors, such as the
    /// size cap. Anything the handler ran after that would commit on its own, outside
    /// any transaction, so every later step of the handler must fail instead.
    fn still_open(&self) -> Result {
        if self.connection.is_autocommit() {
            return Err("SQLite rolled this handler's transaction back".into());
        }
        Ok(())
    }
}

impl Capturer {
    /// End the read transaction. SQLite may now reset the log, but only if every
    /// frame has been checkpointed, which the capturer allows only for frames it copied.
    pub fn release(&mut self) -> Result {
        if self.reading {
            self.reading = false;
            run(&self.reader, "COMMIT", []).map_err(text)?;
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
        if self.reading {
            return Err("the capturer is already reading".into());
        }
        run(&self.reader, "BEGIN", []).map_err(text)?;
        self.mark_seq = self
            .reader
            .prepare_cached("SELECT seq FROM _temperd_meta")
            .and_then(|mut query| query.query_row([], |r| r.get::<_, i64>(0)))
            .map_err(text)? as u64;
        self.reading = true;
        Ok(self.disk.files.read(&self.wal_path()))
    }
    /// Note what the read transaction can see, from the log `begin_read` returned.
    pub fn note_log(&mut self, log: &[u8]) {
        let wal = Wal::parse(log);
        if wal.salts != self.salts {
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
        let bytes = self.disk.files.read(&self.wal_path());
        let wal = Wal::parse(&bytes);
        let end = self.mark.min(wal.frames.len());
        let frames = wal.frames.get(self.captured..end).unwrap_or(&[]);
        if frames.is_empty() && !snapshot {
            return Ok(None);
        }
        let mut pages = BTreeMap::new();
        for f in frames {
            let page = bytes[f.data_at..f.data_at + PAGE_SIZE].to_vec();
            pages.insert(f.page, page);
        }
        let file = if snapshot {
            let image = self.reader.serialize(MAIN_DB).map_err(text)?.to_vec();
            let (db_pages, whole) = image_pages(&image);
            let mut sums = PageSums::default();
            sums.apply(db_pages, &whole);
            // A snapshot is the one place the files so far meet the real database.
            if let Some(chain) = &mut self.sums {
                chain.apply(db_pages, &pages);
                if chain.rolling() != sums.rolling() {
                    return Err(format!(
                        "the files through TXID {} do not add up to the database",
                        txid - 1
                    )
                    .into());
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
            // LTX cannot hold a page past the end. A database here cannot shrink: it has
            // no auto-vacuum, and a handler runs in a transaction, where VACUUM fails.
            // So such a page has no commit after it, and must not be dropped in silence.
            if let Some(number) = pages.keys().next_back().filter(|n| **n > db_pages) {
                return Err(format!(
                    "page {number} is past the end of a database of {db_pages} pages"
                )
                .into());
            }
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
        if !self.reading || self.captured < self.mark || self.read_wal().salts != self.salts {
            return Ok(false);
        }
        self.checkpointer
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))
            .map_err(text)?;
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
    pub fn compact(&mut self) -> Result<bool> {
        self.release()?;
        self.acquire()?;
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
    fn read_wal(&self) -> Wal {
        Wal::parse(&self.disk.files.read(&self.wal_path()))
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
    let mut query = c
        .prepare_cached(&format!(
            "SELECT {TIMER_COLUMNS} FROM _temperd_timers ORDER BY deadline_ms, name"
        ))
        .map_err(text)?;
    let rows = query.query_map([], timer_row).map_err(text)?;
    rows.map(|row| row.map_err(text)).collect()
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
    let mut query = c
        .prepare_cached("SELECT key, value FROM _temperd_kv WHERE key >= ?1 ORDER BY key")
        .map_err(text)?;
    let rows = query
        .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(text)?;
    let mut out = vec![];
    for row in rows {
        let (key, value): (Vec<u8>, Vec<u8>) = row.map_err(text)?;
        if !key.starts_with(prefix) {
            break;
        }
        out.push((key, value));
    }
    Ok(out)
}

/// One statement from this connection's cache of them: the same few run all day, and parsing each
/// again took a tenth of what a handler cost.
fn run(c: &Connection, sql: &str, values: impl rusqlite::Params) -> rusqlite::Result<usize> {
    c.prepare_cached(sql)?.execute(values)
}

fn connect(disk: &LocalDisk, path: &str, config: &Config) -> Result<Connection> {
    let c = match &disk.vfs {
        Some(vfs) => Connection::open_with_flags_and_vfs(path, OpenFlags::default(), vfs.as_str()),
        None => Connection::open(path),
    }
    .map_err(text)?;
    // Handlers and the capturer take turns. A lock conflict is a bug, not a wait.
    c.busy_timeout(Duration::ZERO).map_err(text)?;
    c.pragma_update(None, "synchronous", "NORMAL")
        .map_err(text)?;
    c.pragma_update(None, "wal_autocheckpoint", 0)
        .map_err(text)?;
    // 256 KiB, as the execution layer's capacity numbers assume.
    c.pragma_update(None, "cache_size", -256).map_err(text)?;
    let limit = (config.max_db_bytes / PAGE_SIZE as u64).max(1) as i64;
    c.query_row(&format!("PRAGMA max_page_count={limit}"), [], |_| Ok(()))
        .map_err(text)?;
    Ok(c)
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
}

impl Txn<'_> {
    fn usable(&self) -> Result {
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
        self.db.still_open()
    }
    pub fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.usable()?;
        self.db
            .connection
            .prepare_cached("SELECT value FROM _temperd_kv WHERE key = ?1")
            .and_then(|mut query| query.query_row([key], |r| r.get(0)).optional())
            .map_err(text)
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result {
        self.writable()?;
        self.db.wrote = true;
        run(
            &self.db.connection,
            "INSERT INTO _temperd_kv(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map(drop)
        .map_err(text)
    }
    pub fn delete(&mut self, key: &[u8]) -> Result {
        self.writable()?;
        self.db.wrote = true;
        run(
            &self.db.connection,
            "DELETE FROM _temperd_kv WHERE key = ?1",
            params![key],
        )
        .map(drop)
        .map_err(text)
    }
    pub fn list(&mut self, prefix: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        self.usable()?;
        kv_list(&self.db.connection, prefix)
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
            .map_err(text)?;
        let from = start.max(prefix);
        let mut rows = query.query([from]).map_err(text)?;
        while let Some(row) = rows.next().map_err(text)? {
            page.rows_read += 1;
            let key: Vec<u8> = row.get(0).map_err(text)?;
            if !key.starts_with(prefix) {
                break;
            }
            page.rows.push((key, row.get(1).map_err(text)?));
            if page.rows.len() == limit {
                break;
            }
        }
        Ok(page)
    }

    // ---- Timers. Every write here sets the flag a commit reads, so a file carries it. ----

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
        let c = &self.db.connection;
        let generation: i64 = c
            .query_row("SELECT next_generation FROM _temperd_wake", [], |r| {
                r.get(0)
            })
            .map_err(text)?;
        c.execute(
            "UPDATE _temperd_wake SET next_generation = next_generation + 1",
            [],
        )
        .map_err(text)?;
        c.execute(
            "INSERT INTO _temperd_timers(name, deadline_ms, payload, retries_left, attempt, generation)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(name) DO UPDATE SET deadline_ms = excluded.deadline_ms,
               payload = excluded.payload, retries_left = excluded.retries_left, attempt = 0,
               generation = excluded.generation, gave_up = 0",
            params![name, deadline_ms as i64, payload, i64::from(retries), generation],
        )
        .map(drop)
        .map_err(text)?;
        self.forget_give_up(name)
    }
    /// Cancel a timer. Nothing happens if no row has this name.
    pub fn cancel_timer(&mut self, name: &str) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute("DELETE FROM _temperd_timers WHERE name = ?1", [name])
            .map(drop)
            .map_err(text)?;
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
            .map_err(text)?;
        if changed {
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
        self.db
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
            .map_err(text)
    }
    /// One row, whichever setting it is.
    pub fn timer(&mut self, name: &str) -> Result<Option<TimerRow>> {
        self.usable()?;
        self.db
            .connection
            .query_row(
                &format!("SELECT {TIMER_COLUMNS} FROM _temperd_timers WHERE name = ?1"),
                [name],
                timer_row,
            )
            .optional()
            .map_err(text)
    }
    /// Every timer, in firing order.
    pub fn timers(&mut self) -> Result<Vec<TimerRow>> {
        self.usable()?;
        timer_rows(&self.db.connection)
    }
    /// A timer's handler succeeded. Its row goes, unless the handler set the name again.
    pub fn timer_fired(&mut self, name: &str, generation: u64) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute(
                "DELETE FROM _temperd_timers WHERE name = ?1 AND generation = ?2",
                params![name, generation as i64],
            )
            .map(drop)
            .map_err(text)
    }
    /// Spend one retry and move the deadline, for this setting. Returns whether a row changed.
    pub fn timer_retry(&mut self, name: &str, generation: u64, deadline_ms: u64) -> Result<bool> {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute(
                "UPDATE _temperd_timers SET retries_left = retries_left - 1, attempt = attempt + 1,
                   deadline_ms = ?3 WHERE name = ?1 AND generation = ?2",
                params![name, generation as i64, deadline_ms as i64],
            )
            .map(|changed| changed > 0)
            .map_err(text)
    }
    /// The earliest deadline left in the table and the name of the current entry.
    pub fn timer_summary(&mut self) -> Result<(Option<u64>, Option<String>)> {
        self.usable()?;
        let c = &self.db.connection;
        let earliest: Option<i64> = c
            .query_row("SELECT MIN(deadline_ms) FROM _temperd_timers", [], |r| {
                r.get(0)
            })
            .map_err(text)?;
        let current = c
            .query_row("SELECT current FROM _temperd_wake", [], |r| r.get(0))
            .map_err(text)?;
        Ok((earliest.map(|e| e as u64), current))
    }
    /// Name the entry this state relies on. The commit makes it take effect.
    pub fn set_current_entry(&mut self, current: Option<&str>) -> Result {
        self.writable()?;
        self.db.wrote = true;
        self.db
            .connection
            .execute("UPDATE _temperd_wake SET current = ?1", [current])
            .map(drop)
            .map_err(text)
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
