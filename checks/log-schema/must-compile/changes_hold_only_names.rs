//! Every form of a change to a store outside every actor, and all each holds, with no `..`: a form that
//! gained a value or bytes stops this program's build. A key's id has its own closed forms here too.

use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Blob, Name, OpaqueId};
use temper_kernel::keys::{KeyId, TenantKey};
use temper_kernel::outside::OutsideChange;

pub fn names(change: OutsideChange) -> (Option<KeyId>, Option<Name>, Option<Blob>) {
    match change {
        OutsideChange::KeyMade { key } | OutsideChange::KeyDestroyed { key } => (Some(key), None, None),
        OutsideChange::VaultSealed { handle } | OutsideChange::VaultRemoved { handle } => (None, Some(handle), None),
        OutsideChange::BlobStored { blob } | OutsideChange::BlobRemoved { blob } => (None, None, Some(blob)),
    }
}

pub fn hash_and_size(blob: Blob) -> (Vec<u8>, temper_ir::limits::Bytes) {
    let Blob { hash, size } = blob;
    (hash, size)
}

pub fn parts(key: KeyId) -> (TenantId, Option<AppId>, Option<TenantKey>, Option<OpaqueId>, Option<Name>, Option<Name>) {
    match key {
        KeyId::Tenant { tenant, key } => (tenant, None, Some(key), None, None, None),
        KeyId::App { tenant, app } => (tenant, Some(app), None, None, None, None),
        KeyId::User { tenant, user } => (tenant, None, None, Some(user), None, None),
        KeyId::PerRecord { tenant, app, record, of } => (tenant, Some(app), None, Some(of), Some(record), None),
        KeyId::ShortLived { tenant, app, record, of, field } => {
            (tenant, Some(app), None, Some(of), Some(record), Some(field))
        }
    }
}
