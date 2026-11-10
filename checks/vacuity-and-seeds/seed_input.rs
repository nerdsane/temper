//! What admission hands the seed program for a bundle, for `checks/85-vacuity-and-seeds` and for anyone replaying a seed:
//! `seed_input <bundle file>` prints the bundle's hash and the app the one loader made of it, as admission does
//! (`temper_ir::seed_answer::SeedInput`). Exit 1 is the loader refusing it, and exit 2 means this could not run.

use std::process::ExitCode;

use temper_check::gate::bundle_hash;
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_ir::seed_answer::SeedInput;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, path] = args.as_slice() else {
        eprintln!("usage: seed_input <bundle file>");
        return ExitCode::from(2);
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("{path} can't be read");
        return ExitCode::from(2);
    };
    let files = [BundleFile {
        path: "spec.qnt".to_string(),
        text: text.clone(),
    }];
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
    match SeedInput::of(&bundle_hash(text.as_bytes()), &admitted.ir) {
        Some(input) => {
            print!("{input}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("the app of {path} has no canonical bytes");
            ExitCode::from(2)
        }
    }
}
