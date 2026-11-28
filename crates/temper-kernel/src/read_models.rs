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

use crate::log::{Reader, key_under};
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
    let keys = keys_of(position, usize::from(checkpoint.is_some()));
    keys.iter()
        .map(|key| (key.clone(), row_at(position, key, checkpoint)))
        .collect()
}

/// The keys of those rows, from the position and how many checkpoints the commit stores alone, so a key never holds
/// what a commit holds and the checkpoint is only ever a row's value (C-03). The count is a number, not a `bool`,
/// because 45-app-input takes only a number for a value that carries no text.
fn keys_of(position: u64, checkpoints: usize) -> Vec<Vec<u8>> {
    let tail = position != 0 && position.checked_rem(LOG_TAIL_COMMITS.value().0) == Some(0);
    let tail = tail.then(|| TAIL_FROM.to_vec());
    tail.into_iter()
        .chain((checkpoints > 0).then(|| checkpoint_key(position)))
        .collect()
}

/// The row under one of those keys: where a read of the log's end starts, or else the checkpoint.
fn row_at(position: u64, key: &[u8], checkpoint: Option<&[u8]>) -> Vec<u8> {
    let tail = (key == TAIL_FROM).then(|| position.to_be_bytes().to_vec());
    tail.unwrap_or_else(|| checkpoint.unwrap_or_default().to_vec())
}

/// The latest checkpoint of this actor's log, its row, which names its own position, if it has one. A commit that stores
/// one takes out the one before it, so there is at most one.
pub(crate) fn latest_checkpoint(txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
    let mut first = txn.list(CHECKPOINT_PREFIX, b"", 1)?;
    Ok(first.pop().map(|(_, row)| row))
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
    // A loop and not a closure: 45-app-input takes what a closure is handed to hold all it captures, `kept` among it.
    for key in keys_of(at, usize::from(kept.is_some())) {
        txn.put(&key, &row_at(at, &key, kept))?;
    }
    Ok(())
}
