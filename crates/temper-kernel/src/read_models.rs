//! Everything an actor's store holds beyond its log (S-LOG-04). Audit, history, analytics, telemetry about
//! moves, effect delivery state and dedup lookups are read models over the log, so a row of one is what a
//! commit gives, and folding the log gives every such row back. History and audit read the log itself. Two rows are
//! kept. [`TAIL_FROM`] says from which position a read of the log's end starts, so that a start reads the log since
//! then and not its history (S-CLUSTER-06). It holds a position and no fact, so nothing it could say changes what any
//! read answers: a read that does not find its record after it folds the whole log. And a record actor's latest
//! checkpoint, under [`CHECKPOINT_PREFIX`] and its commit's position: the fold of the log as of that commit, which its
//! commit gives as folding the log to there gives it, and from which every fold of the log starts, since the commit that
//! stored it took out every commit before it (S-LOG-10, `commit/checkpoint.rs`).
//!
//! A unit that keeps a read model in rows says in [`rows_of`] what the commit at a position adds to it. Every commit's
//! transaction stores those rows, by the one line in [`store_rows_of`], so a row of one is there exactly when its
//! commit is. A row's key is built from that position and nothing a commit holds, since what a commit holds is a
//! caller's text, and two values of it could make one key (C-03).
//!
//! `checks/49-one-log-schema` refuses any other write to an actor's rows, in this file or out of it, so a row
//! that no commit gives, such as a delivery's state written after its commit, fails it.

use alloc::vec::Vec;

use temper_ir::limits::{LOG_TAIL_COMMITS, POSITION_DIGITS};

use crate::log::{LOG_PREFIX, Reader, key_under, log_key};
use crate::{MachineError, Row, Txn};

/// The row that says from which position of the log a read of its end starts.
pub const TAIL_FROM: &[u8] = b"tail-from";

/// Every row of a record actor's checkpoint starts with this, and its position follows it.
pub const CHECKPOINT_PREFIX: &[u8] = b"checkpoint/";

/// The key of the checkpoint of the log as of the commit at this position, built from the position alone (C-03).
#[must_use]
pub fn checkpoint_key(position: u64) -> Vec<u8> {
    key_under(CHECKPOINT_PREFIX, position, POSITION_DIGITS.value().0)
}

/// The read-model rows the commit at this position adds to its actor's store: one commit in every
/// [`LOG_TAIL_COMMITS`] moves where a read of the log's end starts, and, from a commit that is a record actor's
/// checkpoint, that checkpoint.
#[must_use]
pub fn rows_of(position: u64, checkpoint: Option<&[u8]>) -> Vec<Row> {
    let mut rows = Vec::new();
    if position != 0 && position.checked_rem(LOG_TAIL_COMMITS.value().0) == Some(0) {
        rows.push((TAIL_FROM.to_vec(), position.to_be_bytes().to_vec()));
    }
    if let Some(checkpoint) = checkpoint {
        rows.push((checkpoint_key(position), checkpoint.to_vec()));
    }
    rows
}

/// The latest checkpoint of this actor's log, its position and its row, if it has one. A commit that stores one takes
/// out the one before it, so there is at most one.
pub(crate) fn latest_checkpoint(txn: &mut impl Txn) -> Result<Option<(u64, Vec<u8>)>, MachineError> {
    let Some((key, row)) = txn.list(CHECKPOINT_PREFIX, b"", 1)?.into_iter().next() else {
        return Ok(None);
    };
    let digits = key.get(CHECKPOINT_PREFIX.len()..).unwrap_or_default();
    let position = core::str::from_utf8(digits)
        .ok()
        .and_then(|digits| digits.parse::<u64>().ok())
        .ok_or_else(|| MachineError(alloc::string::String::from("a checkpoint's key names no position")))?;
    Ok(Some((position, row)))
}

/// Every commit of this actor's log before this position, and every checkpoint before it, taken out, one row at a time
/// from the first, so no more than one row is read at once however long the log has grown: what a commit that is a
/// checkpoint does before its own row goes in, so the rows it takes out give it their room in a database at its cap. With
/// nothing before the position, as at most commits, it costs one ask of the store for each prefix's first row, never a
/// scan. An app's index, whose checkpoints are commits of its log, takes its log out the same way (`index`).
pub(crate) fn taken_out_before(position: u64, txn: &mut impl Txn) -> Result<(), MachineError> {
    for (prefix, end) in [
        (LOG_PREFIX, log_key(position)),
        (CHECKPOINT_PREFIX, checkpoint_key(position)),
    ] {
        loop {
            let first = txn.list(prefix, b"", 1)?.into_iter().next();
            let Some((key, _)) = first.filter(|(key, _)| *key < end) else {
                break;
            };
            txn.delete(&key)?;
        }
    }
    Ok(())
}

/// The position a read of the log's end starts from: at most [`LOG_TAIL_COMMITS`] commits before the end.
pub(crate) fn tail_from(txn: &mut impl Txn) -> Result<u64, MachineError> {
    let Some(row) = txn.get(TAIL_FROM)? else {
        return Ok(0);
    };
    let mut reader = Reader::over(&row);
    let position = reader.number()?;
    reader.finished()?;
    Ok(position)
}

/// Stores what the commit at this position adds to its actor's read models, in the commit's own transaction.
pub(crate) fn store_rows_of(at: u64, kept: Option<&[u8]>, txn: &mut impl Txn) -> Result<(), MachineError> {
    rows_of(at, kept).iter().try_for_each(|(key, row)| txn.put(key, row))
}
