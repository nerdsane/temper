//! What a node meets of the world it runs on, and nothing else: its two clocks, its waits, its asks of actors, the egress adapter
//! its calls go out by and its vault, and where work that may hold a thread goes on. `temper-serve` gives it a production node's, whose
//! every call holds its thread until it is done; the simulator gives it a run's, whose every call is a step the seed's
//! schedule takes. What a node does with these is written once, beside this file ([`crate::outside`]), and both run it:
//! nothing that decides is on either side of this seam.

use core::future::Future;
use core::pin::Pin;

use temper_api::shell::AskEnded;
use temper_egress::effects::EgressCall;
use temper_egress::egress::Outcome;
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::Count;
use temper_ir::values::Name;
use temper_ir::views::View;
use temper_kernel::commit::index::StoredAt;
use temper_kernel::keys::VaultKey;
use temper_kernel::module_call::{ModuleEnded, RunStopped};
use temper_kernel::scope::{InputError, RunningScope};

use crate::told::WakeTimes;

/// Something under way that owns all it reads.
pub type Going<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// A node's I/O. A call that waits comes back as work under way, which does what it does when it is first polled: a node
/// whose calls hold their thread does them then, and its [`NodeIo::beside`] gives such work a thread of its own.
pub trait NodeIo: Clone + Send + Sync + 'static {
    /// The node's wall clock, in milliseconds, as the transactions it runs read `now`.
    fn now_ms(&self) -> u64;
    /// The node's monotonic clock, in milliseconds, which no wall clock's step moves.
    fn mono_ms(&self) -> u64;
    /// Ends this many milliseconds from when it is first polled, on the node's clock.
    fn sleep(&self, ms: u64) -> Going<()>;
    /// Asks this actor this through the node, past the transaction's recheck, as the node asks for its own work.
    fn ask(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded>;
    /// [`Self::ask`] for a request at the node's edge, which waits on it, so the node may load its actor before the
    /// actors of its own work. A node with no such order asks as for its own work.
    fn ask_for_a_request(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded> {
        self.ask(actor, body)
    }
    /// This work, going on where waiting holds up nothing else of the node's.
    fn beside<T: Send + 'static>(&self, work: Going<T>) -> Going<T>;
    /// Tells this record of the node's own work to its telemetry (S-OBSERVE-01): a typed view, whose fields are names and
    /// numbers only (S-DOOR-09), written by a view writer and by nothing else.
    fn tell(&self, view: &View<'_>);
}

/// What a node's outside work meets of it beside its asks and clocks: its engine's pin, the egress adapter its calls go out
/// by and its vault over the network, its store's listing, and a watcher of its module calls. The egress adapter and the vault
/// are `temper_egress`'s, made by the node over its own network, so this crate reaches neither.
pub trait OutsideIo: NodeIo {
    /// Ends this many milliseconds from when it is first polled, on the node's clock, and, dropped before then, waits no
    /// more: a thread that holds the wait ends as it is dropped (`NodeSeam::after`). A node with no thread to spare holds
    /// the wait where it is first polled, to its end, as it does all its work beside (`NodeIo::beside`). A node whose
    /// sleep holds no thread, such as the simulator's, has its sleep as this wait, since a sleep dropped is gone.
    fn after(&self, ms: u64) -> Going<()> {
        self.sleep(ms)
    }
    /// The node keeps this actor loaded, or stops doing so, by its engine's own pin.
    fn keep_loaded(&self, actor: &str, keep: bool);
    /// The scope the node's runtime holds this actor under, as the scope parser (`mint_running`) reads the runtime's name for it:
    /// what is minted is the node's to do, where `checks/48-scope` lets it, and nothing here mints.
    fn running(&self, actor: &str) -> Result<RunningScope, InputError>;
    /// Runs this call through an egress adapter over these destinations and the module contracts of their bundle, refusing
    /// these names on every hop (S-DOOR-07), made for the call over the node's network: `temper_egress::egress::Egress`.
    fn send(&self, bundle: (&[Integration], &[ModuleContract]), refused: &[&str], call: EgressCall) -> Going<Outcome>;
    /// Reads this key's value at this version off the node's vault into the call (`temper_egress::vault::Vault::key`); the
    /// call as it is if the node keeps no vault.
    fn read_key(&self, key: &VaultKey, version: u64, call: EgressCall) -> Going<Option<EgressCall>>;
    /// Each actor of the app under this key prefix that the node's store holds files of, with its newest file's place,
    /// as its own reads list them, or none if the store did not answer all of it
    /// (`crate::node_task::files_for_the_index`).
    fn files_for_the_index(&self, prefix: &str) -> Going<Option<Vec<(String, StoredAt)>>>;
    /// Each actor under `under` that the node's store holds files of, with its newest file's place, when this node
    /// holds `index` (`crate::node_task::files_for_named_index`). Defaults to `files_for_the_index(app_prefix)` for
    /// hosts that list an app's actors under one prefix.
    fn files_for_named_index(
        &self,
        app_prefix: &str,
        _index: &str,
        _under: &str,
    ) -> Going<Option<Vec<(String, StoredAt)>>> {
        self.files_for_the_index(app_prefix)
    }
    /// A module call of this actor begins, for whoever watches the node: one that never ends, as its node went down or it
    /// still waits on a destination, began all the same. Nothing decides by it.
    fn began_a_run(&self, _actor: &str, _module: &Name) {}
    /// A module call of this actor ended so, for whoever watches the node. Nothing decides by it.
    fn heard_a_run(&self, _actor: &str, _module: &Name, _ended: &Result<(ModuleEnded, Count), RunStopped>) {}
}

/// What a node's request handler meets of it as it takes a caller's ask of an actor: the bucket's listing of the actor's files, the
/// node's board, and the ask handed on to the actor, which is the caller's, not the node's own.
pub trait InterceptIo: NodeIo {
    /// Whether the bucket holds any file of this actor, read-only, as the node's request handler lists it: `None` if the listing
    /// failed.
    fn has_files(&self, actor: &str) -> Going<Option<bool>>;
    /// Whether this life of the node has seen a file of this actor already, so [`Self::has_files`] would ask the bucket
    /// nothing: its request handler lists it once in a life.
    fn knows_files(&self, actor: &str) -> bool;
    /// What this life of the node has on its board under this key.
    fn board_get(&self, key: &[u8]) -> Option<Vec<u8>>;
    /// The caller's ask, handed on to its actor through the node.
    fn hand_on(&self, actor: &str, body: Vec<u8>) -> Going<AskEnded>;
    /// How this actor's latest wake here went, for telemetry, if the ask that took this time (`within`) is the one it is
    /// told under: none where the node keeps none of it, or told it under another ask.
    fn woke(&self, actor: &str, within: (u64, u64)) -> Option<WakeTimes>;
    /// Puts this row on the node's board, for its next turn at its pointers to take up: the pointer the ingress asked an
    /// app's control actor for (`crate::pointers::asked_at_ingress`). A node that does not put it there adopts nothing
    /// from it, and its ingress asks again on its next read of an actor with no files.
    fn tell_the_pointers(&self, _row: (Vec<u8>, Vec<u8>)) {}
}
