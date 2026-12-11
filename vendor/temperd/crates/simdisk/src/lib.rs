//! A SQLite disk layer (VFS) held in memory, with crash and power-loss faults.
//!
//! Each file has a current image and a synced image. `xSync` copies current to
//! synced. A crash makes every open handle fail and keeps the current images, as
//! the OS page cache would. Power loss also makes every handle fail, and each file
//! keeps its synced image plus a seeded choice of unsynced 4 KiB sectors.
//!
//! Locks and shared memory live here too. A conflicting lock returns `SQLITE_BUSY`
//! at once, and `xSleep` returns without waiting, so nothing here blocks.
//!
//! SQLite has one process-wide random generator, and it seeds it from the default
//! VFS. WAL salts come from it. [`begin_run`] registers a seeded default VFS and
//! resets the generator, so a run's salts depend only on its seed and schedule. Two
//! runs in one process would interleave their draws, so [`begin_run`] refuses a
//! second run until the first [`RunGuard`] drops.
use rusqlite::ffi;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use temper_sdk::determinism::rand::{ScopedRng, rng};
use temper_sdk::determinism::{Clock, Config, scope};

const SHM_UNLOCK: c_int = 1;
const SHM_LOCK: c_int = 2;
const SHM_SHARED: c_int = 4;
const SHM_EXCLUSIVE: c_int = 8;
const SHM_SLOTS: usize = 8;
/// Power loss keeps or drops whole sectors of this size.
pub const SECTOR: usize = 4096;
/// The Julian day of the Unix epoch, which `xCurrentTime` counts from.
const UNIX_EPOCH_JULIAN_DAY: f64 = 2_440_587.5;
const UNIX_EPOCH_JULIAN_MS: i64 = 210_866_760_000_000;
const DAY_MS: f64 = 86_400_000.0;
/// The default VFS's name. It supplies SQLite's random seed and nothing else.
const DEFAULT_VFS: &str = "temperd-simdisk";
/// The longest name a real file system gives one part of a path, in bytes: Linux's `NAME_MAX`,
/// which ext4, XFS and tmpfs all hold to. A longer part is refused as the OS refuses it, so nothing
/// reaches this disk that a node's real disk would never hold (DST findings 61).
pub const NAME_MAX: usize = 255;
/// What the OS says of a path with a part past [`NAME_MAX`].
pub const NAME_TOO_LONG: &str = "File name too long (os error 36)";

/// Whether a real disk takes this path: no part of it past [`NAME_MAX`].
#[must_use]
pub fn takes_name(path: &str) -> bool {
    path.split('/').all(|part| part.len() <= NAME_MAX)
}

#[derive(Clone, Debug, Default)]
struct File {
    current: Vec<u8>,
    synced: Vec<u8>,
}

#[derive(Debug, Default)]
struct Shm {
    regions: Vec<Box<[u8]>>,
    shared: [BTreeSet<u64>; SHM_SLOTS],
    exclusive: [Option<u64>; SHM_SLOTS],
    /// The handles that have mapped this. Once none has, the next to map it starts afresh, as a real
    /// VFS's dead man's switch makes it, and SQLite recovers from the log.
    mappers: BTreeSet<u64>,
    /// Whether this holds a file of the process's table, as a real VFS's shared memory holds its `-shm` file from
    /// the first map to the last unmap (v2's own patch, W-kernel-a).
    charged: bool,
}

#[derive(Debug, Default)]
struct State {
    files: BTreeMap<String, File>,
    locks: BTreeMap<String, BTreeMap<u64, c_int>>,
    shm: BTreeMap<String, Shm>,
    /// Shared memory from before a fault. SQLite keeps pointers into it until its
    /// connections close, so it stays allocated while this disk exists.
    retired: Vec<Shm>,
    /// Handles opened before the last fault have an older number, and they fail.
    generation: u64,
    next_handle: u64,
    next_temp: u64,
    /// Syncs say they worked and keep nothing.
    lose_syncs: bool,
    /// How many have, with new bytes to keep, since the last power loss.
    lost_syncs: u64,
    /// The disk fails after this many more writes.
    writes_left: Option<u32>,
    /// The disk has no room, so a write fails and leaves the file as it was.
    full: bool,
    /// Writes a full disk has refused.
    refused_writes: u64,
    /// Reads this disk has served.
    reads: u64,
    /// Reads fail part way through, having filled part of what they were asked for.
    tearing_reads: bool,
    /// Reads that have.
    torn_reads: u64,
    /// Since this was last asked, the disk failed a write for having run out of them.
    ran_out: bool,
    /// Every write that landed.
    writes: u64,
    /// How many more bytes fit, on a disk that has filled.
    room: Option<usize>,
    /// Writes it has refused for lack of room, since the last time someone asked.
    refused: u64,
    /// Those that were plain file writes, since the last time someone asked.
    refused_files: u64,
    /// Reads of a file fail, as a drive's can, until this is switched off.
    reads_fail: bool,
    /// The next read of a file is refused.
    next_read_refused: bool,
    refuse_sqlite_page: bool,
    refuse_header_write: bool,
    /// Reads that went wrong either way, since the last time someone asked.
    failed_reads: u64,
    /// Changes to the files that reach no write through a handle: a power loss, a corruption, a file written,
    /// replaced or removed whole (v2's own patch, decision 217).
    changed_whole: u64,
    /// The most handles the node's process may hold open at once, as its file table does (`ulimit -n`), or none for
    /// no bound. An open past it fails as an OS's does when the table is full (EMFILE), which SQLite hears as
    /// `SQLITE_CANTOPEN` (v2's own patch, W-kernel-a, 21 November).
    open_files_most: Option<u64>,
    /// Handles open now in this generation. A fault that fails every handle ends the process that held them, and its
    /// handles close with it.
    open_handles: u64,
    /// Opens refused because the file table was full, since the last time someone asked.
    refused_opens: u64,
    /// The most handles open at once since the file table was last set (v2's own patch, W-kernel-a).
    open_handles_most: u64,
}

/// How a read of a file would go wrong now (`SimDisk::reads_go_wrong`), as `x_read` decides it, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadGoesWrong {
    /// The disk fails its reads with an I/O error ([`SimDisk::fail_reads`]).
    Fails,
    /// The disk refuses the next read ([`SimDisk::refuse_next_read`]).
    Refused,
    /// The disk tears its reads ([`SimDisk::tear_reads`]).
    Tears,
}

/// What a power loss left behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerLoss {
    /// Files that kept part of what they had not synced.
    pub torn_files: u64,
    /// Syncs that said they worked and kept nothing.
    pub lost_syncs: u64,
}

struct Inner {
    state: Mutex<State>,
    clock: Arc<dyn Clock>,
    rng: ScopedRng,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("a disk callback panicked")
    }
    fn now(&self) -> SystemTime {
        self.clock.now()
    }
    fn now_ms(&self) -> i64 {
        let since = self.now().duration_since(UNIX_EPOCH).unwrap_or_default();
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    }
}

/// What `sqlite3_vfs.pAppData` points at. Registered VFS objects live for the whole
/// process, and each [`SimDisk`] under a name replaces the disk behind it.
#[derive(Default)]
struct Slot {
    disk: Mutex<Option<Arc<Inner>>>,
}

impl Slot {
    fn current(&self) -> Option<Arc<Inner>> {
        self.disk.lock().expect("a disk callback panicked").clone()
    }
}

static SLOTS: Mutex<BTreeMap<String, &'static Slot>> = Mutex::new(BTreeMap::new());
static RUN_ACTIVE: AtomicBool = AtomicBool::new(false);

/// One disk, registered with SQLite as the VFS named [`SimDisk::vfs`].
///
/// Connections keep the disk's contents alive until they close. Files survive a
/// crash or power loss, so a restarted node gets the same `SimDisk` back.
#[derive(Clone)]
pub struct SimDisk {
    name: String,
    inner: Arc<Inner>,
}

impl fmt::Debug for SimDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SimDisk").field("vfs", &self.name).finish()
    }
}

impl SimDisk {
    /// `seed` drives this VFS's `xRandomness`. `clock` drives `xCurrentTime`.
    #[must_use]
    pub fn new(name: &str, seed: u64, clock: Arc<dyn Clock>) -> Self {
        Self::registered(name, seed, clock, false)
    }
    fn registered(name: &str, seed: u64, clock: Arc<dyn Clock>, default: bool) -> Self {
        let inner = Arc::new(Inner {
            state: Mutex::new(State::default()),
            clock,
            rng: scope(Config::seeded(seed), rng),
        });
        let slot = {
            let mut slots = SLOTS.lock().expect("a disk callback panicked");
            *slots.entry(name.to_owned()).or_insert_with(|| {
                let slot: &'static Slot = Box::leak(Box::default());
                register(name, slot, default);
                slot
            })
        };
        *slot.disk.lock().expect("a disk callback panicked") = Some(inner.clone());
        Self {
            name: name.to_owned(),
            inner,
        }
    }
    /// The name to pass to SQLite when opening a database on this disk.
    #[must_use]
    pub fn vfs(&self) -> &str {
        &self.name
    }
    /// The process dies. Every open handle fails from now on, and the current image
    /// of each file stays.
    pub fn crash(&self) {
        let mut state = self.inner.lock();
        fail_handles(&mut state);
    }
    /// Power fails. Every open handle fails from now on. Each file keeps its synced
    /// image plus a choice, seeded by `seed`, of the sectors not yet synced.
    pub fn power_loss(&self, seed: u64) -> PowerLoss {
        let chooser = scope(Config::seeded(seed), rng);
        let mut state = self.inner.lock();
        fail_handles(&mut state);
        let mut loss = PowerLoss {
            torn_files: 0,
            lost_syncs: std::mem::take(&mut state.lost_syncs),
        };
        for file in state.files.values_mut() {
            let kept = surviving_image(file, &chooser);
            if kept != file.synced && kept != file.current {
                loss.torn_files += 1;
            }
            file.current = kept;
            file.synced = file.current.clone();
        }
        state.changed_whole += 1;
        loss
    }
    /// From now on syncs say they worked and keep nothing, until this is switched off. It belongs to
    /// the disk, so it goes on through a restart and a power loss.
    pub fn lose_syncs(&self, on: bool) {
        self.inner.lock().lose_syncs = on;
    }
    /// The disk fails after this many more changes to it, with every open handle, as at a crash. A
    /// change is a write, a truncate, a sync, a file made or replaced, or a file deleted.
    pub fn fail_after_writes(&self, writes: u32) {
        self.inner.lock().writes_left = Some(writes);
    }
    /// From now on this disk has no room, or has room again. A full disk refuses each write and
    /// keeps what it holds, as `ENOSPC` does.
    pub fn set_full(&self, full: bool) {
        self.inner.lock().full = full;
    }
    /// How many writes this disk has refused for lack of room.
    #[must_use]
    pub fn refused_writes(&self) -> u64 {
        self.inner.lock().refused_writes
    }
    /// Refuse one database header write without failing subsequent writes.
    pub fn refuse_header_write(&self) {
        self.inner.lock().refuse_header_write = true;
    }
    /// Refuse the next full page read through SQLite, leaving log inspection
    /// and smaller reads (such as headers) available.
    pub fn refuse_sqlite_page(&self) {
        self.inner.lock().refuse_sqlite_page = true;
    }
    /// How many reads this disk has served.
    #[must_use]
    pub fn reads(&self) -> u64 {
        self.inner.lock().reads
    }
    /// From now on a read fails part way through, or reads work again. What SQLite asked for comes
    /// back as far as the first half and then `SQLITE_IOERR_READ`, as a read that hits a bad sector
    /// does. A whole-file read comes back empty, since `fs::read` keeps nothing of a read that failed.
    pub fn tear_reads(&self, on: bool) {
        self.inner.lock().tearing_reads = on;
    }
    /// How many reads this disk has torn.
    #[must_use]
    pub fn torn_reads(&self) -> u64 {
        self.inner.lock().torn_reads
    }
    /// A change failed for having run out of them, since this was last asked. Any left are forgotten.
    pub fn take_ran_out(&self) -> bool {
        let mut state = self.inner.lock();
        state.writes_left = None;
        std::mem::take(&mut state.ran_out)
    }
    /// Every change that has landed on this disk.
    #[must_use]
    pub fn writes(&self) -> u64 {
        self.inner.lock().writes
    }
    /// Spend one change, for work that reaches the disk outside SQLite. False if it has run out.
    #[must_use]
    pub fn spend_write(&self) -> bool {
        spend_write(&mut self.inner.lock())
    }
    /// One byte of one file changes where it lies, chosen by `seed`, as a disk can return what no one
    /// wrote. Returns whether there was a byte to change.
    pub fn corrupt(&self, seed: u64) -> bool {
        let chooser = scope(Config::seeded(seed), rng);
        let mut state = self.inner.lock();
        let files: Vec<String> = state
            .files
            .iter()
            .filter(|(_, file)| !file.current.is_empty())
            .map(|(path, _)| path.clone())
            .collect();
        if files.is_empty() {
            return false;
        }
        let path = &files[chooser.below(files.len() as u64) as usize];
        let Some(file) = state.files.get_mut(path) else {
            return false;
        };
        let at = chooser.below(file.current.len() as u64) as usize;
        file.current[at] ^= 1;
        if let Some(byte) = file.synced.get_mut(at) {
            *byte ^= 1;
        }
        state.changed_whole += 1;
        true
    }
    /// The last of `bytes` changes where they first lie in each file but the logs, as a disk can return
    /// what no one wrote. Returns how many files changed.
    pub fn corrupt_bytes(&self, bytes: &[u8]) -> u64 {
        let mut state = self.inner.lock();
        let mut changed = 0;
        for (_, file) in state
            .files
            .iter_mut()
            .filter(|(path, _)| !path.ends_with("-wal"))
        {
            let at = file
                .current
                .windows(bytes.len())
                .position(|lying| lying == bytes);
            if let Some(at) = at.map(|at| at + bytes.len() - 1) {
                file.current[at] ^= 1;
                if let Some(byte) = file.synced.get_mut(at) {
                    *byte ^= 1;
                }
                changed += 1;
            }
        }
        state.changed_whole += changed;
        changed
    }
    /// From now on a read of a file fails with an I/O error, until this is switched off. What SQLite
    /// holds in its own cache it does not read, so only what it has to fetch fails.
    pub fn fail_reads(&self, on: bool) {
        self.inner.lock().reads_fail = on;
    }
    /// The next read of a file is refused, or with `false` it no longer is. SQLite fails that one statement,
    /// keeps no page and leaves its transaction open, where an I/O error ends the transaction and a page found
    /// damaged stops it writing.
    pub fn refuse_next_read(&self, on: bool) {
        self.inner.lock().next_read_refused = on;
    }
    /// How many reads went wrong either way since the last time someone asked.
    pub fn take_failed_reads(&self) -> u64 {
        std::mem::take(&mut self.inner.lock().failed_reads)
    }
    /// The disk is full but for `room` more bytes, or with `None` has all it wants again. Whatever
    /// fills it is not the node's, so what the node frees gives no room back, and it stays so through
    /// crashes and power losses. A write that does not fit keeps what fits and fails, as a write on a
    /// full file system does, and SQLite hears `SQLITE_FULL`.
    pub fn fill(&self, room: Option<usize>) {
        self.inner.lock().room = room;
    }
    /// How many writes this disk has refused for lack of room since the last time someone asked.
    pub fn take_refused(&self) -> u64 {
        std::mem::take(&mut self.inner.lock().refused)
    }
    /// How many plain file writes this disk has refused for lack of room since the last time someone
    /// asked. They count in [`Self::take_refused`] too.
    pub fn take_refused_files(&self) -> u64 {
        std::mem::take(&mut self.inner.lock().refused_files)
    }
    /// From now on the node's process holds at most `most` handles open at once, as a file table of that size does, or
    /// with `None` any number. It stays so through crashes and power losses, as the process's limit does.
    pub fn hold_open_files(&self, most: Option<u64>) {
        let mut state = self.inner.lock();
        state.open_files_most = most;
        state.open_handles_most = state.open_handles;
    }
    /// The most handles the node's process held open at once since its file table was last set
    /// ([`Self::hold_open_files`]), the files SQLite's shared memory holds among them.
    pub fn most_open_handles(&self) -> u64 {
        self.inner.lock().open_handles_most
    }
    /// How many opens this disk has refused because the file table was full, since the last time someone asked.
    pub fn take_refused_opens(&self) -> u64 {
        std::mem::take(&mut self.inner.lock().refused_opens)
    }
    /// The disk has filled and has not got its room back.
    #[must_use]
    pub fn is_filled(&self) -> bool {
        self.inner.lock().room.is_some()
    }
    /// Replace a file, durably, as `std::fs::write` would: if it does not all fit, what fits stays
    /// and this fails with what the OS says.
    pub fn write_if_room(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        if !takes_name(path) {
            return Err(NAME_TOO_LONG.to_owned());
        }
        let mut state = self.inner.lock();
        if state.full {
            state.refused_writes += 1;
            return Err("No space left on device (os error 28)".to_owned());
        }
        state.changed_whole += 1;
        let held = state.files.get(path).map_or(0, |f| f.current.len());
        let fits = state.room.map_or(bytes.len(), |room| room + held);
        let kept = &bytes[..bytes.len().min(fits)];
        let grew = kept.len().saturating_sub(held);
        state.room = state.room.map(|room| room - grew);
        state.files.insert(
            path.to_owned(),
            File {
                current: kept.to_vec(),
                synced: kept.to_vec(),
            },
        );
        if kept.len() < bytes.len() {
            state.refused += 1;
            state.refused_files += 1;
            return Err("No space left on device (os error 28)".to_owned());
        }
        Ok(())
    }
    /// A file's current image. Empty if it does not exist.
    #[must_use]
    pub fn read(&self, path: &str) -> Vec<u8> {
        let mut state = self.inner.lock();
        state.reads += 1;
        if state.tearing_reads && state.files.contains_key(path) {
            state.torn_reads += 1;
            return vec![];
        }
        state
            .files
            .get(path)
            .map_or_else(Vec::new, |f| f.current.clone())
    }
    /// Read a log through the same read faults as SQLite. A missing file
    /// and a refused or torn read have different outcomes.
    pub fn try_read(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let mut state = self.inner.lock();
        if state.reads_fail || std::mem::take(&mut state.next_read_refused) {
            state.failed_reads += 1;
            return Err(format!("reading {path}: disk refused"));
        }
        state.reads += 1;
        if state.tearing_reads && state.files.contains_key(path) {
            state.torn_reads += 1;
            return Err(format!("reading {path}: torn read"));
        }
        Ok(state.files.get(path).map(|f| f.current.clone()))
    }
    /// A file's current image as an observer of the disk reads it, outside every handle and every connection: no read
    /// is counted and no fault is taken (v2's own patch, decision 217). Empty if it does not exist.
    #[must_use]
    pub fn image(&self, path: &str) -> Vec<u8> {
        self.inner
            .lock()
            .files
            .get(path)
            .map_or_else(Vec::new, |f| f.current.clone())
    }
    /// Whether a file's current image is these bytes, as [`Self::image`] reads it, with no copy made and nothing
    /// counted: what does not exist is empty (v2's own patch, decision 217).
    #[must_use]
    pub fn image_is(&self, path: &str, bytes: &[u8]) -> bool {
        self.inner
            .lock()
            .files
            .get(path)
            .map_or(bytes.is_empty(), |f| f.current == bytes)
    }
    /// How many changes have reached this disk's files: every write, truncate, sync, file made or deleted through a
    /// handle ([`Self::writes`]), and every change made to the files whole. While it stays the same, no file has changed,
    /// so an observer that read a file when it was this needs no new look at that file (v2's own patch, decision 217).
    /// A file a handle deletes on its close is not counted: SQLite opens only its temporary files so (a statement's
    /// journal, a sort's spill), never a database or its log.
    #[must_use]
    pub fn changes(&self) -> u64 {
        let state = self.inner.lock();
        state.writes + state.changed_whole
    }
    /// How a read of a file would go wrong now, if it would: the disk failing reads ([`Self::fail_reads`]), tearing them
    /// ([`Self::tear_reads`]) or refusing the next ([`Self::refuse_next_read`]). Read as an observer reads it, with
    /// nothing taken and nothing counted (v2's own patch, decision 217).
    #[must_use]
    pub fn reads_go_wrong(&self) -> Option<ReadGoesWrong> {
        let state = self.inner.lock();
        if state.reads_fail {
            Some(ReadGoesWrong::Fails)
        } else if state.next_read_refused {
            Some(ReadGoesWrong::Refused)
        } else if state.tearing_reads {
            Some(ReadGoesWrong::Tears)
        } else {
            None
        }
    }
    /// Replace a file, durably.
    pub fn write(&self, path: &str, bytes: &[u8]) {
        let mut state = self.inner.lock();
        state.changed_whole += 1;
        state.files.insert(
            path.to_owned(),
            File {
                current: bytes.to_vec(),
                synced: bytes.to_vec(),
            },
        );
    }
    /// Remove every file whose path starts with `prefix`.
    pub fn remove_all(&self, prefix: &str) {
        let mut state = self.inner.lock();
        state.changed_whole += 1;
        state.files.retain(|path, _| !path.starts_with(prefix));
    }
    /// Every file's path, in order.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        self.inner.lock().files.keys().cloned().collect()
    }
    /// A hash of every file's name and current image. Same schedule, same hash.
    #[must_use]
    pub fn content_hash(&self) -> u64 {
        let state = self.inner.lock();
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut add = |bytes: &[u8]| {
            for b in bytes {
                hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for (path, file) in &state.files {
            add(path.as_bytes());
            add(&(file.current.len() as u64).to_le_bytes());
            add(&file.current);
        }
        hash
    }
}

/// One more change lands, if the disk has any left. The first it has not fails with every open handle,
/// and so does any after that until someone hears of it.
fn spend_write(state: &mut State) -> bool {
    if state.ran_out {
        return false;
    }
    match state.writes_left {
        Some(0) => {
            fail_handles(state);
            state.ran_out = true;
            false
        }
        left => {
            state.writes_left = left.map(|left| left - 1);
            state.writes += 1;
            true
        }
    }
}

fn fail_handles(state: &mut State) {
    state.writes_left = None;
    state.generation += 1;
    state.open_handles = 0;
    state.locks.clear();
    let shm = std::mem::take(&mut state.shm);
    state.retired.extend(shm.into_values());
}

fn surviving_image(file: &File, chooser: &ScopedRng) -> Vec<u8> {
    let File { current, synced } = file;
    let mut image = synced.clone();
    // Whether a file's length change reached the disk is a choice of its own.
    let keep_length = chooser.below(2) == 0;
    let longest = current.len().max(synced.len());
    let mut kept_to = 0;
    for start in (0..longest).step_by(SECTOR) {
        let end = (start + SECTOR).min(longest);
        let new = current.get(start..end.min(current.len())).unwrap_or(&[]);
        let old = synced.get(start..end.min(synced.len())).unwrap_or(&[]);
        if new == old || chooser.below(2) == 0 {
            continue;
        }
        if image.len() < start + new.len() {
            image.resize(start + new.len(), 0);
        }
        image[start..start + new.len()].copy_from_slice(new);
        kept_to = start + new.len();
    }
    if keep_length && current.len() < image.len() {
        image.truncate(current.len().max(kept_to));
    }
    image
}

/// Holds the process's one simulator run. Dropping it allows the next.
#[derive(Debug)]
pub struct RunGuard(());

impl Drop for RunGuard {
    fn drop(&mut self) {
        RUN_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// A clock for the default VFS. Connections on a [`SimDisk`] never read it.
#[derive(Debug)]
struct NoClock;
impl Clock for NoClock {
    fn monotonic(&self) -> Duration {
        Duration::ZERO
    }
    fn now(&self) -> SystemTime {
        UNIX_EPOCH
    }
}

/// Start a run: seed SQLite's random generator from `seed`. Fails while another run
/// holds its [`RunGuard`], because the two would share the generator.
pub fn begin_run(seed: u64) -> Result<RunGuard, String> {
    if RUN_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err(
            "another simulator run is active in this process; SQLite's random generator is \
             process-wide, so run simulator tests with --test-threads=1"
                .into(),
        );
    }
    let guard = RunGuard(());
    SimDisk::registered(DEFAULT_VFS, seed, Arc::new(NoClock), true);
    // SAFETY: a zero count with a null buffer is SQLite's documented reset, and the
    // next draw seeds itself from the default VFS registered just above.
    unsafe { ffi::sqlite3_randomness(0, std::ptr::null_mut()) };
    Ok(guard)
}

fn register(name: &str, slot: &'static Slot, default: bool) {
    let name = CString::new(name).expect("a VFS name has no NUL byte");
    let vfs = Box::new(ffi::sqlite3_vfs {
        iVersion: 2,
        szOsFile: c_int::try_from(size_of::<Handle>()).expect("a handle is small"),
        mxPathname: 512,
        pNext: std::ptr::null_mut(),
        zName: name.into_raw(),
        pAppData: std::ptr::from_ref(slot).cast_mut().cast(),
        xOpen: Some(v_open),
        xDelete: Some(v_delete),
        xAccess: Some(v_access),
        xFullPathname: Some(v_full_pathname),
        xDlOpen: None,
        xDlError: None,
        xDlSym: None,
        xDlClose: None,
        xRandomness: Some(v_randomness),
        xSleep: Some(v_sleep),
        xCurrentTime: Some(v_current_time),
        xGetLastError: Some(v_last_error),
        xCurrentTimeInt64: Some(v_current_time_ms),
        xSetSystemCall: None,
        xGetSystemCall: None,
        xNextSystemCall: None,
    });
    // SAFETY: the VFS object and its name are leaked, so they outlive every
    // connection, and the slot is 'static.
    let rc = unsafe { ffi::sqlite3_vfs_register(Box::into_raw(vfs), c_int::from(default)) };
    assert_eq!(rc, ffi::SQLITE_OK, "registering a VFS");
}

/// The file object SQLite allocates for us, `szOsFile` bytes. `base` must come first.
#[repr(C)]
struct Handle {
    base: ffi::sqlite3_file,
    disk: *const Inner,
    path: *mut String,
    id: u64,
    generation: u64,
    delete_on_close: bool,
}

/// SAFETY for all helpers below: SQLite passes back the pointers it was given.
unsafe fn handle<'a>(f: *mut ffi::sqlite3_file) -> &'a mut Handle {
    unsafe { &mut *f.cast::<Handle>() }
}
unsafe fn disk_of<'a>(h: &Handle) -> &'a Inner {
    unsafe { &*h.disk }
}
unsafe fn slot_of<'a>(v: *mut ffi::sqlite3_vfs) -> &'a Slot {
    unsafe { &*(*v).pAppData.cast::<Slot>() }
}
unsafe fn path_arg(name: *const c_char) -> String {
    unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned()
}

/// Run `f` on a handle's file, or fail if a fault came after the handle opened.
unsafe fn live<T>(
    f: *mut ffi::sqlite3_file,
    failed: T,
    body: impl FnOnce(&mut State, &str, u64) -> T,
) -> T {
    let h = unsafe { handle(f) };
    let disk = unsafe { disk_of(h) };
    let mut state = disk.lock();
    if h.generation != state.generation {
        return failed;
    }
    let path = unsafe { &*h.path };
    body(&mut state, path, h.id)
}

unsafe extern "C" fn x_close(f: *mut ffi::sqlite3_file) -> c_int {
    let h = unsafe { handle(f) };
    // SAFETY: open made these with into_raw, and SQLite calls close once.
    let path = unsafe { Box::from_raw(h.path) };
    let disk = unsafe { Arc::from_raw(h.disk) };
    {
        let mut state = disk.lock();
        if h.generation == state.generation {
            state.open_handles = state.open_handles.saturating_sub(1);
        }
        if h.generation == state.generation
            && let Some(locks) = state.locks.get_mut(&*path)
        {
            locks.remove(&h.id);
        }
        if h.delete_on_close {
            state.files.remove(&*path);
        }
    }
    unsafe { (*f).pMethods = std::ptr::null() };
    ffi::SQLITE_OK
}

unsafe extern "C" fn x_read(
    f: *mut ffi::sqlite3_file,
    buf: *mut c_void,
    amount: c_int,
    offset: i64,
) -> c_int {
    let out = unsafe { std::slice::from_raw_parts_mut(buf.cast::<u8>(), amount as usize) };
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, _| {
            if state.reads_fail || (amount == 4096 && std::mem::take(&mut state.refuse_sqlite_page))
            {
                state.failed_reads += 1;
                return ffi::SQLITE_IOERR_READ;
            }
            if state.next_read_refused {
                state.next_read_refused = false;
                state.failed_reads += 1;
                return ffi::SQLITE_PERM;
            }
            state.reads += 1;
            let torn = state.tearing_reads;
            state.torn_reads += u64::from(torn);
            let Some(file) = state.files.get(path) else {
                return ffi::SQLITE_IOERR;
            };
            let offset = offset as usize;
            let n = file.current.len().saturating_sub(offset).min(out.len());
            if n > 0 {
                out[..n].copy_from_slice(&file.current[offset..offset + n]);
            }
            out[n..].fill(0);
            if torn {
                out[n / 2..].fill(0);
                ffi::SQLITE_IOERR_READ
            } else if n == out.len() {
                ffi::SQLITE_OK
            } else {
                ffi::SQLITE_IOERR_SHORT_READ
            }
        })
    }
}

unsafe extern "C" fn x_write(
    f: *mut ffi::sqlite3_file,
    buf: *const c_void,
    amount: c_int,
    offset: i64,
) -> c_int {
    let src = unsafe { std::slice::from_raw_parts(buf.cast::<u8>(), amount as usize) };
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, _| {
            if offset == 0
                && src.starts_with(b"SQLite format 3")
                && std::mem::take(&mut state.refuse_header_write)
            {
                return ffi::SQLITE_IOERR_WRITE;
            }
            if state.full {
                state.refused_writes += 1;
                return ffi::SQLITE_FULL;
            }
            if !spend_write(state) {
                return ffi::SQLITE_IOERR;
            }
            let room = state.room;
            let Some(file) = state.files.get_mut(path) else {
                return ffi::SQLITE_IOERR;
            };
            let start = offset as usize;
            let held = file.current.len();
            let wanted = start + src.len();
            let end = room.map_or(wanted, |room| wanted.min(held + room));
            if end > start {
                if held < end {
                    file.current.resize(end, 0);
                }
                file.current[start..end].copy_from_slice(&src[..end - start]);
            }
            let grew = file.current.len() - held;
            state.room = room.map(|room| room - grew);
            if end < wanted {
                state.refused += 1;
                return ffi::SQLITE_FULL;
            }
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_truncate(f: *mut ffi::sqlite3_file, size: i64) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, _| {
            if !spend_write(state) {
                return ffi::SQLITE_IOERR;
            }
            if let Some(file) = state.files.get_mut(path) {
                file.current.truncate(size as usize);
            }
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_sync(f: *mut ffi::sqlite3_file, _flags: c_int) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, _| {
            if !spend_write(state) {
                return ffi::SQLITE_IOERR;
            }
            if state.lose_syncs {
                let new_bytes = state.files.get(path).is_some_and(|f| f.current != f.synced);
                state.lost_syncs += u64::from(new_bytes);
            } else if let Some(file) = state.files.get_mut(path) {
                file.synced.clone_from(&file.current);
            }
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_file_size(f: *mut ffi::sqlite3_file, out: *mut i64) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, _| {
            let size = state.files.get(path).map_or(0, |file| file.current.len());
            *out = size as i64;
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_lock(f: *mut ffi::sqlite3_file, level: c_int) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, id| {
            let locks = state.locks.entry(path.to_owned()).or_default();
            let mut others = locks.iter().filter(|(h, _)| **h != id).map(|(_, l)| *l);
            let blocked = match level {
                ffi::SQLITE_LOCK_SHARED => others.any(|l| l >= ffi::SQLITE_LOCK_PENDING),
                ffi::SQLITE_LOCK_RESERVED => others.any(|l| l >= ffi::SQLITE_LOCK_RESERVED),
                _ => others.any(|l| l >= ffi::SQLITE_LOCK_SHARED),
            };
            if blocked {
                return ffi::SQLITE_BUSY;
            }
            locks.insert(id, level);
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_unlock(f: *mut ffi::sqlite3_file, level: c_int) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_OK, |state, path, id| {
            let locks = state.locks.entry(path.to_owned()).or_default();
            if level == ffi::SQLITE_LOCK_NONE {
                locks.remove(&id);
            } else {
                locks.insert(id, level);
            }
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_check_reserved(f: *mut ffi::sqlite3_file, out: *mut c_int) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, id| {
            let held = state.locks.get(path).is_some_and(|locks| {
                locks
                    .iter()
                    .any(|(h, l)| *h != id && *l >= ffi::SQLITE_LOCK_RESERVED)
            });
            *out = c_int::from(held);
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_file_control(
    _f: *mut ffi::sqlite3_file,
    _op: c_int,
    _arg: *mut c_void,
) -> c_int {
    ffi::SQLITE_NOTFOUND
}

unsafe extern "C" fn x_sector_size(_f: *mut ffi::sqlite3_file) -> c_int {
    SECTOR as c_int
}

unsafe extern "C" fn x_device_characteristics(_f: *mut ffi::sqlite3_file) -> c_int {
    0
}

unsafe extern "C" fn x_shm_map(
    f: *mut ffi::sqlite3_file,
    page: c_int,
    size: c_int,
    extend: c_int,
    out: *mut *mut c_void,
) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_IOERR, |state, path, id| {
            let charged = state.shm.get(path).is_some_and(|shm| shm.charged);
            if !charged {
                // The first map opens the file of shared memory, and an open past a full table fails as any
                // other does.
                if state
                    .open_files_most
                    .is_some_and(|most| state.open_handles >= most)
                {
                    state.refused_opens += 1;
                    return ffi::SQLITE_CANTOPEN;
                }
                state.open_handles += 1;
                state.open_handles_most = state.open_handles_most.max(state.open_handles);
            }
            let shm = state.shm.entry(path.to_owned()).or_default();
            shm.charged = true;
            shm.mappers.insert(id);
            while extend != 0 && shm.regions.len() <= page as usize {
                shm.regions
                    .push(vec![0_u8; size as usize].into_boxed_slice());
            }
            *out = shm
                .regions
                .get_mut(page as usize)
                .map_or(std::ptr::null_mut(), |r| r.as_mut_ptr().cast());
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_shm_lock(
    f: *mut ffi::sqlite3_file,
    offset: c_int,
    n: c_int,
    flags: c_int,
) -> c_int {
    let failed = if flags & SHM_UNLOCK != 0 {
        ffi::SQLITE_OK
    } else {
        ffi::SQLITE_IOERR
    };
    unsafe {
        live(f, failed, |state, path, id| {
            let shm = state.shm.entry(path.to_owned()).or_default();
            let slots = offset as usize..(offset + n) as usize;
            let shared = flags & SHM_SHARED != 0;
            if flags & SHM_LOCK != 0 {
                for slot in slots.clone() {
                    let other_exclusive = shm.exclusive[slot].is_some_and(|h| h != id);
                    let other_shared = shm.shared[slot].iter().any(|h| *h != id);
                    if other_exclusive || (flags & SHM_EXCLUSIVE != 0 && other_shared) {
                        return ffi::SQLITE_BUSY;
                    }
                }
                for slot in slots {
                    if shared {
                        shm.shared[slot].insert(id);
                    } else {
                        shm.exclusive[slot] = Some(id);
                    }
                }
            } else {
                for slot in slots {
                    if shared {
                        shm.shared[slot].remove(&id);
                    } else if shm.exclusive[slot] == Some(id) {
                        shm.exclusive[slot] = None;
                    }
                }
            }
            ffi::SQLITE_OK
        })
    }
}

unsafe extern "C" fn x_shm_barrier(_f: *mut ffi::sqlite3_file) {}

unsafe extern "C" fn x_shm_unmap(f: *mut ffi::sqlite3_file, delete: c_int) -> c_int {
    unsafe {
        live(f, ffi::SQLITE_OK, |state, path, id| {
            let last = state.shm.get_mut(path).is_some_and(|shm| {
                shm.mappers.remove(&id);
                shm.mappers.is_empty()
            });
            if (delete != 0 || last)
                && let Some(shm) = state.shm.remove(path)
            {
                if shm.charged {
                    state.open_handles = state.open_handles.saturating_sub(1);
                }
                // Another handle on this file may still hold pointers into it.
                state.retired.push(shm);
            }
            ffi::SQLITE_OK
        })
    }
}

static METHODS: ffi::sqlite3_io_methods = ffi::sqlite3_io_methods {
    iVersion: 2,
    xClose: Some(x_close),
    xRead: Some(x_read),
    xWrite: Some(x_write),
    xTruncate: Some(x_truncate),
    xSync: Some(x_sync),
    xFileSize: Some(x_file_size),
    xLock: Some(x_lock),
    xUnlock: Some(x_unlock),
    xCheckReservedLock: Some(x_check_reserved),
    xFileControl: Some(x_file_control),
    xSectorSize: Some(x_sector_size),
    xDeviceCharacteristics: Some(x_device_characteristics),
    xShmMap: Some(x_shm_map),
    xShmLock: Some(x_shm_lock),
    xShmBarrier: Some(x_shm_barrier),
    xShmUnmap: Some(x_shm_unmap),
    xFetch: None,
    xUnfetch: None,
};

unsafe extern "C" fn v_open(
    v: *mut ffi::sqlite3_vfs,
    name: ffi::sqlite3_filename,
    f: *mut ffi::sqlite3_file,
    flags: c_int,
    out: *mut c_int,
) -> c_int {
    unsafe { (*f).pMethods = std::ptr::null() };
    let Some(disk) = unsafe { slot_of(v) }.current() else {
        return ffi::SQLITE_CANTOPEN;
    };
    let (path, id, generation) = {
        let mut state = disk.lock();
        let path = if name.is_null() {
            state.next_temp += 1;
            format!("/temp/{}", state.next_temp)
        } else {
            unsafe { path_arg(name) }
        };
        let exists = state.files.contains_key(&path);
        if !exists && flags & ffi::SQLITE_OPEN_CREATE == 0 {
            return ffi::SQLITE_CANTOPEN;
        }
        // A real disk's open of a path with a part past its limit fails, and SQLite reads that so.
        if !takes_name(&path) {
            return ffi::SQLITE_CANTOPEN;
        }
        if state
            .open_files_most
            .is_some_and(|most| state.open_handles >= most)
        {
            state.refused_opens += 1;
            return ffi::SQLITE_CANTOPEN;
        }
        if !exists && !spend_write(&mut state) {
            return ffi::SQLITE_CANTOPEN;
        }
        state.files.entry(path.clone()).or_default();
        state.open_handles += 1;
        state.open_handles_most = state.open_handles_most.max(state.open_handles);
        state.next_handle += 1;
        (path, state.next_handle, state.generation)
    };
    let h = f.cast::<Handle>();
    // SAFETY: SQLite allocated szOsFile bytes at f, and only pMethods is read until
    // this function returns. Close frees the two boxes.
    unsafe {
        std::ptr::addr_of_mut!((*h).disk).write(Arc::into_raw(disk));
        std::ptr::addr_of_mut!((*h).path).write(Box::into_raw(Box::new(path)));
        std::ptr::addr_of_mut!((*h).id).write(id);
        std::ptr::addr_of_mut!((*h).generation).write(generation);
        std::ptr::addr_of_mut!((*h).delete_on_close)
            .write(flags & ffi::SQLITE_OPEN_DELETEONCLOSE != 0);
        (*f).pMethods = &raw const METHODS;
        if !out.is_null() {
            *out = flags;
        }
    }
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_delete(
    v: *mut ffi::sqlite3_vfs,
    name: *const c_char,
    _sync: c_int,
) -> c_int {
    if let Some(disk) = unsafe { slot_of(v) }.current() {
        let mut state = disk.lock();
        if !spend_write(&mut state) {
            return ffi::SQLITE_IOERR_DELETE;
        }
        state.files.remove(&unsafe { path_arg(name) });
    }
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_access(
    v: *mut ffi::sqlite3_vfs,
    name: *const c_char,
    _flags: c_int,
    out: *mut c_int,
) -> c_int {
    let exists = unsafe { slot_of(v) }
        .current()
        .is_some_and(|disk| disk.lock().files.contains_key(&unsafe { path_arg(name) }));
    unsafe { *out = c_int::from(exists) };
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_full_pathname(
    _v: *mut ffi::sqlite3_vfs,
    name: *const c_char,
    n: c_int,
    out: *mut c_char,
) -> c_int {
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes_with_nul();
    if bytes.len() > n as usize {
        return ffi::SQLITE_CANTOPEN;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), out, bytes.len()) };
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_randomness(v: *mut ffi::sqlite3_vfs, n: c_int, out: *mut c_char) -> c_int {
    let buf = unsafe { std::slice::from_raw_parts_mut(out.cast::<u8>(), n as usize) };
    match unsafe { slot_of(v) }.current() {
        Some(disk) => disk.rng.fill_bytes(buf),
        None => buf.fill(0),
    }
    n
}

unsafe extern "C" fn v_sleep(_v: *mut ffi::sqlite3_vfs, microseconds: c_int) -> c_int {
    microseconds
}

unsafe extern "C" fn v_current_time(v: *mut ffi::sqlite3_vfs, out: *mut f64) -> c_int {
    let ms = unsafe { slot_of(v) }.current().map_or(0, |d| d.now_ms());
    unsafe { *out = ms as f64 / DAY_MS + UNIX_EPOCH_JULIAN_DAY };
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_current_time_ms(v: *mut ffi::sqlite3_vfs, out: *mut i64) -> c_int {
    let ms = unsafe { slot_of(v) }.current().map_or(0, |d| d.now_ms());
    unsafe { *out = ms + UNIX_EPOCH_JULIAN_MS };
    ffi::SQLITE_OK
}

unsafe extern "C" fn v_last_error(
    _v: *mut ffi::sqlite3_vfs,
    _n: c_int,
    _out: *mut c_char,
) -> c_int {
    0
}
