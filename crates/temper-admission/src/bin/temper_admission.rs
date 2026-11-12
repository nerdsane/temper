//! `temper-admission --bundle <file> --store <directory> [--parent <hash>] [--stand-in-passes <file>]`: the install gate
//! as its own program (C-15).
//!
//! It has these two inputs and no modes (S-VERIFY-07), but for the version a proposal replaces and one input an
//! operator's own machine may add. `--parent` names the bundle the app's pointer names, the version this one would
//! replace, whose verdict this program wrote in the same store: the evolution check compares the two (S-EVOLVE-02), and
//! the verdict names the version it compared with, so it admits nothing over any other. With none, the bundle is judged
//! as a first version. The other is a file outside every repo listing the sources the stand-in reviewer passes besides
//! temper-v2's own samples, by their hashes, so that modules ported from real apps can be admitted there, each verdict
//! naming its reviewer "stand-in reviewer, not a review" (Sesh, decision 143, item 10). It has no default, and with none
//! named the stand-in passes only the samples. Before anything else it compares its tools with the
//! lock and its proof checker with this release's key, and a difference stops it, naming what differs.
//! Otherwise it journals its verdict and says what it was. Its exit code says whether the bundle was admitted,
//! and its last line says the rest: `admission: admitted`, `admission: refused` or `admission: will not run`. Told
//! anything else, it says first what it was built from (C-13), which is the one way to ask a program with no modes.

use temper_admission::gate::{bundle_hash, verdict_over_under_the_stand_in};
use temper_admission::modules::{ModuleBuilder, ModuleToolPaths};
use temper_admission::review::StandInReviewer;
use temper_admission::solvers::Tools;
use temper_admission::store::journal;
use temper_admission::tool_lock::compare_with_path;
use temper_admission::vacuity::SeedTools;
use temper_check::checker::table::this_checker;
use temper_check::gate::{ModuleTools, Replaced};
use temper_io::{ExitCode, arguments, read_bytes, say};
use temper_ir::built_from;
use temper_ir::hash::Hash;
use temper_ir::verdict_record::{PROOF_CHECKER_TABLE, THIS_RELEASE, VerdictKey, VerdictRecord};

/// Why a run gave no verdict.
enum WillNotRun {
    Usage,
    Tool(temper_admission::tool_lock::ToolRefusal),
    OtherChecker,
    Bundle(temper_io::IoFailure),
    /// The stand-in's list could not be read, or a line of it is no source's hash.
    StandInList,
    /// The version it would replace has no verdict here that lets it be served, on this release, and why.
    Parent(String),
    Store(temper_admission::store::JournalFailure),
}

/// What a run is given. There is nothing else it can be told.
struct Inputs<'a> {
    bundle: &'a str,
    store: &'a str,
    parent: Option<&'a str>,
    stand_in_passes: Option<&'a str>,
}

/// `--bundle <file> --store <directory>`, then `--parent <hash>` if it is a version over one, then `--stand-in-passes
/// <file>` if an operator's machine names one, in that order, and nothing else.
fn inputs(args: &[String]) -> Result<Inputs<'_>, WillNotRun> {
    let [first, bundle, second, store, rest @ ..] = args else {
        return Err(WillNotRun::Usage);
    };
    if first != "--bundle" || second != "--store" {
        return Err(WillNotRun::Usage);
    }
    let (parent, rest) = match rest {
        [flag, hash, rest @ ..] if flag == "--parent" => (Some(hash.as_str()), rest),
        _ => (None, rest),
    };
    let stand_in_passes = match rest {
        [] => None,
        [flag, list] if flag == "--stand-in-passes" => Some(list.as_str()),
        _ => return Err(WillNotRun::Usage),
    };
    Ok(Inputs {
        bundle,
        store,
        parent,
        stand_in_passes,
    })
}

/// Where this program wrote its verdict on the version this would replace, in this store under this release's key: the
/// verdict a node of this release serves it under. Only a hash names one, so nothing else names a path here.
fn parent_verdict(store: &str, parent: &str) -> Result<(String, VerdictKey), WillNotRun> {
    let named = Hash::of_hex(parent).filter(|hash| hash.hex() == parent);
    let Some(hash) = named else {
        return Err(WillNotRun::Parent(format!("{parent} is no bundle's hash")));
    };
    let key = VerdictKey {
        bundle: hash.hex(),
        versions: THIS_RELEASE,
    };
    Ok((format!("{store}/{}/{}", key.bundle, key.file_name()), key))
}

/// The version this would replace, as the verdict read from this path holds it.
fn replaced(read: Vec<u8>, path: &str, key: &VerdictKey) -> Result<Replaced, WillNotRun> {
    let text = String::from_utf8(read).map_err(|_| WillNotRun::Parent(format!("its verdict at {path} is not text")))?;
    let record = VerdictRecord::read(&text)
        .filter(|record| record.key == *key)
        .ok_or_else(|| WillNotRun::Parent(format!("{path} holds no verdict on it")))?;
    Replaced::of_verdict(&record).map_err(WillNotRun::Parent)
}

/// Whether this binary's checker is the one this release's key names.
fn is_this_releases_checker() -> bool {
    let checker = this_checker();
    checker.version == format!("small-checker-{}", THIS_RELEASE.proof_checker)
        && checker.table.hex() == PROOF_CHECKER_TABLE
}

fn run(args: &[String]) -> Result<bool, WillNotRun> {
    let inputs = inputs(args)?;
    let tools = compare_with_path().map_err(WillNotRun::Tool)?;
    if !is_this_releases_checker() {
        return Err(WillNotRun::OtherChecker);
    }
    let bundle = read_bytes(inputs.bundle).map_err(WillNotRun::Bundle)?;
    let parent = match inputs.parent {
        None => None,
        Some(parent) => {
            let (path, key) = parent_verdict(inputs.store, parent)?;
            let read = read_bytes(&path).map_err(|failure| {
                WillNotRun::Parent(format!("its verdict at {path}: {} ({})", failure.doing, failure.kind))
            })?;
            Some(replaced(read, &path, &key)?)
        }
    };
    let reviewer = match inputs.stand_in_passes {
        None => StandInReviewer::default(),
        Some(list) => {
            let text = read_bytes(list).map_err(|_| WillNotRun::StandInList)?;
            let text = String::from_utf8(text).map_err(|_| WillNotRun::StandInList)?;
            StandInReviewer::also_passing(&text).map_err(|_| WillNotRun::StandInList)?
        }
    };
    let pinned = tools.iter().map(|tool| tool.pinned()).collect();
    let path_of = |name: &str| {
        let found = tools.iter().find(|tool| tool.row.name == name);
        found.map(|tool| tool.path.clone()).unwrap_or_default()
    };
    let solvers = Tools {
        cvc5: path_of("cvc5"),
        z3: path_of("z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    // Each tool where the lock found it, so what runs is what was compared: Verus's driver and solver beside it, and the
    // compiler whose artefacts go beside the verdict that names them (Sesh, decisions 118 and 120).
    let mut tools_for_modules =
        ModuleToolPaths::beside(&path_of("verus"), &path_of("rustc"), &path_of("module_compile"));
    tools_for_modules.rust_verify = path_of("rust_verify");
    tools_for_modules.verus_z3 = path_of("verus_z3");
    let mut module_tools = ModuleBuilder {
        tools: tools_for_modules,
        store: inputs.store.to_string(),
        artefacts: format!("{}/{}", inputs.store, bundle_hash(&bundle)),
    };
    let seeds = SeedTools {
        seeds: path_of("seeds"),
    };
    let modules: &mut dyn ModuleTools = &mut module_tools;
    let judges = (modules, reviewer, Some(&seeds));
    let over = parent.as_ref().map(Replaced::parent);
    let record = verdict_over_under_the_stand_in(&bundle, over.as_ref(), (pinned, &solvers), judges);
    let path = journal(inputs.store, &record).map_err(WillNotRun::Store)?;
    match &record.refused_at {
        Some(step) => say(&format!("admission: refused {}: {step}: {path}", record.key.bundle)),
        None if !record.is_admitting() => {
            let rules = record.rejected_rules().join(" ");
            say(&format!(
                "admission: refused {}: rejected {rules}: {path}",
                record.key.bundle
            ));
        }
        None => say(&format!("admission: admitted {}: {path}", record.key.bundle)),
    }
    Ok(record.is_admitting())
}

fn main() -> ExitCode {
    match run(&arguments()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            match why {
                WillNotRun::Usage => {
                    say(&format!("admission: {}", built_from::said()));
                    say(
                        "admission: will not run: usage: temper-admission --bundle <file> --store <directory> \
                         [--parent <hash>] [--stand-in-passes <file>]",
                    )
                }
                WillNotRun::Tool(refusal) => say(&format!("admission: will not run: {refusal}")),
                WillNotRun::OtherChecker => {
                    say("admission: will not run: the proof checker is not the one this release's key names")
                }
                WillNotRun::Bundle(failure) => {
                    say(&format!(
                        "admission: will not run: the bundle: {} ({})",
                        failure.doing, failure.kind
                    ));
                }
                WillNotRun::Store(failure) => say(&format!("admission: will not run: the store: {failure:?}")),
                WillNotRun::Parent(why) => say(&format!("admission: will not run: the version it replaces: {why}")),
                WillNotRun::StandInList => {
                    say("admission: will not run: the stand-in's list is no file of sources' hashes, one sha256 a line")
                }
            }
            ExitCode::FAILURE
        }
    }
}
