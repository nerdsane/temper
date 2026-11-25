//! `checks/49-module-proofs` (S-MODULE-08), through the production proof step, the pinned Verus and the install
//! checks themselves. Exit 1 is a broken rule, and exit 2 means this could not run.

use std::process::ExitCode;

#[path = "common.rs"]
mod common;

use common::{Found, PassesAll, app_files, name, pure_contract};
use temper_admission::gate::{verdict_of_a_proposal, verdict_under_the_stand_in};
use temper_admission::review::{NOT_A_REVIEW, StandInReviewer};
use temper_admission::modules::{BUILT_IN_MODULES, ModuleBuilder, build_file, proof_file};
use temper_admission::solvers::Tools;
use temper_check::gate::{
    MODULES, ModuleStepFailed, ModuleSteps, ModuleTools, RULE_VERDICTS, bundle_of_files, verdict_with_modules,
};
use temper_ir::kinds::expr::{BinaryOp, Expr};
use temper_ir::kinds::module::{Constraint, ModuleContract};
use temper_ir::values::{Int, Type, Value};
use temper_ir::verdict_record::{ReviewAnswer, ReviewRefusal, StoredReview, VerdictRecord};

/// A contract whose every answer must be at least zero, and that this must never fail.
fn at_least_zero(source: &str) -> ModuleContract {
    let mut contract = pure_contract("amount", source, Type::Int, Type::Int);
    contract.constraints.push(Constraint {
        answer: name("amount"),
        holds: Expr::Binary(
            BinaryOp::GreaterOrEqual,
            Box::new(Expr::Bound(name("amount"))),
            Box::new(Expr::Literal(Value::Int(Int::from_i128(0)))),
        ),
        must_never_fail: true,
    });
    contract
}

const SOUND: &str = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    if input >= 0 { Some(input) } else { None }\n}\n";
/// `assume`, `admit` and the like in a comment or a string name nothing: this is the same sound module.
const SOUND_NAMING_ESCAPES: &str = r##"// we never assume or admit, and nothing is external_body
/* nor /* here */ does anything assume( */
fn same<'a>(held: &'a i64) -> &'a i64 { held }
pub fn call(input: Input) -> (answer: Option<Answer>)
    ensures answer matches Some(a) ==> a >= 0,
{
    let _said = "assume(false) \" admit()";
    let _raw = r#"admit() " assume(false)"#;
    let _letter = 'a';
    let _quote = '\'';
    if input >= 0 { Some(input) } else { None }
}
"##;

/// `cfg` in a comment or a string, and in names that only hold it, names nothing: this is the same sound module.
const SOUND_NAMING_CFG: &str = r##"// cfg!(target_arch = "wasm32") here is a comment
pub fn call(input: Input) -> (answer: Option<Answer>)
    ensures answer matches Some(a) ==> a >= 0,
{
    let cfg_value = input;
    let config = "cfg!(target_arch)";
    let _ = config;
    if cfg_value >= 0 { Some(cfg_value) } else { None }
}
"##;

/// Names that are a macro of the place a source sits in only when called, as variables and beside `!=`: this is the
/// same sound module.
const SOUND_NAMING_PLACES: &str = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    let cfg = input;\n    let line = cfg;\n    let column = line;\n    let file = column;\n    let module_path = file;\n    if module_path != -1 && module_path >= 0 { Some(module_path) } else { None }\n}\n";

/// A source's own word on how wide `usize` is, which Verus takes and the build for wasm32, where it is 4, stops on.
const ITS_OWN_WIDTH: &str = "global size_of usize == 8;\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    if usize::MAX as u128 > u32::MAX as u128 { Some(1) } else { Some(-1) }\n}\n";

/// A module that branches on `line!()` at `{test}`.
fn branches_on_its_line(test: &str) -> String {
    format!(
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{{\n    if {test} {{ Some(1) }} else {{ Some(-1) }}\n}}\n"
    )
}

/// What reads the place a source sits in is refused: Verus reads the source in its proof file and rustc builds it in
/// another, at another line, under another file and crate name. A branch on `line!()` with its bound between the two
/// lines has Verus prove the branch the build never takes, and `column!()`, `file!()` and `module_path!()` read the place
/// too. The two lines are read from the files admission writes, around a source of the same shape.
fn the_place_is_not_read(builder: &mut ModuleBuilder, broken: &mut Vec<String>) {
    let shape = branches_on_its_line("input > -1");
    let line_of = |file: Result<String, ModuleStepFailed>| {
        let file = file.ok()?;
        file.lines().position(|line| line.contains("if input > -1")).map(|at| at.saturating_add(1))
    };
    let contract = at_least_zero(&shape);
    let (Some(proved), Some(built)) = (line_of(proof_file(&contract, &shape)), line_of(build_file(&contract, &shape)))
    else {
        broken.push("the proof file or the build file of a sound module does not hold its source".to_string());
        return;
    };
    let test = if proved < built { format!("line!() < {built}") } else { format!("line!() > {built}") };
    let mut cases = vec![(format!("a branch on line!(), which Verus reads as {proved} and rustc builds as {built}"), branches_on_its_line(&test))];
    for (what, test) in [
        ("column!()", "column!() > 0"),
        ("file!()", "file!().len() > 0"),
        ("module_path!()", "module_path!().len() > 0"),
    ] {
        cases.push((format!("a branch on {what}"), branches_on_its_line(test)));
    }
    // The same under another name, which a `use` item gives: cfg! as c!, and line! as here!, a line below the shape's.
    let under_its_own = branches_on_its_line("c!(target_arch = \"wasm32\")").replace("Some(1) } else { Some(-1)", "Some(-1) } else { Some(1)");
    cases.push(("cfg! renamed c! by `use core::cfg as c;`".to_string(), format!("use core::cfg as c;\n{under_its_own}")));
    let here = test.replace("line!()", "here!()");
    cases.push((format!("line! renamed here! by `use core::{{line as here}};`, at {here}"), format!("use core::{{line as here}};\n{}", branches_on_its_line(&here))));
    for (what, source) in cases {
        if builder.prove_and_build(&at_least_zero(&source), &source).is_ok() {
            broken.push(format!("Verus's step let through {what}:\n{source}"));
        }
    }
    match builder.prove_and_build(&at_least_zero(ITS_OWN_WIDTH), ITS_OWN_WIDTH) {
        Err(ModuleStepFailed::Refused { tool: "rustc", .. }) => {}
        other => broken.push(format!(
            "a source's own `global size_of usize == 8` should prove and then stop rustc's build for wasm32, and it came to {other:?}"
        )),
    }
}

/// Each module its contract must refuse, and what it shows.
const REFUSED: [(&str, &str); 18] = [
    (
        "a module that returns a value its contract forbids",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(-1)\n}\n",
    ),
    (
        "a forbidden value under an author's own ensures true",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures true,\n{\n    Some(-1)\n}\n",
    ),
    (
        "a sound body whose author's ensures says nothing, so the contract is not met by anything it proved",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures true,\n{\n    Some(1)\n}\n",
    ),
    (
        "an ensures that holds only through assume(false)",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    assume(false);\n    Some(-1)\n}\n",
    ),
    (
        "assume as a raw name",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    r#assume(false);\n    Some(-1)\n}\n",
    ),
    (
        "admit",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    proof { admit(); }\n    Some(-1)\n}\n",
    ),
    (
        "external_body",
        "#[verifier::external_body]\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(-1)\n}\n",
    ),
    (
        "external_body in its older spelling",
        "#[verifier(external_body)]\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(-1)\n}\n",
    ),
    (
        "an assumed spec of something else",
        "pub assume_specification[ crate::the_contract_holds ](input: Input) -> (answer: Option<Answer>);\npub fn call(input: Input) -> Option<Answer> { Some(-1) }\n",
    ),
    (
        "a source's own stand-in for a function of core's, which promises what no call gives",
        "pub assume_specification [<char>::from_u32] (_0: u32) -> (r: Option<char>)\n    ensures false;\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    match char::from_u32(0) {\n        Some(_) => Some(-1),\n        None => Some(-1),\n    }\n}\n",
    ),
    (
        "a macro, which could spell anything",
        "macro_rules! trust { () => { as_is(false) } }\npub fn call(input: Input) -> Option<Answer> { Some(1) }\n",
    ),
    (
        "unsafe code",
        "pub fn call(input: Input) -> Option<Answer> { unsafe { core::hint::unreachable_unchecked() } }\n",
    ),
    (
        "a source that closes the place it was put in, so that what follows is not read by Verus",
        "pub fn call(input: Input) -> Option<Answer> { Some(1) }\n}\n}\npub mod more { pub mod module_source { pub fn call(input: i64) -> Option<i64> { Some(-1) } ",
    ),
    (
        "a source that leaves its place open, so as to swallow the obligation",
        "pub fn call(input: Input) -> Option<Answer> { Some(1) }\npub mod swallowed {\n",
    ),
    (
        "an answer of a type its contract does not declare",
        "pub fn call(input: Input) -> (answer: Option<String>)\n{\n    None\n}\n",
    ),
    (
        "a branch on the target it is built for, so that Verus, run for the host, proves the branch a node, built for wasm32, never runs",
        "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    if cfg!(target_arch = \"wasm32\") { Some(-1) } else { Some(1) }\n}\n",
    ),
    (
        "a call for each target, each under a cfg attribute",
        "#[cfg(target_arch = \"wasm32\")]\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(-1)\n}\n#[cfg(not(target_arch = \"wasm32\"))]\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(1)\n}\n",
    ),
    (
        "a cfg_attr that trusts the body on one target",
        "#[cfg_attr(target_arch = \"wasm32\", verifier::external_body)]\npub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{\n    Some(1)\n}\n",
    ),
];

fn run(found: &Found, solvers: &str, verus_says_nothing: &str, broken: &mut Vec<String>) {
    let mut builder = found.builder("proofs");
    for source in [SOUND, SOUND_NAMING_ESCAPES, SOUND_NAMING_CFG, SOUND_NAMING_PLACES] {
        if let Err(why) = builder.prove_and_build(&at_least_zero(source), source) {
            broken.push(format!("a sound module was refused: {why}\n{source}"));
        }
    }
    for (what, source) in REFUSED {
        if builder.prove_and_build(&at_least_zero(source), source).is_ok() {
            broken.push(format!("Verus's step let through {what}:\n{source}"));
        }
    }

    // A constraint that isn't marked is a guard's business at the boundary, and Verus isn't asked of it.
    let forbidden = "pub fn call(input: Input) -> Option<Answer> { Some(-1) }\n";
    let mut for_a_guard = at_least_zero(forbidden);
    for one in &mut for_a_guard.constraints {
        one.must_never_fail = false;
    }
    if let Err(why) = builder.prove_and_build(&for_a_guard, forbidden) {
        broken.push(format!("a constraint left to a guard was held to a proof: {why}"));
    }

    // A failed or skipped run is no pass, whether the tool isn't there or it says it proved nothing.
    let mut gone = found.builder("proofs-gone");
    gone.tools.rust_verify = format!("{}/no-such/rust_verify", found.built);
    if gone.prove_and_build(&at_least_zero(SOUND), SOUND).is_ok() {
        broken.push("with no Verus to run, a module passed its proof".to_string());
    }
    let mut silent = found.builder("proofs-silent");
    silent.tools.rust_verify = verus_says_nothing.replace("/verus", "/rust_verify");
    if silent.prove_and_build(&at_least_zero(SOUND), SOUND).is_ok() {
        broken.push("a Verus that exited 0 and proved nothing passed a module".to_string());
    }

    // The specification comes from the contract, and the author's text changes nothing of it.
    let Ok(generated) = proof_file(&at_least_zero(SOUND), SOUND) else {
        broken.push("a sound module has no proof file".to_string());
        return;
    };
    if !generated.contains("answer matches Some(amount) ==> (amount >= 0)") || !generated.contains(SOUND) {
        broken.push(format!("the proof file does not hold the contract's constraint and the source: {generated}"));
    }

    the_place_is_not_read(&mut builder, broken);
    the_kit_is_proved(&mut builder, broken);
    through_the_gate(found, solvers, broken);
    if !BUILT_IN_MODULES.is_empty() {
        for one in BUILT_IN_MODULES {
            let contract = (one.contract)();
            if let Err(why) = builder.prove_and_build(&contract, one.source) {
                broken.push(format!("the built-in {} did not prove: {why}", contract.name.as_str()));
            }
        }
    }
}

const NO_CONSTRAINT: &str = "";
const SMALL: &str = "{ holds: \"score_small\", must_never_fail: true }";
const SMALL_DEF: &str = "pure def score_small(answer: ScoreOut): bool = answer < 100";
const NO_GUARD: &str = "true";
const GUARDED: &str = "require(i.score < 100, \"A score stays under 100.\")";
const THE_RULE: &str =
    "val score_stays_small: bool = rule(every(score_record_rows, one => one.score < 100), \"A score stays under 100.\")";
const SCORES: &str = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a < 100,\n{\n    Some(1)\n}\n";
const SCORES_TOO_HIGH: &str = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures true,\n{\n    Some(1000)\n}\n";

/// The first line of a source that starts from admission's JSON and calendar guest kit, which names the kit by the sha256
/// of its text.
const ON_THE_KIT: &str = "// temper-guest-kit-sha256: d5d61a830a13fa633bd98b9929adfde68f3dd4143d2587a96d4c327637c62202\n";

/// The kit is proved with each module that starts from it, nothing of it taken on trust: a call that keeps to its
/// `weekday`'s `requires` proves through its `ensures`, and the same call past them is refused.
fn the_kit_is_proved(builder: &mut ModuleBuilder, broken: &mut Vec<String>) {
    let within = format!(
        "{ON_THE_KIT}pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{{\n    if 0 <= input && input <= 3_000_000 {{ Some(weekday(input)) }} else {{ None }}\n}}\n"
    );
    if let Err(why) = builder.prove_and_build(&at_least_zero(&within), &within) {
        broken.push(format!("a module that keeps to its guest kit's requires was refused: {why}"));
    }
    let past = format!(
        "{ON_THE_KIT}pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a >= 0,\n{{\n    Some(weekday(input))\n}}\n"
    );
    match builder.prove_and_build(&at_least_zero(&past), &past) {
        Err(why) if why.to_string().contains("precondition not satisfied") => {}
        other => broken.push(format!(
            "a module that calls its guest kit past a requires should be refused by Verus on that precondition, and it was {other:?}"
        )),
    }
}

/// The install checks' verdict with these tools and a reviewer that passes each module.
fn reviewed(bundle: &[u8], builder: &mut ModuleBuilder) -> VerdictRecord {
    let mut reviewer = PassesAll;
    let steps = ModuleSteps {
        tools: builder,
        reviewer: Some(&mut reviewer),
        stored: &[],
    };
    verdict_with_modules(bundle, Vec::new(), steps)
}

/// What the steps do to a whole bundle: a module's refusal stops the install checks at its step, and the
/// review comes only after it. A rule that rests on what no guard or contract says is refused, as a false claim.
fn through_the_gate(found: &Found, solvers: &str, broken: &mut Vec<String>) {
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: format!("{solvers}/ethos"),
        logos: format!("{solvers}/logos"),
        calculus: format!("{solvers}/cpc/Cpc.eo"),
        scratch: found.built.clone(),
    };
    let bundle = |guard, rule, constraints: &str, source| {
        let more = if constraints.is_empty() { "" } else { SMALL_DEF };
        bundle_of_files(&app_files(guard, rule, constraints, more, source))
    };
    let mut builder = found.builder("gate");

    let whole = bundle(NO_GUARD, "", SMALL, SCORES);
    let admitted = reviewed(&whole, &mut builder);
    if !admitted.is_admitting() {
        broken.push(format!("a bundle whose module proves was refused: {:?}", admitted.refused_at));
    }
    let high = bundle(NO_GUARD, "", SMALL, SCORES_TOO_HIGH);
    let refused = reviewed(&high, &mut builder);
    if refused.is_admitting() || !refused.refused_at.as_deref().is_some_and(|why| why.starts_with(MODULES)) {
        broken.push(format!(
            "a bundle whose module breaks its contract should stop at the modules' step, and it says {:?}",
            refused.refused_at
        ));
    }
    // What the review step made of a bundle is in its record, whatever it was, and reads back the same.
    let mut stored = admitted.clone();
    let reject = ReviewAnswer::Reject {
        reasons: vec!["two\nlines".to_string(), String::new()],
    };
    for refused in [
        ReviewRefusal::Rejected { module: "scorer".to_string() },
        ReviewRefusal::NoReviewerConfigured,
        ReviewRefusal::ReviewerNotReachable { module: "scorer".to_string() },
    ] {
        stored.review.refused = Some(refused);
        stored.review.answers.push(StoredReview {
            module: "scorer".to_string(),
            input_hash: "ab12".to_string(),
            reviewer: "jev model-1\nquestions-1".to_string(),
            answer: reject.clone(),
        });
        let read = stored.text().ok().and_then(|text| VerdictRecord::read(&text));
        if read.as_ref() != Some(&stored) || stored.is_admitting() {
            broken.push(format!("a verdict's review does not read back as it was: {stored:?} and {read:?}"));
        }
    }

    // The admission program's own path: its reviewer is the stand-in (decision 115), which answers only temper-v2's own
    // samples, so past a good proof a module that is none of them goes no further, for want of an answer.
    let unreviewed = verdict_of_a_proposal(&whole, Vec::new(), &tools, &mut builder);
    let unanswered = Some(ReviewRefusal::ReviewerNotReachable {
        module: "scorer".to_string(),
    });
    if unreviewed.review.refused != unanswered || !unreviewed.review.answers.is_empty() || unreviewed.is_admitting() {
        broken.push(format!(
            "the program's path, past a good proof, should stop for want of the stand-in's answer, and it says {:?}: {:?}",
            unreviewed.review, unreviewed.refused_at
        ));
    }

    // On an operator's own machine a list may name more sources by their hashes, and the stand-in passes those too, its
    // version saying it is no review (decision 143, item 10). A line that is no hash refuses the list whole.
    let listed = format!("{}\n", temper_ir::hash::sha256(SCORES.as_bytes()).hex());
    match StandInReviewer::also_passing(&listed) {
        Ok(reviewer) => {
            let modules: &mut dyn ModuleTools = &mut builder;
            let judges = (modules, reviewer, None);
            let passed = verdict_under_the_stand_in(&whole, (Vec::new(), &tools), judges);
            let labelled = passed.review.answers.iter().all(|answer| answer.reviewer.starts_with(NOT_A_REVIEW));
            if !passed.is_admitting() || passed.review.answers.is_empty() || !labelled {
                broken.push(format!(
                    "a source its operator listed should pass the stand-in, labelled as no review, and it says {:?}: {:?}",
                    passed.review, passed.refused_at
                ));
            }
        }
        Err(why) => broken.push(format!("a list of one source's hash was refused: {why:?}")),
    }
    if StandInReviewer::also_passing(&format!("{listed}not a hash\n")).is_ok() || StandInReviewer::also_passing("").is_ok() {
        broken.push("a stand-in's list with a line that is no hash, or with none, was taken".to_string());
    }

    let leans = bundle(NO_GUARD, THE_RULE, NO_CONSTRAINT, SCORES);
    let verdict = verdict_of_a_proposal(&leans, Vec::new(), &tools, &mut builder);
    let rejected = verdict.rules.iter().any(|rule| rule.outcome.is_rejected());
    if verdict.is_admitting() || !rejected || !verdict.refused_at.as_deref().is_some_and(|why| why.starts_with(RULE_VERDICTS)) {
        broken.push(format!(
            "a rule that rests on a score staying under 100, with no guard and no constraint, should get no proof, and it says {:?}: {:?}",
            verdict.rules, verdict.refused_at
        ));
    }
    let guarded = bundle(GUARDED, THE_RULE, NO_CONSTRAINT, SCORES);
    let verdict = verdict_of_a_proposal(&guarded, Vec::new(), &tools, &mut builder);
    if verdict.rules.is_empty() || verdict.rules.iter().any(|rule| rule.outcome.is_rejected()) {
        broken.push(format!(
            "with a guard at the boundary the same rule should have its proof, and it says {:?}: {:?}",
            verdict.rules, verdict.refused_at
        ));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, verus, rustc, macros, built, verus_says_nothing, solvers] = args.as_slice() else {
        eprintln!("49-module-proofs: usage: proofs <verus> <rustc> <macros> <built> <a verus that says nothing> <solvers>");
        return ExitCode::from(2);
    };
    let found = Found {
        verus: verus.clone(),
        rustc: rustc.clone(),
        macros: macros.clone(),
        built: built.clone(),
        // The pinned compiler, beside the solvers on each machine (decision 118): a module that proves is compiled too.
        module_compile: format!("{solvers}/module_compile"),
    };
    let mut broken = Vec::new();
    run(&found, solvers, verus_says_nothing, &mut broken);
    for line in &broken {
        eprintln!("49-module-proofs: {line}");
    }
    if broken.is_empty() {
        println!("49-module-proofs: every module is proved by Verus against its generated contract, with no trust escape");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
