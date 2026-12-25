//! What a node's program knows of the modules and authorizers of an app it serves, whether it was started with the app or found
//! it in its store as it ran (S-MODULE-03, S-WORK-07, DST findings 184). `temper-serve` and the simulator both read an
//! app's modules through these, so neither keeps its own rule for which artefacts a verdict names, or for when an app it
//! found has outside work here.
//!
//! - [`artefacts_named`]: each `module` line of the verdict that lets a node load a bundle names a module and the hash of
//!   what admission compiled of it, held beside that verdict as `<hash>.artefact`, in hex. A file that is not there, or is
//!   not hex, is no artefact, and the engine that loads it is what refuses it, by the hash the line named.
//! - [`FoundBundles`]: what one life of a node has found in its store of each app it was not started with, by the app's
//!   handle: the bundle a machine of that app last read there. Only the node's own reads write it ([`crate::Given`]).
//! - [`found_app`]: an app found so, as its verdict holds it. Every app has outside work, since each node feeds its index
//!   (S-READ-04), so its outside work then starts on this node ([`crate::node_task::OutsideWork`]), once a commit of one
//!   of its actors is confirmed here.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use temper_api::{Api, FindsBundles};
use temper_ir::hash::{Hash, bytes_of_hex};
use temper_ir::kinds::App;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::Name;
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::commit::StatelessAuthorizer;
use temper_kernel::policy::{
    Authorizer, ChangeRequest, DecidedBy, PartRequest, PolicyAnswer, PolicyRequest, ReadAnswer, ReadRequest,
};
use temper_kernel::scope::{AppScope, ScopeHandle, Scoped, ScopedMap};
use temper_kernel::served::{LoadedBundle, share_bundle, table_of_stored};
use temper_kernel::start::BundleUnreadable;
use temper_policy::CedarAuthorizer;
use temper_step::authorized::{Authorized, NotAuthorized, WriteRecord};
use temper_wasm::{AppModules, DeadlineClock, ModuleHost, NamedArtefact, Verifier};

use crate::BundleStore;

/// What admission compiled of one module, as a verdict names it: the module, the hash the verdict names, and the bytes
/// held under that hash, which the engine that loads them checks against it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedBytes {
    pub module: Name,
    pub named: Hash,
    pub bytes: Vec<u8>,
}

/// A verdict's `module` line that names no module and hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleLineMalformed;

/// What a verdict's module lines name of each module: its hash, and the bytes of the file `<hash>.artefact` beside the
/// verdict, which holds them in hex, as `read_file` reads that file. A file that is not there or is not hex gives no bytes.
pub fn artefacts_named(
    lines: &[String],
    read_file: impl Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<NamedBytes>, ModuleLineMalformed> {
    let mut artefacts = Vec::new();
    for line in lines {
        let named = line.split_once(' ').and_then(|(module, hash)| {
            let module = Name::parse(module).ok()?;
            let named = Hash::of_hex(hash)?;
            Some((module, named, hash))
        });
        let (module, named, hash) = named.ok_or(ModuleLineMalformed)?;
        let held = read_file(&format!("{hash}.artefact"));
        let text = held.and_then(|held| String::from_utf8(held).ok());
        let bytes = text.and_then(|text| bytes_of_hex(text.trim())).unwrap_or_default();
        artefacts.push(NamedBytes { module, named, bytes });
    }
    Ok(artefacts)
}

/// Outcome of loading one stored bundle into a shared immutable [`LoadedBundle`].
pub type BundleOutcome = Result<LoadedBundle, BundleUnreadable>;

fn load_table_only(store: &BundleStore, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<BundleOutcome> {
    let stored = (store.read)(&store.at, app, bundle)?;
    Some(table_of_stored(&stored).map(|table| share_bundle(table, None)))
}

#[derive(Debug)]
struct ScopedAuthorizer(CedarAuthorizer);

impl Scoped for ScopedAuthorizer {
    type Scope = AppScope;
}

/// A compiled [`CedarAuthorizer`] shared by reference count across actors of one `(app, bundle)` in this node life.
#[derive(Clone)]
pub struct CachedAuthorizer {
    app: ScopeHandle<AppScope>,
    kept: Arc<ScopedMap<ScopedAuthorizer>>,
}

impl core::fmt::Debug for CachedAuthorizer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CachedAuthorizer").finish_non_exhaustive()
    }
}

/// Wraps one compiled [`CedarAuthorizer`] under its app scope so clones share the compiled policy by reference count.
#[must_use]
pub fn cached_authorizer(app: &ScopeHandle<AppScope>, authorizer: CedarAuthorizer) -> CachedAuthorizer {
    let mut kept = ScopedMap::new();
    kept.insert(app, ScopedAuthorizer(authorizer));
    CachedAuthorizer {
        app: app.clone(),
        kept: Arc::new(kept),
    }
}

impl CachedAuthorizer {
    fn authorizer(&self) -> Option<&CedarAuthorizer> {
        self.kept.get(&self.app).map(|scoped| &scoped.0)
    }

    /// Whether both handles point to the exact same compiled Cedar policy allocation.
    #[must_use]
    pub fn same_compiled(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.kept, &other.kept)
    }
}

const MISSING_AUTHORIZER: &str = "cached authorizer missing for its app scope";

impl Authorizer for CachedAuthorizer {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer {
        self.authorizer().map_or_else(
            || PolicyAnswer::EngineError {
                why: MISSING_AUTHORIZER.into(),
            },
            |d| d.decide(request),
        )
    }
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        self.authorizer().map_or_else(
            || {
                Err(NotAuthorized::Undecided {
                    why: MISSING_AUTHORIZER.into(),
                })
            },
            |d| d.authorize(request, position),
        )
    }
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy {
        self.authorizer()
            .map_or(DecidedBy::Undecided, |d| d.decided_by(request))
    }
    fn readable(&self, request: &ReadRequest) -> ReadAnswer {
        self.authorizer().map_or_else(
            || ReadAnswer::EngineError {
                why: MISSING_AUTHORIZER.into(),
            },
            |d| d.readable(request),
        )
    }
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy {
        self.authorizer()
            .map_or(DecidedBy::Undecided, |d| d.read_decided_by(request))
    }
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer {
        self.authorizer().map_or_else(
            || PolicyAnswer::EngineError {
                why: MISSING_AUTHORIZER.into(),
            },
            |d| d.part_readable(request),
        )
    }
    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer {
        self.authorizer().map_or_else(
            || PolicyAnswer::EngineError {
                why: MISSING_AUTHORIZER.into(),
            },
            |d| d.change_permitted(request),
        )
    }
    fn of_nothing(&self) -> StatelessAuthorizer<'_> {
        self.authorizer()
            .map_or_else(|| StatelessAuthorizer::new(self), Authorizer::of_nothing)
    }
    fn for_list(&self, template: &ReadRequest) -> Option<Box<dyn Authorizer>> {
        self.authorizer().and_then(|d| d.for_list(template))
    }
    fn for_conversion(&self) -> Option<Box<dyn Authorizer>> {
        self.authorizer().and_then(Authorizer::for_conversion)
    }
}

#[derive(Default)]
struct Found {
    last: Option<String>,
    bundles: Vec<(String, BundleOutcome)>,
    cedar: Vec<(String, CachedAuthorizer)>,
}

impl Scoped for Found {
    type Scope = AppScope;
}

/// What one life of a node has cached for each app found in its store, kept by the app's handle.
#[derive(Clone)]
pub struct FoundBundles {
    kept: Arc<Mutex<ScopedMap<Found>>>,
    load: fn(&BundleStore, &ScopeHandle<AppScope>, &str) -> Option<BundleOutcome>,
}

impl Default for FoundBundles {
    fn default() -> Self {
        Self::loading_with(load_table_only)
    }
}

impl core::fmt::Debug for FoundBundles {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FoundBundles").finish_non_exhaustive()
    }
}

impl FoundBundles {
    #[must_use]
    pub fn loading_with(load: fn(&BundleStore, &ScopeHandle<AppScope>, &str) -> Option<BundleOutcome>) -> Self {
        Self {
            kept: Arc::new(Mutex::new(ScopedMap::new())),
            load,
        }
    }

    fn locked(&self) -> MutexGuard<'_, ScopedMap<Found>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_app<R>(&self, app: &ScopeHandle<AppScope>, f: impl FnOnce(&mut Found) -> R) -> R {
        let mut guard = self.locked();
        if guard.get(app).is_none() {
            guard.insert(app, Found::default());
        }
        match guard.get_mut(app) {
            Some(entry) => f(entry),
            None => f(&mut Found::default()),
        }
    }

    fn load_cached(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
        store: &BundleStore,
        record_last: bool,
    ) -> Option<BundleOutcome> {
        {
            let mut guard = self.locked();
            if let Some(entry) = guard.get_mut(app)
                && let Some((_, cached)) = entry.bundles.iter().find(|(h, _)| h == bundle)
            {
                let hit = cached.clone();
                if record_last {
                    entry.last = Some(bundle.to_owned());
                }
                return Some(hit);
            }
        }
        let loaded = (self.load)(store, app, bundle)?;
        Some(self.with_app(app, |entry| {
            if record_last {
                entry.last = Some(bundle.to_owned());
            }
            if let Some((_, existing)) = entry.bundles.iter().find(|(h, _)| h == bundle) {
                return existing.clone();
            }
            entry.bundles.push((bundle.to_owned(), loaded.clone()));
            loaded
        }))
    }

    /// Actor-path lookup: caches per `(app, bundle)` and updates `last` on hits and misses (handles A -> B -> A).
    pub fn table_or_load(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
        store: &BundleStore,
    ) -> Option<BundleOutcome> {
        self.load_cached(app, bundle, store, true)
    }

    /// API-path lookup: caches per `(app, bundle)` without updating actor-path `last`.
    pub fn peek_or_load(
        &self,
        app: &ScopeHandle<AppScope>,
        bundle: &str,
        store: &BundleStore,
    ) -> Option<BundleOutcome> {
        self.load_cached(app, bundle, store, false)
    }

    /// Returns the cached compiled [`CachedAuthorizer`] for `(app, bundle)`, compiling once outside the lock on miss.
    pub fn authorizer_for(&self, app: &ScopeHandle<AppScope>, bundle: &str, ir: &App) -> CachedAuthorizer {
        if let Some(hit) = self
            .locked()
            .get(app)
            .and_then(|entry| entry.cedar.iter().find(|(h, _)| h == bundle).map(|(_, d)| d.clone()))
        {
            return hit;
        }
        let authorizer = cached_authorizer(app, CedarAuthorizer::serving(ir, POLICY_WORK.value(), app));
        self.with_app(app, |entry| {
            if let Some((_, existing)) = entry.cedar.iter().find(|(h, _)| h == bundle) {
                return existing.clone();
            }
            entry.cedar.push((bundle.to_owned(), authorizer.clone()));
            authorizer
        })
    }

    /// The bundle name and cached [`LoadedBundle`] last loaded on the actor path for `app`, if readable.
    #[must_use]
    pub fn last_of(&self, app: &ScopeHandle<AppScope>) -> Option<(String, LoadedBundle)> {
        let guard = self.locked();
        let entry = guard.get(app)?;
        let bundle = entry.last.as_ref()?;
        let (_, loaded) = entry.bundles.iter().find(|(h, _)| h == bundle)?;
        Some((bundle.clone(), loaded.as_ref().ok()?.clone()))
    }
}

/// Adapts a node's [`FoundBundles`] cache to [`FindsBundles`] so the HTTP API shares one cache per life.
pub struct StoreBundles {
    found: FoundBundles,
    store: BundleStore,
    /// How a file admission wrote beside a bundle's verdicts is read there, as serving reads its modules
    /// ([`ModulesStore::read_artefact`]): the one part of how serving reads modules that this needs.
    read_artefact: fn(at: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>>,
    app_of: fn(&str) -> Option<ScopeHandle<AppScope>>,
}

impl StoreBundles {
    pub fn new(
        found: FoundBundles,
        store: BundleStore,
        read_artefact: fn(at: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>>,
        app_of: fn(&str) -> Option<ScopeHandle<AppScope>>,
    ) -> Self {
        Self {
            found,
            store,
            read_artefact,
            app_of,
        }
    }
}

impl FindsBundles for StoreBundles {
    fn verdicts(&self, _actors: &str, _bundle: &str) -> Vec<VerdictRecord> {
        Vec::new()
    }

    fn beside(&self, actors: &str, bundle: &str, file: &str) -> Option<Vec<u8>> {
        let app = (self.app_of)(actors)?;
        let beside = BesideABundle {
            bundle: bundle.to_owned(),
            file: file.to_owned(),
        };
        (self.read_artefact)(&self.store.at, &app, &beside)
    }

    fn loaded(&self, actors: &str, bundle: &str) -> Option<LoadedBundle> {
        let app = (self.app_of)(actors)?;
        self.found.peek_or_load(&app, bundle, &self.store)?.ok()
    }
}

/// An app a node found in its store as it ran, with outside work: its handle, its key prefix, the IR the verdict that
/// lets the node load it holds, and what that verdict names of each of its modules.
#[derive(Clone, Debug)]
pub struct FoundApp {
    pub app: ScopeHandle<AppScope>,
    pub prefix: String,
    pub bundle: String,
    pub ir: App,
    pub artefacts: Vec<NamedBytes>,
}

/// How a node's program reads what admission wrote of a bundle's modules beside its verdicts, in the store a
/// [`BundleStore`] names: the verdict's module lines, and each file there by its name. Like that store's own reader, it
/// holds how to read and nothing it read.
/// One file admission wrote beside the verdicts on a bundle: that bundle, and the file's name there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BesideABundle {
    pub bundle: String,
    pub file: String,
}

#[derive(Clone, Copy)]
pub struct ModulesStore {
    /// The `module` lines of the verdict that lets this node load this bundle of this app, each a module and the hash of
    /// what admission compiled of it, if a verdict lets it.
    pub read_modules: fn(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<String>>,
    /// The bytes of a file admission wrote beside the verdicts on this bundle of this app, by its name there
    /// (`<hash>.artefact`, a module's compiled bytes in hex), if it is there.
    pub read_artefact: fn(at: &str, app: &ScopeHandle<AppScope>, beside: &BesideABundle) -> Option<Vec<u8>>,
}

/// It prints without its functions, whose addresses differ on every run.
impl core::fmt::Debug for ModulesStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModulesStore").finish_non_exhaustive()
    }
}

/// Where a node's outside work finds an app it was not started with: the store, and how it reads what admission wrote of
/// a bundle's modules there. Which bundle of an app this life found there its seam says ([`crate::node_task::NodeSeam`]).
#[derive(Clone, Debug)]
pub struct FoundIn {
    pub store: BundleStore,
    pub modules: ModulesStore,
}

/// This bundle of this app from its already-loaded [`LoadedBundle`], reading module artefacts beside its verdict: `None`
/// if a file the verdict names was not handed over, which a later look may find; a module line that does not read is
/// refused, as no later look reads it otherwise.
pub fn found_app(
    (store, modules): (&BundleStore, &ModulesStore),
    app: &ScopeHandle<AppScope>,
    bundle: &str,
    loaded: &LoadedBundle,
) -> Result<Option<FoundApp>, ModuleLineMalformed> {
    let ir = loaded.app().clone();
    let lines = match loaded.verdict() {
        Some(verdict) => verdict.modules.clone(),
        None => (modules.read_modules)(&store.at, app, bundle).unwrap_or_default(),
    };
    let unread = core::cell::Cell::new(false);
    let read_file = |file: &str| {
        let beside = BesideABundle {
            bundle: bundle.to_owned(),
            file: file.to_owned(),
        };
        let read = (modules.read_artefact)(&store.at, app, &beside);
        unread.set(unread.get() || read.is_none());
        read
    };
    let artefacts = artefacts_named(&lines, read_file)?;
    // A file its store did not hand over is not yet found, and the next look finds it or not: only a file found and not
    // what the verdict named is refused for good (C-15).
    if unread.get() {
        return Ok(None);
    }
    Ok(Some(FoundApp {
        app: app.clone(),
        prefix: app.app_key_prefix(),
        bundle: bundle.to_owned(),
        ir,
        artefacts,
    }))
}

struct CachedModules {
    bundle: String,
    generation: u64,
    modules: AppModules,
}

impl Scoped for CachedModules {
    type Scope = AppScope;
}

/// One active bundle's loaded modules per app on this node, keyed by [`AppScope`] (S-TENANT-01), bounded to one
/// active bundle per app so deploys replace old compiled modules immediately. Shared by `temper-serve` and the
/// simulator's front to load inbound verifying middleware from the same production path (`AppModules::load`).
#[derive(Clone)]
pub struct ActiveModules {
    kept: Arc<Mutex<ScopedMap<CachedModules>>>,
    clock: DeadlineClock,
}

impl ActiveModules {
    #[must_use]
    pub fn ticking_by(clock: DeadlineClock) -> Self {
        Self {
            kept: Arc::new(Mutex::new(ScopedMap::new())),
            clock,
        }
    }

    /// The verifying module `module` of `(app, bundle)`, loaded through `AppModules::load` over the verdict and
    /// artefacts `api` holds for it, cached per `AppScope` (replacing any prior bundle on deploy).
    #[must_use]
    pub fn verifier_of(&self, api: &Api, app: &ScopeHandle<AppScope>, bundle: &str, module: &Name) -> Option<Verifier> {
        let seen = {
            let guard = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = guard.get(app) {
                if entry.bundle == bundle {
                    return entry.modules.verifier(module);
                }
                Some(entry.generation)
            } else {
                None
            }
        };
        let actors = app.app_key_prefix();
        let loaded = api.held_bundle(&actors, bundle)?;
        let verdict = loaded.verdict()?;
        let named = artefacts_named(&verdict.modules, |file| api.beside_file(&actors, bundle, file)).ok()?;
        let artefacts: Vec<NamedArtefact> = named
            .into_iter()
            .map(|one| NamedArtefact {
                module: one.module,
                named: one.named.0,
                bytes: one.bytes,
            })
            .collect();
        let host = ModuleHost::ticking_by(&self.clock).ok()?;
        let modules = AppModules::load(&host, loaded.app(), &artefacts).ok()?;
        let verifier = modules.verifier(module);
        let mut guard = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.get(app).map(|entry| entry.generation) == seen {
            guard.insert(
                app,
                CachedModules {
                    bundle: bundle.to_owned(),
                    generation: seen.map_or(1, |generation| generation.saturating_add(1)),
                    modules,
                },
            );
        }
        verifier
    }
}
