//! Everything an actor's store holds beyond its log (S-LOG-04). Audit, history, analytics, telemetry about
//! moves, effect delivery state and dedup lookups are read models over the log, so a row of one is what a
//! commit gives, and folding the log gives every such row back. History and audit read the log itself. The one
//! row kept is [`TAIL_FROM`], which says from which position a read of the log's end starts, so that a start reads
//! the log since then and not its history (S-CLUSTER-06). It holds a position and no fact, so nothing it could say
//! changes what any read answers: a read that does not find its record after it folds the whole log.
//!
//! A unit that keeps a read model in rows says in [`rows_of`] what the commit at a position adds to it. Every commit's
//! transaction stores those rows, by the one line in [`store_rows_of`], so a row of one is there exactly when its
//! commit is. A row's key is built from that position and nothing a commit holds, since what a commit holds is a
//! caller's text, and two values of it could make one key (C-03).
//!
//! `checks/49-one-log-schema` refuses any other write to an actor's rows, in this file or out of it, so a row
//! that no commit gives, such as a delivery's state written after its commit, fails it.

use alloc::vec;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::limits::LOG_TAIL_COMMITS;

use crate::log::Reader;
use crate::{MachineError, Row, Txn};

/// The row that says from which position of the log a read of its end starts.
pub const TAIL_FROM: &[u8] = b"tail-from";

/// The read-model rows the commit at this position adds to its actor's store: one commit in every
/// [`LOG_TAIL_COMMITS`] moves where a read of the log's end starts.
#[must_use]
pub fn rows_of(position: u64) -> Vec<Row> {
    if position == 0 || position.checked_rem(LOG_TAIL_COMMITS.value().0) != Some(0) {
        return Vec::new();
    }
    let mut value = Vec::new();
    position.encode(&mut value);
    vec![(TAIL_FROM.to_vec(), value)]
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
pub(crate) fn store_rows_of(at: u64, txn: &mut impl Txn) -> Result<(), MachineError> {
    rows_of(at).iter().try_for_each(|(key, value)| txn.put(key, value))
}
