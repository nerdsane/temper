//! Retries return the first receipt (S-COMMIT-03): the dedup index of an actor's log, and the keys the kernel
//! makes for what a commit leaves for later.
//!
//! An index row holds one [`DedupEntry`], under [`DEDUP_PREFIX`], then the kind of key it holds, so a caller's
//! key and the kernel's stay apart. A repeat is answered from its entry, in the transaction it runs in.
//!
//! Not built yet: the machine writes no entry and reads none, so every repeat runs again.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::values::Time;

use crate::MachineError;
use crate::commit::{CommitKey, RefusedFor};

/// Every row of the dedup index starts with this.
pub const DEDUP_PREFIX: &[u8] = b"dedup/";

/// What a record settled, which an entry keeps so a holder whose view starts past the record can answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    Applied,
    /// A kernel move or a message that was refused: its commit holds its key and why, and no record.
    Refused(RefusedFor),
}

/// One entry of the dedup index: what a repeat of this key is answered from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupEntry {
    pub key: CommitKey,
    /// Where the commit that holds this key sits in the actor's log.
    pub position: u64,
    /// A fixed-size digest of the commit's action, params digest and principal.
    pub fingerprint: Vec<u8>,
    /// The commit's time, which the window is counted from.
    pub time: Time,
    pub settled: Settled,
}

impl DedupEntry {
    /// The value of this entry's row.
    pub fn to_row(&self) -> Result<Vec<u8>, MachineError> {
        Err(MachineError(String::from("a dedup entry has no row yet")))
    }

    /// Reads an entry from its row's value.
    pub fn from_row(_row: &[u8]) -> Result<Self, MachineError> {
        Err(MachineError(String::from("a dedup entry has no row yet")))
    }
}

/// The key of a commit's follow-on at this step: a fixed-size digest of the sending actor, the commit's own key
/// and its position in that actor's log, and the step. A commit stores it, and nothing derives it again.
pub fn follow_on_key(_sender: &str, _parent: &CommitKey, _position: u64, _step: u64) -> CommitKey {
    CommitKey::Kernel(Vec::new())
}
