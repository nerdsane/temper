//! `checks/49-moves-by-type-and-name`, first part (S-IR-05, decision 191 (o)): a move is named by its record type and
//! its name, as the URL `<Set>('<id>')/App.<Action>` carries it, so two types may each declare a move of one name.
//!
//! The fixture's three record types each declare `close`, two of them a first move `open`, and one is a child of
//! another, so two of its closes sit in one entity group. Through the real generator and the one loader it loads, with
//! each of those moves its own action of its own type. One type declaring one name twice is still refused. The script
//! builds this against the real crates, and runs the routing part only once this has passed.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, LoadRefusal, generate_marked_part, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem};
use temper_ir::limits::Milliseconds;
use temper_quint::Reason;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};

/// Each move the fixture declares, by its record type and its name.
const MOVES: [(&str, &str); 6] = [
    ("Line", "close"),
    ("Order", "open"),
    ("Order", "add_line"),
    ("Order", "close"),
    ("Shelf", "open"),
    ("Shelf", "close"),
];

fn loaded(text: &str) -> Result<temper_ir::kinds::App, String> {
    let written = generate_marked_part(text).map_err(|refusal| format!("its marked part is not written: {refusal:?}"))?;
    let files = [BundleFile {
        path: "three_types.qnt".to_string(),
        text: written,
    }];
    load(&files, &CEILINGS)
        .map(|admitted| admitted.ir)
        .map_err(|refusal| format!("{refusal:?}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(dir) = args.get(1) else {
        eprintln!("moves-by-type: needs the fixture's directory");
        return ExitCode::from(2);
    };
    let Ok(spec) = fs::read_to_string(Path::new(dir).join("three_types.qnt")) else {
        eprintln!("moves-by-type: the fixture is not there");
        return ExitCode::from(2);
    };
    let mut broken = Vec::new();
    match loaded(&spec) {
        Err(why) => broken.push(format!(
            "an app whose three record types each declare a move named close is refused: {why}"
        )),
        Ok(app) => {
            for (record, action) in MOVES {
                let found = app
                    .actions
                    .iter()
                    .filter(|one| one.record.as_str() == record && one.name.as_str() == action)
                    .count();
                if found != 1 {
                    broken.push(format!("{record}'s {action} is declared {found} times in the IR, not once"));
                }
            }
            if app.actions.len() != MOVES.len() {
                broken.push(format!(
                    "the IR holds {} actions, and the fixture declares {}",
                    app.actions.len(),
                    MOVES.len()
                ));
            }
        }
    }

    // One type that declares one name twice still has two moves under one identity, and is refused for it.
    let once = "    { name: \"close\", from: Statuses([Live]) },\n";
    if !spec.contains(once) {
        eprintln!("moves-by-type: the fixture has changed, so a repeat can't be added to it");
        return ExitCode::from(2);
    }
    let twice = spec.replacen(once, &format!("{once}{once}"), 1);
    let refused_for_the_repeat = |why: &LoadRefusal| match why {
        LoadRefusal::Spec(refusal) => refusal.reason == Reason::RepeatedName,
        LoadRefusal::Checks(LoaderRefusal {
            problem: Problem::Repeated(name),
            ..
        }) => name.as_str() == "close",
        _ => false,
    };
    let repeated = generate_marked_part(&twice).map(|written| {
        load(
            &[BundleFile {
                path: "three_types.qnt".to_string(),
                text: written,
            }],
            &CEILINGS,
        )
    });
    match repeated {
        Ok(Err(why)) if refused_for_the_repeat(&why) => {}
        Err(refusal) if refusal.reason == Reason::RepeatedName => {}
        Ok(Err(why)) => broken.push(format!("Line declaring close twice is refused, but not for the repeat: {why:?}")),
        Err(refusal) => broken.push(format!("Line declaring close twice is refused, but not for the repeat: {refusal:?}")),
        Ok(Ok(_)) => broken.push("Line declaring close twice loads".to_string()),
    }

    if broken.is_empty() {
        println!("moves-by-type: loads ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("moves-by-type: {line}");
    }
    ExitCode::FAILURE
}
