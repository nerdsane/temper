//! `temper-stores restore <stores>` writes each stored app this release reads at this release's IR version, in place,
//! and says each it wrote (`restored <path>`) and each it left as this release can't read it (`left <path> <why>`);
//! exit 1 when one would not read back as the app it was (`refused <path> <why>`), with nothing of it written.
//! `temper-stores readable <stores>` says each verdict a node of this release would not read, a line each, path
//! first; exit 1 when there is one. Exit 2: a usage error, or stores that could not be read.

use temper_io::{ExitCode, arguments, say};
use temper_stores::{restore, unreadable};

fn main() -> ExitCode {
    let args = arguments();
    match args.as_slice() {
        [command, stores] if command == "restore" => match restore(stores) {
            Ok(restored) => {
                restored
                    .written
                    .iter()
                    .for_each(|path| say(&format!("restored {path}")));
                restored
                    .left
                    .iter()
                    .for_each(|found| say(&format!("left {}", found.said())));
                ExitCode::SUCCESS
            }
            Err(found) => {
                say(&format!("refused {}", found.said()));
                ExitCode::FAILURE
            }
        },
        [command, stores] if command == "readable" => match unreadable(stores) {
            Ok(found) if found.is_empty() => ExitCode::SUCCESS,
            Ok(found) => {
                found.iter().for_each(|found| say(&found.said()));
                ExitCode::FAILURE
            }
            Err(found) => {
                say(&format!("refused {}", found.said()));
                ExitCode::from(2)
            }
        },
        _ => {
            say("usage: temper-stores restore|readable <stores>");
            ExitCode::from(2)
        }
    }
}
