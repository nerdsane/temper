//! Solvers, which only propose (S-VERIFY-03): piping a question to them, reading what they answer, and
//! translating a proof they wrote into the one proof language. Nothing here is trusted. A translated
//! proof counts for nothing until the small checker accepts it, so a fault in this file can cost a proof
//! and can't make one.
//!
//! cvc5 writes proofs. Z3 gives a second opinion on a question the checker accepted, and Ethos and Logos
//! are the checks' re-check of a proof as the solver wrote it (S-VERIFY-05). Their work is counted by the
//! solver's own deterministic resource count and never by a clock (S-VERIFY-04).

use std::collections::{BTreeMap, BTreeSet};

use temper_check::checker::Why;
use temper_check::checker::text::{Sexp, read_sexps, write_sexp};
use temper_io::telemetry;
use temper_io::{Finished, IoFailure, run_with_input, write_text};
use temper_ir::limits::{Count, DepthLeft, Limit, RECURSION, Z3_WORK};
use temper_step::terms::{Node, Quantifier, SortId, SortNode, TermError, TermId, Terms};

mod kept;

/// What a solver said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The question can't hold, with the proof it wrote, as it wrote it.
    Unsat { proof: String },
    /// The question can hold.
    Sat,
    /// It could not say, for a reason other than running out.
    Unknown,
    /// Its budget ran out.
    BudgetExhausted,
}

/// Why a solver gave no answer at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolverFailure {
    /// It could not be run.
    Io(IoFailure),
    /// It ran and printed nothing this reads as an answer.
    NoAnswer,
}

impl From<IoFailure> for SolverFailure {
    fn from(failure: IoFailure) -> Self {
        Self::Io(failure)
    }
}

/// Where the install checks' tools are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    pub cvc5: String,
    pub z3: String,
    pub ethos: String,
    pub logos: String,
    /// The calculus Ethos checks a solver's proof against, which ships with cvc5.
    pub calculus: String,
    /// A directory for the files Ethos and Logos read.
    pub scratch: String,
}

/// What a solver reads: the question's commands, with its logic and its one question.
pub fn solver_input(question: &str, asks: &str) -> String {
    let mut input = String::from("(set-logic ALL)\n");
    input.push_str(question);
    input.push_str("\n(check-sat)\n");
    input.push_str(asks);
    input
}

/// What Z3 reads: as `solver_input`, asked with its `smt` tactic alone. Its plain `check-sat` first runs a preamble
/// whose `ctx-simplify` may take up to 5,000,000 steps, each one counted in its rlimit; on a question with deep
/// branches it takes all of them and then answers as the `smt` tactic does (one app: 5.06M units against 83k,
/// with the same answer on every one of its questions).
pub fn z3_input(question: &str, asks: &str) -> String {
    let mut input = String::from("(set-logic ALL)\n");
    input.push_str(question);
    input.push_str("\n(check-sat-using smt)\n");
    input.push_str(asks);
    input
}

/// A term as the proof's text writes it.
fn sexp_text(sexp: &Sexp<'_>) -> Result<String, Why> {
    let mut out = String::new();
    write_sexp(sexp, &mut out, DepthLeft::of(RECURSION))?;
    Ok(out)
}

/// The first word of what a tool printed.
fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

/// Asks cvc5, and has it count its work in its own resource units.
pub fn ask_cvc5(tools: &Tools, question: &str, work: Limit<Count>) -> Result<Answer, SolverFailure> {
    ask_cvc5_counted(tools, question, work.value()).map(|(answer, _)| answer)
}

/// Asks cvc5, under at most this many of its resource units, and says how many it used (B-04).
pub fn ask_cvc5_counted(tools: &Tools, question: &str, most: Count) -> Result<(Answer, Count), SolverFailure> {
    ask_cvc5_told(tools, question, most, &[])
}

/// What cvc5 is told besides, for a question Verus wrote: not to split a quantifier over a datatype into one per
/// constructor or dynamically split datatype quantifiers, rewrites the table has no rule for.
pub const FOR_VERUS: &[&str] = &["--no-dt-var-exp-quant", "--quant-dsplit=none"];

/// Asks cvc5, told these besides, under at most this many of its resource units, and says how many it used.
pub fn ask_cvc5_told(
    tools: &Tools,
    question: &str,
    most: Count,
    besides: &[&str],
) -> Result<(Answer, Count), SolverFailure> {
    let mut args = vec![
        "--lang=smt2".to_string(),
        "--dump-proofs".to_string(),
        "--proof-format-mode=cpc".to_string(),
        // Every step's conclusion, which the translation needs to write a rule the checker's table doesn't keep in the
        // rules it does keep. The checker works out each step again whatever this says.
        "--proof-print-conclusion".to_string(),
        format!("--rlimit={}", most.0),
    ];
    args.extend(besides.iter().map(ToString::to_string));
    let input = solver_input(question, "(get-info :all-statistics)\n(get-info :reason-unknown)\n");
    let mut span = telemetry::begin("admission.cvc5");
    let finished = run_with_input(&tools.cvc5, &args, &input)?;
    let used = cvc5_units_used(&finished.output).ok_or(SolverFailure::NoAnswer)?;
    telemetry::count(&mut span, "temper.solver_units", used.0);
    drop(span);
    Ok((read_cvc5_answer(&finished)?, used))
}

/// What cvc5 says it spent: one count among the statistics it prints on a line of their own. A question can't
/// print after them, and a proof's lines come before them, so the last such line is the solver's.
fn cvc5_units_used(output: &str) -> Option<Count> {
    let statistics = output
        .lines()
        .rev()
        .find(|line| line.starts_with("(:all-statistics "))?;
    let read = read_sexps(statistics).ok()?;
    let [Sexp::List(report)] = read.as_slice() else {
        return None;
    };
    let [Sexp::Word(":all-statistics"), Sexp::List(statistics)] = report.as_slice() else {
        return None;
    };
    statistics.iter().find_map(|statistic| match statistic.list()? {
        [Sexp::Quoted("resource::resourceUnitsUsed"), Sexp::Word(units)] => units.parse().ok().map(Count),
        _ => None,
    })
}

/// What Z3 says it spent: the whole of the line it prints for `(get-info :rlimit)`.
fn z3_units_used(line: &str) -> Option<Count> {
    let read = read_sexps(line).ok()?;
    let [Sexp::List(report)] = read.as_slice() else {
        return None;
    };
    let [Sexp::Word(":rlimit"), Sexp::Word(units)] = report.as_slice() else {
        return None;
    };
    units.parse().ok().map(Count)
}

fn read_cvc5_answer(finished: &Finished) -> Result<Answer, SolverFailure> {
    let (answer, rest) = finished
        .output
        .trim_start()
        .split_once('\n')
        .ok_or(SolverFailure::NoAnswer)?;
    match answer.trim() {
        "sat" => Ok(Answer::Sat),
        "unknown" if rest.contains("resourceout") => Ok(Answer::BudgetExhausted),
        "unknown" => Ok(Answer::Unknown),
        "unsat" => {
            // The proof is one list of commands, and after it comes what the reason's question printed.
            let start = rest.find(PROOF_OPENS).ok_or(SolverFailure::NoAnswer)?;
            let body = rest.get(start..).ok_or(SolverFailure::NoAnswer)?;
            let end = body.rfind("\n)").ok_or(SolverFailure::NoAnswer)?;
            let proof = body.get(1..end).ok_or(SolverFailure::NoAnswer)?;
            Ok(Answer::Unsat {
                proof: proof.trim_start().to_string(),
            })
        }
        _ => Err(SolverFailure::NoAnswer),
    }
}

/// What cvc5 says its version is, which a verdict's basis names.
pub fn cvc5_version(tools: &Tools) -> Result<String, SolverFailure> {
    let span = telemetry::begin("admission.cvc5_version");
    let finished = run_with_input(&tools.cvc5, &["--version".to_string()], "")?;
    drop(span);
    let line = finished.output.lines().next().ok_or(SolverFailure::NoAnswer)?;
    Ok(line.to_string())
}

/// What Z3 makes of a question the checker accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondOpinion {
    /// It too finds the question can't hold.
    Agrees,
    /// It could not say, which is no objection.
    NoAnswer,
    /// It found a counterexample, and so the check fails.
    Counterexample,
}

/// Puts a question to Z3 (S-VERIFY-03), under its own resource count. Z3 prints `(error ...)` for what it
/// can't read and then answers on what it kept, so anything but its one answer means the question went
/// unasked: that is no opinion, and no run of the check, as in `judge_claims`.
pub fn second_opinion(tools: &Tools, question: &str) -> Result<SecondOpinion, SolverFailure> {
    second_opinion_counted(tools, question, Z3_WORK.value()).map(|(opinion, _)| opinion)
}

/// Puts a question to Z3, under at most this many of its resource units, and says how many it used (B-04).
pub fn second_opinion_counted(
    tools: &Tools,
    question: &str,
    most: Count,
) -> Result<(SecondOpinion, Count), SolverFailure> {
    let args = ["-in".to_string(), "-smt2".to_string()];
    let limit = format!("(set-option :rlimit {})\n", most.0);
    let input = limit + &z3_input(question, "(get-info :rlimit)\n");
    let span = telemetry::begin("admission.z3");
    let finished = run_with_input(&tools.z3, &args, &input)?;
    drop(span);
    let mut lines = finished.output.trim().lines();
    let (Some(answer), Some(report), None) = (lines.next(), lines.next(), lines.next()) else {
        return Err(SolverFailure::NoAnswer);
    };
    let used = z3_units_used(report).ok_or(SolverFailure::NoAnswer)?;
    let opinion = match answer.trim() {
        "unsat" => SecondOpinion::Agrees,
        "sat" => SecondOpinion::Counterexample,
        "unknown" => SecondOpinion::NoAnswer,
        _ => return Err(SolverFailure::NoAnswer),
    };
    Ok((opinion, used))
}

/// What Z3 answers of a question whose named assertions it is asked to name a core of where it has no model, and of
/// whose words it is asked the values where it has one: its answer, what it printed after the answer (the core or the
/// values), and the units it used.
pub fn z3_core_or_values_counted(
    tools: &Tools,
    question: &str,
    words: &[String],
    most: Count,
) -> Result<(String, String, Count), SolverFailure> {
    let args = ["-in".to_string(), "-smt2".to_string()];
    let options = format!(
        "(set-option :rlimit {})\n(set-option :produce-models true)\n(set-option :produce-unsat-cores true)\n",
        most.0
    );
    // Only one of the two asks has an answer; the other prints an error, which nothing reads.
    let asks = format!(
        "(get-unsat-core)\n(get-value ({}))\n(get-info :rlimit)\n",
        words.join(" ")
    );
    let input = options + &z3_input(question, &asks);
    let span = telemetry::begin("admission.z3_plan");
    let finished = run_with_input(&tools.z3, &args, &input)?;
    drop(span);
    let output = finished.output.trim();
    let Some((answer, after)) = output.split_once('\n') else {
        return Err(SolverFailure::NoAnswer);
    };
    let (printed, report) = after.trim().rsplit_once('\n').unwrap_or(("", after.trim()));
    let used = z3_units_used(report).ok_or(SolverFailure::NoAnswer)?;
    Ok((answer.trim().to_string(), printed.to_string(), used))
}

/// Whether Ethos accepts a proof as the solver wrote it. The scratch name keeps two runs' files apart.
pub fn ethos_accepts(tools: &Tools, solver_proof: &str, name: &str) -> Result<bool, SolverFailure> {
    let path = format!("{}/{name}.eo", tools.scratch);
    let text = format!("(include \"{}\")\n{solver_proof}\n", tools.calculus);
    write_text(&path, &text)?;
    let span = telemetry::begin("admission.ethos");
    let finished = run_with_input(&tools.ethos, &[path], "")?;
    drop(span);
    Ok(first_word(&finished.output) == "correct" && finished.code == Some(0))
}

/// Whether Logos accepts a proof as the solver wrote it.
pub fn logos_accepts(tools: &Tools, solver_proof: &str, name: &str) -> Result<bool, SolverFailure> {
    let path = format!("{}/{name}.cpc", tools.scratch);
    write_text(&path, solver_proof)?;
    let span = telemetry::begin("admission.logos");
    let finished = run_with_input(&tools.logos, &[path], "")?;
    drop(span);
    Ok(first_word(&finished.output) == "correct" && finished.code == Some(0))
}

// ---- asking Z3 about single steps ----

/// One implication Z3 is asked about: these premises, and so this conclusion.
pub struct StepClaim {
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/// What Z3 made of a batch of claims, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// It found the conclusion follows.
    pub follows: usize,
    /// It could not say, which is no objection.
    pub no_answer: usize,
}

/// Asks Z3 whether each conclusion follows from its premises, for any value of its free variables. This
/// trusts none of the code that built them, or nothing here would be worth asking. A claim with a model
/// of its premises and not its conclusion is a wrong step, and its index comes back in the `Err`.
pub fn judge_claims(
    tools: &Tools,
    declarations: &str,
    terms: &Terms,
    claims: &[StepClaim],
) -> Result<Result<Judged, usize>, SolverFailure> {
    let mut script = format!(
        "(set-option :rlimit {})\n(set-logic ALL)\n{declarations}\n",
        Z3_WORK.value().0
    );
    let mut free = BTreeSet::new();
    let mut written = String::new();
    let mut constants = BTreeSet::new();
    for claim in claims {
        written.push_str("(push)\n");
        for premise in &claim.premises {
            let text = term_text(terms, *premise, &mut constants).map_err(|_| SolverFailure::NoAnswer)?;
            written.push_str(&format!("(assert {text})\n"));
            free.extend(
                terms
                    .free_vars(*premise)
                    .map_err(|_| SolverFailure::NoAnswer)?
                    .iter()
                    .copied(),
            );
        }
        let text = term_text(terms, claim.conclusion, &mut constants).map_err(|_| SolverFailure::NoAnswer)?;
        written.push_str(&format!("(assert (not {text}))\n(check-sat)\n(pop)\n"));
        free.extend(
            terms
                .free_vars(claim.conclusion)
                .map_err(|_| SolverFailure::NoAnswer)?
                .iter()
                .copied(),
        );
    }
    for constant in free.iter().chain(&constants) {
        let sort = terms.sort_of(*constant).map_err(|_| SolverFailure::NoAnswer)?;
        let sort = sort_text(terms, sort, DepthLeft::of(RECURSION)).map_err(|_| SolverFailure::NoAnswer)?;
        script.push_str(&format!(
            "(declare-const {} {sort})\n",
            constant_name(terms, *constant)?
        ));
    }
    script.push_str(&written);
    let args = ["-in".to_string(), "-smt2".to_string()];
    let mut span = telemetry::begin("admission.z3_claims");
    telemetry::count(
        &mut span,
        "temper.claims",
        u64::try_from(claims.len()).unwrap_or(u64::MAX),
    );
    let finished = run_with_input(&tools.z3, &args, &script)?;
    drop(span);
    let mut judged = Judged::default();
    let mut answered = 0_usize;
    for line in finished.output.lines() {
        match line.trim() {
            "unsat" => judged.follows = judged.follows.saturating_add(1),
            "unknown" => judged.no_answer = judged.no_answer.saturating_add(1),
            "sat" => return Ok(Err(answered)),
            _ => return Err(SolverFailure::NoAnswer),
        }
        answered = answered.saturating_add(1);
    }
    if answered != claims.len() {
        return Err(SolverFailure::NoAnswer);
    }
    Ok(Ok(judged))
}

/// A variable's name for a solver: its id keeps two sorts of one name apart, and a prefix keeps it from
/// any name the question declared.
fn constant_name(terms: &Terms, term: TermId) -> Result<String, SolverFailure> {
    let name = if let Node::Var { name, .. } = terms.node(term).map_err(|_| SolverFailure::NoAnswer)? {
        terms.name_text(*name).unwrap_or_default()
    } else {
        "witness"
    };
    Ok(format!("v{term:?}_{name}").replace(['(', ')'], "_"))
}

fn sort_text(terms: &Terms, sort: SortId, depth: DepthLeft) -> Result<String, TermError> {
    Ok(match terms.sort_node(sort)? {
        SortNode::Bool => "Bool".to_string(),
        SortNode::Int => "Int".to_string(),
        SortNode::Declared(name) | SortNode::Datatype(name) => {
            terms.name_text(*name).ok_or(TermError::UnknownName)?.to_string()
        }
        SortNode::Array { index, element } => {
            let below = depth.deeper()?;
            let index = sort_text(terms, *index, below.child())?;
            let element = sort_text(terms, *element, below.child())?;
            format!("(Array {index} {element})")
        }
    })
}

/// A term as SMT-LIB text. A solver knows nothing of a purified term or a witness: a purified term is
/// the term it names, and a witness is a constant the caller must declare, as `constants` then holds.
fn term_text(terms: &Terms, term: TermId, constants: &mut BTreeSet<TermId>) -> Result<String, SolverFailure> {
    term_text_within(terms, term, constants, DepthLeft::of(RECURSION)).map_err(|_| SolverFailure::NoAnswer)
}

fn term_text_within(
    terms: &Terms,
    term: TermId,
    constants: &mut BTreeSet<TermId>,
    depth: DepthLeft,
) -> Result<String, SolverFailure> {
    let unreadable = |_: TermError| SolverFailure::NoAnswer;
    let below = depth.deeper().map_err(|_| SolverFailure::NoAnswer)?;
    let node = terms.node(term).map_err(unreadable)?;
    Ok(match node {
        Node::Bool(value) => value.to_string(),
        Node::Int(value) if *value < 0 => format!("(- {})", value.unsigned_abs()),
        Node::Int(value) => value.to_string(),
        Node::Var { .. } => constant_name(terms, term)?,
        Node::Op { op, args } => {
            let mut text = format!("({}", op.word());
            for arg in args {
                text.push(' ');
                text.push_str(&term_text_within(terms, *arg, constants, below.child())?);
            }
            text.push(')');
            text
        }
        Node::Call { symbol, args } => {
            let name = terms.name_text(*symbol).ok_or(SolverFailure::NoAnswer)?;
            if args.is_empty() {
                return Ok(name.to_string());
            }
            let mut text = format!("({name}");
            for arg in args {
                text.push(' ');
                text.push_str(&term_text_within(terms, *arg, constants, below.child())?);
            }
            text.push(')');
            text
        }
        Node::Is { constructor, of } => {
            let name = terms.name_text(*constructor).ok_or(SolverFailure::NoAnswer)?;
            let of = term_text_within(terms, *of, constants, below.child())?;
            format!("((_ is {name}) {of})")
        }
        Node::Quantified { quantifier, vars, body } => {
            let word = match quantifier {
                Quantifier::Forall => "forall",
                Quantifier::Exists => "exists",
            };
            let mut binder = String::new();
            for var in vars {
                let sort = terms.sort_of(*var).map_err(unreadable)?;
                let sort = sort_text(terms, sort, below.child()).map_err(unreadable)?;
                binder.push_str(&format!("({} {sort})", constant_name(terms, *var)?));
            }
            let body = term_text_within(terms, *body, constants, below.child())?;
            format!("({word} ({binder}) {body})")
        }
        Node::Purified { of } => term_text_within(terms, *of, constants, below.child())?,
        Node::Witness { .. } => {
            constants.insert(term);
            constant_name(terms, term)?
        }
    })
}

// ---- translating a solver's proof ----

/// The rules of cvc5's the translation writes out in rules the checker's table keeps, each after the row it follows
/// in the table's order: so the names a solver's proof may give are the table's rows with these among them.
const WRITTEN_OUT: [(&str, &[&str]); 4] = [
    ("chain_m_resolution", &["chain_resolution", "factoring"]),
    ("and_intro", &["not_or_elim", "not_and"]),
    ("cnf_and_neg", &["cnf_or_pos"]),
    ("aci_norm", &["absorb"]),
];

/// The names of the rules a solver's proof may give, which this translation writes in the table's rules: the table's
/// rows, in its order, with the rules written out among them.
pub fn solver_rule_names() -> Vec<&'static str> {
    let mut names = Vec::new();
    for row in &temper_check::checker::table::RULES {
        names.push(row.name);
        for (after, written) in WRITTEN_OUT {
            if after == row.name {
                names.extend_from_slice(written);
            }
        }
    }
    names
}

/// Translates a proof in cvc5's calculus into the one proof language, for the question this hash names.
/// Rules keep their names, so a rule the table lacks stays visible and the checker refuses it. Whatever
/// is written here, the checker decides what it is worth.
pub fn translate(solver_proof: &str, obligation: &str) -> Result<String, Why> {
    let commands = read_sexps(solver_proof)?;
    let mut translation = Translation {
        lists: BTreeMap::new(),
        vars: BTreeMap::new(),
        defined: BTreeMap::new(),
        real_names: BTreeSet::new(),
        held_back: BTreeMap::new(),
        read_back: BTreeSet::new(),
        said: BTreeMap::new(),
        supposed: Vec::new(),
        stating: None,
        numbered: kept::Numbered::default(),
        out: format!("(proves {obligation})\n"),
    };
    for command in &commands {
        translation.command(command)?;
    }
    // A step the language can't write and nothing here read back is a step this translation would lose.
    if translation
        .held_back
        .keys()
        .any(|name| !translation.read_back.contains(name))
    {
        return Err(Why::Unsupported);
    }
    Ok(without_unused_lets(&translation.out))
}

/// The proof without the `let`s that nothing after them reads, and with each read once written where it is read, when
/// no binder there could take a word of it for its own. Asked for every step's conclusion, the solver names each term
/// it prints twice, conclusions included, and the translation writes few of those conclusions.
fn without_unused_lets(text: &str) -> String {
    fn words(line: &str) -> Vec<&str> {
        line.split(|c: char| c.is_whitespace() || c == '(' || c == ')')
            .filter(|word| !word.is_empty())
            .collect()
    }
    let mut read: BTreeSet<&str> = BTreeSet::new();
    let mut kept = Vec::new();
    for line in text.lines().rev() {
        let said = words(line);
        if let ["let", name, body @ ..] = said.as_slice() {
            if !read.contains(name) {
                continue;
            }
            read.extend(body.iter().copied());
        } else {
            read.extend(said.iter().copied());
        }
        kept.push(line.to_string());
    }
    kept.reverse();
    // Where each word is read, a line once for each time, and which lines bind a variable.
    let mut places: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut lets: Vec<(usize, String)> = Vec::new();
    let mut binds: Vec<bool> = Vec::new();
    for (at, line) in kept.iter().enumerate() {
        let said = words(line);
        binds.push(said.iter().any(|word| *word == "forall" || *word == "exists"));
        let body = match said.as_slice() {
            ["let", name, body @ ..] => {
                lets.push((at, (*name).to_string()));
                body
            }
            all => all,
        };
        for word in body {
            places.entry((*word).to_string()).or_default().push(at);
        }
    }
    let mut gone: BTreeSet<usize> = BTreeSet::new();
    for (at, name) in lets.iter().rev() {
        let Some(&[used]) = places.get(name).map(Vec::as_slice) else {
            continue;
        };
        if binds.get(used).copied().unwrap_or(true) {
            continue;
        }
        let prefix = format!("(let {name} ");
        let Some(body) = kept
            .get(*at)
            .and_then(|line| line.strip_prefix(prefix.as_str()))
            .and_then(|rest| rest.strip_suffix(')'))
            .map(str::to_string)
        else {
            continue;
        };
        let Some(replaced) = kept.get(used).and_then(|line| with_word_replaced(line, name, &body)) else {
            continue;
        };
        if let Some(line) = kept.get_mut(used) {
            *line = replaced;
        }
        let bound = binds.get(*at).copied().unwrap_or(true);
        if let Some(flag) = binds.get_mut(used) {
            *flag = *flag || bound;
        }
        gone.insert(*at);
        for word in words(&body) {
            if let Some(read_at) = places.get_mut(word) {
                for place in read_at.iter_mut().filter(|place| **place == *at) {
                    *place = used;
                }
            }
        }
    }
    let mut out = String::new();
    for (at, line) in kept.iter().enumerate() {
        if !gone.contains(&at) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The line with its one reading of `word`, a whole word, written as `with`; nothing if it reads `word` other than once.
fn with_word_replaced(line: &str, word: &str, with: &str) -> Option<String> {
    let edge = |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || c == '(' || c == ')');
    let mut found = None;
    for (at, _) in line.match_indices(word) {
        let before = line.get(..at).and_then(|head| head.chars().next_back());
        let after = line
            .get(at.saturating_add(word.len())..)
            .and_then(|tail| tail.chars().next());
        if edge(before) && edge(after) {
            if found.is_some() {
                return None;
            }
            found = Some(at);
        }
    }
    let at = found?;
    let mut out = String::from(line.get(..at)?);
    out.push_str(with);
    out.push_str(line.get(at.saturating_add(word.len())..)?);
    Some(out)
}

struct Translation<'a> {
    /// What the proof named with `define` that is a list, which the language writes out where it is
    /// used.
    lists: BTreeMap<&'a str, Vec<Sexp<'a>>>,
    /// What the proof named with `define` that is a variable, which a quantifier's binder writes out.
    vars: BTreeMap<&'a str, (&'a str, Sexp<'a>)>,
    /// Everything the proof named with `define`.
    defined: BTreeMap<&'a str, Sexp<'a>>,
    /// What it named that says something of a real number, which the language can't write.
    real_names: BTreeSet<&'a str>,
    /// The steps that say something through a real number, which the language can't write: their rule, premises and
    /// arguments. A step over integers that rests on them gets written another way, or names what no step gave.
    held_back: BTreeMap<&'a str, HeldBack<'a>>,
    /// Those of them a step written another way read.
    read_back: BTreeSet<&'a str>,
    /// What each step, fact and supposition the proof named says, as the solver printed it, or as the translation
    /// worked it out of a step it wrote in other rules. That is what such a step is written from.
    said: BTreeMap<&'a str, Sexp<'a>>,
    /// What each scope open now supposed, and the supposition's name, the innermost last.
    supposed: Vec<(&'a str, Sexp<'a>)>,
    /// The step being written in other rules and the conclusion it states, which its last step states in its place.
    stating: Option<(&'a str, Sexp<'a>)>,
    /// The terms the proof wrote, numbered so that one term written two ways is known as one.
    numbered: kept::Numbered<'a>,
    out: String,
}

/// A step the translation has not written, since it says something of a real number.
struct HeldBack<'a> {
    rule: &'a str,
    premises: Vec<Sexp<'a>>,
    args: Vec<Sexp<'a>>,
}

impl<'a> HeldBack<'a> {
    fn nothing_but(rule: &'a str) -> Self {
        Self {
            rule,
            premises: Vec::new(),
            args: Vec::new(),
        }
    }
}

/// The greatest number both divide, which is positive unless both are 0.
fn common_divisor(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while let Some(rest) = a.checked_rem(b) {
        (a, b) = (b, rest);
    }
    i128::try_from(a).unwrap_or(0)
}

/// A fraction, over a positive number.
type Fraction = (i128, i128);

/// A fraction as cvc5 writes one, `-7/2`.
fn fraction(word: &str) -> Option<Fraction> {
    let (top, under) = word.split_once('/')?;
    let (top, under) = (top.parse::<i128>().ok()?, under.parse::<i128>().ok()?);
    (under > 0).then_some((top, under))
}

/// This fraction times this one, over a positive number.
fn times((a, b): Fraction, (c, d): Fraction) -> Option<Fraction> {
    Some((a.checked_mul(c)?, b.checked_mul(d)?))
}

/// What this fraction is upside down, over a positive number.
fn upside_down((top, under): Fraction) -> Option<Fraction> {
    match top {
        0 => None,
        ..0 => Some((under.checked_neg()?, top.checked_neg()?)),
        _ => Some((under, top)),
    }
}

/// The whole number this fraction times this one is, if it is one.
fn whole_product((a, b): Fraction, (c, d): Fraction) -> Option<i128> {
    let (top, under) = (a.checked_mul(c)?, b.checked_mul(d)?);
    (top.checked_rem(under)? == 0).then(|| top.checked_div(under)).flatten()
}

/// The parts of a step in the solver's text.
struct StepParts<'p, 'a> {
    /// What the step states, which the checker holds it to: what cvc5 prints when not asked for every conclusion, the
    /// `false` that ends a refutation.
    conclusion: Option<&'p Sexp<'a>>,
    /// What cvc5 printed it concludes, asked for every step's conclusion.
    printed: Option<&'p Sexp<'a>>,
    rule: &'a str,
    premises: &'p [Sexp<'a>],
    args: &'p [Sexp<'a>],
}

/// A step this translation writes in place of one premise of a solver's step: that step's name and the premise's
/// place among those kept, written as the solver writes a step inside another, its name, a dot, its own part. Its
/// name is written here and nowhere else.
struct MadeStep<'a> {
    within: &'a str,
    at: usize,
}

/// What stands between the step a made step is within and its own part.
const MADE_STEP_PART: char = '.';
/// What a proof's list of commands opens with.
const PROOF_OPENS: char = '(';

impl MadeStep<'_> {
    fn name(&self) -> String {
        let mut name = String::from(self.within);
        name.push(MADE_STEP_PART);
        name.push_str(&self.at.to_string());
        name
    }
}

/// Reads what follows a step's name.
fn step_parts<'p, 'a>(items: &'p [Sexp<'a>]) -> Result<StepParts<'p, 'a>, Why> {
    let mut parts = StepParts {
        conclusion: None,
        printed: None,
        rule: "",
        premises: &[],
        args: &[],
    };
    let mut rest = items;
    if let [first, others @ ..] = rest
        && first.word() != Some(":rule")
    {
        parts.printed = Some(first);
        if first.word() == Some("false") {
            parts.conclusion = Some(first);
        }
        rest = others;
    }
    loop {
        match rest {
            [] => return Ok(parts),
            [Sexp::Word(":rule"), Sexp::Word(rule), others @ ..] => {
                parts.rule = rule;
                rest = others;
            }
            [Sexp::Word(":premises"), Sexp::List(premises), others @ ..] => {
                parts.premises = premises;
                rest = others;
            }
            [Sexp::Word(":args"), Sexp::List(args), others @ ..] => {
                parts.args = args;
                rest = others;
            }
            _ => return Err(Why::Malformed),
        }
    }
}

impl<'a> Translation<'a> {
    fn line(&mut self, sexp: &Sexp<'a>) -> Result<(), Why> {
        write_sexp(sexp, &mut self.out, DepthLeft::of(RECURSION))?;
        self.out.push('\n');
        Ok(())
    }

    fn command(&mut self, command: &Sexp<'a>) -> Result<(), Why> {
        match command.list().ok_or(Why::Malformed)? {
            // The question declares its names, and nothing a proof says can add one.
            [
                Sexp::Word("declare-sort" | "declare-const" | "declare-fun" | "declare-datatypes"),
                ..,
            ] => Ok(()),
            [Sexp::Word("define"), Sexp::Word(name), Sexp::List(params), body] if params.is_empty() => {
                self.define(name, body)
            }
            [Sexp::Word(kind @ ("assume" | "assume-push")), Sexp::Word(name), fact] => {
                let word = if *kind == "assume" { "assume" } else { "suppose" };
                self.said.insert(name, fact.clone());
                if *kind == "assume-push" {
                    self.supposed.push((name, fact.clone()));
                    // A supposition of a real number, which cvc5 makes inside its sums of scaled literals, is held back with
                    // its scope: what rests on it is written over integers, or not at all.
                    if self.mentions_a_real_number(fact, DepthLeft::of(RECURSION))? {
                        self.held_back.insert(name, HeldBack::nothing_but("suppose"));
                        return Ok(());
                    }
                }
                let fact = self.term(fact, DepthLeft::of(RECURSION))?;
                self.line(&Sexp::List(vec![Sexp::Word(word), Sexp::Word(name), fact]))
            }
            [Sexp::Word("step"), Sexp::Word(name), rest @ ..] => {
                let parts = step_parts(rest)?;
                if let Some(printed) = parts.printed {
                    self.said.insert(name, printed.clone());
                }
                if self.tightened_through_a_real_number(name, &parts)?
                    || self.too_many_truths(name, &parts)?
                    || self.summed_over_integers(name, &parts)?
                {
                    return Ok(());
                }
                if self.rests_on_a_real_number(&parts)? {
                    self.held_back.insert(
                        name,
                        HeldBack {
                            rule: parts.rule,
                            premises: parts.premises.to_vec(),
                            args: parts.args.to_vec(),
                        },
                    );
                    return Ok(());
                }
                self.stating = parts
                    .conclusion
                    .map(|conclusion| {
                        self.term(conclusion, DepthLeft::of(RECURSION))
                            .map(|term| (*name, term))
                    })
                    .transpose()?;
                let written = self.written_in_kept_rules(name, &parts)?;
                self.stating = None;
                if written {
                    return Ok(());
                }
                let mut premises = Vec::new();
                premises.extend_from_slice(parts.premises);
                // The small checker requires `arith_trichotomy` premises in `=`, `<`, `>` denied order,
                // while cvc5 emits them in either order. Reorder here (untrusted; the checker still checks).
                if parts.rule == "arith_trichotomy"
                    && let [first, second] = premises.as_slice()
                    && let (Some(first_rank), Some(second_rank)) =
                        (self.trichotomy_rank(first), self.trichotomy_rank(second))
                    && first_rank > second_rank
                {
                    premises.swap(0, 1);
                }
                let mut args = Vec::new();
                for arg in parts.args {
                    args.push(self.argument(arg)?);
                }
                let mut line = vec![
                    Sexp::Word("step"),
                    Sexp::Word(name),
                    Sexp::Word(parts.rule),
                    Sexp::List(premises),
                    Sexp::List(args),
                ];
                if let Some(conclusion) = parts.conclusion {
                    line.push(self.term(conclusion, DepthLeft::of(RECURSION))?);
                }
                self.line(&Sexp::List(line))
            }
            [Sexp::Word("step-pop"), Sexp::Word(name), rest @ ..] => {
                let parts = step_parts(rest)?;
                let ("scope", [premise]) = (parts.rule, parts.premises) else {
                    return Err(Why::Unsupported);
                };
                // What a scope gives: what it supposed implies what its premise says.
                let supposed = self.supposed.pop();
                let concluded = premise.word().and_then(|premise| self.said.get(premise)).cloned();
                if let Some(printed) = parts.printed {
                    self.said.insert(name, printed.clone());
                } else if let (Some((_, supposed)), Some(concluded)) = (&supposed, concluded) {
                    self.said
                        .insert(name, Sexp::List(vec![Sexp::Word("=>"), supposed.clone(), concluded]));
                }
                // A scope that supposed a real number, or whose premise says one, is held back. One the translation opened
                // still closes, on its own supposition, and what rests on it is held back.
                let held = |word: Option<&'a str>| word.is_some_and(|word| self.held_back.contains_key(word));
                let opened = supposed.as_ref().map(|(supposition, _)| *supposition);
                if held(opened) || held(premise.word()) {
                    self.held_back.insert(
                        name,
                        HeldBack {
                            rule: "scope",
                            premises: vec![premise.clone()],
                            args: Vec::new(),
                        },
                    );
                    return match opened.filter(|supposition| !self.held_back.contains_key(supposition)) {
                        Some(supposition) => self.line(&Sexp::List(vec![
                            Sexp::Word("discharge"),
                            Sexp::Word(name),
                            Sexp::Word(supposition),
                        ])),
                        None => Ok(()),
                    };
                }
                self.line(&Sexp::List(vec![
                    Sexp::Word("discharge"),
                    Sexp::Word(name),
                    premise.clone(),
                ]))
            }
            _ => Err(Why::Unsupported),
        }
    }

    /// Whether this says what only a real number can: a fraction, `to_real`, `to_int`, or a name for one of them.
    fn mentions_a_real_number(&self, sexp: &Sexp<'a>, depth: DepthLeft) -> Result<bool, Why> {
        Ok(match sexp {
            Sexp::Word(word) => {
                matches!(*word, "to_real" | "to_int") || fraction(word).is_some() || self.real_names.contains(word)
            }
            Sexp::Quoted(_) => false,
            Sexp::List(items) => {
                let below = depth.deeper()?;
                let mut any = false;
                for item in items {
                    any = any || self.mentions_a_real_number(item, below.child())?;
                }
                any
            }
        })
    }

    /// cvc5's `distinct-card-conflict` over Booleans, `(= (distinct a b c ..) false)`, by what the table's rows can say:
    /// suppose they differ, and the first three take two values between them. Over anything else a row refuses it.
    fn too_many_truths(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        let ("distinct-card-conflict", [], [claim]) = (parts.rule, parts.premises, parts.args) else {
            return Ok(false);
        };
        let claim = self.written_out(claim);
        let Some([Sexp::Word("="), distinct, Sexp::Word("false")]) = claim.list() else {
            return Ok(false);
        };
        let written = self.written_out(distinct);
        let Some([Sexp::Word("distinct"), items @ ..]) = written.list() else {
            return Ok(false);
        };
        // Three at least: the rule says the first three take two values between them.
        let [_, _, _, ..] = items else {
            return Ok(false);
        };
        let items = items.iter().map(sexp_text).collect::<Result<Vec<String>, Why>>()?;
        let all = sexp_text(&written)?;
        // Every pair, as `distinct-elim` writes them, and where the three pairs of the first three stand among them.
        let mut pairs = Vec::new();
        for (at, one) in items.iter().enumerate() {
            for other in items.iter().skip(at.saturating_add(1)) {
                pairs.push(format!("(not (= {one} {other}))"));
            }
        }
        let [a, b, c, ..] = items.as_slice() else {
            return Ok(false);
        };
        let (ab, ac, bc) = (0, 1, items.len().saturating_sub(1));
        let pairs = pairs.join(" ");
        self.out.push_str(&format!(
            "(suppose {name}.differ {all})\n\
             (step {name}.as_pairs distinct-elim () ((= {all} (and {pairs}))))\n\
             (step {name}.pairs eq_resolve ({name}.differ {name}.as_pairs) ())\n\
             (step {name}.ab and_elim ({name}.pairs) ({ab}))\n\
             (step {name}.ac and_elim ({name}.pairs) ({ac}))\n\
             (step {name}.bc and_elim ({name}.pairs) ({bc}))\n\
             (step {name}.a_or_b not_equiv_elim1 ({name}.ab) () (or {a} {b}))\n\
             (step {name}.neither_ab not_equiv_elim2 ({name}.ab) () (or (not {a}) (not {b})))\n\
             (step {name}.a_or_c not_equiv_elim1 ({name}.ac) () (or {a} {c}))\n\
             (step {name}.neither_ac not_equiv_elim2 ({name}.ac) () (or (not {a}) (not {c})))\n\
             (step {name}.b_or_c not_equiv_elim1 ({name}.bc) () (or {b} {c}))\n\
             (step {name}.neither_bc not_equiv_elim2 ({name}.bc) () (or (not {b}) (not {c})))\n\
             (step {name}.b_or_not_c resolution ({name}.a_or_b {name}.neither_ac) (true {a}) (or {b} (not {c})))\n\
             (step {name}.twice resolution ({name}.b_or_not_c {name}.neither_bc) (true {b}) (or (not {c}) (not {c})))\n\
             (step {name}.not_c reordering ({name}.twice) ((not {c})) (not {c}))\n\
             (step {name}.has_a resolution ({name}.a_or_c {name}.not_c) (true {c}) {a})\n\
             (step {name}.has_b resolution ({name}.b_or_c {name}.not_c) (true {c}) {b})\n\
             (step {name}.not_b resolution ({name}.neither_ab {name}.has_a) (false {a}) (not {b}))\n\
             (step {name}.none contra ({name}.has_b {name}.not_b) () false)\n\
             (discharge {name}.closed {name}.none)\n\
             (step {name}.never process_scope ({name}.closed) (false))\n\
             (step {name} false_intro ({name}.never) ())\n"
        ));
        Ok(true)
    }

    /// `false` by `eq_resolve` from cvc5's `arith_sum_ub` of literals over integers that it cast to real numbers and
    /// scaled by fractions, and the step that evaluates the sum to `false`. Scaled instead by whole numbers, each fraction
    /// times the least common multiple of their denominators, the same literals sum to a refutation over integers, which
    /// this writes: each literal from the step over integers cvc5 cast it from, multiplied, summed, and the sum's two
    /// sides normalized to a constant whose comparison evaluates to `false`. That constant is the multiple times the one
    /// cvc5 evaluated. It says whether it wrote anything, and what it writes counts for nothing until the checker accepts it.
    fn summed_over_integers(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        let ("eq_resolve", Some(Sexp::Word("false")), [Sexp::Word(sum_name), Sexp::Word(false_name)]) =
            (parts.rule, parts.printed, parts.premises)
        else {
            return Ok(false);
        };
        let (Some(sum), true) = (self.held_back.get(sum_name), self.held_back.contains_key(false_name)) else {
            return Ok(false);
        };
        let Some(said) = self.said.get(sum_name) else {
            return Ok(false);
        };
        let said = self.expanded(said, DepthLeft::of(RECURSION))?;
        let ("arith_sum_ub", Some([Sexp::Word(relation @ ("<" | "<=")), _, _])) = (sum.rule, said.list()) else {
            return Ok(false);
        };
        // Each summand: its fraction, and the literal over integers, with the step that gave it.
        let mut summands = Vec::new();
        let mut multiple: i128 = 1;
        for premise in &sum.premises {
            let Some(premise) = premise.word() else {
                return Ok(false);
            };
            let Some(said) = self.said.get(premise) else {
                return Ok(false);
            };
            let Some((fraction, literal)) = self.scaled_literal(said)? else {
                return Ok(false);
            };
            let Some(source) = self.integer_source(premise, &literal)? else {
                return Ok(false);
            };
            let divisor = common_divisor(multiple, fraction.1);
            multiple = multiple
                .checked_div(divisor)
                .and_then(|m| m.checked_mul(fraction.1))
                .ok_or(Why::NumberTooLarge)?;
            summands.push((fraction, literal, source));
        }
        // What cvc5 evaluated the sum to: (relation p q), for fractions p and q.
        let Some((p, q)) = self.evaluated_comparison(false_name)? else {
            return Ok(false);
        };
        let Some(constant) = whole_product((multiple, 1), p)
            .zip(whole_product((multiple, 1), q))
            .and_then(|(p, q)| p.checked_sub(q))
        else {
            return Ok(false);
        };
        let mut written = String::new();
        let (mut sides, mut names) = ((Vec::new(), Vec::new()), Vec::new());
        for (at, ((top, under), literal, source)) in summands.into_iter().enumerate() {
            let Some([Sexp::Word(_), a, b]) = literal.list() else {
                return Ok(false);
            };
            let whole = multiple
                .checked_div(under)
                .and_then(|times| top.checked_mul(times))
                .ok_or(Why::NumberTooLarge)?;
            let (literal, a, b) = (
                sexp_text(&self.term(&literal, DepthLeft::of(RECURSION))?)?,
                sexp_text(&self.term(a, DepthLeft::of(RECURSION))?)?,
                sexp_text(&self.term(b, DepthLeft::of(RECURSION))?)?,
            );
            if whole == 1 {
                sides.0.push(a);
                sides.1.push(b);
                names.push(source.to_string());
                continue;
            }
            let (rule, sign) = if whole > 0 {
                ("arith_mult_pos", ">")
            } else {
                ("arith_mult_neg", "<")
            };
            let at = format!("{name}.{at}");
            written.push_str(&format!(
                "(step {at}.by {rule} () ({whole} {literal}))\n\
                 (step {at}.sign evaluate () (({sign} {whole} 0)))\n\
                 (step {at}.signed true_elim ({at}.sign) ())\n\
                 (step {at}.both and_intro ({at}.signed {source}) ())\n\
                 (step {at} modus_ponens ({at}.both {at}.by) ())\n"
            ));
            sides.0.push(format!("(* {whole} {a})"));
            sides.1.push(format!("(* {whole} {b})"));
            names.push(at);
        }
        let (left, right) = (sides.0.join(" "), sides.1.join(" "));
        let summed = format!("({relation} (+ {left}) (+ {right}))");
        let compared = format!("({relation} {constant} 0)");
        written.push_str(&format!(
            "(step {name}.sum arith_sum_ub ({}) ())\n\
             (step {name}.norm arith_poly_norm () ((= (* 1 (- (+ {left}) (+ {right}))) (* 1 (- {constant} 0)))))\n\
             (step {name}.moved arith_poly_norm_rel ({name}.norm) ((= {summed} {compared})))\n\
             (step {name}.never evaluate () ({compared}))\n\
             (step {name}.none trans ({name}.moved {name}.never) ())\n\
             (step {name} eq_resolve ({name}.sum {name}.none) () false)\n",
            names.join(" "),
        ));
        self.out.push_str(&written);
        let read = self.held_back_beneath(&[sum_name, false_name], true);
        self.read_back.extend(read);
        Ok(true)
    }

    /// What a summand of cvc5's sum says, `(r (* c (to_real a)) (* c (to_real b)))` or `(r (to_real a) (to_real b))`: its
    /// fraction `c`, or 1, and the literal over integers it scales, `(r a b)`, turned round where `c` is negative.
    fn scaled_literal(&self, said: &Sexp<'a>) -> Result<Option<(Fraction, Sexp<'a>)>, Why> {
        let said = self.expanded(said, DepthLeft::of(RECURSION))?;
        let Some([Sexp::Word(relation @ ("<" | "<=" | "=")), left, right]) = said.list() else {
            return Ok(None);
        };
        let (scale, left, right) = match (left.list(), right.list()) {
            (Some([Sexp::Word("*"), Sexp::Word(c), a]), Some([Sexp::Word("*"), Sexp::Word(same), b]))
                if c == same && c.contains('/') =>
            {
                let Some(scale) = fraction(c) else {
                    return Ok(None);
                };
                (scale, a, b)
            }
            _ => ((1, 1), left, right),
        };
        let relation = match (*relation, scale.0 < 0) {
            (relation, false) | (relation @ "=", true) => relation,
            ("<", true) => ">",
            (_, true) => ">=",
        };
        let (Some(a), Some(b)) = (self.as_integer(left), self.as_integer(right)) else {
            return Ok(None);
        };
        Ok((scale.0 != 0).then(|| (scale, Sexp::List(vec![Sexp::Word(relation), a, b]))))
    }

    /// A term cast to a real number, as the integer term it was: without `to_real`, and with each whole fraction `n/1` as `n`.
    fn as_integer(&self, term: &Sexp<'a>) -> Option<Sexp<'a>> {
        match term {
            // A name may hold a `/`, as Verus's do: only a fraction is read as one.
            Sexp::Word(word) => match fraction(word) {
                Some((_, 1)) => word.split_once('/').map(|(whole, _)| Sexp::Word(whole)),
                Some(_) => None,
                None => (!matches!(*word, "to_real" | "to_int")).then(|| term.clone()),
            },
            Sexp::Quoted(_) => Some(term.clone()),
            Sexp::List(items) => match items.as_slice() {
                [Sexp::Word("to_real"), cast] => self.as_integer(cast),
                _ => items
                    .iter()
                    .map(|item| self.as_integer(item))
                    .collect::<Option<Vec<_>>>()
                    .map(Sexp::List),
            },
        }
    }

    /// The step over integers that says this literal, among those cvc5 cast to give this summand: the first not held back
    /// that says it, reached through held-back steps but never into a scope, whose steps are out of sight once it closes.
    fn integer_source(&self, from: &'a str, literal: &Sexp<'a>) -> Result<Option<&'a str>, Why> {
        let mut next = vec![from];
        let mut seen = BTreeSet::new();
        while let Some(at) = next.pop() {
            if !seen.insert(at) {
                continue;
            }
            match self.held_back.get(at) {
                None => {
                    if let Some(said) = self.said.get(at)
                        && self.expanded(said, DepthLeft::of(RECURSION))? == *literal
                    {
                        return Ok(Some(at));
                    }
                }
                Some(step) if step.rule != "scope" => {
                    next.extend(step.premises.iter().rev().filter_map(Sexp::word));
                }
                Some(_) => {}
            }
        }
        Ok(None)
    }

    /// The held-back steps these rest on, these among them, through scopes too if asked.
    fn held_back_beneath(&self, from: &[&'a str], into_scopes: bool) -> BTreeSet<&'a str> {
        let mut next = from.to_vec();
        let mut found = BTreeSet::new();
        while let Some(at) = next.pop() {
            let Some(step) = self.held_back.get(at) else {
                continue;
            };
            if found.insert(at) && (into_scopes || step.rule != "scope") {
                next.extend(step.premises.iter().filter_map(Sexp::word));
            }
        }
        found
    }

    /// The two fractions cvc5 normalized its sum's sides to, as it compared them among the steps that make the sum `false`,
    /// directly or, for `<`, as `>=` evaluated to `true`. The comparison this writes of them is its own, and evaluated again.
    fn evaluated_comparison(&self, false_name: &'a str) -> Result<Option<(Fraction, Fraction)>, Why> {
        for at in self.held_back_beneath(&[false_name], false) {
            let Some(HeldBack {
                rule: "evaluate", args, ..
            }) = self.held_back.get(at)
            else {
                continue;
            };
            let [compared] = args.as_slice() else {
                continue;
            };
            let compared = self.expanded(compared, DepthLeft::of(RECURSION))?;
            if let Some([Sexp::Word("<" | "<=" | ">=" | ">"), Sexp::Word(p), Sexp::Word(q)]) = compared.list()
                && let (Some(p), Some(q)) = (fraction(p), fraction(q))
            {
                return Ok(Some((p, q)));
            }
        }
        Ok(None)
    }

    /// This, with every name the proof defined written out, all the way down.
    fn expanded(&self, sexp: &Sexp<'a>, depth: DepthLeft) -> Result<Sexp<'a>, Why> {
        let below = depth.deeper()?;
        match sexp {
            Sexp::Word(name) => match self.defined.get(name) {
                Some(body) => self.expanded(body, below.child()),
                None => Ok(sexp.clone()),
            },
            Sexp::Quoted(_) => Ok(sexp.clone()),
            Sexp::List(items) => items
                .iter()
                .map(|item| self.expanded(item, below.child()))
                .collect::<Result<Vec<_>, Why>>()
                .map(Sexp::List),
        }
    }

    /// Whether this step says something of a real number, or takes a premise that did.
    fn rests_on_a_real_number(&self, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        for said in parts.conclusion.into_iter().chain(parts.args) {
            if self.mentions_a_real_number(said, DepthLeft::of(RECURSION))? {
                return Ok(true);
            }
        }
        Ok(parts
            .premises
            .iter()
            .any(|premise| premise.word().is_some_and(|word| self.held_back.contains_key(word))))
    }

    /// Writes `(= (>= p k) (>= x n))` over integers, where cvc5 went through `(>= (to_real x) q)`: a `trans` of its
    /// `arith_poly_norm_rel`, from `(= (* a (to_real (- p k))) (* b (- (to_real x) q)))`, and its
    /// `arith-int-geq-tighten` of `x`, `q` and `n`, from what it evaluated of `(to_int q)`. `p - k` is then `c * x - m`,
    /// for `c = b / a` and `m = c * q`, which `arith_poly_norm` can say of integers and `int_geq_scaled` can tighten.
    /// It says whether it wrote anything. It writes only from those steps, each read as the solver has to have said it,
    /// so a proof with one of them edited isn't written this way, and is refused. And what it writes counts for
    /// nothing until the checker accepts it, as with all of this file.
    fn tightened_through_a_real_number(&mut self, name: &'a str, parts: &StepParts<'_, 'a>) -> Result<bool, Why> {
        if parts.rule != "trans" {
            return Ok(false);
        }
        let mut written = String::new();
        let mut read_here = Vec::new();
        let mut premises: Vec<String> = Vec::new();
        let mut rest = parts.premises;
        while let [Sexp::Word(first), others @ ..] = rest {
            if !self.held_back.contains_key(first) {
                premises.push(first.to_string());
                rest = others;
                continue;
            }
            let made = MadeStep {
                within: name,
                at: premises.len(),
            }
            .name();
            let rest_after = match others {
                [Sexp::Word(second), after @ ..] if self.is_tightening(second) => {
                    if !self.tightening(&made, first, second, &mut written, &mut read_here)? {
                        return Ok(false);
                    }
                    after
                }
                [Sexp::Word(second), after @ ..] if self.is_conflict(second) => {
                    if !self.conflict(&made, None, first, second, &mut written, &mut read_here)? {
                        return Ok(false);
                    }
                    after
                }
                [Sexp::Word(second), Sexp::Word(third), after @ ..] if self.is_conflict(third) => {
                    if !self.conflict(&made, Some(first), second, third, &mut written, &mut read_here)? {
                        return Ok(false);
                    }
                    after
                }
                _ => return Ok(false),
            };
            premises.push(made);
            rest = rest_after;
        }
        if read_here.is_empty() || !rest.is_empty() {
            return Ok(false);
        }
        self.out.push_str(&written);
        self.out
            .push_str(&format!("(step {name} trans ({}) ())\n", premises.join(" ")));
        self.read_back.extend(read_here);
        Ok(true)
    }

    fn is_tightening(&self, name: &str) -> bool {
        self.held_back
            .get(name)
            .is_some_and(|step| step.rule == "arith-int-geq-tighten")
    }

    fn is_conflict(&self, name: &str) -> bool {
        self.held_back
            .get(name)
            .is_some_and(|step| step.rule == "arith-int-eq-conflict")
    }

    /// `(= (= l r) false)` over integers, where cvc5 went through `(= (to_real x) q)`, for a `q` no integer is: its
    /// `arith_poly_norm_rel` from `(= (* a (- A B)) (* b (- (to_real x) q)))` that `(= A B)` is that, its
    /// `arith-int-eq-conflict` of `x` and `q`, and before them, where `A` and `B` aren't `l` and `r` cast, one from
    /// `(= (* d (to_real (- l r))) (* e (- A B)))`. `l - r` is then `c * x - m`, for `c = (e * b) / (d * a)` and
    /// `m = c * q`, and `int_eq_scaled` says no integer's multiple by `c` is `m`. It is held to what each step said, as
    /// `tightening` is.
    fn conflict(
        &self,
        name: &str,
        cast_name: Option<&'a str>,
        norm_name: &'a str,
        conflict_name: &'a str,
        written: &mut String,
        read_here: &mut Vec<&'a str>,
    ) -> Result<bool, Why> {
        let (Some(norm), Some(conflict)) = (self.held_back.get(norm_name), self.held_back.get(conflict_name)) else {
            return Ok(false);
        };
        let ("arith_poly_norm_rel", [Sexp::Word(scaling_name)], [related]) =
            (norm.rule, norm.premises.as_slice(), norm.args.as_slice())
        else {
            return Ok(false);
        };
        let ([Sexp::Word(not_whole_name)], [x, Sexp::Word(q_text)]) =
            (conflict.premises.as_slice(), conflict.args.as_slice())
        else {
            return Ok(false);
        };
        // (= (= A B) (= (to_real x) q))
        let related = self.written_out(related);
        let Some([Sexp::Word("="), said, cast]) = related.list() else {
            return Ok(false);
        };
        let cast = self.written_out(cast);
        let Some([Sexp::Word("="), real_x, Sexp::Word(same_q)]) = cast.list() else {
            return Ok(false);
        };
        let real_x_written = self.written_out(real_x);
        let Some([Sexp::Word("to_real"), same_x]) = real_x_written.list() else {
            return Ok(false);
        };
        // (= (* a (- A B)) (* b (- (to_real x) q)))
        let Some((a, difference, b, last)) = self.scaled_pair(scaling_name) else {
            return Ok(false);
        };
        let last = self.written_out(&last);
        let Some([Sexp::Word("-"), minuend, subtrahend]) = last.list() else {
            return Ok(false);
        };
        if same_x != x || same_q != q_text || minuend != real_x || subtrahend != &Sexp::Word(same_q) {
            return Ok(false);
        }
        let said_written = self.written_out(said);
        let Some([Sexp::Word("="), big_a, big_b]) = said_written.list() else {
            return Ok(false);
        };
        let difference = self.written_out(&difference);
        let mut read = vec![norm_name, conflict_name, *scaling_name, *not_whole_name];
        // What the two sides are: l and r themselves, where this difference is cast whole, or as the step before says.
        let (l, r, d, e) = if let Some(cast_name) = cast_name {
            let Some(first) = self.held_back.get(cast_name) else {
                return Ok(false);
            };
            let ("arith_poly_norm_rel", [Sexp::Word(first_scaling)], [first_related]) =
                (first.rule, first.premises.as_slice(), first.args.as_slice())
            else {
                return Ok(false);
            };
            let first_related = self.written_out(first_related);
            let Some([Sexp::Word("="), first_said, same_said]) = first_related.list() else {
                return Ok(false);
            };
            let first_said = self.written_out(first_said);
            let Some([Sexp::Word("="), l, r]) = first_said.list() else {
                return Ok(false);
            };
            let Some((d, cast_difference, e, same_difference)) = self.scaled_pair(first_scaling) else {
                return Ok(false);
            };
            let cast_difference = self.written_out(&cast_difference);
            let Some([Sexp::Word("to_real"), inner]) = cast_difference.list() else {
                return Ok(false);
            };
            let inner = self.written_out(inner);
            let Some([Sexp::Word("-"), same_l, same_r]) = inner.list() else {
                return Ok(false);
            };
            if same_said != said || self.written_out(&same_difference) != difference || same_l != l || same_r != r {
                return Ok(false);
            }
            let Some([Sexp::Word("-"), minuend, subtrahend]) = difference.list() else {
                return Ok(false);
            };
            if minuend != big_a || subtrahend != big_b {
                return Ok(false);
            }
            read.extend([cast_name, *first_scaling]);
            (l.clone(), r.clone(), d, e)
        } else {
            let Some([Sexp::Word("to_real"), inner]) = difference.list() else {
                return Ok(false);
            };
            let inner = self.written_out(inner);
            let Some([Sexp::Word("-"), same_l, same_r]) = inner.list() else {
                return Ok(false);
            };
            if same_l != big_a || same_r != big_b {
                return Ok(false);
            }
            (big_a.clone(), big_b.clone(), (1, 1), (1, 1))
        };
        // (= (to_real t) q), for t that is (to_int q), evaluated.
        let Some(not_whole) = self.held_back.get(not_whole_name) else {
            return Ok(false);
        };
        let ("evaluate", [], [as_whole]) = (not_whole.rule, not_whole.premises.as_slice(), not_whole.args.as_slice())
        else {
            return Ok(false);
        };
        let as_whole = self.written_out(as_whole);
        let Some([Sexp::Word("="), whole, Sexp::Word(third_q)]) = as_whole.list() else {
            return Ok(false);
        };
        let whole = self.written_out(whole);
        let Some([Sexp::Word("to_real"), rounded]) = whole.list() else {
            return Ok(false);
        };
        let rounded = self.written_out(rounded);
        if third_q != q_text || rounded.list() != Some([Sexp::Word("to_int"), Sexp::Word(q_text)].as_slice()) {
            return Ok(false);
        }
        // The numbers. c may come out negative, and then both sides of what it scales turn round.
        let Some(q) = fraction(q_text) else {
            return Ok(false);
        };
        let (Some(under), Some(over)) = (times(d, a), times(e, b)) else {
            return Ok(false);
        };
        let Some(inverse) = upside_down(under) else {
            return Ok(false);
        };
        let Some(c) = whole_product(over, inverse) else {
            return Ok(false);
        };
        let Some(m) = whole_product((c, 1), q) else {
            return Ok(false);
        };
        let (positive, whole_m, turn) = if c < 0 {
            (
                c.checked_neg().ok_or(Why::NumberTooLarge)?,
                m.checked_neg().ok_or(Why::NumberTooLarge)?,
                -1,
            )
        } else {
            (c, m, 1)
        };
        if positive == 0 {
            return Ok(false);
        }
        let Some(below) = whole_m.checked_div_euclid(positive) else {
            return Ok(false);
        };
        let (l, r, x) = (sexp_text(&l)?, sexp_text(&r)?, sexp_text(x)?);
        let scaled = format!("(= (* {positive} {x}) {whole_m})");
        written.push_str(&format!(
            "(step {name}.scaled arith_poly_norm () ((= (* 1 (- {l} {r})) (* {turn} (- (* {positive} {x}) {whole_m})))))\n\
             (step {name}.moved arith_poly_norm_rel ({name}.scaled) ((= (= {l} {r}) {scaled})))\n\
             (step {name}.none int_eq_scaled () ((= {scaled} false) {below}))\n\
             (step {name} trans ({name}.moved {name}.none) ())\n"
        ));
        read_here.extend(read);
        Ok(true)
    }

    /// `(= (* a one) (* b other))`, as the `arith_poly_norm` of this name says it, with the fractions read.
    fn scaled_pair(&self, name: &str) -> Option<(Fraction, Sexp<'a>, Fraction, Sexp<'a>)> {
        let step = self.held_back.get(name)?;
        let ("arith_poly_norm", [], [scales]) = (step.rule, step.premises.as_slice(), step.args.as_slice()) else {
            return None;
        };
        let scales = self.written_out(scales);
        let [Sexp::Word("="), one, other] = scales.list()? else {
            return None;
        };
        let (one, other) = (self.written_out(one), self.written_out(other));
        let ([Sexp::Word("*"), Sexp::Word(a), first], [Sexp::Word("*"), Sexp::Word(b), second]) =
            (one.list()?, other.list()?)
        else {
            return None;
        };
        Some((fraction(a)?, first.clone(), fraction(b)?, second.clone()))
    }

    /// One of those `arith_poly_norm_rel` and `arith-int-geq-tighten` pairs, as steps over integers ending in `name`.
    fn tightening(
        &self,
        name: &str,
        norm_name: &'a str,
        tighten_name: &'a str,
        written: &mut String,
        read_here: &mut Vec<&'a str>,
    ) -> Result<bool, Why> {
        let (Some(norm), Some(tighten)) = (self.held_back.get(norm_name), self.held_back.get(tighten_name)) else {
            return Ok(false);
        };
        let ("arith_poly_norm_rel", [Sexp::Word(scaling_name)], [related]) =
            (norm.rule, norm.premises.as_slice(), norm.args.as_slice())
        else {
            return Ok(false);
        };
        let ("arith-int-geq-tighten", [Sexp::Word(not_whole_name), Sexp::Word(next_name)], [x, Sexp::Word(q_text), n]) =
            (tighten.rule, tighten.premises.as_slice(), tighten.args.as_slice())
        else {
            return Ok(false);
        };
        // (= (>= p k) (>= (to_real x) q))
        let related = self.written_out(related);
        let Some([Sexp::Word("="), left, right]) = related.list() else {
            return Ok(false);
        };
        let (left, right) = (self.written_out(left), self.written_out(right));
        let (Some([Sexp::Word(">="), p, k]), Some([Sexp::Word(">="), real_x, Sexp::Word(same_q)])) =
            (left.list(), right.list())
        else {
            return Ok(false);
        };
        let real_x_written = self.written_out(real_x);
        let Some([Sexp::Word("to_real"), same_x]) = real_x_written.list() else {
            return Ok(false);
        };
        // (= (* a (to_real (- p k))) (* b (- (to_real x) q)))
        let Some(scaling) = self.held_back.get(scaling_name) else {
            return Ok(false);
        };
        let ("arith_poly_norm", [], [scales]) = (scaling.rule, scaling.premises.as_slice(), scaling.args.as_slice())
        else {
            return Ok(false);
        };
        let scales = self.written_out(scales);
        let Some([Sexp::Word("="), one, other]) = scales.list() else {
            return Ok(false);
        };
        let (one, other) = (self.written_out(one), self.written_out(other));
        let (Some([Sexp::Word("*"), Sexp::Word(a), as_real]), Some([Sexp::Word("*"), Sexp::Word(b), difference])) =
            (one.list(), other.list())
        else {
            return Ok(false);
        };
        let as_real = self.written_out(as_real);
        let difference = self.written_out(difference);
        let (Some([Sexp::Word("to_real"), inner]), Some([Sexp::Word("-"), minuend, subtrahend])) =
            (as_real.list(), difference.list())
        else {
            return Ok(false);
        };
        let inner = self.written_out(inner);
        let Some([Sexp::Word("-"), same_p, same_k]) = inner.list() else {
            return Ok(false);
        };
        if same_x != x
            || same_q != q_text
            || same_p != p
            || same_k != k
            || minuend != real_x
            || subtrahend != &Sexp::Word(same_q)
        {
            return Ok(false);
        }
        // (= (to_real t) q), for t that is (to_int q), and (= n (+ t 1)) by evaluating it and turning it round.
        let (Some(not_whole), Some(next)) = (self.held_back.get(not_whole_name), self.held_back.get(next_name)) else {
            return Ok(false);
        };
        let ("evaluate", [], [as_whole]) = (not_whole.rule, not_whole.premises.as_slice(), not_whole.args.as_slice())
        else {
            return Ok(false);
        };
        let ("symm", [Sexp::Word(added_name)], []) = (next.rule, next.premises.as_slice(), next.args.as_slice()) else {
            return Ok(false);
        };
        let Some(added) = self.held_back.get(added_name) else {
            return Ok(false);
        };
        let ("evaluate", [], [sum]) = (added.rule, added.premises.as_slice(), added.args.as_slice()) else {
            return Ok(false);
        };
        let as_whole = self.written_out(as_whole);
        let Some([Sexp::Word("="), whole, Sexp::Word(third_q)]) = as_whole.list() else {
            return Ok(false);
        };
        let whole = self.written_out(whole);
        let sum = self.written_out(sum);
        let (Some([Sexp::Word("to_real"), rounded]), Some([Sexp::Word("+"), same_rounded, Sexp::Word("1")])) =
            (whole.list(), sum.list())
        else {
            return Ok(false);
        };
        let rounded_written = self.written_out(rounded);
        if same_rounded != rounded
            || third_q != q_text
            || rounded_written.list() != Some([Sexp::Word("to_int"), Sexp::Word(q_text)].as_slice())
        {
            return Ok(false);
        }
        // The numbers: q is no whole number, n is the next past it, and c and m are whole.
        let (Some(a), Some(b), Some(q), Some(Ok(n_is))) = (
            fraction(a),
            fraction(b),
            fraction(q_text),
            n.word().map(str::parse::<i128>),
        ) else {
            return Ok(false);
        };
        if q.0.checked_rem_euclid(q.1) == Some(0)
            || q.0.checked_div_euclid(q.1).and_then(|f| f.checked_add(1)) != Some(n_is)
        {
            return Ok(false);
        }
        // c = b / a, and m = c * q.
        let Some(inverse) = upside_down(a) else {
            return Ok(false);
        };
        let Some(c) = whole_product(b, inverse) else {
            return Ok(false);
        };
        let Some(m) = whole_product((c, 1), q) else {
            return Ok(false);
        };
        let (p, k, x, n) = (sexp_text(p)?, sexp_text(k)?, sexp_text(x)?, sexp_text(n)?);
        let scaled = format!("(>= (* {c} {x}) {m})");
        written.push_str(&format!(
            "(step {name}.scaled arith_poly_norm () ((= (* 1 (- {p} {k})) (* 1 (- (* {c} {x}) {m})))))\n\
             (step {name}.moved arith_poly_norm_rel ({name}.scaled) ((= (>= {p} {k}) {scaled})))\n\
             (step {name}.tight int_geq_scaled () ((= {scaled} (>= {x} {n}))))\n\
             (step {name} trans ({name}.moved {name}.tight) ())\n"
        ));
        read_here.extend([
            norm_name,
            tighten_name,
            scaling_name,
            not_whole_name,
            next_name,
            added_name,
        ]);
        Ok(true)
    }

    /// What this is, one name in, if it is a name the proof defined.
    fn written_out(&self, sexp: &Sexp<'a>) -> Sexp<'a> {
        sexp.word()
            .and_then(|name| self.defined.get(name))
            .unwrap_or(sexp)
            .clone()
    }

    /// Which relation (`=` → 0, `<` → 1, `>` → 2) a premise denies, for ordering `arith_trichotomy`.
    fn trichotomy_rank(&self, premise: &Sexp<'a>) -> Option<u8> {
        let mut current = self.said.get(premise.word()?)?.clone();
        for _ in 0..32 {
            let next = self.written_out(&current);
            if next == current {
                break;
            }
            current = next;
        }
        match current.list()? {
            [Sexp::Word(">="), _, _] => Some(1),
            [Sexp::Word("<="), _, _] => Some(2),
            [Sexp::Word("not"), inner] => {
                let mut under = inner.clone();
                for _ in 0..32 {
                    let next = self.written_out(&under);
                    if next == under {
                        break;
                    }
                    under = next;
                }
                match under.list()? {
                    [Sexp::Word("="), _, _] => Some(0),
                    [Sexp::Word("<"), _, _] => Some(1),
                    [Sexp::Word(">"), _, _] => Some(2),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn define(&mut self, name: &'a str, body: &Sexp<'a>) -> Result<(), Why> {
        self.defined.insert(name, body.clone());
        if self.mentions_a_real_number(body, DepthLeft::of(RECURSION))? {
            self.real_names.insert(name);
            return Ok(());
        }
        if let Some([Sexp::Word("@list"), items @ ..]) = body.list() {
            self.lists.insert(name, items.to_vec());
            return Ok(());
        }
        if let Some([Sexp::Word("@var"), Sexp::Quoted(var), sort]) = body.list() {
            self.vars.insert(name, (var, sort.clone()));
        }
        let body = self.term(body, DepthLeft::of(RECURSION))?;
        self.line(&Sexp::List(vec![Sexp::Word("let"), Sexp::Word(name), body]))
    }

    /// A step's argument: a list the proof named or wrote, or a term.
    fn argument(&self, arg: &Sexp<'a>) -> Result<Sexp<'a>, Why> {
        if let Sexp::Word(name) = arg
            && let Some(items) = self.lists.get(name)
        {
            return self.list_argument(items);
        }
        if let Some([Sexp::Word("@list"), items @ ..]) = arg.list() {
            return self.list_argument(items);
        }
        self.term(arg, DepthLeft::of(RECURSION))
    }

    fn list_argument(&self, items: &[Sexp<'a>]) -> Result<Sexp<'a>, Why> {
        let mut list = vec![Sexp::Word("list")];
        for item in items {
            list.push(self.term(item, DepthLeft::of(RECURSION))?);
        }
        Ok(Sexp::List(list))
    }

    fn term(&self, sexp: &Sexp<'a>, depth: DepthLeft) -> Result<Sexp<'a>, Why> {
        let Sexp::List(items) = sexp else {
            return Ok(sexp.clone());
        };
        let below = depth.deeper()?;
        match items.as_slice() {
            [Sexp::Word("@var"), Sexp::Quoted(name), sort] => {
                Ok(Sexp::List(vec![Sexp::Word("var"), Sexp::Word(name), sort.clone()]))
            }
            [Sexp::Word("@purify"), of] => Ok(Sexp::List(vec![Sexp::Word("purify"), self.term(of, below.child())?])),
            [Sexp::Word("@quantifiers_skolemize"), of, index] => Ok(Sexp::List(vec![
                Sexp::Word("witness"),
                self.term(of, below.child())?,
                index.clone(),
            ])),
            [Sexp::Word(quantifier @ ("forall" | "exists")), binder, body] => Ok(Sexp::List(vec![
                Sexp::Word(quantifier),
                self.binder(binder)?,
                self.term(body, below.child())?,
            ])),
            _ => {
                let mut translated = Vec::new();
                for item in items {
                    translated.push(self.term(item, below.child())?);
                }
                Ok(Sexp::List(translated))
            }
        }
    }

    /// A quantifier's variables, written `((x Sort) ..)`. The solver writes them as a list it may have
    /// named, of variables it may have named.
    fn binder(&self, binder: &Sexp<'a>) -> Result<Sexp<'a>, Why> {
        let items = if let Sexp::Word(name) = binder {
            self.lists.get(name).ok_or(Why::Unsupported)?.as_slice()
        } else {
            match binder.list() {
                Some([Sexp::Word("@list"), items @ ..]) => items,
                _ => return Err(Why::Unsupported),
            }
        };
        let mut bound = Vec::new();
        for item in items {
            let (name, sort) = match (item, item.list()) {
                (_, Some([Sexp::Word("@var"), Sexp::Quoted(name), sort])) => (*name, sort.clone()),
                (Sexp::Word(named), _) => {
                    let (name, sort) = self.vars.get(named).ok_or(Why::Unsupported)?;
                    (*name, sort.clone())
                }
                _ => return Err(Why::Unsupported),
            };
            bound.push(Sexp::List(vec![Sexp::Word(name), sort]));
        }
        Ok(Sexp::List(bound))
    }
}
