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
use temper_ir::hash::{Hash, Sha256, sha256};
use temper_ir::limits::{MAX_EGRESS_REPLY, VAULT_STORE_STEP};
use temper_kernel::keys::{KeyTable, KeyTableError, KeyWrapper, ObjectStep, VaultKey};
use temper_kernel::outside::{Journaled, OutsideChange};
use temper_kernel::seal::{KeyMaterial, Nonce, NonceBytes, open};

use crate::client::{Addresses, Bounds, Client, ClientError, Method, ParseRefused, ReplyBody, Request, Target};
use crate::secret::inbound::{self, Delivery, presented};
use crate::secret::vault::{send_sealed, unsealed};
use crate::{effects::EgressCall, secret::Secret};

/// The store is an operator's endpoint, which may sit on the cluster's own network (S-DOOR-01).
const STORE_BOUNDS: Bounds = Bounds {
    reply: MAX_EGRESS_REPLY,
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

/// What the store holds under a file's name, as [`Vault::open_file`] finds it before reading a byte of it.
pub enum FileOnStore {
    /// Nothing under that name.
    Missing,
    /// Bytes of another size than the record names, or a range of another object: not the record's file.
    Differs,
    /// The file's bytes, or the range asked, still on the store's connection.
    Parts(Box<FileParts>),
}

/// A file's bytes as they come off the store, a part at a time, each held only until its caller takes it (S-READ-08).
pub struct FileParts {
    body: ReplyBody,
    /// Bytes at the start of what the store sends that were not asked for, when it sent a whole object to a range.
    skip: u64,
    /// Bytes still to hand on.
    left: u64,
    /// For a whole file, the digest so far and the hash the record names. The last part is handed on only once every
    /// byte is known to hash to it, so a caller never takes a whole file the record does not name.
    hashing: Option<(Sha256, Vec<u8>)>,
}

impl FileParts {
    /// The next part of the file, or none once all of it has been handed on. A store that ends early, or whose bytes
    /// hash to another file, fails the read before its last part.
    pub async fn part(&mut self) -> Result<Option<Vec<u8>>, VaultFailed> {
        while self.left > 0 {
            let Some(mut part) = self.body.part().await.map_err(VaultFailed::Store)? else {
                return Err(misread("a store's file that ended early"));
            };
            let skipped = usize::try_from(self.skip).unwrap_or(usize::MAX).min(part.len());
            part.drain(..skipped);
            self.skip = self.skip.saturating_sub(u64::try_from(skipped).unwrap_or(u64::MAX));
            part.truncate(usize::try_from(self.left).unwrap_or(usize::MAX));
            if part.is_empty() {
                continue;
            }
            self.left = self.left.saturating_sub(u64::try_from(part.len()).unwrap_or(u64::MAX));
            if let Some((digest, _)) = self.hashing.as_mut() {
                digest.update(&part);
            }
            if self.left == 0
                && let Some((digest, named)) = self.hashing.take()
                && digest.finish().0.as_slice() != named.as_slice()
            {
                return Err(misread("a store's file that hashes to another"));
            }
            return Ok(Some(part));
        }
        Ok(None)
    }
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
    let (mut drawn, provider) = (0_u64.to_be_bytes(), rustls::crypto::aws_lc_rs::default_provider());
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
        let plain = KeyMaterial::from_bytes(self.drawn());
        let step = self
            .table
            .make(made, &plain, &Nonce(self.drawn()))
            .map_err(from_table)?;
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
        let nonce = Nonce(self.drawn());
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
    pub async fn key(&self, key: &VaultKey, version: u64, call: EgressCall) -> Option<EgressCall> {
        match self.read(key, version).await {
            Ok(secret) => Some(call.with_key(secret)),
            Err(VaultFailed::Store(_)) => None,
            Err(VaultFailed::NoSuchValue | VaultFailed::DoesNotOpen | VaultFailed::NotWhatWasJournaled) => Some(call),
        }
    }

    /// Whether a delivery to an inbound route verifies under its sealed verifying module and the route's keys at
    /// their tenant-log versions (S-DOOR-05, decision 224). Any store error returns `None` (`503 unavailable`).
    /// Unwritten or unreadable keys are omitted from `secrets`; if `keys` is non-empty and zero keys open, this fails
    /// closed (`Some(false)`) without running the module.
    pub async fn verifies(
        &self,
        verifier: &temper_wasm::Verifier,
        keys: &[(VaultKey, Option<u64>)],
        delivery: &Delivery<'_>,
    ) -> Option<bool> {
        let mut opened = Vec::new();
        for (key, version) in keys {
            let Some(version) = version else {
                continue;
            };
            match self.read(key, *version).await {
                Ok(secret) => opened.push(secret),
                Err(VaultFailed::Store(_)) => return None,
                Err(VaultFailed::NoSuchValue | VaultFailed::DoesNotOpen | VaultFailed::NotWhatWasJournaled) => {}
            }
        }
        if !keys.is_empty() && opened.is_empty() {
            return Some(false);
        }
        let refs: Vec<&Secret> = opened.iter().collect();
        Some(inbound::verifies(verifier, &refs, delivery))
    }

    /// Puts a file's bytes on the store under this name, unless it holds that name already: a file's name ends with
    /// the hash of its bytes, so what it holds there is these bytes (S-READ-08). Streams in `UPLOAD_STREAM_CHUNK` chunks
    /// through [`Self::put_file_stream`] so both serving nodes and DST exercise one streaming upload path.
    pub async fn put_file(&self, object: &str, bytes: &[u8]) -> Result<(), VaultFailed> {
        let hash = sha256(bytes);
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.put_file_stream(object, length, &hash, &mut std::io::Cursor::new(bytes))
            .await
    }

    /// Streams a file's bytes from `reader` onto the store under `object` in `UPLOAD_STREAM_CHUNK` chunks without
    /// buffering the whole file in memory, using the precomputed `hash` and exact `length` (S-READ-08).
    pub async fn put_file_stream<R: std::io::Read>(
        &self,
        object: &str,
        length: u64,
        hash: &Hash,
        reader: &mut R,
    ) -> Result<(), VaultFailed> {
        let target = self.target(object)?;
        let reply = self
            .client
            .send_stream(
                Method::Put,
                &target,
                &[("if-none-match", "*")],
                (length, &hash.hex()),
                reader,
                STORE_BOUNDS,
            )
            .await
            .map_err(VaultFailed::Store)?;
        match store_said(reply.status) {
            StoreSaid::Did | StoreSaid::HoldsItAlready => Ok(()),
            StoreSaid::HoldsNothing | StoreSaid::Other => Err(misread("a store's answer")),
        }
    }

    /// The bytes the store holds under this file's name, if any, read whole: at most `size`, the size the record names,
    /// and none at all of a file of another size, so what the store says can't make a node hold more (S-READ-08).
    pub async fn file(&self, object: &str, size: u64) -> Result<Option<Vec<u8>>, VaultFailed> {
        let mut parts = match self.open_file(object, None, (size, None)).await? {
            FileOnStore::Missing => return Ok(None),
            FileOnStore::Differs => return Err(misread("a store's file of another size")),
            FileOnStore::Parts(parts) => parts,
        };
        let mut bytes = Vec::new();
        while let Some(part) = parts.part().await? {
            bytes.extend_from_slice(&part);
        }
        Ok(Some(bytes))
    }

    /// Opens the bytes the store holds under this file's name, all of them or the inclusive byte range `[start, end]`
    /// (an HTTP `Range`, RFC 9110), for [`FileParts::part`] to read a part at a time, so a file of any size passes
    /// through a node in bounded memory (S-READ-08). `size` is what the record names, which the store's stated length
    /// and range must agree with before any byte is read; a whole read with `hash` is checked against it as it goes.
    pub async fn open_file(
        &self,
        object: &str,
        range: Option<(u64, u64)>,
        (size, hash): (u64, Option<&[u8]>),
    ) -> Result<FileOnStore, VaultFailed> {
        let target = self.target(object)?;
        let asked = range.map(|(start, end)| format!("bytes={start}-{end}"));
        let headers: Vec<(&str, &str)> = asked.iter().map(|value| ("range", value.as_str())).collect();
        let request = Request {
            method: Method::Get,
            target: &target,
            headers: &headers,
            body: &[],
        };
        let opened = self
            .client
            .open(&request, STORE_BOUNDS)
            .await
            .map_err(VaultFailed::Store)?;
        let length = opened.body.length();
        let said = read_said(opened.status);
        let (skip, wanted) = match (&said, range) {
            (ReadSaid::Missing, _) => return Ok(FileOnStore::Missing),
            (ReadSaid::Whole, None) => (0, size),
            (ReadSaid::Whole | ReadSaid::Range, Some((start, end))) if start > end || end >= size => {
                return Err(misread("a file range"));
            }
            // A store that sends the whole object to a ranged ask: its range is read out of it as it passes.
            (ReadSaid::Whole, Some((start, end))) => (start, end.saturating_sub(start).saturating_add(1)),
            (ReadSaid::Range, Some((start, end))) => {
                let mut said = opened.headers.iter().filter(|(name, _)| name == "content-range");
                let (Some((_, content_range)), None) = (said.next(), said.next()) else {
                    return Err(misread("a store's content-range"));
                };
                let (from, to, total) =
                    parse_content_range(content_range).ok_or_else(|| misread("a store's content-range"))?;
                if from != start || to != end {
                    return Err(misread("a store's range reply"));
                }
                if total.is_some_and(|total| total != size) {
                    return Ok(FileOnStore::Differs);
                }
                (0, end.saturating_sub(start).saturating_add(1))
            }
            _ => return Err(misread("a store's answer")),
        };
        let sent = if matches!(said, ReadSaid::Whole) { size } else { wanted };
        if length != Some(sent) {
            return Ok(FileOnStore::Differs);
        }
        let hashing = match (range, hash) {
            (None, Some(hash)) => Some((Sha256::new(), hash.to_vec())),
            _ => None,
        };
        // An empty file has no part for `FileParts::part` to check the hash at, so it is checked here.
        if wanted == 0
            && hashing
                .as_ref()
                .is_some_and(|(_, named)| Sha256::new().finish().0.as_slice() != named.as_slice())
        {
            return Ok(FileOnStore::Differs);
        }
        Ok(FileOnStore::Parts(Box::new(FileParts {
            body: opened.body,
            skip,
            left: wanted,
            hashing,
        })))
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
        self.get_with(object, STORE_BOUNDS).await
    }

    async fn get_with(&self, object: &str, bounds: Bounds) -> Result<Option<Vec<u8>>, VaultFailed> {
        let target = self.target(object)?;
        let request = Request {
            method: Method::Get,
            target: &target,
            headers: &[],
            body: &[],
        };
        let reply = self.client.send(&request, bounds).await.map_err(VaultFailed::Store)?;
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

    /// Bytes filled from the shell's randomness, a key's or a nonce's.
    fn drawn<B: Default + AsMut<[u8]>>(&self) -> B {
        let mut bytes = B::default();
        for part in bytes.as_mut().chunks_mut(size_of::<u64>()) {
            let drawn = self.draw.draw().to_be_bytes();
            part.iter_mut().zip(drawn).for_each(|(to, from)| *to = from);
        }
        bytes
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

/// What a store's status says to a read: the whole object, the range asked, or nothing there.
enum ReadSaid {
    Whole,
    Range,
    Missing,
    Other,
}

fn read_said(status: u16) -> ReadSaid {
    match status {
        200 => ReadSaid::Whole,
        206 => ReadSaid::Range,
        404 => ReadSaid::Missing,
        _ => ReadSaid::Other,
    }
}

fn store_said(status: u16) -> StoreSaid {
    match status {
        200 | 201 | 204 => StoreSaid::Did,
        404 => StoreSaid::HoldsNothing,
        412 => StoreSaid::HoldsItAlready,
        _ => StoreSaid::Other,
    }
}

/// Parses a single RFC 9110 `Content-Range: bytes <start>-<end>/<total|*>` header value.
fn parse_content_range(header: &str) -> Option<(u64, u64, Option<u64>)> {
    let trimmed = header.trim();
    let prefix = "bytes ";
    let unit = trimmed.get(..prefix.len())?;
    if !unit.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = trimmed.get(prefix.len()..)?.trim();
    let (span, total_str) = rest.split_once('/')?;
    let (start_str, end_str) = span.split_once('-')?;
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit());
    if !is_digits(start_str) || !is_digits(end_str) {
        return None;
    }
    let start = start_str.parse::<u64>().ok()?;
    let end = end_str.parse::<u64>().ok()?;
    if start > end {
        return None;
    }
    let total = if total_str == "*" {
        None
    } else {
        if !is_digits(total_str) {
            return None;
        }
        let total = total_str.parse::<u64>().ok()?;
        if end >= total {
            return None;
        }
        Some(total)
    };
    Some((start, end, total))
}

fn from_table(failed: KeyTableError) -> VaultFailed {
    match failed {
        KeyTableError::NotWhatWasJournaled => VaultFailed::NotWhatWasJournaled,
        KeyTableError::DoesNotOpen => VaultFailed::DoesNotOpen,
        KeyTableError::WrapperFailed => misread("what a key's wrapper did"),
    }
}
