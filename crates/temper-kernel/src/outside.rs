//! What a committed move changed outside every actor (S-LOG-04). Every change to the key table, the vault
//! and the blob bytes a committed move names is a journaled move that names the key or the hash, and an
//! [`OutsideChange`] can hold nothing else: its forms hold no value and no bytes.
//!
//! It adds no second form to the log. A change is one of a commit's written records, under the record type
//! [`OUTSIDE_CHANGE_RECORD`], which the loader refuses an app, and a commit is the only way to a [`Journaled`],
//! which is what a store's writer asks for.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::InputError;
use temper_ir::kinds::record::OUTSIDE_CHANGE_RECORD;
use temper_ir::values::{Blob, Name, OpaqueId, Value};

use crate::MachineError;
use crate::commit::{CommitRecord, WrittenRecord};
use crate::keys::{KeyId, hex_of};

/// The field that says which change a written record is.
const CHANGE_FIELD: &str = "change";
/// The field that holds a blob's hash and size.
const BLOB_FIELD: &str = "blob";

const KEY_MADE: &str = "key_made";
const KEY_DESTROYED: &str = "key_destroyed";
const VAULT_SEALED: &str = "vault_sealed";
const VAULT_REMOVED: &str = "vault_removed";
const BLOB_STORED: &str = "blob_stored";
const BLOB_REMOVED: &str = "blob_removed";

/// A change to a store outside every actor. The list is closed, and each form names and carries nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutsideChange {
    KeyMade {
        key: KeyId,
    },
    KeyDestroyed {
        key: KeyId,
    },
    /// A value sealed into the vault, under its handle.
    VaultSealed {
        handle: Name,
    },
    VaultRemoved {
        handle: Name,
    },
    /// Bytes a record names by hash and size went into the object store.
    BlobStored {
        blob: Blob,
    },
    BlobRemoved {
        blob: Blob,
    },
}

fn fields_with_word(word: &str) -> Result<BTreeMap<Name, Value>, InputError> {
    Ok(BTreeMap::from([(
        Name::parse(CHANGE_FIELD)?,
        Value::Text(word.into()),
    )]))
}

impl OutsideChange {
    /// What says which change this is, and what it names as an id.
    fn word_and_name(&self) -> (&'static str, String) {
        match self {
            Self::KeyMade { key } => (KEY_MADE, key.text()),
            Self::KeyDestroyed { key } => (KEY_DESTROYED, key.text()),
            Self::VaultSealed { handle } => (VAULT_SEALED, String::from(handle.as_str())),
            Self::VaultRemoved { handle } => (VAULT_REMOVED, String::from(handle.as_str())),
            Self::BlobStored { blob } => (BLOB_STORED, hex_of(&blob.hash)),
            Self::BlobRemoved { blob } => (BLOB_REMOVED, hex_of(&blob.hash)),
        }
    }

    /// This change as one of a commit's written records.
    pub fn to_written(&self) -> Result<WrittenRecord, InputError> {
        let (word, named) = self.word_and_name();
        let mut fields = fields_with_word(word)?;
        if let Self::BlobStored { blob } | Self::BlobRemoved { blob } = self {
            fields.insert(Name::parse(BLOB_FIELD)?, Value::Blob(blob.clone()));
        }
        Ok(WrittenRecord {
            record: Name::parse(OUTSIDE_CHANGE_RECORD)?,
            id: OpaqueId::parse(&named)?,
            fields,
        })
    }

    /// The change a written record of that type holds.
    fn from_written(written: &WrittenRecord) -> Result<Self, InputError> {
        let misread = InputError::Malformed {
            reading: "a change to a store outside every actor",
        };
        let field = |name: &str| Ok::<_, InputError>(written.fields.get(&Name::parse(name)?));
        let Some(Value::Text(word)) = field(CHANGE_FIELD)? else {
            return Err(misread);
        };
        let named = written.id.to_string();
        let named = named.as_str();
        let blob = || match field(BLOB_FIELD)? {
            Some(Value::Blob(blob)) if hex_of(&blob.hash) == named => Ok(blob.clone()),
            Some(_) | None => Err(misread),
        };
        let change = match word.as_str() {
            KEY_MADE => Self::KeyMade {
                key: KeyId::parse(named)?,
            },
            KEY_DESTROYED => Self::KeyDestroyed {
                key: KeyId::parse(named)?,
            },
            VAULT_SEALED => Self::VaultSealed {
                handle: Name::parse(named)?,
            },
            VAULT_REMOVED => Self::VaultRemoved {
                handle: Name::parse(named)?,
            },
            BLOB_STORED => Self::BlobStored { blob: blob()? },
            BLOB_REMOVED => Self::BlobRemoved { blob: blob()? },
            _ => return Err(misread),
        };
        // One change has one record, so nothing else can ride in its fields.
        if change.to_written()? == *written {
            Ok(change)
        } else {
            Err(misread)
        }
    }
}

/// A change a commit holds, at that commit's position. Only the move that journals it and
/// [`CommitRecord::outside_changes`] make one, so whoever holds one has a commit that names the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Journaled {
    position: u64,
    change: OutsideChange,
}

impl Journaled {
    pub const fn position(&self) -> u64 {
        self.position
    }

    pub const fn change(&self) -> &OutsideChange {
        &self.change
    }
}

/// The changes these records of a commit at this position hold.
pub(crate) fn journaled_in(position: u64, written: &[WrittenRecord]) -> Result<Vec<Journaled>, MachineError> {
    let mut changes = Vec::new();
    for one in written {
        if one.record == *OUTSIDE_CHANGE_RECORD {
            changes.push(Journaled {
                position,
                change: OutsideChange::from_written(one)?,
            });
        }
    }
    Ok(changes)
}

impl CommitRecord {
    /// What this commit changed outside every actor.
    pub fn outside_changes(&self) -> Result<Vec<Journaled>, MachineError> {
        journaled_in(self.position, &self.written)
    }
}
