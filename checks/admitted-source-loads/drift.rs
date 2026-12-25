//! An admitted bundle carrying a legacy `// temper:generated` block, read by admission and by a node.
//!
//! ```text
//! drift <spec>      exit 0 when each promise held, 1 naming the first that broke, 2 when it could not judge
//! ```
//!
//! Takes the authored spec and a copy carrying a legacy `// temper:generated` block (`Set(0, 1)`). Both admission
//! (`load_bundle_text`) and a serving node (`load_verified_source`) ignore legacy generated blocks and load the exact
//! same app, while the same bytes under another hash still fail closed.

use std::process::ExitCode;
use std::{env, fs};

use temper_check::gate::{bundle_hash, bundle_of_files};
use temper_check::loader::{BundleFile, VerifiedSourceError, load_bundle_text, load_verified_source};

const LEGACY_BLOCK: &str = "\n// temper:generated begin\n// legacy block with Set(0, 1)\n// temper:generated end\n";

/// What could not be judged (exit 2) or which promise broke (exit 1).
enum Ended {
    CannotJudge(String),
    Broken(String),
}

fn bundle(name: &str, text: String) -> Vec<u8> {
    bundle_of_files(&[BundleFile {
        path: name.to_owned(),
        text,
    }])
}

fn judge(spec: &str) -> Result<String, Ended> {
    let read = fs::read_to_string(spec).map_err(|why| Ended::CannotJudge(format!("{spec}: {why}")))?;
    let with_legacy = format!("{read}{LEGACY_BLOCK}");
    let name = spec.rsplit('/').next().unwrap_or(spec);
    let (fresh, legacy) = (bundle(name, read), bundle(name, with_legacy));
    let hash = bundle_hash(&legacy);

    let text = String::from_utf8(legacy.clone()).map_err(|_| Ended::CannotJudge("the bundle is not text".to_owned()))?;
    let admitted = load_bundle_text(&text)
        .map_err(|why| Ended::Broken(format!("admission refused a bundle with a legacy generated block: {why:?}")))?;
    let expected = load_verified_source(&bundle_hash(&fresh), &fresh)
        .map_err(|why| Ended::CannotJudge(format!("the authored bundle did not load: {why:?}")))?;
    if admitted.0.ir != expected {
        return Err(Ended::Broken(
            "admission lowered a legacy generated block to a different app than the authored spec".to_owned(),
        ));
    }
    match load_verified_source(&hash, &legacy) {
        Ok(app) if app == expected => {}
        Ok(_) => return Err(Ended::Broken("the legacy bundle loaded as another app than the authored spec".to_owned())),
        Err(why) => return Err(Ended::Broken(format!("a node refused a bundle with a legacy generated block: {why:?}"))),
    }
    match load_verified_source(&bundle_hash(&fresh), &legacy) {
        Err(VerifiedSourceError::HashMismatch) => {}
        other => return Err(Ended::Broken(format!("the admitted bytes under another hash did not fail closed: {:?}", other.err()))),
    }
    Ok(format!("{name} with a legacy generated block loads at {hash} identically to the authored spec"))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [spec] = arguments.as_slice() else {
        println!("usage: drift <spec>");
        return ExitCode::from(2);
    };
    match judge(spec) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(Ended::Broken(why)) => {
            println!("{why}");
            ExitCode::FAILURE
        }
        Err(Ended::CannotJudge(why)) => {
            println!("{why}");
            ExitCode::from(2)
        }
    }
}
