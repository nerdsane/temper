//! `checks/49-applied-path-sheet` (S-MODULE-06's reading, 29 November): admission's policy sheet lists each applied
//! path whose from holds no status its run starts from, and refuses nothing for it.
//!
//! The fixture goes through the one generator and the production install checks (`verdict_on`), and this reads the sheet
//! that verdict holds, as a node serves it. A Session's connect leaves it Connecting and its one applied path, answered,
//! holds only from Acting: the sheet's section of such paths has its row. A Steady's applied path holds from Asked,
//! where its ask leaves it, and the section has no row of it.
//!
//! Exit 1 is a broken promise and exit 2 that this could not run.

use std::fs;
use std::process::ExitCode;

use temper_admission::gate::verdict_on;
use temper_check::gate::bundle_of_files;
use temper_check::loader::{BundleFile, generate_marked_part};

const APP: &str = "checks/applied-path-sheet/app.qnt";
/// The pure module the fixture names by its hash, which the loader reads and nothing else of it.
const WORKER: &str = "checks/module-candidates/worker.rs";
const HEADING: &str = "## Applied paths no status their run starts from holds";
const SESSION_ROW: &str = "| Session | connect | module worker | answered | Acting | Connecting |";

fn bundle() -> Result<Vec<u8>, String> {
    let text = fs::read_to_string(APP).map_err(|e| format!("{APP}: {e}"))?;
    let spec = generate_marked_part(&text).map_err(|refusal| format!("{APP}: {refusal:?}"))?;
    let worker = fs::read_to_string(WORKER).map_err(|e| format!("{WORKER}: {e}"))?;
    let files = [
        BundleFile {
            path: "app.qnt".to_owned(),
            text: spec,
        },
        BundleFile {
            path: "worker.rs".to_owned(),
            text: worker,
        },
    ];
    Ok(bundle_of_files(&files))
}

fn main() -> ExitCode {
    let bundle = match bundle() {
        Ok(bundle) => bundle,
        Err(why) => {
            eprintln!("could not read the fixture: {why}");
            return ExitCode::from(2);
        }
    };
    let record = verdict_on(&bundle, Vec::new());
    if record.sheet.is_empty() {
        eprintln!("the loader did not take the fixture, so it has no sheet: {:?}", record.refused_at);
        return ExitCode::from(2);
    }
    let mut broken = Vec::new();
    let section: Vec<&String> = record
        .sheet
        .iter()
        .skip_while(|line| *line != HEADING)
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .collect();
    if !record.sheet.iter().any(|line| line == HEADING) {
        broken.push(format!("the sheet has no section \"{HEADING}\""));
    }
    if !section.iter().any(|line| *line == SESSION_ROW) {
        broken.push(format!(
            "Session's applied path answered holds only from Acting, its run starts from Connecting, and the sheet has no row {SESSION_ROW}: {section:?}"
        ));
    }
    if section.iter().any(|line| line.starts_with("| Steady |")) {
        broken.push(format!(
            "Steady's applied path done holds from Asked, where its run starts, and the sheet lists it: {section:?}"
        ));
    }
    if broken.is_empty() {
        println!("the sheet lists Session's answered, whose from holds no status its run starts from, and nothing of Steady");
        return ExitCode::SUCCESS;
    }
    for one in &broken {
        eprintln!("BROKEN: {one}");
    }
    ExitCode::from(1)
}
