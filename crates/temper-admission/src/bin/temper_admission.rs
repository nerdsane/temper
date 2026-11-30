//! `temper-admission --bundle <file> --store <directory> [--stand-in-passes <file>]`: the install checks as one program
//! (C-15).
//!
//! It has these two inputs and no modes (S-VERIFY-07), but for one an operator's own machine may add: a file outside every
//! repo listing the sources the stand-in reviewer passes besides temper-v2's own samples, by their hashes, so that modules
//! ported from v1's apps can be admitted there, each verdict naming its reviewer "stand-in reviewer, not a review" (Sesh,
//! decision 143, item 10). It has no default, and with none named the stand-in passes only the samples. Before anything
//! else it compares its tools with the
//! lock and its proof checker with this release's key, and a difference stops it, naming what differs.
//! Otherwise it journals its verdict and says what it was. Its exit code says whether the bundle was admitted,
//! and its last line says the rest: `admission: admitted`, `admission: refused` or `admission: will not run`. Told
//! anything else, it says first what it was built from (C-13), which is the one way to ask a program with no modes.

use temper_admission::gate::{bundle_hash, verdict_under_the_stand_in};
use temper_admission::modules::{ModuleBuilder, ModuleToolPaths};
use temper_admission::review::StandInReviewer;
use temper_admission::solvers::Tools;
use temper_admission::store::journal;
use temper_admission::tool_lock::compare_with_path;
use temper_admission::vacuity::SeedTools;
use temper_check::checker::table::this_checker;
use temper_check::gate::ModuleTools;
use temper_io::telemetry::{self, Span};
use temper_io::{ExitCode, arguments, read_bytes, say};
use temper_ir::built_from;
use temper_ir::verdict_record::{PROOF_CHECKER_TABLE, THIS_RELEASE};

/// Why a run gave no verdict.
enum WillNotRun {
    Usage,
    Tool(temper_admission::tool_lock::ToolRefusal),
    OtherChecker,
    Bundle(temper_io::IoFailure),
    /// The stand-in's list could not be read, or a line of it is no source's hash.
    StandInList,
    Store(temper_admission::store::JournalFailure),
}

/// What a run is given. There is nothing else it can be told.
struct Inputs<'a> {
    bundle: &'a str,
    store: &'a str,
    stand_in_passes: Option<&'a str>,
}

fn inputs(args: &[String]) -> Result<Inputs<'_>, WillNotRun> {
    match args {
        [first, bundle, second, store] if first == "--bundle" && second == "--store" => Ok(Inputs {
            bundle,
            store,
            stand_in_passes: None,
        }),
        [first, bundle, second, store, third, list]
            if first == "--bundle" && second == "--store" && third == "--stand-in-passes" =>
        {
            Ok(Inputs {
                bundle,
                store,
                stand_in_passes: Some(list),
            })
        }
        _ => Err(WillNotRun::Usage),
    }
}

/// Whether this binary's checker is the one this release's key names.
fn is_this_releases_checker() -> bool {
    let checker = this_checker();
    checker.version == format!("small-checker-{}", THIS_RELEASE.proof_checker)
        && checker.table.hex() == PROOF_CHECKER_TABLE
}

fn run(args: &[String], span: &mut Span) -> Result<bool, WillNotRun> {
    let inputs = inputs(args)?;
    let lock = telemetry::begin("admission.tool_lock");
    let tools = compare_with_path().map_err(WillNotRun::Tool)?;
    drop(lock);
    if !is_this_releases_checker() {
        return Err(WillNotRun::OtherChecker);
    }
    let bundle = read_bytes(inputs.bundle).map_err(WillNotRun::Bundle)?;
    let hash = bundle_hash(&bundle);
    telemetry::note(span, "temper.bundle", &hash);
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
    // A tool and the directory the search path found it in, which is where what runs beside it is.
    let found_in = |name: &str| {
        let found = tools.iter().find(|tool| tool.row.name == name);
        found
            .map(|tool| (tool.path.clone(), tool.directory.clone()))
            .unwrap_or_default()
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
    let ((verus, verus_directory), (rustc, rustc_directory)) = (found_in("verus"), found_in("rustc"));
    let mut tools_for_modules = ModuleToolPaths::beside(
        (&verus, &verus_directory),
        (&rustc, &rustc_directory),
        &path_of("module_compile"),
    );
    tools_for_modules.rust_verify = path_of("rust_verify");
    tools_for_modules.verus_z3 = path_of("verus_z3");
    let mut module_tools = ModuleBuilder {
        tools: tools_for_modules,
        store: inputs.store.to_string(),
        artefacts: format!("{}/{}", inputs.store, hash),
        given: Default::default(),
    };
    let seeds = SeedTools {
        seeds: path_of("seeds"),
    };
    let modules: &mut dyn ModuleTools = &mut module_tools;
    let judges = (modules, reviewer, Some(&seeds));
    let record = verdict_under_the_stand_in(&bundle, (pinned, &solvers), judges);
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

/// The run, and then its spans to the collector the environment names, if one: one trace a run, rooted at this span.
fn main() -> ExitCode {
    let mut span = telemetry::begin("admission");
    let code = said_and_exit(run(&arguments(), &mut span), &mut span);
    drop(span);
    telemetry::send("temper-admission");
    code
}

fn said_and_exit(ran: Result<bool, WillNotRun>, span: &mut Span) -> ExitCode {
    let outcome = match &ran {
        Ok(true) => "admitted",
        Ok(false) => "refused",
        Err(_) => "will not run",
    };
    telemetry::note(span, "temper.outcome", outcome);
    match ran {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            telemetry::failed(span);
            match why {
                WillNotRun::Usage => {
                    say(&format!("admission: {}", built_from::said()));
                    say(
                        "admission: will not run: usage: temper-admission --bundle <file> --store <directory> \
                         [--stand-in-passes <file>]",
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
                WillNotRun::StandInList => {
                    say("admission: will not run: the stand-in's list is no file of sources' hashes, one sha256 a line")
                }
            }
            ExitCode::FAILURE
        }
    }
}
