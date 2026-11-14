//! Sesh's bar for the proof checker, measured: `explorer-check proof-bar <solvers> <scratch> <out or -> <path>..`. Each
//! path is a question (`.smt2`), or an app (a spec file or a directory), whose rules' questions it asks. For each
//! question: what cvc5 says, and, on a proof, what the small checker, Ethos and Logos each make of the proof cvc5 wrote,
//! by the clock and in instructions, and whether the checker refuses that proof with one thing wrong. It writes one
//! line per question with no text out of an app, only its numbers, so it can run on a private app. It judges nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use temper_admission::mutation::{Kind, Mutant, mutants_of};
use temper_admission::rules::questions_of;
use temper_admission::solvers::{
    Answer, SecondOpinion, StepClaim, Tools, ask_cvc5_counted, judge_claims, second_opinion_counted, translate,
};
use temper_check::checker::text::read_question;
use temper_check::checker::{Trace, check_within};
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::Asking;
use temper_ir::limits::{Count, DESTINATION_DEADLINE_CEILING};
use temper_step::terms::Terms;

use crate::budget::instructions_during;

/// How many broken copies of one proof the checker is handed, taken evenly from all that can be made.
const MUTANTS_PER_PROOF: usize = 300;
/// How many of those Ethos is handed too, since each of its runs costs a process.
const MUTANTS_FOR_ETHOS: usize = 12;
const RUNS_OF_A_PROCESS: usize = 3;
const RUNS_IN_PROCESS: usize = 5;

fn least_ms(runs: usize, mut work: impl FnMut()) -> f64 {
    let mut least = f64::MAX;
    for _ in 0..runs {
        let began = Instant::now();
        work();
        least = least.min(began.elapsed().as_secs_f64() * 1000.0);
    }
    least
}

fn rule_of_command(proof: &str, command: usize) -> String {
    let line = proof.lines().nth(command).unwrap_or_default();
    let mut words = line.split_whitespace();
    match words.next() {
        Some("(step") => {
            words.next();
            words.next().unwrap_or("(no rule)").to_string()
        }
        Some(first) => first.trim_start_matches('(').to_string(),
        None => "(no line)".to_string(),
    }
}

/// `correct` from a tool on this file, under what it needs for a proof to count.
fn says_correct(tool: &str, flags: &[&str], path: &str) -> Result<bool, String> {
    let out = Command::new(tool)
        .args(flags)
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{tool}: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(out.status.success() && text.split_whitespace().next() == Some("correct"))
}

struct Judges {
    tools: Tools,
    ethos_flags: Vec<&'static str>,
}

impl Judges {
    fn ethos_file(&self, proof: &str, name: &str) -> Result<String, String> {
        let path = format!("{}/{name}.eo", self.tools.scratch);
        fs::write(&path, format!("(include \"{}\")\n{proof}\n", self.tools.calculus)).map_err(|e| e.to_string())?;
        Ok(path)
    }

    fn ethos(&self, proof: &str, name: &str) -> Result<bool, String> {
        says_correct(&self.tools.ethos, &self.ethos_flags, &self.ethos_file(proof, name)?)
    }
}

/// What the checker makes of a question and a proof as the solver wrote it, as a word.
fn ours(question: &str, hash: &str, solver_proof: &str) -> (String, u64) {
    let translated = match translate(solver_proof, hash) {
        Ok(translated) => translated,
        Err(why) => return (format!("translation:{why:?}"), 0),
    };
    let mut trace = Trace::default();
    match check_within(question, &translated, &[], &mut trace, Count(u64::MAX)) {
        Ok(_) => ("accepted".to_string(), trace.commands_run),
        Err(refusal) => (
            format!(
                "refused:{}:{:?}",
                rule_of_command(&translated, refusal.command),
                refusal.why
            ),
            trace.commands_run,
        ),
    }
}

/// A step of a solver's proof, handed under another rule's name and accepted: which two rules, and whether Z3, trusting
/// nothing of the checker's, finds that step's conclusion follows from its premises, for any value of what is free.
fn held_by_z3(judges: &Judges, question: &str, hash: &str, proof: &str, mutant: &Mutant) -> Result<String, String> {
    let (Ok(asked), Ok(translated)) = (translate(proof, hash), translate(&mutant.proof, hash)) else {
        return Ok("no-translation".to_string());
    };
    let line = asked.lines().zip(translated.lines()).find(|(one, other)| one != other);
    let Some((one, other)) = line else {
        return Ok("no-difference".to_string());
    };
    let rule_in = |text: &str| text.split_whitespace().nth(2).unwrap_or_default().to_string();
    let names = format!("{}->{}", rule_in(one), rule_in(other));
    let mut trace = Trace::default();
    if check_within(question, &translated, &[], &mut trace, Count(u64::MAX)).is_err() {
        return Ok(format!("{names}:refused-now"));
    }
    let mut claims = Vec::new();
    for step in &trace.steps {
        if matches!(step.rule, "skolemize" | "lemma") {
            continue;
        }
        claims.push(StepClaim {
            premises: step.premises.clone(),
            conclusion: step.conclusion,
        });
    }
    let declarations: Vec<&str> = question.lines().filter(|line| line.starts_with("(declare")).collect();
    let said = match judge_claims(&judges.tools, &declarations.join("\n"), &trace.terms, &claims) {
        Ok(Ok(judged)) if judged.no_answer == 0 => "every-step-follows".to_string(),
        Ok(Ok(judged)) => format!("follows-{}-no-answer-{}", judged.follows, judged.no_answer),
        Ok(Err(at)) => format!("WRONG-STEP-{at}"),
        Err(failure) => format!("z3-failed-{failure:?}").chars().take(40).collect(),
    };
    Ok(format!("{names}:{said}"))
}

fn one_question(judges: &Judges, app: &str, at: usize, question: &str, row: &mut String) -> Result<(), String> {
    let wide = Count(4_000_000_000);
    let began = Instant::now();
    let asked = ask_cvc5_counted(&judges.tools, question, wide).map_err(|failure| format!("{failure:?}"))?;
    let cvc5_ms = began.elapsed().as_secs_f64() * 1000.0;
    let (answer, used) = asked;
    let _ = write!(
        row,
        "{{\"app\":\"{app}\",\"q\":{at},\"bytes\":{},\"cvc5_units\":{},\"cvc5_ms\":{cvc5_ms:.2}",
        question.len(),
        used.0
    );
    let proof = match answer {
        Answer::Unsat { proof } => proof,
        other => {
            let word = match other {
                Answer::Sat => "sat",
                Answer::Unknown => "unknown",
                _ => "out_of_budget",
            };
            let _ = write!(row, ",\"answer\":\"{word}\"}}");
            return Ok(());
        }
    };
    let mut terms = Terms::new();
    let read = match read_question(&mut terms, question) {
        Ok(read) => read,
        Err(_) => {
            let _ = write!(row, ",\"answer\":\"unsat\",\"ours\":\"unreadable\"}}");
            return Ok(());
        }
    };
    let hash = read.obligation.hex();
    let (word, commands) = ours(question, &hash, &proof);
    let translate_ms = least_ms(RUNS_IN_PROCESS, || {
        let _ = translate(&proof, &hash);
    });
    let translated = translate(&proof, &hash).unwrap_or_default();
    let check_ms = least_ms(RUNS_IN_PROCESS, || {
        let mut trace = Trace::default();
        let _ = check_within(question, &translated, &[], &mut trace, Count(u64::MAX));
    });
    let (_, check_instructions) = instructions_during(|| {
        let mut trace = Trace::default();
        let _ = check_within(question, &translated, &[], &mut trace, Count(u64::MAX));
    })
    .unwrap_or(((), 0));
    let (_, translate_instructions) = instructions_during(|| {
        let _ = translate(&proof, &hash);
    })
    .unwrap_or(((), 0));

    let name = format!("{app}-{at}");
    let ethos_path = judges.ethos_file(&proof, &name)?;
    let ethos = says_correct(&judges.tools.ethos, &judges.ethos_flags, &ethos_path)?;
    let ethos_ms = least_ms(RUNS_OF_A_PROCESS, || {
        let _ = says_correct(&judges.tools.ethos, &judges.ethos_flags, &ethos_path);
    });
    let (_, ethos_instructions) =
        instructions_during(|| says_correct(&judges.tools.ethos, &judges.ethos_flags, &ethos_path))
            .unwrap_or((Ok(false), 0));
    let logos_path = format!("{}/{name}.cpc", judges.tools.scratch);
    fs::write(&logos_path, &proof).map_err(|e| e.to_string())?;
    let logos = says_correct(&judges.tools.logos, &[], &logos_path)?;
    let logos_ms = least_ms(RUNS_OF_A_PROCESS, || {
        let _ = says_correct(&judges.tools.logos, &[], &logos_path);
    });
    let (_, logos_instructions) =
        instructions_during(|| says_correct(&judges.tools.logos, &[], &logos_path)).unwrap_or((Ok(false), 0));
    let z3 = match second_opinion_counted(&judges.tools, question, wide) {
        Ok((SecondOpinion::Agrees, _)) => "agrees",
        Ok((SecondOpinion::Counterexample, _)) => "counterexample",
        Ok((SecondOpinion::NoAnswer, _)) => "no_answer",
        Err(_) => "failed",
    };

    // The same proof with one thing wrong, if it was right.
    let (mut mutants, mut mutants_accepted, mut ethos_mutants, mut ethos_mutants_correct) =
        (0_u64, 0_u64, 0_u64, 0_u64);
    let mut both_accept: BTreeMap<String, u64> = BTreeMap::new();
    let mut accepted_kinds: BTreeMap<String, u64> = BTreeMap::new();
    let mut wrong_names: BTreeMap<String, u64> = BTreeMap::new();
    // A question holding `false` as a fact is refuted by that fact alone, so a proof cut down to it still proves it.
    let holds_false = question.lines().any(|line| line.trim() == "(assert false)");
    if word == "accepted"
        && let Ok(all) = mutants_of(&proof)
    {
        let stride = (all.len() / MUTANTS_PER_PROOF).max(1);
        let for_ethos = (all.len() / MUTANTS_FOR_ETHOS).max(1);
        for (place, mutant) in all.iter().enumerate() {
            let ethos_sees = place % for_ethos == 0;
            if place % stride != 0 && !ethos_sees {
                continue;
            }
            mutants += 1;
            let (said, _) = ours(question, &hash, &mutant.proof);
            let accepted = said == "accepted";
            if accepted {
                mutants_accepted += 1;
                *accepted_kinds.entry(mutant.kind.name().to_string()).or_default() += 1;
                if mutant.kind == Kind::WrongRuleName {
                    let said = held_by_z3(judges, question, &hash, &proof, mutant)?;
                    *wrong_names.entry(said).or_default() += 1;
                }
            }
            if ethos_sees {
                ethos_mutants += 1;
                let correct = judges.ethos(&mutant.proof, &format!("{name}-m"))?;
                if correct {
                    ethos_mutants_correct += 1;
                }
                if correct != accepted {
                    *both_accept
                        .entry(format!(
                            "{}:{}",
                            mutant.kind.name(),
                            if accepted { "ours_only" } else { "ethos_only" }
                        ))
                        .or_default() += 1;
                }
            }
        }
    }
    let differ: Vec<String> = both_accept
        .iter()
        .map(|(key, count)| format!("\"{key}\":{count}"))
        .collect();
    let kinds: Vec<String> = accepted_kinds
        .iter()
        .map(|(key, count)| format!("\"{key}\":{count}"))
        .collect();
    let names: Vec<String> = wrong_names
        .iter()
        .map(|(key, count)| format!("\"{key}\":{count}"))
        .collect();
    let _ = write!(
        row,
        ",\"holds_false\":{holds_false},\"accepted_kinds\":{{{}}},\"wrong_names\":{{{}}}",
        kinds.join(","),
        names.join(",")
    );
    let _ = write!(
        row,
        ",\"answer\":\"unsat\",\"proof_bytes\":{},\"proof_lines\":{},\"translated_bytes\":{},\"commands\":{commands},\"ours\":\"{word}\",\
         \"ethos\":{ethos},\"logos\":{logos},\"z3\":\"{z3}\",\"ours_translate_ms\":{translate_ms:.4},\"ours_check_ms\":{check_ms:.4},\
         \"ours_translate_instr\":{translate_instructions},\"ours_check_instr\":{check_instructions},\"ethos_ms\":{ethos_ms:.3},\
         \"ethos_instr\":{ethos_instructions},\"logos_ms\":{logos_ms:.3},\"logos_instr\":{logos_instructions},\"mutants\":{mutants},\
         \"mutants_accepted\":{mutants_accepted},\"ethos_mutants\":{ethos_mutants},\"ethos_mutants_correct\":{ethos_mutants_correct},\"mutants_differ\":{{{}}}}}",
        proof.len(),
        proof.lines().count(),
        translated.len(),
        differ.join(","),
    );
    let _ = fs::remove_file(&ethos_path);
    let _ = fs::remove_file(&logos_path);
    let _ = fs::remove_file(format!("{}/{name}-m.eo", judges.tools.scratch));
    Ok(())
}

fn questions_at(path: &str) -> Result<Vec<String>, String> {
    let at = Path::new(path);
    if at.extension().is_some_and(|extension| extension == "smt2") {
        return Ok(vec![fs::read_to_string(at).map_err(|e| format!("{path}: {e}"))?]);
    }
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
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let Ok(admitted) = load(&files, &ceilings) else {
        return Ok(Vec::new());
    };
    let mut questions = Vec::new();
    for (rule, why_not) in questions_of(&admitted.ir, Asking::OnePerRule) {
        if why_not.is_none() {
            questions.extend(rule.questions);
        }
    }
    Ok(questions)
}

pub fn run(solvers: &str, scratch: &str, out: &str, paths: &[&str]) -> Result<(), String> {
    let judges = Judges {
        tools: Tools {
            cvc5: format!("{solvers}/cvc5"),
            z3: format!("{solvers}/z3"),
            ethos: format!("{solvers}/ethos"),
            logos: format!("{solvers}/logos"),
            calculus: format!("{solvers}/cpc/Cpc.eo"),
            scratch: scratch.to_string(),
        },
        ethos_flags: vec!["--require-proof-of-false"],
    };
    let mut lines = String::new();
    for path in paths {
        let app = Path::new(path)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (at, question) in questions_at(path)?.iter().enumerate() {
            let mut row = String::new();
            one_question(&judges, &app, at, question, &mut row)?;
            println!("{row}");
            lines.push_str(&row);
            lines.push('\n');
        }
    }
    if out != "-" {
        fs::write(out, lines).map_err(|e| format!("{out}: {e}"))?;
    }
    Ok(())
}
