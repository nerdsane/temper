//! Each node's vault in a run, as `temper-serve`'s `vault_of` makes one when its node is told of a store
//! (`--vault-store`): the same [`Vault`] over the run's one outside world, where the store is an object-store peer off
//! every node that takes the seed's faults like any peer, under the cluster's key table, which the root key the run is
//! configured with wraps. Its draws are not serve's: serve's are no I/O but a derivation of its own (`ShellDraws` in
//! temper-serve.rs, a SHA-256 of the root key's seed, the node, its boot and a count), which no run here makes. Here they
//! are the seed's, a stream of its own for each life of each node, folding in its node and its boot as serve's do, so no
//! life draws the keys or nonces another drew. That is short of C-09, which substitutes only the I/O boundary: DST runs
//! none of serve's derivation until it is production code both call. A vault is made for one life of its node and dies
//! with it, as serve's dies with its process.

use std::collections::BTreeMap;
use std::fmt::{self, Debug};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use temper_egress::client::Client;
use temper_egress::vault::{Draws, Vault};
use temper_kernel::keys::{KeyTable, RootKey};
use temper_kernel::outside::Journaled;
use temper_kernel::seal::{KeyBytes, KeyMaterial};
use temperd_dst::Schedule;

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

/// The randomness one life of one node's vault draws its keys and nonces from in a run: the seed's, a stream of its
/// own, as the module doc says, where serve's shell gives its vault `ShellDraws`.
pub struct VaultDraws(Mutex<Schedule>);

impl VaultDraws {
    /// The stream of this life of this node, in the run of this seed.
    fn of(seed: u64, node: u64, life: u64) -> Self {
        Self(Mutex::new(Schedule::stream(
            seed,
            &format!("the vault of node {node}, life {life}"),
        )))
    }
}

impl Draws for VaultDraws {
    fn draw(&self) -> u64 {
        let mut drawn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let high = drawn.choose(1 << 32) as u64;
        let low = drawn.choose(1 << 32) as u64;
        (high << 32) | low
    }
}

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
    pub fn carrying(&self, change: Journaled, value: Vec<u8>) -> Pin<Box<dyn Future<Output = bool>>> {
        let vault = Arc::clone(&self.0);
        Box::pin(async move { vault.carry_out(&change, &value).await.is_ok() })
    }
}

/// A vault as serve's `vault_of` makes one: the key table under the cluster's name and root key, and the store reached
/// by the one client over this world. What it says when it can't be made is serve's reason not to serve.
pub(crate) fn made(at: &VaultAt, root: KeyBytes, draws: VaultDraws) -> Result<NodesVault, &'static str> {
    let table = KeyTable::new(&at.cluster, RootKey::from_configuration(KeyMaterial::from_bytes(root)))
        .map_err(|_| "the vault's cluster is no one segment")?;
    let client = Client::over(Box::new(at.world.clone()));
    Vault::new(client, &at.store, table, draws).map_err(|_| "the vault's store is no URL the one parse takes")
}

/// Whether a run can make its nodes' vaults from this, as serve refuses to start a node it can't make one for.
pub(crate) fn can_be_made(at: &VaultAt, root: KeyBytes) -> Result<(), &'static str> {
    made(at, root, VaultDraws::of(0, 0, 0)).map(drop)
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
    /// The vault of this life of this node, in the run of this seed: the one it already keeps, or a new one, since a
    /// life before it took its own with it.
    pub(crate) fn of_a_life(
        &self,
        (seed, node, life): (u64, u64, u64),
        at: &VaultAt,
        root: KeyBytes,
    ) -> Option<NodeVault> {
        let mut of = self.of.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((kept, vault)) = of.get(&node)
            && *kept == life
        {
            return Some(vault.clone());
        }
        let vault = NodeVault(Arc::new(made(at, root, VaultDraws::of(seed, node, life)).ok()?));
        of.insert(node, (life, vault.clone()));
        Some(vault)
    }
}
