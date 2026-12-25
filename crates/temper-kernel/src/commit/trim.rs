//! What a record actor's checkpoint takes out of its store, and when (S-LOG-10; t-v2-delete-starts-a-file).
//!
//! A checkpoint holds the fold of the log as of its commit, so the commits before it are no fold's, and the checkpoints
//! before it no read's: they go. A checkpoint is a read model, so an earlier one goes at once. A commit is a fact, which
//! S-LOG-10 keeps in the store's files on the bucket, and a file holds only the newest version of each page, with the
//! commits made while one uploads sharing the next: a commit row taken out before any file holds it is in none. So the
//! commits before a checkpoint go only once a file this holder stored holds every one of them. Every one was written by
//! the store's last commit before the checkpoint's own (`InFiles::last` then), so that number is all a checkpoint has to
//! wait for: at once if a file already holds the database through it, or else under the checkpoint's wait
//! ([`TRIM_WAIT_PREFIX`]), a read-model row its own commit stores. Every later commit of the actor takes out the
//! commits before the latest checkpoint whose wait a stored file now meets, with that wait and every one before it.
//!
//! The number is the store's own count of its commits, which a restore carries in the database itself, so a wait read
//! after a restore means what it meant when written; and it is met only by files the holder that reads it stored
//! (`InFiles::stored`), so nothing goes on the word of a holder that is gone. A log a release before this one left has
//! no wait: that release took the log before each checkpoint out at once, so all a later checkpoint has to wait for is
//! its own.
//!
//! A checkpoint whose commits wait tells its node how many of them the trim before this gate took out there
//! (`Missed::TrimWaited`), which its node says once an hour by app: the loss the gate keeps from happening, at most.
//!
//! An app's index takes out its log at each checkpoint at once, since nothing a view drops is a fact. A log of facts
//! that keeps checkpoints of its own takes its log out by the same two calls: [`at_checkpoint`] in the commit that
//! stores one, its answer stored as that commit's wait, and [`when_held`] on every commit.

use super::index::taken_out_before;
use crate::log::{LOG_PREFIX, Reader, log_key};
use crate::read_models::{CHECKPOINT_PREFIX, TRIM_WAIT_PREFIX, checkpoint_key, trim_wait_key};
use crate::{MachineError, Txn};

/// A checkpoint's commits kept for a file to hold them.
pub(super) struct Wait {
    /// The store's last commit before the checkpoint's own, which its wait's row names.
    pub(super) on: u64,
    /// The commits a checkpoint took out before this gate, here those since the checkpoint before (or since the log's
    /// first): the trim this one waits in place of, which took them out while no file this holder stored held the
    /// newest. At most this many were in no file, so lost to it (`Missed::TrimWaited`).
    pub(super) rows: u64,
}

/// In the commit that stores a checkpoint at `position`: every checkpoint before it goes, and every commit before it
/// too if a file holds them all, with every wait before it. Else the commits wait, and this is what for.
pub(super) fn at_checkpoint(position: u64, txn: &mut impl Txn) -> Result<Option<Wait>, MachineError> {
    let checkpoint_before = txn.list(CHECKPOINT_PREFIX, b"", 1)?;
    taken_out_before(CHECKPOINT_PREFIX, &checkpoint_key(position), txn)?;
    let before = txn.list(LOG_PREFIX, b"", 1)?;
    let Some((first, _)) = before.first().filter(|(key, _)| *key < log_key(position)) else {
        return Ok(None);
    };
    let in_files = txn.in_files()?;
    if in_files.holds(in_files.last) {
        taken_out_before(LOG_PREFIX, &log_key(position), txn)?;
        taken_out_before(TRIM_WAIT_PREFIX, &trim_wait_key(position), txn)?;
        return Ok(None);
    }
    let mut since = position_of(LOG_PREFIX, first)?;
    if let Some((key, _)) = checkpoint_before.first() {
        since = since.max(position_of(CHECKPOINT_PREFIX, key)?);
    }
    Ok(Some(Wait {
        on: in_files.last,
        rows: position.saturating_sub(since),
    }))
}

/// On every commit of a record actor: the commits before the latest checkpoint whose wait a stored file now meets go,
/// with that wait and every one before it. A wait is met in order, since a later checkpoint's waits on a later commit.
pub(super) fn when_held(txn: &mut impl Txn) -> Result<(), MachineError> {
    let oldest = txn.list(TRIM_WAIT_PREFIX, b"", 1)?;
    let Some((_, oldest)) = oldest.first() else {
        return Ok(());
    };
    let in_files = txn.in_files()?;
    if !in_files.holds(waits_on(oldest)?) {
        return Ok(());
    }
    // A wait is met: every wait is read once, here, and those met go with the commits below them.
    let waits = txn.list(TRIM_WAIT_PREFIX, b"", usize::MAX)?;
    let mut met = None;
    for (key, row) in &waits {
        if !in_files.holds(waits_on(row)?) {
            break;
        }
        met = Some(key);
    }
    let Some(key) = met else {
        return Ok(());
    };
    let position = position_of(TRIM_WAIT_PREFIX, key)?;
    taken_out_before(LOG_PREFIX, &log_key(position), txn)?;
    let mut through = key.clone();
    through.push(0);
    taken_out_before(TRIM_WAIT_PREFIX, &through, txn)
}

/// The store's commit a wait's row names.
fn waits_on(row: &[u8]) -> Result<u64, MachineError> {
    let mut reader = Reader::over(row);
    let last = reader.number()?;
    reader.finished()?;
    Ok(last)
}

/// The position a key under `prefix` names: a commit's, a checkpoint's or a wait's checkpoint's.
fn position_of(prefix: &[u8], key: &[u8]) -> Result<u64, MachineError> {
    let digits = key.strip_prefix(prefix).unwrap_or_default();
    let position = core::str::from_utf8(digits).ok().and_then(|digits| digits.parse().ok());
    position.ok_or_else(|| MachineError(alloc::format!("a key names no position: {key:?}")))
}
