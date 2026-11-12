//! Where each node of a run keeps the key table and the vault, as a node's program is told (`--vault-store`).

/// Where a run's nodes keep the key table and the vault, as a node's program is told: the store's address with the path
/// every object's name starts with (`--vault-store`), and the cluster's name, one segment, which every key's object is
/// under (serve's `--bucket`). A run with one needs [`crate::Options::root_key`] and [`crate::Options::outside`] too.
#[derive(Clone, Debug)]
pub struct VaultAt {
    pub store: String,
    pub cluster: String,
}
