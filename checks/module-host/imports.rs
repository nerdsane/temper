//! `checks/49-module-imports` (S-MODULE-01): what a component may import, as the node's engine reads it.
//!
//! Each fixture is an actual component, in WebAssembly's text form. The script builds this file against v2's crates
//! and runs it. Exit 1 is a broken promise, and exit 2 means this fixture could not get as far as asking.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::kinds::policy::Policy;
use temper_ir::values::{Name, Type};
use temper_wasm::imports::ImportRefused;
use temper_wasm::{LoadRefused, LoadedModule, ModuleHost};

#[path = "compiled.rs"]
mod compiled;

use compiled::{Compiler, Read};

const DEBUG_ONLY: &str = r#"(component
    (import "debug-message" (func (param "message" (list u8)) (result bool))))"#;
const NOTHING: &str = "(component)";

/// Each import a v1 module could reach, or a pure module may not have, by what it stands for.
const REFUSED_OF_EVERY_FORM: [(&str, &str, &str); 8] = [
    (
        "an outside call around the egress adapter",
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
const IMPORTS_EGRESS_CALL: &str = r#"(component (import "egress-call" (func (param "request" (list u8)) (result (list u8)))))"#;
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

/// What admission compiled of this component, loaded on a node's engine.
fn loaded(host: &ModuleHost, compiler: &Compiler, module: &ModuleContract, text: &str) -> Result<LoadedModule, LoadRefused> {
    let artefact = compiler.compile(text.as_bytes());
    host.load(&an_app(), module, &artefact.named, &artefact.bytes)
}

/// Admission's reading of this component, and the host's loading of what it compiles to, each refuse it for this import.
fn refused_for(
    (host, compiler): (&ModuleHost, &Compiler),
    module: &ModuleContract,
    what: &str,
    import: &str,
    text: &str,
    broken: &mut Vec<String>,
) {
    match compiler.read(&module.form, text.as_bytes()) {
        Read::Refused(refused) if refused == import => {}
        Read::Refused(refused) => broken.push(format!("{what}: wanted {import}, and admission refused {refused}")),
        Read::NotAComponent(why) => broken.push(format!("{what}: admission could not read it: {why}")),
        Read::Taken => broken.push(format!("{what}: admission took a module that imports {import}")),
    }
    let wanted = LoadRefused::Import(ImportRefused {
        import: import.to_owned(),
    });
    match loaded(host, compiler, module, text) {
        Err(refused) if refused == wanted => {}
        Err(refused) => broken.push(format!("{what}: wanted {wanted:?}, and the host said {refused:?}")),
        Ok(_) => broken.push(format!("{what}: the host loaded a module that imports {import}")),
    }
}

fn run(both: (&ModuleHost, &Compiler), broken: &mut Vec<String>) {
    let (host, compiler) = both;
    for (module, form) in [(pure(), "pure"), (calling(), "calling")] {
        for (what, import, text) in REFUSED_OF_EVERY_FORM {
            refused_for(both, &module, &format!("{what}, of a {form} module"), import, text, broken);
        }
        let beside = format!("an import beside debug-message, of a {form} module");
        refused_for(both, &module, &beside, "http-call", UNUSED_BESIDE_DEBUG, broken);
        for (what, text) in [("only debug-message", DEBUG_ONLY), ("no import", NOTHING)] {
            let read = compiler.read(&module.form, text.as_bytes());
            if read != Read::Taken {
                broken.push(format!("a {form} module with {what} was refused: {read:?}"));
            }
        }
        for (what, text) in [("a core module", A_CORE_MODULE), ("bytes that are no WebAssembly", NOT_WEBASSEMBLY)] {
            match compiler.read(&module.form, text.as_bytes()) {
                Read::NotAComponent(_) => {}
                other => broken.push(format!("{what} as a {form} module: {other:?}")),
            }
        }
    }
    refused_for(both, &pure(), "a pure module with the egress adapter's function", "egress-call", IMPORTS_EGRESS_CALL, broken);
    let read = compiler.read(&calling().form, IMPORTS_EGRESS_CALL.as_bytes());
    if read != Read::Taken {
        broken.push(format!("a calling module with the egress adapter's function was refused: {read:?}"));
    }
    // Admission's rule lets a calling module name the egress adapter, and this host still has no such function to link. The
    // runner that has one is S-MODULE-11's.
    match loaded(host, compiler, &calling(), IMPORTS_EGRESS_CALL) {
        Err(LoadRefused::NotLinked(_)) => {}
        other => broken.push(format!("an egress adapter with no runner: {:?}", other.map(|_| "loaded"))),
    }
    if let Err(refused) = loaded(host, compiler, &pure(), DEBUG_ONLY) {
        broken.push(format!("the host would not load a module with only debug-message: {refused:?}"));
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().collect();
    let [_, program, built] = arguments.as_slice() else {
        eprintln!("49-module-imports: usage: imports <the program that compiles> <a directory to write in>");
        return ExitCode::from(2);
    };
    let host = match ModuleHost::new() {
        Ok(host) => host,
        Err(stopped) => {
            eprintln!("49-module-imports: no engine to ask: {stopped:?}");
            return ExitCode::from(2);
        }
    };
    let compiler = Compiler::new(PathBuf::from(program), Path::new(built));
    let mut broken = Vec::new();
    run((&host, &compiler), &mut broken);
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
