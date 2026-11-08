//! The one loader (S-IR-01): the one function that calls a skin, which runs only in admission and the gate.
//!
//! A bundle is one spec in one accepted skin plus exactly the Rust module sources it names by hash, and nothing
//! else: a second spec, a rules file or any other authored file is refused, a named module that is missing is
//! refused, and a module the spec does not name is refused (S-IR-01). The kernel computes the bundle's hash here
//! (S-EVOLVE-08), and serve holds the bytes that hash names and reads them with the IR crate's one decoder.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::bundle::{BundleContent, BundleHash};
use temper_ir::errors::LimitReached;
use temper_ir::hash::sha256;
use temper_quint::{Refusal, TemplateUse, read_spec, write_generated};

use crate::loader_checks::{Ceilings, LoaderRefusal, check_app};

/// What an accepted skin's spec file is called.
const QUINT_SKIN: &str = ".qnt";
/// What a module source is called.
const MODULE_SOURCE: &str = ".rs";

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
    /// What a value too deep to encode reached.
    Limit(LimitReached),
}

/// A bundle the loader took: what its hash names, the hash, and what the sheet shows of its templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub content: BundleContent,
    pub hash: BundleHash,
    pub templates: Vec<TemplateUse>,
}

/// Reads a bundle's files into the one IR through the one skin, checks it, and computes its hash.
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
    let content = BundleContent {
        ir: read.app,
        spec_source: spec.text.clone(),
        module_sources: read.module_hashes.into_iter().collect(),
        parents: read.parents.into_iter().collect(),
    };
    let hash = content.hash().map_err(LoadRefusal::Limit)?;
    Ok(Admitted {
        content,
        hash,
        templates: read.templates,
    })
}

/// A spec file with its marked part written, what an authoring tool runs before it proposes a bundle.
pub fn generate_marked_part(text: &str) -> Result<String, Refusal> {
    write_generated(text)
}
