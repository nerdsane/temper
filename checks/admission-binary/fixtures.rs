//! The production journal and load decision on fixture verdicts (C-15), and what a tool run for admission
//! is given (S-VERIFY-07). Today's admission gives no bundle an admitting record, since the steps after its rules'
//! verdicts have not landed, so these records are made here, and then go through the only code that writes one
//! and the only code that decides on one. The serving binary has no crate yet, so this reads the store as it
//! will, through the I/O crate.
//! Prints each finding on a line and exits 1 if there is one.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::exit;
use std::time::Duration;

use temper_admission::gate::{STEPS, bundle_hash, verdict_on};
use temper_admission::store::{journal, record_text};
use temper_admission::tool_lock::{LOCK, UsedBy, compare_at};
use temper_check::checker::basis::{NOT_YET_PROVEN, TRUSTED_BASE};
use temper_check::checker::hash::sha256;
use temper_check::checker::table::this_checker;
use temper_io::{
    RELEASE_SUMS, SIMULATION_PROGRAM, SimulationProgram, files_in, find_on_path, read_text, run_verus_driver, run_with_input,
};
use temper_ir::encoding::{IR_VERSION, to_ir_bytes};
use temper_ir::limits::{
    BYTES_PER_EXPLORED_STATE, CHECKER_STEPS_PER_RULE, CHECKER_STEPS_WHOLE_APP, CVC5_UNITS_PER_RULE, CVC5_UNITS_PER_START,
    CVC5_UNITS_WHOLE_APP, CVC5_WORK, EXPLORED_STATES_PER_RULE, EXPLORED_STATES_WHOLE_APP, POLYNOMIAL_TERMS,
    RENAMINGS_PER_STATE, TERM_NODES, Z3_UNITS_PER_RULE, Z3_UNITS_PER_START, Z3_UNITS_WHOLE_APP, Z3_WORK,
};
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::{
    Basis, CALIBRATED_VALUES, LogPosition, PROOF_CHECKER_TABLE, PinnedTool, RuleOutcome, RuleVerdict, THIS_RELEASE, VerdictKey,
    VerdictRecord, Versions,
};
use temper_kernel::admitted::{Load, Standing, decide_load, verdicts_among};
use temper_quint::library::TEXT as LIBRARY;

/// Every version of the proof checker a release has named, with its rule table's hash, oldest first, and the
/// same for B-04's budget and for the Temper library, whose version is the IR encoding's. A row never changes:
/// new values take a new version, in `THIS_RELEASE` or `IR_VERSION`, which re-admits every app (S-EVOLVE-12),
/// and a new row here, so a new hash under an old version fails. A checker whose code moved with its table
/// unchanged takes a new version too, under the same hash.
const CHECKER_RELEASES: [(u64, &str); 7] = [
    (1, "d241312109af6927144d04ce74703f8dd99f6ca224911b85915eddf12cb70674"),
    (2, "d241312109af6927144d04ce74703f8dd99f6ca224911b85915eddf12cb70674"),
    (3, "d241312109af6927144d04ce74703f8dd99f6ca224911b85915eddf12cb70674"),
    (5, "fe9f90dd8cee07771ba78ef20f6b554fc84025300e942d4ba97e2d10e4e6401c"),
    (6, "363e1314370811d4779b3235f60ddb65f7e7cf2c2d549899ee579cf5a389122b"),
    (7, "7c2ba60acd52e35f33315badf2463079e9b8d7a07d781f858fe0cff45a11aee6"),
    (8, "f33762a5aa882d9f7ee9f7c12ad861b27615ecc388556cec0776d38ade5e4e96"),
];
const BUDGET_RELEASES: [(u64, &str); 5] = [
    (1, "4fa25804a24e8ffe9e6c878d0a36ff51401a07d0f9eefd8d63c5417f2ce98da5"),
    (2, "17d5953eb6b1052a90899d1752cc8a29db31300a7399fa1eccdc5579204c46b1"),
    (3, "39a0561c18674dab6541966a42eaa3144628652ec6ef671c77078b458e4a93ad"),
    (4, "8fc18c4bef0932dd1767b00939396a606ca8222956f6077931377a470358ab6f"),
    // The same values, scaled with an app's rules (calibration.txt, version 5).
    (5, "8fc18c4bef0932dd1767b00939396a606ca8222956f6077931377a470358ab6f"),
];
const LIBRARY_RELEASES: [(u64, &str); 21] = [
    (1, "348ffe7917708aef8232bca2f45c7cdf87d71738c945b33f88cb23d8d0848dda"),
    (2, "678d1ea8de980c313b0aa0e307b9db077892f20b41b9a06ff2ee0fd4ba0e7623"),
    (3, "1c39fdf0ef6a551c3d0e0e6dc046a788a456843acff44b1a3df1e21c8592c8a6"),
    (4, "aad05b17881369472e3044476cc26470ed76367a434b73bde429a399e8db1974"),
    (5, "05b22dd724db50395d656ecac67af32ea6c39cc5490b554bd44fd0a659562cb1"),
    (6, "2c9071b6a8c579d5dbf20ee9a407dbd38daf11014731c00601595598a11a1a9c"),
    (7, "4aadc7d8aca5558999ec5bb8e631bd08c19572ce968657099101292683aa2f03"),
    (8, "9618a1068d13111a127d24aae5e084f40009150bea024948ba008b6398ab5368"),
    (9, "694d866770b73d44097e925da81fda7e52f0c2962a8198e5a3519cb4ffee71e7"),
    (10, "1f2f6b9e3d0628604662c305839c28056e5d43d24fe6dfe3bc17e40a0dec5180"),
    (11, "fd76954be9af1cddf9dc9aa2811ad06ee916af86d0780167a76dfb718ca9fedb"),
    (12, "7895350095edcf5ff60cdb1ca1bfeefd62d312f44062d4bc978fc40b8adc34f4"),
    (13, "9d9fc4f96bee30b3a48b6c6859883f33eed92142c9f35d0bd86098cb8b67d803"),
    (14, "33235020bc2c6abaf278080cd429527a4e015d6de786ba1bd5da097cb03f453a"),
    (15, "7b0634598562eef47842331748e1b6ae2fd526a1f08d3ac1d639cd2ef0906b5d"),
    (16, "ca8dd49368af5c5e429acea3d04c01aa9156086e758c6073b1d942994042200f"),
    (17, "4c6b4157afa4522f5f4014131e2031117c8667b4aa66683ad5ab6ff3c9c37a42"),
    (18, "12ecd0c6dded51ee67b5e3ebeee27b7279fec2aaf3d26a3d2a6785b9fbab605f"),
    (19, "6cb7ee472a3c66938c368c5978f483bb17aa36867053f60116bf7e1113195d12"),
    (20, "2ac706c6494130d3ab6eeb5aa1211df91a397890aabd89253744aeea3570fd63"),
    // Decision 234 renamed the library inside version 21, meaning unchanged: a node rolled back could not read a 22. The
    // loader still skips the text before it, 75a9270a9489b336cfd6c0b4adf9ce27cffa951c9ebb0d6b9679b8458a5aca78.
    (21, "cd8a84376771f59caeae71cf3e77378eebc5424e6e59504d787903bf4947a36e"),
];

/// An app the one loader takes, before the one generator writes its marked part.
const APP: &str = include_str!("app.qnt");
const BUNDLE: &str = "ab01";
const OTHER: &str = "cd02";

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut findings = Vec::new();
    match args.as_slice() {
        [_, mode, built] if mode == "no-modes" => no_modes(Path::new(built), &mut findings),
        [_, mode, built] if mode == "out-of-serve" => out_of_serve(Path::new(built), &mut findings),
        [_, mode, bundle] if mode == "key-of" => {
            let Ok(bytes) = fs::read(bundle) else {
                eprintln!("could not read {bundle}");
                exit(2);
            };
            println!("{}", this_releases_key(&bytes));
            exit(0);
        }
        [_, mode, store, bundle] if mode == "would-load" => {
            let read = read_store(store, bundle).unwrap_or_default();
            exit(i32::from(decide_load(bundle, &THIS_RELEASE, &read) == Load::Refused));
        }
        [_, mode, store, bundle] if mode == "past-first-step" => {
            let read = read_store(store, bundle).unwrap_or_default();
            exit(i32::from(!matches!(read.as_slice(), [record] if is_past_the_first_step(record))));
        }
        [_, mode, app, bundle] if mode == "write-app" => write_app(app, bundle),
        _ => {
            eprintln!(
                "usage: fixtures no-modes <built> | out-of-serve <built> | key-of <bundle> | would-load <store> <bundle> | past-first-step <store> <bundle> | write-app <app> <bundle>"
            );
            exit(2);
        }
    }
    for finding in &findings {
        println!("{finding}");
    }
    exit(if findings.is_empty() { 0 } else { 1 });
}

/// Where a verdict on these bytes belongs under a store, by `bundle_hash` and this release's versions.
fn this_releases_key(bundle: &[u8]) -> String {
    let key = VerdictKey {
        bundle: bundle_hash(bundle),
        versions: THIS_RELEASE,
    };
    format!("{}/{}", key.bundle, key.file_name())
}

/// Whether the install checks' first step ran and took this bundle: a record refused there, or that says the step did
/// not run, holds nothing of what comes after it.
fn is_past_the_first_step(record: &VerdictRecord) -> bool {
    let Some(first) = STEPS.first() else {
        return false;
    };
    let refused_there = record.refused_at.as_deref().is_some_and(|step| step.starts_with(first));
    let not_run = record.basis.steps_not_run.iter().any(|step| step == first);
    !refused_there && !not_run
}

/// Copies an app's authored spec to the bundle path.
fn write_app(app: &str, bundle: &str) -> ! {
    let written = fs::read_to_string(app).map_err(|e| format!("{e:?}")).and_then(|text| {
        fs::write(bundle, text).map_err(|e| format!("{e:?}"))
    });
    if let Err(why) = written {
        eprintln!("could not write {app} to {bundle}: {why}");
        exit(2);
    }
    exit(0);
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

    // Verus's driver alone gets settings, and only its two, worked out by its caller (Sesh, decision 120: "yes, let Verus
    // have those two settings"). Another program is refused unrun, and the driver sees those two and nothing else.
    let driver = built.join("rust_verify");
    if std::os::unix::fs::symlink("/usr/bin/env", &driver).is_err() {
        eprintln!("could not link {}", driver.display());
        exit(2);
    }
    let two = ("/the/toolchain/lib", "/the/solver");
    match run_verus_driver("/usr/bin/env", &[], two) {
        Err(_) => {}
        Ok(finished) => findings.push(format!("a tool that is not Verus's driver got settings: {:?}", finished.output)),
    }
    match run_verus_driver(&driver.to_string_lossy(), &[], two) {
        Ok(finished) => {
            let mut seen: Vec<&str> = finished.output.lines().collect();
            seen.sort_unstable();
            if seen != ["LD_LIBRARY_PATH=/the/toolchain/lib", "VERUS_Z3_PATH=/the/solver"] {
                findings.push(format!("Verus's driver sees more or less than its two settings: {seen:?}"));
            }
        }
        Err(failure) => {
            eprintln!("could not run the driver's stand-in: {failure:?}");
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

    a_link_on_the_path_is_followed(built, findings);
    hash_holds_the_ir_version(findings);
    library_is_the_ir_versions(findings);
    checker_is_the_releases(findings);
    budget_is_the_releases(findings);
}

/// The search path's link to a tool is followed to the file it names, so what sits beside a tool is what sits beside
/// that build of it (decision 164 (y)): a tool linked into a directory of links is found at the file its link names,
/// in that file's directory, and a tool that is no link is found where it is.
fn a_link_on_the_path_is_followed(built: &Path, findings: &mut Vec<String>) {
    let (real, links) = (built.join("real-tools"), built.join("linked-tools"));
    let made = fs::create_dir_all(&real)
        .and_then(|()| fs::create_dir_all(&links))
        .and_then(|()| fs::write(real.join("a-tool"), "a tool\n"))
        .and_then(|()| std::os::unix::fs::symlink(real.join("a-tool"), links.join("a-tool")))
        .and_then(|()| fs::write(links.join("a-plain-tool"), "a plain tool\n"));
    let (Ok(()), Ok(real), Ok(links)) = (made, fs::canonicalize(&real), fs::canonicalize(&links)) else {
        eprintln!("could not make the tools for the search path's case");
        exit(2);
    };
    let path = env::var_os("PATH").unwrap_or_default();
    // SAFETY: this program has one thread.
    unsafe { env::set_var("PATH", &links) };
    let shown = |dir: &Path, file: &str| Some((dir.display().to_string(), dir.join(file).display().to_string()));
    let (linked, plain) = (find_on_path("a-tool"), find_on_path("a-plain-tool"));
    // SAFETY: this program has one thread.
    unsafe { env::set_var("PATH", path) };
    if linked != shown(&real, "a-tool") {
        findings.push(format!("the search path's link to a tool was not followed to its file: {linked:?}"));
    }
    if plain != shown(&links, "a-plain-tool") {
        findings.push(format!("a tool that is no link was not found where it is: {plain:?}"));
    }
}

/// A bundle's hash is taken over its canonical form, which starts with the encoding's version, so a new
/// version of the encoding, or of the Temper library it versions, is another hash.
fn hash_holds_the_ir_version(findings: &mut Vec<String>) {
    let bundles: [&[u8]; 3] = [b"", b"module fixture { }\n", &[0xff, 0x00, 0xfe]];
    for bundle in bundles {
        let canonical = sha256(to_ir_bytes(&bundle.to_vec()).as_slice()).hex();
        if bundle_hash(bundle) != canonical {
            findings.push(format!("the hash of {bundle:?} is not taken over its canonical form, with the IR version inside"));
        }
    }
}

/// The IR version also versions the Temper library, which sits outside a bundle's bytes. So what a spec
/// imports changes only under a new version, which is a new hash for every bundle.
fn library_is_the_ir_versions(findings: &mut Vec<String>) {
    pair_is_held(
        "the Temper library",
        &LIBRARY_RELEASES,
        IR_VERSION.0,
        &sha256(LIBRARY.as_bytes()).hex(),
        findings,
    );
}

/// This release's version and hash are the newest pair this check holds, and the versions only rise.
fn pair_is_held(what: &str, held: &[(u64, &str)], version: u64, hash: &str, findings: &mut Vec<String>) {
    if !held.windows(2).all(|rows| rows[0].0 < rows[1].0) {
        findings.push(format!("the versions this check holds for {what} do not rise: {held:?}"));
    }
    if held.last() != Some(&(version, hash)) {
        findings.push(format!(
            "this release names {what} version {version} with hash {hash}, and the newest pair this check holds is {:?}: a new hash needs a new version, which re-admits every app, and a new row in checks/admission-binary/fixtures.rs",
            held.last()
        ));
    }
}

/// The key serve reads is the key of the checker admission runs.
fn checker_is_the_releases(findings: &mut Vec<String>) {
    pair_is_held(
        "the proof checker",
        &CHECKER_RELEASES,
        THIS_RELEASE.proof_checker,
        PROOF_CHECKER_TABLE,
        findings,
    );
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

/// The key serve reads names the budget admission runs under: B-04's work limits, each of which changes what
/// admission can finish. Values that move with the key standing would leave old verdicts reading as this
/// version's, with no re-admission, and the same key recomputing to something else.
fn budget_is_the_releases(findings: &mut Vec<String>) {
    pair_is_held(
        "the budget",
        &BUDGET_RELEASES,
        THIS_RELEASE.calibration,
        CALIBRATED_VALUES,
        findings,
    );
    let values = [
        CVC5_WORK.value().0,
        Z3_WORK.value().0,
        BYTES_PER_EXPLORED_STATE.value().0,
        RENAMINGS_PER_STATE.value().0,
        POLYNOMIAL_TERMS.value().0,
        TERM_NODES.value().0,
        CVC5_UNITS_PER_RULE.value().0,
        CVC5_UNITS_WHOLE_APP.value().0,
        CVC5_UNITS_PER_START.value().0,
        Z3_UNITS_PER_RULE.value().0,
        Z3_UNITS_WHOLE_APP.value().0,
        Z3_UNITS_PER_START.value().0,
        CHECKER_STEPS_PER_RULE.value().0,
        CHECKER_STEPS_WHOLE_APP.value().0,
        EXPLORED_STATES_PER_RULE.value().0,
        EXPLORED_STATES_WHOLE_APP.value().0,
    ];
    let text = values.map(|value| value.to_string()).join(" ");
    let hash = sha256(text.as_bytes()).hex();
    if hash != CALIBRATED_VALUES {
        findings.push(format!(
            "this release's key names budget {} with values hashing to {CALIBRATED_VALUES}, and the budget is {text}, hashing to {hash}: move both together in temper_ir::verdict_record",
            THIS_RELEASE.calibration
        ));
    }
}

fn versions(kernel: u64, verifier: u64, proof_checker: u64, reviewer: u64, calibration: u64) -> Versions {
    Versions {
        kernel,
        verifier,
        proof_checker,
        reviewer,
        calibration,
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
        // A step that can't run counts as failed, so a record that must load names none.
        steps_not_run: Vec::new(),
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
        log_positions: Vec::new(),
        compared_with: None,
        basis: basis(),
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: temper_ir::verdict_record::ModuleReviews::default(),
        modules: Vec::new(),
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
    use RuleOutcome::{Proven, RejectedFalse, RejectedNeedsCoordination, RejectedNotYetProven, RuntimeEnforced};
    use Standing::{OwnVersion, PreviousAfterRejection, PreviousWhileReadmitting};
    let own = versions(3, 3, 3, 3, 3);
    let good: &[(&str, RuleOutcome)] = &[("balance_stays_positive", Proven), ("one_owner", RuntimeEnforced)];
    let rejects: &[(&str, RuleOutcome)] = &[("balance_stays_positive", RejectedNotYetProven), ("one_owner", Proven)];
    let needs_coordination: &[(&str, RuleOutcome)] = &[("one_owner", RejectedNeedsCoordination), ("balance_stays_positive", Proven)];
    let earlier = versions(2, 3, 3, 3, 3);
    let earlier_still = versions(1, 3, 3, 3, 3);
    let case = |name, records, expect| Case {
        name,
        own,
        records,
        expect,
    };
    let at = |versions| record(BUNDLE, versions, good);
    let refused_at_review = |versions| VerdictRecord {
        refused_at: Some("module review".to_string()),
        ..at(versions)
    };
    let naming = |rules: &[&str]| PreviousAfterRejection {
        rejected_rules: rules.iter().map(ToString::to_string).collect(),
    };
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
            "a rule found to need coordination under its own version, and nothing before it",
            vec![record(BUNDLE, own, needs_coordination)],
            Refused,
        ),
        case(
            "a rule found to need coordination, and the previous verdict stands with that rule named",
            vec![at(earlier), record(BUNDLE, own, needs_coordination)],
            Under(earlier, naming(&["one_owner"])),
        ),
        case(
            "only a verdict from before this release that found a rule to need coordination",
            vec![record(BUNDLE, earlier, needs_coordination)],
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
            Under(earlier, naming(&["balance_stays_positive"])),
        ),
        case(
            "the latest of two previous verdicts",
            vec![at(earlier_still), at(earlier)],
            Under(earlier, PreviousWhileReadmitting),
        ),
        case(
            "the previous verdict that admitted, past a later one that did not, with its rule still named",
            vec![at(earlier_still), record(BUNDLE, earlier, rejects)],
            Under(earlier_still, naming(&["balance_stays_positive"])),
        ),
        case(
            "a rule a release before this one rejected stays named beside the rule this one rejected",
            vec![
                at(earlier_still),
                record(BUNDLE, earlier, rejects),
                record(BUNDLE, own, &[("one_owner", RejectedFalse)]),
            ],
            Under(earlier_still, naming(&["balance_stays_positive", "one_owner"])),
        ),
        case(
            "a step that stopped before the rule gives it no admitting verdict",
            vec![
                at(earlier_still),
                record(BUNDLE, earlier, rejects),
                VerdictRecord {
                    refused_at: Some("parse and type-check into canonical IR".to_string()),
                    ..record(BUNDLE, own, &[])
                },
            ],
            Under(earlier_still, naming(&["balance_stays_positive"])),
        ),
        case(
            "a later verdict that admits a rule takes it off the list, and one it rejected goes on",
            vec![
                at(earlier_still),
                record(BUNDLE, earlier, rejects),
                record(
                    BUNDLE,
                    own,
                    &[("balance_stays_positive", Proven), ("one_owner", RejectedFalse)],
                ),
            ],
            Under(earlier_still, naming(&["one_owner"])),
        ),
        case(
            "a rejection before the verdict served is over",
            vec![record(BUNDLE, earlier_still, rejects), at(earlier)],
            Under(earlier, PreviousWhileReadmitting),
        ),
        case(
            "a rejection under a later version than this serve's says nothing to it",
            vec![at(earlier), record(BUNDLE, versions(4, 3, 3, 3, 3), rejects)],
            Under(earlier, PreviousWhileReadmitting),
        ),
        case(
            "a stored review stands in an earlier release too: a refusal under a later reviewer is no later release",
            vec![at(versions(2, 3, 3, 2, 3)), refused_at_review(versions(2, 3, 3, 3, 3))],
            Under(versions(2, 3, 3, 2, 3), PreviousWhileReadmitting),
        ),
        case(
            "a later budget's rejection under an earlier reviewer is still later",
            vec![
                at(versions(2, 3, 3, 3, 2)),
                record(BUNDLE, versions(2, 3, 3, 2, 3), rejects),
            ],
            Under(versions(2, 3, 3, 3, 2), naming(&["balance_stays_positive"])),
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
            "a stored review stands: an admitting verdict under an earlier reviewer, beside a refusal under this one",
            vec![at(versions(3, 3, 3, 2, 3)), refused_at_review(own)],
            Under(versions(3, 3, 3, 2, 3), OwnVersion),
        ),
        case(
            "an admitting verdict under this reviewer, beside a refusal under an earlier one",
            vec![refused_at_review(versions(3, 3, 3, 2, 3)), at(own)],
            Under(own, OwnVersion),
        ),
        case(
            "a step refused it under its own version with a rule rejected, and the previous verdict stands with that rule named",
            vec![
                at(earlier),
                VerdictRecord {
                    refused_at: Some("a verdict for every rule".to_string()),
                    ..record(BUNDLE, own, rejects)
                },
            ],
            Under(earlier, naming(&["balance_stays_positive"])),
        ),
        case(
            "a step refused it under its own version with no rule to name, and the previous verdict stands",
            vec![at(earlier), refused_at_review(own)],
            Under(earlier, naming(&[])),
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
        // The store lists `10-...` before `9-...`, and what a later release said is what stands.
        Case {
            name: "a later release's word on a rule stands, past version 9, where a file's name no longer sorts them",
            own: versions(11, 3, 3, 3, 3),
            records: vec![
                record(BUNDLE, versions(8, 3, 3, 3, 3), good),
                record(BUNDLE, versions(9, 3, 3, 3, 3), rejects),
                record(
                    BUNDLE,
                    versions(10, 3, 3, 3, 3),
                    &[("balance_stays_positive", Proven), ("one_owner", RejectedFalse)],
                ),
            ],
            expect: Under(versions(8, 3, 3, 3, 3), naming(&["one_owner"])),
        },
    ]
}

/// The decision holds to the bundle it was asked about, whatever it is handed, and so does the store's reader.
fn another_bundles_verdict(own: Versions, findings: &mut Vec<String>) {
    let other = record(OTHER, own, &[("r", RuleOutcome::Proven)]);
    if decide_load(BUNDLE, &own, std::slice::from_ref(&other)) != Load::Refused {
        findings.push("serve loaded a bundle under another bundle's verdict".to_string());
    }
    let beside = [other, record(BUNDLE, own, &[("r", RuleOutcome::RejectedFalse)])];
    if decide_load(BUNDLE, &own, &beside) != Load::Refused {
        findings.push("serve loaded a bundle refused under its own version, under another bundle's verdict".to_string());
    }
}

/// What the install checks themselves are run on: a bundle the loader refuses and the app it takes, where only
/// steps that can't run stop them.
fn gate_bundles() -> [Vec<u8>; 2] {
    [b"module fixture { }\n".to_vec(), APP.as_bytes().to_vec()]
}

/// What the install checks themselves write for a bundle does not load while it names a step that did not run: a
/// step that can't run counts as failed.
fn the_gate_admits_no_step_it_did_not_run(top: &Path, findings: &mut Vec<String>) {
    for (index, bytes) in gate_bundles().iter().enumerate() {
        let store = top.join(format!("the-gate-{index}")).to_string_lossy().into_owned();
        let verdict = verdict_on(bytes, basis().pinned_tools);
        if let Err(failure) = journal(&store, &verdict) {
            findings.push(format!("the gate's verdict was not journaled: {failure:?}"));
            continue;
        }
        let read = match read_store(&store, &verdict.key.bundle) {
            Ok(read) if read.is_empty() => {
                findings.push("the gate's verdict did not come back from the store".to_string());
                continue;
            }
            Ok(read) => read,
            Err(failure) => {
                findings.push(format!("reading the gate's verdict failed: {failure}"));
                continue;
            }
        };
        let loaded = decide_load(&verdict.key.bundle, &THIS_RELEASE, &read) != Load::Refused;
        if loaded && !verdict.basis.steps_not_run.is_empty() {
            findings.push(format!(
                "serve would load what the gate wrote with these steps not run: {:?}",
                verdict.basis.steps_not_run
            ));
        }
    }
}

/// What the install checks write carries its whole basis, tools and all, and the store gives it back as written: what
/// of C-12's trusted base it rests on and what C-12 has not yet proven, each list as the kernel's proofs state it.
fn the_gates_record_keeps_its_basis(top: &Path, findings: &mut Vec<String>) {
    let lines = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
    let pinned = basis().pinned_tools;
    for (index, bytes) in gate_bundles().iter().enumerate() {
        let store = top.join(format!("the-gates-basis-{index}")).to_string_lossy().into_owned();
        let verdict = verdict_on(bytes, pinned.clone());
        let held = &verdict.basis;
        if held.pinned_tools != pinned {
            findings.push(format!("the gate's record names the tools {:?} and was given {pinned:?}", held.pinned_tools));
        }
        if held.trusted_base != lines(&TRUSTED_BASE) {
            findings.push(format!("the gate's record rests on {:?}, and the trusted base is {TRUSTED_BASE:?}", held.trusted_base));
        }
        if held.not_yet_proven != lines(&NOT_YET_PROVEN) {
            findings.push(format!(
                "the gate's record says {:?} is not yet proven, and that list is {NOT_YET_PROVEN:?}",
                held.not_yet_proven
            ));
        }
        if let Err(failure) = journal(&store, &verdict) {
            findings.push(format!("the gate's verdict was not journaled: {failure:?}"));
            continue;
        }
        match read_store(&store, &verdict.key.bundle) {
            Ok(read) if read == [verdict.clone()] => {}
            other => findings.push(format!("the gate's record did not come back as journaled: {other:?}")),
        }
    }
}

/// Serve runs one program (C-15): the simulation program at its path beside serve, and, when the release's SHA256SUMS
/// beside it names the program, only while its file is at that SHA-256. This program stands in for serve, as it runs
/// from `built`: what the I/O crate's `SimulationProgram` finds beside it and runs is what serve finds beside itself. The
/// program put there answers what it is asked behind a word of its own, so an answer tells which program ran.
fn the_one_program_serve_runs(built: &Path, findings: &mut Vec<String>) {
    let beside = built.join(SIMULATION_PROGRAM);
    let listed = built.join(RELEASE_SUMS);
    let answers = "#!/bin/sh\nprintf beside:\nexec /bin/cat\n";
    let put = fs::write(&beside, answers)
        .and_then(|()| fs::set_permissions(&beside, fs::Permissions::from_mode(0o755)));
    if let Err(failure) = put {
        findings.push(format!("putting a simulation program beside this one failed: {failure}"));
        return;
    }
    let asked = || {
        SimulationProgram::beside_this_one().and_then(|program| program.run(b"asked".to_vec(), Duration::from_secs(10)))
    };
    let answered = Some(b"beside:asked".to_vec());
    if asked() != answered {
        findings.push("serve's one program is not the simulation program beside it, or it did not run".to_string());
    }
    let its_sum = sha256(answers.as_bytes()).hex();
    let another = "0".repeat(its_sum.len());
    let named = [(its_sum.as_str(), true), (another.as_str(), false)];
    for (sum, runs) in named {
        if let Err(failure) = fs::write(&listed, format!("{sum}  ./other-program\n{sum}  {SIMULATION_PROGRAM}\n")) {
            findings.push(format!("writing the release's sums failed: {failure}"));
            return;
        }
        match (asked() == answered, runs) {
            (false, true) => findings.push("serve did not run the simulation program at the SHA-256 its release names".to_string()),
            (true, false) => findings.push("serve ran a simulation program at no SHA-256 its release names".to_string()),
            _ => {}
        }
    }
    drop(fs::remove_file(&listed));
    drop(fs::remove_file(&beside));
    if SimulationProgram::beside_this_one().is_some() {
        findings.push("serve found a simulation program where none sits beside it".to_string());
    }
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

    another_bundles_verdict(versions(3, 3, 3, 3, 3), findings);
    the_one_program_serve_runs(built, findings);
    the_gate_admits_no_step_it_did_not_run(&top, findings);
    the_gates_record_keeps_its_basis(&top, findings);

    // A journaled record comes back whole, with all its key, its basis and each outcome a rule can have.
    let store = top.join("round-trip").to_string_lossy().into_owned();
    let outcomes: [(&str, RuleOutcome, &str); 5] = [
        ("a", RuleOutcome::Proven, "proven"),
        ("b", RuleOutcome::RuntimeEnforced, "runtime-enforced"),
        ("c", RuleOutcome::RejectedFalse, "rejected-false"),
        ("d", RuleOutcome::RejectedNeedsCoordination, "rejected-needs-coordination"),
        ("e", RuleOutcome::RejectedNotYetProven, "rejected-not-yet-proven"),
    ];
    let rules = outcomes.map(|(rule, outcome, _)| (rule, outcome));
    let mut whole = record(BUNDLE, versions(1, 2, 3, 4, 5), &rules);
    if whole.is_admitting() || whole.rejected_rules() != ["c", "d", "e"] {
        findings.push(format!(
            "of one rule per outcome, a record admits {} and rejects {:?}, where each of the three rejections is one",
            whole.is_admitting(),
            whole.rejected_rules()
        ));
    }
    whole.refused_at = Some("a verdict for every rule".to_string());
    whole.basis.steps_not_run = vec!["module review".to_string()];
    whole.log_positions = vec![
        LogPosition {
            actor: OpaqueId::parse("account/1").expect("a plain id parses"),
            position: 7,
        },
        LogPosition {
            actor: OpaqueId::parse("control").expect("a plain id parses"),
            position: 12,
        },
    ];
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
    for line in ["log-position account/1 7", "log-position control 12"] {
        if !text.lines().any(|held| held == line) {
            findings.push(format!("a record does not name the log positions it read: no {line:?}"));
        }
    }
    for (rule, _, word) in outcomes {
        let line = format!("rule {rule} {word}");
        if !text.lines().any(|held| held == line) {
            findings.push(format!("a record does not say this rule's outcome: no {line:?}"));
        }
    }

    // What the install checks themselves write goes in under this release's key, where a serving node looks.
    let bytes = b"module fixture { }\n";
    let store = top.join("the-gate").to_string_lossy().into_owned();
    match journal(&store, &verdict_on(bytes, Vec::new())) {
        Ok(path) if path == format!("{store}/{}", this_releases_key(bytes)) => {}
        Ok(path) => findings.push(format!(
            "the gate journaled at {path}, and this release's key is {}",
            this_releases_key(bytes)
        )),
        Err(failure) => findings.push(format!("the gate's verdict was not journaled: {failure:?}")),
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
    let bad_position = good_text.replace("end\n", "log-position control soon\nend\n");
    let other_key = record_text(&record(BUNDLE, versions(1, 2, 3, 4, 2), &[("r", RuleOutcome::Proven)])).unwrap_or_default();
    let other_bundle = record_text(&record(OTHER, own, &[("r", RuleOutcome::Proven)])).unwrap_or_default();
    let no_basis = format!(
        "temper-verdict\nbundle {BUNDLE}\nkernel 1\nverifier 2\nproof-checker 3\nreviewer 4\nbudget 5\nend\n"
    );
    let with_basis = |basis: Basis| {
        record_text(&VerdictRecord {
            basis,
            ..good.clone()
        })
        .unwrap_or_default()
    };
    let tools_only = with_basis(Basis {
        pinned_tools: basis().pinned_tools,
        ..Basis::default()
    });
    let no_tools = with_basis(Basis {
        pinned_tools: Vec::new(),
        ..basis()
    });
    let no_trusted_base = with_basis(Basis {
        trusted_base: Vec::new(),
        ..basis()
    });
    let no_not_yet_proven = with_basis(Basis {
        not_yet_proven: Vec::new(),
        ..basis()
    });
    let unusable = [
        ("names only the bundle's hash", hash_only.as_str()),
        ("holds a basis of tools alone", tools_only.as_str()),
        ("holds a basis with no pinned tool", no_tools.as_str()),
        ("holds a basis with no trusted base", no_trusted_base.as_str()),
        ("holds a basis that says nothing of what is not yet proven", no_not_yet_proven.as_str()),
        ("was cut short", cut_short.as_str()),
        ("goes on past its end", trailing.as_str()),
        ("holds a word no record holds", unknown_word.as_str()),
        ("holds a verdict there is no such thing as", unknown_verdict.as_str()),
        ("names a log position that is no position", bad_position.as_str()),
        ("sits under another key's name", other_key.as_str()),
        ("is another bundle's", other_bundle.as_str()),
        ("holds no basis and no rule", no_basis.as_str()),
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
        if !read.is_empty() {
            findings.push(format!("the store's reader took a file whose verdict {what}"));
        }
        if decide_load(BUNDLE, &own, &read) != Load::Refused {
            findings.push(format!("serve loaded a bundle whose verdict {what}"));
        }
    }

    checker_is_the_releases(findings);
    budget_is_the_releases(findings);
}
