//! Everything an actor's store holds beyond its log (S-LOG-04). Audit, history, analytics, telemetry about
//! moves, effect delivery state and dedup lookups are read models over the log, so a row of one is what a
//! commit gives, and folding the log gives every such row back. History and audit read the log itself. Two rows are
//! kept. [`TAIL_FROM`] says from which position a read of the log's end starts, so that a start reads the log since
//! then and not its history (S-CLUSTER-06). It holds a position and no fact, so nothing it could say changes what any
//! read answers: a read that does not find its record after it folds the whole log. And a record actor's latest
//! checkpoint, under [`CHECKPOINT_PREFIX`] and its commit's position: the fold of the log as of that commit, which its
//! commit gives as folding the log to there gives it, and from which every fold of the log starts, since the commit that
//! stored it took out every commit before it (S-LOG-10, `commit/checkpoint.rs`). Or, when those commits are in no file
//! of its store yet, the checkpoint's wait, under [`TRIM_WAIT_PREFIX`] and its position: the store's last commit before
//! it, which, like [`TAIL_FROM`], holds no fact, and goes with the commits it waits for (`commit/trim.rs`).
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

/// Every row of a record actor's checkpoint whose log before it waits for a file starts with this, and the checkpoint's
/// position follows it (S-LOG-10, `commit/trim.rs`). Its row is the store's last commit before the checkpoint's: every
/// commit before the checkpoint wrote its row by then, so once a file holds the database through it they go.
pub const TRIM_WAIT_PREFIX: &[u8] = b"trim-wait/";

/// The key of the wait of the checkpoint at this position, built from the position alone (C-03).
#[must_use]
pub fn trim_wait_key(position: u64) -> Vec<u8> {
    key_under(TRIM_WAIT_PREFIX, position, POSITION_DIGITS.value().0)
}

/// Every row of a record actor's dedup buckets starts with this, and its bucket's number follows it: the entries still
/// inside the window whose keys fall in that bucket (`dedup::bucket_of`), each with the chain head at its commit, so a
/// move looks up one key in one row and never decodes them all.
pub const DEDUP_BUCKET_PREFIX: &[u8] = b"dedup/";

/// The digits of a bucket's number in its row's key: enough for every bucket below `DEDUP_BUCKETS`.
const BUCKET_DIGITS: u64 = 4;

/// The key of a dedup bucket's row, built from the bucket's number alone, a number below `DEDUP_BUCKETS` and
/// never a caller's text (C-03).
#[must_use]
pub fn dedup_bucket_key(bucket: u64) -> Vec<u8> {
    key_under(DEDUP_BUCKET_PREFIX, bucket, BUCKET_DIGITS)
}

/// What a record actor's commit that is due a checkpoint stores beside it: the checkpoint's row, and the whole new row
/// of each dedup bucket that the entries since the checkpoint before fall in, by the bucket's number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// The fold of the log as of this commit (S-LOG-10).
    pub checkpoint: Vec<u8>,
    /// Each dedup bucket this commit writes, by number, with its row (`commit::dedup_bucket_row`).
    pub buckets: Vec<(u64, Vec<u8>)>,
    /// The store's last commit before this one, when the commits before this checkpoint wait for a file to hold them
    /// before they are taken out (`commit/trim.rs`): its wait's row.
    pub waits_on: Option<u64>,
}

/// The read-model rows the commit at this position adds to its actor's store: one commit in every
/// [`LOG_TAIL_COMMITS`] moves where a read of the log's end starts, and, from a commit that is a record actor's
/// checkpoint, that checkpoint and the dedup buckets it writes.
#[must_use]
pub fn rows_of(position: u64, kept: Option<&Kept>) -> Vec<Row> {
    let keys = keys_of(position, usize::from(kept.is_some()), waits_of(kept));
    let rows = keys.iter().map(|key| (key.clone(), row_at(position, key, kept)));
    let buckets = kept.iter().flat_map(|kept| &kept.buckets);
    rows.chain(buckets.map(|(bucket, row)| (dedup_bucket_key(*bucket), row.clone())))
        .collect()
}

/// How many waits the commit stores: one if its checkpoint's commits wait for a file, else none.
const fn waits_of(kept: Option<&Kept>) -> usize {
    match kept {
        Some(Kept { waits_on: Some(_), .. }) => 1,
        _ => 0,
    }
}

/// The keys of those rows but the buckets', from the position and how many checkpoints and waits the commit stores
/// alone, so a key never holds what a commit holds and the checkpoint is only ever a row's value (C-03). The counts are
/// numbers, not `bool`s, because 45-app-input takes only a number for a value that carries no text.
fn keys_of(position: u64, checkpoints: usize, waits: usize) -> Vec<Vec<u8>> {
    let tail = position != 0 && position.checked_rem(LOG_TAIL_COMMITS.value().0) == Some(0);
    let tail = tail.then(|| TAIL_FROM.to_vec());
    tail.into_iter()
        .chain((checkpoints > 0).then(|| checkpoint_key(position)))
        .chain((waits > 0).then(|| trim_wait_key(position)))
        .collect()
}

/// The row under one of those keys: where a read of the log's end starts, a bucket's row, a wait's, or else the
/// checkpoint.
fn row_at(position: u64, key: &[u8], kept: Option<&Kept>) -> Vec<u8> {
    if key == TAIL_FROM {
        return position.to_be_bytes().to_vec();
    }
    let Some(kept) = kept else {
        return Vec::new();
    };
    if key.starts_with(TRIM_WAIT_PREFIX) {
        return kept.waits_on.unwrap_or_default().to_be_bytes().to_vec();
    }
    let bucket = kept.buckets.iter().find(|(bucket, _)| dedup_bucket_key(*bucket) == key);
    bucket.map_or_else(|| kept.checkpoint.clone(), |(_, row)| row.clone())
}

/// The latest checkpoint of this actor's log, its row, which names its own position, if it has one. A commit that stores
/// one takes out the one before it, so there is at most one, though the log before it may still wait for a file.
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
pub(crate) fn store_rows_of(at: u64, kept: Option<&Kept>, txn: &mut impl Txn) -> Result<(), MachineError> {
    // Each bucket's key here, from its number alone: 45-app-input takes a number, and not a list of them or what a
    // call made of one, for a value that carries no text (C-03).
    let mut buckets = Vec::new();
    for (bucket, _) in kept.map(|kept| kept.buckets.as_slice()).unwrap_or_default() {
        buckets.push(dedup_bucket_key(*bucket));
    }
    let checkpoints = usize::from(kept.is_some());
    let waits = waits_of(kept);
    // A loop and not a closure: 45-app-input takes what a closure is handed to hold all it captures, `kept` among it.
    for key in keys_of(at, checkpoints, waits).into_iter().chain(buckets) {
        txn.put(&key, &row_at(at, &key, kept))?;
    }
    Ok(())
}
