//! The journal's writer (S-DOOR-09): what goes in a journal row is a typed view, so a secret is in one
//! only as its handle. Its rows sit under a prefix of their own, so a view reaches no commit row (C-01).

use temper_ir::views::{View, ViewWriter};

use crate::{MachineError, Txn};

/// Every row this writes sits under this, whatever row it is told.
const JOURNAL_PREFIX: &[u8] = b"journal/";

/// Writes one row of the journal, in the transaction it was given.
pub struct JournalWriter<'a, T: Txn> {
    txn: &'a mut T,
    row: &'a [u8],
}

impl<'a, T: Txn> JournalWriter<'a, T> {
    pub fn at(txn: &'a mut T, row: &'a [u8]) -> Self {
        Self { txn, row }
    }

    /// The one store write of a view, to the row this holds, which `write` gave its prefix.
    fn put(&mut self, view: &View<'_>) -> Result<(), MachineError> {
        self.txn.put(self.row, &view.encoded())
    }
}

impl<T: Txn> ViewWriter for JournalWriter<'_, T> {
    type Failed = MachineError;

    fn write(&mut self, view: &View<'_>) -> Result<(), MachineError> {
        let row = [JOURNAL_PREFIX, self.row].concat();
        JournalWriter {
            txn: &mut *self.txn,
            row: &row,
        }
        .put(view)
    }
}
