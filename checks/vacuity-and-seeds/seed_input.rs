//! What admission hands the seed program for a bundle, for `checks/85-vacuity-and-seeds`, for
//! `checks/85-suite-verdicts-are-admissions` and for anyone replaying a seed: `seed_input <bundle file> [<verdict file>]`
//! prints the bundle's hash and the app the one loader made of it, from a spec or a bundle with its modules' sources, as
//! admission does (`temper_ir::seed_answer::SeedInput`), then each module the verdict admission journaled on it names,
//! from the `<hash>.artefact` beside that verdict, so a replayed seed runs with its modules. Exit 1 is the loader refusing
//! it, and exit 2 means this could not run.

use std::path::Path;
use std::process::ExitCode;

use temper_check::gate::{bundle_hash, files_of_bundle};
use temper_check::loader::load;
use temper_check::loader_checks::Ceilings;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::hash::{Hash, bytes_of_hex};
use temper_ir::seed_answer::{SeedInput, SeedModule};
use temper_ir::values::Name;
use temper_ir::verdict_record::VerdictRecord;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (path, verdict) = match args.as_slice() {
        [_, path] => (path, None),
        [_, path, verdict] => (path, Some(verdict)),
        _ => {
            eprintln!("usage: seed_input <bundle file> [<verdict file>]");
            return ExitCode::from(2);
        }
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("{path} can't be read");
        return ExitCode::from(2);
    };
    // A spec alone, or a spec with its modules' sources in the one bundle form, as admission reads either.
    let Some(files) = files_of_bundle(&text) else {
        eprintln!("{path} is no bundle");
        return ExitCode::from(2);
    };
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = match load(&files, &ceilings) {
        Ok(admitted) => admitted,
        Err(refusal) => {
            eprintln!("the one loader refused {path}: {refusal:?}");
            return ExitCode::from(1);
        }
    };
    let Some(mut input) = SeedInput::of(&bundle_hash(text.as_bytes()), &admitted.ir) else {
        eprintln!("the app of {path} has no canonical bytes");
        return ExitCode::from(2);
    };
    match verdict.map_or(Ok(Vec::new()), |verdict| modules_named(verdict)) {
        Ok(modules) => {
            input.extend(modules.iter().map(SeedInput::module));
            print!("{input}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

/// Each module this verdict names, with the bytes of the `<hash>.artefact` beside it. The engine that loads them checks
/// them against that hash, as a node's does.
fn modules_named(verdict: &str) -> Result<Vec<SeedModule>, String> {
    let text = std::fs::read_to_string(verdict).map_err(|e| format!("{verdict}: {e}"))?;
    let record = VerdictRecord::read(&text).ok_or_else(|| format!("{verdict} is no verdict record"))?;
    let beside = Path::new(verdict).parent().unwrap_or(Path::new("."));
    let mut modules = Vec::new();
    for line in &record.modules {
        let named = line.split_once(' ');
        let named = named.and_then(|(module, hash)| Some((Name::parse(module).ok()?, Hash::of_hex(hash)?, hash)));
        let (module, named, hash) = named.ok_or_else(|| format!("{verdict}: module line {line} names no module and hash"))?;
        let artefact = beside.join(format!("{hash}.artefact"));
        let held = std::fs::read_to_string(&artefact).map_err(|e| format!("{}: {e}", artefact.display()))?;
        let bytes = bytes_of_hex(held.trim()).ok_or_else(|| format!("{} is not hex", artefact.display()))?;
        modules.push(SeedModule { module, named, bytes });
    }
    Ok(modules)
}
