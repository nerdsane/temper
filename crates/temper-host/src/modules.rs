//! What a node's program knows of the modules and doors of an app it serves, whether it was started with the app or found
//! it in its store as it ran (S-MODULE-03, S-WORK-07, DST findings 184). `temper-serve` and the simulator both read an
//! app's modules through these, so neither keeps its own rule for which artefacts a verdict names, or for when an app it
//! found has outside work here.
//!
//! - [`artefacts_named`]: each `module` line of the verdict that lets a node load a bundle names a module and the hash of
//!   what admission compiled of it, held beside that verdict as `<hash>.artefact`, in hex. A file that is not there, or is
//!   not hex, is no artefact, and the engine that loads it is what refuses it, by the hash the line named.
//! - [`FoundBundles`]: what one life of a node has found in its store of each app it was not started with, by the app's
//!   handle: the bundle a machine of that app last read there. Only the node's own reads write it ([`crate::Given`]).
//! - [`found_app`]: an app found so, as its verdict holds it, if it has outside work: a destination to call or a module
//!   to run ([`crate::node_task::asks_outside`]). Its outside work then starts on this node ([`crate::node_task::OutsideWork`]),
//!   once a commit of one of its actors is confirmed here.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use temper_ir::encoding::from_ir_bytes;
use temper_ir::hash::{Hash, bytes_of_hex};
use temper_ir::kinds::App;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::Name;
use temper_kernel::scope::{AppScope, ScopeHandle, Scoped, ScopedMap};

use crate::BundleStore;
use crate::node_task::asks_outside;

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
    let mut artefacts = Vec::with_capacity(lines.len());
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

/// The bundle a machine of one app this life found in its store last read there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    bundle: String,
}

impl Scoped for Found {
    type Scope = AppScope;
}

/// What one life of a node has found in its store of each app it was not started with, kept by the app's handle, so no
/// app's entry is reached by another's name. Every copy is the same life's.
#[derive(Clone, Default)]
pub struct FoundBundles {
    kept: Arc<Mutex<ScopedMap<Found>>>,
}

/// It prints that it is one, as what it holds is each app's by its handle.
impl core::fmt::Debug for FoundBundles {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FoundBundles").finish_non_exhaustive()
    }
}

impl FoundBundles {
    fn locked(&self) -> MutexGuard<'_, ScopedMap<Found>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A machine of this app read this bundle of it in the store.
    pub fn found(&self, app: &ScopeHandle<AppScope>, bundle: &str) {
        let found = Found {
            bundle: bundle.to_owned(),
        };
        self.locked().insert(app, found);
    }

    /// The bundle of this app this life last found in its store, if it found one.
    #[must_use]
    pub fn bundle_of(&self, app: &ScopeHandle<AppScope>) -> Option<String> {
        self.locked().get(app).map(|found| found.bundle.clone())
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

/// This bundle of this app as the store holds it, if a verdict there lets this node load it, its IR reads, its module
/// lines name modules, and it has outside work. One that has none can ask nothing, so its commits cost nothing here.
#[must_use]
pub fn found_app(
    (store, modules): (&BundleStore, &ModulesStore),
    app: &ScopeHandle<AppScope>,
    bundle: &str,
) -> Option<FoundApp> {
    let stored = (store.read)(&store.at, app, bundle)?;
    let ir: App = from_ir_bytes(&stored, DepthLeft::of(RECURSION)).ok()?;
    let lines = (modules.read_modules)(&store.at, app, bundle).unwrap_or_default();
    let read_file = |file: &str| {
        let beside = BesideABundle {
            bundle: bundle.to_owned(),
            file: file.to_owned(),
        };
        (modules.read_artefact)(&store.at, app, &beside)
    };
    let artefacts = artefacts_named(&lines, read_file).ok()?;
    if !asks_outside(&ir.doors, !ir.module_contracts.is_empty()) {
        return None;
    }
    Some(FoundApp {
        app: app.clone(),
        prefix: app.app_key_prefix(),
        bundle: bundle.to_owned(),
        ir,
        artefacts,
    })
}
