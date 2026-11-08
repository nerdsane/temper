//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix. All a row or a
//! request holds is in the IR's one encoding, each value written by its own encoder and read back by its own
//! decoder (S-IR-03, S-IR-05), so what the store holds is what the bundle hash is taken over.

use alloc::format;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::limits::{DepthLeft, RECURSION};

use crate::MachineError;

/// Every commit row's key starts with this, and sorts by position after it. It is not `log/`, since
/// the pinned runtime's replay, which the simulator reads a stored file with, takes a row under `log/`
/// for its own test actor's.
pub const LOG_PREFIX: &[u8] = b"commit/";

/// The key of the commit row at this position of the actor's log.
pub fn log_key(position: u64) -> Vec<u8> {
    format!("commit/{position:020}").into_bytes()
}

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

/// Appends a value's one form, or refuses what is no value.
pub(crate) fn write<T: Canonical>(value: &T, out: &mut Vec<u8>) -> Result<(), InputError> {
    value.encode(out, DepthLeft::of(RECURSION))
}

/// A row or a request being read, front to back.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) const fn over(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// Refuses what is left over, so one row or request has one form.
    pub(crate) fn finished(&self) -> Result<(), InputError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(malformed("the end of a stored form"))
        }
    }

    /// The value whose form comes next, or the refusal of any other bytes.
    pub(crate) fn read<T: Canonical>(&mut self) -> Result<T, InputError> {
        let (found, next) = T::decode(self.bytes, self.at, DepthLeft::of(RECURSION))?;
        self.at = next;
        Ok(found)
    }
}
