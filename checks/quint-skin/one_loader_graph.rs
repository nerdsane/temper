//! `checks/49-one-loader`, first half (S-IR-01): who can reach a skin, from cargo's own graph.
//!
//! Every tool—admission, checks, serving, and simulation—reads a bundle only through the one pure loader crate
//! (`temper-load`). So of every crate in the workspace, whatever its class, `temper-load` alone depends directly on
//! the skin (`temper-quint`), `temper-quint` alone depends directly on its parser (`temper-quint-parser`), and inside
//! `temper-load`, one file names the skin and calls its reader once.
//!
//! The script builds this file alone, as a program.

use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, finish, scans, workspace};

const SKIN: &str = "temper-quint";
const PARSER: &str = "temper-quint-parser";
const LOADER: &str = "temper-load";
const CHECKING: &str = "temper-check";
const ADMISSION: &str = "temper-admission";
/// The one file of the loader crate that calls a skin.
const THE_LOADER: &str = "crates/temper-load/src/loader.rs";
/// The skin's reader. `load` is the one call, and with its import that is two words: a second way in is a third.
const THE_READER: &str = "read_spec";
const WORDS_OF_ONE_CALL: usize = 2;

fn main() -> ExitCode {
    finish("one-loader", check())
}

fn check() -> Result<Vec<String>> {
    let ws = workspace()?;
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for package in metadata.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default().to_string();
        let deps = package.get("dependencies").arr();
        let local = deps.iter().filter(|dep| dep.get("path").str().is_some());
        uses.insert(name, local.map(|dep| dep.get("name").str().unwrap_or_default().to_string()).collect());
    }
    let mut broken = Vec::new();
    for skin in [SKIN, PARSER, LOADER] {
        if !uses.contains_key(skin) {
            return Err(format!("{skin} is not in the workspace, so there is nothing to read"));
        }
    }
    if !uses.get(SKIN).is_some_and(|deps| deps.contains(PARSER)) {
        broken.push(format!("{SKIN} does not read through {PARSER}, the one parser"));
    }
    if !uses.get(LOADER).is_some_and(|deps| deps.contains(SKIN)) {
        broken.push(format!("{LOADER} does not call {SKIN}, so nothing loads a bundle"));
    }
    if !uses.get(CHECKING).is_some_and(|deps| deps.contains(LOADER)) {
        broken.push(format!("{CHECKING} does not reach {LOADER}"));
    }
    if !uses.get(ADMISSION).is_some_and(|deps| deps.contains(CHECKING)) {
        broken.push(format!("{ADMISSION} does not reach the loader"));
    }
    // Every crate, since a crate's class says nothing of what it reads a bundle with.
    for name in uses.keys().map(String::as_str) {
        if uses.get(name).is_some_and(|deps| deps.contains(SKIN)) && name != LOADER {
            broken.push(format!("{name} depends on {SKIN}: only {LOADER} calls a skin"));
        }
        if uses.get(name).is_some_and(|deps| deps.contains(PARSER)) && name != SKIN {
            broken.push(format!("{name} depends on {PARSER}: only the skin reads through its parser"));
        }
    }
    let loader = ws.crates.iter().find(|member| member.name == LOADER);
    let Some(loader) = loader else {
        return Err(format!("{LOADER} is not in the workspace, so there is nothing to read"));
    };
    let mut callers = 0;
    for (file, scan) in scans(&ws.root, &loader.dir) {
        if scan.tokens.iter().any(|token| token == "temper_quint") {
            if file == THE_LOADER {
                callers += 1;
                let words = scan.tokens.iter().filter(|token| *token == THE_READER).count();
                if words != WORDS_OF_ONE_CALL {
                    broken.push(format!("{file} names {THE_READER} {words} times, and one function calls it once"));
                }
            } else {
                broken.push(format!("{file} names the skin, and one loader function calls it"));
            }
        }
    }
    if callers != 1 {
        broken.push(format!("{THE_LOADER} does not call the skin"));
    }
    Ok(broken)
}
