//! An in-memory object store with S3's conditional-write semantics.
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use temperd_ownership::store::{Condition, Operation, Response};

/// Keys per listing page. Small, so that listings in tests span several pages.
pub const PAGE_KEYS: usize = 3;
/// The longest key S3 takes, in bytes of its UTF-8. A request naming a longer one is refused with
/// `KeyTooLongError` before anything is read or written, as S3 refuses it, so nothing lands here
/// that a real bucket would never hold.
pub const KEY_MOST: usize = 1024;

/// What S3 says of a key past [`KEY_MOST`], which the real client hears as a failure.
fn key_too_long() -> Response {
    Response::Failed("KeyTooLongError: Your key is too long".into())
}

/// ETags are content hashes, as on S3, so writing identical bytes keeps the tag.
#[derive(Debug, Default)]
pub struct MemoryBucket {
    objects: BTreeMap<String, (String, Vec<u8>)>,
    /// How many times an object landed or went.
    changes: u64,
    /// Negative control: ignore If-None-Match.
    pub ignore_absent: bool,
    /// Negative control: ignore If-Match.
    pub ignore_matches: bool,
}

impl MemoryBucket {
    /// How many times an object has landed or gone, so a reader can tell nothing did.
    #[must_use]
    pub const fn changes(&self) -> u64 {
        self.changes
    }
    /// Every object under a prefix, in key order. For the harness, not the protocol.
    /// Every object under this prefix that `rots` names stops reading as what it was, where it lies and under the
    /// tag it had, as a disk under any bucket can. Says how many did.
    pub fn rot(&mut self, prefix: &str, rots: impl Fn(&str) -> bool) -> usize {
        let mut rotted = 0;
        for (key, (_, bytes)) in self.objects.iter_mut() {
            if key.starts_with(prefix) && rots(key) {
                bytes.iter_mut().for_each(|byte| *byte = !*byte);
                rotted += 1;
            }
        }
        self.changes += rotted;
        rotted as usize
    }
    /// Holds this object before anything runs, under the tag a put of it would give, as what an earlier run left in a
    /// bucket. Counts as no change: nothing in this run moved it.
    pub fn preload(&mut self, key: &str, bytes: &[u8]) {
        self.objects
            .insert(key.to_owned(), (etag(bytes), bytes.to_vec()));
    }
    pub fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a [u8])> {
        self.objects
            .iter()
            .filter(move |(key, _)| key.starts_with(prefix))
            .map(|(key, (_, bytes))| (key.as_str(), bytes.as_slice()))
    }
    /// One page of a listing, as [`Self::execute`] answers it, for a reader that only looks: an actor listing.
    #[must_use]
    pub fn list_page(&self, prefix: &str, token: Option<&str>) -> Response {
        if prefix.len() > KEY_MOST {
            return key_too_long();
        }
        self.list_hiding(prefix, token, &[])
    }
    /// What [`Self::execute`] answers a read with now, for a reader that only looks: a Get, or one page of a List, a
    /// node's facts among them. Nothing for an operation that writes.
    #[must_use]
    pub fn read_now(&self, op: &Operation) -> Option<Response> {
        match op {
            Operation::Get { key } if key.len() > KEY_MOST => Some(key_too_long()),
            Operation::Get { key } => Some(self.got(key)),
            Operation::List { prefix, token } => Some(self.list_page(prefix, token.as_deref())),
            Operation::Put { .. } | Operation::Delete { .. } => None,
        }
    }
    /// The object under this key, as a Get finds it.
    fn got(&self, key: &str) -> Response {
        self.objects
            .get(key)
            .map_or(Response::Missing, |(e, b)| Response::Found {
                etag: e.clone(),
                bytes: b.clone(),
            })
    }
    pub fn execute(&mut self, op: &Operation) -> Response {
        let named = match op {
            Operation::Get { key } | Operation::Put { key, .. } | Operation::Delete { key } => key,
            Operation::List { prefix, .. } => prefix,
        };
        if named.len() > KEY_MOST {
            return key_too_long();
        }
        match op {
            Operation::Get { key } => self.got(key),
            Operation::Put {
                key,
                condition,
                bytes,
                checksum,
            } => {
                if let Some(expected) = checksum
                    && *expected != sha256_base64(bytes)
                {
                    return Response::Failed("BadDigest: the checksum did not match".into());
                }
                let current = self.objects.get(key).map(|(etag, _)| etag.as_str());
                let holds = match condition {
                    Condition::Absent => self.ignore_absent || current.is_none(),
                    Condition::Matches(tag) => self.ignore_matches || current == Some(tag.as_str()),
                };
                if !holds {
                    return Response::Conflict;
                }
                let etag = etag(bytes);
                self.changes += 1;
                self.objects
                    .insert(key.clone(), (etag.clone(), bytes.clone()));
                Response::Stored { etag }
            }
            Operation::List { prefix, token } => self.list_hiding(prefix, token.as_deref(), &[]),
            Operation::Delete { key } => {
                self.changes += 1;
                self.objects.remove(key);
                Response::Deleted
            }
        }
    }
    /// The token is the last key of the previous page, so an object that lands
    /// after the listing passed its place does not appear, as on S3.
    ///
    /// `hidden` objects are left out: the listing passed their place before they landed.
    #[must_use]
    pub fn list_hiding(&self, prefix: &str, token: Option<&str>, hidden: &[String]) -> Response {
        let mut matching = self
            .objects
            .keys()
            .filter(|k| k.starts_with(prefix))
            .filter(|k| token.is_none_or(|t| k.as_str() > t))
            .filter(|k| !hidden.contains(k))
            .cloned();
        let keys: Vec<String> = matching.by_ref().take(PAGE_KEYS).collect();
        let next = matching.next().and(keys.last().cloned());
        Response::Listed { keys, next }
    }
    /// Read outside the schedule, for state comparison.
    #[must_use]
    pub fn peek<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        let (_, bytes) = self.objects.get(key)?;
        serde_json::from_slice(bytes).ok()
    }
}

fn etag(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("\"{hash:016x}\"")
}

#[must_use]
pub fn sha256_base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(bytes))
}
