//! The vault (S-DOOR-03): each tenant's sealed values, and the shell of the key table whose keys seal them.
//!
//! Both are objects on the operator's store, reached through the kernel's one client (S-DOOR-01) and off every node,
//! so that losing a node and its disk loses neither, and both come back with the backup. A value is sealed under its
//! app's data key from the key table, bound to its tenant, app, scope and name, which is its [`VaultKey`]'s text, so
//! a value moved to another name or another tenant does not open. What the store holds of a key is wrapped by the
//! cluster's [`KeyWrapper`], and the key table decides what is written.
//!
//! Nothing moves here on a caller's word: each change takes a [`Journaled`], which only a commit that names it gives
//! (S-LOG-04), and that commit holds the key's name and never the value.
//!
//! Not built: every body refuses what it is asked. The vault unit's builder fills them in.

use std::sync::Mutex;

use temper_kernel::keys::{KeyTable, KeyWrapper, VaultKey};
use temper_kernel::outside::Journaled;

use crate::client::{Client, ClientError, ParseRefused, Target};
use crate::secret::Secret;

/// Why the vault did not do what it was asked. It holds no text from what it read, and no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultFailed {
    /// The journaled change is not this one, so no commit names what was asked.
    NotWhatWasJournaled,
    /// The store holds no sealed value for this key at this version.
    NoSuchValue,
    /// What the store holds does not open for this key: moved from another, changed, or under another root key.
    DoesNotOpen,
    /// The store could not be reached, or what it did is not known. The same step can run again.
    Store(ClientError),
}

/// A vault over the operator's store, as one node's shell holds it. It keeps nothing but what it was made with, so
/// any node with the cluster's root key reads what any other sealed.
pub struct Vault<W: KeyWrapper> {
    client: Client,
    store: Target,
    table: KeyTable<W>,
    /// The shell's randomness, for the keys and nonces it draws (section 0).
    draw: Mutex<Box<dyn FnMut() -> u64 + Send>>,
}

impl<W: KeyWrapper> Vault<W> {
    /// The vault on the store at this endpoint, under this cluster's key table.
    pub fn new(
        client: Client,
        store: &str,
        table: KeyTable<W>,
        draw: Box<dyn FnMut() -> u64 + Send>,
    ) -> Result<Self, ParseRefused> {
        Ok(Self {
            client,
            store: Target::parse(store)?,
            table,
            draw: Mutex::new(draw),
        })
    }

    /// The target on the store that holds this key's sealed value at this version, which is the position of the
    /// commit that sealed it.
    pub fn object_of(&self, key: &VaultKey, version: u64) -> String {
        format!("{}vault/{}/{version}", self.store.path_and_query(), key.text())
    }

    /// Stores the key a journaled move made ([`temper_kernel::outside::OutsideChange::KeyMade`]). Running it again
    /// leaves the key as it was.
    pub async fn make_key(&self, _made: &Journaled) -> Result<(), VaultFailed> {
        self.not_built()
    }

    /// Destroys the key a journaled move destroyed ([`temper_kernel::outside::OutsideChange::KeyDestroyed`]), by the
    /// steps of [`KeyTable::destroy`], after which nothing it sealed opens.
    pub async fn destroy_key(&self, _destroyed: &Journaled) -> Result<(), VaultFailed> {
        self.not_built()
    }

    /// Seals this value under the key a journaled move names
    /// ([`temper_kernel::outside::OutsideChange::VaultSealed`]), at that commit's position, with a nonce of its own.
    pub async fn write(&self, _sealed: &Journaled, _value: &Secret) -> Result<(), VaultFailed> {
        self.not_built()
    }

    /// The value sealed under exactly this key at this version, with no fallback to any other (S-DOOR-03), under its
    /// handle, which is the key's name.
    pub async fn read(&self, _key: &VaultKey, _version: u64) -> Result<Secret, VaultFailed> {
        self.not_built()
    }

    /// What every body answers until it is built, with what it will work from.
    fn not_built<T>(&self) -> Result<T, VaultFailed> {
        let (_client, _table, _draw) = (&self.client, &self.table, &self.draw);
        Err(VaultFailed::NoSuchValue)
    }
}
