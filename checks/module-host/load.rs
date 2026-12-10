//! `checks/49-module-load` (C-15): a node loads exactly what a verdict named by hash, and only what its own engine can run.
//!
//! The script builds this file against v2's crates and hands it the production program that compiles. Exit 1 is a
//! broken promise, and exit 2 means this fixture could not get as far as asking.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, exit};
use std::{env, fs};

use temper_ir::hash::{Hash, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::Policy;
use temper_ir::values::{Int, Name, Type, Value};
use temper_kernel::module_call::{DeclaredInputs, Given};
use temper_wasm::{LoadRefused, ModuleHost};

#[path = "compiled.rs"]
mod compiled;

use compiled::Compiler;

/// `call: func(input: s64) -> option<s64>`, which answers what it was given.
const ECHOES: &str = r#"(component
    (core module $m
        (memory (export "memory") 1)
        (func (export "call") (param $input i64) (result i32)
            (i32.store8 (i32.const 0) (i32.const 1))
            (i64.store (i32.const 8) (local.get $input))
            (i32.const 0)))
    (core instance $i (instantiate $m))
    (func (export "call") (param "input" s64) (result (option s64))
        (canon lift (core func $i "call") (memory (core memory $i "memory")))))"#;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name in this fixture is a name")
}

fn an_app() -> App {
    App {
        records: vec![],
        actions: vec![],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![],
        },
        limits: vec![],
    }
}

fn contract() -> ModuleContract {
    ModuleContract {
        name: name("echoes"),
        source_hash: vec![],
        form: ModuleForm::Pure,
        input: Type::Int,
        answer: Type::Int,
        constraints: vec![],
    }
}

fn input() -> DeclaredInputs {
    let given = [(name("echoes"), Given::Built(Value::Int(Int::from_i128(7))))];
    DeclaredInputs::gather(&contract(), &given.into_iter().collect()).expect("an int is an int")
}

/// What this other engine compiles the module to, under the hash of what it wrote.
fn from_another_engine(program: &Path, differs_by: &str, built: &Path) -> (Vec<u8>, Hash) {
    let (module, artefact) = (built.join("echoes.wat"), built.join(format!("echoes-{differs_by}.cwasm")));
    let wrote = fs::write(&module, ECHOES);
    let ran = wrote.and_then(|()| Command::new(program).args([differs_by]).arg(&module).arg(&artefact).status());
    match ran {
        Ok(status) if status.success() => {}
        other => {
            eprintln!("49-module-load: the other engine did not compile: {other:?}");
            exit(2);
        }
    }
    let bytes = fs::read(&artefact).unwrap_or_else(|why| {
        eprintln!("49-module-load: {why}");
        exit(2);
    });
    let named = sha256(&bytes);
    (bytes, named)
}

fn run(host: &ModuleHost, compiler: &Compiler, other: &Path, built: &Path, broken: &mut Vec<String>) {
    let (app, module) = (an_app(), contract());
    let artefact = compiler.compile(ECHOES.as_bytes());

    // What the program compiled loads under the hash it printed, and answers.
    match host.load(&app, &module, &artefact.named, &artefact.bytes) {
        Ok(loaded) => {
            let report = loaded.call(&input());
            if report.ended != Ok(Some(Value::Int(Int::from_i128(7)))) {
                broken.push(format!("what the program compiled loaded and answered {:?}", report.ended));
            }
        }
        Err(refused) => broken.push(format!("what the program compiled was refused: {refused:?}")),
    }

    // One module, one artefact, so a verdict's hash can be worked out again from the module.
    let again = compiler.compile(ECHOES.as_bytes());
    if again.bytes != artefact.bytes {
        broken.push("one module compiled to two artefacts".to_owned());
    }

    // One changed byte, wherever it is, under the hash it had: nothing reads it.
    let places = [0, artefact.bytes.len() / 2, artefact.bytes.len() - 1];
    for place in places {
        let mut changed = artefact.bytes.clone();
        changed[place] ^= 1;
        match host.load(&app, &module, &artefact.named, &changed) {
            Err(LoadRefused::NotWhatWasNamed) => {}
            other => broken.push(format!(
                "an artefact with byte {place} changed: {:?}",
                other.map(|_| "loaded")
            )),
        }
    }

    // Bytes a verdict did not name: another artefact's hash, and no hash that means anything.
    let elsewhere = compiler.compile(ECHOES.replace("(i32.const 1)", "(i32.const 1) (nop)").as_bytes());
    for named in [elsewhere.named, Hash([0; 32])] {
        match host.load(&app, &module, &named, &artefact.bytes) {
            Err(LoadRefused::NotWhatWasNamed) => {}
            other => broken.push(format!("an artefact under a hash not its own: {:?}", other.map(|_| "loaded"))),
        }
    }

    // Another engine's, under its own true hash, so only the engine can tell.
    for differs_by in ["pin", "no-fuel"] {
        let (bytes, named) = from_another_engine(other, differs_by, built);
        match host.load(&app, &module, &named, &bytes) {
            Err(LoadRefused::WrongEngine(_)) => {}
            other => broken.push(format!(
                "an artefact from an engine with another {differs_by}: {:?}",
                other.map(|_| "loaded")
            )),
        }
    }

    // Bytes that are no module, under their own true hash.
    for bytes in [b"no module at all".to_vec(), artefact.bytes[..artefact.bytes.len() / 2].to_vec()] {
        let named = sha256(&bytes);
        match host.load(&app, &module, &named, &bytes) {
            Err(LoadRefused::WrongEngine(_)) => {}
            other => broken.push(format!("bytes that are no module: {:?}", other.map(|_| "loaded"))),
        }
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().collect();
    let [_, program, other, built] = arguments.as_slice() else {
        eprintln!("49-module-load: usage: load <the program that compiles> <the other engine's> <a directory to write in>");
        return ExitCode::from(2);
    };
    let host = match ModuleHost::new() {
        Ok(host) => host,
        Err(stopped) => {
            eprintln!("49-module-load: no engine to ask: {stopped:?}");
            return ExitCode::from(2);
        }
    };
    let compiler = Compiler::new(PathBuf::from(program), Path::new(built));
    let mut broken = Vec::new();
    run(&host, &compiler, Path::new(other), Path::new(built), &mut broken);
    for line in &broken {
        eprintln!("49-module-load: {line}");
    }
    if broken.is_empty() {
        println!("49-module-load: a node loads what a verdict named, and only what its own engine can run");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
