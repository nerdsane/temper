//! The real journal and the real load decision on fixture verdicts (C-15), and what a tool run for admission
//! is given (S-VERIFY-07). Today's admission refuses every bundle at its first step, so these records are
//! made here, and then go through the only code that writes one and the only code that decides on one. The
//! serving binary has no crate yet, so this reads the store as it will, through the I/O crate.
//! Prints each finding on a line and exits 1 if there is one.

use std::env;
use std::fs;
use std::path::Path;
use std::process::exit;

use temper_admission::store::{journal, record_text};
use temper_admission::tool_lock::{LOCK, UsedBy, compare_at};
use temper_check::checker::table::this_checker;
use temper_io::{files_in, read_text, run_with_input};
use temper_ir::verdict_record::{
    Basis, PROOF_CHECKER_TABLE, PinnedTool, RuleOutcome, RuleVerdict, THIS_RELEASE, VerdictKey, VerdictRecord, Versions,
};
use temper_kernel::admitted::{Load, Standing, decide_load, verdicts_among};

const BUNDLE: &str = "ab01";
const OTHER: &str = "cd02";

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut findings = Vec::new();
    match args.as_slice() {
        [_, mode, built] if mode == "no-modes" => no_modes(Path::new(built), &mut findings),
        [_, mode, built] if mode == "out-of-serve" => out_of_serve(Path::new(built), &mut findings),
        [_, mode, store, bundle] if mode == "would-load" => {
            let read = read_store(store, bundle).unwrap_or_default();
            exit(i32::from(decide_load(bundle, &THIS_RELEASE, &read) == Load::Refused));
        }
        _ => {
            eprintln!("usage: fixtures no-modes <built> | out-of-serve <built> | would-load <store> <bundle>");
            exit(2);
        }
    }
    for finding in &findings {
        println!("{finding}");
    }
    exit(if findings.is_empty() { 0 } else { 1 });
}

/// What a serving node reads of the store for one bundle. A store with nothing for it holds none.
fn read_store(store: &str, bundle: &str) -> Result<Vec<VerdictRecord>, String> {
    let files = match files_in(&format!("{store}/{bundle}")) {
        Ok(files) => files,
        Err(failure) if failure.is_not_found() => Vec::new(),
        Err(failure) => return Err(format!("{failure:?}")),
    };
    let mut read = Vec::new();
    for path in files {
        let text = read_text(&path).map_err(|failure| format!("{failure:?}"))?;
        let name = path.rsplit('/').next().unwrap_or_default().to_string();
        read.push((name, text));
    }
    Ok(verdicts_among(bundle, &read))
}

fn no_modes(built: &Path, findings: &mut Vec<String>) {
    // A tool run for admission sees no environment. This process has one.
    // SAFETY: this program has one thread.
    unsafe { env::set_var("TEMPER_LIVENESS_ENFORCE", "0") };
    match run_with_input("/usr/bin/env", &[], "") {
        Ok(finished) if finished.output.trim().is_empty() => {}
        Ok(finished) => findings.push(format!("a tool run for admission sees an environment: {:?}", finished.output)),
        Err(failure) => {
            eprintln!("could not run env: {failure:?}");
            exit(2);
        }
    }

    // The lock pins the solver set for admission, and a build it does not pin is refused by name.
    for tool in ["cvc5", "z3"] {
        if !LOCK.iter().any(|row| row.name == tool && row.used_by == UsedBy::Admission) {
            findings.push(format!("the lock does not pin {tool} for admission"));
        }
    }
    let imposter = built.join("imposter");
    if fs::write(&imposter, "not cvc5\n").is_err() {
        eprintln!("could not write {}", imposter.display());
        exit(2);
    }
    match compare_at("cvc5", &imposter.to_string_lossy()) {
        Err(refusal) if refusal.to_string().contains("cvc5") => {}
        other => findings.push(format!("another build of cvc5 was not refused by name: {other:?}")),
    }

    checker_is_the_releases(findings);
}

/// The key serve reads is the key of the checker admission runs.
fn checker_is_the_releases(findings: &mut Vec<String>) {
    let checker = this_checker();
    let version = format!("small-checker-{}", THIS_RELEASE.proof_checker);
    if checker.version != version || checker.table.hex() != PROOF_CHECKER_TABLE {
        findings.push(format!(
            "this release's key names {version} with table {PROOF_CHECKER_TABLE}, and the checker is {} with table {}: move both together in temper_ir::verdict_record",
            checker.version,
            checker.table.hex()
        ));
    }
}

fn versions(kernel: u64, verifier: u64, proof_checker: u64, reviewer: u64, budget_version: u64) -> Versions {
    Versions {
        kernel,
        verifier,
        proof_checker,
        reviewer,
        budget_version,
    }
}

fn basis() -> Basis {
    Basis {
        pinned_tools: vec![
            PinnedTool {
                name: "cvc5".to_string(),
                version: "1.4.2".to_string(),
                sha256: "aa".to_string(),
            },
            PinnedTool {
                name: "z3".to_string(),
                version: "4.15.4".to_string(),
                sha256: "bb".to_string(),
            },
        ],
        trusted_base: vec!["rustc".to_string()],
        not_yet_proven: vec!["the step function".to_string()],
        kernel_facts: vec!["a due timer fires".to_string()],
        bounds: vec!["explored to depth 4".to_string()],
        steps_not_run: vec!["module review".to_string()],
    }
}

fn record(bundle: &str, versions: Versions, rules: &[(&str, RuleOutcome)]) -> VerdictRecord {
    VerdictRecord {
        key: VerdictKey {
            bundle: bundle.to_string(),
            versions,
        },
        refused_at: None,
        rules: rules
            .iter()
            .map(|(rule, outcome)| RuleVerdict {
                rule: rule.to_string(),
                outcome: *outcome,
            })
            .collect(),
        basis: basis(),
    }
}

/// One store's worth of verdicts, and what serve at `own` must do with `BUNDLE`.
struct Case {
    name: &'static str,
    own: Versions,
    records: Vec<VerdictRecord>,
    expect: Expect,
}

#[derive(Debug, PartialEq)]
enum Expect {
    Refused,
    Under(Versions, Standing),
}

fn cases() -> Vec<Case> {
    use Expect::{Refused, Under};
    use RuleOutcome::{Proven, RejectedFalse, RejectedNotYetProven, RuntimeEnforced};
    use Standing::{OwnVersion, PreviousWhileReadmitting};
    let own = versions(3, 3, 3, 3, 3);
    let good: &[(&str, RuleOutcome)] = &[("balance_stays_positive", Proven), ("one_owner", RuntimeEnforced)];
    let rejects: &[(&str, RuleOutcome)] = &[("balance_stays_positive", RejectedNotYetProven), ("one_owner", Proven)];
    let earlier = versions(2, 3, 3, 3, 3);
    let earlier_still = versions(1, 3, 3, 3, 3);
    let case = |name, records, expect| Case {
        name,
        own,
        records,
        expect,
    };
    let at = |versions| record(BUNDLE, versions, good);
    vec![
        case("no verdict at all", vec![], Refused),
        case(
            "an admitting verdict for its own version",
            vec![at(own)],
            Under(own, OwnVersion),
        ),
        case(
            "a rejecting verdict for its own version, and nothing before it",
            vec![record(BUNDLE, own, rejects)],
            Refused,
        ),
        case(
            "a step refused it under its own version, and nothing before it",
            vec![VerdictRecord {
                refused_at: Some("module review".to_string()),
                ..at(own)
            }],
            Refused,
        ),
        case(
            "only a verdict from before this release, while re-admission runs",
            vec![at(earlier)],
            Under(earlier, PreviousWhileReadmitting),
        ),
        case(
            "the new verifier rejected a rule, and the previous verdict stands with that rule named",
            vec![at(earlier), record(BUNDLE, own, rejects)],
            Under(
                earlier,
                Standing::PreviousAfterRejection {
                    rejected_rules: vec!["balance_stays_positive".to_string()],
                },
            ),
        ),
        case(
            "the latest of two previous verdicts",
            vec![at(earlier_still), at(earlier)],
            Under(earlier, PreviousWhileReadmitting),
        ),
        case(
            "the previous verdict that admitted, past a later one that did not",
            vec![at(earlier_still), record(BUNDLE, earlier, rejects)],
            Under(earlier_still, PreviousWhileReadmitting),
        ),
        case(
            "only a rejecting verdict from before this release",
            vec![record(BUNDLE, earlier, &[("balance_stays_positive", RejectedFalse)])],
            Refused,
        ),
        case(
            "a verdict under an earlier reviewer still counts as its own version",
            vec![at(versions(3, 3, 3, 2, 3))],
            Under(versions(3, 3, 3, 2, 3), OwnVersion),
        ),
        case(
            "of two reviewers' verdicts, the later",
            vec![at(versions(3, 3, 3, 2, 3)), at(own)],
            Under(own, OwnVersion),
        ),
        case(
            "a verdict under a later reviewer than this serve's",
            vec![at(versions(3, 3, 3, 4, 3))],
            Refused,
        ),
        case("a verdict for a later kernel", vec![at(versions(4, 3, 3, 3, 3))], Refused),
        case(
            "a verdict for a later verifier",
            vec![at(versions(3, 4, 3, 3, 3))],
            Refused,
        ),
        case(
            "a verdict for a later proof checker",
            vec![at(versions(3, 3, 4, 3, 3))],
            Refused,
        ),
        case("a verdict for a later budget", vec![at(versions(3, 3, 3, 3, 4))], Refused),
        case(
            "an earlier verifier's verdict is not its own version",
            vec![at(versions(3, 2, 3, 3, 3))],
            Under(versions(3, 2, 3, 3, 3), PreviousWhileReadmitting),
        ),
        case(
            "an earlier proof checker's verdict is not its own version",
            vec![at(versions(3, 3, 2, 3, 3))],
            Under(versions(3, 3, 2, 3, 3), PreviousWhileReadmitting),
        ),
        case(
            "an earlier budget's verdict is not its own version",
            vec![at(versions(3, 3, 3, 3, 2))],
            Under(versions(3, 3, 3, 3, 2), PreviousWhileReadmitting),
        ),
        case("a verdict on another bundle", vec![record(OTHER, own, good)], Refused),
    ]
}

fn out_of_serve(built: &Path, findings: &mut Vec<String>) {
    let top = built.join("stores");
    for (index, case) in cases().iter().enumerate() {
        let store = top.join(index.to_string()).to_string_lossy().into_owned();
        for record in &case.records {
            if let Err(failure) = journal(&store, record) {
                findings.push(format!("{}: journaling failed: {failure:?}", case.name));
            }
        }
        let read = match read_store(&store, BUNDLE) {
            Ok(read) => read,
            Err(failure) => {
                findings.push(format!("{}: reading the store failed: {failure}", case.name));
                continue;
            }
        };
        let found = match decide_load(BUNDLE, &case.own, &read) {
            Load::Refused => Expect::Refused,
            Load::Serve { under, standing } => {
                if under.bundle != BUNDLE {
                    findings.push(format!("{}: served under another bundle's verdict", case.name));
                }
                Expect::Under(under.versions, standing)
            }
        };
        if found != case.expect {
            findings.push(format!("{}: serve did {found:?} and must do {:?}", case.name, case.expect));
        }
    }

    // A journaled record comes back whole, with all its key and its basis.
    let store = top.join("round-trip").to_string_lossy().into_owned();
    let mut whole = record(BUNDLE, versions(1, 2, 3, 4, 5), &[("r", RuleOutcome::RejectedNotYetProven)]);
    whole.refused_at = Some("a verdict for every rule".to_string());
    let path = match journal(&store, &whole) {
        Ok(path) => path,
        Err(failure) => {
            findings.push(format!("journaling failed: {failure:?}"));
            return;
        }
    };
    match read_store(&store, BUNDLE) {
        Ok(read) if read == [whole.clone()] => {}
        other => findings.push(format!("a record did not come back as journaled: {other:?}")),
    }
    if !Path::new(&path).ends_with("ab01/1-2-3-4-5.verdict") {
        findings.push(format!("a record's file does not name its whole key: {path}"));
    }
    let text = fs::read_to_string(&path).unwrap_or_default();
    for line in ["tool cvc5 1.4.2 aa", "tool z3 4.15.4 bb"] {
        if !text.lines().any(|held| held == line) {
            findings.push(format!("a record's basis does not name the pinned solver set: no {line:?}"));
        }
    }

    // Serve reads no less than a whole record, under the key it names.
    let own = versions(1, 2, 3, 4, 5);
    let good = record(BUNDLE, own, &[("r", RuleOutcome::Proven)]);
    let good_text = record_text(&good).unwrap_or_default();
    let name = good.key.file_name();
    let hash_only = format!("temper-verdict\nbundle {BUNDLE}\nend\n");
    let cut_short = good_text.replace("end\n", "");
    let trailing = format!("{good_text}tool extra 1 cc\n");
    let unknown_word = good_text.replace("end\n", "warning this rule only warns\nend\n");
    let unknown_verdict = good_text.replace("rule r proven", "rule r warned");
    let other_key = record_text(&record(BUNDLE, versions(1, 2, 3, 4, 2), &[("r", RuleOutcome::Proven)])).unwrap_or_default();
    let unusable = [
        ("names only the bundle's hash", hash_only.as_str()),
        ("was cut short", cut_short.as_str()),
        ("goes on past its end", trailing.as_str()),
        ("holds a word no record holds", unknown_word.as_str()),
        ("holds a verdict there is no such thing as", unknown_verdict.as_str()),
        ("sits under another key's name", other_key.as_str()),
        ("is empty", ""),
    ];
    for (index, (what, text)) in unusable.iter().enumerate() {
        let store = top.join(format!("bad-{index}"));
        let directory = store.join(BUNDLE);
        if fs::create_dir_all(&directory).is_err() || fs::write(directory.join(&name), text).is_err() {
            eprintln!("could not write a fixture under {}", directory.display());
            exit(2);
        }
        let read = read_store(&store.to_string_lossy(), BUNDLE).unwrap_or_default();
        if decide_load(BUNDLE, &own, &read) != Load::Refused {
            findings.push(format!("serve loaded a bundle whose verdict {what}"));
        }
    }

    checker_is_the_releases(findings);
}
