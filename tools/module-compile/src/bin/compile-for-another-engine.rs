//! Compiles a module for an engine no node runs, so `checks/49-module-load` can show what a node does with one. No
//! admission runs this.
//!
//! ```text
//! compile-for-another-engine pin|no-fuel <module> <artefact>
//! ```

use std::process::ExitCode;
use std::{env, fs};

use wasmtime::component::Component;
use wasmtime::{Config, Engine, ModuleVersionStrategy};

fn settings(differs_by: &str) -> Result<Config, String> {
    let mut settings = temper_wasm::engine_settings().map_err(|refused| format!("{refused:?}"))?;
    match differs_by {
        "pin" => {
            settings
                .module_version(ModuleVersionStrategy::Custom("another engine".to_owned()))
                .map_err(|error| error.to_string())?;
        }
        "no-fuel" => {
            settings.consume_fuel(false);
        }
        other => return Err(format!("no difference called {other}")),
    }
    Ok(settings)
}

fn run(differs_by: &str, module: &str, artefact: &str) -> Result<(), String> {
    let engine = Engine::new(&settings(differs_by)?).map_err(|error| error.to_string())?;
    let bytes = fs::read(module).map_err(|error| format!("{module}: {error}"))?;
    let compiled = Component::new(&engine, &bytes)
        .and_then(|component| component.serialize())
        .map_err(|error| error.to_string())?;
    fs::write(artefact, &compiled).map_err(|error| format!("{artefact}: {error}"))?;
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let went = match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [differs_by, module, artefact] => run(differs_by, module, artefact),
        _ => Err("usage: compile-for-another-engine pin|no-fuel <module> <artefact>".to_owned()),
    };
    match went {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("{why}");
            ExitCode::FAILURE
        }
    }
}
