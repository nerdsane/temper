//! `checker-bar`: a pack of questions and proofs through the small checker, the very `check` admission calls.
//!
//! - `stamp <in> <out>`: fills each proof's `(proves ?)` with its question's hash.
//! - `run <pack> [threads] [repeats]`: checks every case, says how many it accepted, and the least time.
//! - `one <question file> <proof file>`: one case as one process, for what a whole process costs.
//! - `questions <pack>`: reads every case's question and no proof, for what reading alone costs.
//! - `agree <pack>`: the same answers, the very same refusals included, on 1, 2, 4, 8 and 16 threads, with every other
//!   proof cut short by a line so that half of them are refused.
//! - `sha <file>..`: each file's SHA-256 as the checker takes it, to hold it to another program's.
//!
//! A pack is `=== <name>`, a question, a line `--- `, a proof, and so on. Its text may hold a private app's question,
//! so what this prints is only counts and a name the pack gave, and a pack of a private app stays where it was made.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use temper_check::checker::text::read_question;
use temper_check::checker::{Refusal, ThisChecker, Trace, check, check_by};
use temper_ir::limits::Count;
use temper_step::terms::Terms;

struct Case<'a> {
    name: &'a str,
    question: &'a str,
    proof: &'a str,
}

fn cases(pack: &str) -> Vec<Case<'_>> {
    pack.split("=== ")
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, rest) = part.split_once('\n').expect("a case's name");
            let (question, proof) = rest.split_once("--- \n").expect("a case's proof");
            Case { name, question, proof }
        })
        .collect()
}

/// One word for each case, in the pack's order, however many threads took them.
fn verdicts(cases: &[Case<'_>], threads: usize) -> Vec<Result<(), Refusal>> {
    let checker = ThisChecker::worked_out();
    let one = |case: &Case<'_>| {
        check_by(
            checker,
            case.question,
            case.proof,
            &[],
            &mut Trace::default(),
            Count(u64::MAX),
        )
        .map(|_| ())
    };
    if threads <= 1 {
        return cases.iter().map(one).collect();
    }
    let next = AtomicUsize::new(0);
    let mut parts: Vec<(usize, Result<(), Refusal>)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(case) = cases.get(at) else { return found };
                        found.push((at, one(case)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker"))
            .collect()
    });
    parts.sort_by_key(|(at, _)| *at);
    parts.into_iter().map(|(_, verdict)| verdict).collect()
}

fn stamp(from: &str, to: &str) {
    let pack = fs::read_to_string(from).expect("the pack");
    let mut out = String::with_capacity(pack.len() + 80 * pack.len() / 400);
    for case in cases(&pack) {
        let mut terms = Terms::new();
        let hash = read_question(&mut terms, case.question)
            .map_err(|why| panic!("{}: {why:?}", case.name))
            .map(|read| read.obligation.hex())
            .unwrap();
        out.push_str("=== ");
        out.push_str(case.name);
        out.push('\n');
        out.push_str(case.question);
        out.push_str("--- \n");
        out.push_str(&case.proof.replacen("(proves ?)", &format!("(proves {hash})"), 1));
    }
    fs::write(to, out).expect("the stamped pack");
}

fn questions(path: &str) {
    let pack = fs::read_to_string(path).expect("the pack");
    let cases = cases(&pack);
    let read = cases
        .iter()
        .filter(|case| read_question(&mut Terms::new(), case.question).is_ok())
        .count();
    println!("cases={} read={read}", cases.len());
}

fn agree(path: &str) {
    let pack = fs::read_to_string(path).expect("the pack");
    let mut cases = cases(&pack);
    for case in cases.iter_mut().step_by(2) {
        let kept = case.proof.trim_end().rfind('\n').map_or(0, |at| at + 1);
        case.proof = &case.proof[..kept];
    }
    let one = verdicts(&cases, 1);
    let accepted = one.iter().filter(|verdict| verdict.is_ok()).count();
    for threads in [2, 4, 8, 16] {
        assert!(
            verdicts(&cases, threads) == one,
            "{threads} threads answered differently from one"
        );
    }
    println!(
        "cases={} accepted={accepted} refused={}: the same answers on 1, 2, 4, 8 and 16 threads",
        cases.len(),
        cases.len() - accepted
    );
}

fn run(path: &str, threads: usize, repeats: usize) {
    let began = Instant::now();
    let pack = fs::read_to_string(path).expect("the pack");
    let cases = cases(&pack);
    let read_ms = began.elapsed().as_secs_f64() * 1000.0;
    let bytes = pack.len();
    let commands: usize = cases.iter().map(|case| case.proof.lines().count()).sum();
    let mut least = f64::MAX;
    let mut last = Vec::new();
    for _ in 0..repeats {
        let began = Instant::now();
        let answer = verdicts(&cases, threads);
        least = least.min(began.elapsed().as_secs_f64() * 1000.0);
        if !last.is_empty() {
            assert!(last == answer, "two runs of one pack answered differently");
        }
        last = answer;
    }
    let accepted = last.iter().filter(|verdict| verdict.is_ok()).count();
    for (case, verdict) in cases.iter().zip(&last) {
        if let Err(refusal) = verdict {
            println!(
                "refused {} at command {}: {:?}",
                case.name, refusal.command, refusal.why
            );
            if last.len() - accepted > 8 {
                break;
            }
        }
    }
    println!(
        "cases={} accepted={} bytes={bytes} commands={commands} threads={threads} read_ms={read_ms:.2} least_ms={least:.2} us_per_case={:.2} ns_per_command={:.1}",
        cases.len(),
        accepted,
        least * 1000.0 / cases.len().max(1) as f64,
        least * 1_000_000.0 / commands.max(1) as f64,
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["stamp", from, to] => stamp(from, to),
        ["questions", path] => questions(path),
        ["agree", path] => agree(path),
        ["run", path] => run(path, 1, 1),
        ["run", path, threads] => run(path, threads.parse().expect("threads"), 1),
        ["run", path, threads, repeats] => run(
            path,
            threads.parse().expect("threads"),
            repeats.parse().expect("repeats"),
        ),
        ["one", question, proof] => {
            let (question, proof) = (
                fs::read_to_string(question).expect("question"),
                fs::read_to_string(proof).expect("proof"),
            );
            match check(&question, &proof, &[]) {
                Ok(_) => println!("accepted"),
                Err(refusal) => {
                    println!("refused at command {}: {:?}", refusal.command, refusal.why);
                    std::process::exit(1);
                }
            }
        }
        ["sha", files @ ..] => {
            for file in files {
                println!(
                    "{}  {file}",
                    temper_ir::hash::sha256(&fs::read(file).expect("the file")).hex()
                );
            }
        }
        _ => {
            eprintln!("usage: checker-bar stamp <in> <out> | run <pack> [threads] [repeats] | one <question> <proof>");
            std::process::exit(2);
        }
    }
}
