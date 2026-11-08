//! `bundle`: what an author and the install gate run on a bundle's files.
//!
//! `bundle generate <spec file>` writes the spec file's marked part. `bundle load <directory>` puts the
//! directory's files through the one loader and prints the bundle's hash or why it was refused. Exit 0 is
//! a bundle taken, exit 1 one refused, and exit 2 a run that could not read its files.

use std::collections::BTreeSet;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_io::{ExitCode, arguments, files_in, read_text, say, write_text};
use temper_ir::limits::DESTINATION_DEADLINE_CEILING;
use temper_quint::write_generated;

fn main() -> ExitCode {
    let args = arguments();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["generate", file] => generate(file),
        ["load", directory] => load_directory(directory),
        _ => {
            say("usage: bundle generate <spec file> | bundle load <directory>");
            ExitCode::from(2)
        }
    }
}

fn generate(file: &str) -> ExitCode {
    let text = match read_text(file) {
        Ok(text) => text,
        Err(failure) => {
            say(&format!("could not run: {} ({})", failure.doing, failure.kind));
            return ExitCode::from(2);
        }
    };
    match write_generated(&text) {
        Ok(written) => match write_text(file, &written) {
            Ok(()) => ExitCode::SUCCESS,
            Err(failure) => {
                say(&format!("could not run: {} ({})", failure.doing, failure.kind));
                ExitCode::from(2)
            }
        },
        Err(refusal) => {
            say(&format!("refused: {refusal:?}"));
            ExitCode::from(1)
        }
    }
}

fn load_directory(directory: &str) -> ExitCode {
    let paths = match files_in(directory) {
        Ok(paths) => paths,
        Err(failure) => {
            say(&format!("could not run: {} ({})", failure.doing, failure.kind));
            return ExitCode::from(2);
        }
    };
    let mut files = Vec::new();
    for path in paths {
        match read_text(&path) {
            Ok(text) => files.push(BundleFile { path, text }),
            Err(failure) => {
                say(&format!("could not run: {} ({})", failure.doing, failure.kind));
                return ExitCode::from(2);
            }
        }
    }
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    match load(&files, &ceilings, BTreeSet::new()) {
        Ok(admitted) => {
            say(&format!("hash {}", admitted.hash.hex()));
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            say(&format!("refused: {refusal:?}"));
            ExitCode::from(1)
        }
    }
}
