//! `checks/49-module-build` (S-MODULE-03), through the real build step, the pinned rustc and the real engine. Exit 1 is a
//! broken rule, and exit 2 means this could not run.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

#[path = "common.rs"]
mod common;
#[path = "../module-host/compiled.rs"]
mod compiled;

use common::{Found, app_files, name, pure_contract};
use compiled::{Compiler, Read};
use temper_admission::modules::{BUILT_IN_MODULES, build_file, built_module_path};
use temper_check::gate::{ModuleTools, PARSE, bundle_of_files, verdict_on};
use temper_check::loader::{BundleFile, LoadRefusal, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::hash::sha256;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::module_call::{DeclaredInputs, Given};
use temper_wasm::ModuleHost;

/// What a module's interface can hold, all of it through one call.
const EVERY_SHAPE: &str = r#"
pub fn call(input: Input) -> (answer: Option<Answer>) {
    let Input { note, numbers, phase } = input;
    let mut message: Vec<u8> = Vec::new();
    message.push(104);
    message.push(105);
    let seen = debug_message(message.as_slice());
    let (state, total) = match phase {
        Input_phase::Closed(held) => (Answer_state::Ended(held), 7),
        Input_phase::Open => (Answer_state::Going, 0),
    };
    Some(Answer { items: numbers, label: note, seen, state, total })
}
"#;

fn record(fields: Vec<(&str, Type)>) -> Type {
    let held: BTreeMap<Name, Type> = fields.into_iter().map(|(field, ty)| (name(field), ty)).collect();
    Type::Record(held.into())
}

fn sum(cases: Vec<(&str, Option<Type>)>) -> Type {
    let held: BTreeMap<Name, Option<Type>> = cases.into_iter().map(|(case, ty)| (name(case), ty)).collect();
    Type::Sum(held.into())
}

fn every_shape(source: &str) -> ModuleContract {
    let input = record(vec![
        ("note", Type::Text),
        ("numbers", Type::List(Box::new(Type::Int))),
        ("phase", sum(vec![("Closed", Some(Type::Int)), ("Open", None)])),
    ]);
    let answer = record(vec![
        ("items", Type::List(Box::new(Type::Int))),
        ("label", Type::Text),
        ("seen", Type::Bool),
        ("state", sum(vec![("Ended", Some(Type::Int)), ("Going", None)])),
        ("total", Type::Int),
    ]);
    pure_contract("every_shape", source, input, answer)
}

fn int(number: i128) -> Value {
    Value::Int(Int::from_i128(number))
}

fn built_bytes(store: &str, found: &Found, contract: &ModuleContract) -> Result<Vec<u8>, String> {
    let path = built_module_path(&format!("{}/stores/{store}", found.built), contract);
    fs::read(&path).map_err(|why| format!("{path}: {why}"))
}

/// A build from the real source runs through the real host, with what it answers being what its source says.
fn runs_as_it_says(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    let contract = every_shape(EVERY_SHAPE);
    found.builder("first").prove_and_build(&contract, EVERY_SHAPE)?;
    let first = built_bytes("first", found, &contract)?;
    // A clean store, by another path: the same source and toolchain come to the same bytes.
    found.builder("somewhere/else/second").prove_and_build(&contract, EVERY_SHAPE)?;
    let second = built_bytes("somewhere/else/second", found, &contract)?;
    if first != second {
        broken.push(format!(
            "one source built twice gave {} and {}, so a rebuild can't show what was shipped",
            sha256(&first).hex(),
            sha256(&second).hex()
        ));
    }
    let changed = format!("{EVERY_SHAPE}// and a line more\nfn more() -> (made: i64) {{ 2 }}\n");
    let other = every_shape(&changed);
    found.builder("third").prove_and_build(&other, &changed)?;
    if built_bytes("third", found, &other)? == first {
        broken.push("another source built to the same bytes, so what was built isn't its source".to_string());
    }

    let host = ModuleHost::new().map_err(|why| format!("{why:?}"))?;
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let source = "pub fn call(input: Input) -> Option<Answer> { None }\n";
    let app = load(&app_files("true", "", "", "", source), &ceilings)
        .map_err(|why| format!("the fixture app did not load: {why:?}"))?
        .ir;
    // What admission's reading of a module says of one built from Rust, whatever it calls: its one import is allowed.
    let read = compiler.read(&ModuleForm::Pure, &first);
    if read != Read::Taken {
        broken.push(format!("a module built from Rust reads as {read:?}"));
    }
    let compiled = compiler.compile(&first);
    let module = host
        .load(&app, &contract, &compiled.named, &compiled.bytes)
        .map_err(|why| format!("a module built from Rust did not load: {why:?}"))?;
    let given: BTreeMap<Name, Given<'_>> = [
        (name("note"), Given::Built(Value::Text("written down".into()))),
        (name("numbers"), Given::Built(Value::List(vec![int(4), int(5), int(6)]))),
        (
            name("phase"),
            Given::Built(Value::Sum {
                variant: name("Closed"),
                payload: Some(Box::new(int(9))),
            }),
        ),
    ]
    .into();
    let inputs = DeclaredInputs::gather(&contract, &given).map_err(|why| format!("{why:?}"))?;
    let report = module.call(&inputs);
    let Ok(Some(Value::Record(answer))) = &report.ended else {
        broken.push(format!("a module built from Rust answered {:?}", report.ended));
        return Ok(());
    };
    let held = |field: &str| answer.iter().find(|(named, _)| named.as_str() == field).map(|(_, value)| value.clone());
    let as_expected = [
        ("label", Value::Text("written down".into())),
        ("items", Value::List(vec![int(4), int(5), int(6)])),
        ("seen", Value::Bool(true)),
        ("total", int(7)),
        (
            "state",
            Value::Sum {
                variant: name("Ended"),
                payload: Some(Box::new(int(9))),
            },
        ),
    ];
    for (field, expected) in as_expected {
        if held(field).as_ref() != Some(&expected) {
            broken.push(format!("a built module's {field} came to {:?}, not {expected:?}", held(field)));
        }
    }
    if report.debug.messages() != [b"hi".to_vec()] {
        broken.push(format!("its one debug message came to {:?}", report.debug.messages()));
    }
    Ok(())
}

/// What can't be taken from elsewhere: a binary in a bundle, a crate past the allowlist, or a build of what did not prove.
fn nothing_else_builds(found: &Found, broken: &mut Vec<String>) {
    let mut builder = found.builder("refused");
    for (what, source) in [
        ("a crate outside the vendored allowlist", "use serde_json::Value;\npub fn call(input: Input) -> (answer: Option<Answer>) { None }\n"),
        ("the standard library's reach", "pub fn call(input: Input) -> (answer: Option<Answer>) { let _ = std::fs::read(\"x\"); None }\n"),
        ("a crate brought in by name", "extern crate serde_json;\npub fn call(input: Input) -> (answer: Option<Answer>) { None }\n"),
    ] {
        let contract = pure_contract("reaches", source, Type::Int, Type::Int);
        if builder.prove_and_build(&contract, source).is_ok() {
            broken.push(format!("a module built with {what}"));
        }
        if built_bytes("refused", found, &contract).is_ok() {
            broken.push(format!("a module with {what} left a binary behind"));
        }
    }

    // What Verus refused is never built, so no binary is ever of a source no proof covers.
    let forbidden = "pub fn call(input: Input) -> (answer: Option<Answer>)\n    ensures answer matches Some(a) ==> a < 0,\n{\n    Some(1)\n}\n";
    let mut contract = pure_contract("unproved", forbidden, Type::Int, Type::Int);
    contract.constraints.push(temper_ir::kinds::module::Constraint {
        answer: name("score"),
        holds: temper_ir::kinds::expr::Expr::Binary(
            temper_ir::kinds::expr::BinaryOp::Less,
            Box::new(temper_ir::kinds::expr::Expr::Bound(name("score"))),
            Box::new(temper_ir::kinds::expr::Expr::Literal(int(0))),
        ),
        must_never_fail: true,
    });
    if builder.prove_and_build(&contract, forbidden).is_ok() || built_bytes("refused", found, &contract).is_ok() {
        broken.push("a source Verus did not prove left a binary".to_string());
    }

    // The source that was given is the one built.
    let contract = every_shape(EVERY_SHAPE);
    match build_file(&contract, EVERY_SHAPE) {
        Ok(text) if text.contains(EVERY_SHAPE) => {}
        other => broken.push(format!("what rustc reads does not hold the bundle's source: {other:?}")),
    }

    // A bundle holds source: a compiled module in one is refused, and so is one under a source's name.
    let spec = app_files("true", "", "", "", "pub fn call(input: Input) -> Option<Answer> { None }\n");
    let mut with_binary = spec.clone();
    with_binary.push(BundleFile {
        path: "scorer.wasm".to_string(),
        text: "\0asm".to_string(),
    });
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    if !matches!(load(&with_binary, &ceilings), Err(LoadRefusal::NotOfABundle { .. })) {
        broken.push("the loader took a compiled module out of a bundle".to_string());
    }
    let refused = verdict_on(&bundle_of_files(&with_binary), Vec::new());
    if !refused.refused_at.as_deref().is_some_and(|why| why.starts_with(PARSE)) {
        broken.push(format!("the gate took a compiled module out of a bundle: {:?}", refused.refused_at));
    }
    let raw = b"temper-bundle\nscorer.rs 8\n\0asm\xff\xff\xff\xff\n".to_vec();
    if verdict_on(&raw, Vec::new()).is_admitting() {
        broken.push("the gate took bytes that aren't text as a module's source".to_string());
    }
}

/// Every built-in rebuilt from source in a clean store must come to what ships.
fn built_ins_are_their_source(found: &Found, broken: &mut Vec<String>) -> Result<(), String> {
    for one in BUILT_IN_MODULES {
        let contract = (one.contract)();
        let store = format!("built-in-{}", contract.name.as_str());
        found.builder(&store).prove_and_build(&contract, one.source)?;
        let rebuilt = sha256(&built_bytes(&store, found, &contract)?).hex();
        if rebuilt != one.shipped {
            broken.push(format!(
                "the built-in {} rebuilt from source is {rebuilt}, and what ships is {}",
                contract.name.as_str(),
                one.shipped
            ));
        }
    }
    Ok(())
}

/// The repository holds no compiled module, and what serves links no compiler or builder of one.
fn none_in_the_tree(broken: &mut Vec<String>) -> Result<(), String> {
    let listed = Command::new("git").args(["ls-files", "-z"]).output().map_err(|why| format!("git: {why}"))?;
    if !listed.status.success() {
        return Err("git ls-files did not run".to_string());
    }
    let files = String::from_utf8_lossy(&listed.stdout).into_owned();
    let mut read = 0;
    for file in files.split('\0').filter(|file| !file.is_empty()) {
        let Ok(bytes) = fs::read(file) else {
            continue;
        };
        read += 1;
        if file.ends_with(".wasm") || bytes.starts_with(b"\0asm") {
            broken.push(format!("{file} is a compiled module in the repository"));
        }
    }
    if read == 0 {
        return Err("git listed no file, so this read nothing".to_string());
    }
    let graph = Command::new("cargo")
        .args(["tree", "--locked", "-p", "temper-serve", "-e", "normal", "--prefix", "none"])
        .output()
        .map_err(|why| format!("cargo tree: {why}"))?;
    if !graph.status.success() {
        return Err(format!("cargo tree: {}", String::from_utf8_lossy(&graph.stderr)));
    }
    let said = String::from_utf8_lossy(&graph.stdout);
    if !said.contains("temper-serve") {
        return Err("cargo tree of the serving crate held nothing, so this read nothing".to_string());
    }
    for builder in ["temper-admission", "temper-check", "verus_builtin"] {
        if said.lines().any(|line| line.starts_with(builder)) {
            broken.push(format!("what serves links {builder}, so a module could be built on the request path"));
        }
    }
    Ok(())
}

fn run(found: &Found, compiler: &Compiler, broken: &mut Vec<String>) -> Result<(), String> {
    runs_as_it_says(found, compiler, broken)?;
    nothing_else_builds(found, broken);
    built_ins_are_their_source(found, broken)?;
    none_in_the_tree(broken)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, verus, rustc, macros, built, compile] = args.as_slice() else {
        eprintln!("49-module-build: usage: build <verus> <rustc> <macros> <built> <the program that compiles>");
        return ExitCode::from(2);
    };
    let found = Found {
        verus: verus.clone(),
        rustc: rustc.clone(),
        macros: macros.clone(),
        built: built.clone(),
        module_compile: compile.clone(),
    };
    let mut broken = Vec::new();
    let compiler = Compiler::new(compile.into(), Path::new(built));
    if let Err(why) = run(&found, &compiler, &mut broken) {
        eprintln!("49-module-build: this could not run: {why}");
        for line in &broken {
            eprintln!("49-module-build: {line}");
        }
        return if broken.is_empty() { ExitCode::from(2) } else { ExitCode::from(1) };
    }
    for line in &broken {
        eprintln!("49-module-build: {line}");
    }
    if broken.is_empty() {
        println!("49-module-build: each module builds from its proved source to one binary, and from nowhere else");
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
