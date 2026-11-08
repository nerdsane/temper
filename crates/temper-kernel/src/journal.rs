//! The journal's writer (S-DOOR-09): what goes in a journal row is a typed view, so a secret is in one
//! only as its handle.

use temper_ir::views::{View, ViewWriter};

use crate::{MachineError, Txn};

/// Writes one row of the journal, in the transaction it was given.
pub struct JournalWriter<'a, T: Txn> {
    txn: &'a mut T,
    row: &'a [u8],
}

impl<'a, T: Txn> JournalWriter<'a, T> {
    pub fn at(txn: &'a mut T, row: &'a [u8]) -> Self {
        Self { txn, row }
    }
}

impl<T: Txn> ViewWriter for JournalWriter<'_, T> {
    type Failed = MachineError;

    fn write(&mut self, view: &View<'_>) -> Result<(), MachineError> {
        self.txn.put(self.row, &view.encoded())
    }
}
