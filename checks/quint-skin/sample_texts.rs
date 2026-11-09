//! `checks/49-quint-sample-texts`: each sample's const is byte for byte the file its first line names, and every `.qnt`
//! in the folder has a const. Says where they first differ, and never what either holds.
//!
//! The script builds this file alone, as a program.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// Where the consts are, each in a `.rs` of its own, and the `.qnt` files that sit with them.
const TEXTS: &str = "scenarios/kernel/quint-apps/texts";
/// How a const's file starts, up to the path of the file it copies.
const NAMES: &str = "//! Byte for byte the file ";
const OPENS: &str = "pub const TEXT: &str = r####\"";
const CLOSES: &str = "\"####;\n";

/// What is wrong with one const, if anything, and the file it copies. An error is a file that could not be read.
fn check_const(root: &Path, shown: &str, source: &str) -> Result<(String, Option<String>), String> {
    let named = source.strip_prefix(NAMES).and_then(|rest| rest.split_once(".\n"));
    let Some((file, rest)) = named else {
        return Ok((String::new(), Some(format!("{shown} does not start by naming its file"))));
    };
    let held = rest.split_once(OPENS).map(|(_, held)| held).and_then(|held| held.strip_suffix(CLOSES));
    let Some(held) = held else {
        return Ok((file.to_owned(), Some(format!("{shown} holds no const of the one form this reads"))));
    };
    let path = root.join(file);
    let wanted = fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    if wanted == held.as_bytes() {
        return Ok((file.to_owned(), None));
    }
    let first = wanted.iter().zip(held.as_bytes()).position(|(one, other)| one != other);
    let at = first.unwrap_or_else(|| wanted.len().min(held.len()));
    let line = wanted[..at].iter().filter(|byte| **byte == b'\n').count() + 1;
    Ok((
        file.to_owned(),
        Some(format!("{shown} differs from {file}, first at line {line} of the file")),
    ))
}

fn check(root: &Path) -> Result<Vec<String>, String> {
    let dir = root.join(TEXTS);
    let mut broken = Vec::new();
    let mut files = BTreeSet::new();
    let mut named = BTreeSet::new();
    for entry in fs::read_dir(&dir).map_err(|why| format!("{}: {why}", dir.display()))? {
        let path = entry.map_err(|why| why.to_string())?.path();
        let shown = path.strip_prefix(root).unwrap_or(&path).display().to_string();
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("qnt") => {
                files.insert(shown);
            }
            Some("rs") if path.file_name().is_some_and(|name| name != "mod.rs") => {
                let source = fs::read_to_string(&path).map_err(|why| format!("{shown}: {why}"))?;
                let (file, wrong) = check_const(root, &shown, &source)?;
                named.insert(file);
                broken.extend(wrong);
            }
            _ => {}
        }
    }
    if named.is_empty() {
        return Err(format!("{TEXTS} holds no const, so there is nothing to hold to its file"));
    }
    for file in files.difference(&named) {
        broken.push(format!("{file} has no const, so the machine does not run what Quint reads"));
    }
    Ok(broken)
}

fn main() -> ExitCode {
    let root = std::env::args().nth(1).unwrap_or_default();
    match check(Path::new(&root)) {
        Err(why) => {
            println!("quint-sample-texts: {why}");
            ExitCode::from(2)
        }
        Ok(broken) if broken.is_empty() => {
            println!("quint-sample-texts: ok");
            ExitCode::SUCCESS
        }
        Ok(broken) => {
            for line in broken {
                println!("quint-sample-texts: {line}");
            }
            ExitCode::FAILURE
        }
    }
}
