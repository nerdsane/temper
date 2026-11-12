use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
pub use temper_quint::TemplateUse;
use temper_quint::{Refusal, read_spec, write_generated};

use crate::checker::hash::sha256;
use crate::loader_checks::{Ceilings, LoaderRefusal, check_app};

const QUINT_SKIN: &str = ".qnt";
const MODULE_SOURCE: &str = ".rs";
pub const PARENT: &str = "parent";
pub const REPLACED: &str = "parent/";

pub fn is_the_parent(path: &str) -> bool {
    path == PARENT
}

pub fn of_the_replaced(path: &str) -> Option<&str> {
    path.strip_prefix(REPLACED)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub path: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadRefusal {
    NoSpec,
    SecondSpec { path: String },
    NotOfABundle { path: String },
    ModuleNotNamed { path: String },
    ModuleMissing { hash: Vec<u8> },
    Spec(Refusal),
    Checks(LoaderRefusal),
}

impl LoadRefusal {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub ir: App,
    pub spec_source: String,
    pub module_sources: BTreeSet<Vec<u8>>,
    pub parents: BTreeSet<Vec<u8>>,
    pub templates: Vec<TemplateUse>,
}

pub fn load(files: &[BundleFile], ceilings: &Ceilings) -> Result<Admitted, LoadRefusal> {
    let mut spec: Option<&BundleFile> = None;
    let mut sources: Vec<(&BundleFile, Vec<u8>)> = Vec::new();
    for file in files {
        if file.text == temper_quint::library::TEXT {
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

pub fn generate_marked_part(text: &str) -> Result<String, Refusal> {
    write_generated(text)
}
