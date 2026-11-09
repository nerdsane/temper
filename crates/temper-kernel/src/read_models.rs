//! Everything an actor's store holds beyond its log (S-LOG-04). Audit, history, analytics, telemetry about
//! moves, effect delivery state and dedup lookups are read models over the log, so a row of one is what a
//! commit gives, and folding the log gives every such row back. No row of one is kept yet: history and
//! audit read the log itself.
//!
//! A unit that keeps a read model in rows says in [`rows_of`] what a commit adds to it. Every commit's
//! transaction stores those rows, by the one line in [`store_rows_of`], so a row of one is there exactly when
//! its commit is.
//!
//! `checks/49-one-log-schema` refuses any other write to an actor's rows, in this file or out of it, so a row
//! that no commit gives, such as a delivery's state written after its commit, fails it.

use alloc::vec::Vec;

use crate::commit::CommitRecord;
use crate::{MachineError, Row, Txn};

/// The read-model rows this commit adds to its actor's store.
pub fn rows_of(_commit: &CommitRecord) -> Vec<Row> {
    Vec::new()
}

/// Stores what this commit adds to its actor's read models, in the commit's own transaction.
pub(crate) fn store_rows_of(commit: &CommitRecord, txn: &mut impl Txn) -> Result<(), MachineError> {
    rows_of(commit).iter().try_for_each(|(key, value)| txn.put(key, value))
}
