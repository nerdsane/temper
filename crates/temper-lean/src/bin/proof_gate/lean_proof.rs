//! An agent's Lean proof of a question cvc5's proofs and the small checker don't reach, such as one that needs
//! reasoning about products of unknowns, checked without trusting the agent's file.
//!
//! Elaborating a Lean file runs its code, with the checking process's file and network access, and can forge a proof
//! of `False` that `#print axioms` reports clean (`set_option debug.skipKernelTC`). So Temper isolates elaboration from
//! verification:
//!
//! 1. Temper writes the theorem, `temper_obligation`, from the question itself ([`statement`]): every interpretation
//!    of the question's symbols makes some fact false. The agent's tactic script goes after `by`;
//! 2. `lean` builds `Obligation.lean` into `Obligation.olean` in a build directory with `LEAN_PATH` set to Lean's
//!    toolchain alone, in a sandbox that may read only Lean's toolchain, the build directory and system libraries, write
//!    only the build directory, start no program but Lean's, and reach no network;
//! 3. Temper copies only the plain file `Obligation.olean` (refusing symlinks) into a fresh verification directory,
//!    drops the build directory, and writes `Check.lean` there. `leanchecker Obligation` replays every declaration of
//!    `Obligation.olean` in Lean's kernel under a read-only sandbox with `LEAN_PATH` placing the toolchain first and
//!    the verification directory second, so every import resolves from the trusted toolchain and nothing step 2 wrote
//!    beside `Obligation.olean` exists or can shadow the toolchain;
//! 4. `lean Check.lean` runs in the same read-only verification sandbox, loads `Obligation` as data (`importModules`
//!    without executing initializers), rejects module-system `.olean`s, requires `Obligation` to import trusted `Init`,
//!    holds `temper_obligation`'s type to the statement elaborated before `open Lean` with every statement constant
//!    originating outside `Obligation`, and walks every constant it uses (including inductive constructors, mutual
//!    types, recursor rules, and unsafe/partial flags) to require every axiom to originate outside `Obligation` and sit
//!    within `propext`, `Classical.choice` and `Quot.sound`.
//!
//! The sandbox is macOS's `sandbox-exec` or Linux's `bwrap` (bubblewrap); elsewhere this refuses to run.

use temper_check::checker::text::{Sexp, read_question, read_sexps};
use temper_io::{
    Finished, ScratchDir, canonical_path, is_directory, is_file, read_bytes, run_sandboxed_in, run_with_env,
    write_durably, write_text,
};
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
        "import Lean\n\nset_option autoImplicit false\nopen Classical in\ndef expected : Prop := {statement}\n\n\
open Lean\n\n\
/-- The axioms `c` rests on, by walking the constants themselves, never a list the olean keeps of them. -/\n\
partial def axiomsOf (env : Environment) (c : Name) : StateM (NameSet × NameSet) Unit := do\n\
\x20 if (← get).1.contains c then return\n\
\x20 modify fun (seen, found) => (seen.insert c, found)\n\
\x20 let some info := env.find? c | do\n\
\x20   modify fun (seen, found) => (seen, found.insert (Name.mkSimple s!\"<missing:{{c}}>\"))\n\
\x20   return\n\
\x20 if info.isUnsafe || info.isPartial then\n\
\x20   modify fun (seen, found) => (seen, found.insert (Name.mkSimple s!\"<unsafe:{{c}}>\"))\n\
\x20 if info matches .axiomInfo _ then modify fun (seen, found) => (seen, found.insert c)\n\
\x20 for used in info.type.getUsedConstants ++ ((info.value? (allowOpaque := true)).map (·.getUsedConstants)).getD #[] do\n\
\x20   axiomsOf env used\n\
\x20 match info with\n\
\x20 | .inductInfo v =>\n\
\x20   for name in v.all do\n\
\x20     axiomsOf env name\n\
\x20   for ctor in v.ctors do\n\
\x20     axiomsOf env ctor\n\
\x20 | .ctorInfo v =>\n\
\x20   axiomsOf env v.induct\n\
\x20 | .recInfo v =>\n\
\x20   for name in v.all do\n\
\x20     axiomsOf env name\n\
\x20   for rule in v.rules do\n\
\x20     for used in rule.rhs.getUsedConstants do\n\
\x20       axiomsOf env used\n\
\x20 | _ => pure ()\n\n\
#eval show MetaM Unit from do\n\
\x20 let env ← importModules #[{{ module := `Obligation }}] {{}}\n\
\x20 if env.header.isModule then\n\
\x20   IO.println \"temper-verdict: no: Obligation is a module-system olean\"\n\
\x20   return\n\
\x20 unless env.header.moduleNames.contains `Init do\n\
\x20   IO.println \"temper-verdict: no: Obligation does not import Init\"\n\
\x20   return\n\
\x20 let some obIdx := env.getModuleIdx? `Obligation | do\n\
\x20   IO.println \"temper-verdict: no: Obligation module index missing\"\n\
\x20   return\n\
\x20 let some (.defnInfo want) := (← getEnv).find? `expected | do\n\
\x20   IO.println \"temper-verdict: no statement\"\n\
\x20   return\n\
\x20 let some (.thmInfo got) := env.find? `{THEOREM} | do\n\
\x20   IO.println \"temper-verdict: no theorem {THEOREM}\"\n\
\x20   return\n\
\x20 unless got.levelParams.isEmpty && got.type == want.value do\n\
\x20   IO.println \"temper-verdict: no: its statement is not the question's\"\n\
\x20   return\n\
\x20 for c in want.value.getUsedConstants do\n\
\x20   match env.getModuleIdxFor? c with\n\
\x20   | some idx =>\n\
\x20     if idx == obIdx then\n\
\x20       IO.println s!\"temper-verdict: no: Obligation redefines statement constant {{c}}\"\n\
\x20       return\n\
\x20   | none =>\n\
\x20     IO.println s!\"temper-verdict: no: statement constant {{c}} missing from Obligation\"\n\
\x20     return\n\
\x20 let ((), (_, found)) := (axiomsOf env `{THEOREM}).run ({{}}, {{}})\n\
\x20 let allowed : List Name := [`propext, `Classical.choice, `Quot.sound]\n\
\x20 for a in found.toList do\n\
\x20   if !allowed.contains a then\n\
\x20     IO.println s!\"temper-verdict: no: it rests on the axiom {{a}}\"\n\
\x20     return\n\
\x20   match env.getModuleIdxFor? a with\n\
\x20   | some idx =>\n\
\x20     if idx == obIdx then\n\
\x20       IO.println s!\"temper-verdict: no: Obligation redefines axiom {{a}}\"\n\
\x20       return\n\
\x20   | none =>\n\
\x20     IO.println s!\"temper-verdict: no: axiom {{a}} missing from Obligation\"\n\
\x20     return\n\
\x20 IO.println s!\"temper-verdict: ok {{found.toList}}\"\n"
    )
}

/// Runs one of Lean's programs in the OS sandbox (`sandbox-exec` on macOS, `bwrap` on Linux), in `dir`, with
/// the given `LEAN_PATH` and nothing else of this process's environment.
fn sandboxed(
    toolchain: &str,
    dir: &str,
    writable: bool,
    lean_path: &str,
    program: &str,
    args: &[&str],
) -> Result<Finished, String> {
    let bin = format!("{toolchain}/bin");
    let lean_exec = format!("{bin}/lean");
    let checker_exec = format!("{bin}/leanchecker");
    let program_path = format!("{bin}/{program}");
    run_sandboxed_in(
        toolchain,
        dir,
        writable,
        &[lean_exec.as_str(), checker_exec.as_str()],
        &program_path,
        args,
        &[("PATH", &bin), ("LEAN_PATH", lean_path)],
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

/// Parent directory of a canonicalized path string.
fn parent_of(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches('/');
    let (parent, _) = trimmed.rsplit_once('/')?;
    if parent.is_empty() { Some("/") } else { Some(parent) }
}

/// Resolves `lean_bin` (either a real toolchain's `bin/` or an `elan` shim `bin/`) to the canonical toolchain root
/// containing `bin/lean`, `bin/leanchecker` and `lib/lean`. Canonicalizes files before taking parent directories
/// so both Linux and macOS resolve cleanly without `ENOTDIR`.
fn resolve_lean_toolchain(lean_bin: &str) -> Result<String, String> {
    let bin_real =
        canonical_path(lean_bin).map_err(|failure| format!("no Lean toolchain at {lean_bin}: {failure:?}"))?;
    if let Some(direct) = parent_of(&bin_real)
        && is_directory(&format!("{direct}/lib/lean"))
    {
        return Ok(direct.to_string());
    }
    if let Ok(lean_real) = canonical_path(&format!("{bin_real}/lean"))
        && let Some(root) = parent_of(&lean_real).and_then(parent_of)
        && is_directory(&format!("{root}/lib/lean"))
    {
        return Ok(root.to_string());
    }
    let elan = format!("{bin_real}/elan");
    if is_file(&elan) {
        let args = [String::from("which"), String::from("lean")];
        let output = run_with_env(&elan, &args, &[])
            .map_err(|failure| format!("could not ask elan for Lean's toolchain: {failure:?}"))?;
        if output.code == Some(0) {
            let real_lean = canonical_path(output.output.trim())
                .map_err(|failure| format!("no Lean toolchain at {}: {failure:?}", output.output.trim()))?;
            if let Some(root) = parent_of(&real_lean).and_then(parent_of)
                && is_directory(&format!("{root}/lib/lean"))
            {
                return Ok(root.to_string());
            }
        }
    }
    Err(format!("no Lean toolchain with lib/lean at {lean_bin}"))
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
    if body.trim().is_empty() {
        return Ok(LeanVerdict::Refused(String::from("the proof is empty")));
    }
    let toolchain = resolve_lean_toolchain(lean_bin)?;
    let toolchain_lib = format!("{toolchain}/lib/lean");

    let work = ScratchDir::in_temp("temper-lean-proof").map_err(|failure| format!("no work directory: {failure:?}"))?;
    write_text(
        &format!("{}/Obligation.lean", work.path()),
        &obligation_file(&statement, body),
    )
    .map_err(|failure| format!("could not write Obligation.lean: {failure:?}"))?;

    let built = sandboxed(
        &toolchain,
        work.path(),
        true,
        &toolchain_lib,
        "lean",
        &["-o", "Obligation.olean", "Obligation.lean"],
    )?;
    if built.code != Some(0) {
        return Ok(LeanVerdict::Refused(format!(
            "Lean refused the proof: {}",
            first_said(&built)
        )));
    }

    // Copy only the plain file `Obligation.olean` out of the writable build directory into a fresh read-only
    // verification directory, then drop `work`. Nothing else step 2 wrote exists in `verify`, and `LEAN_PATH` searches
    // the trusted toolchain before `verify`, so no forged `.olean` can shadow stdlib or `Lean`.
    let olean_at = format!("{}/Obligation.olean", work.path());
    let Ok(olean_real) = canonical_path(&olean_at) else {
        return Ok(LeanVerdict::Refused(String::from("Lean produced no Obligation.olean")));
    };
    if olean_real != olean_at || !is_file(&olean_real) {
        return Ok(LeanVerdict::Refused(String::from(
            "Obligation.olean is not a plain file in the work directory",
        )));
    }
    let olean_bytes =
        read_bytes(&olean_real).map_err(|failure| format!("could not read Obligation.olean: {failure:?}"))?;
    drop(work);

    let verify =
        ScratchDir::in_temp("temper-lean-verify").map_err(|failure| format!("no verify directory: {failure:?}"))?;
    write_durably(&format!("{}/Obligation.olean", verify.path()), &olean_bytes)
        .map_err(|failure| format!("could not write Obligation.olean: {failure:?}"))?;
    write_text(&format!("{}/Check.lean", verify.path()), &check_file(&statement))
        .map_err(|failure| format!("could not write Check.lean: {failure:?}"))?;

    let verify_lean_path = format!("{toolchain_lib}:{}", verify.path());
    let replayed = sandboxed(
        &toolchain,
        verify.path(),
        false,
        &verify_lean_path,
        "leanchecker",
        &["Obligation"],
    )?;
    if replayed.code != Some(0) {
        return Ok(LeanVerdict::Refused(format!(
            "the kernel's replay refused it: {}",
            first_said(&replayed)
        )));
    }
    let checked = sandboxed(
        &toolchain,
        verify.path(),
        false,
        &verify_lean_path,
        "lean",
        &["Check.lean"],
    )?;
    if checked.code != Some(0) {
        return Ok(LeanVerdict::Refused(format!(
            "Temper's check of the theorem failed: {}",
            first_said(&checked)
        )));
    }
    let verdicts: Vec<&str> = checked
        .output
        .lines()
        .filter_map(|line| line.strip_prefix("temper-verdict: "))
        .collect();
    let verdict = match verdicts.as_slice() {
        [only] => Some(*only),
        [] => None,
        _ => {
            return Ok(LeanVerdict::Refused(String::from(
                "Temper's check of the theorem produced multiple verdicts",
            )));
        }
    };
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
