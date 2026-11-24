//! `checks/48-explorer-imported-times` (S-VERIFY-04, review rv-8de92c4e32): admission judges an imported app as
//! production runs it. The kernel refuses an import whose first move, entry and last move are out of order, or whose
//! last move is after now, before its step (`move_of`), so the explorer must try none of those, and the prover may
//! assume their order. On `stamped.qnt`, whose one rule holds of every import production takes, the search must find no
//! run and the rule must be proven, not rejected on a run production would refuse, nor left to run time.
//!
//! Exit 1 means a promise is broken, and exit 2 means this could not run.
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_admission::proof_budget::ProofStore;
use temper_admission::rules::judge_rules;
use temper_admission::solvers::Tools;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::limits::Milliseconds;
use temper_ir::verdict_record::RuleOutcome;

const RULE: &str = "first_move_is_never_after_the_last";

fn app_of(path: &Path) -> Result<App, String> {
    let text = fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))?;
    let text = generate_marked_part(&text).map_err(|why| format!("{why:?}"))?;
    let files = [BundleFile { path: "stamped.qnt".to_owned(), text }];
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(30_000),
    };
    load(&files, &ceilings).map(|admitted| admitted.ir).map_err(|why| format!("{why:?}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, fixtures, scratch, solvers] = args.as_slice() else {
        eprintln!("usage: judged <fixtures> <scratch> <solvers>");
        return ExitCode::from(2);
    };
    let app = match app_of(&Path::new(fixtures).join("stamped.qnt")) {
        Ok(app) => app,
        Err(why) => {
            println!("explorer-imported-times: the app did not load: {why}");
            return ExitCode::from(2);
        }
    };
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: format!("{solvers}/ethos"),
        logos: format!("{solvers}/logos"),
        calculus: format!("{solvers}/cpc/Cpc.eo"),
        scratch: scratch.clone(),
    };
    let judged = match judge_rules(&app, &tools, &mut ProofStore::default()) {
        Ok(judged) => judged,
        Err(why) => {
            println!("explorer-imported-times: the rule step stopped: {why:?}");
            return ExitCode::from(2);
        }
    };
    let Some(rule) = judged.rules.iter().find(|judged| judged.verdict.rule == RULE) else {
        println!("explorer-imported-times: no verdict on {RULE}");
        return ExitCode::from(1);
    };
    println!(
        "explorer-imported-times: {RULE} is {:?}; its search said: {}",
        rule.verdict.outcome, rule.search_said
    );
    if rule.verdict.outcome == RuleOutcome::Proven {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
