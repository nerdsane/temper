//! The journal's writer (S-DOOR-09): a journal row's key and what goes in it are both typed views, so no
//! text or bytes reach the journal, and a secret is in one only as its handle.

use alloc::vec::Vec;

use temper_ir::views::{View, ViewWriter};

use crate::{MachineError, Txn};

/// Which row of the journal a view goes in: a typed view's bytes, and nothing else makes one.
pub struct JournalRow(Vec<u8>);

impl JournalRow {
    pub fn of(view: &View<'_>) -> Self {
        Self(view.encoded())
    }
}

/// Writes one row of the journal, in the transaction it was given.
pub struct JournalWriter<'a, T: Txn> {
    txn: &'a mut T,
    row: &'a [u8],
}

impl<'a, T: Txn> JournalWriter<'a, T> {
    pub fn at(txn: &'a mut T, row: &'a JournalRow) -> Self {
        Self { txn, row: &row.0 }
    }
}

impl<T: Txn> ViewWriter for JournalWriter<'_, T> {
    type Failed = MachineError;

    fn write(&mut self, view: &View<'_>) -> Result<(), MachineError> {
        self.txn.put(self.row, &view.encoded())
    }
}
