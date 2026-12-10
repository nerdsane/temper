//! The one lock of the tools admission and the checks run: each one's name, version and sha256 (S-VERIFY-07).
//! It is compiled in, so no flag, setting or variable can name another. What the search path resolves to
//! is compared with it before a run starts: a solver upgraded on a machine would change verdicts with
//! nothing noticing, so a different build stops the run, naming the tool.
//!
//! The `rustc` here is the toolchain's own and not rustup's proxy, which picks a toolchain by where it is
//! run from. Verdicts name their tools' hashes, so that they can be recomputed.
//!
//! One tool is built from this tree with admission: the seed program, `temper-seeds`, which runs a bundle on the
//! kernel's own simulator (S-VERIFY-10). No lock can hold its sha256 before both are built, so its row pins it by the
//! release's stamp instead: it must have been built from the same source tree as admission itself, and its verdict
//! names the sha256 read. When neither is stamped, both are development builds, and the verdict says so (Sesh,
//! decision 122: "go with your recommendation").

use core::fmt;

use temper_check::checker::hash::sha256;
use temper_io::{IoFailure, at_once, find_on_path, read_bytes};
use temper_ir::built_from::{StampIn, own_stamp, stamp_in};
use temper_ir::verdict_record::PinnedTool;

/// What a row built from this tree with admission says in place of a sha256: the release's stamp pins it.
pub const SAME_SOURCE: &str = "same-source-as-admission";
/// What it says in place of a version.
const SAME_SOURCE_VERSION: &str = "this-release";

/// Who runs a tool, and so which run compares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsedBy {
    Admission,
    /// The proof check's own re-check of what admission's solver wrote.
    Gate,
    /// Admission, as the file of this name beside the locked Verus: its driver and its solver, which it runs itself
    /// (Sesh, decision 120), so each is compared where it is, and not where a search path finds something of its name.
    BesideVerus(&'static str),
}

/// One row of the lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockedTool {
    pub name: &'static str,
    pub version: &'static str,
    pub sha256: &'static str,
    pub used_by: UsedBy,
}

/// One row of the lock, run as `used_by` says.
const fn row(name: &'static str, version: &'static str, sha256: &'static str, used_by: UsedBy) -> LockedTool {
    LockedTool {
        name,
        version,
        sha256,
        used_by,
    }
}

const fn admission(name: &'static str, version: &'static str, sha256: &'static str) -> LockedTool {
    row(name, version, sha256, UsedBy::Admission)
}

const fn beside_verus(
    name: &'static str,
    file: &'static str,
    version: &'static str,
    sha256: &'static str,
) -> LockedTool {
    row(name, version, sha256, UsedBy::BesideVerus(file))
}

/// A tool admission runs that is built from this tree with it, as `temper-<name>`, its path held in the field `name`.
const fn same_source(name: &'static str, version: &'static str, pin: &'static str) -> LockedTool {
    admission(name, version, pin)
}

const fn gate(name: &'static str, version: &'static str, sha256: &'static str) -> LockedTool {
    row(name, version, sha256, UsedBy::Gate)
}

/// The lock. A change to a row is a change to what verdicts can be recomputed with.
pub const LOCK: &[LockedTool] = &[
    admission(
        "cvc5",
        "1.4.2",
        "6aecddf466552b83bb5883756c7955e0c9d5ddcc6d7f45b48c2f6e06a741b102",
    ),
    admission(
        "z3",
        "4.15.4",
        "1bfaf5bbe81fd0b7800500ee08eef426aaabe18f8b9c4c4c32adffcd72f86cd5",
    ),
    admission(
        "verus",
        "0.2026.10.26",
        "1208c995c8e5244577693eba311d34bc2050c4acf984e10c4c7baf2003abff14",
    ),
    // Verus's driver and the solver it was built against, which admission runs as the launcher above would, with the two
    // settings the launcher gives them.
    beside_verus(
        "rust_verify",
        "rust_verify",
        "0.2026.10.26",
        "7dc66fc35b1ef434d7db3d17f4a7bc9fe1f40b896cbe18a1193820270fa462f6",
    ),
    beside_verus(
        "verus_z3",
        "z3",
        "4.16.0",
        "e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765",
    ),
    // What compiles a module for the engine a node runs it on (S-MODULE-03). Sesh, decision 118: "yes, PIN uh was a module
    // compiler to latest". It is the build `tools/module-compile/pinned.sh` makes of this tree, installed by this name, and
    // `checks/49-module-compile-pinned` holds this row to what that build of the tree comes to, so the row moves whenever the
    // tool, what it links or the toolchain does.
    admission(
        "module_compile",
        "0.1.0",
        "2a03ca52544e374056664f16fd7ef745c618b4844aea9c76645bc7455f8a60cd",
    ),
    admission(
        "rustc",
        "1.99.1",
        "b53b780f77f952062f8ca8a3b70aef2390b1e45ad91939be94afdc9543026853",
    ),
    same_source("seeds", "this-release", "same-source-as-admission"),
    gate(
        "ethos",
        "prints-no-version",
        "939147a0a40b6ba78dc32dfd2f8d9fe9686154057773c023984ebe0b0168e3d1",
    ),
    gate(
        "logos",
        "prints-no-version",
        "7ec49730cb513ceb72ddc907c42d1b71e50d3e6db92e1be0fe0a65f8b441a0f9",
    ),
    // What else builds a binary that ships (C-13): the toolchain's cargo and linker, and the C compiler that drives the
    // link, under its own name and not `cc`, which is a link to it.
    gate(
        "cargo",
        "1.99.1",
        "a670e02cfa39ac2e53f77a2d911ca1fc9e2c479b0603ec956625be1daf24e3af",
    ),
    gate(
        "rust-lld",
        "1.99.1",
        "9b6f51f983a8184f5d47d224e336cdb35171ad5b138981bc62a22e6d65e7b214",
    ),
    gate(
        "cc",
        "13.3.0",
        "1b99826121ae6682a634e5efe09bd3e3df58ce58e0b28f849114ab5b89139c26",
    ),
];

/// Why a run must not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolRefusal {
    NotOnPath {
        tool: &'static str,
    },
    Unreadable {
        tool: &'static str,
        failure: IoFailure,
    },
    OtherBuild {
        tool: &'static str,
        path: String,
        sha256: String,
    },
    NotLocked {
        tool: String,
    },
    /// A tool built with admission that was built from another source tree, or stamped where admission is not.
    OtherSource {
        tool: &'static str,
        path: String,
        sha256: String,
        said: String,
    },
}

impl fmt::Display for ToolRefusal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolRefusal::NotOnPath { tool } => write!(out, "the search path holds no {tool}"),
            ToolRefusal::Unreadable { tool, failure } => {
                write!(out, "{tool} can't be read: {} ({})", failure.doing, failure.kind)
            }
            ToolRefusal::OtherBuild { tool, path, sha256 } => {
                write!(
                    out,
                    "{tool} at {path} is another build than the lock pins: sha256 {sha256}"
                )
            }
            ToolRefusal::NotLocked { tool } => write!(out, "{tool} is not in the lock"),
            ToolRefusal::OtherSource {
                tool,
                path,
                sha256,
                said,
            } => write!(
                out,
                "{tool} at {path} was not built from the source tree admission was: {said}, sha256 {sha256}"
            ),
        }
    }
}

/// A tool that matched its row, and where it is, so that what was compared is what runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub row: LockedTool,
    pub path: String,
    /// The directory the search path found it in, or none for a tool a check was told the path of.
    pub directory: String,
    /// For a tool built with admission, what it was read to be: its version word and its sha256.
    pub read: Option<(String, String)>,
}

impl Resolved {
    /// How a verdict's basis names it.
    pub fn pinned(&self) -> PinnedTool {
        let (version, sha256) = match &self.read {
            Some((version, sha256)) => (version.clone(), sha256.clone()),
            None => (self.row.version.to_string(), self.row.sha256.to_string()),
        };
        PinnedTool {
            name: self.row.name.to_string(),
            version,
            sha256,
        }
    }
}

/// Is this row one built from this tree with admission?
pub fn is_same_source(row: &LockedTool) -> bool {
    row.sha256 == SAME_SOURCE && row.version == SAME_SOURCE_VERSION
}

/// The program a row names on the search path: its name, or for one built with admission, `temper-<name>`.
pub fn program_of(row: &LockedTool) -> String {
    if is_same_source(row) {
        format!("temper-{}", row.name)
    } else {
        row.name.to_string()
    }
}

fn compare(row: &LockedTool, path: String) -> Result<Resolved, ToolRefusal> {
    let tool = row.name;
    let bytes = read_bytes(&path).map_err(|failure| ToolRefusal::Unreadable { tool, failure })?;
    let sha256 = sha256(&bytes).hex();
    if is_same_source(row) {
        let version = match (stamp_in(&bytes), own_stamp()) {
            (StampIn::Stamped { content, .. }, StampIn::Stamped { content: own, .. }) if content == own => {
                format!("built-from-content-{content}")
            }
            (StampIn::Blank, StampIn::Blank) => "development-build".to_string(),
            (theirs, ours) => {
                let said = format!("it is {theirs:?} and admission is {ours:?}");
                return Err(ToolRefusal::OtherSource {
                    tool,
                    path,
                    sha256,
                    said,
                });
            }
        };
        return Ok(Resolved {
            row: *row,
            path,
            directory: String::new(),
            read: Some((version, sha256)),
        });
    }
    if sha256 != row.sha256 {
        return Err(ToolRefusal::OtherBuild { tool, path, sha256 });
    }
    Ok(Resolved {
        row: *row,
        path,
        directory: String::new(),
        read: None,
    })
}

/// Compares each of admission's tools with what the search path resolves to, and what admission runs beside Verus with
/// what is there, hashing every tool in parallel while reporting the first refusal in `LOCK` order.
pub fn compare_with_path() -> Result<Vec<Resolved>, ToolRefusal> {
    let mut located: Vec<(&LockedTool, Option<(String, String)>)> = LOCK
        .iter()
        .filter(|row| row.used_by == UsedBy::Admission)
        .map(|row| (row, find_on_path(&program_of(row))))
        .collect();
    let verus = located
        .iter()
        .find(|(row, _)| row.name == "verus")
        .and_then(|(_, found)| found.as_ref().map(|(directory, _)| directory.clone()));
    for row in LOCK {
        if let UsedBy::BesideVerus(file) = row.used_by {
            let found = verus
                .as_ref()
                .map(|beside| (beside.clone(), format!("{beside}/{file}")));
            located.push((row, found));
        }
    }
    let checked = at_once(&located, |(row, found)| {
        let (directory, path) = found.as_ref().ok_or(ToolRefusal::NotOnPath { tool: row.name })?;
        let mut resolved = compare(row, path.clone())?;
        resolved.directory = directory.clone();
        Ok(resolved)
    });
    checked.into_iter().collect()
}

/// Compares one tool a check was told the path of.
pub fn compare_at(tool: &str, path: &str) -> Result<Resolved, ToolRefusal> {
    let row = LOCK.iter().find(|row| row.name == tool);
    let row = row.ok_or_else(|| ToolRefusal::NotLocked { tool: tool.to_string() })?;
    compare(row, path.to_string())
}
