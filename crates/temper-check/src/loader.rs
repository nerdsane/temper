use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

pub use temper_ir::bundle::BundleFile;
use temper_ir::kinds::App;
pub use temper_quint::TemplateUse;
use temper_quint::{Refusal, read_spec, write_generated};

use crate::checker::hash::sha256;
use crate::loader_checks::{Ceilings, LoaderRefusal, check_app};

const QUINT_SKIN: &str = ".qnt";
// Deployed IR 19 bundles can include the original library as a second Quint file.
const LEGACY_LIBRARY_LEN: usize = 30144;
const LEGACY_LIBRARY_SHA256: [u8; 32] = [
    0x6c, 0xb7, 0xee, 0x47, 0x2a, 0x3c, 0x66, 0x93, 0x8c, 0x36, 0x8c, 0x59, 0x78, 0xf4, 0x83, 0xbb, 0x17, 0xaa, 0x36,
    0x86, 0x70, 0x53, 0xf6, 0x01, 0x16, 0xbf, 0x7e, 0x11, 0x13, 0x19, 0x5d, 0x12,
];
const MODULE_SOURCE: &str = ".rs";
/// Where a bundle brings each guest kit a module source names, at the sha256 of its bytes; the module step checks that
/// hash where a source names it ([`with_kits`]), and admission holds no kit of its own.
pub const KITS: &str = "kits/";
/// Each line a module source starts with that names a kit, by the sha256 of its bytes in lower-case hex.
const NAMES_A_KIT: &str = "// temper-guest-kit-sha256: ";
pub const NO_KIT: &str = "a guest kit its source names is not in the bundle at kits/ under the sha256 of its bytes";
pub const PARENT: &str = "parent";
pub use temper_ir::bundle::{REPLACED, of_the_replaced};

pub fn is_the_parent(path: &str) -> bool {
    path == PARENT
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
        if file.text == temper_quint::library::TEXT
            || (file.text.len() == LEGACY_LIBRARY_LEN && sha256(file.text.as_bytes()).0 == LEGACY_LIBRARY_SHA256)
        {
            continue;
        }
        if file.path.starts_with(KITS) {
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

/// A module's source with the kits its first lines name pasted before the rest, each read from the bundle at
/// `kits/<hash>` and only where its bytes hash to that, which is what Verus proves and rustc builds; a source that names
/// none is itself.
pub fn with_kits(source: &str, files: &[BundleFile]) -> Result<String, &'static str> {
    let (mut rest, mut pasted) = (source, String::new());
    while let Some(named) = rest.strip_prefix(NAMES_A_KIT) {
        let (digest, body) = named.split_once('\n').ok_or(NO_KIT)?;
        let held = files
            .iter()
            .find(|file| file.path.strip_prefix(KITS) == Some(digest) && sha256(file.text.as_bytes()).hex() == digest);
        pasted.push_str(&held.ok_or(NO_KIT)?.text);
        pasted.push('\n');
        rest = body;
    }
    pasted.push_str(rest);
    Ok(pasted)
}

pub fn generate_marked_part(text: &str) -> Result<String, Refusal> {
    write_generated(text)
}
