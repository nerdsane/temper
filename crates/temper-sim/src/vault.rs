//! Each node's vault in a run, as `temper-serve`'s `vault_of` makes one when its node is told of a store
//! (`--vault-store`): the same [`Vault`] over the run's one outside world, where the store is an object-store peer off
//! every node that takes the seed's faults like any peer, under the cluster's key table, which the root key the run is
//! configured with wraps. Its draws are serve's own, which are no I/O: [`VaultDraws`], a digest of the root key's seed,
//! the node, the life its program drew and how many that life's vault drew before, as serve's shell gives its vault. A
//! vault is made for one life of its node and dies with it, as serve's dies with its process.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use temper_egress::client::Client;
use temper_egress::secret::inbound::Delivery;
use temper_egress::vault::Vault;
use temper_host::VaultDraws;
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, Text};
use temper_kernel::keys::{KeyTable, RootKey, VaultKey};
use temper_kernel::outside::Journaled;
use temper_kernel::seal::{KeyBytes, KeyMaterial};
use temper_wasm::Verifier;

use crate::outside::Outside;

/// Where a run's nodes keep the key table and the vault, as a node's program is told: the store's address with the path
/// every object's name starts with (`--vault-store`), and the cluster's name, one segment, which every key's object is
/// under (serve's `--bucket`), with the run's outside world the store is a peer in, which every node reaches it through.
/// A run with one needs [`crate::Options::root_key`] too. A run that also gives [`crate::Options::outside`] gives it the
/// same world: a clone of an [`Outside`] is that world.
#[derive(Clone)]
pub struct VaultAt {
    pub store: String,
    pub cluster: String,
    pub world: Outside,
}

impl Debug for VaultAt {
    /// Where the store is and the cluster's name, as what the world holds is the run's.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultAt")
            .field("store", &self.store)
            .field("cluster", &self.cluster)
            .finish_non_exhaustive()
    }
}

/// A vault's work on the store under way, as the run's caller polls it while the run moves.
pub type OnTheStore<T> = Pin<Box<dyn Future<Output = T>>>;

/// One delivery handed to `NodeVault::verifying`: HTTP method, path, headers, body, route parameters, and node time.
pub type HookDelivery = (
    String,
    String,
    Vec<(String, String)>,
    Vec<u8>,
    SortedMap<Name, Text>,
    u64,
);

/// A node's vault, as its program makes one from what it is told.
pub(crate) type NodesVault = Vault<RootKey, VaultDraws>;

/// The vault one life of one node keeps, as a caller of [`crate::Sim`] holds it: the run carries out on it and reads it
/// ([`crate::Sim::carry_out`]), and what it is stays the simulator's.
#[derive(Clone)]
pub struct NodeVault(pub(crate) Arc<NodesVault>);

impl Debug for NodeVault {
    /// That it is one, as what it holds is a client and keys.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NodeVault")
    }
}

impl NodeVault {
    /// Whether this is that one, and not another life's.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// This vault carrying out what one commit changed outside every actor, with the value a request presented, as
    /// serve's shell runs `Vault::carry_out`: whether it was, once its steps on the store have ended. Its steps go over
    /// the run's outside world, so it goes on as the run's caller polls it while the run moves.
    pub fn carrying(&self, change: Journaled, value: Vec<u8>) -> OnTheStore<bool> {
        let vault = Arc::clone(&self.0);
        Box::pin(async move { vault.carry_out(&change, &value).await.is_ok() })
    }

    /// This vault putting a file's bytes on the store, as serve's shell runs `Vault::put_file`: whether they are there.
    pub fn storing(&self, object: String, bytes: Vec<u8>) -> OnTheStore<bool> {
        let vault = Arc::clone(&self.0);
        Box::pin(async move { vault.put_file(&object, &bytes).await.is_ok() })
    }

    /// This vault reading a file of the size its record names off the store, through `Vault::file`, which reads it a
    /// part at a time as serve's shell sends it: none if the store could not be read.
    pub fn fetching(&self, object: String, size: u64) -> OnTheStore<Option<Option<Vec<u8>>>> {
        let vault = Arc::clone(&self.0);
        Box::pin(async move { vault.file(&object, size).await.ok() })
    }

    /// Whether a delivery to an inbound route verifies under its sealed verifying module and the route's keys at
    /// their tenant-log versions, as serve's shell runs `Vault::verifies`: `None` is a store that could not be read
    /// now.
    pub fn verifying(
        &self,
        verifier: Verifier,
        keys: Vec<(VaultKey, Option<u64>)>,
        (method, path, headers, body, params, now_ms): HookDelivery,
    ) -> Pin<Box<dyn Future<Output = Option<bool>>>> {
        let vault = Arc::clone(&self.0);
        Box::pin(async move {
            let delivery = Delivery {
                method: &method,
                path: &path,
                headers: &headers,
                body: &body,
                params: &params,
                now_ms,
            };
            vault.verifies(&verifier, &keys, &delivery).await
        })
    }
}

/// A vault as serve's `vault_of` makes one: the key table under the cluster's name and root key, and the store reached
/// by the one client over this world. What it says when it can't be made is serve's reason not to serve.
pub(crate) fn made(at: &VaultAt, node: u64, root: KeyBytes, draws: VaultDraws) -> Result<NodesVault, &'static str> {
    let table = KeyTable::new(&at.cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root)))
        .map_err(|_| "the vault's cluster is no one segment")?;
    // Its node's own turns poll its work, so a step it has on the wire is that node's wait (`WaitKind::Wire`).
    let client = Client::over(Box::new(at.world.polled_by(node)));
    Vault::new(client, &at.store, table, draws).map_err(|_| "the vault's store is no URL the one parse takes")
}

/// Whether a run can make its nodes' vaults from this, as serve refuses to start a node it can't make one for.
pub(crate) fn can_be_made(at: &VaultAt, root: KeyBytes) -> Result<(), &'static str> {
    made(at, 0, root, VaultDraws::new(root, 0, 0)).map(drop)
}

/// The vault each node keeps for its life now, made the first time that life asks for it.
#[derive(Default)]
pub(crate) struct Vaults {
    of: Mutex<BTreeMap<u64, (u64, NodeVault)>>,
}

impl Debug for Vaults {
    /// Which life of which node keeps one, as what each holds is a client and keys.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let of = self.of.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_map()
            .entries(of.iter().map(|(node, (life, _))| (*node, *life)))
            .finish()
    }
}

impl Vaults {
    /// The vault of this life of this node, whose program drew this number as it began: the one it already keeps, or a
    /// new one, drawing as serve's under the root key for this node and that number, since a life before it took its own
    /// with it.
    pub(crate) fn of_a_life(
        &self,
        (node, life, drawn): (u64, u64, u64),
        at: &VaultAt,
        root: KeyBytes,
    ) -> Option<NodeVault> {
        let mut of = self.of.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((kept, vault)) = of.get(&node)
            && *kept == life
        {
            return Some(vault.clone());
        }
        let vault = NodeVault(Arc::new(made(at, node, root, VaultDraws::new(root, node, drawn)).ok()?));
        of.insert(node, (life, vault.clone()));
        Some(vault)
    }
}
