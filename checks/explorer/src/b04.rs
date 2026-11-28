//! B-04, on what stands in for the corpus until the skin and the translation land: `proofs/budget/apps.txt`
//! for proofs, actual questions through cvc5, Z3 and the small checker themselves, and the fixtures here for
//! exploring. Budgets are `ProofBudget::CALIBRATED` and `Budget::CALIBRATED`, as admission reads them, and
//! what turns this red is only ever those deterministic counts. The clock's numbers are shown beside them.

use std::fmt::Write as _;
use std::fs;
use std::time::Instant;

use temper_admission::proof_budget::{AppProof, ProofBudget, ProofBudgetKind, ProofStore, RuleQuestions, prove_app};
use temper_admission::solvers::{Tools, ask_cvc5_counted, second_opinion_counted, translate};
use temper_admission::tool_lock::compare_at;
use temper_check::checker::basis::{Basis, issue};
use temper_check::checker::table::this_checker;
use temper_check::checker::text::read_question;
use temper_check::checker::verdict::{
    Assumes, Exploration, Facts, ProofOutcome, Reach, RefusedAs, RuleKind as VerdictRuleKind, Verdict,
};
use temper_check::checker::{Trace, check_within};
use temper_check::explorer::report::{BudgetKind, Ending};
use temper_check::explorer::{Budget, explore_app};
use temper_ir::limits::{
    BYTES_PER_EXPLORED_STATE, Bytes, CHECKER_STEPS_PER_RULE, CHECKER_STEPS_WHOLE_APP, CVC5_UNITS_PER_RULE,
    CVC5_UNITS_PER_START, CVC5_UNITS_WHOLE_APP, Count, EXPLORED_STATES_PER_RULE, EXPLORED_STATES_WHOLE_APP,
    REAL_APP_SECOND_STEP_WITHIN,
    Z3_UNITS_PER_RULE, Z3_UNITS_PER_START, Z3_UNITS_WHOLE_APP,
};
use temper_ir::verdict_record::THIS_RELEASE;
use temper_step::explore::ExploreStep;
use temper_step::terms::Terms;

use crate::budget::{compare_by_valgrind, compare_instructions, has_instruction_counter, has_valgrind};
use crate::compare::Log;
use crate::fixtures::approvals::Approvals;
use crate::fixtures::calls::Calls;
use crate::fixtures::climb::Climb;
use crate::fixtures::orders::Orders;
use crate::fixtures::registry::Registry;
use crate::fixtures::seats::Seats;
use crate::fixtures::wide::Wide;
use crate::fixtures::{Known, KnownLiveness, Twin};
use crate::search_checks::a_state_costs_what_b04_allows;

const APPS: &str = "proofs/budget/apps.txt";
const QUESTIONS: &str = "proofs/checker/questions";
const CALIBRATION: &str = "proofs/budget/calibration.txt";
/// How far past its budget a solver searching may run before it notices. One that was told no budget at
/// all is far past this.
const SOLVER_OVERSHOOT: u64 = 1_000;

pub fn tools_at(solvers: &str, scratch: &str) -> Result<Tools, String> {
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: format!("{solvers}/ethos"),
        logos: format!("{solvers}/logos"),
        calculus: format!("{solvers}/cpc/Cpc.eo"),
        scratch: scratch.to_string(),
    };
    // A solver's units only mean what they meant at calibration on the same build.
    for (tool, path) in [("cvc5", &tools.cvc5), ("z3", &tools.z3)] {
        compare_at(tool, path).map_err(|refusal| refusal.to_string())?;
    }
    Ok(tools)
}

/// Far past what any fixture here spends, in every unit, and within what each solver can be told.
fn wide_open() -> ProofBudget {
    let wide = Count(4_000_000_000);
    ProofBudget {
        cvc5_per_rule: wide,
        cvc5_per_app: wide,
        z3_per_rule: wide,
        z3_per_app: wide,
        steps_per_rule: wide,
        steps_per_app: wide,
    }
}

fn budget_line(budget: &ProofBudget) -> String {
    format!(
        "cvc5 {} a rule and {} an app, z3 {} and {}, checker steps {} and {}",
        budget.cvc5_per_rule.0,
        budget.cvc5_per_app.0,
        budget.z3_per_rule.0,
        budget.z3_per_app.0,
        budget.steps_per_rule.0,
        budget.steps_per_app.0
    )
}

/// A question only linear arithmetic answers, which costs more the longer its chain, and which `name`
/// makes an obligation of its own.
fn chain(name: &str, links: usize) -> String {
    let mut text = String::new();
    for at in 0..=links {
        let _ = writeln!(text, "(declare-const {name}_{at} Int)");
    }
    for at in 0..links {
        let _ = writeln!(text, "(assert (<= {name}_{at} {name}_{}))", at + 1);
    }
    let _ = writeln!(text, "(assert (< {name}_{links} {name}_0))");
    text
}

/// One more pigeon than holes, which a solver can only answer by trying far too much.
fn pigeons(name: &str, holes: usize) -> String {
    let mut text = String::new();
    for pigeon in 0..=holes {
        for hole in 0..holes {
            let _ = writeln!(text, "(declare-const {name}_{pigeon}_{hole} Bool)");
        }
    }
    for pigeon in 0..=holes {
        let places: Vec<String> = (0..holes).map(|hole| format!("{name}_{pigeon}_{hole}")).collect();
        let _ = writeln!(text, "(assert (or {}))", places.join(" "));
    }
    for hole in 0..holes {
        for one in 0..=holes {
            for other in one + 1..=holes {
                let _ = writeln!(
                    text,
                    "(assert (or (not {name}_{one}_{hole}) (not {name}_{other}_{hole})))"
                );
            }
        }
    }
    text
}

fn rule_of(name: &str, questions: Vec<String>) -> RuleQuestions {
    RuleQuestions {
        rule: name.to_string(),
        questions,
    }
}

fn prove(
    tools: &Tools,
    rules: &[RuleQuestions],
    budget: &ProofBudget,
    store: &mut ProofStore,
) -> Result<AppProof, String> {
    prove_app(tools, rules, budget, store).map_err(|failure| format!("a solver: {failure:?}"))
}

/// The apps of `proofs/budget/apps.txt`: `app <name>`, then `rule <name> <question> ..`.
fn read_apps() -> Result<Vec<(String, Vec<RuleQuestions>)>, String> {
    let text = fs::read_to_string(APPS).map_err(|e| format!("{APPS}: {e}"))?;
    let mut apps: Vec<(String, Vec<RuleQuestions>)> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            [first, ..] if first.starts_with('#') => {}
            ["app", name] => apps.push((name.to_string(), Vec::new())),
            ["rule", name, questions @ ..] if !questions.is_empty() => {
                let mut read = Vec::new();
                for question in questions {
                    let path = format!("{QUESTIONS}/{question}.smt2");
                    read.push(fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?);
                }
                let (_, rules) = apps
                    .last_mut()
                    .ok_or_else(|| format!("{APPS}: a rule before any app"))?;
                rules.push(rule_of(name, read));
            }
            _ => return Err(format!("{APPS}: can't read: {line}")),
        }
    }
    Ok(apps)
}

/// One row of `proofs/budget/calibration.txt`: what one unit was measured at, and its share of the second.
struct Row {
    unit: String,
    share_ms: u64,
    per_ms: u64,
    start_ms: u64,
    rule_share: u64,
}

fn read_calibration() -> Result<(u64, Vec<Row>), String> {
    let text = fs::read_to_string(CALIBRATION).map_err(|e| format!("{CALIBRATION}: {e}"))?;
    let mut version = None;
    let mut rows = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let number = |word: &str| {
            word.parse::<u64>()
                .map_err(|_| format!("{CALIBRATION}: can't read: {line}"))
        };
        match words.as_slice() {
            [] => {}
            [first, ..] if first.starts_with('#') => {}
            ["machine", ..] | ["measured", ..] => {}
            ["version", value] => version = Some(number(value)?),
            ["unit", unit, share_ms, per_ms, start_ms, rule_share] => rows.push(Row {
                unit: unit.to_string(),
                share_ms: number(share_ms)?,
                per_ms: number(per_ms)?,
                start_ms: number(start_ms)?,
                rule_share: number(rule_share)?,
            }),
            _ => return Err(format!("{CALIBRATION}: can't read: {line}")),
        }
    }
    Ok((version.ok_or_else(|| format!("{CALIBRATION}: no version"))?, rows))
}

/// What the app's budget stands for is arithmetic on what the one calibration measured, so a number that
/// moves past it fails here, whatever this machine is. Budgets only tighten: a row may be under what its
/// measure allows, never over.
fn the_numbers_stand_for_under_six_seconds(log: &mut Log) -> Result<(), String> {
    let (version, rows) = read_calibration()?;
    log.check(
        version == THIS_RELEASE.calibration,
        format!(
            "this release's verdicts name calibration {}, as the record does: {version}",
            THIS_RELEASE.calibration
        ),
    );
    let units: [(&str, u64, u64, u64); 4] = [
        (
            "cvc5",
            CVC5_UNITS_WHOLE_APP.value().0,
            CVC5_UNITS_PER_RULE.value().0,
            CVC5_UNITS_PER_START.value().0,
        ),
        (
            "z3",
            Z3_UNITS_WHOLE_APP.value().0,
            Z3_UNITS_PER_RULE.value().0,
            Z3_UNITS_PER_START.value().0,
        ),
        (
            "checker",
            CHECKER_STEPS_WHOLE_APP.value().0,
            CHECKER_STEPS_PER_RULE.value().0,
            0,
        ),
        (
            "explorer",
            EXPLORED_STATES_WHOLE_APP.value().0,
            EXPLORED_STATES_PER_RULE.value().0,
            0,
        ),
    ];
    let mut second = 0;
    for (unit, per_app, per_rule, start) in units {
        let Some(row) = rows.iter().find(|row| row.unit == unit) else {
            log.check(false, format!("the calibration has no row for {unit}"));
            continue;
        };
        let allowed = row.share_ms * row.per_ms;
        log.check(
            per_app <= allowed && per_app > 0,
            format!(
                "{unit}: {per_app} an app, in the {allowed} that {} ms at {} a millisecond hold",
                row.share_ms, row.per_ms
            ),
        );
        log.check(
            per_rule <= allowed / row.rule_share && per_rule > 0,
            format!("{unit}: {per_rule} a rule, at most 1/{} of that", row.rule_share),
        );
        log.check(
            start >= row.start_ms * row.per_ms,
            format!(
                "{unit}: a start is charged {start}, what the {} ms it takes would have spent",
                row.start_ms
            ),
        );
        second += row.share_ms;
    }
    // Under a second until decision 100: "if budget is BOUT HOW LONG CHECKER CAN RUN - YOU CAN relax it but checker
    // still needs to be fast", and under three until decision 109, "all yes", which put proof's rows at 5 times. This is
    // arithmetic on the calibration's rates, which are a fixture's. What a corpus app's
    // second step takes can only be measured, which `explorer-check gate-times` does on the laptop, where those apps are,
    // and B-04's limit in seconds is set from that (decision 109).
    log.check(
        second < 6000,
        format!(
            "the shares of each unit come to {second} ms at the calibration's rates, which are a fixture's. A corpus \
             app is not held to that here: it is measured on the laptop, where every one has stayed under B-04's {} s",
            REAL_APP_SECOND_STEP_WITHIN.value().0 / 1000
        ),
    );
    log.check(
        BYTES_PER_EXPLORED_STATE.value().0 <= 12_700,
        format!(
            "a state may cost {} bytes, and v1's cost 12.7 KB",
            BYTES_PER_EXPLORED_STATE.value().0
        ),
    );
    Ok(())
}

/// Every stand-in app, proved from nothing. Each rule is proved and each app fits.
fn the_apps_fit(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let apps = read_apps()?;
    let rules: usize = apps.iter().map(|(_, rules)| rules.len()).sum();
    // A corpus that shrank would be a promise kept by testing less of it.
    log.check(
        apps.len() >= 3 && rules >= 15,
        format!("{} apps of {rules} rules stand in for the corpus", apps.len()),
    );
    let calibrated = ProofBudget::CALIBRATED;
    println!("budgets: {}", budget_line(&calibrated));
    for (name, rules) in &apps {
        let began = Instant::now();
        let proof = prove(tools, rules, &calibrated, &mut ProofStore::default())?;
        let took = began.elapsed().as_millis();
        log.check(
            proof.out_of_budget().is_none(),
            format!(
                "{name}: {} rules fit, at cvc5 {} z3 {} checker {} (the clock says {took} ms): {:?}",
                rules.len(),
                proof.spent.cvc5,
                proof.spent.z3,
                proof.spent.steps,
                proof.out_of_budget()
            ),
        );
        let unproved: Vec<&str> = proof
            .rules
            .iter()
            .filter(|rule| !matches!(rule.outcome, ProofOutcome::Accepted(_)))
            .map(|rule| rule.rule.as_str())
            .collect();
        log.check(
            unproved.is_empty(),
            format!("{name}: the small checker accepted each rule: {unproved:?} not"),
        );
    }
    Ok(())
}

/// A second run asks no solver at all, and it can't: the solvers named here don't exist. So what is
/// reused is in fact reused, and the small checker, which judged each proof again, runs in this process.
/// One changed obligation goes to a solver and the rest do not.
fn a_change_reproves_only_what_it_changed(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let apps = read_apps()?;
    let (name, rules) = apps.first().ok_or("no apps")?;
    let mut store = ProofStore::default();
    let questions: u64 = rules.iter().map(|rule| rule.questions.len() as u64).sum();
    let calibrated = ProofBudget::CALIBRATED;
    let first = prove(tools, rules, &calibrated, &mut store)?;
    log.check(
        first.asked == questions && first.reused == 0,
        format!("{name}: the first run asks about all {questions} questions"),
    );
    let text = store.text();
    let mut reloaded = ProofStore::from_text(&text);
    log.check(reloaded == store, "a store's text reads back as that store");
    let no_solvers = Tools {
        cvc5: "/no/cvc5".to_string(),
        z3: "/no/z3".to_string(),
        ..tools.clone()
    };
    // A run that goes to a solver here finds none, which is this promise broken and no failure to run.
    let Ok(again) = prove(&no_solvers, rules, &calibrated, &mut reloaded) else {
        log.check(
            false,
            "the same app again asks no solver, with no solver there: it asked one",
        );
        return Ok(());
    };
    log.check(
        again.asked == 0 && again.reused == questions,
        format!(
            "the same app again asks no solver, with no solver there: {} reused",
            again.reused
        ),
    );
    log.check(
        again.spent == first.spent,
        format!(
            "and it costs the budget the same, so what fits is the app's own: {:?}",
            again.spent
        ),
    );
    log.check(
        again
            .rules
            .iter()
            .all(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        format!(
            "the small checker, in this process, judged each stored proof again: {} steps",
            again.spent.steps
        ),
    );
    let mut changed = rules.clone();
    let last = changed.last_mut().ok_or("an app with no rules")?;
    let replaced = last.questions.len() as u64;
    last.questions = vec![chain("changed", 3)];
    let after_change = prove(tools, &changed, &calibrated, &mut store)?;
    log.check(
        after_change.asked == 1 && after_change.reused == questions - replaced,
        format!(
            "one changed obligation goes to a solver, and the rest do not: asked {}, reused {}",
            after_change.asked, after_change.reused
        ),
    );

    // A proof is reused only under the checker that accepted it: under any other name, this one finds none.
    let checker = this_checker();
    let this_ones = format!("{}-{}-", checker.version, checker.table.hex());
    log.check(
        text.contains(&this_ones),
        "a store keeps its proofs under the checker that accepted them",
    );
    let mut another_checkers = ProofStore::from_text(&text.replace(&this_ones, "another-checker-"));
    log.check(
        prove_app(&no_solvers, rules, &calibrated, &mut another_checkers).is_err(),
        "with its proofs under another checker's name, it goes to a solver, and there is none",
    );

    // What is stored counts for nothing until the small checker accepts it.
    let damaged: String = text
        .lines()
        .map(|line| {
            if line.starts_with("proof ") {
                format!("{line}\n")
            } else {
                "(step not a proof)\n".to_string()
            }
        })
        .collect();
    let damaged = prove(tools, rules, &calibrated, &mut ProofStore::from_text(&damaged))?;
    log.check(
        damaged.reused == 0 && damaged.asked == questions,
        format!(
            "a damaged stored proof is no proof: asked {}, reused {}",
            damaged.asked, damaged.reused
        ),
    );
    Ok(())
}

/// A stored proof asks no solver, so it answers by what the checker's reader reads. Each of these is a text a
/// solver reads otherwise, and a reader that took it for what it looks like would accept the stored proof where the
/// solvers find a model. To SMT-LIB `|true|` is `true`, so under this binder the body is the variable, and a reader
/// that took the bar for a letter would read the constant. Z3 reads `is-c` as its tester of `c` and cvc5 reads `abs`
/// as the theory's, and a reader that took them for constructors would read each of those two equalities false. So
/// the proof goes in under the key its reader gives the question, if it reads the question at all.
fn a_stored_proof_changes_no_answer(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let cases = [
        (
            "a quoted binder",
            "(assert (not (forall ((|true| Bool)) true)))\n",
            "(assume @f (not (forall ((|true| Bool)) true)))\n\
             (step @u quant-unused-vars () ((= (forall ((|true| Bool)) true) true)))\n\
             (step @q true_elim (@u) ())\n\
             (step @false contra (@q @f) ())\n",
        ),
        (
            "a constructor named as a solver's own function",
            "(declare-datatype D ((c) (d) (f)))\n\
             (declare-datatype E ((is-c (x D))))\n\
             (declare-datatype G ((abs (a Int))))\n\
             (assert (or (= (is-c d) (is-c f)) (= (abs 1) (abs (- 1)))))\n",
            "(let @p (= (is-c d) (is-c f)))\n\
             (let @q (= (abs 1) (abs (- 1))))\n\
             (assume @fact (or @p @q))\n\
             (step @pf dt-cons-eq-clash () ((= @p false)))\n\
             (step @qf dt-cons-eq-clash () ((= @q false)))\n\
             (step @np false_elim (@pf) ())\n\
             (step @nq false_elim (@qf) ())\n\
             (step @r1 resolution (@fact @np) (true @p))\n\
             (step @false contra (@r1 @nq) ())\n",
        ),
    ];
    let calibrated = ProofBudget::CALIBRATED;
    let unsupported = |proof: &AppProof| {
        proof
            .rules
            .iter()
            .all(|rule| matches!(rule.outcome, ProofOutcome::Unsupported))
    };
    for (name, question, proof) in cases {
        let rules = vec![rule_of(name, vec![question.to_string()])];
        let fresh = prove(tools, &rules, &calibrated, &mut ProofStore::default())?;
        log.check(
            unsupported(&fresh) && fresh.asked == 0,
            format!("{name}: text a solver could read otherwise is unsupported, and no solver is asked"),
        );
        let checker = this_checker();
        let mut store = match read_question(&mut Terms::new(), question) {
            Ok(read) => {
                let hash = read.obligation.hex();
                let lines = proof.lines().count() + 1;
                let key = format!("{}-{}-{hash}", checker.version, checker.table.hex());
                ProofStore::from_text(&format!("proof {key} 0 0 {lines}\n(proves {hash})\n{proof}"))
            }
            Err(_) => ProofStore::default(),
        };
        let stored = prove(tools, &rules, &calibrated, &mut store)?;
        log.check(
            unsupported(&stored) && stored.reused == 0,
            format!("{name}: and a stored proof of it changes no answer"),
        );
    }
    Ok(())
}

/// What a refused run spent must stay at its budget: being refused at the end of a long wait is no
/// refusal, as a clock in place of the count would give.
fn stopped_at(spent: u64, budget: Count, what: &str, log: &mut Log) {
    log.check(
        spent <= budget.0 + SOLVER_OVERSHOOT,
        format!("{what}: it stopped at {spent}, and its budget is {}", budget.0),
    );
}

/// A fixture app built to need twice the app's budget, each of its rules within a rule's.
fn an_app_needing_twice_is_refused(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let calibrated = ProofBudget::CALIBRATED;
    let rule_count = 2 * calibrated.cvc5_per_app.0 / CVC5_UNITS_PER_START.value().0 + 1;
    let rules: Vec<RuleQuestions> = (0..rule_count)
        .map(|at| rule_of(&format!("small_rule_{at}"), vec![chain(&format!("small_{at}"), 3)]))
        .collect();
    let need = prove(tools, &rules, &wide_open(), &mut ProofStore::default())?;
    let in_a_rule = need
        .rules
        .iter()
        .all(|rule| rule.spent.cvc5 <= calibrated.cvc5_per_rule.0);
    log.check(
        need.spent.cvc5 >= 2 * calibrated.cvc5_per_app.0 && in_a_rule,
        format!(
            "a fixture app of {rule_count} small rules needs {} cvc5 units, at least twice its budget of {}, each rule within a rule's",
            need.spent.cvc5, calibrated.cvc5_per_app.0
        ),
    );
    log.check(
        need.rules
            .iter()
            .all(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "with room for them all, each of its rules is proved, so a refusal is only its size",
    );
    let began = Instant::now();
    let refused = prove(tools, &rules, &calibrated, &mut ProofStore::default())?;
    let took = began.elapsed().as_millis();
    let named = refused.out_of_budget().map(|(rule, kind)| (rule.to_string(), kind));
    log.check(
        named.as_ref().is_some_and(|(_, kind)| {
            *kind == ProofBudgetKind::Cvc5UnitsPerApp || *kind == ProofBudgetKind::Z3UnitsPerApp
        }),
        format!(
            "it is refused, naming the budget, and not admitted after a wait (the clock says {took} ms): {named:?}"
        ),
    );
    stopped_at(
        refused.spent.cvc5,
        calibrated.cvc5_per_app,
        "that app's cvc5 units",
        log,
    );
    stopped_at(refused.spent.z3, calibrated.z3_per_app, "that app's z3 units", log);
    let again = prove(tools, &rules, &calibrated, &mut ProofStore::default())?;
    log.check(again == refused, "that refusal is the same every time, to the unit");
    let mut store = ProofStore::default();
    prove(tools, &rules, &calibrated, &mut store)?;
    let retried = prove(tools, &rules, &calibrated, &mut store)?;
    log.check(
        retried.out_of_budget() == refused.out_of_budget() && retried.spent == refused.spent && retried.reused > 0,
        format!(
            "trying again, with the {} proofs it left behind, buys it nothing: {:?}",
            retried.reused,
            retried.out_of_budget()
        ),
    );
    Ok(())
}

/// A fixture rule that needs three times its own budget, in an app that fits overall.
fn a_rule_needing_three_times_is_refused(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let calibrated = ProofBudget::CALIBRATED;
    let per_rule = calibrated.cvc5_per_rule.0;
    let mut links = 10;
    let hard = loop {
        let rules = [rule_of("the_hard_rule", vec![chain("hard", links)])];
        let need = prove(tools, &rules, &wide_open(), &mut ProofStore::default())?;
        if need.spent.cvc5 >= 3 * per_rule {
            break rules;
        }
        links += 20;
    };
    let easy = rule_of("the_easy_rule", vec![chain("easy", 3)]);
    let rules = [
        easy.clone(),
        hard[0].clone(),
        rule_of("the_rule_after_it", vec![chain("after", 3)]),
    ];
    let need = prove(tools, &rules, &wide_open(), &mut ProofStore::default())?;
    let hard_needs = need.rules[1].spent.cvc5;
    log.check(
        hard_needs >= 3 * per_rule
            && need.spent.cvc5 <= calibrated.cvc5_per_app.0
            && need.spent.z3 <= calibrated.z3_per_app.0
            && need.spent.steps <= calibrated.steps_per_app.0,
        format!(
            "a fixture rule needs {hard_needs} cvc5 units, three times its {per_rule}, in an app of {} of its {}, z3 {} of {} and checker {} of {}",
            need.spent.cvc5,
            calibrated.cvc5_per_app.0,
            need.spent.z3,
            calibrated.z3_per_app.0,
            need.spent.steps,
            calibrated.steps_per_app.0
        ),
    );
    log.check(
        need.rules
            .iter()
            .all(|rule| matches!(rule.outcome, ProofOutcome::Accepted(_))),
        "with room for it, the hard rule is proved, so a refusal is only its size",
    );
    let refused = prove(tools, &rules, &calibrated, &mut ProofStore::default())?;
    log.check(
        refused.out_of_budget() == Some(("the_hard_rule", ProofBudgetKind::Cvc5UnitsPerRule)),
        format!(
            "it is refused, naming that rule and its budget: {:?}",
            refused.out_of_budget()
        ),
    );
    log.check(
        matches!(refused.rules[0].outcome, ProofOutcome::Accepted(_))
            && matches!(refused.rules[2].outcome, ProofOutcome::Accepted(_)),
        "the rules beside it are proved, so a hard rule starves no other",
    );
    Ok(())
}

/// A question cvc5 would take seconds over, past a rule's budget while it is still searching. So told no
/// budget, or waited on by a clock, it would run on, and told what is left it stops there. cvc5 writes a
/// proof out without looking at its count, so what it reached inside a budget can end past it: that is
/// counted in full and refused, so an app admitted is always inside its budget. Here it never gets that far.
fn a_solver_stops_at_what_is_left(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let calibrated = ProofBudget::CALIBRATED;
    let rules: Vec<RuleQuestions> = (0..6)
        .map(|at| rule_of(&format!("pigeons_{at}"), vec![pigeons(&format!("p{at}"), 10)]))
        .collect();
    let began = Instant::now();
    let refused = prove(tools, &rules, &calibrated, &mut ProofStore::default())?;
    let took = began.elapsed().as_millis();
    log.check(
        refused.out_of_budget() == Some(("pigeons_0", ProofBudgetKind::Cvc5UnitsPerRule)),
        format!(
            "a question past any budget is refused, naming its rule (the clock says {took} ms): {:?}",
            refused.out_of_budget()
        ),
    );
    stopped_at(
        refused.rules[0].spent.cvc5,
        calibrated.cvc5_per_rule,
        "that rule's cvc5 units",
        log,
    );
    stopped_at(
        refused.spent.cvc5,
        calibrated.cvc5_per_app,
        "the app's cvc5 units, over all of them",
        log,
    );
    log.check(
        refused.rules.last().and_then(|rule| rule.ran_out) == Some(ProofBudgetKind::Cvc5UnitsPerApp),
        "the last of them finds the app's budget gone, and that is what it names",
    );
    Ok(())
}

/// Each unit is held by name, per rule and per app.
fn each_proof_budget_is_refused_by_name(tools: &Tools, log: &mut Log) -> Result<(), String> {
    let rules = [
        rule_of("the_first_rule", vec![chain("first", 3)]),
        rule_of("the_second_rule", vec![chain("second", 3)]),
    ];
    let need = prove(tools, &rules, &wide_open(), &mut ProofStore::default())?;
    let first = need.rules[0].spent;
    let wide = wide_open();
    let cases = [
        (
            ProofBudget {
                cvc5_per_rule: Count(first.cvc5 / 2),
                ..wide
            },
            "the_first_rule",
            ProofBudgetKind::Cvc5UnitsPerRule,
        ),
        (
            ProofBudget {
                cvc5_per_app: Count(first.cvc5 + first.cvc5 / 2),
                ..wide
            },
            "the_second_rule",
            ProofBudgetKind::Cvc5UnitsPerApp,
        ),
        (
            ProofBudget {
                z3_per_rule: Count(first.z3 / 2),
                ..wide
            },
            "the_first_rule",
            ProofBudgetKind::Z3UnitsPerRule,
        ),
        (
            ProofBudget {
                z3_per_app: Count(first.z3 + first.z3 / 2),
                ..wide
            },
            "the_second_rule",
            ProofBudgetKind::Z3UnitsPerApp,
        ),
        (
            ProofBudget {
                steps_per_rule: Count(first.steps / 2),
                ..wide
            },
            "the_first_rule",
            ProofBudgetKind::CheckerStepsPerRule,
        ),
        (
            ProofBudget {
                steps_per_app: Count(first.steps + first.steps / 2),
                ..wide
            },
            "the_second_rule",
            ProofBudgetKind::CheckerStepsPerApp,
        ),
    ];
    for (budget, rule, kind) in cases {
        let proof = prove(tools, &rules, &budget, &mut ProofStore::default())?;
        log.check(
            proof.out_of_budget() == Some((rule, kind)),
            format!(
                "past its {kind}, {rule} is refused, naming it: {:?}",
                proof.out_of_budget()
            ),
        );
    }
    Ok(())
}

/// How a false rule's run came back, if it did.
fn false_with_a_run<M>(ending: &Ending<M>) -> bool {
    matches!(
        ending,
        Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_)
    )
}

/// Every planted mutant the stand-ins hold, each a rule some step of theirs breaks, comes back with its
/// counterexample inside the same budgets, and the verdict on it is a refusal that carries that run.
/// The rules they must clear, clear.
fn mutants_are_rejected_inside_the_budgets<F: Twin>(name: &str, fixture: F, log: &mut Log) {
    let began = Instant::now();
    let report = explore_app(&fixture, &Budget::CALIBRATED);
    let took = began.elapsed().as_millis();
    log.check(
        report.out_of_budget().is_none(),
        format!(
            "{name}: its {} rules explore inside the budgets, {} states of {} (the clock says {took} ms): {:?}",
            report.rules.len(),
            report.states,
            Budget::CALIBRATED.states_per_app.0,
            report.out_of_budget()
        ),
    );
    let ending = |rule: &str| {
        report
            .rules
            .iter()
            .find(|one| one.rule.as_deref() == Some(rule))
            .map(|one| &one.ending)
    };
    let expected_false = fixture
        .known()
        .iter()
        .filter(|(_, known)| matches!(known, Known::FalseAt(_)))
        .map(|(rule, _)| *rule)
        .chain(
            fixture
                .known_liveness()
                .iter()
                .filter(|(_, known)| !matches!(known, KnownLiveness::Holds))
                .map(|(rule, _)| *rule),
        )
        .collect::<Vec<_>>();
    let expected_clear = fixture
        .known()
        .iter()
        .filter(|(_, known)| matches!(known, Known::Holds))
        .map(|(rule, _)| *rule)
        .chain(
            fixture
                .known_liveness()
                .iter()
                .filter(|(_, known)| matches!(known, KnownLiveness::Holds))
                .map(|(rule, _)| *rule),
        )
        .collect::<Vec<_>>();
    for rule in &expected_false {
        let Some(ending) = ending(rule) else {
            log.check(false, format!("{name}: no search of its mutant {rule}"));
            continue;
        };
        let rejected = false_with_a_run(ending).then(|| {
            let facts = Facts {
                kind: VerdictRuleKind::Safety,
                reach: Reach::OneActor,
                exploration: Exploration::FoundARun,
                proof: ProofOutcome::NotTried,
                assumes: Assumes::OnlyWhatTheKernelDoes,
            };
            let basis = Basis::today(String::new(), this_checker(), Vec::new(), Vec::new());
            issue(facts, basis, Some(format!("{rule}: a replayed run")), None)
        });
        let refused = matches!(
            rejected
                .as_ref()
                .map(|issued| issued.as_ref().map(|issued| issued.verdict())),
            Some(Ok(Verdict::Rejected(RefusedAs::False)))
        );
        log.check(
            refused,
            format!("{name}: the planted mutant {rule} is rejected with its counterexample"),
        );
    }
    for rule in &expected_clear {
        log.check(
            ending(rule).is_some_and(|ending| matches!(ending, Ending::Exhausted)),
            format!("{name}: the rule {rule} clears"),
        );
    }
    log.check(
        !(expected_false.is_empty() && expected_clear.is_empty()),
        format!("{name}: it says what it must find"),
    );
}

/// B-04's two refusals for exploring, at the calibrated numbers.
fn exploring_past_a_budget_is_refused(log: &mut Log) {
    let calibrated = Budget::CALIBRATED;
    let per_rule = calibrated.states_per_rule.0;
    let per_app = calibrated.states_per_app.0;
    let fits = Climb::top_needing(per_rule) - 1;
    let rules = 2 * per_app / Climb::needs(fits) + 1;
    let app = Climb {
        tops: vec![fits; rules as usize],
    };
    let need: u64 = (0..rules).map(|_| Climb::needs(fits)).sum();
    log.check(
        need >= 2 * per_app && Climb::needs(fits) <= per_rule,
        format!("a fixture app of {rules} rules needs {need} explored states, twice its {per_app}, each within a rule's {per_rule}"),
    );
    let report = explore_app(&app, &calibrated);
    log.check(
        report.out_of_budget().map(|(_, kind)| kind) == Some(BudgetKind::StatesPerApp),
        format!("it is refused, naming the budget: {:?}", report.out_of_budget()),
    );
    log.check(
        report.states <= per_app && report.rules.iter().map(|rule| rule.spent()).sum::<u64>() <= per_app + per_rule,
        format!("it stopped at the budget: {} states explored", report.states),
    );
    let hard = Climb::top_needing(3 * per_rule);
    let app = Climb {
        tops: vec![10, hard, 10],
    };
    log.check(
        Climb::needs(hard) >= 3 * per_rule && Climb::needs(hard) + 2 * Climb::needs(10) <= per_app,
        format!(
            "a fixture rule needs {} explored states, three times its {per_rule}, in an app that fits its {per_app}",
            Climb::needs(hard)
        ),
    );
    let report = explore_app(&app, &calibrated);
    let name = Climb::rule_name(1);
    log.check(
        report.out_of_budget() == Some((name.as_str(), BudgetKind::StatesPerRule)),
        format!("it is refused, naming that rule: {:?}", report.out_of_budget()),
    );
    log.check(
        matches!(report.rules[0].ending, Ending::Exhausted) && matches!(report.rules[2].ending, Ending::Exhausted),
        "the rules beside it finish, so a hard rule starves no other",
    );
    let narrow = Budget {
        bytes_per_state: Bytes(100),
        ..calibrated
    };
    let report = explore_app(&Wide, &narrow);
    log.check(
        report.out_of_budget().map(|(_, kind)| kind) == Some(BudgetKind::BytesPerState),
        format!(
            "states that cost more bytes than its budget are refused, naming it: {:?}",
            report.out_of_budget()
        ),
    );
}

pub fn run(solvers: &str, scratch: &str, log: &mut Log) -> Result<(), String> {
    let tools = tools_at(solvers, scratch)?;
    the_numbers_stand_for_under_six_seconds(log)?;
    the_apps_fit(&tools, log)?;
    a_change_reproves_only_what_it_changed(&tools, log)?;
    a_stored_proof_changes_no_answer(&tools, log)?;
    an_app_needing_twice_is_refused(&tools, log)?;
    a_rule_needing_three_times_is_refused(&tools, log)?;
    a_solver_stops_at_what_is_left(&tools, log)?;
    each_proof_budget_is_refused_by_name(&tools, log)?;
    crate::gate_checks::run(&tools, log)?;
    mutants_are_rejected_inside_the_budgets("orders", Orders, log);
    mutants_are_rejected_inside_the_budgets("seats", Seats, log);
    mutants_are_rejected_inside_the_budgets("wide", Wide, log);
    mutants_are_rejected_inside_the_budgets("approvals", Approvals, log);
    mutants_are_rejected_inside_the_budgets("registry", Registry, log);
    mutants_are_rejected_inside_the_budgets("calls", Calls { journal_only: true }, log);
    exploring_past_a_budget_is_refused(log);
    a_state_costs_what_b04_allows(Orders, log);
    a_state_costs_what_b04_allows(Seats, log);
    a_state_costs_what_b04_allows(Registry, log);
    a_state_costs_what_b04_allows(Wide, log);
    // As checks/48-explorer-search does: the counter, else valgrind, else this part could not run here.
    if has_instruction_counter()? {
        compare_instructions(log)?;
    } else if has_valgrind() {
        compare_by_valgrind(scratch, log)?;
    } else {
        log.could_not_run(
            "B-04's instructions per generated state beside Stateright's: this machine has no hardware counter and no \
             valgrind (the laptop's hourly run is in no gate)",
        );
    }
    println!(
        "not yet, so B-04 is not met in full: the corpus apps aren't here, since those are private and run on the \
         laptop only (`explorer-check gate-times`), and they are written against the proposed library, which the \
         loader refuses. What is here is apps the loader takes, through the install checks' own second step"
    );
    Ok(())
}

/// The least of several runs, in milliseconds, since what else a shared machine is doing only ever adds.
fn least_ms(run: &mut dyn FnMut() -> Result<(), String>) -> Result<f64, String> {
    let mut least = f64::MAX;
    for _ in 0..7 {
        let began = Instant::now();
        run()?;
        least = least.min(began.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(least)
}

/// What the numbers in `proofs/budget/calibration.txt` were worked out from: run once, on the reference
/// machine, and read by a person. The clock is only ever read here.
pub fn calibrate(solvers: &str, scratch: &str) -> Result<(), String> {
    let tools = tools_at(solvers, scratch)?;
    let wide = Count(4_000_000_000);
    let shown = |failure: temper_admission::solvers::SolverFailure| format!("{failure:?}");
    let trivial = "(assert false)\n";
    let start = least_ms(&mut || ask_cvc5_counted(&tools, trivial, wide).map(|_| ()).map_err(shown))?;
    println!("cvc5 start: {start:.1} ms");
    let z3_start = least_ms(&mut || second_opinion_counted(&tools, trivial, wide).map(|_| ()).map_err(shown))?;
    println!("z3 start: {z3_start:.1} ms");
    for links in [10, 25, 50, 100, 200, 300] {
        let question = chain("c", links);
        let (answer, used) = ask_cvc5_counted(&tools, &question, wide).map_err(shown)?;
        let ms = least_ms(&mut || ask_cvc5_counted(&tools, &question, wide).map(|_| ()).map_err(shown))?;
        let rate = used.0 as f64 / (ms - start).max(0.001);
        println!(
            "cvc5 chain {links}: {} units, {ms:.1} ms, {rate:.0} units/ms past its start",
            used.0
        );
        let (z3_used, z3_ms) = {
            let (_, used) = second_opinion_counted(&tools, &question, wide).map_err(shown)?;
            (
                used.0,
                least_ms(&mut || {
                    second_opinion_counted(&tools, &question, wide)
                        .map(|_| ())
                        .map_err(shown)
                })?,
            )
        };
        println!("z3 chain {links}: {z3_used} units, {z3_ms:.1} ms");
        if let temper_admission::solvers::Answer::Unsat { proof } = answer {
            let mut terms = temper_step::terms::Terms::new();
            let read =
                temper_check::checker::text::read_question(&mut terms, &question).map_err(|why| format!("{why:?}"))?;
            let translated = translate(&proof, &read.obligation.hex()).map_err(|why| format!("{why:?}"))?;
            let mut steps = 0;
            let checker_ms = least_ms(&mut || {
                let mut trace = Trace::default();
                let accepted = check_within(&question, &translated, &[], &mut trace, Count(u64::MAX)).is_ok();
                steps = trace.commands_run;
                accepted
                    .then_some(())
                    .ok_or_else(|| "the checker refused a chain".to_string())
            })?;
            println!(
                "checker chain {links}: {steps} steps, {checker_ms:.2} ms, {:.0} steps/ms",
                steps as f64 / checker_ms.max(0.001)
            );
        }
    }
    let hard =
        fs::read_to_string(format!("{QUESTIONS}/descending_forever_says_unknown.smt2")).map_err(|e| e.to_string())?;
    for units in [100_000, 500_000, 2_000_000] {
        let ms = least_ms(&mut || {
            second_opinion_counted(&tools, &hard, Count(units))
                .map(|_| ())
                .map_err(shown)
        })?;
        println!(
            "z3 on a question it can't answer, {units} units: {ms:.1} ms, {:.0} units/ms past its start",
            units as f64 / (ms - z3_start).max(0.001)
        );
    }
    for (name, rules) in read_apps()? {
        for rule in rules {
            for question in &rule.questions {
                let (answer, used) = ask_cvc5_counted(&tools, question, wide).map_err(shown)?;
                let ms = least_ms(&mut || ask_cvc5_counted(&tools, question, wide).map(|_| ()).map_err(shown))?;
                let (_, z3_used) = second_opinion_counted(&tools, question, wide).map_err(shown)?;
                let steps = match answer {
                    temper_admission::solvers::Answer::Unsat { proof } => proof.lines().count(),
                    _ => 0,
                };
                println!(
                    "{name}/{}: cvc5 {} units, z3 {} units, {steps} proof lines, {ms:.1} ms",
                    rule.rule, used.0, z3_used.0
                );
            }
        }
    }
    fn explored<F: ExploreStep>(name: &str, fixture: F, budget: &Budget) -> Result<(), String> {
        let report = explore_app(&fixture, budget);
        let ms = least_ms(&mut || {
            explore_app(&fixture, budget);
            Ok(())
        })?;
        let spent: u64 = report.rules.iter().map(|rule| rule.spent()).sum();
        println!(
            "explorer {name}: {spent} explored states, biggest rule {}, {ms:.2} ms, {:.0} a millisecond",
            report.rules.iter().map(|rule| rule.spent()).max().unwrap_or(0),
            spent as f64 / ms.max(0.001)
        );
        Ok(())
    }
    let open = Budget {
        states_per_rule: Count(u64::MAX),
        states_per_app: Count(u64::MAX),
        ..Budget::CALIBRATED
    };
    explored("orders", Orders, &open)?;
    explored("seats", Seats, &open)?;
    explored("wide", Wide, &open)?;
    explored("approvals", Approvals, &open)?;
    explored("registry", Registry, &open)?;
    explored("calls", Calls { journal_only: true }, &open)?;
    explored("climb 100", Climb { tops: vec![100] }, &open)?;
    explored("climb 500", Climb { tops: vec![500] }, &open)
}
