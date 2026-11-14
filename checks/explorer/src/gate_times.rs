//! Whether the install checks' second step works and is fast on users' apps: `explorer-check gate-times <solvers>
//! <out.json or -> <names|counts>[+further] <app>..`. Each app is a spec file, or a directory holding one with the module
//! sources it names. It runs the one step and says, per app, what its rules got and what it cost, in B-04's units
//! and by the clock, which is only ever read here. `counts` prints no name out of an app, which is how a private
//! app runs: its table holds its file's stem and numbers. A budget here is B-04's unless it says otherwise, and
//! what runs past one is a measurement of what an app would need, which decides nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::time::Instant;

use temper_admission::proof_budget::{ProofBudget, ProofStore, RuleQuestions, prove_app};
use temper_admission::rules::{explore_rules, judge_rules, questions_of};
use temper_admission::solvers::Tools;
use temper_admission::tool_lock::compare_at;
use temper_check::checker::verdict::ProofOutcome;
use temper_check::explorer::Budget;
use temper_check::explorer::report::Ending;
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::Asking;
use temper_ir::kinds::App;
use temper_ir::kinds::rule::RuleForm;
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING, REAL_APP_SECOND_STEP_WITHIN};
use temper_ir::verdict_record::RuleOutcome;

/// How much further than its budget a search is let go, to see what it would need.
const SEARCH_PAST_THE_BUDGET: u64 = 4;
/// How many times one app's step runs, for the clock.
const RUNS: usize = 3;
const MANY_RUNS_UNDER_MS: f64 = 1000.0;

fn tools_at(solvers: &str) -> Result<Tools, String> {
    let tools = Tools {
        cvc5: format!("{solvers}/cvc5"),
        z3: format!("{solvers}/z3"),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    for (tool, path) in [("cvc5", &tools.cvc5), ("z3", &tools.z3)] {
        compare_at(tool, path).map_err(|refusal| refusal.to_string())?;
    }
    Ok(tools)
}

fn files_of(path: &str) -> Result<Vec<BundleFile>, String> {
    let at = Path::new(path);
    let mut names = Vec::new();
    if at.is_dir() {
        for entry in fs::read_dir(at).map_err(|e| format!("{path}: {e}"))? {
            names.push(entry.map_err(|e| format!("{path}: {e}"))?.path());
        }
        names.sort();
    } else {
        names.push(at.to_path_buf());
    }
    let mut files = Vec::new();
    for name in names {
        let is_spec = name.extension().is_some_and(|extension| extension == "qnt");
        let is_source = name.extension().is_some_and(|extension| extension == "rs");
        if !is_spec && !is_source {
            continue;
        }
        let text = fs::read_to_string(&name).map_err(|e| format!("{}: {e}", name.display()))?;
        let text = if is_spec {
            generate_marked_part(&text).unwrap_or(text)
        } else {
            text
        };
        files.push(BundleFile {
            path: name.display().to_string(),
            text,
        });
    }
    Ok(files)
}

/// A number's place in sorted numbers, by the nearest rank.
fn percentile(sorted: &[f64], percent: usize) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (percent * sorted.len()).div_ceil(100);
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn median(numbers: &mut [f64]) -> f64 {
    numbers.sort_by(f64::total_cmp);
    numbers.get(numbers.len() / 2).copied().unwrap_or(0.0)
}

#[derive(Default)]
struct Row {
    fields: Vec<(String, String)>,
}

impl Row {
    fn add(&mut self, key: &str, value: impl ToString) {
        self.fields.push((key.to_string(), value.to_string()));
    }

    fn text(&mut self, key: &str, value: &str) {
        self.fields.push((key.to_string(), format!("\"{}\"", value.replace(['"', '\\'], "'"))));
    }

    fn json(&self) -> String {
        let parts: Vec<String> = self.fields.iter().map(|(key, value)| format!("\"{key}\":{value}")).collect();
        format!("{{{}}}", parts.join(","))
    }
}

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

/// What a proof came to, as a word.
fn word_of(outcome: &ProofOutcome) -> &'static str {
    match outcome {
        ProofOutcome::Accepted(_) => "accepted",
        ProofOutcome::CheckerRefused => "checker_refused",
        ProofOutcome::SolverSaidUnsatWithNoProof => "unsat_no_proof",
        ProofOutcome::SolverSaidUnknown => "unknown",
        ProofOutcome::SolverFoundAModel => "model",
        ProofOutcome::Unsupported => "unsupported",
        ProofOutcome::BudgetExhausted => "out_of_budget",
        ProofOutcome::NotTried => "not_tried",
    }
}

fn tally(into: &mut BTreeMap<String, u64>, key: impl ToString) {
    *into.entry(key.to_string()).or_default() += 1;
}

fn tally_json(tallied: &BTreeMap<String, u64>) -> String {
    let parts: Vec<String> = tallied.iter().map(|(key, value)| format!("\"{key}\":{value}")).collect();
    format!("{{{}}}", parts.join(","))
}

fn forms_of(app: &App) -> (u64, u64, u64, u64) {
    let (mut single, mut cross, mut liveness, mut step) = (0, 0, 0, 0);
    for rule in &app.rules {
        match rule.form {
            RuleForm::SingleRecord { .. } => single += 1,
            RuleForm::CrossRecord { .. } => cross += 1,
            RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } => liveness += 1,
            RuleForm::Step { .. } => step += 1,
            RuleForm::Policy { .. } => {}
        }
    }
    (single, cross, liveness, step)
}

/// One app, every way it is measured.
fn measure(
    label: &str,
    path: &str,
    tools: &Tools,
    (names, look_further): (bool, bool),
    refused_rules: &mut BTreeMap<String, u64>,
) -> Result<(Row, f64), String> {
    let mut row = Row::default();
    row.text("app", label);
    let began = Instant::now();
    let files = files_of(path)?;
    let bytes: usize = files.iter().map(|file| file.text.len()).sum();
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let loaded = load(&files, &ceilings);
    let load_ms = began.elapsed().as_secs_f64() * 1000.0;
    row.add("bytes", bytes);
    row.add("load_ms", format!("{load_ms:.2}"));
    let admitted = match loaded {
        Ok(admitted) => admitted,
        Err(refusal) => {
            // A refusal can name a spec's own words, and only its kind goes in the table.
            let shown = format!("{refusal:?}");
            let shown: String = shown.chars().take_while(|c| *c != ' ' && *c != '(').collect();
            row.text("load_refused", &shown);
            return Ok((row, 0.0));
        }
    };
    let app = admitted.ir;
    let (single, cross, liveness, step) = forms_of(&app);
    row.add("records", app.records.len());
    row.add("actions", app.actions.len());
    row.add("rules", app.rules.len());
    row.add("single_record", single);
    row.add("cross_record", cross);
    row.add("liveness", liveness);
    row.add("step_rules", step);

    // The install checks' rule step itself, under B-04's budgets, a few times for the clock.
    let mut walls = Vec::new();
    let mut judged = None;
    for _ in 0..RUNS {
        let began = Instant::now();
        let once = judge_rules(&app, tools, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
        let took = began.elapsed().as_secs_f64() * 1000.0;
        walls.push(took);
        judged = Some(once);
        // One run says as much of an app that takes this long.
        if took > MANY_RUNS_UNDER_MS {
            break;
        }
    }
    let judged = judged.ok_or("no run")?;
    let wall = median(&mut walls);
    let mut outcomes = BTreeMap::new();
    let mut ran_out = BTreeMap::new();
    let mut deepest = 0;
    for rule in &judged.rules {
        tally(&mut outcomes, rule.verdict.outcome.word());
        if let Some(budget) = &rule.ran_out {
            tally(&mut ran_out, budget);
        }
        deepest = deepest.max(rule.depth);
        if names {
            println!(
                "{label} {} {}: depth {} states {} tried {} cvc5 {} z3 {} steps {} ran out of {:?}",
                rule.verdict.rule,
                rule.verdict.outcome.word(),
                rule.depth,
                rule.states,
                rule.tried,
                rule.spent.cvc5,
                rule.spent.z3,
                rule.spent.steps,
                rule.ran_out
            );
        }
    }
    let count_of = |outcome: RuleOutcome| outcomes.get(outcome.word()).copied().unwrap_or(0);
    row.add("proven", count_of(RuleOutcome::Proven));
    row.add("runtime_enforced", count_of(RuleOutcome::RuntimeEnforced));
    row.add("rejected_false", count_of(RuleOutcome::RejectedFalse));
    row.add("rejected_needs_coordination", count_of(RuleOutcome::RejectedNeedsCoordination));
    row.add("rejected_not_yet_proven", count_of(RuleOutcome::RejectedNotYetProven));
    row.add("out_of_budget", tally_json(&ran_out));
    row.add("rules_out_of_budget", judged.rules.iter().filter(|rule| rule.ran_out.is_some()).count());
    row.add("explored_states", judged.explored);
    row.add("stored_states", judged.states);
    row.add("deepest", deepest);
    row.add("cvc5_units", judged.spent.cvc5);
    row.add("z3_units", judged.spent.z3);
    row.add("checker_steps", judged.spent.steps);
    row.add("solver_starts", judged.asked);
    row.add("wall_ms", format!("{wall:.2}"));
    row.add("defect", judged.defect.is_some());
    row.add("under_a_second", wall < 1000.0);

    // The parts, once, so that a slow app says which part was slow.
    let began = Instant::now();
    let report = explore_rules(&app, &Budget::CALIBRATED);
    let explore_ms = began.elapsed().as_secs_f64() * 1000.0;
    println!("{label}: the second step {wall:.0} ms, its search {explore_ms:.0} ms");
    let began = Instant::now();
    let questions = questions_of(&app, Asking::OnePerRule);
    let questions_ms = began.elapsed().as_secs_f64() * 1000.0;
    row.add("explore_ms", format!("{explore_ms:.2}"));
    row.add("questions_ms", format!("{questions_ms:.2}"));
    row.add("bytes_per_state_most", report.rules.iter().map(|rule| rule.bytes_per_state()).max().unwrap_or(0));
    let mut endings = BTreeMap::new();
    for rule in &report.rules {
        tally(
            &mut endings,
            match rule.ending {
                Ending::Broken(_) => "false",
                Ending::NeverAnswered(_) => "never_answered",
                Ending::SendRefused(_) => "send_refused",
                Ending::Exhausted => "exhausted",
                Ending::HitDepthBound => "depth_bound",
                Ending::RanOutOfBudget(_) => "ran_out",
                Ending::AssignmentsPastBudget { .. } => "assignments_past_budget",
                Ending::CheckerDefect(_) => "checker_defect",
            },
        );
    }
    row.add("search_endings", tally_json(&endings));

    // Every rule that has a question, whatever its search did: what the solvers and the checker make of it.
    let all: Vec<RuleQuestions> = questions
        .iter()
        .filter(|(_, why)| why.is_none())
        .map(|(question, _)| question.clone())
        .collect();
    row.add("rules_with_a_question", all.len());
    row.add("question_bytes_most", all.iter().flat_map(|rule| &rule.questions).map(String::len).max().unwrap_or(0));
    let mut false_yet_accepted = 0_u64;
    let found_false: Vec<&str> = report
        .rules
        .iter()
        .filter(|rule| matches!(rule.ending, Ending::Broken(_)))
        .filter_map(|rule| rule.rule.as_deref())
        .collect();
    for (name, budget) in [("in_budget", ProofBudget::CALIBRATED), ("wide", wide_open())] {
        let began = Instant::now();
        let proved = prove_app(tools, &all, &budget, &mut ProofStore::default()).map_err(|failure| format!("{failure:?}"))?;
        let ms = began.elapsed().as_secs_f64() * 1000.0;
        let mut words = BTreeMap::new();
        for rule in &proved.rules {
            tally(&mut words, word_of(&rule.outcome));
            // A concrete run shows it false and the checker took a proof of it: the two sides of the one step differ.
            if name == "wide" && matches!(rule.outcome, ProofOutcome::Accepted(_)) && found_false.contains(&rule.rule.as_str()) {
                false_yet_accepted += 1;
            }
            if let Some(refused) = &rule.refused
                && name == "wide"
            {
                let rule_word = refused.proof_rule.clone().unwrap_or_else(|| "(no step)".to_string());
                tally(refused_rules, format!("{rule_word}: {:?}", refused.refusal.why));
            }
            if names && name == "wide" {
                println!(
                    "{label} {} proof: {} cvc5 {} z3 {} steps {} {:?}",
                    rule.rule,
                    word_of(&rule.outcome),
                    rule.spent.cvc5,
                    rule.spent.z3,
                    rule.spent.steps,
                    rule.refused
                );
            }
        }
        row.add(&format!("proof_{name}"), tally_json(&words));
        row.add(&format!("proof_{name}_cvc5"), proved.spent.cvc5);
        row.add(&format!("proof_{name}_z3"), proved.spent.z3);
        row.add(&format!("proof_{name}_steps"), proved.spent.steps);
        row.add(&format!("proof_{name}_starts"), proved.asked);
        row.add(&format!("proof_{name}_ms"), format!("{ms:.2}"));
    }

    row.add("false_yet_accepted", false_yet_accepted);

    // One question per move, as Lean's model asks: how many a rule comes to under one start each.
    let per_move: usize = questions_of(&app, Asking::OnePerMove).iter().map(|(rule, _)| rule.questions.len()).sum();
    row.add("questions_one_per_move", per_move);

    // A search let go further than its budget, to see what it would need, which can take minutes where a budget stops
    // it in a second.
    if !look_further {
        return Ok((row, wall));
    }
    let further = Budget {
        states_per_rule: Count(Budget::CALIBRATED.states_per_rule.0 * SEARCH_PAST_THE_BUDGET),
        states_per_app: Count(Budget::CALIBRATED.states_per_app.0 * SEARCH_PAST_THE_BUDGET),
        ..Budget::CALIBRATED
    };
    let began = Instant::now();
    let further_report = explore_rules(&app, &further);
    let further_ms = began.elapsed().as_secs_f64() * 1000.0;
    let exhausted = further_report.rules.iter().filter(|rule| matches!(rule.ending, Ending::Exhausted)).count();
    let found = further_report
        .rules
        .iter()
        .filter(|rule| matches!(rule.ending, Ending::Broken(_) | Ending::NeverAnswered(_) | Ending::SendRefused(_)))
        .count();
    row.add("search_further_exhausted", exhausted);
    row.add("search_further_false", found);
    row.add("search_further_ms", format!("{further_ms:.2}"));
    Ok((row, wall))
}

pub fn run(solvers: &str, out: &str, how: &str, apps: &[&str]) -> Result<(), String> {
    let tools = tools_at(solvers)?;
    let names = how.starts_with("names");
    let look_further = how.ends_with("+further");
    let mut rows = Vec::new();
    let mut walls = Vec::new();
    let mut refused_rules = BTreeMap::new();
    for path in apps {
        let label = Path::new(path)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let began = Instant::now();
        let (row, wall) = measure(&label, path, &tools, (names, look_further), &mut refused_rules)?;
        println!("{} ({:.1} s all told)", row.json(), began.elapsed().as_secs_f64());
        if wall > 0.0 {
            walls.push(wall);
        }
        rows.push(row);
    }
    walls.sort_by(f64::total_cmp);
    let under = walls.iter().filter(|wall| **wall < 1000.0).count();
    let limit_ms = REAL_APP_SECOND_STEP_WITHIN.value().0 as f64;
    let past_the_limit = walls.iter().filter(|wall| **wall >= limit_ms).count();
    let mut text = String::from("{\n \"apps\": [\n");
    for (at, row) in rows.iter().enumerate() {
        let _ = writeln!(text, "  {}{}", row.json(), if at + 1 < rows.len() { "," } else { "" });
    }
    let _ = writeln!(
        text,
        " ],\n \"ms\": {{\"p50\": {:.2}, \"p95\": {:.2}, \"max\": {:.2}}},\n \"apps_through\": {},\n \"under_a_second\": {under},\n \"past_b04_limit\": {past_the_limit},\n \"checker_refused\": {}\n}}",
        percentile(&walls, 50),
        percentile(&walls, 95),
        walls.last().copied().unwrap_or(0.0),
        walls.len(),
        tally_json(&refused_rules)
    );
    if out == "-" {
        print!("{text}");
    } else {
        fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    }
    Ok(())
}
