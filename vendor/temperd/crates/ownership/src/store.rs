//! The object-store operations ownership needs. An executor performs them.
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    /// If-None-Match: *
    Absent,
    /// If-Match: <etag>
    Matches(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Get {
        key: String,
    },
    Put {
        key: String,
        condition: Condition,
        bytes: Vec<u8>,
        /// Base64 SHA-256 of the bytes the sender meant to store. The store refuses
        /// an upload whose bytes do not match, and stores nothing.
        checksum: Option<String>,
    },
    /// One page of keys, in key order. Pages are separate requests, so an object
    /// that lands during a listing may or may not appear in it.
    List {
        prefix: String,
        token: Option<String>,
    },
    /// Remove an object. As on S3, a key that does not exist also answers `Deleted`.
    Delete {
        key: String,
    },
}

impl Operation {
    pub fn get(key: impl Into<String>) -> Self {
        Self::Get { key: key.into() }
    }
    pub fn put(key: impl Into<String>, condition: Condition, bytes: Vec<u8>) -> Self {
        Self::Put {
            key: key.into(),
            condition,
            bytes,
            checksum: None,
        }
    }
    pub fn put_checked(
        key: impl Into<String>,
        condition: Condition,
        bytes: Vec<u8>,
        checksum: impl Into<String>,
    ) -> Self {
        Self::Put {
            key: key.into(),
            condition,
            bytes,
            checksum: Some(checksum.into()),
        }
    }
    pub fn list(prefix: impl Into<String>, token: Option<String>) -> Self {
        Self::List {
            prefix: prefix.into(),
            token,
        }
    }
    pub fn delete(key: impl Into<String>) -> Self {
        Self::Delete { key: key.into() }
    }
    pub fn json<T: Serialize>(key: String, condition: Condition, value: &T) -> Self {
        Self::put(
            key,
            condition,
            serde_json::to_vec(value).expect("protocol records serialize"),
        )
    }
    /// The object this operation names, or the prefix of a listing.
    pub fn key(&self) -> &str {
        match self {
            Self::Get { key } | Self::Put { key, .. } | Self::Delete { key } => key,
            Self::List { prefix, .. } => prefix,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    Missing,
    Found {
        etag: String,
        bytes: Vec<u8>,
    },
    Stored {
        etag: String,
    },
    /// The condition did not hold. Nothing was written.
    Conflict,
    /// S3's 409 on a conditional write: it met another operation in progress, and may be retried. It
    /// says nothing about the condition. A timer entry sends again. Every other caller treats it as
    /// [`Response::Conflict`].
    Contended,
    Listed {
        keys: Vec<String>,
        /// Present when more keys follow. Pass it back for the next page.
        next: Option<String>,
    },
    /// The key no longer exists, whether or not it did before.
    Deleted,
    /// The outcome is unknown. A write may have taken effect.
    Failed(String),
}

impl Response {
    /// What a conditional write hears when the store refuses it with this HTTP status. `None` for a
    /// status that is no such refusal. The real client and the simulator's bucket both ask this.
    #[must_use]
    pub const fn to_a_refused_write(status: u16) -> Option<Self> {
        match status {
            412 => Some(Self::Conflict),
            409 => Some(Self::Contended),
            _ => None,
        }
    }
    /// Decode a GET result. `Ok(None)` means the object does not exist.
    pub fn object<T: DeserializeOwned>(self) -> Result<Option<(T, String)>, String> {
        match self {
            Self::Missing => Ok(None),
            Self::Found { etag, bytes } => serde_json::from_slice(&bytes)
                .map(|v| Some((v, etag)))
                .map_err(|e| e.to_string()),
            Self::Failed(e) => Err(e),
            Self::Stored { .. }
            | Self::Conflict
            | Self::Contended
            | Self::Listed { .. }
            | Self::Deleted => Err("unexpected response to GET".into()),
        }
    }
}

/// The answer to one [`Operation`], still to come. It borrows the store and the operation for as long as it runs.
pub type Answer<'a> = Pin<Box<dyn Future<Output = Response> + Send + 'a>>;

/// A store that carries out [`Operation`]s: S3 today, and any other store that gives the same answers.
///
/// It is called as `store.execute(&op).await`. Each call is one indivisible step: nothing is held open between two calls.
/// Every failure, whether a dropped connection, a timeout or an error from the store, answers [`Response::Failed`], which
/// the layers above already treat as an unknown outcome. The method returns a boxed future so that a node can hold any
/// store behind one shared pointer, `Arc<dyn ObjectStore>`.
pub trait ObjectStore: fmt::Debug + Send + Sync {
    /// Carry out one operation and answer it.
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a>;
}

/// A shared store is a store, so a caller can hand over an `Arc<dyn ObjectStore>` where a store is asked for.
impl<T: ObjectStore + ?Sized> ObjectStore for Arc<T> {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        (**self).execute(op)
    }
}
