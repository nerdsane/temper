//! `temper-admission --bundle <file> --store <directory> [--stand-in-passes <file>]`: the install checks as one program
//! (C-15).
//!
//! It has these two inputs and no modes (S-VERIFY-07), but for one an operator's own machine may add: a file outside every
//! repo listing the sources the stand-in reviewer passes besides temper-v2's own samples, by their hashes, so that modules
//! ported from v1's apps can be admitted there, each verdict naming its reviewer "stand-in reviewer, not a review" (decision
//! 143, item 10). It has no default, and with none named the stand-in passes only the samples. Before anything
//! else it compares its tools with the
//! lock and its proof checker with this release's key, and a difference stops it, naming what differs.
//! Otherwise it journals its verdict and says what it was. Its exit code says whether the bundle was admitted,
//! and its last line says the rest: `admission: admitted`, `admission: refused` or `admission: will not run`. Told
//! anything else, it says first what it was built from (C-13), which is the one way to ask a program with no modes.

use temper_admission::gate::{bundle_hash, verdict_under_the_stand_in_parsed};
use temper_admission::modules::{Kept, KeptModuleBuilder, ModuleBuilder, ModuleToolPaths};
use temper_admission::review::StandInReviewer;
use temper_admission::solvers::Tools;
use temper_admission::store::{artefact_whole, journal, journaled, source_whole, store_source};
use temper_admission::tool_lock::{Resolved, ToolRefusal, compare_with_path};
use temper_check::checker::table::this_checker;
use temper_check::gate::{ModuleTools, ParsedBundle, Reviewer, parse_bundle};
use temper_io::telemetry::{self, Span};
use temper_io::{ExitCode, arguments, at_once, read_bytes, say};
use temper_ir::built_from;
use temper_ir::verdict_record::{PROOF_CHECKER_TABLE, PinnedTool, THIS_RELEASE, VerdictKey, VerdictRecord};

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

/// Whether judging again would write this journaled verdict. A verdict is the bundle's and the pinned tools' alone
/// (S-VERIFY-07), so it must admit, on these tools, with every step run and no log position read, a position being
/// stored state a later run may find moved. Each review answer it holds must be this run's reviewer's, which gives the
/// same source the same answer: the stand-in handed another list, or none, may not (S-VERIFY-08). And every module
/// artefact it names must be in the store, whole, since a node loads what it names from there.
fn would_write_again(record: &VerdictRecord, store: &str, pinned: &[PinnedTool], reviewer: &str) -> bool {
    let basis = &record.basis;
    let artefacts_whole = record.modules.iter().all(|line| {
        let Some((_, hash)) = line.split_once(' ') else {
            return false;
        };
        artefact_whole(store, &record.key.bundle, hash)
    });
    record.is_admitting()
        && basis.pinned_tools == pinned
        && basis.steps_not_run.is_empty()
        && record.log_positions.is_empty()
        && record.review.answers.iter().all(|answer| answer.reviewer == reviewer)
        && artefacts_whole
}

/// Whether this binary's checker is the one this release's key names.
fn is_this_releases_checker() -> bool {
    let checker = this_checker();
    checker.version == format!("small-checker-{}", THIS_RELEASE.proof_checker)
        && checker.table.hex() == PROOF_CHECKER_TABLE
}

struct PreparedBundle {
    hash: String,
    prior: Option<(VerdictRecord, String)>,
    parsed: Option<ParsedBundle>,
}

enum HeadResult {
    Tools(Result<Vec<Resolved>, ToolRefusal>),
    Bundle(Option<Box<PreparedBundle>>),
}

fn run(args: &[String], span: &mut Span) -> Result<bool, WillNotRun> {
    let inputs = inputs(args)?;
    // Read the bundle bytes before checking tools so pure in-process parsing can overlap with SHA-256 tool locking,
    // while preserving exact error precedence (Tool -> OtherChecker -> Bundle -> StandInList) and keeping both
    // `read_bytes` calls directly in `run`.
    let bundle_read = read_bytes(inputs.bundle);
    let head = at_once(&[0u8, 1u8], |&which| {
        if which == 0 {
            let _lock = telemetry::begin("admission.tool_lock");
            HeadResult::Tools(compare_with_path())
        } else {
            let Ok(bundle) = &bundle_read else {
                return HeadResult::Bundle(None);
            };
            let hash = bundle_hash(bundle);
            let key = VerdictKey {
                bundle: hash.clone(),
                versions: THIS_RELEASE,
            };
            let prior = journaled(inputs.store, &key);
            let parsed = prior.is_none().then(|| {
                let _parse = telemetry::begin("admission.parse");
                parse_bundle(bundle)
            });
            HeadResult::Bundle(Some(Box::new(PreparedBundle { hash, prior, parsed })))
        }
    });
    let mut tools = None;
    let mut prepared_bundle = None;
    for item in head {
        match item {
            HeadResult::Tools(found) => tools = Some(found),
            HeadResult::Bundle(found) => prepared_bundle = found,
        }
    }
    let tools = tools.unwrap_or_else(compare_with_path).map_err(WillNotRun::Tool)?;
    if !is_this_releases_checker() {
        return Err(WillNotRun::OtherChecker);
    }
    let bundle = bundle_read.map_err(WillNotRun::Bundle)?;
    let PreparedBundle { hash, prior, parsed } = match prepared_bundle {
        Some(prepared) => *prepared,
        None => PreparedBundle {
            hash: bundle_hash(&bundle),
            prior: None,
            parsed: None,
        },
    };
    telemetry::note(span, "temper.bundle", &hash);
    let reviewer = match inputs.stand_in_passes {
        None => StandInReviewer::default(),
        Some(list) => {
            let text = read_bytes(list).map_err(|_| WillNotRun::StandInList)?;
            let text = String::from_utf8(text).map_err(|_| WillNotRun::StandInList)?;
            StandInReviewer::also_passing(&text).map_err(|_| WillNotRun::StandInList)?
        }
    };
    let pinned: Vec<_> = tools.iter().map(|tool| tool.pinned()).collect();
    // An admitting verdict already journaled under this key that judging again would write is said again instead. A
    // refusal is judged again, so a tool that failed once is asked again.
    let key = VerdictKey {
        bundle: hash.clone(),
        versions: THIS_RELEASE,
    };
    if let Some((record, path)) = prior
        && would_write_again(&record, inputs.store, &pinned, &reviewer.version())
    {
        if !source_whole(inputs.store, &key.bundle) {
            store_source(inputs.store, &key.bundle, &bundle).map_err(WillNotRun::Store)?;
        }
        telemetry::note(span, "temper.verdict", "journaled before");
        say(&format!("admission: admitted {}: {path}", key.bundle));
        return Ok(true);
    }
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
    // compiler whose artefacts go beside the verdict that names them (decisions 118 and 120).
    let ((verus, verus_directory), (rustc, rustc_directory)) = (found_in("verus"), found_in("rustc"));
    let mut tools_for_modules = ModuleToolPaths::beside(
        (&verus, &verus_directory),
        (&rustc, &rustc_directory),
        &path_of("module_compile"),
    );
    tools_for_modules.rust_verify = path_of("rust_verify");
    tools_for_modules.verus_z3 = path_of("verus_z3");
    // What Verus and rustc said of the same files before answers for them, under keys made of every pinned tool,
    // admission's build stamp, and its fixed Verus and rustc arguments.
    let kept = Some(Kept::for_tools(&pinned));
    let mut module_tools = KeptModuleBuilder {
        builder: ModuleBuilder {
            tools: tools_for_modules,
            store: inputs.store.to_string(),
            artefacts: format!("{}/{}", inputs.store, hash),
            given: Default::default(),
        },
        kept,
        ready: Default::default(),
        pending: Default::default(),
        built: Default::default(),
        compiled: Default::default(),
        vacuity: None,
        solvers: Some(solvers.clone()),
    };
    let modules: &mut dyn ModuleTools = &mut module_tools;
    let judges = (modules, reviewer);
    // The proofs earlier admissions under this store found, each checked again before it counts (S-VERIFY-03).
    let proofs = format!("{}/proofs", inputs.store);
    let record = verdict_under_the_stand_in_parsed(&bundle, parsed, (pinned, &solvers), judges, Some(&proofs));
    if record.is_admitting() {
        store_source(inputs.store, &record.key.bundle, &bundle).map_err(WillNotRun::Store)?;
    }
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
