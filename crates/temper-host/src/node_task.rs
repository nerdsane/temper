//! What a node runs off any handler to carry its actors' outside effects out (S-WORK-07, S-DOOR-12): for each actor it
//! holds, a look at what comes next, and one step at a time per record, each asking its actor through the seam and
//! doing what the answer says.
//!
//! Nothing is kept here that matters: what comes next is in the actor's log, and the machine reads it in the
//! transaction each ask runs in. The rechecked reply to a start is the go-ahead, so a step sends only what its own node
//! journaled, once. Work that loses its way, since its actor moved or an ask found no holder, ends, and the actor's
//! wake-up behind pending work starts another look on whichever node holds it by then (S-WORK-01).
//!
//! A slow destination delays only its own: a record's step waits on its own call, while the actor's other records
//! take theirs, and every actor of this node takes its turn.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

use temper_egress::effects::{EgressCall, EgressCalling, EgressSeen, attempt_hears, ended, status_hears};
use temper_ir::kinds::App;
use temper_ir::limits::{
    ASK_BODY, Caps, Count, EFFECT_JOURNAL_ASKS, INDEX_ASK_AGAIN_AFTER, INDEX_FEED_ACTORS, INDEX_PASS_AFTER_START,
    INDEX_PASS_EVERY, INDEX_PASS_PAGE, INDEX_PASS_RELIST, Milliseconds,
};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_ir::views::{Shown, View};
use temper_kernel::Row;
use temper_kernel::claims::root_type_of;
use temper_kernel::commit::index::{
    FeedAnswer, INDEX_ACTOR, RowsAnswer, StoredAt, app_supports_per_record_indexes, behind_ask, behind_of, feed_from,
    feed_len, index_actor, index_record, is_index_actor, is_index_actor_name, pass_feed_from, pass_feed_len,
    refused_of, rows_ask, rows_ask_of,
};
use temper_kernel::control::{CONTROL_ACTOR, is_control_actor};
use temper_kernel::effects::{AttemptHeard, EffectAsk, EffectWork, GoAhead, Working};
use temper_kernel::keys::{KeyId, VaultKey};
use temper_kernel::module_call::{
    EgressGoAhead, EgressHeard, EgressMethod, EgressReply, EgressRequest, FailedCall, InputRefusedFor, ModuleEnded,
    RunStopped,
};
use temper_kernel::platform::{vault_entry_ask, vault_entry_version};
use temper_kernel::scope::{ActorId, ActorScope, AppScope, RunningScope, ScopeHandle, Scoped, ScopedMap};
use temper_wasm::Signer;
use temperd_execution::facts::{NodeReads, newest_under};

use crate::modules::{FoundApp, FoundIn, found_app};
use crate::told::{EGRESS_CALLED, EGRESS_FAILED, MODULE_FAILED, MODULE_RAN, ToldStep};

/// An ask that found no answer. What it did is not known, so nothing reads it as having happened or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AskFailed;

/// An ask still under way.
pub type Asking<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, AskFailed>> + Send + 'a>>;
/// A wait still under way.
pub type Waiting<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
/// A module call still under way, which comes to how it ended and what it ran, or, for a calling module's run, to its stop.
pub type Running<'a> = Pin<Box<dyn Future<Output = Result<(ModuleEnded, Count), RunStopped>> + Send + 'a>>;
/// What a calling module's run calls the egress adapter through: each call by its place, its request and the instructions the run has
/// run so far, coming to what the module is handed or to the run's stop. It is the module host's `ModuleEgress`.
pub type RunsEgress = Box<
    dyn FnMut(u32, EgressRequest, Count) -> Pin<Box<dyn Future<Output = Result<EgressReply, RunStopped>> + Send>>
        + Send,
>;

/// A call still being handed the value of its key from a node's vault: the call keyed, the call as it was, or nothing yet.
pub type Keying<'a> = Pin<Box<dyn Future<Output = Option<EgressCall>> + Send + 'a>>;
/// A listing of the store under way, which comes to each actor it names with its newest file's place ([`files_for_the_index`]).
pub type Listing<'a> = Pin<Box<dyn Future<Output = Option<Vec<(String, StoredAt)>>> + Send + 'a>>;

/// What a node's outside work needs of the node it runs on. Each is at the I/O boundary.
pub trait NodeSeam: Send + Sync {
    /// Asks any actor, held here or not, through the transaction, and gets its reply past the recheck (section 0's way
    /// for a node-local task to ask).
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Asking<'a>;
    /// The profile of limits this node runs under (`temper_ir::limits::Caps`): production's, unless the simulator's.
    fn caps(&self) -> Caps {
        Caps::Production
    }
    /// Ends this long from now, on this node's clock, and, dropped before then, waits no more (`OutsideIo::after`): an
    /// index's feed drops its wait whenever the soonest of what it waits for moves, sooner or later
    /// (`IndexFeed::wait_for_the_soonest`).
    fn after(&self, wait: Milliseconds) -> Waiting<'_>;
    /// This node's monotonic clock, in milliseconds, which a span counts on, since a wall clock can step back (DST-FINDINGS
    /// 207, 209).
    fn mono_ms(&self) -> u64;
    /// This node's wall clock, in milliseconds, as the transactions it runs read `now`, which keeps moving while the
    /// node is paused.
    fn now_ms(&self) -> u64;
    /// Randomness for a backoff's jitter, which the core takes as input (C-02).
    fn random(&self) -> u64;
    /// Fresh random bytes for this actor's signing module at a send, which no one off the node, and no other app's
    /// module, can work out, and which nothing journals.
    fn fresh_bytes(&self, actor: &str) -> temper_kernel::seal::KeyBytes;
    /// The signing module of this destination of this actor's app, if the destination names one and the app's module
    /// loaded, and the keys the destination lists (S-DOOR-10).
    fn signing(&self, actor: &str, destination: &Name) -> Option<(Signer, Vec<Name>)>;
    /// This node keeps this actor loaded, or stops doing so, however long it is idle. It unloads an actor only when nothing
    /// is pending but its armings (S-CLUSTER-06), which only this work knows of what it carries out.
    fn keep_loaded(&self, actor: &str, keep: bool);
    /// Runs a call through the egress adapter its node's calls go out by, where its destination's deadline can still end the wait
    /// for it, starting when first asked how it is going, so what has no time left never leaves. A network whose steps
    /// hold their thread needs a thread of its own for this.
    fn send(&self, call: EgressCall) -> EgressCalling<'_>;
    /// Runs one call of this actor's app's module on what its asking commit stored, in a fresh instance, inside its limits
    /// (S-MODULE-04, S-MODULE-05, S-MODULE-09). A call can take as long as its deadline, so a node whose handlers it would hold
    /// up runs it on a thread of its own. A calling module's run makes its egress calls through `egress` (S-MODULE-11).
    fn run_module<'a>(&'a self, actor: &'a str, module: &'a Name, input: &'a Value, egress: RunsEgress) -> Running<'a>;
    /// A seam of this node for an app it found in its store as it ran, over that app's destinations and its modules as the
    /// verdict named them, loaded by the engine that runs them; or `None` if what it found of a module is not what the
    /// verdict named, so that app has no work here (C-15).
    fn load_app(&self, found: &FoundApp) -> Option<Self>
    where
        Self: Sized;
    /// The scope the runtime holds this actor under, as the node's scope parser reads that name (`mint_running`, which only
    /// the egress adapter's callers make), or `None` for a name in no scope.
    fn running(&self, actor: &str) -> Option<RunningScope>;
    /// The app this actor is of, as the node's scope parser reads the name the runtime holds it under (`mint_running`, which
    /// only the egress adapter's callers make), or `None` for a name of no app's actor.
    fn app_of(&self, actor: &str) -> Option<ScopeHandle<AppScope>>;
    /// This call with the value sealed under exactly this vault key at this version, as this node's vault reads it off the
    /// store, with no fallback to any other key (S-DOOR-03) (`temper_egress::vault::Vault::key`). A node that keeps no
    /// vault holds no value, so the call goes as it is.
    fn read_key<'a>(&'a self, key: &'a VaultKey, version: u64, call: EgressCall) -> Keying<'a>;
    /// This bundle of this app as this life of the node loads it from this store, once a life
    /// (`crate::modules::FoundBundles`), or `None` if the store did not answer or the node finds nothing there.
    fn found_bundle(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
        store: &crate::BundleStore,
    ) -> Option<temper_kernel::served::LoadedBundle>;
    /// The bundle last loaded on this node's actor path for `app`, if any (`FoundBundles::last_of`).
    fn last_found_bundle(&self, _app: &ScopeHandle<AppScope>) -> Option<(String, temper_kernel::served::LoadedBundle)> {
        None
    }
    /// Each actor of the app under this key prefix that the node's store holds files of, with its newest file's place,
    /// as one listing of the store names them, if this node holds that app's index now ([`files_for_the_index`]).
    fn files_for_the_index<'a>(&'a self, prefix: &'a str) -> Listing<'a>;
    /// Each actor under `under` that the node's store holds files of, with its newest file's place, when this node
    /// holds `index` ([`files_for_named_index`]).
    fn files_for_named_index<'a>(&'a self, app_prefix: &'a str, _index: &'a str, _under: &'a str) -> Listing<'a> {
        self.files_for_the_index(app_prefix)
    }
    /// Tells this record of the node's work to its telemetry (`node_io::NodeIo::tell`, S-OBSERVE-01).
    fn tell(&self, view: &View<'_>);
}

/// Each actor of the app under this key prefix that the store holds files of, with its newest file's place, from one
/// listing, for the pass of the app's index: none unless this node holds that index now, so one node in the cluster
/// makes each app's pass, the one its index's own work is on, and no node lists the bucket for an index it does not hold.
/// The store's own reading of its keys names each actor and its newest file (`temperd_execution::facts::newest_under`),
/// and a page of the listing, or a shortened segment's owner record, that the store did not answer leaves no listing at
/// all (`None`): the actors it would have named are the ones the index may be behind on, so a pass never takes a short
/// listing for the whole.
pub fn files_for_the_index<R: NodeReads + ?Sized>(reads: &R, prefix: &str) -> Option<Vec<(String, StoredAt)>> {
    files_for_named_index(reads, &format!("{prefix}{INDEX_ACTOR}"), prefix)
}

/// Each actor under `under` that the store holds files of, with its newest file's place, when this node holds `index`
/// (`reads.view_of(index).is_some()`). For a per-record-type index (`index-<Record>`), `under` is
/// `<app_prefix><Root>-`, scoping the bucket listing to that record's root type.
pub fn files_for_named_index<R: NodeReads + ?Sized>(
    reads: &R,
    index: &str,
    under: &str,
) -> Option<Vec<(String, StoredAt)>> {
    if reads.view_of(index).is_none() {
        return Some(Vec::new());
    }
    let newest = newest_under(reads, under)?;
    Some(
        newest
            .into_iter()
            .map(|(actor, file)| (actor, StoredAt::of(file.epoch, file.txid)))
            .collect(),
    )
}

/// `(record, root_type)` pairs for every record type declared by `app`, or empty if `app` itself declares a record
/// literally named `"index"`.
#[must_use]
pub fn record_specs_of(app: &App) -> Vec<(Name, Name)> {
    if !app_supports_per_record_indexes(app) {
        return Vec::new();
    }
    app.records
        .iter()
        .map(|record| (record.name.clone(), root_type_of(app, &record.name).clone()))
        .collect()
}

/// One step of one record's effect under way. A step that loses its way ends, and the next look finds where that
/// effect stands.
type Step = Pin<Box<dyn Future<Output = Result<Vec<u8>, AskFailed>> + Send>>;
/// A look at what comes next, under way.
type Look = Pin<Box<dyn Future<Output = Option<Working>> + Send>>;

/// One actor's work on this node: the look under way, if one is, and the step under way of each record, by its id.
struct Going {
    /// The epoch this node holds the actor under, as last heard.
    epoch: u64,
    look: Option<Look>,
    /// A commit was heard, or a step ended, since the look under way began, so another follows it.
    again: bool,
    steps: BTreeMap<String, Step>,
}

/// A node's outside work. It dies with its node, and what its steps left in the logs is what the next look reads.
pub struct NodeWork<S> {
    seam: S,
    going: BTreeMap<String, Going>,
}

impl<S: NodeSeam + Clone + 'static> NodeWork<S> {
    pub fn new(seam: S) -> Self {
        Self {
            seam,
            going: BTreeMap::new(),
        }
    }

    fn look_of(&self, actor: &str) -> Look {
        let (seam, actor) = (self.seam.clone(), actor.to_owned());
        Box::pin(async move {
            let body = EffectAsk::Next.to_bytes().ok()?;
            let said = seam.ask(&actor, body).await.ok()?;
            Working::from_bytes(&said).ok()
        })
    }

    fn step_of(&self, actor: &str, work: EffectWork, epoch: u64) -> Step {
        let (seam, actor) = (self.seam.clone(), actor.to_owned());
        Box::pin(async move { one_step(&seam, &actor, work, epoch).await })
    }

    /// A commit of this actor, which this node holds under this epoch, is confirmed (section 0's way for a node-local
    /// task to hear each commit). A look at what that left starts when it next can.
    pub fn heard(&mut self, actor: &str, epoch: u64) {
        let going = self.going.entry(actor.to_owned()).or_insert_with(|| Going {
            epoch,
            look: None,
            again: false,
            steps: BTreeMap::new(),
        });
        going.epoch = epoch;
        going.again = true;
    }

    /// Moves every look and step as far as it goes. A record whose step ends, or an actor heard of since its look
    /// began, is looked at again, and an actor with nothing under way is done with here.
    pub fn turn(&mut self, cx: &mut Context<'_>) {
        let actors: Vec<String> = self.going.keys().cloned().collect();
        for actor in actors {
            let Some(mut going) = self.going.remove(&actor) else {
                continue;
            };
            loop {
                let before = going.steps.len();
                going.steps.retain(|_, step| step.as_mut().poll(cx).is_pending());
                going.again |= going.steps.len() != before;
                let mut moved = false;
                if let Some(look) = going.look.as_mut()
                    && let Poll::Ready(answer) = look.as_mut().poll(cx)
                {
                    going.look = None;
                    moved = true;
                    // Another holder answered, so what comes next is not this node's to do. A look that found no answer
                    // says nothing of what is pending, so nothing here keeps the actor loaded on its word: the wake-up
                    // behind what is pending brings it back, and the next commit heard looks again.
                    match answer.filter(|working| working.epoch == going.epoch) {
                        Some(working) => {
                            self.seam.keep_loaded(&actor, !working.slots.is_empty());
                            self.start_steps(&actor, &mut going, working);
                        }
                        None => self.seam.keep_loaded(&actor, false),
                    }
                }
                if going.look.is_none() && going.again {
                    going.again = false;
                    going.look = Some(self.look_of(&actor));
                    moved = true;
                }
                if !moved {
                    break;
                }
            }
            if going.look.is_some() || !going.steps.is_empty() {
                self.going.insert(actor, going);
            }
        }
    }

    /// Starts what each record of this answer needs, unless it waits for its time or a step of that record is under
    /// way here, whose start is this node's own and no other's to close.
    fn start_steps(&self, actor: &str, going: &mut Going, working: Working) {
        for (record, work) in working.slots {
            let record = String::from(record.as_str());
            if matches!(work, EffectWork::Later) || going.steps.contains_key(&record) {
                continue;
            }
            going.steps.insert(record, self.step_of(actor, work, working.epoch));
        }
    }
}

/// One app's work on a node: every name of it starts with its prefix.
struct AppsWork<S> {
    prefix: String,
    /// The bundle whose destinations and modules its work's seam is over, if this node knows its name: an app it was started
    /// with under a bundle no `--app` named has none, until its pointer names one this node loads.
    bundle: Option<String>,
    /// The bundle this node was started with for the app and the seam it was started over, if it was, so its work goes
    /// back to that seam when the app's pointer names that bundle again, without loading it again.
    started: Option<(String, S)>,
    work: NodeWork<S>,
    /// Its app-wide index's feed from the commits this node confirms (S-READ-04).
    index: IndexFeed<S>,
    /// Per-record-type index feeds (`index-<Record>`), keyed by record type name with its root type, each with
    /// completely independent backoff so a stalled or heavy record type never holds back another.
    record_indexes: BTreeMap<Name, (Name, IndexFeed<S>)>,
}

impl<S: NodeSeam + Clone + 'static> AppsWork<S> {
    fn of(prefix: String, bundle: Option<String>, seam: S) -> Self {
        let index_name = format!("{prefix}{INDEX_ACTOR}");
        Self {
            index: IndexFeed::new(seam.clone(), prefix.clone(), index_name, None),
            record_indexes: BTreeMap::new(),
            work: NodeWork::new(seam),
            started: None,
            bundle,
            prefix,
        }
    }

    /// Ensures every declared `(record, root)` has an independent per-record-type `IndexFeed`, preserving any existing
    /// feed's in-flight batch and backoff and pruning feeds for record types removed by schema changes.
    fn sync_records(&mut self, records: &[(Name, Name)]) {
        self.record_indexes
            .retain(|record, _| records.iter().any(|(declared, _)| declared == record));
        for (record, root) in records {
            if let Some((held_root, _)) = self.record_indexes.get_mut(record) {
                if held_root != root {
                    *held_root = root.clone();
                }
            } else {
                let target = format!("{}{}", self.prefix, index_actor(record));
                let feed = IndexFeed::new(
                    self.index.seam.clone(),
                    self.prefix.clone(),
                    target,
                    Some(record.clone()),
                );
                self.record_indexes.insert(record.clone(), (root.clone(), feed));
            }
        }
    }

    /// Its work goes on over this seam, of this bundle, from here on. Each step already under way keeps the seam it
    /// began with, so a call in flight under the old bundle ends there, and every look and step after is the new one's.
    fn over(&mut self, bundle: &str, seam: S) {
        self.work.seam = seam;
        self.bundle = Some(bundle.to_owned());
    }
}

/// A batch of an index's feed under way, and what it comes to ([`Fed`]).
type Feeding = Pin<Box<dyn Future<Output = Fed<String>> + Send>>;
/// The wait under way before an index's feed asks again what did not get to it, and when on the node's clock it ends.
type WaitingAside = (u64, Pin<Box<dyn Future<Output = ()> + Send>>);
/// An index's catch-up passes under way, one after another for as long as the node's life lasts ([`catch_up`]).
type Passing = Pin<Box<dyn Future<Output = ()> + Send>>;

/// An app's index, fed from this node (S-READ-04): each actor of the app this node holds whose commit it hears is
/// asked for its records as they stand, and those go to the index in one feed. Asking an actor after its commit is
/// confirmed reads what that commit left, and later ones too, so however many commits an actor made while a batch was
/// under way, the next batch asks it once. One batch is under way at a time, so feeds of one node reach its index in
/// the order they were asked, each batch's in feeds that fit in an ask ([`fed`]). What did not get through
/// waits on the index's rule for its asks (`ask_again_after`), each cause on its own: an actor whose rows ask failed is
/// set aside, by its own failures, until its wait ends, while the batches of what is heard meanwhile go on; and a feed
/// the index did not take holds every batch until the index's own wait ends, and then its actors go with the next, with
/// no wait of their own added. So the index's holder is asked again no sooner than its wait, and an actor's no sooner
/// than its own, but for a commit of it heard here, whose holder has just answered, and a batch the index refused, which
/// counts against no actor of it; and one that goes on failing holds back no other's rows past the batch its ask is in.
/// What it holds dies with its node: a commit heard here that no feed reached the index with is caught up by its index's
/// next pass ([`catch_up`]), on this node's next life or any other's.
struct IndexFeed<S> {
    seam: S,
    prefix: String,
    index: String,
    only_record: Option<Name>,
    heard: BTreeMap<String, ()>,
    going: Option<Feeding>,
    /// The actors of the batch under way.
    asking: Vec<String>,
    /// Each actor set aside, and when on the node's clock its wait ends.
    aside: BTreeMap<String, u64>,
    /// Each actor whose rows have not got through since its last failure, and the wait that failure made.
    waited: BTreeMap<String, Milliseconds>,
    /// The index's own wait since the last feed it did not take, and when it ends, while no feed has got through since.
    index_waited: Option<(Milliseconds, u64)>,
    /// Each actor's position its rows that last got through to the index reached: the next batch asks it only for its
    /// records written after that ([`rows_ask_of`]), and its whole rows if the index refuses those.
    fed_at: BTreeMap<String, u64>,
    /// The wait under way for the soonest of these to end.
    waiting: Option<WaitingAside>,
}

impl<S: NodeSeam + Clone + 'static> IndexFeed<S> {
    fn new(seam: S, prefix: String, index: String, only_record: Option<Name>) -> Self {
        Self {
            seam,
            prefix,
            index,
            only_record,
            heard: BTreeMap::new(),
            going: None,
            asking: Vec::new(),
            aside: BTreeMap::new(),
            waited: BTreeMap::new(),
            index_waited: None,
            fed_at: BTreeMap::new(),
            waiting: None,
        }
    }

    /// A commit of this actor of the app is confirmed here.
    fn heard(&mut self, actor: &str) {
        self.heard.insert(actor.to_owned(), ());
    }

    /// The batch under way goes as far as it can, and the next one begins once it has ended, if anything was heard and
    /// the index is not waited on; what did not get through waits until its wait ends, and then goes with a batch.
    fn turn(&mut self, cx: &mut Context<'_>) {
        loop {
            if let Some(going) = self.going.as_mut() {
                let Poll::Ready(ended) = going.as_mut().poll(cx) else {
                    let now = self.seam.mono_ms();
                    self.wait_for_the_soonest(cx, now);
                    return;
                };
                self.going = None;
                self.batch_ended(&ended);
                continue;
            }
            // One read of the clock decides both whether the index is waited on and what to wait for, so a wait that
            // ends between two reads cannot leave the feed with nothing to wake it.
            let now = self.seam.mono_ms();
            let index_waits = self.index_waited.is_some_and(|(_, until)| until > now);
            if !self.heard.is_empty() && !index_waits {
                let most = usize::try_from(INDEX_FEED_ACTORS.under(self.seam.caps()).value().0).unwrap_or(usize::MAX);
                let batch: Vec<String> = self.heard.keys().take(most).cloned().collect();
                for actor in &batch {
                    self.heard.remove(actor);
                }
                self.asking.clone_from(&batch);
                let since: BTreeMap<String, u64> = batch
                    .iter()
                    .filter_map(|actor| self.fed_at.get(actor).map(|at| (actor.clone(), *at)))
                    .collect();
                let (seam, prefix, index, only_record) = (
                    self.seam.clone(),
                    self.prefix.clone(),
                    self.index.clone(),
                    self.only_record.clone(),
                );
                self.going = Some(Box::pin(async move {
                    fed(&seam, &prefix, &index, only_record.as_ref(), batch, &since).await
                }));
                continue;
            }
            if !self.wait_for_the_soonest(cx, now) {
                return;
            }
        }
    }

    /// What the batch that ended comes to, each cause on its own: a feed the index did not take puts the index's own wait
    /// before the next batch, and the actors whose rows were in it, or in a feed not sent after it, back to be heard,
    /// since their rows were read, with no wait of their own added; each actor that found no answer is set aside until
    /// its own wait ends; and each that got through, or answered no rows, owes no wait.
    fn batch_ended(&mut self, ended: &Fed<String>) {
        let asked = std::mem::take(&mut self.asking);
        let now = self.seam.mono_ms();
        match ended.fed() {
            Some(false) => {
                // A feed of the batch that got through ends the last wait, so the refusal after it waits the first.
                let waited = self.index_waited.filter(|_| ended.through == 0).map(|(wait, _)| wait);
                let wait = ask_again_after(waited);
                self.index_waited = Some((wait, now.saturating_add(wait.0)));
            }
            Some(true) => self.index_waited = None,
            None => {}
        }
        for (actor, at) in &ended.reached {
            self.fed_at.insert(actor.clone(), *at);
        }
        for actor in asked {
            if ended.stale.contains(&actor) {
                // The index refused its rows since where this feed last took it, so it reflects the actor somewhere
                // else: its whole rows go in the next batch.
                self.fed_at.remove(&actor);
                self.heard.insert(actor, ());
            } else if ended.refused.contains(&actor) {
                self.heard.insert(actor, ());
            } else if ended.failed.contains(&actor) {
                let wait = ask_again_after(self.waited.get(&actor).copied());
                self.waited.insert(actor.clone(), wait);
                self.aside.insert(actor, now.saturating_add(wait.0));
            } else {
                self.waited.remove(&actor);
                self.aside.remove(&actor);
            }
        }
    }

    /// The wait for the soonest of what is set aside and the index's own wait, begun if none is under way for it, and
    /// polled: whether it has ended, and so what it waited for is back to be heard, or the index waited on no more.
    fn wait_for_the_soonest(&mut self, cx: &mut Context<'_>, now: u64) -> bool {
        // The index's wait, once it has ended, is kept only for how long it was, which the next refusal doubles.
        let soonest = self
            .aside
            .values()
            .copied()
            .chain(self.index_waited.map(|(_, until)| until).filter(|until| *until > now))
            .min();
        let Some(until) = soonest else {
            self.waiting = None;
            return false;
        };
        if self.waiting.as_ref().is_none_or(|(at, _)| *at != until) {
            let (seam, left) = (self.seam.clone(), until.saturating_sub(now));
            self.waiting = Some((until, Box::pin(async move { seam.after(Milliseconds(left)).await })));
        }
        let Some((_, waiting)) = self.waiting.as_mut() else {
            return false;
        };
        if waiting.as_mut().poll(cx).is_pending() {
            return false;
        }
        self.waiting = None;
        let back: Vec<String> = self
            .aside
            .iter()
            .filter(|(_, at)| **at <= until)
            .map(|(actor, _)| actor.clone())
            .collect();
        for actor in back {
            self.aside.remove(&actor);
            self.heard.insert(actor, ());
        }
        if self.index_waited.is_some_and(|(_, at)| at <= until) {
            self.index_waited = self.index_waited.map(|(wait, _)| (wait, 0));
        }
        true
    }
}

/// One batch of an index's feed: each actor asked for its rows at once (`rows_of`), filtered to `only_record` when
/// feeding a per-record-type index, and what they answered handed to the index in feeds that fit in an ask
/// ([`feeds_within`]), one after another until the index does not take one. An actor that answered no rows has none
/// here to give (another node holds it, and that node feeds it). Each actor is asked only for its records of
/// `only_record`, and for those written after where its rows last got through (`since`), if they did; what the index
/// takes says how far each actor's rows reached it, and what it refuses which actors it wants whole (`Fed::stale`).
async fn fed<S: NodeSeam>(
    seam: &S,
    prefix: &str,
    index: &str,
    only_record: Option<&Name>,
    batch: Vec<String>,
    since: &BTreeMap<String, u64>,
) -> Fed<String> {
    let ask = |actor: &String| rows_ask_of(only_record, since.get(actor).copied()).unwrap_or_else(|_| rows_ask());
    let (raw, mut ended) = rows_of(seam, &batch, String::clone, ask).await;
    // Empty filtered answers stay on per-record feeds so same-root commits with zero child rows advance the child
    // index's reached position (`X-Temper-Min-Position`, S-LOG-03).
    let read = read_answers(&raw);
    let answers = prepare_answers(&read, only_record, seam.caps());
    let feeds = feeds_within(&answers, &|part| feed_len(answers_in(part)), &mut ended, seam.caps());
    tell_too_long(seam, prefix, index, &ended.too_long);
    for part in feeds {
        if ended.refused.is_empty() {
            // A part is in a feed only if its feed has a length, so it has a body: written here, dropped once sent.
            let Some(body) = feed_from(answers_in(part)) else {
                continue;
            };
            ended.sent = ended.sent.saturating_add(1);
            if let Ok(reply) = seam.ask(index, body).await {
                ended.through = ended.through.saturating_add(1);
                let stale = refused_of(&reply);
                for (actor, answer) in part {
                    // The index names an actor it refused by its bare name, as its rows carry it.
                    let bare = actor.strip_prefix(prefix).unwrap_or(actor);
                    match answer.reached() {
                        _ if stale.iter().any(|refused| refused == bare) => ended.stale.push(actor.clone()),
                        Some(at) => ended.reached.push((actor.clone(), at)),
                        None => {}
                    }
                }
                continue;
            }
        }
        ended.refused.extend(part.iter().map(|(actor, _)| actor.clone()));
    }
    ended
}

/// The wait before the index's asks that did not get through are asked again (S-READ-04), one rule for its feed and
/// its passes: `INDEX_ASK_AGAIN_AFTER` after a first failure, twice the wait before (`waited`) after each failure that
/// follows, and never longer than `INDEX_PASS_EVERY`, the wait to a pass that lists every actor afresh. In the feed, an
/// actor whose rows ask fails every time is so asked about nine times in its first 300 s, and then once each
/// `INDEX_PASS_EVERY`. A pass keeps its waits only until the next pass, which lists every actor afresh and starts each
/// one's wait again from the first, so such an actor is asked again about nine times in each pass's 300 s.
fn ask_again_after(waited: Option<Milliseconds>) -> Milliseconds {
    waited.map_or(INDEX_ASK_AGAIN_AFTER.value(), |Milliseconds(ms)| {
        Milliseconds(ms.saturating_add(ms).min(INDEX_PASS_EVERY.value().0))
    })
}

/// What a batch of an index's feed or pass came to: the actors whose rows ask found no answer, or whose rows no ask can
/// carry, each to wait by its own failures, and the latter with how many bytes their rows came to (`too_long`); the
/// actors whose rows were in a
/// feed the index did not take, or in one not sent after it, the index's to wait on and its caller's to ask again; and
/// how many feeds were sent, and how many got through. Of what got through: each actor whose rows ended there and the
/// position they reached (`reached`), and each whose rows since a position the index refused (`stale`).
struct Fed<T> {
    failed: Vec<T>,
    too_long: Vec<(T, u64)>,
    refused: Vec<T>,
    sent: u64,
    through: u64,
    reached: Vec<(T, u64)>,
    stale: Vec<T>,
}

impl<T> Fed<T> {
    /// A batch nothing has come of yet.
    const fn begun() -> Self {
        Self {
            failed: Vec::new(),
            too_long: Vec::new(),
            refused: Vec::new(),
            sent: 0,
            through: 0,
            reached: Vec::new(),
            stale: Vec::new(),
        }
    }
}

impl<T> Fed<T> {
    /// Whether a feed was made, and every one got through.
    fn fed(&self) -> Option<bool> {
        (self.sent > 0).then_some(self.refused.is_empty())
    }
}

/// Each of these actors asked for its rows at once, by its name (`name`) and its ask (`ask`): raw answers and the batch
/// so far, with each whose ask found no answer. Call [`read_answers`] and then [`prepare_answers`] to filter by record
/// type and split answers longer than `ROWS_PART` into parts.
async fn rows_of<S: NodeSeam, T: Clone>(
    seam: &S,
    actors: &[T],
    name: impl Fn(&T) -> String,
    ask: impl Fn(&T) -> Vec<u8>,
) -> (Vec<(T, Vec<u8>)>, Fed<T>) {
    let names: Vec<(String, Vec<u8>)> = actors.iter().map(|actor| (name(actor), ask(actor))).collect();
    let asks: Vec<Asking<'_>> = names.iter().map(|(name, ask)| seam.ask(name, ask.clone())).collect();
    let mut ended = Fed::begun();
    let mut answers = Vec::new();
    for (actor, said) in actors.iter().zip(all_of(asks).await) {
        match said {
            Ok(answer) => answers.push((actor.clone(), answer)),
            Err(AskFailed) => ended.failed.push(actor.clone()),
        }
    }
    (answers, ended)
}

/// An actor's answer, with its rows read once ([`RowsAnswer::read`]) for every feed made from it.
type ReadAnswer<'a, T> = (&'a T, &'a [u8], Option<RowsAnswer<'a>>);

/// Each raw answer's rows, read once.
fn read_answers<T>(raw: &[(T, Vec<u8>)]) -> Vec<ReadAnswer<'_, T>> {
    raw.iter()
        .map(|(actor, answer)| (actor, answer.as_slice(), RowsAnswer::read(answer)))
        .collect()
}

/// Read answers kept to `only_record` (if set), any longer than `ROWS_PART` split into parts so `feeds_within` packs
/// them within `ASK_BODY` ([`RowsAnswer::parts`]), each borrowing its answer as it came, so a batch holds its rows once
/// however many feeds and indexes it feeds them to. An answer that is not rows goes as it came to an app-wide feed, and
/// to no per-record one.
fn prepare_answers<'r, 'a: 'r, T: Clone + 'a>(
    read: impl IntoIterator<Item = &'r ReadAnswer<'a, T>>,
    only_record: Option<&Name>,
    caps: Caps,
) -> Vec<(T, FeedAnswer<'a>)> {
    let mut answers = Vec::new();
    for (actor, answer, rows) in read {
        match rows {
            Some(rows) => answers.extend(
                rows.parts(only_record, caps)
                    .into_iter()
                    .map(|part| ((*actor).clone(), FeedAnswer::Rows(part))),
            ),
            None if only_record.is_none() => answers.push(((*actor).clone(), FeedAnswer::AsItCame(answer))),
            None => {}
        }
    }
    answers
}

/// The answers of some of a batch's actors, without their actors: what a feed of them is made from.
fn answers_in<'s, 'a, T>(part: &'s [(T, FeedAnswer<'a>)]) -> impl Iterator<Item = &'s FeedAnswer<'a>> + Clone {
    part.iter().map(|(_, answer)| answer)
}

/// The answers of some of a pass's actors, each with its actor and where its files stood: what a pass's feed of them
/// is made from.
fn passed_in<'s, 'a>(
    part: &'s [((String, StoredAt), FeedAnswer<'a>)],
) -> impl Iterator<Item = (&'s str, StoredAt, &'s FeedAnswer<'a>)> + Clone {
    part.iter().map(|((actor, at), answer)| (actor.as_str(), *at, answer))
}

/// These answers split into the runs that each make one feed within what one ask carries (`ASK_BODY`), by how many
/// bytes each run's feed would be (`feed_len`), found without writing it: all of them in one if it fits, else split in
/// halves until each run fits, halving at once where the answers' own bytes are past it. A run whose feed takes none of
/// its answers is in none. A single answer whose feed no ask can carry is in none either: an actor's reply to its rows
/// ask has no cap of its own, so its rows can be past what any feed carries, and it is the batch's own failure
/// (`too_long`), asked again on its own wait and never counted fed. Each run's feed is written only when it is sent.
fn feeds_within<'s, 'a, T: Clone>(
    answers: &'s [(T, FeedAnswer<'a>)],
    feed_len: &impl Fn(&[(T, FeedAnswer<'a>)]) -> Option<usize>,
    ended: &mut Fed<T>,
    caps: Caps,
) -> Vec<&'s [(T, FeedAnswer<'a>)]> {
    let most = usize::try_from(ASK_BODY.under(caps).value().0).unwrap_or(usize::MAX);
    let (mut feeds, mut parts) = (Vec::new(), vec![answers]);
    while let Some(part) = parts.pop() {
        let bytes = part
            .iter()
            .map(|(_, answer)| answer.encoded_len())
            .fold(0, usize::saturating_add);
        match (bytes <= most).then(|| feed_len(part)) {
            Some(None) => {}
            Some(Some(len)) if len <= most => feeds.push(part),
            _ if part.len() > 1 => {
                let (one, other) = part.split_at(part.len() / 2);
                parts.push(other);
                parts.push(one);
            }
            _ => {
                let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
                ended
                    .too_long
                    .extend(part.iter().map(|(actor, _)| (actor.clone(), bytes)));
                ended.failed.extend(part.iter().map(|(actor, _)| actor.clone()));
            }
        }
    }
    feeds
}

/// What a node says of an actor of a batch whose rows no feed can carry, once for each batch it is in: a view naming
/// the app's index, by its tenant and app, the actor and how many bytes its rows came to (S-OBSERVE-01). Its rows are
/// asked again on its own wait and never reach the index while one of its records alone is past what a feed carries, so
/// its lists, totals and changes stop while a single read of it stays live; on staging that went unsaid but for a count
/// in the passes' views (t-v2-list-projection-frozen).
fn tell_too_long<S: NodeSeam>(seam: &S, prefix: &str, index: &str, too_long: &[(impl AsRef<str>, u64)]) {
    let Some((tenant, app)) = named_app(index) else {
        return;
    };
    let bare_index = OpaqueId::new(index.strip_prefix(prefix).unwrap_or(index).to_owned());
    for (actor, bytes) in too_long {
        let actor = actor.as_ref();
        let actor = OpaqueId::new(actor.strip_prefix(prefix).unwrap_or(actor).to_owned());
        let fields = [
            ("tenant", Shown::Name(&tenant)),
            ("app", Shown::Name(&app)),
            ("index", Shown::Id(&bare_index)),
            ("actor", Shown::Id(&actor)),
            ("bytes", Shown::Number(*bytes)),
        ];
        seam.tell(&View {
            what: "index: rows no feed can carry",
            fields: &fields,
        });
    }
}

/// Which index actor of one app an entry names: app-wide `index` or a per-record-type `index-<Record>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum IndexKey {
    AppWide,
    Record(Name),
}

impl IndexKey {
    fn from_bare(bare: &str) -> Option<Self> {
        if bare == INDEX_ACTOR {
            Some(Self::AppWide)
        } else {
            index_record(bare)
                .and_then(|record| Name::parse(record).ok())
                .map(Self::Record)
        }
    }

    fn bare(&self) -> String {
        match self {
            Self::AppWide => INDEX_ACTOR.to_owned(),
            Self::Record(record) => index_actor(record),
        }
    }
}

/// Another index actor of the same app that shares actors with this pass (e.g. app-wide `index` beside
/// `index-<Record>`, or sibling child/parent record indexes sharing a root actor), updated best-effort from the same
/// `rows_ask` so two passes never wake the same idle actor back and forth while keeping backoff completely independent.
#[derive(Clone)]
struct MirrorTarget {
    key: IndexKey,
    index: String,
    only_record: Option<Name>,
    under: String,
}

/// What one index's `catch_up` loop targets.
struct PassTarget {
    prefix: String,
    index: String,
    only_record: Option<Name>,
    per_record_enabled: bool,
    under: String,
    mirrors: Vec<MirrorTarget>,
    began: Option<u64>,
}

/// An app's index caught up from its actors' logs (S-READ-04), soon after this node's life begins and every so often
/// after: what a feed lost with its node never brought, and what was written before the index existed. Each pass lists
/// the app's actors as the store names their files, each with its newest file; asks the index, a page at a time, which
/// of them it has not caught up with since their newest file; asks those, a batch at a time and each beside the others,
/// for their records as they stand; and feeds each batch's answers with where their files stood, in feeds that fit in
/// an ask ([`feeds_within`]), so the index asks again only an actor that has a newer file. What a pass has fed stays
/// fed when its node ends. An actor whose ask failed, or whose rows were in a feed that did not get through, is asked
/// again on the index's rule for its asks (`ask_again_after`, the feed's too), each cause on its own as the feed's: an
/// actor by its own failures, and the index by its refusals. The pass asks the index one feed at a time, each once the
/// index's wait has ended ([`Pass::fed`]), so the index is asked at most one feed for each wait. Its asks again go on
/// beside the pass's batches, a batch (`INDEX_FEED_ACTORS`) at a time, the soonest by its own wait first, each begun as
/// the last ends once the soonest actor's own wait and the index's have ended ([`Pass::beside`]), and none once the
/// next pass, which lists every actor afresh, is due. Each rows ask ends within 75 s, `Node::ask`'s bound of 65 s after
/// the wait of up to 10 s for the app's current grants (`GRANTS_ASK_AGAIN`), and a batch's feed waits for the batch's
/// slowest ask, so an actor whose holder has come back, with no more than a batch due before it and the index taking
/// feeds, is fed within 150 s of its own wait's end, the feeds of the batch then under way and its own, and between its
/// feeds at most one turn of the scan's, a feed or a page's ask of which actors are behind (up to 65 s), since a turn
/// ending with a feed waiting is handed to it ([`Pass::ends_its_turn`]); each further batch due before it adds 75 s and
/// its feeds. Before, its rows waited for the next pass
/// (lists_match_single_reads seed 76, 24 November: three lapsed waits' asks failed as the quiet phase restarted their
/// holders, and their rows stayed stale for the 300 s to the next pass). The next pass is due `INDEX_PASS_EVERY` after
/// this one's own batches end.
///
/// Each round that listed any actor is told as a view (S-OBSERVE-01, DST-FINDINGS 258): how many it listed, how many of
/// those the index was behind on and were asked for their rows, how many feeds it sent and got through, and how many
/// actors' rows no feed could carry, under the epoch the passes began in when a take-up began them; and so is each batch
/// of its asks again ([`Pass::again`]). A take-up is a round 1 under a new epoch.
async fn catch_up<S: NodeSeam>(seam: S, target: PassTarget) {
    let PassTarget {
        prefix,
        index,
        only_record,
        per_record_enabled,
        under,
        mirrors,
        began,
    } = target;
    let control = format!("{prefix}{CONTROL_ACTOR}");
    let bare_index = OpaqueId::new(index.strip_prefix(&prefix).unwrap_or(&index).to_owned());
    let page = usize::try_from(INDEX_PASS_PAGE.under(seam.caps()).value().0).unwrap_or(usize::MAX);
    let batch = usize::try_from(INDEX_FEED_ACTORS.under(seam.caps()).value().0).unwrap_or(usize::MAX);
    // An index's passes are its app's, and what they share is kept under that app's scope. A name the ingress reads as no
    // app's never passes, and is not begun again either, as the board serves it.
    let Some(app) = seam.app_of(&index) else {
        return core::future::pending().await;
    };
    seam.after(INDEX_PASS_AFTER_START.value()).await;
    let (named, mut round) = (named_app(&prefix), 0_u64);
    // Persist independent per-sibling mirror backoff across rounds so a permanently at-cap sibling stays at max wait.
    let mirror_waited: Mutex<ScopedMap<MirrorWaits>> = Mutex::new(ScopedMap::new());
    loop {
        // The index names an actor as its own machine does, by what follows its app's prefix.
        let Some(listing) = seam.files_for_named_index(&prefix, &index, &under).await else {
            seam.after(INDEX_PASS_RELIST.value()).await;
            continue;
        };
        let is_skipped_index = |bare: &str| bare == INDEX_ACTOR || (per_record_enabled && is_index_actor_name(bare));
        let listed: Vec<(String, StoredAt)> = listing
            .into_iter()
            .filter(|(actor, _)| *actor != control && *actor != index && actor.starts_with(&under))
            .filter_map(|(actor, at)| {
                let bare = actor.strip_prefix(&prefix)?;
                (!is_skipped_index(bare)).then(|| (bare.to_owned(), at))
            })
            .collect();
        // A pass over an index this node does not hold lists nothing (`files_for_named_index`), and tells nothing.
        round = round.saturating_add(u64::from(!listed.is_empty()));
        // On app-wide `index`'s first active round, send a read-only empty `behind_ask` to every sibling
        // `index-<Record>` so cold record types with zero live writes wake on their owner nodes and begin their own
        // root-prefix-scoped warm-up passes immediately (even if app-wide `index` itself is at cap).
        if only_record.is_none()
            && round == 1
            && !listed.is_empty()
            && let Ok(ping) = behind_ask(&[])
        {
            let wakes: Vec<Asking<'_>> = mirrors
                .iter()
                .map(|target| seam.ask(&target.index, ping.clone()))
                .collect();
            let _ = all_of(wakes).await;
        }
        let pass = Pass {
            seam: &seam,
            prefix: &prefix,
            index: &index,
            bare_index: &bare_index,
            only_record: only_record.as_ref(),
            mirrors: &mirrors,
            mirror_waited: &mirror_waited,
            told: named.as_ref().map(|(tenant, app)| (tenant, app, began, round)),
            app: &app,
            asks: Mutex::new(ScopedMap::new()),
        };
        let scan = async {
            let (mut behind_on, mut feeds, mut through, mut too_long) = (0_usize, 0_u64, 0_u64, 0_u64);
            let mut behind_answered = true;
            for listed in listed.chunks(page.max(1)) {
                let Ok(body) = behind_ask(listed) else { continue };
                pass.takes_its_turn().await;
                let asked = seam.ask(&index, body).await;
                pass.ends_its_turn();
                let Some(behind) = asked.ok().and_then(|reply| behind_of(&reply)) else {
                    behind_answered = false;
                    continue;
                };
                let behind: BTreeSet<String> = behind.into_iter().collect();
                let to_ask: Vec<_> = listed.iter().filter(|(id, _)| behind.contains(id)).cloned().collect();
                behind_on = behind_on.saturating_add(to_ask.len());
                for asked in to_ask.chunks(batch.max(1)) {
                    let ended = pass.fed(asked).await;
                    feeds = feeds.saturating_add(ended.sent);
                    through = through.saturating_add(ended.through);
                    too_long = too_long.saturating_add(u64::try_from(ended.too_long.len()).unwrap_or(u64::MAX));
                }
            }
            if !listed.is_empty() && (behind_answered || behind_on > 0) {
                let count = |many: usize| u64::try_from(many).unwrap_or(u64::MAX);
                let counts = [
                    ("listed", count(listed.len())),
                    ("behind", count(behind_on)),
                    ("feeds", feeds),
                    ("through", through),
                    ("too_long", too_long),
                ];
                pass.tell("index: a round of its passes", &counts);
            }
            // The next pass is due a pass's wait after this one's own batches ended.
            pass.asks(|asks| asks.next_pass = Some(seam.mono_ms().saturating_add(INDEX_PASS_EVERY.value().0)));
        };
        pass.beside(scan).await;
        let next_pass = pass.asks(|asks| asks.next_pass).unwrap_or(0);
        let left = next_pass.saturating_sub(seam.mono_ms());
        if left > 0 {
            seam.after(Milliseconds(left)).await;
        }
    }
}

/// What a pass asks again: each actor whose rows did not get through, by its id under the pass's app, with where its
/// files stood, the wait its own last failure made, if it has failed, and when on the node's clock it may be asked again.
type AskAgain = BTreeMap<ActorId, (StoredAt, Option<Milliseconds>, u64)>;

/// What a pass's batches and its asks again share: what it asks again; the index's own wait since the last feed it did
/// not take, and when that ends, while no feed has got through since; when the next pass is due, once its own batches
/// have ended; and whether a feed of the pass, or its ask of which actors are behind, is being asked of the index now,
/// with what waits for its turn, and whether the turn was handed to what waited, which no other may take before it.
#[derive(Default)]
struct Asks {
    again: AskAgain,
    index_waited: Option<(Milliseconds, u64)>,
    next_pass: Option<u64>,
    feeding: bool,
    waits_its_turn: Option<Waker>,
    handed: bool,
}

impl Scoped for Asks {
    type Scope = AppScope;
}

/// Independent per-sibling wait for best-effort mirror feeds, persisted across catch-up rounds under the app's scope.
#[derive(Default)]
struct MirrorWaits(BTreeMap<IndexKey, (Milliseconds, u64)>);

impl Scoped for MirrorWaits {
    type Scope = AppScope;
}

/// One round of an app's index's passes, as its feeds go through it and tell it: the seam, its index, and, if its prefix
/// names a tenant and an app, those with the epoch a take-up began the passes under and the round; the app's scope; and
/// what its batches and its asks again share, kept under that scope (`checks/48-scope`: a value shared between them is
/// keyed by its full scope), each holding it only between its own asks.
struct Pass<'a, S> {
    seam: &'a S,
    prefix: &'a str,
    index: &'a str,
    bare_index: &'a OpaqueId,
    only_record: Option<&'a Name>,
    mirrors: &'a [MirrorTarget],
    mirror_waited: &'a Mutex<ScopedMap<MirrorWaits>>,
    told: Option<(&'a Name, &'a Name, Option<u64>, u64)>,
    app: &'a ScopeHandle<AppScope>,
    asks: Mutex<ScopedMap<Asks>>,
}

impl<S: NodeSeam> Pass<'_, S> {
    /// What its batches and its asks again share, under its app's scope, for this to read or change. A lock some other
    /// thread's panic poisoned keeps what it held; a panic in `change` itself ends the pass's one future, and with it
    /// the pass, so what it took out is never asked for again.
    fn asks<R>(&self, change: impl FnOnce(&mut Asks) -> R) -> R {
        let mut kept = self.asks.lock().unwrap_or_else(PoisonError::into_inner);
        let mut asks = kept.remove(self.app).unwrap_or_default();
        let changed = change(&mut asks);
        kept.insert(self.app, asks);
        changed
    }

    fn mirror_waits<R>(&self, change: impl FnOnce(&mut BTreeMap<IndexKey, (Milliseconds, u64)>) -> R) -> R {
        let mut kept = self.mirror_waited.lock().unwrap_or_else(PoisonError::into_inner);
        let mut waits = kept.remove(self.app).unwrap_or_default();
        let changed = change(&mut waits.0);
        kept.insert(self.app, waits);
        changed
    }

    /// Tells this of the round as a view (S-OBSERVE-01): its tenant, app, index actor, epoch if a take-up began it,
    /// round, and these counts.
    fn tell(&self, what: &'static str, counts: &[(&'static str, u64)]) {
        let Some((tenant, app, began, round)) = self.told else {
            return;
        };
        let fields: Vec<_> = [
            ("tenant", Shown::Name(tenant)),
            ("app", Shown::Name(app)),
            ("index", Shown::Id(self.bare_index)),
        ]
        .into_iter()
        .chain(began.map(|epoch| ("epoch", Shown::Number(epoch))))
        .chain([("round", Shown::Number(round))])
        .chain(counts.iter().map(|(label, count)| (*label, Shown::Number(*count))))
        .collect();
        self.seam.tell(&View { what, fields: &fields });
    }

    /// Takes the pass's one turn at its index, then waits out the index's own wait if one is under way: a feed, or an ask
    /// of which actors are behind, asked while no other of the pass's is. Only a feed in its turn changes the index's
    /// wait, so the wait read after taking the turn holds until the turn ends ([`Self::ends_its_turn`]). A turn handed to
    /// it as it waited is its own, so the scan, going on from its last page, cannot take the turn again first (the line
    /// review of a8d2db537f: an ask again waited for page after page with nothing behind).
    async fn takes_its_turn(&self) {
        let mut waited = false;
        core::future::poll_fn(|cx| {
            self.asks(|asks| {
                if asks.feeding && !(waited && asks.handed) {
                    (asks.waits_its_turn, waited) = (Some(cx.waker().clone()), true);
                    return Poll::Pending;
                }
                (asks.feeding, asks.handed) = (true, false);
                Poll::Ready(())
            })
        })
        .await;
        let ends = self.asks(|asks| asks.index_waited.map_or(0, |(_, ends)| ends));
        let now = self.seam.mono_ms();
        if ends > now {
            self.seam.after(Milliseconds(ends.saturating_sub(now))).await;
        }
    }

    /// Ends the pass's turn at its index: it is handed to what waits for it, if anything does, which is woken.
    fn ends_its_turn(&self) {
        let turn = self.asks(|asks| {
            let turn = asks.waits_its_turn.take();
            (asks.feeding, asks.handed) = (turn.is_some(), turn.is_some());
            turn
        });
        turn.into_iter().for_each(Waker::wake);
    }

    /// One batch of these actors asked for their rows at once (`rows_of`), and what they answered fed with where their
    /// files stood, in feeds that fit in an ask ([`feeds_within`]), each in the pass's one turn at its index and once the
    /// index's own wait has ended, so a feed the index did not take holds every later feed of the pass: each that got
    /// through ends the index's wait, and each refused doubles it (`ask_again_after`), from the first if one got through
    /// since. Then each actor of the batch is set to be asked again, or done, by what it came to ([`Self::came_to`]).
    async fn fed(&self, asked: &[(String, StoredAt)]) -> Fed<(String, StoredAt)> {
        let prefix = self.app.app_key_prefix();
        let (raw, mut ended) = rows_of(
            self.seam,
            asked,
            |(actor, _)| format!("{prefix}{actor}"),
            |_| rows_ask(),
        )
        .await;
        let read = read_answers(&raw);
        let answers = prepare_answers(&read, self.only_record, self.seam.caps());
        let feeds = feeds_within(
            &answers,
            &|part| pass_feed_len(passed_in(part)),
            &mut ended,
            self.seam.caps(),
        );
        let too_long: Vec<(&str, u64)> = ended
            .too_long
            .iter()
            .map(|((actor, _), bytes)| (actor.as_str(), *bytes))
            .collect();
        tell_too_long(self.seam, self.prefix, self.index, &too_long);
        for part in feeds {
            // An actor's rows in parts may span feeds: once a feed holding a part of it is refused, no later feed
            // holding another is sent, or its last part could set its place in the index while an earlier part is
            // missing, and the next pass would take it for caught up. Such a feed's actors are refused, as a feed not
            // sent after a refusal is in the live feed.
            if part.iter().any(|(actor, _)| ended.refused.contains(actor)) {
                ended.refused.extend(part.iter().map(|(actor, _)| actor.clone()));
                continue;
            }
            // A part is in a feed only if its feed has a length, so it has a body: written here, dropped once sent.
            let Some(body) = pass_feed_from(passed_in(part)) else {
                continue;
            };
            self.takes_its_turn().await;
            let through = self.seam.ask(self.index, body).await.is_ok();
            let now = self.seam.mono_ms();
            self.asks(|asks| {
                let wait = (!through).then(|| ask_again_after(asks.index_waited.map(|(wait, _)| wait)));
                asks.index_waited = wait.map(|wait| (wait, now.saturating_add(wait.0)));
            });
            self.ends_its_turn();
            ended.sent = ended.sent.saturating_add(1);
            ended.through = ended.through.saturating_add(u64::from(through));
            if !through {
                ended.refused.extend(part.iter().map(|(actor, _)| actor.clone()));
            }
        }
        self.came_to(asked, &ended);
        if !raw.is_empty() && !self.mirrors.is_empty() {
            self.mirror_batch(&prefix, &read).await;
        }
        ended
    }

    /// Best-effort mirror of already-fetched `ActorRows` to sibling index actors sharing the same actors, advancing
    /// their `stored_at` so two passes never ping-pong on idle actors. Each sibling tracks its own backoff in
    /// `mirror_waited`; failures never delay or affect this pass.
    async fn mirror_batch(&self, prefix: &str, read: &[ReadAnswer<'_, (String, StoredAt)>]) {
        let caps = self.seam.caps();
        for target in self.mirrors {
            let now = self.seam.mono_ms();
            let ends = self.mirror_waits(|waits| waits.get(&target.key).map(|(_, ends)| *ends));
            if ends.is_some_and(|ends| ends > now) {
                continue;
            }
            let matched: Vec<_> = read
                .iter()
                .filter(|((actor, _), _, _)| format!("{prefix}{actor}").starts_with(&target.under))
                .collect();
            if matched.is_empty() {
                continue;
            }
            let answers = prepare_answers(matched, target.only_record.as_ref(), caps);
            let mut scratch = Fed::begun();
            let feeds = feeds_within(&answers, &|part| pass_feed_len(passed_in(part)), &mut scratch, caps);
            let too_long: Vec<(&str, u64)> = scratch
                .too_long
                .iter()
                .map(|((actor, _), bytes)| (actor.as_str(), *bytes))
                .collect();
            tell_too_long(self.seam, self.prefix, &target.index, &too_long);
            let mut failed = false;
            for part in feeds {
                // Written only to send, as the pass's own feeds are.
                let Some(body) = pass_feed_from(passed_in(part)) else {
                    continue;
                };
                if self.seam.ask(&target.index, body).await.is_err() {
                    failed = true;
                    break;
                }
            }
            let now = self.seam.mono_ms();
            self.mirror_waits(|waits| {
                if failed {
                    let prev = waits.get(&target.key).map(|(wait, _)| *wait);
                    let wait = ask_again_after(prev);
                    waits.insert(target.key.clone(), (wait, now.saturating_add(wait.0)));
                } else {
                    waits.remove(&target.key);
                }
            });
        }
    }

    /// What each actor of a batch came to, each cause on its own as the feed's: each actor whose ask found no answer, or
    /// whose rows no ask can carry, waits twice its own last wait; each of it that answered whose feed the index did not
    /// take is asked again once the index's wait ends, with no wait of its own added; and each that got through, or
    /// whose answer made no feed, is done.
    fn came_to(&self, asked: &[(String, StoredAt)], ended: &Fed<(String, StoredAt)>) {
        let now = self.seam.mono_ms();
        self.asks(|asks| {
            for (actor, at) in asked {
                // A name the runtime holds an actor under is one id's (`ScopeHandle::runtime_name`).
                let Ok(id) = ActorId::new(actor) else { continue };
                let own = asks.again.get(&id).and_then(|(_, wait, _)| *wait);
                if ended.failed.iter().any(|(other, _)| other == actor) {
                    let wait = ask_again_after(own);
                    asks.again.insert(id, (*at, Some(wait), now.saturating_add(wait.0)));
                } else if ended.refused.iter().any(|(other, _)| other == actor) {
                    asks.again.insert(id, (*at, own, now));
                } else {
                    asks.again.remove(&id);
                }
            }
        });
    }

    /// The pass's own batches (`scan`), and beside them its asks again, until those batches have ended and nothing is due
    /// to be asked again before the next pass: one batch of asks again under way at a time ([`Self::again`]), begun as
    /// the last ends once the soonest actor's own wait and the index's have ended, and none begun once the next pass is
    /// due. The batches' own turns look at what they set aside, so nothing waits on a clock for what a batch has yet to
    /// set aside.
    async fn beside(&self, scan: impl Future<Output = ()>) {
        let mut scan = core::pin::pin!(scan);
        let mut scanned = false;
        let mut going: Option<Pin<Box<dyn Future<Output = ()> + Send + '_>>> = None;
        let mut waiting: Option<(u64, Waiting<'_>)> = None;
        core::future::poll_fn(move |cx| {
            scanned = scanned || scan.as_mut().poll(cx).is_ready();
            loop {
                if let Some(again) = going.as_mut() {
                    if again.as_mut().poll(cx).is_pending() {
                        return Poll::Pending;
                    }
                    going = None;
                }
                let now = self.seam.mono_ms();
                let (soonest, until) = self.asks(|asks| {
                    let index_ends = asks.index_waited.map_or(0, |(_, ends)| ends);
                    let soonest = asks.again.values().map(|(_, _, due)| (*due).max(index_ends)).min();
                    (soonest, asks.next_pass.unwrap_or(u64::MAX))
                });
                let Some(due) = soonest.filter(|due| *due < until && now < until) else {
                    waiting = None;
                    return if scanned { Poll::Ready(()) } else { Poll::Pending };
                };
                if due <= now {
                    waiting = None;
                    going = Some(Box::pin(self.again(now)));
                    continue;
                }
                let wait = match waiting.as_mut() {
                    Some(wait) if wait.0 == due => wait,
                    _ => waiting.insert((due, self.seam.after(Milliseconds(due.saturating_sub(now))))),
                };
                if wait.1.as_mut().poll(cx).is_pending() {
                    return Poll::Pending;
                }
                waiting = None;
            }
        })
        .await;
    }

    /// One batch of asks again: the actors whose own wait and the index's have ended by `now`, the one whose own wait
    /// ended soonest first, so an actor due before the index's wait ended is never held behind those due after it, up to a
    /// batch of them (`INDEX_FEED_ACTORS`), asked and fed as the pass's own batches are ([`Self::fed`]). It is told as a
    /// view (S-OBSERVE-01): how many it asked again, how many feeds it sent and got through, how many actors' rows
    /// no feed could carry, and how many are left to ask again, none of them under way, so a round that fed nothing and
    /// caught up on its asks again says so.
    async fn again(&self, now: u64) {
        let batch = usize::try_from(INDEX_FEED_ACTORS.under(self.seam.caps()).value().0).unwrap_or(usize::MAX);
        let mut due: Vec<(u64, String, StoredAt)> = self.asks(|asks| {
            let index_ends = asks.index_waited.map_or(0, |(_, ends)| ends);
            asks.again
                .iter()
                .filter(|(_, (_, _, due))| (*due).max(index_ends) <= now)
                .map(|(actor, (at, _, due))| (*due, actor.as_str().to_owned(), *at))
                .collect()
        });
        due.sort_unstable();
        let asked: Vec<(String, StoredAt)> = due.into_iter().take(batch).map(|(_, actor, at)| (actor, at)).collect();
        let ended = self.fed(&asked).await;
        let count = |many: usize| u64::try_from(many).unwrap_or(u64::MAX);
        let left = count(self.asks(|asks| asks.again.len()));
        let counts = [
            ("asked", count(asked.len())),
            ("feeds", ended.sent),
            ("through", ended.through),
            ("too_long", count(ended.too_long.len())),
            ("left", left),
        ];
        self.tell("index: a pass's asks again", &counts);
    }
}

/// The tenant and the app of a key that starts with an app's prefix (`t<tenant>-a<app>-`), an actor's key too, each a
/// name as a view shows it.
pub(crate) fn named_app(key: &str) -> Option<(Name, Name)> {
    let mut parts = key.split('-');
    let (tenant, app) = (parts.next()?, parts.next()?);
    Some((Name::parse(tenant).ok()?, Name::parse(app).ok()?))
}

/// Every one of these, each going on beside the others, and what each came to, in their order.
async fn all_of<T>(mut going: Vec<Pin<Box<dyn Future<Output = T> + Send + '_>>>) -> Vec<T> {
    let mut came: Vec<Option<T>> = going.iter().map(|_| None).collect();
    core::future::poll_fn(move |cx| {
        let mut all_came = true;
        for (one, slot) in going.iter_mut().zip(came.iter_mut()) {
            if slot.is_none() {
                match one.as_mut().poll(cx) {
                    Poll::Ready(value) => *slot = Some(value),
                    Poll::Pending => all_came = false,
                }
            }
        }
        if all_came {
            Poll::Ready(came.iter_mut().filter_map(Option::take).collect())
        } else {
            Poll::Pending
        }
    })
    .await
}

/// A node's outside work, app by app (S-WORK-07): what a node's program runs off its handlers, and the simulator runs on
/// each of its nodes. Only an app that declares a destination or a module can ask anything of the outside, so only such
/// an app has work here, each over a seam of its own, which reaches only that app's destinations. Each commit this node confirms
/// goes to the work of the app its actor is of, unless it is that app's control actor's, and every app's work then takes
/// its turn.
pub struct OutsideWork<S> {
    apps: Vec<AppsWork<S>>,
    finding: Option<Finding<S>>,
    /// Store from which IR bundles are read to discover per-record index specs, independent of module loading.
    bundle_store: Option<crate::BundleStore>,
    /// The bundle each app's pointer on this node's board names, by the app's key prefix ([`Self::pointed`]).
    serving: BTreeMap<String, String>,
    /// Declared `(record, root_type)` specs per app key prefix, refreshed as bundles are loaded or deployed.
    app_records: BTreeMap<String, Vec<(Name, Name)>>,
    /// The bundle hash from which `app_records` was last populated for each app key prefix.
    records_bundle: BTreeMap<String, String>,
    /// Each index actor's passes ([`catch_up`]), keyed by the index actor's runtime name (`<prefix>index` and each
    /// `<prefix>index-<Record>`), with the epoch of the index's holding here that began them, if a take-up did.
    passes: BTreeMap<String, (Option<u64>, Passing)>,
    passing_over: Option<S>,
    /// App key prefixes whose board pointer stands retired (`ControlReply::Retired`, S-TENANT-09): outside work and
    /// index passes for them are dropped immediately and never restarted.
    retired: BTreeSet<String>,
}

/// How a node's outside work finds an app it was not started with (DST findings 184), or a bundle of an app it has work
/// for that the app's pointer has come to name since: what this life has found in its store, where that store is, a seam
/// of this node over no destinations and no modules, to load each app's own from, and the bundle of each app with no work here
/// whose outside work this node refused to load, by its key prefix, so it is not tried again until another is named.
struct Finding<S> {
    found_in: FoundIn,
    seam: S,
    refused: BTreeMap<String, String>,
}

/// What a node makes of a bundle's outside work: a seam over its destinations and modules; none, as what it found of a module
/// is not what the verdict named, its verdict's module line does not read, or no engine runs them (C-15); or none yet,
/// as its store did not answer or did not hand over a file the verdict names, which a later commit looks for again.
enum Loads<S> {
    Seam(S),
    Refused,
    Unread,
}

impl<S: NodeSeam + Clone + 'static> Finding<S> {
    /// This bundle of this app's outside work, as this node loads it.
    fn loads(&self, app: &ScopeHandle<AppScope>, bundle: &str) -> Loads<S> {
        let Some(loaded) = self.seam.found_bundle(app, bundle, &self.found_in.store) else {
            return Loads::Unread;
        };
        match found_app((&self.found_in.store, &self.found_in.modules), app, bundle, &loaded) {
            Ok(Some(found)) => self.seam.load_app(&found).map_or(Loads::Refused, Loads::Seam),
            Ok(None) => Loads::Unread,
            Err(_) => Loads::Refused,
        }
    }
}

impl<S: NodeSeam + Clone + 'static> OutsideWork<S> {
    /// The work of each of these apps, by its key prefix, each over its own seam. Every app has work off its handlers on a
    /// node, since each node feeds its app's index from the commits it confirms (S-READ-04).
    pub fn new(apps: impl IntoIterator<Item = (String, Option<String>, S)>) -> Self {
        let apps = apps
            .into_iter()
            .map(|(prefix, bundle, seam)| AppsWork {
                started: bundle.clone().map(|bundle| (bundle, seam.clone())),
                ..AppsWork::of(prefix, bundle, seam)
            })
            .collect();
        Self {
            apps,
            finding: None,
            bundle_store: None,
            serving: BTreeMap::new(),
            app_records: BTreeMap::new(),
            records_bundle: BTreeMap::new(),
            passes: BTreeMap::new(),
            passing_over: None,
            retired: BTreeSet::new(),
        }
    }

    /// Registers `(record, root_type)` specs for an app started statically (e.g. `--app` without `--stores`), enabling
    /// parallel per-record-type feeds and catch-up passes for it.
    pub fn serves_records(&mut self, prefix: &str, records: &[(Name, Name)]) {
        self.app_records.insert(prefix.to_owned(), records.to_vec());
        if let Some(work) = self.apps.iter_mut().find(|work| work.prefix == prefix) {
            work.sync_records(records);
        }
    }

    /// Refreshes `app_records` (and any matching `AppsWork`) from the app's currently served bundle when it changes.
    fn sync_app_records(&mut self, prefix: &str) {
        let seam = self
            .finding
            .as_ref()
            .map(|finding| &finding.seam)
            .or(self.passing_over.as_ref());
        let Some(seam) = seam else {
            return;
        };
        let Some(app_handle) = seam.app_of(&index_of(prefix)) else {
            return;
        };
        let (bundle, loaded) = if let Some(bundle) = self.serving.get(prefix).cloned() {
            if self.records_bundle.get(prefix).map(String::as_str) == Some(bundle.as_str()) {
                return;
            }
            let Some(store) = self
                .bundle_store
                .as_ref()
                .or_else(|| self.finding.as_ref().map(|finding| &finding.found_in.store))
            else {
                return;
            };
            let Some(loaded) = seam.found_bundle(&app_handle, &bundle, store) else {
                return;
            };
            (bundle, loaded)
        } else {
            let Some((bundle, loaded)) = seam.last_found_bundle(&app_handle) else {
                return;
            };
            if self.records_bundle.get(prefix).map(String::as_str) == Some(bundle.as_str()) {
                return;
            }
            (bundle, loaded)
        };
        let specs = record_specs_of(loaded.app());
        let changed = self.app_records.get(prefix) != Some(&specs);
        self.records_bundle.insert(prefix.to_owned(), bundle);
        self.app_records.insert(prefix.to_owned(), specs.clone());
        if let Some(work) = self.apps.iter_mut().find(|work| work.prefix == prefix) {
            work.sync_records(&specs);
        }
        if changed && let Some(seam) = self.passing_over.clone() {
            let per_record_enabled = !specs.is_empty();
            let app_wide = format!("{prefix}{INDEX_ACTOR}");
            let had_app_wide = self.passes.contains_key(&app_wide);
            if let Some((began, _)) = self.passes.remove(&app_wide) {
                let mirrors = self.mirrors_for(prefix, None, None);
                let pass = catch_up(
                    seam.clone(),
                    PassTarget {
                        prefix: prefix.to_owned(),
                        index: app_wide.clone(),
                        only_record: None,
                        per_record_enabled,
                        under: prefix.to_owned(),
                        mirrors,
                        began,
                    },
                );
                self.passes.insert(app_wide.clone(), (began, Box::pin(pass)));
            }
            let active_per_record: BTreeMap<String, (Name, Name)> = specs
                .iter()
                .map(|(record, root)| {
                    (
                        format!("{prefix}{}", index_actor(record)),
                        (record.clone(), root.clone()),
                    )
                })
                .collect();
            let existing_per_record: Vec<String> = self
                .passes
                .keys()
                .filter(|key| key.starts_with(prefix) && key.as_str() != app_wide.as_str())
                .cloned()
                .collect();
            for key in existing_per_record {
                let Some((began, _)) = self.passes.remove(&key) else {
                    continue;
                };
                if let Some((record, root)) = active_per_record.get(&key) {
                    let mirrors = self.mirrors_for(prefix, Some(record), Some(root));
                    let pass = catch_up(
                        seam.clone(),
                        PassTarget {
                            prefix: prefix.to_owned(),
                            index: key.clone(),
                            only_record: Some(record.clone()),
                            per_record_enabled: true,
                            under: format!("{prefix}{}-", root.as_str()),
                            mirrors,
                            began,
                        },
                    );
                    self.passes.insert(key, (began, Box::pin(pass)));
                }
            }
            if had_app_wide {
                for (key, (record, root)) in active_per_record {
                    if !self.passes.contains_key(&key) {
                        let mirrors = self.mirrors_for(prefix, Some(&record), Some(&root));
                        let pass = catch_up(
                            seam.clone(),
                            PassTarget {
                                prefix: prefix.to_owned(),
                                index: key.clone(),
                                only_record: Some(record),
                                per_record_enabled: true,
                                under: format!("{prefix}{}-", root.as_str()),
                                mirrors,
                                began: None,
                            },
                        );
                        self.passes.insert(key, (None, Box::pin(pass)));
                    }
                }
            }
        }
    }

    /// Best-effort sibling mirrors for an index pass, keeping app-wide `index` and same-root `index-<Record>` actors in
    /// sync on idle actors without cross-blocking backoff.
    fn mirrors_for(&self, prefix: &str, only_record: Option<&Name>, root: Option<&Name>) -> Vec<MirrorTarget> {
        let specs = self.app_records.get(prefix);
        match (only_record, root) {
            (None, _) => specs
                .into_iter()
                .flatten()
                .map(|(record, root)| MirrorTarget {
                    key: IndexKey::Record(record.clone()),
                    index: format!("{prefix}{}", index_actor(record)),
                    only_record: Some(record.clone()),
                    under: format!("{prefix}{}-", root.as_str()),
                })
                .collect(),
            (Some(wanted), Some(root)) => {
                let mut mirrors = vec![MirrorTarget {
                    key: IndexKey::AppWide,
                    index: format!("{prefix}{INDEX_ACTOR}"),
                    only_record: None,
                    under: prefix.to_owned(),
                }];
                if let Some(specs) = specs {
                    for (other_rec, other_root) in specs {
                        if other_root == root && other_rec != wanted {
                            mirrors.push(MirrorTarget {
                                key: IndexKey::Record(other_rec.clone()),
                                index: format!("{prefix}{}", index_actor(other_rec)),
                                only_record: Some(other_rec.clone()),
                                under: format!("{prefix}{}-", root.as_str()),
                            });
                        }
                    }
                }
                mirrors
            }
            (Some(_), None) => Vec::new(),
        }
    }

    /// From here on each app this node serves has its index caught up from here while this node holds it
    /// ([`Self::serves`], [`Self::heard`]), asking through this seam, which needs no app's destinations or modules.
    #[must_use]
    pub fn passing_over(mut self, seam: S) -> Self {
        self.passing_over = Some(seam);
        self
    }

    /// What this node's board says now of each app's pointer it has adopted: the bundle that pointer names, which the
    /// app's actors here serve, as they follow it before each run (`temper_kernel::served`), and so the one its work runs
    /// under from its next commit here ([`Self::heard`]). Its node tells it before each commit it hears.
    pub fn pointed(&mut self, board: &[Row]) {
        for prefix in crate::status::retired_on_board(board) {
            if self.retired.insert(prefix.clone()) {
                self.apps.retain(|work| work.prefix != prefix);
                self.passes.retain(|key, _| !key.starts_with(prefix.as_str()));
                self.app_records.remove(&prefix);
                self.records_bundle.remove(&prefix);
            }
        }
        self.serving = crate::status::served_on_board(board)
            .into_iter()
            .filter(|app| !self.retired.contains(&app.actors))
            .map(|app| (app.actors, app.serving.bundle))
            .collect();
    }

    /// The apps this node serves now, by key prefix, as its board says (`temper_host::status::served_on_board`): each
    /// has its index's passes here from now on, for as long as this life lasts. A pass lists nothing while this node does
    /// not hold the app's index (`files_for_the_index`), so one node in the cluster passes over each app.
    pub fn serves(&mut self, prefixes: impl IntoIterator<Item = String>) {
        if self.passing_over.is_none() {
            return;
        }
        for prefix in prefixes {
            if self.retired.contains(&prefix) {
                continue;
            }
            self.sync_app_records(&prefix);
            let Some(seam) = self.passing_over.clone() else {
                return;
            };
            let specs = self.app_records.get(&prefix).cloned().unwrap_or_default();
            let per_record_enabled = !specs.is_empty();
            let app_wide = format!("{prefix}{INDEX_ACTOR}");
            if !self.passes.contains_key(&app_wide) {
                let mirrors = self.mirrors_for(&prefix, None, None);
                let pass = catch_up(
                    seam.clone(),
                    PassTarget {
                        prefix: prefix.clone(),
                        index: app_wide.clone(),
                        only_record: None,
                        per_record_enabled,
                        under: prefix.clone(),
                        mirrors,
                        began: None,
                    },
                );
                self.passes.insert(app_wide, (None, Box::pin(pass)));
            }
            for (record, root) in specs {
                let per_record = format!("{prefix}{}", index_actor(&record));
                if !self.passes.contains_key(&per_record) {
                    let mirrors = self.mirrors_for(&prefix, Some(&record), Some(&root));
                    let pass = catch_up(
                        seam.clone(),
                        PassTarget {
                            prefix: prefix.clone(),
                            index: per_record.clone(),
                            only_record: Some(record),
                            per_record_enabled: true,
                            under: format!("{prefix}{}-", root.as_str()),
                            mirrors,
                            began: None,
                        },
                    );
                    self.passes.insert(per_record, (None, Box::pin(pass)));
                }
            }
        }
    }

    /// Allows index passes to read app IR bundles from `store` even when module loading (`finding_others_by`) is off.
    #[must_use]
    pub fn reading_bundles_from(mut self, store: crate::BundleStore) -> Self {
        self.bundle_store = Some(store);
        self
    }

    /// From here on an app this node was not started with has work here too, once this life has found it in this store
    /// and a commit of one of its actors is confirmed here, if it has outside work: each app's work over a seam that
    /// `seam` loads for it ([`NodeSeam::load_app`]).
    #[must_use]
    pub fn finding_others_by(mut self, found_in: FoundIn, seam: S) -> Self {
        self.bundle_store = Some(found_in.store.clone());
        self.finding = Some(Finding {
            found_in,
            seam,
            refused: BTreeMap::new(),
        });
        self
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch: a start of it here under
    /// that epoch ended well, or a commit of it here is confirmed ([`Self::heard`]). For an app's index, unless the app's
    /// passes here began under that epoch, they begin again now ([`catch_up`]), so a node that takes the index up passes
    /// soon after, whether or not anything commits to the index after its take-up (a list's take-up writes nothing), and
    /// not only at the next `INDEX_PASS_EVERY` of passes that began while the index was held elsewhere.
    pub fn took_up(&mut self, actor: &str, epoch: u64) {
        let Some(seam) = self.passing_over.clone() else {
            return;
        };
        if !is_index_actor(seam.running(actor).as_ref()) {
            return;
        }
        let Some(prefix) = seam.app_of(actor).map(|app| app.app_key_prefix()) else {
            return;
        };
        if self.retired.contains(&prefix) {
            return;
        }
        self.sync_app_records(&prefix);
        if self.passes.get(actor).is_some_and(|(began, _)| *began == Some(epoch)) {
            return;
        }
        let bare = actor.strip_prefix(&prefix).unwrap_or(actor);
        let is_app_wide = bare == INDEX_ACTOR;
        let per_record_enabled = self.app_records.get(&prefix).is_some_and(|specs| !specs.is_empty());
        let target = if is_app_wide {
            let mirrors = self.mirrors_for(&prefix, None, None);
            PassTarget {
                prefix: prefix.clone(),
                index: actor.to_owned(),
                only_record: None,
                per_record_enabled,
                under: prefix.clone(),
                mirrors,
                began: Some(epoch),
            }
        } else if let Some(record_str) = index_record(bare) {
            let found = self
                .app_records
                .get(&prefix)
                .and_then(|specs| specs.iter().find(|(record, _)| record.as_str() == record_str))
                .cloned();
            let Some((record, root)) = found else {
                return;
            };
            let mirrors = self.mirrors_for(&prefix, Some(&record), Some(&root));
            PassTarget {
                under: format!("{prefix}{}-", root.as_str()),
                prefix: prefix.clone(),
                index: actor.to_owned(),
                only_record: Some(record),
                per_record_enabled: true,
                mirrors,
                began: Some(epoch),
            }
        } else {
            return;
        };
        let pass = catch_up(seam.clone(), target);
        self.passes.insert(actor.to_owned(), (Some(epoch), Box::pin(pass)));
        if is_app_wide {
            let specs = self.app_records.get(&prefix).cloned().unwrap_or_default();
            for (record, root) in specs {
                let per_record = format!("{prefix}{}", index_actor(&record));
                if !self.passes.contains_key(&per_record) {
                    let mirrors = self.mirrors_for(&prefix, Some(&record), Some(&root));
                    let pass = catch_up(
                        seam.clone(),
                        PassTarget {
                            prefix: prefix.clone(),
                            index: per_record.clone(),
                            only_record: Some(record),
                            per_record_enabled: true,
                            under: format!("{prefix}{}-", root.as_str()),
                            mirrors,
                            began: None,
                        },
                    );
                    self.passes.insert(per_record, (None, Box::pin(pass)));
                }
            }
        }
    }

    /// This node holds this actor, by the name the runtime holds it under, under this epoch, and a commit of it is
    /// confirmed. Its app's work hears it, if its app has any and it is not that app's control actor. An app this node
    /// found as it ran gets its work here first, if it has any. The commit says this node holds the actor under that
    /// epoch, as its take-up does ([`Self::took_up`]).
    ///
    /// An app's outside work runs under the bundle its pointer on this node's board names, which its actors here serve
    /// ([`Self::pointed`]): once that is one whose destinations and modules its work is not over, through an evolve or a rollback
    /// after this node began or after it found the app, its work goes on over a seam of that bundle. Before this, a later
    /// bundle's destinations and modules never loaded within a node's life, so its module calls ended `CouldNotCall` with
    /// nothing run; and then, followed by the bundle this life loaded last, a bundle a deploy only checked it could load
    /// (a deploy refused, `Conflict`) ran in its stead, and a rollback to the bundle the node was started with did not.
    pub fn heard(&mut self, actor: &str, epoch: u64) {
        if self.retired.iter().any(|prefix| actor.starts_with(prefix.as_str())) {
            return;
        }
        self.took_up(actor, epoch);
        self.follow_the_pointer(actor);
        let prefix = self
            .apps
            .iter()
            .find(|app| actor.starts_with(&app.prefix))
            .map(|app| app.prefix.clone());
        if let Some(prefix) = prefix {
            self.sync_app_records(&prefix);
            let specs = self.app_records.get(&prefix).cloned();
            if let Some(app) = self.apps.iter_mut().find(|app| app.prefix == prefix) {
                if let Some(specs) = specs.as_deref() {
                    app.sync_records(specs);
                }
                let running = app.work.seam.running(actor);
                let bare = actor.strip_prefix(&app.prefix).unwrap_or(actor);
                let per_record_enabled = specs.as_deref().is_some_and(|declared| !declared.is_empty());
                let is_idx = bare == INDEX_ACTOR || (per_record_enabled && is_index_actor_name(bare));
                if !is_control_actor(running.as_ref()) && !is_idx {
                    app.work.heard(actor, epoch);
                    app.index.heard(actor);
                    let actor_root = actor
                        .strip_prefix(&app.prefix)
                        .and_then(|bare| bare.split_once('-').map(|(set, _)| set));
                    for (root, feed) in app.record_indexes.values_mut() {
                        if actor_root == Some(root.as_str()) {
                            feed.heard(actor);
                        }
                    }
                }
            }
        }
    }

    /// The work of the app this actor is of goes on over the bundle its pointer here names, if it is not over it yet.
    /// A bundle whose outside work this node refuses to load (C-15) leaves work it had over no destinations and no modules, so
    /// its calls end there, typed, and never run another bundle's; and an app with no work here gets none. A bundle this
    /// node has not read yet leaves work it had over no destinations and no modules too, under no bundle, so its next commit
    /// looks for it again, and an app with no work here none yet.
    fn follow_the_pointer(&mut self, actor: &str) {
        let Some(finding) = self.finding.as_mut() else {
            return;
        };
        let Some(app) = finding.seam.app_of(actor) else {
            return;
        };
        let prefix = app.app_key_prefix();
        let Some(bundle) = self.serving.get(&prefix) else {
            return;
        };
        match self.apps.iter_mut().find(|work| actor.starts_with(&work.prefix)) {
            Some(work) if work.bundle.as_ref() == Some(bundle) => {}
            Some(work) => match &work.started {
                Some((started, seam)) if started == bundle => {
                    let seam = seam.clone();
                    work.over(bundle, seam);
                }
                _ => match finding.loads(&app, bundle) {
                    Loads::Seam(seam) => work.over(bundle, seam),
                    Loads::Refused => work.over(bundle, finding.seam.clone()),
                    Loads::Unread => {
                        work.work.seam = finding.seam.clone();
                        work.bundle = None;
                    }
                },
            },
            None if finding.refused.get(&prefix) == Some(bundle) => {}
            None => match finding.loads(&app, bundle) {
                Loads::Seam(seam) => self.apps.push(AppsWork::of(prefix, Some(bundle.clone()), seam)),
                Loads::Refused => {
                    finding.refused.insert(prefix, bundle.clone());
                }
                Loads::Unread => {}
            },
        }
    }

    /// Every app's work moves as far as it goes, and every index's passes.
    pub fn turn(&mut self, cx: &mut Context<'_>) {
        for app in &mut self.apps {
            app.work.turn(cx);
            app.index.turn(cx);
            for (_, feed) in app.record_indexes.values_mut() {
                feed.turn(cx);
            }
        }
        // A pass never ends but with its node; one that did is begun again by the next word of what this node serves.
        self.passes
            .retain(|_, (_, passing)| passing.as_mut().poll(cx).is_pending());
    }
}

/// Asks, and tries again what must get through if it can. An attempt whose end never gets through ends unknown, by
/// whichever holder comes to look.
async fn ask_again(seam: &dyn NodeSeam, actor: &str, asked: &EffectAsk) -> Result<Vec<u8>, AskFailed> {
    let body = asked.to_bytes().map_err(|_| AskFailed)?;
    let mut tries = 1_u64;
    loop {
        let said = seam.ask(actor, body.clone()).await;
        tries = tries.saturating_add(1);
        if said.is_ok() || EFFECT_JOURNAL_ASKS.within(Count(tries)).is_err() {
            return said;
        }
    }
}

/// Takes one step of one record's work: closes a start no task here is running, begins an attempt, asks a status
/// query, or runs a module call.
async fn one_step<S: NodeSeam + Clone + 'static>(
    seam: &S,
    actor: &str,
    work: EffectWork,
    epoch: u64,
) -> Result<Vec<u8>, AskFailed> {
    match work {
        EffectWork::Later => Ok(Vec::new()),
        EffectWork::Close { key, attempt } => close(seam, actor, key, (attempt, epoch)).await,
        EffectWork::Begin { key, attempt } => attempt_once(seam, actor, key, (attempt, epoch)).await,
        EffectWork::Query {
            key,
            attempt,
            destination,
            path,
            deadline,
            trace,
        } => {
            let step = ToldStep::of(&trace, (actor, &key, "query", u64::from(attempt)));
            let started = seam.now_ms();
            let call = in_trace(EgressCall::of_status(&destination, (&path, &key)), step.as_ref());
            let method = call.method();
            let (done, seen) = match signed(seam, actor, call).await {
                Some(call) => {
                    let outcome = ended(seam.send(call), seam.after(deadline)).await;
                    let seen = EgressSeen::of(outcome.as_ref());
                    (status_hears(outcome), seen)
                }
                // Nothing was sent, which says nothing was done.
                None => (None, EgressSeen::not_sent("keys_unread")),
            };
            // A status query's non-2xx says only that the effect is not done yet, which every poll may say.
            let logged = seen.status.is_none();
            let at = (&destination, Some(method), started);
            tell_egress(seam, step.as_ref(), at, (seen, logged));
            let asked = EffectAsk::Queried {
                key,
                attempt,
                done,
                jitter: seam.random(),
            };
            ask_again(seam, actor, &asked).await
        }
        EffectWork::RunModule {
            key,
            module,
            input,
            trace,
        } => {
            let step = ToldStep::of(&trace, (actor, &key, "module", 0));
            run_module(seam.clone(), actor, (key, module, input), (epoch, step)).await
        }
    }
}

/// Runs one module call, or one calling module's run, and journals how it ended. A run told not to go on journals nothing,
/// since what it came to is what its journal says already, or what a later life of it finds there. A run in a request's
/// trace is told as its step once it ends, and its egress calls as steps inside it.
async fn run_module<S: NodeSeam + Clone + 'static>(
    seam: S,
    actor: &str,
    (key, module, input): (String, Name, Value),
    (epoch, step): (u64, Option<ToldStep>),
) -> Result<Vec<u8>, AskFailed> {
    let started = seam.now_ms();
    let egress = runs_egress(seam.clone(), actor.to_owned(), (key.clone(), step.clone()), epoch);
    let ran = seam.run_module(actor, &module, &input, egress).await;
    let told = ran.as_ref().ok().map(|(ended, instructions)| (ended, *instructions));
    tell_module(&seam, step.as_ref(), (&module, started), told);
    let Ok((ended, instructions)) = ran else {
        return Ok(Vec::new());
    };
    let asked = EffectAsk::ModuleEnded {
        key,
        module,
        ended,
        instructions,
    };
    ask_again(&seam, actor, &asked).await
}

/// How a module's run ended, as its span shows it, a child of its step's: `wasm <module> <how>`, where `how` is
/// `answered` or the kind of its failure or refusal, with how it ended, that kind and the instructions it ran as
/// attributes, and any ending but an answer marked an error (S-OBSERVE-04). One that did not answer is also a line of the
/// node's log, in a trace or not. A run told to stop (`None`) closes its span as `wasm <module> stopped` and writes no
/// line: what it came to is its journal's.
fn tell_module(
    seam: &dyn NodeSeam,
    step: Option<&ToldStep>,
    (module, started): (&Name, u64),
    told: Option<(&ModuleEnded, Count)>,
) {
    // A run told to stop (`told` none) still closes its span, which its egress calls' spans name as their parent, but it is
    // no failure: what it came to is its journal's.
    let (how, kind) = match told.map(|(ended, _)| ended) {
        None => ("stopped", None),
        Some(ModuleEnded::Answered(_)) => ("answered", None),
        Some(ModuleEnded::Failed(failed)) => (
            "failed",
            Some(match failed {
                FailedCall::Trapped => "trapped",
                FailedCall::OutOfInstructions => "out_of_instructions",
                FailedCall::OverMemory => "over_memory",
                FailedCall::PastDeadline => "past_deadline",
                FailedCall::AnswerDidNotDecode => "answer_did_not_decode",
                FailedCall::CouldNotCall => "could_not_call",
                FailedCall::PastMostCalls => "past_most_calls",
                FailedCall::RequestDiffered => "request_differed",
            }),
        ),
        Some(ModuleEnded::Refused(refused)) => (
            "refused",
            Some(match refused.why {
                InputRefusedFor::NoValue => "no_value",
                InputRefusedFor::ReadRefused => "read_refused",
                InputRefusedFor::ResponseDidNotDecode => "response_did_not_decode",
                InputRefusedFor::NotItsType => "not_its_type",
                InputRefusedFor::OverInputLimit(_) => "over_input_limit",
            }),
        ),
    };
    let how = Name::parse(how).ok();
    let kind = kind.and_then(|kind| Name::parse(kind).ok());
    let mut fields = vec![("name", Shown::Name(module))];
    fields.extend(kind.as_ref().or(how.as_ref()).map(|said| ("name", Shown::Name(said))));
    fields.push(("temper.module", Shown::Name(module)));
    fields.extend(how.as_ref().map(|how| ("temper.module.ended", Shown::Name(how))));
    fields.extend(kind.as_ref().map(|kind| ("error.type", Shown::Name(kind))));
    fields.extend(told.map(|(_, Count(instructions))| ("temper.module.instructions", Shown::Number(instructions))));
    let answered = matches!(told, Some((ModuleEnded::Answered(_), _)));
    fields.push(("success", Shown::Flag(answered)));
    if !answered && told.is_some() {
        fields.push(("error", Shown::Flag(true)));
        seam.tell(&View {
            what: MODULE_FAILED,
            fields: &fields,
        });
    }
    if let Some(step) = step {
        step.tell(MODULE_RAN, (started, seam.now_ms()), &fields, |view| seam.tell(view));
    }
}

/// A calling module's run's way to the egress adapter (S-MODULE-11), each call of which is [`egress_call`]'s, owning what it asks with.
fn runs_egress<S: NodeSeam + Clone + 'static>(
    seam: S,
    actor: String,
    (key, run): (String, Option<ToldStep>),
    epoch: u64,
) -> RunsEgress {
    Box::new(move |place, request, instructions| {
        let (seam, actor, key) = (seam.clone(), actor.clone(), key.clone());
        let step = run
            .as_ref()
            .map(|run| run.child((&actor, &key, "place", u64::from(place))));
        Box::pin(async move { egress_call(&seam, (&actor, &key, epoch), (place, request, instructions), step).await })
    })
}

/// This call, carrying the traceparent of its step if it is in a request's trace.
fn in_trace(call: EgressCall, step: Option<&ToldStep>) -> EgressCall {
    match step {
        Some(step) => call.in_trace(step.traceparent()),
        None => call,
    }
}

/// How an egress call ended, as its span shows it, a child of its step's: `egress <destination> <method> <status>`, or the
/// kind of its failure in place of a status it never got, with its method, status, body size and error kind as
/// attributes, and an ending with no 2xx marked an error (S-OBSERVE-04). One that ended so is also a line of the node's
/// log, in a trace or not, if `logged`. Its host is its destination's, which the bundle declares under that name, and a
/// call that could not be built has no method.
fn tell_egress(
    seam: &dyn NodeSeam,
    step: Option<&ToldStep>,
    (destination, method, started): (&Name, Option<EgressMethod>, u64),
    (seen, logged): (EgressSeen, bool),
) {
    let method = method.and_then(|method| Name::parse(method.word()).ok());
    let error = seen.error.and_then(|kind| Name::parse(kind).ok());
    let refused_for = seen.refused.and_then(|(cause, _)| Name::parse(cause).ok());
    let status = seen.status.map(u64::from);
    let said = status.map(Shown::Number).or(error.as_ref().map(Shown::Name));
    let mut fields: Vec<_> = [
        Some(("name", Shown::Name(destination))),
        method.as_ref().map(|method| ("name", Shown::Name(method))),
        said.map(|said| ("name", said)),
        Some(("temper.destination", Shown::Name(destination))),
        method
            .as_ref()
            .map(|method| ("http.request.method", Shown::Name(method))),
        status.map(|status| ("http.status_code", Shown::Number(status))),
        seen.body_bytes
            .map(|size| ("http.response.body.size", Shown::Number(size))),
        error.as_ref().map(|error| ("error.type", Shown::Name(error))),
        refused_for
            .as_ref()
            .map(|cause| ("temper.egress.refused_for", Shown::Name(cause))),
        seen.refused
            .map(|(_, hop)| ("temper.egress.refused_hop", Shown::Number(u64::from(hop)))),
        Some(("success", Shown::Flag(seen.error.is_none()))),
    ]
    .into_iter()
    .flatten()
    .collect();
    if seen.error.is_some() {
        fields.push(("error", Shown::Flag(true)));
        if logged {
            seam.tell(&View {
                what: EGRESS_FAILED,
                fields: &fields,
            });
        }
    }
    if let Some(step) = step {
        step.tell(EGRESS_CALLED, (started, seam.now_ms()), &fields, |view| seam.tell(view));
    }
}

/// One egress call of a run: it asks its actor through the seam, and the rechecked reply is what the module is handed, a
/// journaled reply, the go-ahead for a start journaled now, or a stop. On a go-ahead it sends that call, once, through the
/// node's one egress adapter, held to its destination's deadline, and journals how it ended, which is what the module gets. A
/// start's ask is asked once: one whose answer is lost leaves a start this life can't tell from a later one's, so the run
/// stops here, and the next life finds that call with no end and it ends unknown, never sent again.
async fn egress_call(
    seam: &dyn NodeSeam,
    (actor, key, epoch): (&str, &str, u64),
    (place, request, instructions): (u32, EgressRequest, Count),
    step: Option<ToldStep>,
) -> Result<EgressReply, RunStopped> {
    let asked = EffectAsk::EgressCall {
        key: key.to_owned(),
        place,
        request: request.clone(),
        epoch,
        instructions,
    };
    let body = asked.to_bytes().map_err(|_| RunStopped)?;
    let said = seam.ask(actor, body).await.map_err(|_| RunStopped)?;
    let (call_key, deadline) = match EgressGoAhead::from_bytes(&said).map_err(|_| RunStopped)? {
        EgressGoAhead::Reply(reply) => return Ok(reply),
        EgressGoAhead::Stop => return Err(RunStopped),
        EgressGoAhead::Send { key, deadline } => (key, deadline),
    };
    let started = seam.now_ms();
    let (heard, seen) = match EgressCall::of_module_call(&request, &call_key) {
        Some(call) => {
            let method = call.method();
            let (heard, seen) = match signed(seam, actor, in_trace(call, step.as_ref())).await {
                Some(call) => {
                    let outcome = ended(seam.send(call), seam.after(deadline)).await;
                    let seen = EgressSeen::of(outcome.as_ref());
                    (EgressCall::module_hears(outcome), seen)
                }
                // Nothing was sent: a failure with no status, as a call that made no connection is.
                None => (EgressHeard::Failed { status: 0 }, EgressSeen::not_sent("keys_unread")),
            };
            (heard, Some((method, seen)))
        }
        None => (EgressHeard::Refused, None),
    };
    let (method, seen) = seen.unwrap_or((request.method, EgressSeen::not_sent("node_refused")));
    let at = (&request.destination, Some(method), started);
    tell_egress(seam, step.as_ref(), at, (seen, true));
    let ended = EffectAsk::EgressEnded {
        key: key.to_owned(),
        place,
        heard,
    };
    let said = ask_again(seam, actor, &ended).await.map_err(|_| RunStopped)?;
    match EgressGoAhead::from_bytes(&said).map_err(|_| RunStopped)? {
        EgressGoAhead::Reply(reply) => Ok(reply),
        EgressGoAhead::Send { .. } | EgressGoAhead::Stop => Err(RunStopped),
    }
}

/// This call as it goes: as it was made, to a destination that names no signing module; or to be signed by the one its
/// destination names, with the values of that destination's keys and the time and fresh random bytes of the send, none
/// of which is journaled, so each attempt is signed anew (S-DOOR-10). Each key is its app's own under that handle, at the
/// version its tenant's log names, read from this node's vault (S-DOOR-03). The app's deployed bundle is the only
/// permission: its declared destination, its signing module at the hash of its source, and the keys it lists (decision
/// 191 (q)). Only a key scoped to the app is read, never a user's. A key the log or the vault holds no value for, or none
/// that opens, is left without one, and the egress adapter refuses a call missing any key `no_key` with nothing sent. `None` is a
/// call that can't go yet: what its app's tenant's log or vault holds of one of its keys could not be read now, so
/// nothing was sent, and the same call can go again.
async fn signed(seam: &dyn NodeSeam, actor: &str, call: EgressCall) -> Option<EgressCall> {
    let Some((signer, keys)) = seam.signing(actor, call.destination()) else {
        return Some(call);
    };
    let mut call = call.signed_by(signer, &keys);
    if !keys.is_empty() {
        let app = seam.app_of(actor)?;
        for handle in keys {
            let ask = vault_entry_ask(app.scope().app(), &handle).ok()?;
            let said = seam.ask(&app.tenant().platform_log_name(), ask).await.ok()?;
            let version = vault_entry_version(&said)?;
            if let (Some(version), Some(key)) = (version, VaultKey::of_app(&KeyId::of_app(&app), handle)) {
                call = seam.read_key(&key, version, call).await?;
            }
        }
    }
    Some(call.sent_at(seam.now_ms(), &seam.fresh_bytes(actor)))
}

/// How long since these readings of this node's monotonic and wall clocks, by whichever counts more: the monotonic one,
/// which no step of the wall clock moves, or the wall clock, which keeps moving while the node is paused (DST-FINDINGS
/// 228). A monotonic clock that reads earlier than its reading counts as no time left at all.
fn since(seam: &dyn NodeSeam, (mono_ms, wall_ms): (u64, u64)) -> u64 {
    let on_mono = seam.mono_ms().checked_sub(mono_ms).unwrap_or(u64::MAX);
    on_mono.max(seam.now_ms().saturating_sub(wall_ms))
}

/// A start no task here is running, which ends unknown.
async fn close(
    seam: &dyn NodeSeam,
    actor: &str,
    key: String,
    (attempt, epoch): (u32, u64),
) -> Result<Vec<u8>, AskFailed> {
    let asked = EffectAsk::Close {
        key,
        attempt,
        epoch,
        jitter: seam.random(),
    };
    ask_again(seam, actor, &asked).await
}

/// Journals a start, and on its go-ahead sends that attempt, once, and journals how it ended. A resend goes only "inside
/// the time the destination declares its target keeps keys (S-DOOR-12), after which the effect ends unknown"
/// (S-WORK-07): one whose window has run out by the send, counted on this node's clocks from before it asked to begin,
/// so from no later than its start, is not sent, and ends as nothing sent does.
async fn attempt_once(
    seam: &dyn NodeSeam,
    actor: &str,
    key: String,
    (attempt, epoch): (u32, u64),
) -> Result<Vec<u8>, AskFailed> {
    let asked = EffectAsk::Begin {
        key: key.clone(),
        attempt,
        epoch,
    };
    let body = asked.to_bytes().map_err(|_| AskFailed)?;
    let asked_at = (seam.mono_ms(), seam.now_ms());
    let said = seam.ask(actor, body).await?;
    let GoAhead::Send {
        destination,
        request,
        refused_path,
        deadline,
        window_left,
        trace,
    } = GoAhead::from_bytes(&said).map_err(|_| AskFailed)?
    else {
        return Ok(Vec::new());
    };
    let step = ToldStep::of(&trace, (actor, &key, "attempt", u64::from(attempt)));
    let started = seam.now_ms();
    let (heard, seen) = match EgressCall::of_attempt((&destination, &request), &key) {
        Some(call) => {
            let method = call.method();
            let (heard, seen) = match signed(seam, actor, in_trace(call, step.as_ref())).await {
                // A resend whose window has run out: nothing is sent, as if no connection could be made.
                Some(_) if window_left.is_some_and(|left| since(seam, asked_at) > left.0) => {
                    (AttemptHeard::Transient, EgressSeen::not_sent("window_passed"))
                }
                Some(call) => {
                    let outcome = ended(seam.send(call), seam.after(deadline)).await;
                    let seen = EgressSeen::of(outcome.as_ref());
                    (attempt_hears(outcome, refused_path.as_ref()), seen)
                }
                // Nothing was sent, and the same attempt can go again.
                None => (AttemptHeard::Transient, EgressSeen::not_sent("keys_unread")),
            };
            (heard, Some((method, seen)))
        }
        // A request stored in a form no egress can send: nothing was sent.
        None => (AttemptHeard::Failed, None),
    };
    let (method, seen) = seen.map_or((None, EgressSeen::not_sent("node_refused")), |(method, seen)| {
        (Some(method), seen)
    });
    tell_egress(seam, step.as_ref(), (&destination, method, started), (seen, true));
    let ended = EffectAsk::End {
        key,
        attempt,
        heard,
        jitter: seam.random(),
    };
    ask_again(seam, actor, &ended).await
}

/// The apps' indexes this node's starts took up, each under its own scope with its epoch, as each start that ended well
/// tells it, kept for the work off its handlers (`OutsideWork::took_up`, which moves only an index's pass) until that
/// work turns with the index's app served, with that work's waker, which each one told wakes. One told before that
/// work's first turn is told to no one, as a commit then is (`Node::run_off_handlers`).
#[derive(Clone, Default)]
pub struct TakenUp(Arc<Mutex<(ScopedMap<TakenUnder>, Option<Waker>)>>);

/// The epochs a start here took an app's index actors (`index` and `index-<Record>`) up under, kept under that app's
/// own scope (S-TENANT-01).
#[derive(Default)]
pub struct TakenUnder(BTreeMap<IndexKey, u64>);

impl Scoped for TakenUnder {
    type Scope = AppScope;
}

impl TakenUp {
    /// A start of this actor here under this epoch ended well; only an app's index actors are kept.
    pub fn told(&self, actor: &ScopeHandle<ActorScope>, epoch: u64) {
        let Some(key) = IndexKey::from_bare(actor.scope().actor().as_str()) else {
            return;
        };
        let waker = {
            let (taken, waker) = &mut *self.locked();
            let Some(waker) = waker.clone() else {
                return;
            };
            let app = actor.app();
            let mut held = taken.remove(&app).unwrap_or_default();
            held.0.insert(key, epoch);
            taken.insert(&app, held);
            waker
        };
        waker.wake();
    }

    /// Each of these indexes, of the apps the board serves, taken up since it was last heard, by the name the runtime
    /// holds it under, with its epoch, looked up by its own scope; this turn's waker is the one told from now on.
    /// An index taken up before its app's pointer is on the board stays kept until it is: the app is not served before
    /// then, so its index's pass starts when it is served.
    pub fn heard(&self, turn: &Context<'_>, served: &[ScopeHandle<ActorScope>]) -> Vec<(String, u64)> {
        let (taken, waker) = &mut *self.locked();
        if !waker.as_ref().is_some_and(|kept| kept.will_wake(turn.waker())) {
            *waker = Some(turn.waker().clone());
        }
        let mut out = Vec::new();
        for index in served {
            let app = index.app();
            if let Some(TakenUnder(entries)) = taken.remove(&app) {
                let prefix = app.app_key_prefix();
                for (key, epoch) in entries {
                    out.push((format!("{prefix}{}", key.bare()), epoch));
                }
            }
        }
        out
    }

    /// These indexes' apps are served here now, as a pointer this node's board adopted says: a take-up kept for one of
    /// them wakes the work off its handlers, so its pass starts with the adoption and not with whatever work comes
    /// next (review rv-b6ae8fde55).
    pub fn now_served(&self, served: &[ScopeHandle<ActorScope>]) {
        let waker = {
            let (taken, waker) = &*self.locked();
            served
                .iter()
                .any(|index| taken.get(&index.app()).is_some_and(|held| !held.0.is_empty()))
                .then(|| waker.clone())
                .flatten()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    fn locked(&self) -> MutexGuard<'_, (ScopedMap<TakenUnder>, Option<Waker>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The apps this node serves, by key prefix: each its board has a pointer for (`crate::status::served_on_board`), and
/// each it was started with and holds from its start (`started_with`), which no pointer need name, as serve's `--app`
/// with no `--stores` (review rv-b6ae8fde55).
pub fn apps_served_here(board: &[Row], started_with: &[String]) -> Vec<String> {
    let retired = crate::status::retired_on_board(board);
    let mut served: Vec<String> = started_with
        .iter()
        .filter(|prefix| !retired.contains(prefix))
        .cloned()
        .collect();
    for app in crate::status::served_on_board(board) {
        if !served.contains(&app.actors) {
            served.push(app.actors);
        }
    }
    served
}

/// The name the runtime holds an app's index under, by the app's key prefix.
pub fn index_of(prefix: &str) -> String {
    format!("{prefix}{INDEX_ACTOR}")
}
