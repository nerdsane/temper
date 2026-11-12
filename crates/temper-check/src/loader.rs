//! The one loader (S-IR-01): the one function that calls a skin, which runs only in admission and the gate.
//!
//! A bundle is one spec in one accepted skin plus exactly the Rust module sources it names by hash, and nothing
//! else: a second spec, a rules file or any other authored file is refused, a named module that is missing is
//! refused, and a module the spec does not name is refused (S-IR-01). A serving node links none of this.
//!
//! What this does not do yet: the kernel's hash over a bundle's canonical bytes (S-EVOLVE-08). A proposal's hash is
//! taken where it comes in, by a route that can't lower a spec, so that waits on a route that proposes those bytes.
//! So `Admitted` holds what they will, and nothing hashes it here.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
pub use temper_quint::TemplateUse;
use temper_quint::{Refusal, read_spec, write_generated};

use crate::checker::hash::sha256;
use crate::loader_checks::{Ceilings, LoaderRefusal, check_app};

/// What an accepted skin's spec file is called.
const QUINT_SKIN: &str = ".qnt";
/// What a module source is called.
const MODULE_SOURCE: &str = ".rs";
/// The file of a bundle that names the version it replaces, by that version's hash in hex, as the bundle's hash covers
/// its parent's (S-EVOLVE-08). The one loader reads no such file: the gate takes it off first. A bundle with none is a
/// first version.
pub const PARENT: &str = "parent";
/// Where admission's input may hold, beside a bundle's own files, the files of the version it replaces: the bytes that
/// version was proposed as, which must hash to what the `parent` file names. They are evidence, part of no bundle.
pub const REPLACED: &str = "parent/";

/// Is this a bundle's `parent` file?
pub fn is_the_parent(path: &str) -> bool {
    path == PARENT
}

/// The path, in the version a bundle replaces, of this file of admission's input, if it is one of that version's.
pub fn of_the_replaced(path: &str) -> Option<&str> {
    path.strip_prefix(REPLACED)
}

/// One authored file of a bundle: its path inside the bundle and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub path: String,
    pub text: String,
}

/// Why a bundle is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadRefusal {
    /// No file is a spec in an accepted skin.
    NoSpec,
    /// A second spec, of any skin.
    SecondSpec { path: String },
    /// A file that is no spec and no module source: a rules file, CSDL, TOML or Cedar has no place in a bundle.
    NotOfABundle { path: String },
    /// A module source the spec does not name by hash.
    ModuleNotNamed { path: String },
    /// A hash the spec names with no module source behind it.
    ModuleMissing { hash: Vec<u8> },
    /// What the skin refused, at its line and column.
    Spec(Refusal),
    /// What the loader's checks of the IR refused.
    Checks(LoaderRefusal),
}

impl LoadRefusal {
    /// What its author writes instead, where the skin says (`temper_quint::Reason::instead`) or the loader's checks
    /// have one thing to suggest (`Problem::suggestion`, S-VERIFY-03).
    pub fn instead(&self) -> Option<&'static str> {
        match self {
            Self::Spec(refusal) => refusal.reason.instead(),
            Self::Checks(refused) => refused.problem.suggestion(),
            Self::NoSpec
            | Self::SecondSpec { .. }
            | Self::NotOfABundle { .. }
            | Self::ModuleNotNamed { .. }
            | Self::ModuleMissing { .. } => None,
        }
    }
}

/// A bundle the loader took: its one IR, the spec it came from, the hash of each module source the spec names and
/// of each bundle it follows, and what the sheet shows of its templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub ir: App,
    pub spec_source: String,
    pub module_sources: BTreeSet<Vec<u8>>,
    pub parents: BTreeSet<Vec<u8>>,
    pub templates: Vec<TemplateUse>,
}

/// Reads a bundle's files into the one IR through the one skin, and checks it.
pub fn load(files: &[BundleFile], ceilings: &Ceilings) -> Result<Admitted, LoadRefusal> {
    let mut spec: Option<&BundleFile> = None;
    let mut sources: Vec<(&BundleFile, Vec<u8>)> = Vec::new();
    for file in files {
        if file.text == temper_quint::library::TEXT {
            // The library beside a spec, for Quint's tools to read, is what ships with the kernel. It is no
            // part of the bundle, and its version is inside the hash.
            continue;
        }
        if file.path.ends_with(QUINT_SKIN) {
            if spec.is_some() {
                return Err(LoadRefusal::SecondSpec {
                    path: file.path.clone(),
                });
            }
            spec = Some(file);
        } else if file.path.ends_with(MODULE_SOURCE) {
            sources.push((file, sha256(file.text.as_bytes()).0.to_vec()));
        } else {
            return Err(LoadRefusal::NotOfABundle {
                path: file.path.clone(),
            });
        }
    }
    let Some(spec) = spec else {
        return Err(LoadRefusal::NoSpec);
    };
    let read = read_spec(&spec.text).map_err(LoadRefusal::Spec)?;
    for hash in &read.module_hashes {
        if !sources.iter().any(|(_, source)| source == hash) {
            return Err(LoadRefusal::ModuleMissing { hash: hash.clone() });
        }
    }
    for (file, source) in &sources {
        if !read.module_hashes.contains(source) {
            return Err(LoadRefusal::ModuleNotNamed {
                path: file.path.clone(),
            });
        }
    }
    check_app(&read.app, ceilings).map_err(LoadRefusal::Checks)?;
    Ok(Admitted {
        ir: read.app,
        spec_source: spec.text.clone(),
        module_sources: read.module_hashes.into_iter().collect(),
        parents: read.parents.into_iter().collect(),
        templates: read.templates,
    })
}

/// A spec file with its marked part written, what an authoring tool runs before it proposes a bundle.
pub fn generate_marked_part(text: &str) -> Result<String, Refusal> {
    write_generated(text)
}
