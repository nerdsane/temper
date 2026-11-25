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

use temper_ir::errors::InputError;
use temper_ir::kinds::door::VerifierKind;
use temper_ir::limits::{REPLY_THROUGH_THE_DOOR, VAULT_STORE_STEP};
use temper_kernel::keys::{KeyTable, KeyTableError, KeyWrapper, ObjectStep, VaultKey};
use temper_kernel::outside::{Journaled, OutsideChange};
use temper_kernel::seal::{KeyBytes, KeyMaterial, Nonce, NonceBytes, open};

use crate::client::{Addresses, Bounds, Client, ClientError, Method, ParseRefused, Request, Target};
use crate::secret::inbound::{self, Delivery, presented};
use crate::secret::vault::{send_sealed, unsealed};
use crate::{effects::DoorCall, secret::Secret};

/// The store is an operator's endpoint, which may sit on the cluster's own network (S-DOOR-01).
const STORE_BOUNDS: Bounds = Bounds {
    reply: REPLY_THROUGH_THE_DOOR,
    step: VAULT_STORE_STEP,
    addresses: Addresses::Any,
};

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

/// The shell's randomness, as a vault draws its keys and nonces from it (section 0): a fresh number each time.
pub trait Draws: Send + Sync {
    fn draw(&self) -> u64;
}

/// A number drawn from this host's randomness, rustls's standard provider's `secure_random` (the operating system's), as
/// a node's TLS draws its own: none if it gives nothing. A node keys each life's vault draws, nonces and jitter on one
/// (`temper_host::VaultDraws`, DST-FINDINGS 233).
#[must_use]
pub fn drawn_on_this_host() -> Option<u64> {
    let (mut drawn, provider) = (0_u64.to_be_bytes(), rustls::crypto::ring::default_provider());
    provider.secure_random.fill(&mut drawn).ok()?;
    Some(u64::from_be_bytes(drawn))
}

/// A vault over the operator's store, as one node's shell holds it. It keeps nothing but what it was made with, so
/// any node with the cluster's root key reads what any other sealed.
pub struct Vault<W: KeyWrapper, D: Draws> {
    client: Client,
    /// Where the store is, as the operator wrote it with no slash at its end, through the one parse.
    store: String,
    /// What every object's path starts with.
    under: String,
    table: KeyTable<W>,
    /// The shell's randomness, for the keys and nonces it draws (section 0).
    draw: D,
}

impl<W: KeyWrapper, D: Draws> Vault<W, D> {
    /// The vault on the store at this endpoint, under this cluster's key table.
    pub fn new(client: Client, store: &str, table: KeyTable<W>, draw: D) -> Result<Self, ParseRefused> {
        let store = store.trim_end_matches('/').to_owned();
        let under = Target::parse(&store)?.path_and_query().trim_end_matches('/').to_owned();
        Ok(Self {
            client,
            store,
            under,
            table,
            draw,
        })
    }

    /// The target on the store that holds this key's sealed value at this version, which is the position of the
    /// commit that sealed it.
    pub fn object_of(&self, key: &VaultKey, version: u64) -> String {
        format!("{}/{}", self.under, object_named(key, version))
    }

    /// Carries out what one commit changed outside every actor, in the key table or the vault, before its move is
    /// answered. `presented` is what a person sent to be sealed, read off their request. Running it again does nothing
    /// new: a key stays, one destroyed stays gone, and a value is sealed again at its version.
    pub async fn carry_out(&self, change: &Journaled, presented_value: &[u8]) -> Result<(), VaultFailed> {
        match change.change() {
            OutsideChange::KeyMade { .. } => self.make_key(change).await,
            OutsideChange::KeyDestroyed { .. } => self.destroy_key(change).await,
            OutsideChange::VaultSealed { key } => {
                let value = presented(key.name().clone(), presented_value.to_vec());
                self.write(change, &value).await
            }
            OutsideChange::VaultRemoved { .. }
            | OutsideChange::BlobStored { .. }
            | OutsideChange::BlobRemoved { .. } => Ok(()),
        }
    }

    /// Stores the key a journaled move made ([`temper_kernel::outside::OutsideChange::KeyMade`]). Running it again
    /// leaves the key as it was, or what it sealed would no longer open.
    pub async fn make_key(&self, made: &Journaled) -> Result<(), VaultFailed> {
        let OutsideChange::KeyMade { key } = made.change() else {
            return Err(VaultFailed::NotWhatWasJournaled);
        };
        if self.get(&self.table.object_of(key)).await?.is_some() {
            return Ok(());
        }
        let plain = KeyMaterial::from_bytes(self.drawn_key());
        let step = self.table.make(made, &plain, &self.drawn_nonce()).map_err(from_table)?;
        self.moved(&step, &[("if-none-match", "*")]).await
    }

    /// Destroys the key a journaled move destroyed ([`temper_kernel::outside::OutsideChange::KeyDestroyed`]), by the
    /// steps of [`KeyTable::destroy`], after which nothing it sealed opens.
    pub async fn destroy_key(&self, destroyed: &Journaled) -> Result<(), VaultFailed> {
        for step in self.table.destroy(destroyed).map_err(from_table)? {
            self.moved(&step, &[]).await?;
        }
        Ok(())
    }

    /// Seals this value under the key a journaled move names
    /// ([`temper_kernel::outside::OutsideChange::VaultSealed`]), at that commit's position, with a nonce of its own.
    pub async fn write(&self, sealed: &Journaled, value: &Secret) -> Result<(), VaultFailed> {
        let OutsideChange::VaultSealed { key } = sealed.change() else {
            return Err(VaultFailed::NotWhatWasJournaled);
        };
        let version = sealed.position();
        let data_key = self.data_key(key).await?;
        let target = self.target(&object_named(key, version))?;
        let request = Request {
            method: Method::Put,
            target: &target,
            headers: &[],
            body: &[],
        };
        let nonce = self.drawn_nonce();
        let bound = bound_to(key, version);
        let sealing = (&data_key, &nonce, bound.as_slice());
        let reply = send_sealed(&self.client, &request, value, sealing, STORE_BOUNDS).await;
        match store_said(reply.map_err(VaultFailed::Store)?.status) {
            StoreSaid::Did => Ok(()),
            StoreSaid::HoldsNothing | StoreSaid::HoldsItAlready | StoreSaid::Other => Err(misread("a store's answer")),
        }
    }

    /// The value sealed under exactly this key at this version, with no fallback to any other (S-DOOR-03), under its
    /// handle, which is the key's name.
    pub async fn read(&self, key: &VaultKey, version: u64) -> Result<Secret, VaultFailed> {
        let Some(sealed) = self.get(&object_named(key, version)).await? else {
            return Err(VaultFailed::NoSuchValue);
        };
        let key_object = self.get(&self.table.object_of_sealing(key)).await?;
        let key_object = key_object.ok_or(VaultFailed::DoesNotOpen)?;
        opened(&self.table, key, version, &key_object, &sealed)
    }

    /// This call with the value of the key it asks for, as `read` reads it; as it is when the store holds no value that
    /// opens for that key; or nothing when the store could not be read now, so the same call can go again.
    pub async fn key(&self, key: &VaultKey, version: u64, call: DoorCall) -> Option<DoorCall> {
        match self.read(key, version).await {
            Ok(secret) => Some(call.with_key(secret)),
            Err(VaultFailed::Store(_)) => None,
            Err(VaultFailed::NoSuchValue | VaultFailed::DoesNotOpen | VaultFailed::NotWhatWasJournaled) => Some(call),
        }
    }

    /// Whether a delivery to an inbound route carries what this key at this version signs, or the key itself for a
    /// shared token (S-DOOR-05), over the value `read` reads: false when the store holds no value that opens for that
    /// key, and nothing when the store could not be read now, so the delivery is told to come again.
    pub async fn verifies(
        &self,
        key: &VaultKey,
        version: u64,
        kind: &VerifierKind,
        delivery: &Delivery<'_>,
    ) -> Option<bool> {
        match self.read(key, version).await {
            Ok(kept) => Some(inbound::verifies(&kept, kind, delivery)),
            Err(VaultFailed::Store(_)) => None,
            Err(VaultFailed::NoSuchValue | VaultFailed::DoesNotOpen | VaultFailed::NotWhatWasJournaled) => Some(false),
        }
    }

    /// Puts a file's bytes on the store under this name, unless it holds that name already: a file's name ends with
    /// the hash of its bytes, so what it holds there is these bytes (S-READ-08).
    pub async fn put_file(&self, object: &str, bytes: &[u8]) -> Result<(), VaultFailed> {
        let target = self.target(object)?;
        let reply = self
            .send(Method::Put, &target, &[("if-none-match", "*")], bytes)
            .await?;
        match store_said(reply.status) {
            StoreSaid::Did | StoreSaid::HoldsItAlready => Ok(()),
            StoreSaid::HoldsNothing | StoreSaid::Other => Err(misread("a store's answer")),
        }
    }

    /// The bytes the store holds under this file's name, if any.
    pub async fn file(&self, object: &str) -> Result<Option<Vec<u8>>, VaultFailed> {
        self.get(object).await
    }

    /// The data key this vault key's value is sealed under, its app's, as what the store holds of it opens under this
    /// cluster's wrapper. A key that is gone opens nothing.
    async fn data_key(&self, key: &VaultKey) -> Result<KeyMaterial, VaultFailed> {
        let object = self.get(&self.table.object_of_sealing(key)).await?;
        let object = object.ok_or(VaultFailed::DoesNotOpen)?;
        self.table.open_sealing(key, &object).map_err(from_table)
    }

    /// This object on the store, through the one parse.
    fn target(&self, object: &str) -> Result<Target, VaultFailed> {
        Target::parse(&format!("{}/{object}", self.store)).map_err(|_| misread("the name of an object on a store"))
    }

    /// What the store holds under this name, if anything.
    async fn get(&self, object: &str) -> Result<Option<Vec<u8>>, VaultFailed> {
        let target = self.target(object)?;
        let reply = self.send(Method::Get, &target, &[], &[]).await?;
        match store_said(reply.status) {
            StoreSaid::Did => Ok(Some(reply.body)),
            StoreSaid::HoldsNothing => Ok(None),
            StoreSaid::HoldsItAlready | StoreSaid::Other => Err(misread("a store's answer")),
        }
    }

    /// Does this one thing to the store.
    async fn moved(&self, step: &ObjectStep, headers: &[(&str, &str)]) -> Result<(), VaultFailed> {
        let (method, object, body) = match step {
            ObjectStep::Write { object, bytes } => (Method::Put, object, bytes.as_slice()),
            ObjectStep::Delete { object } => (Method::Delete, object, [].as_slice()),
        };
        let target = self.target(object)?;
        let reply = self.send(method, &target, headers, body).await?;
        match store_said(reply.status) {
            StoreSaid::Did | StoreSaid::HoldsItAlready => Ok(()),
            StoreSaid::HoldsNothing if method == Method::Delete => Ok(()),
            StoreSaid::HoldsNothing | StoreSaid::Other => Err(misread("a store's answer")),
        }
    }

    async fn send(
        &self,
        method: Method,
        target: &Target,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<crate::client::Reply, VaultFailed> {
        let request = Request {
            method,
            target,
            headers,
            body,
        };
        self.client
            .send(&request, STORE_BOUNDS)
            .await
            .map_err(VaultFailed::Store)
    }

    /// Fills these bytes from the shell's randomness.
    fn drawn_into(&self, bytes: &mut [u8]) {
        for part in bytes.chunks_mut(size_of::<u64>()) {
            let drawn = self.draw.draw().to_be_bytes();
            for (to, from) in part.iter_mut().zip(drawn) {
                *to = from;
            }
        }
    }

    fn drawn_key(&self) -> KeyBytes {
        let mut bytes = KeyBytes::default();
        self.drawn_into(&mut bytes);
        bytes
    }

    fn drawn_nonce(&self) -> Nonce {
        let mut bytes = NonceBytes::default();
        self.drawn_into(&mut bytes);
        Nonce(bytes)
    }
}

/// The name this key's sealed value has on the store at this version.
#[must_use]
pub fn object_named(key: &VaultKey, version: u64) -> String {
    format!("vault/{}/{version}", key.text())
}

/// The half of [`Vault::read`] that does no I/O: this key's value at this version, from what the store holds of its
/// data key and of the value.
pub fn opened<W: KeyWrapper>(
    table: &KeyTable<W>,
    key: &VaultKey,
    version: u64,
    key_object: &[u8],
    sealed: &[u8],
) -> Result<Secret, VaultFailed> {
    let data_key = table.open_sealing(key, key_object).map_err(from_table)?;
    let (nonce, sealed) = sealed
        .split_first_chunk::<{ size_of::<NonceBytes>() }>()
        .ok_or(VaultFailed::DoesNotOpen)?;
    let plain = open(&data_key, &Nonce(*nonce), &bound_to(key, version), sealed).ok_or(VaultFailed::DoesNotOpen)?;
    Ok(unsealed(key.name().clone(), plain))
}

/// What a value is sealed to: its tenant, app, scope and name, which are its key's text, and its version, so a value
/// moved to another of any of them does not open.
fn bound_to(key: &VaultKey, version: u64) -> Vec<u8> {
    let mut bound = key.text().into_bytes();
    bound.extend_from_slice(&version.to_be_bytes());
    bound
}

fn misread(reading: &'static str) -> VaultFailed {
    VaultFailed::Store(ClientError::Reply(InputError::Malformed { reading }))
}

/// What a store's status says. A make writes only if nothing is there, so a store that kept what it held says so.
enum StoreSaid {
    Did,
    HoldsNothing,
    HoldsItAlready,
    Other,
}

fn store_said(status: u16) -> StoreSaid {
    match status {
        200 | 201 | 204 => StoreSaid::Did,
        404 => StoreSaid::HoldsNothing,
        412 => StoreSaid::HoldsItAlready,
        _ => StoreSaid::Other,
    }
}

fn from_table(failed: KeyTableError) -> VaultFailed {
    match failed {
        KeyTableError::NotWhatWasJournaled => VaultFailed::NotWhatWasJournaled,
        KeyTableError::DoesNotOpen => VaultFailed::DoesNotOpen,
        KeyTableError::WrapperFailed => misread("what a key's wrapper did"),
    }
}
