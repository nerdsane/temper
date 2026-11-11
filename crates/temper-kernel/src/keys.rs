//! The key table (S-LOG-04): a small table of per-tenant, per-app and per-user keys, and the per-record and
//! short-lived keys of S-IR-04's marks, one object per key under the cluster's prefix on the store that holds
//! blob bytes. It sits outside every actor, since a key held in an actor would survive in that actor's old
//! files. Each object is the key wrapped by the cluster's root key from configuration, or by a KMS plugin,
//! which is another [`KeyWrapper`].
//!
//! Everything that decides is here, and it moves no byte: the table says what a shell is to do to the store
//! as [`ObjectStep`]s, as the step says what a move does. A key's id comes from a scope handle, like all key
//! text (S-TENANT-01), so a request or a record can't name another scope's key. Making or destroying a key
//! takes a [`Journaled`], which only a commit that names that change gives, so no change to the table goes
//! unjournaled.
//!
//! A [`VaultKey`] is here too, though the vault's sealed values are no part of this table: what a change to the
//! vault names, which takes its scope from the data key its app's handle made.
//!
//! Not built here: the store that holds blob bytes has no shell yet, so nothing moves these steps but what
//! `checks/49-one-log-schema` stands in with.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::mem::size_of;

use temper_ir::errors::InputError;
use temper_ir::scope::{ActorId, AppScope, TenantScope};
use temper_ir::values::{Name, OpaqueId};

use crate::outside::{Journaled, OutsideChange};
use crate::scope::{ScopeHandle, id_bits};
use crate::seal::{KeyMaterial, Nonce, open, seal};

/// Where every key's object sits, under the cluster's prefix.
const KEYS: &str = "keys";
/// Where the destroyed-key list sits, under the cluster's prefix: one empty object per id, so that adding
/// to the list takes no read of it, and two nodes adding at once lose neither.
const DESTROYED: &str = "destroyed-keys";

/// A tenant's keys, each one of its per-tenant keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TenantKey {
    Data,
    /// What keys its principal ids (S-AUTH-01).
    Identity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyKind {
    Tenant(TenantKey),
    App,
    User { user: OpaqueId },
    PerRecord { record: Name, of: OpaqueId },
    ShortLived { record: Name, of: OpaqueId, field: Name },
}

/// Which key: what the log, the destroyed-key list and the object's name all know it by. It is made from a
/// handle, or read back from what the kernel wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyId {
    /// The key prefix of the scope it belongs to, as the handle gave it.
    scope: String,
    kind: KeyKind,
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
pub(crate) fn bytes_of_hex(text: &str) -> Option<Vec<u8>> {
    let (pairs, odd) = text.as_bytes().as_chunks::<{ size_of::<u16>() }>();
    let mut bytes = Vec::new();
    for pair in pairs {
        let digits = core::str::from_utf8(pair).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    (odd.is_empty() && hex_of(&bytes) == text).then_some(bytes)
}

fn opaque_of_hex(text: &str) -> Option<OpaqueId> {
    OpaqueId::parse(&String::from_utf8(bytes_of_hex(text)?).ok()?).ok()
}

fn hex_of_opaque(opaque: &OpaqueId) -> String {
    hex_of(opaque.to_string().as_bytes())
}

/// Whether this text is a tenant's key prefix, and whether it is an app's: what [`ScopeHandle`] writes.
fn is_scope_prefix(text: &str, wants_app: bool) -> bool {
    let Some((tenant, after)) = text.strip_prefix('t').and_then(|rest| rest.split_once('-')) else {
        return false;
    };
    let after_is_well_formed = if wants_app {
        let bits = after.strip_prefix('a').and_then(|rest| rest.strip_suffix('-'));
        bits.and_then(id_bits).is_some()
    } else {
        after.is_empty()
    };
    id_bits(tenant).is_some() && after_is_well_formed
}

impl KeyId {
    /// One of a tenant's keys.
    pub fn of_tenant(tenant: &ScopeHandle<TenantScope>, key: TenantKey) -> Self {
        Self {
            scope: tenant.tenant_key_prefix(),
            kind: KeyKind::Tenant(key),
        }
    }

    /// What every name in this key's scope starts with, as the handle it was made from wrote it.
    pub fn scope_prefix(&self) -> &str {
        &self.scope
    }

    /// An app's data key.
    pub fn of_app(app: &ScopeHandle<AppScope>) -> Self {
        Self {
            scope: app.app_key_prefix(),
            kind: KeyKind::App,
        }
    }

    /// A user's key. A tenant's users share its apps, so it is the tenant's.
    pub fn of_user(tenant: &ScopeHandle<TenantScope>, user: OpaqueId) -> Self {
        Self {
            scope: tenant.tenant_key_prefix(),
            kind: KeyKind::User { user },
        }
    }

    /// The key a third party's values are sealed under, of their own record (S-IR-04).
    pub fn per_record(app: &ScopeHandle<AppScope>, record: Name, of: OpaqueId) -> Self {
        Self {
            scope: app.app_key_prefix(),
            kind: KeyKind::PerRecord { record, of },
        }
    }

    /// The key a short-lived value is sealed under, which a later move or a stated expiry destroys (S-IR-04).
    pub fn short_lived(app: &ScopeHandle<AppScope>, record: Name, of: OpaqueId, field: Name) -> Self {
        Self {
            scope: app.app_key_prefix(),
            kind: KeyKind::ShortLived { record, of, field },
        }
    }

    /// The one text this id has, which an object's name ends in and the log holds. An id's own text goes in
    /// hex, so no value can make two ids one text or climb out of the prefix it sits under.
    pub fn text(&self) -> String {
        let tail = match &self.kind {
            KeyKind::Tenant(TenantKey::Data) => String::from("data"),
            KeyKind::Tenant(TenantKey::Identity) => String::from("identity"),
            KeyKind::App => String::from("app"),
            KeyKind::User { user } => format!("user/{}", hex_of_opaque(user)),
            KeyKind::PerRecord { record, of } => format!("record/{}/{}", record.as_str(), hex_of_opaque(of)),
            KeyKind::ShortLived { record, of, field } => format!(
                "short-lived/{}/{}/{}",
                record.as_str(),
                hex_of_opaque(of),
                field.as_str()
            ),
        };
        format!("{}/{tail}", self.scope)
    }

    /// Reads what [`KeyId::text`] writes, and refuses any other text, so one id has one text. The words of a kind
    /// are held only there: of the kinds this many parts can be, the id is the one that writes this text. Only
    /// what the kernel wrote comes here, so nothing a caller sends picks a key.
    pub(crate) fn parse(text: &str) -> Result<Self, InputError> {
        let misread = InputError::Malformed { reading: "a key's id" };
        let (scope, tail) = text.split_once('/').ok_or(misread)?;
        let parts: Vec<&str> = tail.split('/').collect();
        let of = |part: &str| opaque_of_hex(part).ok_or(misread);
        let kinds = match parts.as_slice() {
            [_] => vec![
                KeyKind::Tenant(TenantKey::Data),
                KeyKind::Tenant(TenantKey::Identity),
                KeyKind::App,
            ],
            [_, user] => vec![KeyKind::User { user: of(user)? }],
            [_, record, opaque] => vec![KeyKind::PerRecord {
                record: Name::parse(record)?,
                of: of(opaque)?,
            }],
            [_, record, opaque, field] => vec![KeyKind::ShortLived {
                record: Name::parse(record)?,
                of: of(opaque)?,
                field: Name::parse(field)?,
            }],
            _ => return Err(misread),
        };
        let ids = kinds.into_iter().map(|kind| Self {
            scope: String::from(scope),
            kind,
        });
        for id in ids {
            let wants_app = !matches!(id.kind, KeyKind::Tenant(_) | KeyKind::User { .. });
            if is_scope_prefix(scope, wants_app) && id.text() == text {
                return Ok(id);
            }
        }
        Err(misread)
    }
}

/// Which of the vault's keys: what a change to the vault names (S-DOOR-03). A tenant has one vault, journaled in
/// its one platform log (S-LOG-11), and its keys are named per app and scoped to the app or to one user, so a name
/// alone would be every app's. Its scope comes from its app's data key, which only that app's handle makes, so an
/// app's id in a request finds that key and never becomes a scope. Otherwise it is read back from what the kernel
/// wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultKey {
    /// The data key of the app it is named in, which seals its value.
    app: KeyId,
    /// The one user it is scoped to. With none it is scoped to the app.
    user: Option<OpaqueId>,
    name: Name,
}

impl VaultKey {
    /// A key in the app this data key is of, and no other key has an app to give.
    fn in_app(app: &KeyId, user: Option<OpaqueId>, name: Name) -> Option<Self> {
        matches!(app.kind, KeyKind::App).then(|| Self {
            app: app.clone(),
            user,
            name,
        })
    }

    /// A key scoped to the app this data key is of.
    pub fn of_app(app: &KeyId, name: Name) -> Option<Self> {
        Self::in_app(app, None, name)
    }

    /// A key scoped to one user of the app this data key is of.
    pub fn of_user(app: &KeyId, user: OpaqueId, name: Name) -> Option<Self> {
        Self::in_app(app, Some(user), name)
    }

    /// The name it goes by, which is the only thing anything but the vault and the door ever holds of it.
    pub const fn name(&self) -> &Name {
        &self.name
    }

    /// The one text this key has, which the log holds. A user's id goes in hex, as in a [`KeyId`], so no value
    /// can make two keys one text.
    pub fn text(&self) -> String {
        let name = self.name.as_str();
        match &self.user {
            None => format!("{}/app/{name}", self.app.scope),
            Some(user) => format!("{}/user/{user}/{name}", self.app.scope),
        }
    }

    /// Reads what [`VaultKey::text`] writes, and refuses any other text, so one key has one text. How many parts
    /// there are says which scope it is, and writing it back holds every word to that. Only what the kernel wrote
    /// comes here, so nothing a caller sends picks a key. Its app's data key is read back by `read_back`, which is
    /// [`KeyId::parse`] as one of the kernel's readers of what it wrote hands it on, from the text a data key of that
    /// app has, so no id is made here.
    pub(crate) fn parse(text: &str, read_back: impl Fn(&str) -> Result<KeyId, InputError>) -> Result<Self, InputError> {
        let misread = InputError::Malformed { reading: "a vault key" };
        let (prefix, tail) = text.split_once('/').ok_or(misread)?;
        let app = read_back(&format!("{prefix}/app")).map_err(|_| misread)?;
        let parts: Vec<&str> = tail.split('/').collect();
        let (user, name) = match parts.as_slice() {
            [_, name] => (None, *name),
            // A user's id is what their tenant's door made it, and it may hold a slash.
            [_, user @ .., name] => (Some(OpaqueId::parse(&user.join("/")).map_err(|_| misread)?), *name),
            _ => return Err(misread),
        };
        let Some(key) = Self::in_app(&app, user, Name::parse(name)?) else {
            return Err(misread);
        };
        if key.text() == text { Ok(key) } else { Err(misread) }
    }
}

/// In the order of its app's key prefix, then its user, then its name, as it was when it held the prefix itself:
/// every vault key's data key is an app's, so the prefix says which.
impl PartialOrd for VaultKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for VaultKey {
    fn cmp(&self, other: &Self) -> Ordering {
        (&self.app.scope, &self.user, &self.name).cmp(&(&other.app.scope, &other.user, &other.name))
    }
}

/// Why the table can't do what it was asked. It holds no text from what it read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyTableError {
    /// The journaled change is not this one, so no commit names what was asked.
    NotWhatWasJournaled,
    /// The object does not open under this wrapper for this id: another key's, another cluster's or changed.
    DoesNotOpen,
    /// A plugin could not do what it was asked.
    WrapperFailed,
}

/// What keeps a key unreadable in its object: the cluster's root key, or a KMS plugin.
pub trait KeyWrapper {
    /// The object's bytes for this key.
    fn wrap_key(&self, id: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> Result<Vec<u8>, KeyTableError>;
    /// The key an object's bytes hold, if they are this id's under this wrapper.
    fn unwrap_key(&self, id: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError>;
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
    fn wrap_key(&self, id: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> Result<Vec<u8>, KeyTableError> {
        let mut object = nonce.0.to_vec();
        object.extend(seal(&self.0, nonce, id.text().as_bytes(), &plain.0));
        Ok(object)
    }

    fn unwrap_key(&self, id: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        let (nonce, sealed) = object.split_first_chunk().ok_or(KeyTableError::DoesNotOpen)?;
        let plain = open(&self.0, &Nonce(*nonce), id.text().as_bytes(), sealed).ok_or(KeyTableError::DoesNotOpen)?;
        let bytes = plain.try_into().map_err(|_| KeyTableError::DoesNotOpen)?;
        Ok(KeyMaterial::from_bytes(bytes))
    }
}

/// What a shell is to do to the store that holds the table.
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

    /// Stores a key a journaled move made.
    pub fn make(&self, made: &Journaled, plain: &KeyMaterial, nonce: &Nonce) -> Result<ObjectStep, KeyTableError> {
        let OutsideChange::KeyMade { key } = made.change() else {
            return Err(KeyTableError::NotWhatWasJournaled);
        };
        Ok(ObjectStep::Write {
            object: self.object_of(key),
            bytes: self.wrapper.wrap_key(key, plain, nonce)?,
        })
    }

    /// Destroys a key a journaled move destroyed, by these steps in order: its id goes on the list, and then
    /// its object goes, so only the copies S-LOG-08 ages out remain. A crash between them leaves a key on the
    /// list, which these steps run again finish, and the other order could leave a key gone from here and on
    /// no list, which a restore would bring back.
    pub fn destroy(&self, destroyed: &Journaled) -> Result<Vec<ObjectStep>, KeyTableError> {
        let OutsideChange::KeyDestroyed { key } = destroyed.change() else {
            return Err(KeyTableError::NotWhatWasJournaled);
        };
        Ok(vec![
            ObjectStep::Delete {
                object: self.object_of(key),
            },
            ObjectStep::Write {
                object: format!("{}{}", self.destroyed_prefix(), key.text()),
                bytes: Vec::new(),
            },
        ])
    }

    /// What destroys, in a store a restore brought back, the key this entry of the destroyed-key list names,
    /// which a restore does for every entry before it serves (S-LOG-08).
    pub fn destroy_listed(&self, entry: &str) -> Result<ObjectStep, InputError> {
        let misread = InputError::Malformed {
            reading: "an entry of the destroyed-key list",
        };
        let key = KeyId::parse(entry.strip_prefix(&self.destroyed_prefix()).ok_or(misread)?)?;
        Ok(ObjectStep::Delete {
            object: self.object_of(&key),
        })
    }

    /// The key an object holds, which the shell read from where [`KeyTable::object_of`] says.
    pub fn open(&self, key: &KeyId, object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        self.wrapper.unwrap_key(key, object)
    }

    /// The object that holds the data key this vault key's value is sealed under, which is its app's (S-DOOR-03).
    pub fn object_of_sealing(&self, key: &VaultKey) -> String {
        self.object_of(&key.app)
    }

    /// The data key this vault key's value is sealed under, which the shell read from where
    /// [`KeyTable::object_of_sealing`] says.
    pub fn open_sealing(&self, key: &VaultKey, object: &[u8]) -> Result<KeyMaterial, KeyTableError> {
        self.open(&key.app, object)
    }
}
