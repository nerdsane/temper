//! Admission's compiler of modules (S-MODULE-03), and its reading of what one imports (S-MODULE-01). A program of its own,
//! outside serving and outside the root workspace: see its manifest.
//!
//! ```text
//! temper-module-compile compile <module> <artefact>     prints the artefact's hash, for a verdict to name
//! temper-module-compile artefact <module> <directory>    writes it there as `<hash>.artefact`, in hex, and prints the hash
//! temper-module-compile read pure|calling <module>      exit 1 and `import <name>` if it may not import that
//! temper-module-compile fixtures <directory>            prints the Rust source of each `.wat` there, compiled
//! ```
//!
//! A module is a component, as bytes or in WebAssembly's text form. The one build from Rust that makes them is
//! S-MODULE-03's unit, and it calls this on what it builds.

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use sha2::{Digest, Sha256};
use temper_module_engine::{Form, allowed, engine_settings};
use wasmtime::Engine;
use wasmtime::component::Component;

/// The engine a module compiles under: what it shares with the engine that runs it, and what only a compiler reads.
fn engine() -> Result<Engine, String> {
    let mut settings = engine_settings()?;
    settings.cranelift_nan_canonicalization(true);
    Engine::new(&settings).map_err(|error| error.to_string())
}

fn hex_of(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

/// What a module's bytes compile to, as a node's engine loads it.
fn compiled(module: &Path) -> Result<Vec<u8>, String> {
    let bytes = fs::read(module).map_err(|error| format!("{}: {error}", module.display()))?;
    let engine = engine()?;
    let component = Component::new(&engine, &bytes).map_err(|error| format!("not-a-component {error:?}"))?;
    component.serialize().map_err(|error| error.to_string())
}

fn compile(module: &str, artefact: &str) -> Result<(), String> {
    let bytes = compiled(Path::new(module))?;
    fs::write(artefact, &bytes).map_err(|error| format!("{artefact}: {error}"))?;
    println!("{}", hex_of(&Sha256::digest(&bytes)));
    Ok(())
}

/// What a node reads of a module: what it compiles to, as hex text, in a file named by its hash, since a node reads text.
fn artefact(module: &str, directory: &str) -> Result<(), String> {
    let bytes = compiled(Path::new(module))?;
    let hash = hex_of(&Sha256::digest(&bytes));
    let file = format!("{directory}/{hash}.artefact");
    fs::write(&file, hex_of(&bytes)).map_err(|error| format!("{file}: {error}"))?;
    println!("{hash}");
    Ok(())
}

fn read(form: &str, module: &str) -> Result<(), String> {
    let form = match form {
        "pure" => ModuleForm::Pure,
        "calling" => ModuleForm::Calling {
            destinations: Vec::new(),
        },
        other => return Err(format!("no form called {other}")),
    };
    let bytes = fs::read(module).map_err(|error| format!("{module}: {error}"))?;
    let engine = engine()?;
    let component = Component::new(&engine, &bytes).map_err(|error| format!("not-a-component {error:?}"))?;
    allowed(&engine, form, &component).map_err(|refused| format!("import {}", refused.import))
}

/// A Rust constant's name for a fixture's file.
fn constant_of(stem: &str) -> Result<String, String> {
    let name = stem.replace('-', "_");
    let is_a_name = name.starts_with(|letter: char| letter.is_ascii_lowercase())
        && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_');
    if !is_a_name {
        return Err(format!("{stem} makes no name"));
    }
    Ok(name.to_uppercase())
}

/// Each `.wat` here, in order of name, as the hex of what it compiles to: the file a simulator's scenarios read, which can
/// take no compiler and no file. `checks/49-module-load` holds it to what this prints.
fn fixtures(directory: &str) -> Result<(), String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory).map_err(|error| format!("{directory}: {error}"))? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.extension().is_some_and(|extension| extension == "wat") {
            files.push(path);
        }
    }
    files.sort();
    println!(
        "//! What each `.wat` in this directory compiles to, as hex. Written by `temper-module-compile fixtures`, and"
    );
    println!(
        "//! `checks/49-module-load` fails if it is not what that writes. A scenario takes no compiler, since nothing"
    );
    println!("//! in the root workspace links one, and reads no file.");
    for path in files {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
        println!(
            "\npub const {}: &str = \"{}\";",
            constant_of(stem)?,
            hex_of(&compiled(&path)?)
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let went = match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["compile", module, artefact] => compile(module, artefact),
        ["artefact", module, directory] => artefact(module, directory),
        ["read", form, module] => read(form, module),
        ["fixtures", directory] => fixtures(directory),
        _ => Err(
            "usage: temper-module-compile compile <module> <artefact> | read <form> <module> | fixtures <directory>"
                .to_owned(),
        ),
    };
    match went {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("{why}");
            ExitCode::FAILURE
        }
    }
}
