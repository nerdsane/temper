//! Writes a bundle of an app's spec and its modules' sources, as an author's tooling would: the spec's generated part
//! filled in by the one generator and the files in the one bundle form the install checks read. It decides nothing.
//!
//! ```text
//! bundle <spec> <bundle file> <module source>...      prints the bundle's hash
//! ```

use std::process::ExitCode;
use std::{env, fs};

use temper_check::gate::{bundle_hash, bundle_of_files};
use temper_check::loader::{BundleFile, generate_marked_part};

fn run(arguments: &[String]) -> Result<String, String> {
    let [spec, out, sources @ ..] = arguments else {
        return Err("usage: bundle <spec> <bundle file> <module source>...".to_owned());
    };
    let read = |path: &str| fs::read_to_string(path).map_err(|why| format!("{path}: {why}"));
    let named = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let text = generate_marked_part(&read(spec)?).map_err(|why| format!("the generator refused {spec}: {why:?}"))?;
    let mut files = vec![BundleFile { path: named(spec), text }];
    for source in sources {
        files.push(BundleFile {
            path: named(source),
            text: read(source)?,
        });
    }
    let bytes = bundle_of_files(&files);
    fs::write(out, &bytes).map_err(|why| format!("{out}: {why}"))?;
    Ok(bundle_hash(&bytes))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match run(&arguments) {
        Ok(hash) => {
            println!("{hash}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("bundle: {why}");
            ExitCode::from(2)
        }
    }
}
