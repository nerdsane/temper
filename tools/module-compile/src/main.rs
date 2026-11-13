use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

use sha2::{Digest, Sha256};
use temper_module_engine::{Form, allowed, engine_settings};
use wasmtime::Engine;
use wasmtime::component::Component;

fn engine() -> Result<Engine, String> {
    let mut settings = engine_settings().map_err(|refused| refused.0)?;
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

/// What a node runs of this module, written beside the verdict under its hash; then the hash and the artefact in hex, a
/// line each, so admission takes the bytes it hands the seed program from this tool's own output and reads no file back.
fn artefact(module: &str, directory: &str) -> Result<(), String> {
    let bytes = compiled(Path::new(module))?;
    let hash = hex_of(&Sha256::digest(&bytes));
    let file = format!("{directory}/{hash}.artefact");
    let hex = hex_of(&bytes);
    fs::write(&file, &hex).map_err(|error| format!("{file}: {error}"))?;
    println!("{hash}\n{hex}");
    Ok(())
}

fn read(form: &str, module: &str) -> Result<(), String> {
    let form = match form {
        "pure" => Form::Pure,
        "calling" => Form::Calling,
        other => return Err(format!("no form called {other}")),
    };
    let bytes = fs::read(module).map_err(|error| format!("{module}: {error}"))?;
    let engine = engine()?;
    let component = Component::new(&engine, &bytes).map_err(|error| format!("not-a-component {error:?}"))?;
    allowed(&engine, form, &component).map_err(|refused| format!("import {}", refused.import))
}

fn constant_of(stem: &str) -> Result<String, String> {
    let name = stem.replace('-', "_");
    let is_a_name = name.starts_with(|letter: char| letter.is_ascii_lowercase())
        && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_');
    if !is_a_name {
        return Err(format!("{stem} makes no name"));
    }
    Ok(name.to_uppercase())
}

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
