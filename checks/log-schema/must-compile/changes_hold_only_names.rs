//! Every form of a change to a store outside every actor, and all each holds, with no `..`: a form that
//! gained a value or bytes stops this program's build. What a key's id holds is closed by its makers, whose
//! arguments are here too.

use temper_ir::limits::Bytes;
use temper_ir::scope::{AppScope, TenantScope};
use temper_ir::values::{Blob, Name, OpaqueId};
use temper_kernel::keys::{KeyId, TenantKey};
use temper_kernel::outside::OutsideChange;
use temper_kernel::scope::ScopeHandle;

pub fn names(change: OutsideChange) -> (Option<KeyId>, Option<Name>, Option<Blob>) {
    match change {
        OutsideChange::KeyMade { key } | OutsideChange::KeyDestroyed { key } => (Some(key), None, None),
        OutsideChange::VaultSealed { handle } | OutsideChange::VaultRemoved { handle } => (None, Some(handle), None),
        OutsideChange::BlobStored { blob } | OutsideChange::BlobRemoved { blob } => (None, None, Some(blob)),
    }
}

pub fn hash_and_size(blob: Blob) -> (Vec<u8>, Bytes) {
    let Blob { hash, size } = blob;
    (hash, size)
}

pub const MAKERS: (
    fn(&ScopeHandle<TenantScope>, TenantKey) -> KeyId,
    fn(&ScopeHandle<AppScope>) -> KeyId,
    fn(&ScopeHandle<TenantScope>, OpaqueId) -> KeyId,
    fn(&ScopeHandle<AppScope>, Name, OpaqueId) -> KeyId,
    fn(&ScopeHandle<AppScope>, Name, OpaqueId, Name) -> KeyId,
) = (
    KeyId::of_tenant,
    KeyId::of_app,
    KeyId::of_user,
    KeyId::per_record,
    KeyId::short_lived,
);
