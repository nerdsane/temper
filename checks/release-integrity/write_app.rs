//! Writes an app's marked part with the one generator, as its author would before proposing it, so the binary a release
//! tries is tried on a bundle the loader takes. Built by `release.rs` against the very crates of that build.

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let [app, bundle] = args.as_slice() else {
        eprintln!("usage: write_app <app> <bundle>");
        return ExitCode::from(2);
    };
    let written = fs::read_to_string(app).map_err(|e| format!("{e:?}")).and_then(|text| {
        fs::write(bundle, text).map_err(|e| format!("{e:?}"))
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("could not write {app} to {bundle}: {why}");
            ExitCode::from(2)
        }
    }
}
