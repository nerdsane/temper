//! `temper-bundle`: what an author runs on a bundle's files, before proposing it.
//!
//! `temper-bundle generate <spec file>` writes the spec file's marked part. `temper-bundle load <directory>` puts the
//! directory's files through the one loader and prints what it read or why it was refused. It exits 0 for
//! a bundle taken and 1 for anything else, and its last line says which.

use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_io::{ExitCode, arguments, files_in, read_text, say, write_text};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;

fn main() -> ExitCode {
    let args = arguments();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["generate", file] => generate(file),
        ["load", directory] => load_directory(directory),
        _ => {
            say("usage: temper-bundle generate <spec file> | temper-bundle load <directory>");
            ExitCode::FAILURE
        }
    }
}

fn generate(file: &str) -> ExitCode {
    let text = match read_text(file) {
        Ok(text) => text,
        Err(failure) => {
            say(&format!("could not run: {} ({})", failure.doing, failure.kind));
            return ExitCode::FAILURE;
        }
    };
    match generate_marked_part(&text) {
        Ok(written) => match write_text(file, &written) {
            Ok(()) => ExitCode::SUCCESS,
            Err(failure) => {
                say(&format!("could not run: {} ({})", failure.doing, failure.kind));
                ExitCode::FAILURE
            }
        },
        Err(refusal) => {
            say(&format!("refused: {refusal:?}"));
            ExitCode::FAILURE
        }
    }
}

fn load_directory(directory: &str) -> ExitCode {
    let paths = match files_in(directory) {
        Ok(paths) => paths,
        Err(failure) => {
            say(&format!("could not run: {} ({})", failure.doing, failure.kind));
            return ExitCode::FAILURE;
        }
    };
    let mut files = Vec::new();
    for path in paths {
        match read_text(&path) {
            Ok(text) => files.push(BundleFile { path, text }),
            Err(failure) => {
                say(&format!("could not run: {} ({})", failure.doing, failure.kind));
                return ExitCode::FAILURE;
            }
        }
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&files, &ceilings) {
        Ok(admitted) => {
            say(&format!(
                "loaded: {} record types, {} actions, {} rules",
                admitted.ir.records.len(),
                admitted.ir.actions.len(),
                admitted.ir.rules.len()
            ));
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            say(&format!("refused: {refusal:?}"));
            ExitCode::FAILURE
        }
    }
}
