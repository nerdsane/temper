//! Everything an actor's store holds beyond its log (S-LOG-04). Audit, history, analytics, telemetry about
//! moves, effect delivery state and dedup lookups are read models over the log, so a row of one is what a
//! commit gives, and folding the log gives every such row back. No row of one is kept yet: history and
//! audit read the log itself.
//!
//! A unit that keeps a read model in rows says here what a commit adds to it and stores those rows from this
//! file, in the commit's transaction. `checks/49-one-log-schema` holds an actor's rows to what this says, and
//! refuses a row written anywhere else, so a second journal beside the commit fails it.

use alloc::vec::Vec;

use crate::Row;
use crate::commit::CommitRecord;

/// The read-model rows this commit adds to its actor's store.
pub fn rows_of(_commit: &CommitRecord) -> Vec<Row> {
    Vec::new()
}
