//! `temper-mutants --bundle <file> [--store <dir>]`: the rule bites of one app (S-VERIFY-10), off the request path. It
//! reads the bundle as admission does, compares its tools with the lock as admission does, and decides how each rule
//! judges: by its proof, by the explorer's search, by both, or not at all, saying which. It stops if a rule of the app
//! itself is broken. Then it says for each mutant which rule caught it, or that it survived, or that a judging rule
//! gave no answer. The last line counts them. A survivor refuses nothing; the lines that start `survived:` are what the
//! policy sheet shows as surviving mutants. With `--store`, it renders the sheet of the verdict admission journaled
//! there for this bundle again with those survivors, a count of the mutants no rule could judge and the rules that
//! judge nothing, and journals it under the same key, so a node that loads the bundle serves them at `$sheet`. It
//! changes nothing else in the record.
//!
//! Exit 0 when it ran, 1 when a rule of the app itself is broken or admission's parse step stops on it, and 2 when it
//! could not run.

use temper_admission::solvers::Tools;
use temper_admission::spec_mutants::{Bite, bite_of, judges_of, mutations_of};
use temper_admission::store::{journal, journaled};
use temper_admission::tool_lock::compare_with_path;
use temper_check::explorer::Budget;
use temper_check::gate::{admitted_as_given, bundle_hash};
use temper_check::sheet::{OffPathFindings, SheetFacts, policy_sheet};
use temper_io::{ExitCode, arguments, at_once, read_bytes, say};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictKey};

const USAGE: &str = "usage: temper-mutants --bundle <file> [--store <dir>]";

fn main() -> ExitCode {
    let args = arguments();
    let (path, store) = match args.as_slice() {
        [flag, path] if flag == "--bundle" => (path, None),
        [flag, path, store_flag, store] if flag == "--bundle" && store_flag == "--store" => (path, Some(store)),
        _ => {
            say(USAGE);
            return ExitCode::from(2);
        }
    };
    let found = match compare_with_path() {
        Ok(found) => found,
        Err(refusal) => {
            say(&format!("its tools are not the lock's: {refusal:?}"));
            return ExitCode::from(2);
        }
    };
    let path_of = |name: &str| {
        let tool = found.iter().find(|tool| tool.row.name == name);
        tool.map(|tool| tool.path.clone()).unwrap_or_default()
    };
    let tools = Tools {
        cvc5: path_of("cvc5"),
        z3: path_of("z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let Ok(bytes) = read_bytes(path) else {
        say(&format!("{path} can't be read"));
        return ExitCode::from(2);
    };
    let admitted = match admitted_as_given(&bytes) {
        Ok(admitted) => admitted,
        Err(why) => {
            say(&format!("admission's parse step stops on {path}: {why}"));
            return ExitCode::from(1);
        }
    };
    let budget = Budget::CALIBRATED;
    let judges = match judges_of(&admitted.ir, &budget, &tools) {
        Ok(judges) => judges,
        Err(why) => {
            say(&format!(
                "a rule of the app itself is broken, so no mutant says anything: {why}"
            ));
            return ExitCode::from(1);
        }
    };
    for rule in &judges.by_proof {
        say(&format!("{rule}: judges by its proof"));
    }
    for rule in &judges.by_search {
        say(&format!("{rule}: judges by the explorer's search"));
    }
    for rule in &judges.none {
        say(&format!(
            "{rule}: judges nothing, since no proof of it holds on the app and its search ran out"
        ));
    }
    let mutations = mutations_of(&admitted.ir);
    let bites = at_once(&mutations, |mutation| {
        bite_of(&admitted.ir, mutation, &judges, &budget, &tools)
    });
    let (mut caught, mut survivors, mut unknown) = (0u64, Vec::new(), 0u64);
    for (mutant, bite) in mutations.iter().zip(&bites) {
        match bite {
            Bite::Caught(rule) => {
                caught = caught.saturating_add(1);
                say(&format!("caught by {rule}: {}", mutant.said));
            }
            Bite::Survived => {
                survivors.push(mutant.said.clone());
                say(&format!("survived: {}", mutant.said));
            }
            Bite::Unknown(why) => {
                unknown = unknown.saturating_add(1);
                say(&format!("unknown: {} ({why})", mutant.said));
            }
        }
    }
    say(&format!(
        "mutants: {}, caught {caught}, survived {}, unknown {unknown}",
        mutations.len(),
        survivors.len()
    ));
    let Some(store) = store else {
        return ExitCode::SUCCESS;
    };
    if unknown > 0 {
        survivors.push(format!("{unknown} more mutants no rule could judge"));
    }
    if !judges.none.is_empty() {
        let names: Vec<&str> = judges.none.iter().map(String::as_str).collect();
        survivors.push(format!(
            "judged without {}, which judge nothing, so a mutant only they would catch is counted here",
            names.join(", ")
        ));
    }
    let key = VerdictKey {
        bundle: bundle_hash(&bytes),
        versions: THIS_RELEASE,
    };
    let Some((mut record, _)) = journaled(store, &key).filter(|(record, _)| record.is_admitting()) else {
        say(&format!(
            "{store} holds no admitting verdict of this bundle under this release"
        ));
        return ExitCode::from(2);
    };
    let off_path = OffPathFindings {
        guided_search: None,
        surviving_mutants: Some(survivors),
    };
    let sheet = policy_sheet(&SheetFacts {
        app: &admitted.ir,
        templates: &admitted.templates,
        record: &record,
        off_path: &off_path,
    });
    record.sheet = sheet.lines();
    match journal(store, &record) {
        Ok(at) => {
            say(&format!("its sheet, with these survivors, is journaled at {at}"));
            ExitCode::SUCCESS
        }
        Err(failure) => {
            say(&format!("its sheet could not be journaled: {failure:?}"));
            ExitCode::from(2)
        }
    }
}
