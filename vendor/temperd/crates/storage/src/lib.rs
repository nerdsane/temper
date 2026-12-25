//! Actor storage: one SQLite file per actor on the owner's disk, streamed to the
//! bucket as an ordered history that any node can rebuild the database from.
//!
//! - [`core::Storage`] decides what happens next. It does no I/O and reads no clock.
//! - [`db::ActorDb`] is the real SQLite database and the capturer that copies
//!   commits out of its write-ahead log.
//! - [`local::LocalActors`] holds the databases on one node, and does the file work
//!   [`node::Node`] asks for.
//! - [`ltx`] is the change file format, which is LTX, and `wal` reads SQLite's log.
//! - [`node::Node`] joins this crate's core to the ownership core, for one process.
pub mod core;
pub mod db;
pub mod failure;
pub mod local;
pub mod ltx;
mod lz4_block;
pub mod names;
pub mod node;
pub mod old_epochs;
/// Public so that an observer of a node's disk reads which frames of a log count by these rules (v2's own patch,
/// decision 217).
pub mod wal;
pub mod written;

/// The most files one loaded actor's database holds open: its writer, its reader and its checkpointer each hold the
/// database and its log, and the three share one file of shared memory, 7 at rest (docs/execution.md measured 70,024
/// files for 10,000 loaded actors); while a new database is made a log-keeping one, SQLite also holds its rollback
/// journal open, so 8 at once. A node sizes how many actors it keeps loaded by this (v2's own patch, W-kernel-a).
pub const FILES_PER_LOADED_ACTOR: u64 = 8;

/// Whether writing commits reclaim free SQLite pages. Existing databases
/// without pointer maps are never converted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vacuum {
    #[default]
    Off,
    /// Create new databases with pointer maps and reclaim up to 16 pages per write.
    Incremental,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Upload a fresh snapshot after this many change files.
    pub snapshot_files: u64,
    /// Or after this many bytes of change files.
    pub snapshot_bytes: u64,
    /// The capturer checkpoints when the log reaches this many pages.
    pub checkpoint_pages: usize,
    /// Or when this long has passed since its last checkpoint.
    pub checkpoint_ms: u64,
    /// A transaction that would grow the database past this fails, as `failure::FailureKind::AtItsCap`. Storage counts
    /// the pages itself, after each statement that writes and before the commit. A database already larger when it is
    /// opened may not grow past the size it has.
    pub max_db_bytes: u64,
    /// SQLite's own page cap, which bounds what one statement can write before storage counts. What meets it is
    /// `failure::FailureKind::DiskRefused`. It never bounds a database below `max_db_bytes`.
    pub sqlite_max_db_bytes: u64,
    pub retry_base_ms: u64,
    pub retry_max_ms: u64,
    /// The ownership core's timeouts. A storage request's limit starts from its request time.
    pub timing: temperd_ownership::Timing,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            snapshot_files: 256,
            snapshot_bytes: 32 << 20,
            checkpoint_pages: 1000,
            checkpoint_ms: 60_000,
            max_db_bytes: 256 << 20,
            sqlite_max_db_bytes: 512 << 20,
            retry_base_ms: 100,
            retry_max_ms: 5_000,
            timing: temperd_ownership::Timing::default(),
        }
    }
}
