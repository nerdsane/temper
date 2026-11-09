//! `checks/49-module-imports` (S-MODULE-01): what a component may import, as the real engine reads it.
//!
//! Each fixture is a real component, in WebAssembly's text form. The script builds this file against the real crates
//! and runs it. Exit 1 is a broken promise, and exit 2 means this fixture could not get as far as asking.

use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::Policy;
use temper_ir::values::{Name, Type};
use temper_wasm::imports::ImportRefused;
use temper_wasm::{LoadRefused, ModuleHost};

const DEBUG_ONLY: &str = r#"(component
    (import "debug-message" (func (param "message" (list u8)) (result bool))))"#;
const NOTHING: &str = "(component)";

/// Each import a v1 module could reach, or a pure module may not have, by what it stands for.
const REFUSED_OF_EVERY_FORM: [(&str, &str, &str); 8] = [
    (
        "an outside call around the door",
        "http-call",
        r#"(component (import "http-call" (func (param "url" string) (result string))))"#,
    ),
    (
        "a clock",
        "wasi:clocks/wall-clock@0.2.0",
        r#"(component (import "wasi:clocks/wall-clock@0.2.0" (instance)))"#,
    ),
    (
        "randomness",
        "wasi:random/random@0.2.0",
        r#"(component (import "wasi:random/random@0.2.0" (instance)))"#,
    ),
    (
        "a file",
        "wasi:filesystem/types@0.2.0",
        r#"(component (import "wasi:filesystem/types@0.2.0" (instance)))"#,
    ),
    ("a secret", "read-secret", r#"(component (import "read-secret" (func (result string))))"#),
    ("a move", "dispatch-move", r#"(component (import "dispatch-move" (func (param "action" string))))"#),
    (
        "debug-message of another type",
        "debug-message",
        r#"(component (import "debug-message" (func (param "message" string))))"#,
    ),
    ("debug-message as no function", "debug-message", r#"(component (import "debug-message" (instance)))"#),
];
const IMPORTS_THE_DOOR: &str = r#"(component (import "door-call" (func (param "request" (list u8)) (result (list u8)))))"#;
const UNUSED_BESIDE_DEBUG: &str = r#"(component
    (import "debug-message" (func (param "message" (list u8)) (result bool)))
    (import "http-call" (func (param "url" string) (result string))))"#;
const A_CORE_MODULE: &str = "(module)";
const NOT_WEBASSEMBLY: &str = "\u{1}\u{2}\u{3}";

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
        doors: vec![],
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

fn contract(form: ModuleForm) -> ModuleContract {
    ModuleContract {
        name: name("a_module"),
        source_hash: vec![],
        form,
        input: Type::Int,
        answer: Type::Int,
        constraints: vec![],
    }
}

fn pure() -> ModuleContract {
    contract(ModuleForm::Pure)
}

fn calling() -> ModuleContract {
    contract(ModuleForm::Calling {
        destinations: vec![name("a_destination")],
    })
}

/// Admission's reading of this component, and the host's loading of it, each refuse it for this import.
fn refused_for(host: &ModuleHost, module: &ModuleContract, what: &str, import: &str, text: &str, broken: &mut Vec<String>) {
    let wanted = LoadRefused::Import(ImportRefused {
        import: import.to_owned(),
    });
    match host.read(module, text.as_bytes()) {
        Err(refused) if refused == wanted => {}
        Err(refused) => broken.push(format!("{what}: wanted {wanted:?}, and admission said {refused:?}")),
        Ok(_) => broken.push(format!("{what}: admission took a module that imports {import}")),
    }
    match host.load(&an_app(), module, text.as_bytes()) {
        Err(refused) if refused == wanted => {}
        Err(refused) => broken.push(format!("{what}: wanted {wanted:?}, and the host said {refused:?}")),
        Ok(_) => broken.push(format!("{what}: the host loaded a module that imports {import}")),
    }
}

fn run(host: &ModuleHost, broken: &mut Vec<String>) {
    for (module, form) in [(pure(), "pure"), (calling(), "calling")] {
        for (what, import, text) in REFUSED_OF_EVERY_FORM {
            refused_for(host, &module, &format!("{what}, of a {form} module"), import, text, broken);
        }
        let beside = format!("an import beside debug-message, of a {form} module");
        refused_for(host, &module, &beside, "http-call", UNUSED_BESIDE_DEBUG, broken);
        for (what, text) in [("only debug-message", DEBUG_ONLY), ("no import", NOTHING)] {
            if let Err(refused) = host.read(&module, text.as_bytes()) {
                broken.push(format!("a {form} module with {what} was refused: {refused:?}"));
            }
        }
        for (what, text) in [("a core module", A_CORE_MODULE), ("bytes that are no WebAssembly", NOT_WEBASSEMBLY)] {
            match host.read(&module, text.as_bytes()) {
                Err(LoadRefused::NotAComponent(_)) => {}
                other => broken.push(format!("{what} as a {form} module: {:?}", other.map(|_| "taken"))),
            }
        }
    }
    refused_for(host, &pure(), "a pure module with the door's function", "door-call", IMPORTS_THE_DOOR, broken);
    if let Err(refused) = host.read(&calling(), IMPORTS_THE_DOOR.as_bytes()) {
        broken.push(format!("a calling module with the door's function was refused: {refused:?}"));
    }
    // Admission's rule lets a calling module name the door, and this host still has no such function to link. The
    // runner that has one is S-MODULE-11's.
    match host.load(&an_app(), &calling(), IMPORTS_THE_DOOR.as_bytes()) {
        Err(LoadRefused::NotLinked(_)) => {}
        other => broken.push(format!("a door with no runner: {:?}", other.map(|_| "loaded"))),
    }
    if let Err(refused) = host.load(&an_app(), &pure(), DEBUG_ONLY.as_bytes()) {
        broken.push(format!("the host would not load a module with only debug-message: {refused:?}"));
    }
}

fn main() -> ExitCode {
    let host = match ModuleHost::new() {
        Ok(host) => host,
        Err(stopped) => {
            eprintln!("49-module-imports: no engine to ask: {stopped:?}");
            return ExitCode::from(2);
        }
    };
    let mut broken = Vec::new();
    run(&host, &mut broken);
    for line in &broken {
        eprintln!("49-module-imports: {line}");
    }
    if broken.is_empty() {
        println!("49-module-imports: a module imports only what its form may");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
