//! An admitted bundle whose `// temper:generated` part an older generator wrote, read by admission and by a node.
//!
//! ```text
//! drift <spec>      exit 0 when each promise held, 1 naming the first that broke, 2 when it could not judge
//! ```
//!
//! It writes the spec's generated part with this build's generator, then puts `Set(0, 1)` back where this build draws an
//! int from `Set(0, 1, 2)`, as the generator before 010858f75 wrote it, and bundles that text as an author's tooling
//! does. Admission, reading the bundle fresh, refuses it with `GeneratedPartDiffers`. A node, given the same bytes under
//! the hash admission gave them (`load_verified_source`), loads the same app it loads from the bundle this build writes,
//! and the same bytes under another hash still fail closed.

use std::process::ExitCode;
use std::{env, fs};

use temper_check::gate::{bundle_hash, bundle_of_files};
use temper_check::loader::{BundleFile, VerifiedSourceError, generate_marked_part, load_bundle_text, load_verified_source};

const NOW: &str = "Set(0, 1, 2)";
const BEFORE: &str = "Set(0, 1)";
const MARK: &str = "// temper:generated";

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
    let now = generate_marked_part(&read).map_err(|why| Ended::CannotJudge(format!("the generator refused {spec}: {why:?}")))?;
    let Some(marked) = now.find(MARK) else {
        return Err(Ended::CannotJudge(format!("{spec} has no generated part")));
    };
    let (authored, generated) = now.split_at(marked);
    if !generated.contains(NOW) {
        return Err(Ended::CannotJudge(format!("{spec}'s generated part draws no int from {NOW}, so this tests nothing")));
    }
    let before = format!("{authored}{}", generated.replace(NOW, BEFORE));
    let name = spec.rsplit('/').next().unwrap_or(spec);
    let (fresh, drifted) = (bundle(name, now.clone()), bundle(name, before));
    let hash = bundle_hash(&drifted);

    let text = String::from_utf8(drifted.clone()).map_err(|_| Ended::CannotJudge("the bundle is not text".to_owned()))?;
    match load_bundle_text(&text) {
        Err(why) if format!("{why:?}").contains("GeneratedPartDiffers") => {}
        Err(why) => return Err(Ended::Broken(format!("admission refused the older generated part, but not as differing: {why:?}"))),
        Ok(_) => return Err(Ended::Broken("admission admitted a generated part this build does not write".to_owned())),
    }
    let expected = load_verified_source(&bundle_hash(&fresh), &fresh)
        .map_err(|why| Ended::CannotJudge(format!("the bundle this build writes did not load: {why:?}")))?;
    match load_verified_source(&hash, &drifted) {
        Ok(app) if app == expected => {}
        Ok(_) => return Err(Ended::Broken("the admitted bundle loaded as another app than this build's text gives".to_owned())),
        Err(why) => return Err(Ended::Broken(format!("a node refused a bundle admitted under an older generator: {why:?}"))),
    }
    match load_verified_source(&bundle_hash(&fresh), &drifted) {
        Err(VerifiedSourceError::HashMismatch) => {}
        other => return Err(Ended::Broken(format!("the admitted bytes under another hash did not fail closed: {:?}", other.err()))),
    }
    Ok(format!("{name} admitted with {BEFORE} loads at {hash} as this build's text does; admission refuses it fresh"))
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
