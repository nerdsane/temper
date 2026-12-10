//! An agent's Lean proof of a question cvc5's proofs and the small checker don't reach, such as one that needs
//! reasoning about products of unknowns, checked without trusting the agent's file.
//!
//! Elaborating a Lean file runs its code, with the checking process's file and network access, and can forge a proof
//! of `False` that `#print axioms` reports clean (`set_option debug.skipKernelTC`). So the agent gives only a tactic
//! script, and:
//!
//! 1. Temper writes the theorem, `temper_obligation`, from the question itself ([`statement`]): every interpretation
//!    of the question's symbols makes some fact false. The agent's text goes after `by`, and words that leave a tactic
//!    script or reach Lean's meta level are refused before Lean sees them ([`refused_word`]);
//! 2. `lean` builds that file into an `.olean` in a sandbox that may read only Lean's toolchain and the work directory,
//!    write only the work directory, start no program but Lean's, and reach no network;
//! 3. `leanchecker` replays every declaration of the `.olean` in Lean's kernel, which elaboration's tricks can't skip;
//! 4. a file of Temper's own loads the `.olean` as data, so nothing the agent defined parses or runs, and holds the
//!    theorem's type to the statement elaborated again from Temper's text, the same expression, and walks the
//!    constants it uses for the axioms it rests on, which may be only `propext`, `Classical.choice` and `Quot.sound`.
//!
//! Steps 3 and 4 run in the same sandbox. It is macOS's `sandbox-exec`; elsewhere this refuses to run.

use temper_check::checker::text::{Sexp, read_question, read_sexps};
use temper_io::{Finished, ScratchDir, resolve_lean_toolchain, run_sandboxed_in, write_text};
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_step::terms::Terms;

/// What an agent's Lean proof came to.
#[derive(Debug, PartialEq, Eq)]
pub enum LeanVerdict {
    /// The kernel checked the theorem, with the axioms it rests on.
    Accepted { axioms: Vec<String> },
    /// Why it is no proof of the question.
    Refused(String),
}

/// The name of the theorem Temper writes.
const THEOREM: &str = "temper_obligation";

/// The axioms a proof may rest on: Lean's three standard ones.
const STANDARD_AXIOMS: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

/// Words an agent's tactic script may not hold: each leaves a tactic script for a command, changes how Lean reads or
/// checks what follows, reaches Lean's meta level or the outside world, or names what proves nothing.
const REFUSED_WORDS: &[&str] = &[
    "IO",
    "Lean",
    "abbrev",
    "admit",
    "attribute",
    "axiom",
    "builtin_initialize",
    "by_elab",
    "class",
    "declare_syntax_cat",
    "def",
    "deriving",
    "elab",
    "elab_rules",
    "end",
    "example",
    "export",
    "extern",
    "implemented_by",
    "import",
    "include",
    "inductive",
    "infix",
    "infixl",
    "infixr",
    "initialize",
    "instance",
    "lemma",
    "local",
    "macro",
    "macro_rules",
    "mutual",
    "namespace",
    "native_decide",
    "noncomputable",
    "notation",
    "omit",
    "opaque",
    "open",
    "partial",
    "postfix",
    "prefix",
    "prelude",
    "private",
    "protected",
    "run_cmd",
    "run_elab",
    "run_meta",
    "run_tac",
    "scoped",
    "section",
    "set_option",
    "sorry",
    "structure",
    "syntax",
    "theorem",
    "universe",
    "unsafe",
    "variable",
];

/// The first word or mark of an agent's tactic script it may not hold, if any.
pub fn refused_word(body: &str) -> Option<String> {
    for mark in ["#", "@[", "«", "»"] {
        if body.contains(mark) {
            return Some(mark.to_string());
        }
    }
    body.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '\'' | '!' | '?' | '.')))
        .flat_map(|word| word.split('.'))
        .find(|word| REFUSED_WORDS.contains(word))
        .map(ToString::to_string)
}

/// The question as one Lean proposition: for every value of each sort, constant and function it declares, its facts
/// together imply `False`. SMT-LIB's `Int` is Lean's `Int`, `Bool` is `Prop` (two-valued, by classical logic), a
/// declared sort is any nonempty type, and a function is a Lean function. It writes only what reads the same in both:
/// what else a question says, `div` and `mod` among it (they differ at 0), is refused. Every name is written `«name»`,
/// and Lean's own as `_root_.Int`, so no name of the question's can stand for one of Lean's.
pub fn statement(question: &str) -> Result<String, String> {
    let commands = read_sexps(question).map_err(|why| format!("the question can't be read: {why:?}"))?;
    let mut writer = Writer::default();
    let mut binders = Vec::new();
    let mut facts = Vec::new();
    for command in &commands {
        match command.list() {
            Some([Sexp::Word("declare-sort"), Sexp::Word(sort), Sexp::Word("0")]) => {
                let sort = writer.name(sort)?;
                binders.push(format!("({sort} : Type) [_root_.Nonempty {sort}]"));
                writer.sorts.push(sort);
            }
            Some([Sexp::Word("declare-const"), Sexp::Word(name), sort]) => {
                binders.push(format!("({} : {})", writer.name(name)?, writer.sort(sort)?));
                writer.names.push((*name).to_string());
            }
            Some([Sexp::Word("declare-fun"), Sexp::Word(name), Sexp::List(args), result]) => {
                let mut sorts = args.iter().map(|arg| writer.sort(arg)).collect::<Result<Vec<_>, _>>()?;
                sorts.push(writer.sort(result)?);
                binders.push(format!("({} : {})", writer.name(name)?, sorts.join(" → ")));
                writer.names.push((*name).to_string());
            }
            Some([Sexp::Word("assert"), fact]) => facts.push(writer.term(fact, DepthLeft::of(RECURSION))?),
            Some(_) | None => {
                return Err(String::from(
                    "the question says what no Lean statement here is written for",
                ));
            }
        }
    }
    let mut out = String::new();
    if !binders.is_empty() {
        out.push_str(&format!("∀ {}, ", binders.join(" ")));
    }
    for fact in facts {
        out.push_str(&format!("{fact} → "));
    }
    out.push_str("_root_.False");
    Ok(out)
}

#[derive(Default)]
struct Writer {
    /// The declared sorts, as written.
    sorts: Vec<String>,
    /// The constants, functions and bound variables in sight, as the question names them.
    names: Vec<String>,
}

impl Writer {
    fn name(&self, name: &str) -> Result<String, String> {
        if name.is_empty() || name.contains(['«', '»']) {
            return Err(format!("no Lean name for {name}"));
        }
        Ok(format!("«{name}»"))
    }

    fn sort(&self, sort: &Sexp<'_>) -> Result<String, String> {
        match sort.word() {
            Some("Int") => Ok(String::from("_root_.Int")),
            Some("Bool") => Ok(String::from("Prop")),
            Some(declared) if self.sorts.contains(&self.name(declared)?) => self.name(declared),
            Some(_) | None => Err(String::from("a sort no Lean statement here is written for")),
        }
    }

    fn joined(&self, items: &[Sexp<'_>], between: &str, below: &Below) -> Result<String, String> {
        let written = items
            .iter()
            .map(|item| self.term(item, below.child()))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(format!("({})", written.join(between)))
    }

    fn term(&self, term: &Sexp<'_>, depth: DepthLeft) -> Result<String, String> {
        let below = depth
            .deeper()
            .map_err(|_| String::from("the question is nested too deep"))?;
        let items = match term {
            Sexp::Word("true") => return Ok(String::from("_root_.True")),
            Sexp::Word("false") => return Ok(String::from("_root_.False")),
            Sexp::Word(number) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
                return Ok(format!("({number} : _root_.Int)"));
            }
            Sexp::Word(name) if self.names.iter().any(|known| known == name) => return self.name(name),
            Sexp::Word(word) => return Err(format!("{word} is no name the question declares")),
            Sexp::Quoted(_) => return Err(String::from("a string")),
            Sexp::List(items) => items.as_slice(),
        };
        match items {
            [Sexp::Word("not"), a] => Ok(format!("(¬ {})", self.term(a, below.child())?)),
            [Sexp::Word("and"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " ∧ ", &below),
            [Sexp::Word("or"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " ∨ ", &below),
            [Sexp::Word("=>"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " → ", &below),
            [Sexp::Word("+"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " + ", &below),
            [Sexp::Word("*"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " * ", &below),
            [Sexp::Word("-"), a] => Ok(format!("(- {})", self.term(a, below.child())?)),
            [Sexp::Word("-"), rest @ ..] if rest.len() >= 2 => self.joined(rest, " - ", &below),
            [Sexp::Word(relation @ ("<" | "<=" | ">" | ">=")), a, b] => {
                let relation = match *relation {
                    "<=" => "≤",
                    ">=" => "≥",
                    other => other,
                };
                Ok(format!(
                    "({} {relation} {})",
                    self.term(a, below.child())?,
                    self.term(b, below.child())?
                ))
            }
            [Sexp::Word(pairs @ ("=" | "distinct")), rest @ ..] if rest.len() >= 2 => {
                let written = rest
                    .iter()
                    .map(|item| self.term(item, below.child()))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut said = Vec::new();
                for (at, one) in written.iter().enumerate() {
                    if *pairs == "=" {
                        if let Some(next) = written.get(at.saturating_add(1)) {
                            said.push(format!("({one} = {next})"));
                        }
                    } else {
                        said.extend(
                            written
                                .iter()
                                .skip(at.saturating_add(1))
                                .map(|other| format!("({one} ≠ {other})")),
                        );
                    }
                }
                Ok(format!("({})", said.join(" ∧ ")))
            }
            [Sexp::Word("ite"), c, a, b] => Ok(format!(
                "(if {} then {} else {})",
                self.term(c, below.child())?,
                self.term(a, below.child())?,
                self.term(b, below.child())?
            )),
            [Sexp::Word(quantifier @ ("forall" | "exists")), Sexp::List(bound), body] if !bound.is_empty() => {
                let mut inner = Writer {
                    sorts: self.sorts.clone(),
                    names: self.names.clone(),
                };
                let mut binders = Vec::new();
                for binder in bound {
                    let Some([Sexp::Word(name), sort]) = binder.list() else {
                        return Err(String::from("a quantifier's variable can't be read"));
                    };
                    binders.push(format!("({} : {})", self.name(name)?, self.sort(sort)?));
                    inner.names.push((*name).to_string());
                }
                let symbol = if *quantifier == "forall" { "∀" } else { "∃" };
                Ok(format!(
                    "({symbol} {}, {})",
                    binders.join(" "),
                    inner.term(body, below.child())?
                ))
            }
            [Sexp::Word(function), args @ ..]
                if !args.is_empty() && self.names.iter().any(|known| known == function) =>
            {
                let args = args
                    .iter()
                    .map(|arg| self.term(arg, below.child()))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("({} {})", self.name(function)?, args.join(" ")))
            }
            _ => Err(String::from("a term no Lean statement here is written for")),
        }
    }
}

/// The file the agent's script is built in: Temper's theorem, then the script.
fn obligation_file(statement: &str, body: &str) -> String {
    let mut file = format!("set_option autoImplicit false\nopen Classical in\ntheorem {THEOREM} : {statement} := by\n");
    for line in body.lines() {
        file.push_str("  ");
        file.push_str(line.trim_end());
        file.push('\n');
    }
    file
}

/// Temper's own file of step 4. It imports only Lean, and reads the agent's `.olean` as data.
fn check_file(statement: &str) -> String {
    format!(
        "import Lean\nopen Lean\n\nset_option autoImplicit false\nopen Classical in\ndef expected : Prop := {statement}\n\n\
/-- The axioms `c` rests on, by walking the constants themselves, never a list the olean keeps of them. -/\n\
partial def axiomsOf (env : Environment) (c : Name) : StateM (NameSet × NameSet) Unit := do\n\
\x20 if (← get).1.contains c then return\n\
\x20 modify fun (seen, found) => (seen.insert c, found)\n\
\x20 let some info := env.find? c | return\n\
\x20 if info matches .axiomInfo _ then modify fun (seen, found) => (seen, found.insert c)\n\
\x20 for used in info.type.getUsedConstants ++ ((info.value? (allowOpaque := true)).map (·.getUsedConstants)).getD #[] do\n\
\x20   axiomsOf env used\n\n\
#eval show MetaM Unit from do\n\
\x20 let env ← importModules #[{{ module := `Obligation }}] {{}}\n\
\x20 let some (.defnInfo want) := (← getEnv).find? `expected | IO.println \"temper-verdict: no statement\"\n\
\x20 let some (.thmInfo got) := env.find? `{THEOREM} | IO.println \"temper-verdict: no theorem {THEOREM}\"\n\
\x20 unless got.levelParams.isEmpty && got.type == want.value do\n\
\x20   IO.println \"temper-verdict: no: its statement is not the question's\"\n\
\x20   return\n\
\x20 let ((), (_, found)) := (axiomsOf env `{THEOREM}).run ({{}}, {{}})\n\
\x20 IO.println s!\"temper-verdict: ok {{found.toList}}\"\n"
    )
}

/// The sandbox profile: read Lean's toolchain, the work directory and the system's libraries (and list `/`, without which
/// Lean stops), write only the work directory, start only Lean's two programs, and nothing else, the network among it.
fn profile(toolchain: &str, work: &str) -> Result<String, String> {
    if [toolchain, work].iter().any(|path| path.contains(['"', '\\'])) {
        return Err(String::from("a path the sandbox profile can't hold"));
    }
    Ok(format!(
        "(version 1)\n(deny default)\n\
         (allow process-exec (literal \"{toolchain}/bin/lean\") (literal \"{toolchain}/bin/leanchecker\"))\n\
         (allow process-fork)\n\
         (allow file-read* (subpath \"{toolchain}\") (subpath \"{work}\") (subpath \"/usr/lib\") (subpath \"/System\") \
         (literal \"/\") (literal \"/dev/null\") (literal \"/dev/urandom\") (literal \"/dev/random\"))\n\
         (allow file-read-metadata)\n\
         (allow file-write* (subpath \"{work}\"))\n\
         (allow file-write-data (literal \"/dev/null\"))\n\
         (allow sysctl-read)\n"
    ))
}

/// Runs one of Lean's programs in the sandbox, in the work directory, with nothing of this process's environment.
fn sandboxed(toolchain: &str, work: &str, program: &str, args: &[&str]) -> Result<Finished, String> {
    let bin = format!("{toolchain}/bin");
    let program_path = format!("{bin}/{program}");
    let lean_path = format!("{work}:{toolchain}/lib/lean");
    run_sandboxed_in(
        work,
        &profile(toolchain, work)?,
        &program_path,
        args,
        &[("PATH", &bin), ("LEAN_PATH", &lean_path)],
    )
}

/// The first lines a program said, for a refusal.
fn first_said(finished: &Finished) -> String {
    let said = format!("{}{}", finished.output, finished.errors);
    let said: String = said
        .lines()
        .take(3)
        .collect::<Vec<_>>()
        .join(" / ")
        .chars()
        .take(400)
        .collect();
    match finished.code {
        Some(code) => format!("{said} (exit status: {code})"),
        None => format!("{said} (terminated by signal)"),
    }
}

/// Checks an agent's tactic script as a proof of the question, with Lean's programs in `lean_bin`. An error is that it
/// could not be run, which is no verdict.
pub fn verify(question: &str, body: &str, lean_bin: &str) -> Result<LeanVerdict, String> {
    if let Err(why) = read_question(&mut Terms::new(), question) {
        return Ok(LeanVerdict::Refused(format!("Temper can't read the question: {why:?}")));
    }
    let statement = match statement(question) {
        Ok(statement) => statement,
        Err(why) => return Ok(LeanVerdict::Refused(why)),
    };
    if let Some(word) = refused_word(body) {
        return Ok(LeanVerdict::Refused(format!("the proof may not hold `{word}`")));
    }
    if body.trim().is_empty() {
        return Ok(LeanVerdict::Refused(String::from("the proof is empty")));
    }
    let toolchain = resolve_lean_toolchain(lean_bin)?;
    let work = ScratchDir::in_temp("temper-lean-proof").map_err(|failure| format!("no work directory: {failure:?}"))?;
    let write = |name: &str, text: &str| {
        write_text(&format!("{}/{name}", work.path()), text)
            .map_err(|failure| format!("could not write {name}: {failure:?}"))
    };
    write("Obligation.lean", &obligation_file(&statement, body))?;
    write("Check.lean", &check_file(&statement))?;

    let built = sandboxed(
        &toolchain,
        work.path(),
        "lean",
        &["-o", "Obligation.olean", "Obligation.lean"],
    )?;
    if built.code != Some(0) {
        return Ok(LeanVerdict::Refused(format!(
            "Lean refused the proof: {}",
            first_said(&built)
        )));
    }
    let replayed = sandboxed(&toolchain, work.path(), "leanchecker", &["Obligation"])?;
    if replayed.code != Some(0) {
        return Ok(LeanVerdict::Refused(format!(
            "the kernel's replay refused it: {}",
            first_said(&replayed)
        )));
    }
    let checked = sandboxed(&toolchain, work.path(), "lean", &["Check.lean"])?;
    let verdict = checked
        .output
        .lines()
        .find_map(|line| line.strip_prefix("temper-verdict: "));
    let Some(axioms) = verdict.and_then(|verdict| verdict.strip_prefix("ok [")?.strip_suffix(']')) else {
        let why = verdict.map_or_else(|| first_said(&checked), ToString::to_string);
        return Ok(LeanVerdict::Refused(format!(
            "Temper's check of the theorem refused it: {why}"
        )));
    };
    let axioms: Vec<String> = axioms
        .split(", ")
        .filter(|axiom| !axiom.is_empty())
        .map(ToString::to_string)
        .collect();
    if let Some(extra) = axioms.iter().find(|axiom| !STANDARD_AXIOMS.contains(&axiom.as_str())) {
        return Ok(LeanVerdict::Refused(format!("it rests on the axiom {extra}")));
    }
    Ok(LeanVerdict::Accepted { axioms })
}
