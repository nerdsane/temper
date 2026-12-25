//! The databases on this node, one slot per actor, and the file work on them.
//!
//! [`crate::node::Node`] decides and this module does. Nothing here decides anything:
//! the caller carries each [`crate::node::Output`] out and reports back with an input.
//! That keeps `Node::step` free of disk work, so that a large restore delays no lease
//! renewal.
//!
//! A slot has two locks, because a pass of the capturer can take a long time and must
//! leave handlers running. The capturer holds the writer's lock as well for `acquire`
//! and for a checkpoint, when a commit landing part way through would make it skip
//! frames. SQLite can reset the log when it writes frames, and a handler writes frames
//! when it spills, so every writer call takes that one lock. The order is always the
//! capturer's lock first.
use crate::{
    Config,
    core::Built,
    db::{ActorDb, Capture, Capturer, LocalDisk, Pages, Txn, Writer},
    failure::{Failure, FailureKind},
    ltx::{ChangeFile, PageSums, checksum},
    names::Plan,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use temperd_ownership::{Activation, Now, actor_segment};

type Result<T = ()> = std::result::Result<T, Failure>;

/// The longest name a real disk gives one part of a path, in bytes: Linux's `NAME_MAX`, which
/// ext4, XFS and tmpfs all hold to.
pub const NAME_MAX: usize = 255;

/// The part of a path this actor's files live under on a node's disk: its key's segment, as the
/// bucket names it, unless that is longer than a disk takes a name, when it is `~` and the hex of
/// a digest of the actor's name. A segment never holds `~`, so the two kinds never meet. A disk
/// refuses a longer name, and an actor's name holds its record's id, so without this an id past
/// about 183 bytes could never be stored (DST findings 59).
#[must_use]
pub fn local_segment(actor: &str) -> String {
    let segment = actor_segment(actor);
    if segment.len() <= NAME_MAX {
        return segment;
    }
    let mut named = String::from("~");
    for byte in Sha256::digest(actor.as_bytes()) {
        named.push(char::from(HEX[usize::from(byte >> 4)]));
        named.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    named
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// One actor's database. The last holder to let go closes its connections, so leftover
/// work keeps its files open after the actor leaves the node.
#[derive(Debug)]
pub struct Slot {
    writer: Mutex<Writer>,
    capturer: Mutex<Capturer>,
    last_checkpoint_ms: AtomicU64,
    /// This actor has left the node, and what is still running here may not touch it.
    closed: AtomicBool,
    /// The epoch and the commit through which files this holder stored on the bucket hold the database
    /// ([`Self::stored_through`]).
    stored: Mutex<(u64, u64)>,
}

/// How far an actor's database is in files on the bucket, as a handler sees it (S-LOG-10; v2's own patch,
/// t-v2-delete-starts-a-file): a row that every commit through `stored` could have written is in one of the files this
/// holder stored, as it was before any later commit took it out, so a commit may take it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InFiles {
    /// The last commit of the database before the handler's own.
    pub last: u64,
    /// The commit through which files this holder stored hold the database: 0 until its first file is stored.
    pub stored: u64,
}

/// What a commit reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The sequence number the reply waits for.
    pub seq: u64,
    /// Frames in the log now.
    pub log_frames: u64,
    /// The database's pages now, and its cap.
    pub pages: Pages,
}

fn locked<T>(lock: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    lock.lock()
        .map_err(|_| "a panic left this database's lock poisoned".into())
}

impl Slot {
    fn new(db: ActorDb) -> Self {
        let (writer, capturer) = db.split();
        Self {
            writer: Mutex::new(writer),
            capturer: Mutex::new(capturer),
            last_checkpoint_ms: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            stored: Mutex::new((0, 0)),
        }
    }
    /// The storage core said the files this holder stored, under this epoch, hold the database through commit `seq`
    /// (`Effect::Durable`). Whoever carries out the core's effects tells the slot, as it tells the owner. A word for
    /// another epoch than the last one told replaces it, so a holder never counts what an earlier holder stored.
    pub fn stored_through(&self, epoch: u64, seq: u64) {
        let mut stored = self.stored.lock().unwrap_or_else(PoisonError::into_inner);
        *stored = if stored.0 == epoch {
            (epoch, stored.1.max(seq))
        } else {
            (epoch, seq)
        };
    }
    /// How far this database is in files on the bucket for a handler of this epoch, as the files this epoch's holder
    /// stored say: nothing an earlier holder or another epoch stored counts, since an earlier epoch's files are pruned once
    /// later epochs' snapshots are stored. Not to be asked while a call holds the writer.
    pub fn in_files(&self, epoch: u64) -> Result<InFiles> {
        let last = self.writer()?.seq();
        let (told, seq) = *self.stored.lock().unwrap_or_else(PoisonError::into_inner);
        let stored = if told == epoch { seq } else { 0 };
        Ok(InFiles { last, stored })
    }
    /// This database has read back what this process never wrote to it, so nothing more of it is served or stored.
    #[must_use]
    pub fn damaged(&self) -> bool {
        self.writer().is_ok_and(|writer| writer.damaged())
    }
    /// Work still holding this slot may not start anything new on it.
    pub fn mark_closed(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
    /// One call from a handler. A panic in `f` poisons the lock, and every later call fails
    /// until [`Self::rollback`] clears it.
    pub fn call<T>(&self, read_only: bool, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        if self.is_closed() {
            return Err("this actor has left the node".into());
        }
        let mut writer = self.writer()?;
        if read_only {
            f(&mut writer.reader())
        } else {
            f(&mut writer.txn()?)
        }
    }
    /// One read by an observer of the node, the harness's: as a read-only call, but one that meets what this process
    /// never wrote fails without marking the database damaged, so the node finds damage by its own reads alone.
    pub fn observe<T>(&self, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        self.observe_seen(f).0
    }
    /// One read by an observer of the node that is held to nothing (`Writer::unheld_observer`): what the files hold, and
    /// it marks nothing.
    pub fn observe_unheld<T>(&self, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        if self.is_closed() {
            return Err("this actor has left the node".into());
        }
        f(&mut self.writer()?.unheld_observer())
    }
    /// As [`Self::observe`], with whether the read met what this process never wrote.
    pub fn observe_seen<T>(&self, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> (Result<T>, bool) {
        if self.is_closed() {
            return (Err("this actor has left the node".into()), false);
        }
        let mut writer = match self.writer() {
            Ok(writer) => writer,
            Err(failure) => return (Err(failure), false),
        };
        writer.take_seen();
        let read = f(&mut writer.observer());
        (read, writer.take_seen())
    }
    /// What this database's connection has cached goes, so that its next read is of the disk.
    pub fn forget_cached_pages(&self) -> Result {
        if self.is_closed() {
            return Err("this actor has left the node".into());
        }
        self.writer()?.forget_cached_pages()
    }
    /// Save a handler's changes, for the executor.
    pub fn save(&self) -> Result<Saved> {
        let mut writer = self.writer()?;
        let seq = writer.commit()?;
        Ok(Saved {
            seq,
            log_frames: writer.log_frames(),
            pages: writer.pages(),
        })
    }
    /// The writer, for one call. A caller must not hold it across an await.
    pub fn writer(&self) -> Result<MutexGuard<'_, Writer>> {
        locked(&self.writer)
    }
    /// Start a handler's transaction.
    pub fn begin(&self) -> Result {
        self.writer()?.begin()
    }
    /// Save the handler's changes together, and return the sequence number its reply waits for.
    pub fn commit(&self) -> Result<u64> {
        self.writer()?.commit()
    }
    /// Roll a handler back, and return the sequence number its error waits for. A handler
    /// that panicked inside a call poisoned the lock, and this is what recovers from that:
    /// SQLite's transaction is still whole, and rolling it back leaves nothing half done.
    pub fn rollback(&self) -> Result<u64> {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        self.writer.clear_poison();
        writer.rollback()?;
        Ok(writer.seq())
    }
    pub fn with_txn<T>(&self, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        f(&mut self.writer()?.txn()?)
    }
    /// End the capturer's read transaction.
    pub fn release(&self) -> Result {
        locked(&self.capturer)?.release()
    }
    /// Start a read transaction. No commit may land during this call.
    pub fn acquire(&self) -> Result {
        let mut capturer = locked(&self.capturer)?;
        let (log, seq, log_frames, in_handler) = {
            let writer = self.writer()?;
            let log = capturer.begin_read()?;
            (
                log,
                writer.seq(),
                (writer.log_frames(), writer.log_may_be_reset()),
                writer.in_handler(),
            )
        };
        capturer.note_log(&log);
        capturer.held_to(seq, log_frames, in_handler)
    }
    /// What the capturer's files so far make this database, as a reuse of its files is held to once it is let go:
    /// `None` while a pass holds the capturer.
    #[must_use]
    pub fn kept_pages(&self) -> Option<PageSums> {
        // A pass still going holds the lock: then nothing is kept, and a reuse's first snapshot takes the file as
        // it is, as before.
        self.capturer.try_lock().ok()?.pages().cloned()
    }
    /// One pass, with handlers still running.
    pub fn pass(&self, txid: u64, snapshot: bool, timestamp_ms: u64) -> Result<Option<Built>> {
        Ok(locked(&self.capturer)?
            .pass(txid, snapshot, timestamp_ms)?
            .map(|capture| built(&capture)))
    }
    /// Whether a checkpoint is due at `now_ms`.
    fn wants_checkpoint(&self, now_ms: u64, config: &Config) -> Result<bool> {
        let pages = locked(&self.capturer)?.log_pages();
        let since = now_ms.saturating_sub(self.last_checkpoint_ms.load(Ordering::Relaxed));
        Ok(pages >= config.checkpoint_pages || (pages > 0 && since >= config.checkpoint_ms))
    }
    /// Clear the way for the next commit to start the log over, if no handler is running
    /// and the capturer has copied every commit. Returns whether it could.
    pub fn compact(&self) -> Result<bool> {
        let mut capturer = locked(&self.capturer)?;
        let writer = self.writer()?;
        if writer.in_handler() {
            return Ok(false);
        }
        capturer.compact(
            writer.seq(),
            (writer.log_frames(), writer.log_may_be_reset()),
        )
    }
    /// A passive checkpoint, which no commit may interleave with. Returns whether one ran.
    pub fn checkpoint(&self, now_ms: u64) -> Result<bool> {
        let mut capturer = locked(&self.capturer)?;
        let _writer = self.writer()?;
        let ran = capturer.checkpoint()?;
        if ran {
            self.last_checkpoint_ms.store(now_ms, Ordering::Relaxed);
        }
        Ok(ran)
    }
}

#[derive(Debug)]
pub struct LocalActors {
    vacuum: crate::Vacuum,
    disk: LocalDisk,
    root: String,
    config: Config,
    slots: Mutex<BTreeMap<String, Arc<Slot>>>,
    /// What each database let go here held, as its capturer's files made it, so that a reuse of its local files is
    /// held to that at its first snapshot.
    let_go: Mutex<BTreeMap<String, PageSums>>,
}

impl LocalActors {
    pub fn new(disk: LocalDisk, root: impl Into<String>, config: Config) -> Self {
        Self {
            disk,
            root: root.into(),
            vacuum: crate::Vacuum::Off,
            config,
            slots: Mutex::new(BTreeMap::new()),
            let_go: Mutex::new(BTreeMap::new()),
        }
    }
    /// Select space reclamation for subsequent installs and reopens.
    #[must_use]
    pub fn with_vacuum(mut self, vacuum: crate::Vacuum) -> Self {
        self.vacuum = vacuum;
        self
    }
    #[must_use]
    pub fn dir(&self, actor: &str) -> String {
        format!("{}/actors/{}", self.root, local_segment(actor))
    }
    /// Where this actor's log lives on the disk.
    #[must_use]
    pub fn log_path(&self, actor: &str) -> String {
        format!("{}-wal", ActorDb::path(&self.dir(actor)))
    }
    /// This actor's slot, if its database is open here.
    pub fn slot(&self, actor: &str) -> Result<Arc<Slot>> {
        locked(&self.slots)?
            .get(actor)
            .cloned()
            .ok_or_else(|| "no database".into())
    }
    /// The storage core's `Durable` for this activation, told to its slot ([`Slot::stored_through`]). An actor whose
    /// database is no longer open here has no handler to tell.
    pub fn stored_through(&self, a: &Activation, seq: u64) {
        if let Ok(slot) = self.slot(&a.actor) {
            slot.stored_through(a.epoch, seq);
        }
    }
    /// The database is open here.
    #[must_use]
    pub fn has(&self, actor: &str) -> bool {
        self.slot(actor).is_ok()
    }

    // ---- Bringing a database in ----

    /// Replace the local files with what a restore downloaded, and copy the result to
    /// TXID 1, which is what makes this epoch count.
    pub fn install(
        &self,
        a: &Activation,
        plan: Option<&Plan>,
        objects: &[Vec<u8>],
        timestamp_ms: u64,
    ) -> Result<Built> {
        self.close(&a.actor);
        locked(&self.let_go)?.remove(&a.actor);
        let files = decode_objects(plan, objects)?;
        let db = ActorDb::install_with_vacuum(
            &self.disk,
            &self.dir(&a.actor),
            &files,
            &self.config,
            self.vacuum,
        )?;
        self.first_file(a, db, timestamp_ms)
    }
    /// Open the local files as they are, which the owner's final snapshot made safe, held at the first snapshot to
    /// what that snapshot's database held.
    pub fn reuse(&self, a: &Activation, timestamp_ms: u64) -> Result<Built> {
        self.close(&a.actor);
        let kept = locked(&self.let_go)?.remove(&a.actor);
        self.reuse_held_to(a, kept, timestamp_ms)
    }
    /// As [`Self::reuse`], held at the first snapshot to these pages rather than to what this process let go: for files
    /// another process's capturer kept, copied here (v2's own patch, decision 188, for an observer's read of a node's
    /// log as the node would read it on its next claim).
    pub fn reuse_held_to(
        &self,
        a: &Activation,
        kept: Option<PageSums>,
        timestamp_ms: u64,
    ) -> Result<Built> {
        let db = ActorDb::reopen_with_vacuum(
            &self.disk,
            &self.dir(&a.actor),
            &self.config,
            kept,
            self.vacuum,
        )?;
        self.first_file(a, db, timestamp_ms)
    }
    fn first_file(&self, a: &Activation, mut db: ActorDb, timestamp_ms: u64) -> Result<Built> {
        db.acquire()?;
        let capture = db
            .pass(1, true, timestamp_ms)?
            .ok_or("a snapshot pass produced no file")?;
        locked(&self.slots)?.insert(a.actor.clone(), Arc::new(Slot::new(db)));
        Ok(built(&capture))
    }
    /// The pages this actor's database kept when it was let go here, which a reuse of its files is held to: `None` if
    /// it kept none, or has been opened here since.
    #[must_use]
    pub fn let_go_pages(&self, actor: &str) -> Option<PageSums> {
        locked(&self.let_go).ok()?.get(actor).cloned()
    }
    /// Let this actor's database go. Work still holding the slot keeps it open.
    pub fn close(&self, actor: &str) {
        if let Ok(mut slots) = locked(&self.slots)
            && let Some(slot) = slots.remove(actor)
        {
            slot.mark_closed();
            if let (Some(pages), Ok(mut let_go)) = (slot.kept_pages(), locked(&self.let_go)) {
                let_go.insert(actor.to_owned(), pages);
            }
        }
    }
    pub fn close_all(&self) {
        if let Ok(mut slots) = locked(&self.slots) {
            for slot in slots.values() {
                slot.mark_closed();
            }
            slots.clear();
        }
    }

    // ---- Handlers ----

    pub fn begin(&self, actor: &str) -> Result {
        self.slot(actor)?.begin()
    }
    pub fn with_txn<T>(&self, actor: &str, f: impl FnOnce(&mut Txn<'_>) -> Result<T>) -> Result<T> {
        self.slot(actor)?.with_txn(f)
    }
    pub fn commit(&self, actor: &str) -> Result<u64> {
        self.slot(actor)?.commit()
    }
    pub fn rollback(&self, actor: &str) -> Result<u64> {
        self.slot(actor)?.rollback()
    }
    /// Run one handler to completion in one transaction. Returns its value and the
    /// sequence number for [`crate::node::Input::Handled`].
    pub fn handle<T>(
        &self,
        actor: &str,
        handler: impl FnOnce(&mut Txn<'_>) -> Result<T>,
    ) -> Result<(T, u64)> {
        let slot = self.slot(actor)?;
        slot.begin()?;
        match slot.with_txn(handler) {
            Ok(value) => Ok((value, slot.commit()?)),
            Err(e) => {
                slot.rollback()?;
                Err(e)
            }
        }
    }
    /// Read committed state with no reply attached. Nothing it does is kept.
    pub fn inspect<T>(
        &self,
        actor: &str,
        reader: impl FnOnce(&mut Txn<'_>) -> Result<T>,
    ) -> Result<T> {
        let slot = self.slot(actor)?;
        slot.begin()?;
        let value = slot.with_txn(reader);
        slot.rollback()?;
        value
    }
    /// A handler is running on this actor.
    #[must_use]
    pub fn in_handler(&self, actor: &str) -> bool {
        self.slot(actor)
            .and_then(|slot| Ok(slot.writer()?.in_handler()))
            .unwrap_or(false)
    }

    // ---- The capturer ----

    /// The capturer holds a read transaction on this actor.
    #[must_use]
    pub fn capture_reading(&self, actor: &str) -> bool {
        self.slot(actor)
            .and_then(|slot| Ok(locked(&slot.capturer)?.reading()))
            .unwrap_or(false)
    }
    pub fn capture_release(&self, actor: &str) -> Result {
        self.slot(actor)?.release()
    }
    pub fn capture_acquire(&self, actor: &str) -> Result {
        self.slot(actor)?.acquire()
    }
    /// Copy what the read transaction sees into a new file, if there is anything new.
    pub fn capture_pass(
        &self,
        a: &Activation,
        txid: u64,
        snapshot: bool,
        timestamp_ms: u64,
    ) -> Result<Option<Built>> {
        self.slot(&a.actor)?.pass(txid, snapshot, timestamp_ms)
    }
    /// A whole pass: end the old read transaction, start a new one, copy.
    pub fn capture(
        &self,
        a: &Activation,
        txid: u64,
        snapshot: bool,
        timestamp_ms: u64,
    ) -> Result<Option<Built>> {
        let slot = self.slot(&a.actor)?;
        slot.release()?;
        slot.acquire()?;
        slot.pass(txid, snapshot, timestamp_ms)
    }
    #[must_use]
    pub fn wants_checkpoint(&self, now: Now, actor: &str) -> bool {
        self.slot(actor)
            .and_then(|slot| slot.wants_checkpoint(now.mono_ms, &self.config))
            .unwrap_or(false)
    }
    /// A passive checkpoint. Returns whether one ran.
    pub fn checkpoint(&self, now: Now, actor: &str) -> Result<bool> {
        self.slot(actor)?.checkpoint(now.mono_ms)
    }
}

/// Decode what a restore downloaded, and refuse an object that is not what its name says.
fn decode_objects(plan: Option<&Plan>, objects: &[Vec<u8>]) -> Result<Vec<ChangeFile>> {
    let names = plan.map_or(&[][..], |p| p.objects.as_slice());
    names
        .iter()
        .zip(objects)
        .map(|(name, bytes)| {
            let unreadable = |said| Failure::new(FailureKind::FileUnreadable, said);
            let file = ChangeFile::decode(bytes).map_err(|why| {
                unreadable(format!("a stored file does not read: {name:?}: {why}"))
            })?;
            let same = file.txid == name.txid && file.snapshot() == name.snapshot;
            same.then_some(file).ok_or_else(|| {
                unreadable(format!(
                    "a stored file does not read: the object at {name:?} holds a different file"
                ))
            })
        })
        .collect()
}
fn built(capture: &Capture) -> Built {
    let file = &capture.file;
    let bytes = file.encode();
    Built {
        txid: file.txid,
        snapshot: file.snapshot(),
        seq: capture.seq,
        checksum: checksum(&bytes),
        bytes,
    }
}
