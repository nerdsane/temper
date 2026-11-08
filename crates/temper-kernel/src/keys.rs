//! The key table (S-LOG-04): a small table of per-tenant, per-app and per-user keys, and the per-record and
//! short-lived keys of S-IR-04's marks, one object per key under the cluster's prefix on the store that holds
//! blob bytes. It sits outside every actor, since a key held in an actor would survive in that actor's old
//! files. Each object is the key wrapped by the cluster's root key from configuration, or by a KMS plugin,
//! which is another [`KeyWrapper`].
//!
//! Everything that decides is here, and it moves no byte: the table says what a shell is to do to the store
//! as [`ObjectStep`]s, as the step says what a move does. Making or destroying a key takes a [`Journaled`],
//! which only a commit that names that change gives, so no change to the table goes unjournaled.
//!
//! Not built here: the store that holds blob bytes has no shell yet, so nothing moves these steps but what
//! `checks/49-one-log-schema` stands in with.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;

use temper_ir::errors::InputError;
use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Name, OpaqueId};

use crate::outside::{Journaled, OutsideChange};
use crate::scope::id_bits;
use crate::seal::{KeyMaterial, Nonce, open, seal};

/// Where every key's object sits, under the cluster's prefix.
const KEYS: &str = "keys";
/// Where the destroyed-key list sits, under the cluster's prefix: one empty object per id, so that adding
/// to the list takes no read of it, and two nodes adding at once lose neither.
const DESTROYED: &str = "destroyed-keys";

/// A tenant's keys, each one of its per-tenant keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TenantKey {
    Data,
    /// What it signs its principal ids with (S-AUTH-01).
    Identity,
}

/// Which key. The list is closed, and a key's id is what the log, the destroyed-key list and the object's
/// name all know it by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeyId {
    Tenant {
        tenant: TenantId,
        key: TenantKey,
    },
    App {
        tenant: TenantId,
        app: AppId,
    },
    User {
        tenant: TenantId,
        user: OpaqueId,
    },
    /// A third party's values, sealed under a key of their own record (S-IR-04).
    PerRecord {
        tenant: TenantId,
        app: AppId,
        record: Name,
        of: OpaqueId,
    },
    /// A short-lived value, sealed under a key a later move or a stated expiry destroys (S-IR-04).
    ShortLived {
        tenant: TenantId,
        app: AppId,
        record: Name,
        of: OpaqueId,
        field: Name,
    },
}

/// These bytes as a part of a text no separator or dot segment can be in.
pub(crate) fn hex_of(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// The bytes [`hex_of`] wrote this from, only from the one text that writes them.
fn bytes_of_hex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().as_chunks::<{ size_of::<u16>() }>();
    let mut bytes = Vec::new();
    for pair in pairs.0 {
        let digits = core::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    (pairs.1.is_empty() && hex_of(&bytes) == text).then_some(bytes)
}

fn opaque_of_hex(text: &str) -> Option<OpaqueId> {
    Some(OpaqueId::new(String::from_utf8(bytes_of_hex(text)?).ok()?))
}

impl KeyId {
    /// The one text this id has, which an object's name ends in and the log holds. An id's own text goes
    /// in hex, so no value can make two ids one text or climb out of the prefix it sits under.
    pub fn text(&self) -> String {
        match self {
            Self::Tenant { tenant, key } => {
                let word = match key {
                    TenantKey::Data => "data",
                    TenantKey::Identity => "identity",
                };
                format!("tenant/{:032x}/{word}", tenant.bits())
            }
            Self::App { tenant, app } => format!("app/{:032x}/{:032x}", tenant.bits(), app.bits()),
            Self::User { tenant, user } => {
                format!("user/{:032x}/{}", tenant.bits(), hex_of(user.as_str().as_bytes()))
            }
            Self::PerRecord {
                tenant,
                app,
                record,
                of,
            } => format!(
                "record/{:032x}/{:032x}/{}/{}",
                tenant.bits(),
                app.bits(),
                record.as_str(),
                hex_of(of.as_str().as_bytes())
            ),
            Self::ShortLived {
                tenant,
                app,
                record,
                of,
                field,
            } => format!(
                "short-lived/{:032x}/{:032x}/{}/{}/{}",
                tenant.bits(),
                app.bits(),
                record.as_str(),
                hex_of(of.as_str().as_bytes()),
                field.as_str()
            ),
        }
    }

    /// Reads what [`KeyId::text`] writes, and refuses any other text, so one id has one text.
    pub fn parse(text: &str) -> Result<Self, InputError> {
        let misread = InputError::Malformed { reading: "a key's id" };
        let tenant = |part: &str| id_bits(part).map(TenantId::new).ok_or(misread);
        let app = |part: &str| id_bits(part).map(AppId::new).ok_or(misread);
        let of = |part: &str| opaque_of_hex(part).ok_or(misread);
        let mut parts = text.split('/');
        let mut next = || parts.next().ok_or(misread);
        let id = match next()? {
            "tenant" => Self::Tenant {
                tenant: tenant(next()?)?,
                key: match next()? {
                    "data" => TenantKey::Data,
                    "identity" => TenantKey::Identity,
                    _ => return Err(misread),
                },
            },
            "app" => Self::App {
                tenant: tenant(next()?)?,
                app: app(next()?)?,
            },
            "user" => Self::User {
                tenant: tenant(next()?)?,
                user: of(next()?)?,
            },
            "record" => Self::PerRecord {
                tenant: tenant(next()?)?,
                app: app(next()?)?,
                record: Name::parse(next()?)?,
                of: of(next()?)?,
            },
            "short-lived" => Self::ShortLived {
                tenant: tenant(next()?)?,
                app: app(next()?)?,
                record: Name::parse(next()?)?,
                of: of(next()?)?,
                field: Name::parse(next()?)?,
            },
            _ => return Err(misread),
        };
        if id.text() == text { Ok(id) } else { Err(misread) }
    }
}

/// Why the table can't do what it was asked. It holds no text from what it read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTableError {
    /// The journaled change is not this one, so no commit names what was asked.
    NotWhatWasJournaled,
    /// The object does not open under this wrapper for this id: another key's, another cluster's or changed.
    DoesNotOpen,
    /// What a plugin's wrapper was asked could not be done.
    WrapperFailed,
    Input(InputError),
}

impl From<InputError> for KeyTableError {
    fn from(why: InputError) -> Self {
        Self::Input(why)
    }
}

/// What keeps a key unreadable in its object: the cluster's root key, or a KMS plugin.
pub trait KeyWrapper {
    /// The object's bytes for this key.
    fn wrap(&self, id: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> Result<Vec<u8>, KeyTableError>;
    /// The key an object's bytes hold, if they are this id's under this wrapper.
    fn unwrap(&self, id: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError>;
}

/// The cluster's root key, from configuration. Like any key it can't be printed or written.
pub struct RootKey(KeyMaterial);

impl RootKey {
    pub const fn from_configuration(key: KeyMaterial) -> Self {
        Self(key)
    }
}

impl KeyWrapper for RootKey {
    /// The nonce, then the key sealed under the root key and bound to its id, so an object copied under
    /// another id does not open.
    fn wrap(&self, id: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> Result<Vec<u8>, KeyTableError> {
        let mut object = nonce.0.to_vec();
        object.extend(seal(&self.0, nonce, id.text().as_bytes(), &plain.0));
        Ok(object)
    }

    fn unwrap(&self, id: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        let (nonce, sealed) = object.split_first_chunk().ok_or(KeyTableError::DoesNotOpen)?;
        let plain = open(&self.0, &Nonce(*nonce), id.text().as_bytes(), sealed).ok_or(KeyTableError::DoesNotOpen)?;
        let bytes = plain.try_into().map_err(|_| KeyTableError::DoesNotOpen)?;
        Ok(KeyMaterial::from_bytes(bytes))
    }
}

/// What a shell is to do to the store that holds the table, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectStep {
    Write { object: String, bytes: Vec<u8> },
    Delete { object: String },
}

/// The key table of one cluster.
pub struct KeyTable<W: KeyWrapper> {
    cluster: ActorId,
    wrapper: W,
}

impl<W: KeyWrapper> KeyTable<W> {
    /// The table under this cluster's prefix, one segment by the rule an actor's id keeps to.
    pub fn new(cluster: &str, wrapper: W) -> Result<Self, InputError> {
        Ok(Self {
            cluster: ActorId::new(cluster)?,
            wrapper,
        })
    }

    /// The object that holds this key.
    pub fn object_of(&self, key: &KeyId) -> String {
        format!("{}/{KEYS}/{}", self.cluster.as_str(), key.text())
    }

    /// What a listing of the destroyed-key list starts with.
    pub fn destroyed_prefix(&self) -> String {
        format!("{}/{DESTROYED}/", self.cluster.as_str())
    }

    /// The key an object of the destroyed-key list names.
    pub fn destroyed_key(&self, object: &str) -> Result<KeyId, InputError> {
        let misread = InputError::Malformed {
            reading: "an entry of the destroyed-key list",
        };
        KeyId::parse(object.strip_prefix(&self.destroyed_prefix()).ok_or(misread)?)
    }

    /// Stores a key a journaled move made.
    pub fn make(&self, made: &Journaled, plain: &KeyMaterial, nonce: &Nonce) -> Result<ObjectStep, KeyTableError> {
        let OutsideChange::KeyMade { key } = made.change() else {
            return Err(KeyTableError::NotWhatWasJournaled);
        };
        Ok(ObjectStep::Write {
            object: self.object_of(key),
            bytes: self.wrapper.wrap(key, plain, nonce)?,
        })
    }

    /// Destroys a key a journaled move destroyed: its id goes on the list, and then its object goes, so only
    /// the copies S-LOG-08 ages out remain. In this order, since a crash between them leaves a key on the
    /// list, which a restore destroys and these steps run again finish, and the other order could leave a
    /// key gone from here and on no list, which a restore would bring back.
    pub fn destroy(&self, destroyed: &Journaled) -> Result<[ObjectStep; 2], KeyTableError> {
        let OutsideChange::KeyDestroyed { key } = destroyed.change() else {
            return Err(KeyTableError::NotWhatWasJournaled);
        };
        Ok([
            ObjectStep::Write {
                object: format!("{}{}", self.destroyed_prefix(), key.text()),
                bytes: Vec::new(),
            },
            ObjectStep::Delete {
                object: self.object_of(key),
            },
        ])
    }

    /// The key an object holds, which the shell read from where [`KeyTable::object_of`] says.
    pub fn open(&self, key: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        self.wrapper.unwrap(key, object)
    }
}
