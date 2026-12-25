//! `proof-gate`: the checks' run of the small checker on cvc5's proofs (S-VERIFY-03).
//!
//! `checks/43-small-checker` runs it with the pinned tools. For every question in the manifest it asks
//! cvc5, translates the proof it wrote, has the checker judge it, has Ethos and Logos judge what the
//! solver wrote, puts each question the checker accepted to Z3, and runs the checker on the mutation
//! corpus made from each proof, every mutant of which it must refuse. A question's verdict comes from the
//! verdict code, on what these tools in fact answered, and its basis is read against what this run
//! read and passed in. It also holds the checker to each case Lean's checker is held to, with no Lean.
//!
//! Its last line is `gate: pass`, `gate: fail` or `gate: could-not-run`, and the script turns each into
//! its exit code. The questions here are the manifest's, written by hand, and an app's rules go through `rules`.

use std::collections::{BTreeMap, BTreeSet};

use temper_lean::lean_emit::{
    DirectLeanVc, RuleEmitStatus, emit_bundle_bytes_to_lean, emit_bundle_files_to_lean, render_module_lean_with_direct,
};
mod lean_proof;

use lean_proof::LeanVerdict;
use temper_check::checker::basis::{Basis, Bound, Issued, KernelFact, issue};
use temper_check::checker::hash::Hash;
use temper_check::checker::schema::instances_of_row;
use temper_check::checker::table::{Form, RULES, table_text, this_checker};
use temper_check::checker::text::{read_question, read_sexps};
use temper_check::checker::verdict::{
    Assumes, Exploration, Facts, ProofOutcome, Reach, RefusedAs, RuleKind, Verdict, verdict_of,
};
use temper_check::checker::{Acceptance, Lemma, Refusal, Trace, Why, check, check_traced};
use temper_check::loader::{BundleFile, load, load_bundle_text};
use temper_check::loader_checks::Ceilings;
use temper_io::{
    ExitCode, arguments, canonical_path, files_in, make_directories, read_bytes, read_text, run_with_env, say,
    write_text,
};
use temper_ir::hash::sha256 as ir_sha256;
use temper_ir::kinds::module::ModuleContract;
use temper_ir::limits::{CVC5_WORK, DESTINATION_DEADLINE_CEILING, RUN_OUT_WORK};
use temper_lean::mutation::{Kind, mutants_of};
use temper_lean::verus_vc;
use temper_solvers::module_proof::proof_file_given;
use temper_solvers::opaque_core::{StandIn, asked_in};
use temper_solvers::solvers::{
    Answer, FOR_VERUS, Judged, SecondOpinion, SolverFailure, StepClaim, Tools, ask_cvc5, ask_cvc5_told, cvc5_version,
    ethos_accepts, judge_claims, logos_accepts, second_opinion, translate,
};
use temper_solvers::tool_lock::{ToolRefusal, compare_at};
use temper_step::terms::{FALSE, TRUE, Terms};

/// What stops a run from being a result at all, which is no pass and no failure.
struct CouldNotRun;

impl From<temper_io::IoFailure> for CouldNotRun {
    fn from(failure: temper_io::IoFailure) -> Self {
        say(&format!("could not run: {} ({})", failure.doing, failure.kind));
        CouldNotRun
    }
}

impl From<ToolRefusal> for CouldNotRun {
    fn from(refusal: ToolRefusal) -> Self {
        say(&format!("could not run: {refusal}"));
        CouldNotRun
    }
}

impl From<SolverFailure> for CouldNotRun {
    fn from(failure: SolverFailure) -> Self {
        say(&format!("could not run a solver: {failure:?}"));
        CouldNotRun
    }
}

/// The run's options, each `--name value`.
struct Options(BTreeMap<String, String>);

impl Options {
    fn read(args: &[String]) -> Result<Options, CouldNotRun> {
        let mut options = BTreeMap::new();
        let mut rest = args;
        while let [name, value, others @ ..] = rest {
            let Some(name) = name.strip_prefix("--") else {
                say(&format!("could not run: {name} is no option"));
                return Err(CouldNotRun);
            };
            options.insert(name.to_string(), value.clone());
            rest = others;
        }
        if !rest.is_empty() {
            say("could not run: an option with no value");
            return Err(CouldNotRun);
        }
        Ok(Options(options))
    }

    fn get(&self, name: &str) -> Result<String, CouldNotRun> {
        self.0.get(name).cloned().ok_or_else(|| {
            say(&format!("could not run: no --{name}"));
            CouldNotRun
        })
    }
}

/// One line of the manifest: what must become of a question.
struct Row {
    name: String,
    solver: String,
    checker: String,
    kind: RuleKind,
    reach: Reach,
    assumes: Assumes,
    verdict: String,
}

/// A proof the checker must refuse, the question it tries to prove and why.
struct RefusedRow {
    proof: String,
    question: String,
    why: String,
}

/// A rule the explorer found a run for, and the verdict that must come of it.
struct FoundARunRow {
    kind: RuleKind,
    reach: Reach,
    assumes: Assumes,
    verdict: String,
}

/// A proof that cites a lemma the checker must not hold: the question it tries to prove, the agent's proof
/// whose acceptance it cites, and whether the question handed in with that acceptance is the one it proved.
struct NotHeldRow {
    proof: String,
    question: String,
    lemma: String,
    read_from_its_own: bool,
    /// The acceptance is held as another checker would hold it, read from its own question.
    by_another_checker: bool,
    /// Why it must be refused. A lemma held and cited still adds no fact.
    why: String,
}

/// A proof that cites a lemma over a signature the checker must refuse, and the question it tries to
/// prove. The lemma's proof must be refused, and so must the proof citing it.
struct RefusedLemmaRow {
    proof: String,
    question: String,
    lemma_proof: String,
    lemma_question: String,
    /// Why the lemma's question is refused, in the checker's word for it.
    why: String,
}

/// What the manifest lists.
struct Manifest {
    rows: Vec<Row>,
    agent_rows: Vec<Vec<String>>,
    refused_rows: Vec<RefusedRow>,
    not_held_rows: Vec<NotHeldRow>,
    refused_lemma_rows: Vec<RefusedLemmaRow>,
    found_a_run_rows: Vec<FoundARunRow>,
}

/// A rule's kind, reach and what it assumes, as the manifest writes them.
fn rule_words(kind: &str, reach: &str, assumes: &str) -> Option<(RuleKind, Reach, Assumes)> {
    let kind = match kind {
        "safety" => RuleKind::Safety,
        "liveness" => RuleKind::Liveness,
        _ => return None,
    };
    let reach = match reach {
        "one-actor" => Reach::OneActor,
        "under-a-claim" => Reach::AcrossActorsUnderAClaim,
        "uncovered" => Reach::AcrossActorsUncovered,
        _ => return None,
    };
    let assumes = match assumes {
        "only-the-kernel" => Assumes::OnlyWhatTheKernelDoes,
        "someone-acts" => Assumes::SomeoneActs,
        _ => return None,
    };
    Some((kind, reach, assumes))
}

fn read_manifest(text: &str) -> Result<Manifest, CouldNotRun> {
    let mut rows = Vec::new();
    let mut agent_rows = Vec::new();
    let mut refused_rows = Vec::new();
    let mut not_held_rows = Vec::new();
    let mut refused_lemma_rows = Vec::new();
    let mut found_a_run_rows = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            [first, ..] if first.starts_with('#') => {}
            ["agent", rest @ ..] if !rest.is_empty() => {
                agent_rows.push(rest.iter().map(|word| word.to_string()).collect());
            }
            ["refused", proof, question, why] => refused_rows.push(RefusedRow {
                proof: proof.to_string(),
                question: question.to_string(),
                why: why.to_string(),
            }),
            [
                "lemma-not-held",
                proof,
                question,
                lemma,
                reads @ ("its-own-question" | "this-question" | "another-checkers"),
            ] => {
                not_held_rows.push(NotHeldRow {
                    proof: proof.to_string(),
                    question: question.to_string(),
                    lemma: lemma.to_string(),
                    read_from_its_own: *reads != "this-question",
                    by_another_checker: *reads == "another-checkers",
                    why: "LemmaNotHeld".to_string(),
                });
            }
            ["lemma-held", proof, question, lemma, why] => {
                not_held_rows.push(NotHeldRow {
                    proof: proof.to_string(),
                    question: question.to_string(),
                    lemma: lemma.to_string(),
                    read_from_its_own: true,
                    by_another_checker: false,
                    why: why.to_string(),
                });
            }
            ["lemma-refused", proof, question, lemma_proof, lemma_question, why] => {
                refused_lemma_rows.push(RefusedLemmaRow {
                    proof: proof.to_string(),
                    question: question.to_string(),
                    lemma_proof: lemma_proof.to_string(),
                    lemma_question: lemma_question.to_string(),
                    why: why.to_string(),
                });
            }
            ["found-a-run", kind, reach, assumes, verdict] => {
                let Some((kind, reach, assumes)) = rule_words(kind, reach, assumes) else {
                    return bad_manifest(line);
                };
                found_a_run_rows.push(FoundARunRow {
                    kind,
                    reach,
                    assumes,
                    verdict: verdict.to_string(),
                });
            }
            [name, solver, checker, kind, reach, assumes, verdict] => {
                let Some((kind, reach, assumes)) = rule_words(kind, reach, assumes) else {
                    return bad_manifest(line);
                };
                rows.push(Row {
                    name: name.to_string(),
                    solver: solver.to_string(),
                    checker: checker.to_string(),
                    kind,
                    reach,
                    assumes,
                    verdict: verdict.to_string(),
                });
            }
            _ => return bad_manifest(line),
        }
    }
    Ok(Manifest {
        rows,
        agent_rows,
        refused_rows,
        not_held_rows,
        refused_lemma_rows,
        found_a_run_rows,
    })
}

fn bad_manifest<T>(line: &str) -> Result<T, CouldNotRun> {
    say(&format!("could not run: can't read this manifest line: {line}"));
    Err(CouldNotRun)
}

fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Proven => "proven",
        Verdict::RuntimeEnforced => "runtime-enforced",
        Verdict::Rejected(RefusedAs::False) => "rejected:false",
        Verdict::Rejected(RefusedAs::NeedsCoordination) => "rejected:needs-coordination",
        Verdict::Rejected(RefusedAs::NotYetProven) => "rejected:not-yet-proven",
    }
}

/// What every question of one run is run with.
struct Settings {
    tools: Tools,
    /// The version of the solver that writes the proofs, which every verdict's basis names.
    solver_version: String,
    /// How many mutants to step past each one tried. A full run takes every one.
    every: usize,
    /// Whether Ethos also judges each mutant, which only a run that studies the corpus wants.
    audit: bool,
}

/// How a run is going.
struct Report {
    failures: Vec<String>,
    /// The rows of the table cvc5's proofs reached.
    used: BTreeSet<&'static str>,
    mutants: BTreeMap<Kind, usize>,
    reasons: BTreeMap<String, usize>,
    not_yet: Vec<String>,
    /// What Z3 made of each step of each accepted proof.
    steps: Judged,
    /// A proof cvc5 wrote and the checker accepted, as it wrote it, for the judges to be handed broken.
    a_real_proof: Option<String>,
    /// What the verdicts issued say they rest on, which is what the run prints for the script to read.
    issued_basis: Option<(&'static [&'static str], &'static [&'static str])>,
}

impl Report {
    fn fail(&mut self, line: String) {
        say(&format!("FAIL {line}"));
        self.failures.push(line);
    }
}

/// Every mutant of one solver's proof, which the checker must refuse.
fn run_mutants(
    report: &mut Report,
    settings: &Settings,
    name: &str,
    question: &str,
    obligation: &str,
    solver_proof: &str,
) -> Result<(), CouldNotRun> {
    let Ok(mutants) = mutants_of(solver_proof) else {
        report.fail(format!("{name}: the proof it wrote can't be read for its mutants"));
        return Ok(());
    };
    let mut ethos_also_refused = 0_usize;
    let mut judged = 0_usize;
    for (index, mutant) in mutants.iter().enumerate() {
        if index.checked_rem(settings.every).is_some_and(|left| left != 0) {
            continue;
        }
        let count = report.mutants.entry(mutant.kind).or_default();
        *count = count.saturating_add(1);
        let why = match translate(&mutant.proof, obligation) {
            Err(why) => why,
            Ok(translated) => match check(question, &translated, &[]) {
                Ok(_) => {
                    report.fail(format!(
                        "{name}: the checker accepted a mutant: {} at command {}",
                        mutant.kind.name(),
                        mutant.at
                    ));
                    continue;
                }
                Err(refusal) => refusal.why,
            },
        };
        let count = report.reasons.entry(reason_word(why)).or_default();
        *count = count.saturating_add(1);
        if settings.audit {
            judged = judged.saturating_add(1);
            let file = format!("mutant-{name}");
            if ethos_accepts(&settings.tools, &mutant.proof, &file)? {
                say(&format!(
                    "audit {name}: Ethos accepts a mutant the checker refused: {} at command {}: {why:?}",
                    mutant.kind.name(),
                    mutant.at
                ));
            } else {
                ethos_also_refused = ethos_also_refused.saturating_add(1);
            }
        }
    }
    if settings.audit {
        say(&format!(
            "audit {name}: Ethos refused {ethos_also_refused} of {judged} mutants"
        ));
    }
    Ok(())
}

/// Asks Z3 whether every step of an accepted proof follows from its premises. A rule's soundness is the
/// Lean proof's to show (C-12), and this is the solver's word on each step a cvc5 proof took meanwhile.
/// `skolemize` and `lemma` are left out, since what they conclude rests on a witness's meaning and on
/// another proof, which no single step shows. A claim that concludes `true` is one Z3 can't find wrong, so a
/// trace must end on the `false` its proof ended on, or it is not that proof's steps Z3 is judging.
fn judge_steps(
    report: &mut Report,
    settings: &Settings,
    name: &str,
    question: &str,
    trace: &Trace,
) -> Result<(), CouldNotRun> {
    if trace.steps.last().is_none_or(|step| step.conclusion != FALSE) {
        report.fail(format!(
            "{name}: the steps traced don't end on the false its proof ended on"
        ));
    }
    let mut claims = Vec::new();
    let mut rules = Vec::new();
    for step in &trace.steps {
        report.used.insert(step.rule);
        if matches!(step.rule, "skolemize" | "lemma") {
            continue;
        }
        rules.push(step.rule);
        claims.push(StepClaim {
            premises: step.premises.clone(),
            conclusion: step.conclusion,
        });
    }
    let declarations: Vec<&str> = question.lines().filter(|line| line.starts_with("(declare")).collect();
    match judge_claims(&settings.tools, &declarations.join("\n"), &trace.terms, &claims)? {
        Ok(judged) => {
            report.steps.follows = report.steps.follows.saturating_add(judged.follows);
            report.steps.no_answer = report.steps.no_answer.saturating_add(judged.no_answer);
        }
        Err(wrong) => {
            let rule = rules.get(wrong).copied().unwrap_or_default();
            report.fail(format!("{name}: Z3 refutes a step the checker took, by {rule}"));
        }
    }
    Ok(())
}

/// Asks Z3 about every schema row of the table, on fresh variables, through the code a proof's step goes
/// through, whether or not a cvc5 proof reaches it. A row whose conclusion does not follow is wrong.
fn judge_schema_rows(report: &mut Report, settings: &Settings) -> Result<(), CouldNotRun> {
    let mut terms = Terms::new();
    let mut claims = Vec::new();
    let mut rows = Vec::new();
    for row in &RULES {
        let Form::Schema {
            vars,
            premises,
            args,
            conclusion,
        } = row.form
        else {
            continue;
        };
        match instances_of_row(&mut terms, vars, premises, args, conclusion) {
            Ok(instances) => {
                for instance in instances {
                    rows.push(row.name);
                    claims.push(StepClaim {
                        premises: instance.premises,
                        conclusion: instance.conclusion,
                    });
                }
            }
            Err(why) => report.fail(format!("the table's row {} can't be used: {why:?}", row.name)),
        }
    }
    match judge_claims(&settings.tools, "", &terms, &claims)? {
        Ok(judged) => say(&format!(
            "schema rows, on fresh variables: Z3 finds {} of {} instances follow and could not say of {}",
            judged.follows,
            claims.len(),
            judged.no_answer
        )),
        Err(wrong) => {
            let row = rows.get(wrong).copied().unwrap_or_default();
            report.fail(format!("Z3 refutes the table's row {row}"));
        }
    }
    Ok(())
}

/// A refusal's name, without what it holds, to tally by.
fn reason_word(why: Why) -> String {
    let text = format!("{why:?}");
    text.split(['(', ' ']).next().unwrap_or_default().to_string()
}

/// The question without one fact, each in turn. A proof that assumes the fact must be refused, as that
/// would add an assumption, and exactly the questions it did not need remain proved.
fn run_removed_facts(report: &mut Report, name: &str, question: &str, solver_proof: &str) {
    let lines: Vec<&str> = question.lines().collect();
    let assumed = solver_proof.lines().filter(|line| line.starts_with("(assume ")).count();
    let mut facts = 0_usize;
    let mut still_proved = 0_usize;
    for (at, line) in lines.iter().enumerate() {
        if !line.starts_with("(assert ") {
            continue;
        }
        facts = facts.saturating_add(1);
        let weaker: Vec<&str> = lines
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != at)
            .map(|(_, kept)| *kept)
            .collect();
        let weaker = weaker.join("\n");
        let Some(hash) = obligation_of(&weaker) else {
            report.fail(format!("{name}: a question without one fact can't be read"));
            return;
        };
        if translate(solver_proof, &hash)
            .ok()
            .is_some_and(|translated| check(&weaker, &translated, &[]).is_ok())
        {
            still_proved = still_proved.saturating_add(1);
        }
    }
    let removed = report.mutants.entry(Kind::RemovedFact).or_default();
    *removed = removed.saturating_add(facts);
    if still_proved != facts.saturating_sub(assumed) {
        report.fail(format!(
            "{name}: {still_proved} questions stayed proved without one of {facts} facts, and the proof assumes \
             {assumed} of them"
        ));
    }
}

fn obligation_hash(question: &str) -> Option<Hash> {
    let mut terms = Terms::new();
    read_question(&mut terms, question).ok().map(|read| read.obligation)
}

fn obligation_of(question: &str) -> Option<String> {
    obligation_hash(question).map(|hash| hash.hex())
}

/// One question from the manifest, whole.
fn run_question(
    report: &mut Report,
    settings: &Settings,
    row: &Row,
    question: &str,
    accepted_so_far: &mut Vec<(String, String, String)>,
) -> Result<(), CouldNotRun> {
    let name = row.name.as_str();
    let tools = &settings.tools;
    let budget = if row.solver == "budget" {
        RUN_OUT_WORK
    } else {
        CVC5_WORK
    };
    let answer = ask_cvc5(tools, question, budget)?;
    let answer_word = match &answer {
        Answer::Unsat { .. } => "unsat",
        Answer::Sat => "sat",
        Answer::Unknown => "unknown",
        Answer::BudgetExhausted => "budget",
    };
    if answer_word != row.solver {
        report.fail(format!(
            "{name}: cvc5 said {answer_word}, and the manifest says {}",
            row.solver
        ));
    }
    let obligation = obligation_of(question);
    let mut checker_word = "none";
    let mut ethos_word = "-";
    let mut logos_word = "-";
    let mut z3_word = "-";
    let mutants_before = mutants_tried(report);
    let mut refusal = None;
    let proof = match (&answer, &obligation) {
        (Answer::Unsat { proof }, Some(hash)) => {
            let translated = translate(proof, hash);
            let mut trace = Trace::default();
            let outcome = match &translated {
                Ok(translated) => check_traced(question, translated, &[], &mut trace),
                Err(why) => Err(Refusal { command: 0, why: *why }),
            };
            let ethos = ethos_accepts(tools, proof, name)?;
            let logos = logos_accepts(tools, proof, name)?;
            ethos_word = if ethos { "correct" } else { "refused" };
            logos_word = if logos { "correct" } else { "refused" };
            match outcome {
                Ok(acceptance) => {
                    checker_word = "accepts";
                    report.a_real_proof.get_or_insert_with(|| proof.clone());
                    // A stored proof the checker accepted, and Ethos or Logos not, fails the proof check.
                    if !ethos || !logos {
                        report.fail(format!("{name}: the checker accepted what Ethos or Logos refused"));
                    }
                    let opinion = second_opinion(tools, question)?;
                    z3_word = match opinion {
                        SecondOpinion::Agrees => "agrees",
                        SecondOpinion::NoAnswer => "no-answer",
                        SecondOpinion::Counterexample => "counterexample",
                    };
                    if opinion == SecondOpinion::Counterexample {
                        report.fail(format!(
                            "{name}: Z3 found a counterexample to what the checker accepted"
                        ));
                    }
                    judge_steps(report, settings, name, question, &trace)?;
                    run_mutants(report, settings, name, question, hash, proof)?;
                    run_removed_facts(report, name, question, proof);
                    // A proof must not count for no proof, and must not count for another's.
                    if check(question, &format!("(proves {hash})\n"), &[]).is_ok() {
                        report.fail(format!("{name}: the checker accepted an unsat with no proof"));
                    }
                    if let Ok(translated) = &translated {
                        for (other_name, other_question, other_hash) in accepted_so_far.iter() {
                            let renamed = translated.replacen(hash.as_str(), other_hash, 1);
                            if check(other_question, translated, &[]).is_ok()
                                || check(other_question, &renamed, &[]).is_ok()
                            {
                                report.fail(format!("{name}: its proof was taken for a proof of {other_name}"));
                            }
                        }
                        accepted_so_far.push((name.to_string(), question.to_string(), hash.clone()));
                    }
                    Some(acceptance)
                }
                Err(refused) => {
                    checker_word = "not-yet";
                    report.not_yet.push(format!(
                        "{name}: the checker refuses cvc5's proof at command {}: {:?}",
                        refused.command, refused.why
                    ));
                    refusal = Some(refused);
                    None
                }
            }
        }
        _ => None,
    };
    if checker_word != row.checker {
        report.fail(format!(
            "{name}: the checker {checker_word}, and the manifest says {}",
            row.checker
        ));
    }
    let proof_outcome = match (proof, &answer, &obligation) {
        (Some(acceptance), _, Some(hash)) => accepted_token(acceptance, hash),
        (None, _, None) => ProofOutcome::Unsupported,
        (None, Answer::Unsat { .. }, _) => ProofOutcome::CheckerRefused,
        (None, Answer::Sat, _) => ProofOutcome::SolverFoundAModel,
        (None, Answer::Unknown, _) => ProofOutcome::SolverSaidUnknown,
        (None, Answer::BudgetExhausted, _) => ProofOutcome::BudgetExhausted,
        _ => ProofOutcome::NotTried,
    };
    // This tool runs no search over the manifest's questions, so a verdict is read twice: with no search,
    // where no proof can be enough, and as it would be once a search found no run (`verdict-once-explored`).
    let mut facts = Facts {
        kind: row.kind,
        reach: row.reach,
        exploration: Exploration::DidNotFinish,
        proof: proof_outcome,
        assumes: row.assumes,
    };
    let today = verdict_of(&facts);
    let accepted = matches!(facts.proof, ProofOutcome::Accepted(_));
    let expected_today = Verdict::Rejected(match row.reach {
        Reach::AcrossActorsUncovered if !accepted => RefusedAs::NeedsCoordination,
        Reach::OneActor | Reach::AcrossActorsUnderAClaim | Reach::AcrossActorsUncovered => RefusedAs::NotYetProven,
    });
    if today != expected_today {
        report.fail(format!(
            "{name}: with no search its verdict is {}, and it should be {}",
            verdict_word(today),
            verdict_word(expected_today)
        ));
    }
    facts.exploration = Exploration::NoRunWithinItsBounds;
    let bounds = vec![Bound::Printed("the explorer has not run: not yet".to_string())];
    // A liveness proof may assume what the one fairness predicate states, and its basis says so.
    let kernel_facts = match row.kind {
        RuleKind::Safety => Vec::new(),
        RuleKind::Liveness => vec![
            KernelFact::DueTimerFiresOrGiveUpIsJournaled,
            KernelFact::QueuedFollowOnIsDeliveredOrEndsInAJournaledOutcome,
            KernelFact::EveryOutsideCallEndsInAnOutcome,
        ],
    };
    let basis = Basis::today(
        settings.solver_version.clone(),
        this_checker(),
        kernel_facts.clone(),
        bounds.clone(),
    );
    let Ok(issued) = issue(facts, basis, None, refusal) else {
        report.fail(format!("{name}: its verdict's evidence does not fit its facts"));
        return Ok(());
    };
    let verdict = verdict_word(issued.verdict());
    if verdict != row.verdict {
        report.fail(format!(
            "{name}: the verdict is {verdict}, and the manifest says {}",
            row.verdict
        ));
    }
    read_what_it_rests_on(report, settings, name, &issued, &kernel_facts, &bounds);
    let new_mutants = mutants_tried(report).saturating_sub(mutants_before);
    say(&format!(
        "{name}: cvc5={answer_word} checker={checker_word} ethos={ethos_word} logos={logos_word} z3={z3_word} \
         mutants={new_mutants} verdict-once-explored={verdict}"
    ));
    Ok(())
}

/// What each kind of refusal must say would fix it, in SPEC's words. A verdict that refuses nothing has no fix.
fn fix_says(verdict: Verdict) -> Option<&'static [&'static str]> {
    match verdict {
        Verdict::Proven | Verdict::RuntimeEnforced => None,
        Verdict::Rejected(RefusedAs::False) => Some(&["the run"]),
        Verdict::Rejected(RefusedAs::NeedsCoordination) => Some(&["entity group", "claim"]),
        Verdict::Rejected(RefusedAs::NotYetProven) => Some(&["helper facts"]),
    }
}

/// Reads an issued verdict for what it says it rests on. Being there is not enough: its solver must be the
/// version this run read, its checker this one, its facts and bounds what this run passed in, what it rests on
/// the same as every other verdict's, and its fix the one for its kind of refusal.
fn read_what_it_rests_on(
    report: &mut Report,
    settings: &Settings,
    name: &str,
    issued: &Issued,
    kernel_facts: &[KernelFact],
    bounds: &[Bound],
) {
    let basis = issued.basis();
    if basis.solver != settings.solver_version {
        report.fail(format!(
            "{name}: its basis names the solver {:?}, and this run read {:?}",
            basis.solver, settings.solver_version
        ));
    }
    if basis.checker != this_checker() {
        report.fail(format!("{name}: its basis names another checker: {:?}", basis.checker));
    }
    if !basis.kernel_facts.iter().map(|(fact, _)| fact).eq(kernel_facts) {
        report.fail(format!(
            "{name}: its basis says it assumes {:?}, and it was given {kernel_facts:?}",
            basis.kernel_facts
        ));
    }
    if basis.bounds != bounds {
        report.fail(format!(
            "{name}: its basis prints the bounds {:?}, and it was given {bounds:?}",
            basis.bounds
        ));
    }
    let rests_on = (basis.trusted_base, basis.not_yet_proven);
    if *report.issued_basis.get_or_insert(rests_on) != rests_on {
        report.fail(format!(
            "{name}: its basis rests on other things than another verdict's"
        ));
    }
    let fix_fits = match (fix_says(issued.verdict()), issued.suggested_fix()) {
        (None, None) => true,
        (Some(words), Some(fix)) => words.iter().all(|word| fix.contains(word)),
        _ => false,
    };
    if !fix_fits {
        report.fail(format!(
            "{name}: a verdict of {} suggests {:?}",
            verdict_word(issued.verdict()),
            issued.suggested_fix()
        ));
    }
}

/// How many mutants the run has tried so far.
fn mutants_tried(report: &Report) -> usize {
    report.mutants.values().fold(0, |sum, count| sum.saturating_add(*count))
}

fn accepted_token(acceptance: Acceptance, hash: &str) -> ProofOutcome {
    let obligation = acceptance.obligation();
    if obligation.hex() != hash {
        return ProofOutcome::CheckerRefused;
    }
    match acceptance.token_for(obligation) {
        Some(token) => ProofOutcome::Accepted(token),
        None => ProofOutcome::CheckerRefused,
    }
}

/// That an accepted proof gives a token for its own question and no other, which is what stops an agent's
/// proof from editing the rule it proves: a rule with as little as one fact more gets nothing from it. And
/// that it gives none as another checker's, whatever that checker said of it.
fn token_is_tied_to_its_question(question: &str, proof: &str, cited: &[Lemma<'_>]) -> bool {
    let edited = format!("{question}\n(assert true)\n");
    let (Some(own), Some(other)) = (obligation_hash(question), obligation_hash(&edited)) else {
        return false;
    };
    let token = |obligation| {
        check(question, proof, cited)
            .ok()
            .and_then(|accepted| accepted.token_for(obligation))
    };
    let as_another_checkers = check(question, proof, cited)
        .ok()
        .and_then(|accepted| accepted.as_another_checkers().token_for(own));
    token(own).is_some() && token(other).is_none() && as_another_checkers.is_none()
}

/// What agents write: proofs in the language itself, one citing a lemma another proved. A lemma the run
/// does not hold must be refused. What comes back is what was accepted, by name, with its question.
fn run_agent_proofs(
    report: &mut Report,
    settings: &Settings,
    directory: &str,
    rows: &[Vec<String>],
) -> Result<Vec<(String, String, Acceptance)>, CouldNotRun> {
    let mut held: Vec<(String, String, Acceptance)> = Vec::new();
    for row in rows {
        let [name, lemmas @ ..] = row.as_slice() else {
            continue;
        };
        let question = read_text(&format!("{directory}/{name}.smt2"))?;
        let proof = read_text(&format!("{directory}/{name}.proof"))?;
        let cited: Vec<Lemma<'_>> = held
            .iter()
            .filter(|(held_name, _, _)| lemmas.contains(held_name))
            .map(|(_, question, accepted)| Lemma { question, accepted })
            .collect();
        if cited.len() != lemmas.len() {
            report.fail(format!("{name}: it cites a lemma the manifest has not proved first"));
        }
        if !lemmas.is_empty() && check(&question, &proof, &[]).is_ok() {
            report.fail(format!("{name}: its proof was accepted with no lemma held"));
        }
        let mut trace = Trace::default();
        let outcome = check_traced(&question, &proof, &cited, &mut trace);
        match outcome {
            Ok(acceptance) => {
                judge_steps(report, settings, name, &question, &trace)?;
                let opinion = second_opinion(&settings.tools, &question)?;
                if opinion == SecondOpinion::Counterexample {
                    report.fail(format!(
                        "{name}: Z3 found a counterexample to what the checker accepted"
                    ));
                }
                if !token_is_tied_to_its_question(&question, &proof, &cited) {
                    report.fail(format!(
                        "{name}: its proof gave no token for its own question, or gave one for an edited rule or \
                         as another checker's"
                    ));
                }
                say(&format!("{name}: an agent's proof, accepted, z3={opinion:?}"));
                held.push((name.clone(), question, acceptance));
            }
            Err(refusal) => report.fail(format!("{name}: an agent's proof was refused: {refusal:?}")),
        }
    }
    Ok(held)
}

/// Proofs of false that cite a lemma the checker in fact accepted, and which must count for nothing: the
/// question handed in is not the one the acceptance is for, or its declarations can't be shared with the
/// question being proved, and so it would be read as being about something else.
fn run_lemmas_not_held(
    report: &mut Report,
    settings: &Settings,
    directory: &str,
    agent: &str,
    rows: &[NotHeldRow],
    held: &[(String, String, Acceptance)],
) -> Result<(), CouldNotRun> {
    for row in rows {
        let question = read_text(&format!("{directory}/{}.smt2", row.question))?;
        let proof = read_text(&format!("{directory}/{}.proof", row.proof))?;
        let hash = obligation_of(&question).unwrap_or_default();
        let proof = proof.replacen("@this", &hash, 1);
        let Some((_, own_question, accepted)) = held.iter().find(|(name, _, _)| *name == row.lemma) else {
            report.fail(format!("{}: it cites a lemma no agent's proof gave", row.proof));
            continue;
        };
        // Naming no acceptance this row holds would be refused whatever the checker's conditions said.
        if !proof.contains(&accepted.obligation().hex()) {
            report.fail(format!("{}: it does not cite {}", row.proof, row.lemma));
        }
        if second_opinion(&settings.tools, &question)? != SecondOpinion::Counterexample {
            report.fail(format!("{}: its question should have a model", row.proof));
        }
        let read_from = if row.read_from_its_own { own_question } else { &question };
        let by_another;
        let accepted = if row.by_another_checker {
            let own_proof = read_text(&format!("{agent}/{}.proof", row.lemma))?;
            let Ok(again) = check(own_question, &own_proof, &[]) else {
                report.fail(format!("{}: {} is accepted only citing a lemma", row.proof, row.lemma));
                continue;
            };
            by_another = again.as_another_checkers();
            &by_another
        } else {
            accepted
        };
        let cited = [Lemma {
            question: read_from,
            accepted,
        }];
        match check(&question, &proof, &cited) {
            Ok(_) => report.fail(format!("{}: the checker accepted a proof of a false claim", row.proof)),
            Err(refusal) if reason_word(refusal.why) == row.why => {}
            Err(refusal) => report.fail(format!("{}: refused as {:?}, not {}", row.proof, refusal.why, row.why)),
        }
    }
    let not_held = rows.iter().filter(|row| row.why == "LemmaNotHeld").count();
    say(&format!("lemmas refused as not held: {not_held}"));
    say(&format!(
        "lemmas held whose facts were not taken for the question's: {}",
        rows.len().saturating_sub(not_held)
    ));
    Ok(())
}

/// A lemma whose own question the checker must refuse. Agents can hand one in, and a false
/// rule could be proven through it with no bad signature in the rule's own question. So the rule has a model
/// here, the lemma's proof must be refused at its question, and the proof citing it then holds no lemma.
fn run_refused_lemmas(
    report: &mut Report,
    settings: &Settings,
    directory: &str,
    rows: &[RefusedLemmaRow],
) -> Result<(), CouldNotRun> {
    for row in rows {
        let question = read_text(&format!("{directory}/{}.smt2", row.question))?;
        let proof = read_text(&format!("{directory}/{}.proof", row.proof))?;
        let lemma_question = read_text(&format!("{directory}/{}.smt2", row.lemma_question))?;
        let lemma_proof = read_text(&format!("{directory}/{}.proof", row.lemma_proof))?;
        let hash = obligation_of(&question).unwrap_or_default();
        let proof = proof.replacen("@this", &hash, 1);
        let lemma_hash = obligation_of(&lemma_question).unwrap_or_default();
        let lemma_proof = lemma_proof.replacen("@this", &lemma_hash, 1);
        if second_opinion(&settings.tools, &question)? != SecondOpinion::Counterexample {
            report.fail(format!("{}: its question should have a model", row.proof));
        }
        match check(&lemma_question, &lemma_proof, &[]) {
            Ok(accepted) => {
                report.fail(format!(
                    "{}: the checker accepted it over a question it must refuse",
                    row.lemma_proof
                ));
                let cited = [Lemma {
                    question: &lemma_question,
                    accepted: &accepted,
                }];
                if check(&question, &proof, &cited).is_ok() {
                    report.fail(format!("{}: the checker accepted a false rule through it", row.proof));
                }
            }
            Err(refusal) if refusal.command == 0 && reason_word(refusal.why) == row.why => {}
            Err(refusal) => report.fail(format!(
                "{}: refused as {:?}, not {}",
                row.lemma_proof, refusal.why, row.why
            )),
        }
        match check(&question, &proof, &[]) {
            Ok(_) => report.fail(format!("{}: the checker accepted a proof of a false claim", row.proof)),
            Err(refusal) if refusal.why == Why::LemmaNotHeld => {}
            Err(refusal) => report.fail(format!("{}: refused as {:?}, not LemmaNotHeld", row.proof, refusal.why)),
        }
    }
    say(&format!("lemmas it must refuse the question of: {}", rows.len()));
    Ok(())
}

/// Proofs that must be refused, each for its own reason. A question here that the checker reads at all
/// has a model, so that accepting any of these would be accepting a proof of something false.
fn run_refused_proofs(
    report: &mut Report,
    settings: &Settings,
    directory: &str,
    rows: &[RefusedRow],
) -> Result<(), CouldNotRun> {
    for row in rows {
        let question = read_text(&format!("{directory}/{}.smt2", row.question))?;
        let proof = read_text(&format!("{directory}/{}.proof", row.proof))?;
        let hash = obligation_of(&question);
        let proof = proof.replacen("@this", hash.as_deref().unwrap_or_default(), 1);
        if hash.is_some() {
            // A question Z3 can't read has no model it can give, and the checker should have refused it too.
            let has_a_model = match second_opinion(&settings.tools, &question) {
                Err(SolverFailure::NoAnswer) => false,
                opinion => opinion? == SecondOpinion::Counterexample,
            };
            if !has_a_model {
                report.fail(format!(
                    "{}: its question {} should have a model",
                    row.proof, row.question
                ));
            }
        }
        match check(&question, &proof, &[]) {
            Ok(_) => report.fail(format!("{}: the checker accepted a proof of a false claim", row.proof)),
            Err(refusal) if reason_word(refusal.why) == row.why => {}
            Err(refusal) => report.fail(format!("{}: refused as {:?}, not {}", row.proof, refusal.why, row.why)),
        }
    }
    say(&format!(
        "hand-written proofs refused, each for its own reason: {}",
        rows.len()
    ));
    Ok(())
}

/// A run makes a rule false, and a refusal as false carries its run: with none, or with a run and facts
/// that say none was found, there is no verdict. The explorer's own runs arrive when it is wired in, so
/// the run here is only text.
fn run_found_a_run(report: &mut Report, settings: &Settings, rows: &[FoundARunRow]) {
    let written_by_hand = || Some("a run written by hand, not the explorer's: not yet".to_string());
    for row in rows {
        let facts = |exploration| Facts {
            kind: row.kind,
            reach: row.reach,
            exploration,
            proof: ProofOutcome::NotTried,
            assumes: row.assumes,
        };
        let basis = || Basis::today(settings.solver_version.clone(), this_checker(), Vec::new(), Vec::new());
        if issue(facts(Exploration::FoundARun), basis(), None, None).is_ok() {
            report.fail(format!("{}: a verdict of false with no run", row.verdict));
        }
        if issue(
            facts(Exploration::NoRunWithinItsBounds),
            basis(),
            written_by_hand(),
            None,
        )
        .is_ok()
        {
            report.fail(format!("{}: a run with facts that say none was found", row.verdict));
        }
        let Ok(issued) = issue(facts(Exploration::FoundARun), basis(), written_by_hand(), None) else {
            report.fail(format!("{}: a run was found, and no verdict came of it", row.verdict));
            continue;
        };
        let verdict = verdict_word(issued.verdict());
        if verdict != row.verdict {
            report.fail(format!(
                "a run was found: the verdict is {verdict}, and the manifest says {}",
                row.verdict
            ));
        }
        if issued.run().is_none() {
            report.fail(format!("{verdict}: it carries no run"));
        }
        read_what_it_rests_on(report, settings, verdict, &issued, &[], &[]);
    }
    say(&format!("verdicts from a run the explorer found: {}", rows.len()));
}

/// An acceptance the checker gave, of a question that states `false` outright, for the verdict code to read.
fn an_acceptance() -> ProofOutcome {
    let question = "(assert false)\n";
    let hash = obligation_of(question).unwrap_or_default();
    match check(question, &format!("(proves {hash})\n(assume @itself false)\n"), &[]) {
        Ok(acceptance) => accepted_token(acceptance, &hash),
        Err(_) => ProofOutcome::NotTried,
    }
}

/// Every verdict with no run, for any rule. Verus proves that a run gives a verdict of false, and not the
/// other way round, and nothing it proves reads which refusal the rest get. So this holds them to what each
/// kind of refusal means: false only with a run, and coordination only for a rule that reads across actors
/// with nothing covering it.
fn run_every_verdict_with_no_run(report: &mut Report) {
    for kind in [RuleKind::Safety, RuleKind::Liveness] {
        for reach in [
            Reach::OneActor,
            Reach::AcrossActorsUnderAClaim,
            Reach::AcrossActorsUncovered,
        ] {
            for exploration in [
                Exploration::NoRunWithinItsBounds,
                Exploration::StoppedOnABudget,
                Exploration::DidNotFinish,
            ] {
                let no_run_yet = matches!(
                    exploration,
                    Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
                );
                let no_proof_gives = match (kind, reach) {
                    (_, Reach::AcrossActorsUncovered) => Verdict::Rejected(RefusedAs::NeedsCoordination),
                    (RuleKind::Safety, Reach::OneActor) if no_run_yet => Verdict::RuntimeEnforced,
                    (RuleKind::Safety | RuleKind::Liveness, Reach::OneActor | Reach::AcrossActorsUnderAClaim) => {
                        Verdict::Rejected(RefusedAs::NotYetProven)
                    }
                };
                for assumes in [Assumes::OnlyWhatTheKernelDoes, Assumes::SomeoneActs] {
                    let may_assume =
                        matches!(kind, RuleKind::Safety) || matches!(assumes, Assumes::OnlyWhatTheKernelDoes);
                    let accepted_gives = if no_run_yet && may_assume {
                        Verdict::Proven
                    } else {
                        Verdict::Rejected(RefusedAs::NotYetProven)
                    };
                    for (proof, expected) in [
                        (ProofOutcome::CheckerRefused, no_proof_gives),
                        (ProofOutcome::SolverSaidUnsatWithNoProof, no_proof_gives),
                        (ProofOutcome::SolverSaidUnknown, no_proof_gives),
                        (ProofOutcome::SolverFoundAModel, no_proof_gives),
                        (ProofOutcome::Unsupported, no_proof_gives),
                        (ProofOutcome::BudgetExhausted, no_proof_gives),
                        (ProofOutcome::NotTried, no_proof_gives),
                        (an_acceptance(), accepted_gives),
                    ] {
                        let facts = Facts {
                            kind,
                            reach,
                            exploration,
                            proof,
                            assumes,
                        };
                        let verdict = verdict_of(&facts);
                        if verdict != expected {
                            report.fail(format!(
                                "the verdict is {}, and it should be {}, on {facts:?}",
                                verdict_word(verdict),
                                verdict_word(expected)
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// A rejection carries its evidence: the checker's refusal goes with facts that say it refused, and with
/// no others, and what comes out is what went in. This one is a refusal the checker gave, of a proof of no question.
fn run_refusal_evidence(report: &mut Report, settings: &Settings) {
    let Err(refusal) = check("(assert false)\n", "(proves another)\n", &[]) else {
        report.fail("the checker accepted a proof that names another question".to_string());
        return;
    };
    let facts = |proof| Facts {
        kind: RuleKind::Safety,
        reach: Reach::OneActor,
        exploration: Exploration::DidNotFinish,
        proof,
        assumes: Assumes::OnlyWhatTheKernelDoes,
    };
    let basis = || Basis::today(settings.solver_version.clone(), this_checker(), Vec::new(), Vec::new());
    if issue(facts(ProofOutcome::CheckerRefused), basis(), None, None).is_ok() {
        report.fail("a verdict from a checker's refusal, with no refusal".to_string());
    }
    if issue(facts(ProofOutcome::NotTried), basis(), None, Some(refusal)).is_ok() {
        report.fail("a checker's refusal, with facts that say nothing was tried".to_string());
    }
    let carried = issue(facts(ProofOutcome::CheckerRefused), basis(), None, Some(refusal))
        .ok()
        .and_then(|issued| issued.refusal());
    if carried != Some(refusal) {
        report.fail("a verdict from a checker's refusal lost which command, and why".to_string());
    }
}

/// A cvc5 proof with one thing wrong, that a judge must refuse: one step edited, as the corpus edits it, and
/// the first fact it assumes negated. Ethos answers `correct` to an empty file and to a proof cut short, so
/// what shows it read the proof at all is that it refuses these.
fn broken_for_the_judges(proof: &str) -> Vec<(&'static str, String)> {
    let mut broken = Vec::new();
    if let Ok(mutants) = mutants_of(proof)
        && let Some(edited) = mutants.into_iter().find(|mutant| mutant.kind == Kind::EditedStep)
    {
        broken.push(("an edited step", edited.proof));
    }
    let assumed = proof.lines().find_map(|line| {
        let (name, fact) = line.strip_prefix("(assume ")?.strip_suffix(')')?.split_once(' ')?;
        Some((line, format!("(assume {name} (not {fact}))")))
    });
    if let Some((line, negated)) = assumed {
        broken.push(("a negated assumption", proof.replacen(line, &negated, 1)));
    }
    broken
}

/// A judge never seen to say no may be saying nothing at all, so each is asked what has one answer. Z3 must
/// refute a known-false claim, by its place among the claims, find a true one follows, read a claim's
/// premises, tell a question that can't hold from one that can, and not pass off a question it can't read as
/// an answer. Ethos and Logos
/// must each refuse a cvc5 proof with one thing wrong, of a question they accept the whole proof of (the
/// questions above show that), and Logos must refuse an empty one.
fn run_judges_say_no(report: &mut Report, settings: &Settings) -> Result<(), CouldNotRun> {
    let proof = report.a_real_proof.clone().unwrap_or_default();
    let broken = broken_for_the_judges(&proof);
    if broken.is_empty() {
        report.fail("the judges were handed no cvc5 proof with one thing wrong".to_string());
    }
    for (what, wrong) in &broken {
        if ethos_accepts(&settings.tools, wrong, "broken-for-ethos")? {
            report.fail(format!("Ethos accepts a real proof with {what}"));
        }
        if logos_accepts(&settings.tools, wrong, "broken-for-logos")? {
            report.fail(format!("Logos accepts a real proof with {what}"));
        }
    }
    if logos_accepts(&settings.tools, "", "empty-for-logos")? {
        report.fail("Logos accepts an empty proof".to_string());
    }
    say(&format!(
        "ways of breaking a real proof that Ethos and Logos were each handed: {}",
        broken.len()
    ));
    let terms = Terms::new();
    let claim = |conclusion| StepClaim {
        premises: Vec::new(),
        conclusion,
    };
    let refuted = judge_claims(&settings.tools, "", &terms, &[claim(TRUE), claim(FALSE)])?;
    if refuted != Err(1) {
        report.fail(format!("Z3 did not refute a known-false claim: {refuted:?}"));
    }
    let follows = judge_claims(&settings.tools, "", &terms, &[claim(TRUE)])?;
    if !follows.is_ok_and(|judged| judged.follows == 1) {
        report.fail(format!("Z3 did not find that a known-true claim follows: {follows:?}"));
    }
    // A proof's steps have premises, and premises written wrong could make every one of them follow.
    let given = |premise, conclusion| StepClaim {
        premises: vec![premise],
        conclusion,
    };
    let refuted = judge_claims(&settings.tools, "", &terms, &[given(FALSE, FALSE), given(TRUE, FALSE)])?;
    if refuted != Err(1) {
        report.fail(format!(
            "Z3 did not find that false gives false and true does not: {refuted:?}"
        ));
    }
    let tools = &settings.tools;
    if second_opinion(tools, "(assert false)")? != SecondOpinion::Agrees {
        report.fail("Z3's second opinion does not agree that false can't hold".to_string());
    }
    if second_opinion(tools, "(assert true)")? != SecondOpinion::Counterexample {
        report.fail("Z3's second opinion finds no counterexample where any model is one".to_string());
    }
    let unreadable =
        "(declare-datatype Door ((opened) (closed)))\n(declare-const door Door)\n(assert (is opened door))";
    if !matches!(second_opinion(tools, unreadable), Err(SolverFailure::NoAnswer)) {
        report.fail("what Z3 can't read passed for its opinion".to_string());
    }
    Ok(())
}

/// The lines of a file of cases, with their numbers from one: each a mark, and the case.
fn case_lines(text: &str) -> impl Iterator<Item = (usize, &str, &str)> {
    text.lines().enumerate().filter_map(|(at, line)| {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            return None;
        }
        let (mark, case) = line.split_once(' ')?;
        Some((at.saturating_add(1), mark, case))
    })
}

/// A case's text, where a character a file's reader would fold, or take as a line's end, is written by its
/// number: `<U+00A0>`.
fn characters_by_number(written: &str) -> String {
    let mut text = String::new();
    let mut rest = written;
    while let Some((before, after)) = rest.split_once("<U+") {
        text.push_str(before);
        let by_number = after.split_once('>').and_then(|(digits, left)| {
            let character = u32::from_str_radix(digits, 16).ok().and_then(char::from_u32)?;
            Some((character, left))
        });
        match by_number {
            Some((character, left)) => {
                text.push(character);
                rest = left;
            }
            None => {
                text.push_str("<U+");
                rest = after;
            }
        }
    }
    text.push_str(rest);
    text
}

/// The Rust checker's word on a case, as `both.out` writes it.
fn refused_words(refusal: Refusal) -> String {
    format!("refused {} {}", refusal.command, reason_word(refusal.why))
}

/// The cases `proofs/lean/checker/check.sh` holds both checkers to, which no other check runs: each must be
/// as it is marked here too, and the checker's word on it what `both.out` wrote when Lean's checker agreed, so
/// a refusal that moves is seen. The commands are the Rust side of `translate/both.py`.
fn run_cases(report: &mut Report, directory: &str) -> Result<(), CouldNotRun> {
    let recorded = read_text(&format!("{directory}/both.out"))?;
    let recorded: BTreeSet<&str> = recorded.lines().collect();

    // A case marked `ok` passes every command, and one marked `no` is refused at its last.
    let question = read_text(&format!("{directory}/both/steps.smt2"))?;
    let hash = obligation_of(&question).unwrap_or_default();
    let cases = read_text(&format!("{directory}/both/steps.txt"))?;
    let mut held = 0_usize;
    for (number, mark, case) in case_lines(&cases) {
        let commands = read_sexps(case).map_or(0, |read| read.len());
        let outcome = check(&question, &format!("(proves {hash})\n{case}\n"), &[]);
        let passed = outcome
            .as_ref()
            .is_err_and(|refusal| refusal.why == Why::NoRefutation && refusal.command == commands.saturating_add(1));
        let as_marked = match (mark, &outcome) {
            ("ok", Err(_)) => passed,
            ("no", Err(refusal)) => !passed && refusal.command == commands,
            _ => false,
        };
        let word = match outcome {
            Err(_) if passed => "passes".to_string(),
            Err(refusal) => refused_words(refusal),
            Ok(_) => "accepted".to_string(),
        };
        if !as_marked {
            report.fail(format!(
                "steps.txt line {number}: marked {mark}, and the checker says {word}"
            ));
        } else if !recorded.contains(format!("{mark:3} line {number}: rust={word}").as_str()) {
            report.fail(format!(
                "steps.txt line {number}: both.out does not record that it {word}"
            ));
        }
        held = held.saturating_add(1);
    }
    say(&format!("step cases held: {held}"));

    // A whole proof on a question with no model, marked for what must become of it.
    let question = read_text(&format!("{directory}/both/whole.smt2"))?;
    let hash = obligation_of(&question).unwrap_or_default();
    let cases = read_text(&format!("{directory}/both/whole.txt"))?;
    let mut held = 0_usize;
    for (number, mark, case) in case_lines(&cases) {
        let word = match check(&question, &format!("(proves {hash})\n{case}\n"), &[]) {
            Ok(_) => "accepted".to_string(),
            Err(refusal) => refused_words(refusal),
        };
        if !word.starts_with(mark) {
            report.fail(format!(
                "whole.txt line {number}: marked {mark}, and the checker says {word}"
            ));
        } else if !recorded.contains(format!("whole {mark} line {number}: rust={word}").as_str()) {
            report.fail(format!(
                "whole.txt line {number}: both.out does not record that it {word}"
            ));
        }
        held = held.saturating_add(1);
    }
    say(&format!("whole proofs held: {held}"));

    // Declarations and facts with no proof: read, or refused at once for the reason it is marked with.
    let cases = read_text(&format!("{directory}/both/signatures.txt"))?;
    let mut held = 0_usize;
    for (number, mark, written) in case_lines(&cases) {
        let case = format!("{}\n", characters_by_number(written));
        let hash = obligation_of(&case).unwrap_or_default();
        let word = match check(&case, &format!("(proves {hash})\n"), &[]) {
            Err(refusal) if refusal.why == Why::NoRefutation && refusal.command == 1 => "reads".to_string(),
            Err(refusal) if refusal.command == 0 => reason_word(refusal.why),
            Err(refusal) => refused_words(refusal),
            Ok(_) => "accepted".to_string(),
        };
        if word != mark {
            report.fail(format!(
                "signatures.txt line {number}: marked {mark}, and the checker says {word}"
            ));
        }
        held = held.saturating_add(1);
    }
    say(&format!("signatures held: {held}"));
    Ok(())
}

/// A file in a directory and in no row, or the other way round, would be a check that quietly stopped
/// running.
fn same_files(directory: &str, listed: BTreeSet<String>) -> Result<(), CouldNotRun> {
    let found: BTreeSet<String> = files_in(directory)?.into_iter().collect();
    if listed != found {
        say(&format!(
            "could not run: the files in {directory} and in the manifest differ"
        ));
        for missing in listed.symmetric_difference(&found) {
            say(&format!("  {missing}"));
        }
        return Err(CouldNotRun);
    }
    Ok(())
}

fn run(args: &[String]) -> Result<bool, CouldNotRun> {
    let options = Options::read(args)?;
    let questions = options.get("questions")?;
    let agent = options.get("agent")?;
    let refused = options.get("refused")?;
    let cases = options.get("cases")?;
    let manifest = read_text(&options.get("manifest")?)?;
    let tools = Tools {
        cvc5: options.get("cvc5")?,
        z3: options.get("z3")?,
        ethos: options.get("ethos")?,
        logos: options.get("logos")?,
        calculus: options.get("calculus")?,
        scratch: options.get("scratch")?,
    };
    // What the proof check was told to run is what the lock pins (S-VERIFY-07).
    let named = [
        ("cvc5", &tools.cvc5),
        ("z3", &tools.z3),
        ("ethos", &tools.ethos),
        ("logos", &tools.logos),
    ];
    for (tool, path) in named {
        compare_at(tool, path)?;
    }
    let solver_version = cvc5_version(&tools)?;
    let settings = Settings {
        tools,
        solver_version,
        every: options.get("every")?.parse().map_err(|_| {
            say("could not run: --every is no number");
            CouldNotRun
        })?,
        audit: options.get("audit")? == "yes",
    };
    let Manifest {
        rows,
        agent_rows,
        refused_rows,
        not_held_rows,
        refused_lemma_rows,
        found_a_run_rows,
    } = read_manifest(&manifest)?;

    same_files(
        &questions,
        rows.iter()
            .map(|row| format!("{questions}/{}.smt2", row.name))
            .collect(),
    )?;
    same_files(
        &agent,
        agent_rows
            .iter()
            .filter_map(|row| row.first())
            .flat_map(|name| [format!("{agent}/{name}.proof"), format!("{agent}/{name}.smt2")])
            .collect(),
    )?;
    same_files(
        &refused,
        refused_rows
            .iter()
            .map(|row| (&row.proof, &row.question))
            .chain(not_held_rows.iter().map(|row| (&row.proof, &row.question)))
            .chain(refused_lemma_rows.iter().map(|row| (&row.proof, &row.question)))
            .chain(
                refused_lemma_rows
                    .iter()
                    .map(|row| (&row.lemma_proof, &row.lemma_question)),
            )
            .flat_map(|(proof, question)| [format!("{refused}/{proof}.proof"), format!("{refused}/{question}.smt2")])
            .collect(),
    )?;

    let mut report = Report {
        failures: Vec::new(),
        used: BTreeSet::new(),
        mutants: BTreeMap::new(),
        reasons: BTreeMap::new(),
        not_yet: Vec::new(),
        steps: Judged::default(),
        a_real_proof: None,
        issued_basis: None,
    };
    let mut accepted_so_far = Vec::new();
    for row in &rows {
        let question = read_text(&format!("{questions}/{}.smt2", row.name))?;
        run_question(&mut report, &settings, row, &question, &mut accepted_so_far)?;
    }
    let held = run_agent_proofs(&mut report, &settings, &agent, &agent_rows)?;
    run_refused_proofs(&mut report, &settings, &refused, &refused_rows)?;
    run_lemmas_not_held(&mut report, &settings, &refused, &agent, &not_held_rows, &held)?;
    run_refused_lemmas(&mut report, &settings, &refused, &refused_lemma_rows)?;
    run_cases(&mut report, &cases)?;
    run_found_a_run(&mut report, &settings, &found_a_run_rows);
    run_every_verdict_with_no_run(&mut report);
    run_refusal_evidence(&mut report, &settings);
    run_judges_say_no(&mut report, &settings)?;
    judge_schema_rows(&mut report, &settings)?;

    let checker = this_checker();
    say(&format!(
        "checker: {} table {} ({} rows), solver: {}",
        checker.version,
        checker.table.hex(),
        RULES.len(),
        settings.solver_version
    ));
    let reached = report.used.len();
    let unreached: Vec<&str> = RULES
        .iter()
        .map(|row| row.name)
        .filter(|name| !report.used.contains(name))
        .collect();
    say(&format!(
        "each step of each accepted proof: Z3 finds {} follow and could not say of {}",
        report.steps.follows, report.steps.no_answer
    ));
    say(&format!(
        "rows of the table cvc5's proofs reached: {reached} of {}",
        RULES.len()
    ));
    say(&format!("rows no proof here reaches: {}", unreached.join(" ")));
    // Z3 judges a schema row on fresh variables whether or not a proof reaches it. It judges a computed row
    // only through a proof that does, so a computed row nothing reaches has had no judge at all.
    for row in &RULES {
        if matches!(row.form, Form::Computed { .. }) && !report.used.contains(row.name) {
            report.fail(format!("no proof reaches the table's computed row {}", row.name));
        }
    }
    let (trusted_base, not_yet_proven) = report.issued_basis.unwrap_or_default();
    for line in trusted_base {
        say(&format!("trusted base: {line}"));
    }
    for line in not_yet_proven {
        say(&format!("not yet proven: {line}"));
    }
    for kind in Kind::ALL {
        let count = report.mutants.get(&kind).copied().unwrap_or(0);
        say(&format!("mutants refused: {}: {count}", kind.name()));
        // A corpus with none of a kind would be a promise kept by not being tested.
        if count == 0 {
            report.fail(format!("the mutation corpus has no {}", kind.name()));
        }
    }
    for (why, count) in &report.reasons {
        say(&format!("mutants refused because: {why}: {count}"));
    }
    for line in &report.not_yet {
        say(&format!("not yet: {line}"));
    }
    for line in [
        "this manifest's questions are written by hand: an app's rules go through admission's second step, which \
         checks/82-proof-budget holds, and a verdict here is read as it stands and as it will be once a search finds \
         none, and a verdict of false carries a run written by hand",
        "a rule's kernel facts in its verdict's basis",
        "the small checker's reading of the one fairness predicate in a liveness question: no liveness rule has a question yet",
        "the agent's step in admission's fixed order: a rule's helper facts are asked, and no agent is",
        "a cross-record rule that says it holds whenever no message between these records is in flight, explored at \
         those states and proved with that assumption: a verdict's facts and basis have no way to say it yet, so \
         such a rule can't be stated, and until they do none may be read as plain proven",
        "a condition an app names to report, which refuses nothing and is no verdict: the verdict code has no place \
         for one yet",
    ] {
        say(&format!("not yet: {line}"));
    }
    Ok(report.failures.is_empty())
}

/// Prints what the checker makes of one proof, the lemmas it cites given first as pairs of a question and
/// its proof: `accepted`, or `refused <command> <why>`. Lean's checker reads the same text, so the same
/// proof can go through both (C-12). `@this` stands for the question's hash, as a proof in `refused/` has it.
/// A lemma refused is an answer too, `lemma-refused <command> <why>`. `by_another_checker` hands the lemmas in
/// as another checker would hold them, so nothing can hold them.
fn judge(question: &str, proof: &str, lemmas: &[String], by_another_checker: bool) -> Result<(), CouldNotRun> {
    let mut held: Vec<(String, Acceptance)> = Vec::new();
    let mut rest = lemmas;
    while let [lemma_question, lemma_proof, others @ ..] = rest {
        rest = others;
        let lemma_question = read_text(lemma_question)?;
        let lemma_proof = read_text(lemma_proof)?;
        let lemma_proof = lemma_proof.replacen(
            "@this",
            obligation_of(&lemma_question).as_deref().unwrap_or_default(),
            1,
        );
        let cited: Vec<Lemma<'_>> = held
            .iter()
            .map(|(question, accepted)| Lemma { question, accepted })
            .collect();
        match check(&lemma_question, &lemma_proof, &cited) {
            Ok(accepted) if by_another_checker => held.push((lemma_question, accepted.as_another_checkers())),
            Ok(accepted) => held.push((lemma_question, accepted)),
            Err(refusal) => {
                say(&format!(
                    "lemma-refused {} {}",
                    refusal.command,
                    reason_word(refusal.why)
                ));
                return Ok(());
            }
        }
    }
    if !rest.is_empty() {
        say("could not run: a lemma's question with no proof");
        return Err(CouldNotRun);
    }
    let question = read_text(question)?;
    let proof = read_text(proof)?;
    let proof = proof.replacen("@this", obligation_of(&question).as_deref().unwrap_or_default(), 1);
    let cited: Vec<Lemma<'_>> = held
        .iter()
        .map(|(question, accepted)| Lemma { question, accepted })
        .collect();
    match check(&question, &proof, &cited) {
        Ok(_) => say("accepted"),
        Err(refusal) => say(&format!("refused {} {}", refusal.command, reason_word(refusal.why))),
    }
    Ok(())
}

/// Prints a question's proof in the one proof language, as cvc5 writes it and `translate` turns it.
fn translated_proof(question: &str, options: &[String]) -> Result<(), CouldNotRun> {
    let options = Options::read(options)?;
    let tools = Tools {
        cvc5: options.get("cvc5")?,
        z3: String::new(),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let question = read_text(question)?;
    let Some(hash) = obligation_of(&question) else {
        say("could not run: the question can't be read");
        return Err(CouldNotRun);
    };
    let Answer::Unsat { proof } = ask_cvc5(&tools, &question, CVC5_WORK)? else {
        say("could not run: cvc5 wrote no proof");
        return Err(CouldNotRun);
    };
    let translated = translate(&proof, &hash).map_err(|why| {
        say(&format!("could not run: the proof can't be translated: {why:?}"));
        CouldNotRun
    })?;
    say(translated.trim_end());
    Ok(())
}

/// Resolves `@<file>.rs` source-hash placeholders and companion `.rs` module files beside a `.qnt`
/// spec so `proof-gate export-lean` loads apps with `modules: [...]` directly without a wrapper.
fn load_spec_bundle_files(spec_path: &str, modules_dir: Option<&str>) -> Result<Vec<BundleFile>, CouldNotRun> {
    let raw_spec = read_text(spec_path)?;
    let spec_dir = match spec_path.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => dir,
        _ => ".",
    };
    let mut search_dirs: Vec<String> = Vec::new();
    if let Some(dir) = modules_dir {
        search_dirs.push(dir.to_string());
    }
    search_dirs.push(format!("{spec_dir}/modules"));
    search_dirs.push(spec_dir.to_string());

    let mut rewritten = String::with_capacity(raw_spec.len());
    let mut modules: BTreeMap<String, BundleFile> = BTreeMap::new();
    let mut rest = raw_spec.as_str();
    let marker = "\"@";
    while let Some(pos) = rest.find(marker) {
        let before = &rest[..pos];
        let after_marker = &rest[pos.saturating_add(marker.len())..];
        if let Some(end_quote) = after_marker.find('"') {
            let candidate = &after_marker[..end_quote];
            if candidate.ends_with(".rs") && !candidate.contains('\n') && !candidate.is_empty() {
                let mut loaded: Option<String> = None;
                for dir in &search_dirs {
                    let path = format!("{dir}/{candidate}");
                    if let Ok(text) = read_text(&path) {
                        loaded = Some(text);
                        break;
                    }
                }
                let Some(module_text) = loaded else {
                    say(&format!(
                        "export-lean failed: module source '{candidate}' not found in {}",
                        search_dirs.join(", ")
                    ));
                    return Err(CouldNotRun);
                };
                let hex = ir_sha256(module_text.as_bytes()).hex();
                rewritten.push_str(before);
                rewritten.push('"');
                rewritten.push_str(&hex);
                rewritten.push('"');
                modules.entry(hex).or_insert_with(|| BundleFile {
                    path: format!("modules/{candidate}"),
                    text: module_text,
                });
                rest = &after_marker[end_quote.saturating_add('"'.len_utf8())..];
                continue;
            }
        }
        rewritten.push_str(before);
        rewritten.push_str(marker);
        rest = after_marker;
    }
    rewritten.push_str(rest);

    // Also include any `.rs` files in the search directories whose sha256 hex is already named in the spec.
    for dir in &search_dirs {
        let Ok(entries) = files_in(dir) else {
            continue;
        };
        for entry in entries {
            if !entry.ends_with(".rs") {
                continue;
            }
            let Ok(text) = read_text(&entry) else {
                continue;
            };
            let hex = ir_sha256(text.as_bytes()).hex();
            if rewritten.contains(&hex) {
                let file_name = entry.rsplit_once('/').map(|(_, name)| name).unwrap_or(&entry);
                modules.entry(hex).or_insert_with(|| BundleFile {
                    path: format!("modules/{file_name}"),
                    text,
                });
            }
        }
    }

    let mut files = Vec::with_capacity(modules.len().saturating_add(1));
    files.push(BundleFile {
        path: spec_path.to_string(),
        text: rewritten,
    });
    files.extend(modules.into_values());
    Ok(files)
}

/// Compiles a Temper `.qnt` app or `.bundle` to a standalone Lean 4 certificate, proving each rule
/// with cvc5 and verifying every proof with Temper's fast Rust checker along the way.
fn run_lean_emit(spec_path: &str, options: &[String]) -> Result<bool, CouldNotRun> {
    let options = Options::read(options)?;
    let out_path = options.get("out")?;
    let cvc5_path = options.get("cvc5")?;
    let module_name = options
        .0
        .get("name")
        .cloned()
        .unwrap_or_else(|| String::from("AppCert"));
    let modules_dir = options.0.get("modules-dir").map(String::as_str);
    let tools = Tools {
        cvc5: cvc5_path,
        z3: String::new(),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let report = if spec_path.ends_with(".bundle") {
        let bundle = read_bytes(spec_path)?;
        emit_bundle_bytes_to_lean(&bundle, &module_name, &tools)
    } else {
        let files = load_spec_bundle_files(spec_path, modules_dir)?;
        emit_bundle_files_to_lean(&files, &module_name, &tools)
    }
    .map_err(|err| {
        say(&format!("export-lean failed: {err:?}"));
        CouldNotRun
    })?;
    write_text(&out_path, &report.lean_source)?;
    say(&format!(
        "export-lean: wrote {out_path} ({} obligations proved, {} proof bytes)",
        report.total_obligations_proved, report.total_proof_bytes
    ));
    let mut all_ok = true;
    for rule in &report.rules {
        match &rule.status {
            RuleEmitStatus::Proven {
                obligations,
                used_synthesized_helper,
                helper_count,
                rust_checked,
            } => {
                let helper_note = if *used_synthesized_helper {
                    format!(" (+{helper_count} synthesized inductive helpers)")
                } else {
                    String::new()
                };
                say(&format!(
                    "  rule {} [{}]: PROVEN ({obligations} obligations, {rust_checked} rust-checked{helper_note})",
                    rule.name, rule.kind
                ));
            }
            RuleEmitStatus::Counterexample { action } => {
                all_ok = false;
                say(&format!(
                    "  rule {} [{}]: COUNTEREXAMPLE on action {action}",
                    rule.name, rule.kind
                ));
            }
            RuleEmitStatus::Unsupported { reason } => {
                say(&format!("  rule {} [{}]: UNSUPPORTED ({reason})", rule.name, rule.kind));
            }
            RuleEmitStatus::SolverDidNotProve { action, detail } => {
                all_ok = false;
                say(&format!(
                    "  rule {} [{}]: FAILED on action {action} ({detail})",
                    rule.name, rule.kind
                ));
            }
        }
    }
    Ok(all_ok)
}

/// Resolves a module contract and its Rust source from a `.qnt` spec or `.bundle`.
fn load_module_contract(
    spec_path: &str,
    module_name: &str,
    modules_dir: Option<&str>,
) -> Result<(ModuleContract, String), CouldNotRun> {
    let (admitted, files) = if spec_path.ends_with(".bundle") {
        let bytes = read_bytes(spec_path)?;
        let split = temper_ir::bundle::split(&bytes);
        let Ok(text) = core::str::from_utf8(&split.bundle) else {
            say("export-module failed: bundle is not UTF-8");
            return Err(CouldNotRun);
        };
        let (admitted, files, _) = load_bundle_text(text).map_err(|err| {
            say(&format!("export-module failed: {err:?}"));
            CouldNotRun
        })?;
        (admitted, files)
    } else {
        let files = load_spec_bundle_files(spec_path, modules_dir)?;
        let ceilings = Ceilings {
            destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
        };
        let admitted = load(&files, &ceilings).map_err(|err| {
            say(&format!("export-module failed: {err:?}"));
            CouldNotRun
        })?;
        (admitted, files)
    };

    let wanted = module_name.strip_suffix(".rs").unwrap_or(module_name);
    let Some(contract) = admitted
        .ir
        .module_contracts
        .iter()
        .find(|c| c.name.as_str() == wanted)
        .cloned()
    else {
        say(&format!(
            "export-module failed: module '{wanted}' not found in {spec_path}"
        ));
        return Err(CouldNotRun);
    };

    let Some(source) = files
        .iter()
        .find(|f| ir_sha256(f.text.as_bytes()).0.as_slice() == contract.source_hash.as_slice())
        .map(|f| f.text.clone())
    else {
        say(&format!("export-module failed: source for module '{wanted}' not found"));
        return Err(CouldNotRun);
    };

    Ok((contract, source))
}

/// Runs Verus with `-V cvc5 --log smt` on `proof_file`, returning `Ok(true)` when Verus reports `0 errors`.
fn run_verus_cvc5(verus: &str, cvc5: &str, proof_file: &str, logs: &str) -> Result<(bool, String), CouldNotRun> {
    let verus_args = [
        proof_file.to_string(),
        String::from("--crate-type=lib"),
        String::from("-V"),
        String::from("cvc5"),
        String::from("-V"),
        String::from("no-solver-version-check"),
        String::from("--log"),
        String::from("smt"),
        String::from("--log-dir"),
        logs.to_string(),
    ];
    let ran = run_with_env(verus, &verus_args, &[("VERUS_CVC5_PATH", cvc5)]).map_err(|_| {
        say("could not run: verus");
        CouldNotRun
    })?;
    let all = format!("{}\n{}", ran.errors, ran.output);
    let Some(results) = ran
        .output
        .lines()
        .find_map(|line| line.strip_prefix("verification results:: "))
    else {
        return Ok((false, all));
    };
    let ok = ran.code == Some(0) && results.ends_with(" 0 errors");
    if ok {
        say(&format!("verus -V cvc5: {results}"));
    }
    Ok((ok, all))
}

/// Forbidden tokens in an emitted Lean certificate outside `#print axioms` lines.
const BANNED_LEAN_TOKENS: &[&str] = &[
    "sorry",
    "admit",
    "native_decide",
    "axiom",
    "unsafe",
    "implemented_by",
    "extern",
];

fn has_banned_lean_token(lean_source: &str) -> Option<&'static str> {
    for line in lean_source.lines() {
        if line.trim_start().starts_with("#print axioms") {
            continue;
        }
        for token in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if let Some(&bad) = BANNED_LEAN_TOKENS.iter().find(|&&b| b == token) {
                return Some(bad);
            }
        }
    }
    None
}

/// Verifies one emitted `.lean` file with `lake -d <lean_dir> env lean <path>` and checks that
/// `expected_vcs` theorems print only Lean's three standard axioms (or no axioms).
fn verify_one_lean_file(
    lake: &str,
    lean_dir: &str,
    lean_path: &str,
    expected_vcs: usize,
) -> Result<(bool, Vec<String>), CouldNotRun> {
    let lean_path_abs = canonical_path(lean_path).map_err(|_| {
        say(&format!("could not run: emitted Lean file missing at {lean_path}"));
        CouldNotRun
    })?;
    let check_args = [
        String::from("-d"),
        lean_dir.to_string(),
        String::from("env"),
        String::from("lean"),
        lean_path_abs,
    ];
    let ran = run_with_env(lake, &check_args, &[]).map_err(|_| {
        say(&format!("could not run: {lake} env lean"));
        CouldNotRun
    })?;
    if ran.code != Some(0) {
        return Ok((
            false,
            vec![format!(
                "lake env lean failed on {lean_path}:\n{}{}",
                ran.output.trim_end(),
                ran.errors.trim_end()
            )],
        ));
    }
    let flat = ran.output.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut verified = 0_usize;
    let mut lines = Vec::new();
    let allowed = ["propext", "Classical.choice", "Quot.sound"];
    let mut rest_str = flat.as_str();
    while !rest_str.is_empty() {
        let next_dep = rest_str.find("depends on axioms:");
        let next_none = rest_str.find("does not depend on any axioms");
        match (next_dep, next_none) {
            (Some(d), Some(n)) if n < d => {
                let end = n.saturating_add("does not depend on any axioms".len());
                lines.push(format!("  lean: {}", rest_str[..end].trim()));
                verified = verified.saturating_add(1);
                rest_str = &rest_str[end..];
            }
            (Some(d), _) => {
                let after = rest_str[d.saturating_add("depends on axioms:".len())..].trim_start();
                let Some(close) = after.find(']') else {
                    return Ok((false, vec![format!("lean: unexpected axioms line: {flat}")]));
                };
                let bracketed = &after[..=close];
                let Some(inner) = bracketed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                    return Ok((false, vec![format!("lean: unexpected axioms line: {flat}")]));
                };
                for ax in inner.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if !allowed.contains(&ax) {
                        return Ok((
                            false,
                            vec![format!("lean: theorem rests on non-standard axiom '{ax}': {bracketed}")],
                        ));
                    }
                }
                let head = rest_str[..d].trim();
                lines.push(format!("  lean: {head} depends on axioms: {bracketed}"));
                verified = verified.saturating_add(1);
                rest_str = &after[close.saturating_add(1)..];
            }
            (None, Some(n)) => {
                let end = n.saturating_add("does not depend on any axioms".len());
                lines.push(format!("  lean: {}", rest_str[..end].trim()));
                verified = verified.saturating_add(1);
                rest_str = &rest_str[end..];
            }
            (None, None) => break,
        }
    }
    if verified != expected_vcs {
        return Ok((
            false,
            vec![format!(
                "lean: expected {expected_vcs} axiom reports on {lean_path}, got {verified} (output: {flat})"
            )],
        ));
    }
    Ok((true, lines))
}

/// Verifies emitted module `.lean` files using stock `lake env lean` in `lean_dir`, checking zero
/// banned tokens and that every `verification_condition_holds` theorem rests on no more than
/// `[propext, Classical.choice, Quot.sound]`. When multiple VCs are emitted, writes per-VC `.lean`
/// files under `{out}/lean/` and checks them in bounded batches of 2 to keep peak memory small.
fn verify_emitted_module_lean(
    out_dir: &str,
    lean_out: &str,
    lean_source: &str,
    expected_vcs: usize,
    lean_dir: &str,
    lean_bin: Option<&str>,
) -> Result<bool, CouldNotRun> {
    if let Some(bad) = has_banned_lean_token(lean_source) {
        say(&format!("lean: refused emitted file containing banned token '{bad}'"));
        return Ok(false);
    }
    let lake = match lean_bin {
        Some(dir) => format!("{dir}/lake"),
        None => String::from("lake"),
    };
    let lean_dir = canonical_path(lean_dir).map_err(|_| {
        say(&format!("could not run: no Lean package directory at {lean_dir}"));
        CouldNotRun
    })?;
    let build_args = [
        String::from("-d"),
        lean_dir.clone(),
        String::from("build"),
        String::from("Checker"),
    ];
    let built = run_with_env(&lake, &build_args, &[]).map_err(|_| {
        say(&format!("could not run: {lake} build Checker"));
        CouldNotRun
    })?;
    if built.code != Some(0) {
        say(&format!("lean build Checker failed: {}", built.errors.trim_end()));
        return Ok(false);
    }
    if expected_vcs <= 1 {
        let (ok, lines) = verify_one_lean_file(&lake, &lean_dir, lean_out, expected_vcs)?;
        for line in lines {
            say(&line);
        }
        if ok {
            say(&format!(
                "lake env lean: verified {expected_vcs}/{expected_vcs} verification conditions (standard axioms only, 0 sorry)"
            ));
        }
        return Ok(ok);
    }
    // Split the combined file by top-level `namespace ` blocks into `{out_dir}/lean/<idx>_<ns>.lean`
    // so each VC is verified cleanly in its own Lean process without accumulating memory across VCs.
    let Some(first_ns) = lean_source.find("\nnamespace ") else {
        let (ok, lines) = verify_one_lean_file(&lake, &lean_dir, lean_out, expected_vcs)?;
        for line in lines {
            say(&line);
        }
        return Ok(ok);
    };
    let header = &lean_source[..first_ns.saturating_add(1)];
    let body = &lean_source[first_ns.saturating_add(1)..];
    let per_vc_dir = format!("{out_dir}/lean");
    make_directories(&per_vc_dir)?;
    let mut vc_files: Vec<String> = Vec::new();
    for (idx, block) in body.split("\nnamespace ").enumerate() {
        let block_text = if idx == 0 {
            block.to_string()
        } else {
            format!("namespace {block}")
        };
        if block_text.trim().is_empty() {
            continue;
        }
        let ns_name = block_text
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.rsplit('.').next())
            .unwrap_or("vc");
        let path = format!("{per_vc_dir}/{idx:02}_{ns_name}.lean");
        write_text(&path, &format!("{header}{block_text}\n"))?;
        vc_files.push(path);
    }
    if vc_files.len() != expected_vcs {
        say(&format!(
            "lean: expected {expected_vcs} VC blocks in {lean_out}, found {}",
            vc_files.len()
        ));
        return Ok(false);
    }
    let mut small_files: Vec<String> = Vec::new();
    let mut large_files: Vec<String> = Vec::new();
    for path in vc_files {
        let len = read_text(&path).map_or(0, |s| s.len());
        if len > 200_000 {
            large_files.push(path);
        } else {
            small_files.push(path);
        }
    }
    let mut all_ok = true;
    let mut verified_count = 0_usize;
    for batch in small_files.chunks(4) {
        let results = temper_io::at_once(batch, |path| verify_one_lean_file(&lake, &lean_dir, path, 1));
        for res in results {
            let (ok, lines) = res?;
            for line in lines {
                say(&line);
            }
            if ok {
                verified_count = verified_count.saturating_add(1);
            } else {
                all_ok = false;
            }
        }
    }
    for path in &large_files {
        let (ok, lines) = verify_one_lean_file(&lake, &lean_dir, path, 1)?;
        for line in lines {
            say(&line);
        }
        if ok {
            verified_count = verified_count.saturating_add(1);
        } else {
            all_ok = false;
        }
    }
    if all_ok {
        say(&format!(
            "lake env lean: verified {verified_count}/{expected_vcs} verification conditions (standard axioms only, 0 sorry)"
        ));
    }
    Ok(all_ok)
}

/// What Verus proved of a module, through the one checker (C-12): Verus proves the module's proof file with cvc5 and
/// logs each query, `verus_vc` makes each a question, and cvc5's proof of it, translated, must be accepted by the Rust
/// checker. Each is written to the directory as `<log>_q<k>.smt2` and `.proof`, and all accepted queries are emitted
/// as a standalone Lean 4 file (`--lean-out <file.lean>` or `<out>/ModuleCert.lean`) over `Checker.Proof`. When
/// `--lean-dir <proofs/lean/checker>` is provided, `lake env lean` verifies the emitted file directly.
fn run_module_emit(input_path: &str, options: &[String]) -> Result<bool, CouldNotRun> {
    let options = Options::read(options)?;
    let (out, verus) = (options.get("out")?, options.get("verus")?);
    let tools = Tools {
        cvc5: options.get("cvc5")?,
        z3: String::new(),
        ethos: String::new(),
        logos: String::new(),
        calculus: String::new(),
        scratch: String::new(),
    };
    let module_opt = options.0.get("module").map(String::as_str);
    let modules_dir = options.0.get("modules-dir").map(String::as_str);
    let lean_out = options
        .0
        .get("lean-out")
        .cloned()
        .unwrap_or_else(|| format!("{out}/ModuleCert.lean"));
    let lean_dir = options.0.get("lean-dir").map(String::as_str);
    let lean_bin = options.0.get("lean-bin").map(String::as_str);

    make_directories(&out)?;
    let logs = if let Some(module_name) = module_opt {
        let (contract, source) = load_module_contract(input_path, module_name, modules_dir)?;
        let mut given: BTreeSet<StandIn> = BTreeSet::new();
        let mut attempt: usize = 0;
        loop {
            let held: Vec<StandIn> = given.iter().cloned().collect();
            let file_text = proof_file_given(&contract, &source, &held).map_err(|err| {
                say(&format!("export-module failed: {err:?}"));
                CouldNotRun
            })?;
            let proof_at = format!("{out}/{}_proof.rs", contract.name.as_str());
            write_text(&proof_at, &file_text)?;
            let attempt_logs = format!("{out}/verus-log-{attempt}");
            attempt = attempt.saturating_add(1);
            make_directories(&attempt_logs)?;
            let attempt_logs = canonical_path(&attempt_logs).map_err(|_| {
                say("could not run: no directory for Verus's log");
                CouldNotRun
            })?;
            let (ok, said) = run_verus_cvc5(&verus, &tools.cvc5, &proof_at, &attempt_logs)?;
            if ok {
                break attempt_logs;
            }
            let before = given.len();
            match asked_in(&said) {
                Ok(asked) => {
                    given.extend(asked);
                    if given.len() == before {
                        say(&format!("verus: {}", said.trim_end()));
                        return Ok(false);
                    }
                }
                Err(_) => {
                    say(&format!("verus: {}", said.trim_end()));
                    return Ok(false);
                }
            }
        }
    } else {
        let logs = format!("{out}/verus-log");
        make_directories(&logs)?;
        let logs = canonical_path(&logs).map_err(|_| {
            say("could not run: no directory for Verus's log");
            CouldNotRun
        })?;
        let (ok, said) = run_verus_cvc5(&verus, &tools.cvc5, input_path, &logs)?;
        if !ok {
            say(&format!("verus: {}", said.trim_end()));
            return Ok(false);
        }
        logs
    };

    let mut log_files = files_in(&logs)?;
    log_files.sort();
    let mut all = true;
    let mut proved_queries: Vec<(String, String, String)> = Vec::new();
    let mut direct_vcs: Vec<DirectLeanVc> = Vec::new();
    for log in log_files {
        let Some(stem) = log.strip_suffix(".smt2").and_then(|path| path.rsplit('/').next()) else {
            continue;
        };
        let questions = verus_vc::questions(&read_text(&log)?, &tools).map_err(|why| {
            say(&format!("could not run: {stem}: no question: {why:?}"));
            CouldNotRun
        })?;
        for (at, question) in questions.iter().enumerate() {
            let name = format!("{stem}_q{at}");
            write_text(&format!("{out}/{name}.smt2"), question)?;
            let verdict = match module_proof(question, &tools)? {
                Ok(proof) => {
                    write_text(&format!("{out}/{name}.proof"), &proof)?;
                    if lean_dir.is_some()
                        && proof.lines().count() > 40_000
                        && let Ok(statement) = lean_proof::statement(question)
                    {
                        direct_vcs.push(DirectLeanVc {
                            name: name.clone(),
                            statement,
                            question: question.clone(),
                        });
                        String::from("accepted (direct stock Lean 4)")
                    } else {
                        proved_queries.push((name.clone(), question.clone(), proof));
                        String::from("accepted")
                    }
                }
                Err(why) => {
                    if lean_dir.is_some()
                        && let Ok(statement) = lean_proof::statement(question)
                    {
                        direct_vcs.push(DirectLeanVc {
                            name: name.clone(),
                            statement,
                            question: question.clone(),
                        });
                        format!("deferred to stock Lean 4 ({why})")
                    } else {
                        all = false;
                        why
                    }
                }
            };
            say(&format!("{name}: {verdict}"));
        }
    }
    if !all {
        return Ok(false);
    }
    let total_vcs = proved_queries.len().saturating_add(direct_vcs.len());
    if total_vcs == 0 {
        say("export-module failed: Verus logged no verification conditions");
        return Ok(false);
    }
    let lean_source = render_module_lean_with_direct(&proved_queries, &direct_vcs).map_err(|why| {
        say(&format!("export-module failed to render Lean: {why}"));
        CouldNotRun
    })?;
    write_text(&lean_out, &lean_source)?;
    say(&format!(
        "export-module: wrote {lean_out} ({total_vcs} verification conditions: {} checker-replay, {} direct Lean 4)",
        proved_queries.len(),
        direct_vcs.len()
    ));
    if let Some(dir) = lean_dir {
        return verify_emitted_module_lean(&out, &lean_out, &lean_source, total_vcs, dir, lean_bin);
    }
    Ok(true)
}

/// cvc5's proof of one of a module's questions, translated and accepted by the Rust checker, or why there is none.
fn module_proof(question: &str, tools: &Tools) -> Result<Result<String, String>, CouldNotRun> {
    let Some(hash) = obligation_of(question) else {
        return Ok(Err(String::from("the checker can't read the question")));
    };
    let Answer::Unsat { proof } = ask_cvc5_told(tools, question, CVC5_WORK.value(), FOR_VERUS)?.0 else {
        return Ok(Err(String::from("cvc5 wrote no proof")));
    };
    let translated = match translate(&proof, &hash) {
        Ok(translated) => translated,
        Err(why) => return Ok(Err(format!("the proof can't be translated: {why:?}"))),
    };
    Ok(match check(question, &translated, &[]) {
        Ok(_) => Ok(translated),
        Err(refusal) => Err(format!("refused {} {}", refusal.command, reason_word(refusal.why))),
    })
}

/// An agent's Lean proof of a question, checked as `lean_proof` says: Temper writes the theorem from the question, and
/// Lean builds and replays the agent's script in a sandbox. It passes when the kernel accepted it on Lean's three
/// standard axioms at most.
fn verify_lean_proof(question: &str, proof: &str, options: &[String]) -> Result<bool, CouldNotRun> {
    let options = Options::read(options)?;
    let lean_bin = options.get("lean-bin")?;
    let question = read_text(question)?;
    if let Ok(statement) = lean_proof::statement(&question) {
        say(&format!("statement: theorem temper_obligation : {statement}"));
    }
    match lean_proof::verify(&question, &read_text(proof)?, &lean_bin) {
        Ok(LeanVerdict::Accepted { axioms }) => {
            say(&format!("lean-proof: accepted, resting on [{}]", axioms.join(", ")));
            Ok(true)
        }
        Ok(LeanVerdict::Refused(why)) => {
            say(&format!("lean-proof: refused: {why}"));
            Ok(false)
        }
        Err(why) => {
            say(&format!("could not run: {why}"));
            Err(CouldNotRun)
        }
    }
}

fn main() -> ExitCode {
    let args = arguments();
    let (passed, line) = match args.split_first() {
        Some((command, rest)) if command == "run" => match run(rest) {
            Ok(true) => (true, "gate: pass"),
            Ok(false) => (false, "gate: fail"),
            Err(CouldNotRun) => (false, "gate: could-not-run"),
        },
        Some((command, [path])) if command == "hash" => match read_text(path) {
            Ok(question) => {
                say(&obligation_of(&question).unwrap_or_default());
                (true, "gate: pass")
            }
            Err(_) => (false, "gate: could-not-run"),
        },
        Some((command, [])) if command == "rule-table" => {
            say(&table_text());
            (true, "gate: pass")
        }
        Some((command, [question, proof, lemmas @ ..]))
            if command == "judge" || command == "judge-as-another-checker" =>
        {
            match judge(question, proof, lemmas, command != "judge") {
                Ok(()) => (true, "gate: pass"),
                Err(CouldNotRun) => (false, "gate: could-not-run"),
            }
        }
        Some((command, [question, options @ ..])) if command == "translate" => {
            match translated_proof(question, options) {
                Ok(()) => (true, "gate: pass"),
                Err(CouldNotRun) => (false, "gate: could-not-run"),
            }
        }
        Some((command, [spec_path, options @ ..])) if command == "export-lean" => {
            match run_lean_emit(spec_path, options) {
                Ok(true) => (true, "gate: pass"),
                Ok(false) => (false, "gate: fail"),
                Err(CouldNotRun) => (false, "gate: could-not-run"),
            }
        }
        Some((command, [question, proof, options @ ..])) if command == "verify-lean-proof" => {
            match verify_lean_proof(question, proof, options) {
                Ok(true) => (true, "gate: pass"),
                Ok(false) => (false, "gate: fail"),
                Err(CouldNotRun) => (false, "gate: could-not-run"),
            }
        }
        Some((command, [proof_file, options @ ..])) if command == "export-module" => {
            match run_module_emit(proof_file, options) {
                Ok(true) => (true, "gate: pass"),
                Ok(false) => (false, "gate: fail"),
                Err(CouldNotRun) => (false, "gate: could-not-run"),
            }
        }
        _ => {
            say("usage: proof-gate run --name value .. | hash <question> | rule-table \
                 | judge <question> <proof> [<lemma question> <lemma proof>].. \
                 | judge-as-another-checker <question> <proof> [<lemma question> <lemma proof>].. \
                 | translate <question> --cvc5 <path> \
                 | export-lean <spec.qnt|app.bundle> --out <file.lean> --cvc5 <path> [--name <Module>] [--modules-dir <dir>] \
                 | export-module <proof.rs|spec.qnt|app.bundle> --out <directory> --verus <path> --cvc5 <path> [--module <name>] [--modules-dir <dir>] [--lean-out <file.lean>] [--lean-dir <proofs/lean/checker>] [--lean-bin <dir>] \
                 | verify-lean-proof <question.smt2> <proof.lean> --lean-bin <directory>");
            (false, "gate: could-not-run")
        }
    };
    say(line);
    if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
