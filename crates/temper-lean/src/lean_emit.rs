//! Automatic compilation of any Temper app (`.qnt` / `.bundle` → `temper-ir`) and Verus module VCs
//! to standalone machine-checked Lean 4 certificates over `Checker.Proof`.
//!
//! Uses `temper-check::obligation`'s single canonical Verus-proved obligation translator (`named_obligations_of`
//! and `progress_obligations_of`) — zero parallel IR and zero duplicate IR→SMT lowering.
//! Every obligation is solved by cvc5, translated into Temper's one proof language, verified immediately
//! by Temper's Rust small checker (`temper_check::checker::check`), and emitted for independent replay
//! by Lean 4's kernel (`decide +kernel` + `accepted_proof_refutes_the_facts`) on Lean's three standard
//! axioms (`propext`, `Classical.choice`, `Quot.sound`) with no unproved holes.

use std::collections::{BTreeMap, BTreeSet};

use temper_check::checker::check;
use temper_check::checker::hash::sha256;
use temper_check::checker::table::RULES;
use temper_check::checker::text::{Sexp, read_question, read_sexps};
use temper_check::gate::admitted_as_given;
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_check::obligation::{Asking, NamedQuestion, NoQuestion, named_obligations_of, progress_obligations_of};
use temper_io::{at_once, run_with_input};
use temper_ir::kinds::App;
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, MatchArm, UnaryOp};
use temper_ir::kinds::record::Record;
use temper_ir::kinds::rule::{HelperFact, Rule, RuleForm};
use temper_ir::limits::{CVC5_WORK, DESTINATION_DEADLINE_CEILING};
use temper_ir::values::{Int, Name, Text, Type, Value};
use temper_solvers::solvers::{Answer, SolverFailure, Tools, ask_cvc5, translate};
use temper_step::terms::Terms;

/// Why exporting one app or rule could not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmitError {
    Load(String),
    Solver(SolverFailure),
    Unsupported(String),
    TranslateProof(String),
    RustCheckerRefused(String),
    ProofToLean(String),
}

/// What became of one rule during Lean export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleEmitStatus {
    Proven {
        obligations: usize,
        used_synthesized_helper: bool,
        helper_count: usize,
        rust_checked: usize,
    },
    Counterexample {
        action: String,
    },
    Unsupported {
        reason: String,
    },
    SolverDidNotProve {
        action: String,
        detail: String,
    },
}

/// Summary of exporting one rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleEmitReport {
    pub name: String,
    pub kind: String,
    pub status: RuleEmitStatus,
}

/// Summary of exporting a whole Temper app to Lean 4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEmitReport {
    pub module_name: String,
    pub lean_source: String,
    pub rules: Vec<RuleEmitReport>,
    pub total_obligations_proved: usize,
    pub total_proof_bytes: usize,
}

/// A verification condition discharged directly by stock Lean 4's kernel (for nonlinear arithmetic
/// lemmas outside the linear proof-checker rule table), using the canonical `lean_proof::statement`
/// translation.
#[derive(Clone, Debug)]
pub struct DirectLeanVc {
    pub name: String,
    pub statement: String,
    pub question: String,
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

fn push_blank(out: &mut String) {
    out.push('\n');
}

fn lean_str(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn lean_ident(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("r_{out}")
    } else {
        out
    }
}

fn lean_module_segment(name: &str) -> String {
    let mut out = String::new();
    for part in name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            for u in first.to_uppercase() {
                out.push(u);
            }
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'M');
    }
    out
}

fn op_to_lean(head: &str) -> Option<&'static str> {
    match head {
        "not" => Some(".not"),
        "and" => Some(".and"),
        "or" => Some(".or"),
        "=>" => Some(".implies"),
        "xor" => Some(".xor"),
        "=" => Some(".eq"),
        "distinct" => Some(".distinct"),
        "ite" => Some(".ite"),
        "+" => Some(".add"),
        "-" => Some(".sub"),
        "*" => Some(".mul"),
        "<" => Some(".lt"),
        "<=" => Some(".le"),
        ">" => Some(".gt"),
        ">=" => Some(".ge"),
        "select" => Some(".select"),
        "store" => Some(".store"),
        _ => None,
    }
}

fn camel_rule(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in name.chars() {
        if ch == '-' || ch == '_' {
            upper = true;
        } else if upper {
            for u in ch.to_uppercase() {
                out.push(u);
            }
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn write_sexp_canon(sexp: &Sexp<'_>, out: &mut String) {
    match sexp {
        Sexp::Word(w) => out.push_str(w),
        Sexp::Quoted(q) => {
            out.push('"');
            out.push_str(q);
            out.push('"');
        }
        Sexp::List(items) => {
            out.push('(');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(' ');
                }
                write_sexp_canon(item, out);
            }
            out.push(')');
        }
    }
}

// ---- Proof-language (.proof) → Lean Checker.Command emitter ----

#[derive(Clone, Debug, PartialEq, Eq)]
enum NameKind {
    Function,
    Constructor { data: String, ctor: String },
    Selector { data: String, ctor: String, index: usize },
}

type DatatypeDef = (String, Vec<(String, Vec<String>)>);

struct ProofEmitter {
    sorts: Vec<String>,
    symbols: Vec<(String, Vec<String>, String)>,
    datatypes: Vec<DatatypeDef>,
    names: BTreeMap<String, NameKind>,
    facts: Vec<String>,
    defs: Vec<String>,
    seen: BTreeMap<String, String>,
    lets: BTreeMap<String, String>,
    ids: BTreeMap<String, usize>,
    visible: BTreeSet<String>,
    scopes: Vec<Vec<String>>,
    commands: Vec<String>,
    rule_names: BTreeSet<&'static str>,
}

impl ProofEmitter {
    fn new(question_text: &str) -> Result<(Self, String), String> {
        let sexps = read_sexps(question_text).map_err(|w| format!("question sexp error: {w:?}"))?;
        let mut canonical = String::new();
        let rule_names = RULES.iter().map(|r| r.name).collect();
        let mut emitter = Self {
            sorts: Vec::new(),
            symbols: Vec::new(),
            datatypes: Vec::new(),
            names: BTreeMap::new(),
            facts: Vec::new(),
            defs: Vec::new(),
            seen: BTreeMap::new(),
            lets: BTreeMap::new(),
            ids: BTreeMap::new(),
            visible: BTreeSet::new(),
            scopes: Vec::new(),
            commands: Vec::new(),
            rule_names,
        };
        for cmd in &sexps {
            write_sexp_canon(cmd, &mut canonical);
            canonical.push('\n');
            if let Sexp::List(items) = cmd {
                match items.as_slice() {
                    [Sexp::Word("declare-sort"), Sexp::Word(name), Sexp::Word("0")] => {
                        if !emitter.sorts.iter().any(|s| s == name) {
                            emitter.sorts.push((*name).to_string());
                        }
                    }
                    [Sexp::Word("declare-const"), Sexp::Word(name), sort_sexp] => {
                        let sort = emitter.sort_to_lean(sort_sexp)?;
                        emitter.names.insert((*name).to_string(), NameKind::Function);
                        emitter.symbols.push(((*name).to_string(), Vec::new(), sort));
                    }
                    [Sexp::Word("declare-fun"), Sexp::Word(name), Sexp::List(params), result] => {
                        let mut param_sorts = Vec::with_capacity(params.len());
                        for p in params {
                            param_sorts.push(emitter.sort_to_lean(p)?);
                        }
                        let res_sort = emitter.sort_to_lean(result)?;
                        emitter.names.insert((*name).to_string(), NameKind::Function);
                        emitter.symbols.push(((*name).to_string(), param_sorts, res_sort));
                    }
                    [Sexp::Word("declare-datatype"), Sexp::Word(name), Sexp::List(ctors)] => {
                        let mut written_ctors = Vec::with_capacity(ctors.len());
                        emitter.datatypes.push(((*name).to_string(), Vec::new()));
                        for ctor_sexp in ctors {
                            let Sexp::List(ctor_items) = ctor_sexp else {
                                return Err(String::from("malformed datatype constructor"));
                            };
                            let Some((Sexp::Word(cname), fields)) = ctor_items.split_first() else {
                                return Err(String::from("empty datatype constructor"));
                            };
                            let mut field_sorts = Vec::with_capacity(fields.len());
                            for (idx, field_sexp) in fields.iter().enumerate() {
                                let Sexp::List(f_items) = field_sexp else {
                                    return Err(String::from("malformed datatype field"));
                                };
                                let [Sexp::Word(fname), fsort] = f_items.as_slice() else {
                                    return Err(String::from("malformed datatype field pair"));
                                };
                                emitter.names.insert(
                                    (*fname).to_string(),
                                    NameKind::Selector {
                                        data: (*name).to_string(),
                                        ctor: (*cname).to_string(),
                                        index: idx,
                                    },
                                );
                                field_sorts.push(emitter.sort_to_lean(fsort)?);
                            }
                            emitter.names.insert(
                                (*cname).to_string(),
                                NameKind::Constructor {
                                    data: (*name).to_string(),
                                    ctor: (*cname).to_string(),
                                },
                            );
                            written_ctors.push(((*cname).to_string(), field_sorts));
                        }
                        if let Some(last) = emitter.datatypes.last_mut() {
                            last.1 = written_ctors;
                        }
                    }
                    [Sexp::Word("assert"), fact_sexp] => {
                        let mut scope = Vec::new();
                        let t = emitter.term(fact_sexp, &mut scope)?;
                        emitter.facts.push(t);
                    }
                    _ => {}
                }
            }
        }
        let hash = sha256(canonical.as_bytes()).hex();
        Ok((emitter, hash))
    }

    fn sort_to_lean(&self, sexp: &Sexp<'_>) -> Result<String, String> {
        match sexp {
            Sexp::Word("Bool") => Ok(String::from(".bool")),
            Sexp::Word("Int") => Ok(String::from(".int")),
            Sexp::Word(other) => {
                if self.datatypes.iter().any(|(d, _)| d == other) {
                    Ok(format!("(.data {})", lean_str(other)))
                } else {
                    Ok(format!("(.sort {})", lean_str(other)))
                }
            }
            Sexp::List(items) => match items.as_slice() {
                [Sexp::Word("Array"), k, v] => {
                    Ok(format!("(.map {} {})", self.sort_to_lean(k)?, self.sort_to_lean(v)?))
                }
                _ => Err(String::from("unsupported sort in proof")),
            },
            Sexp::Quoted(_) => Err(String::from("quoted sort in proof")),
        }
    }

    fn signature_lean(&self) -> String {
        let sorts: Vec<String> = self.sorts.iter().map(|s| lean_str(s)).collect();
        let symbols: Vec<String> = self
            .symbols
            .iter()
            .map(|(name, params, res)| format!("({}, [{}], {})", lean_str(name), params.join(", "), res))
            .collect();
        let datatypes: Vec<String> = self
            .datatypes
            .iter()
            .map(|(d, ctors)| {
                let c_parts: Vec<String> = ctors
                    .iter()
                    .map(|(c, fields)| format!("({}, [{}])", lean_str(c), fields.join(", ")))
                    .collect();
                format!("({}, [{}])", lean_str(d), c_parts.join(", "))
            })
            .collect();
        format!(
            "def signature : Signature where\n  sorts := [{}]\n  symbols := [{}]\n  datatypes := [{}]",
            sorts.join(", "),
            symbols.join(", "),
            datatypes.join(", ")
        )
    }

    fn call(&mut self, name: &str, args: &[String]) -> Result<String, String> {
        match self.names.get(name).cloned() {
            Some(NameKind::Function) => Ok(self.app(&format!("(.symbol {})", lean_str(name)), args)),
            Some(NameKind::Constructor { data, ctor }) => {
                Ok(self.app(&format!("(.ctor {} {})", lean_str(&data), lean_str(&ctor)), args))
            }
            Some(NameKind::Selector { data, ctor, index }) => Ok(self.app(
                &format!("(.field {} {} {index})", lean_str(&data), lean_str(&ctor)),
                args,
            )),
            None => Err(format!("unknown symbol {name} in proof")),
        }
    }

    fn tester(&mut self, ctor: &str, of: String) -> Result<String, String> {
        match self.names.get(ctor).cloned() {
            Some(NameKind::Constructor { data, ctor }) => {
                Ok(self.app(&format!("(.isCtor {} {})", lean_str(&data), lean_str(&ctor)), &[of]))
            }
            Some(NameKind::Function | NameKind::Selector { .. }) | None => {
                Err(format!("unknown constructor {ctor} in tester"))
            }
        }
    }

    fn named(&mut self, written: String) -> String {
        if let Some(existing) = self.seen.get(&written) {
            return existing.clone();
        }
        let name = format!("t{}", self.defs.len());
        self.defs.push(format!("def {name} : Term := {written}"));
        self.seen.insert(written, name.clone());
        name
    }

    fn app(&mut self, head: &str, args: &[String]) -> String {
        self.named(format!("(.app {head} [{}])", args.join(", ")))
    }

    fn term(&mut self, sexp: &Sexp<'_>, scope: &mut Vec<(String, String)>) -> Result<String, String> {
        match sexp {
            Sexp::Word(word) => {
                if *word == "true" {
                    return Ok(String::from(".true_"));
                }
                if *word == "false" {
                    return Ok(String::from(".false_"));
                }
                if let Ok(n) = word.parse::<i128>() {
                    return Ok(format!("(.int ({n}))"));
                }
                for (bname, bvar) in scope.iter().rev() {
                    if bname == word {
                        return Ok(bvar.clone());
                    }
                }
                if let Some(let_term) = self.lets.get(*word) {
                    return Ok(let_term.clone());
                }
                self.call(word, &[])
            }
            Sexp::Quoted(_) => Err(String::from("unexpected quoted string in proof term")),
            Sexp::List(items) => match items.as_slice() {
                [Sexp::Word(quant @ ("forall" | "exists")), Sexp::List(binders), body] => {
                    let outer = scope.len();
                    let mut written_binders = Vec::new();
                    for b in binders {
                        let Sexp::List(pair) = b else {
                            return Err(String::from("malformed binder"));
                        };
                        let [Sexp::Word(vname), sort_sexp] = pair.as_slice() else {
                            return Err(String::from("malformed binder pair"));
                        };
                        let sort = self.sort_to_lean(sort_sexp)?;
                        let vterm = self.named(format!("(.var ⟨{}, {sort}⟩)", lean_str(vname)));
                        written_binders.push(format!("⟨{}, {sort}⟩", lean_str(vname)));
                        scope.push(((*vname).to_string(), vterm));
                    }
                    let body_term = self.term(body, scope)?;
                    scope.truncate(outer);
                    let q = if *quant == "forall" { ".forall_" } else { ".exists_" };
                    Ok(self.named(format!("(.quant {q} [{}] {body_term})", written_binders.join(", "))))
                }
                [Sexp::Word("var"), Sexp::Word(vname), sort_sexp] => {
                    let sort = self.sort_to_lean(sort_sexp)?;
                    Ok(self.named(format!("(.var ⟨{}, {sort}⟩)", lean_str(vname))))
                }
                [Sexp::Word("purify"), inner] => {
                    let t = self.term(inner, scope)?;
                    Ok(self.app(".purify", &[t]))
                }
                [Sexp::Word("witness"), inner, Sexp::Word(idx)] => {
                    let t = self.term(inner, scope)?;
                    Ok(self.named(format!("(.witness {t} {idx})")))
                }
                [Sexp::Word("is"), Sexp::Word(ctor), of] => {
                    let t = self.term(of, scope)?;
                    self.tester(ctor, t)
                }
                [Sexp::List(head_list), of]
                    if matches!(head_list.as_slice(), [Sexp::Word("_"), Sexp::Word("is"), Sexp::Word(_)]) =>
                {
                    let [_, _, Sexp::Word(ctor)] = head_list.as_slice() else {
                        return Err(String::from("malformed tester"));
                    };
                    let t = self.term(of, scope)?;
                    self.tester(ctor, t)
                }
                [Sexp::Word(head), args @ ..] => {
                    let mut lowered_args = Vec::new();
                    for a in args {
                        lowered_args.push(self.term(a, scope)?);
                    }
                    if *head == "-"
                        && let [single] = lowered_args.as_slice()
                    {
                        if let Some(num) = single.strip_prefix("(.int (").and_then(|s| s.strip_suffix("))"))
                            && !num.starts_with('-')
                        {
                            return Ok(format!("(.int (-{num}))"));
                        }
                        return Ok(self.app(".neg", lowered_args.as_slice()));
                    }
                    if let Some(op) = op_to_lean(head) {
                        return Ok(self.app(op, lowered_args.as_slice()));
                    }
                    self.call(head, lowered_args.as_slice())
                }
                _ => Err(String::from("malformed term list in proof")),
            },
        }
    }

    fn argument(&mut self, sexp: &Sexp<'_>) -> Result<String, String> {
        if let Sexp::List(items) = sexp
            && let [Sexp::Word("list"), rest @ ..] = items.as_slice()
        {
            let mut terms = Vec::new();
            let mut scope = Vec::new();
            for item in rest {
                terms.push(self.term(item, &mut scope)?);
            }
            return Ok(format!("(.list [{}])", terms.join(", ")));
        }
        let mut scope = Vec::new();
        self.term(sexp, &mut scope)
    }

    fn conclude(&mut self, name: &str) -> Result<(), String> {
        if !self.visible.insert(name.to_string()) {
            return Err(format!("repeated step name {name}"));
        }
        self.ids.insert(name.to_string(), self.commands.len());
        if let Some(top) = self.scopes.last_mut() {
            top.push(name.to_string());
        }
        Ok(())
    }

    fn premise(&self, sexp: &Sexp<'_>) -> Result<String, String> {
        let Sexp::Word(name) = sexp else {
            return Err(String::from("malformed premise"));
        };
        let id = self.ids.get(*name).copied().unwrap_or(1_000_000_000);
        Ok(id.to_string())
    }

    fn read_proof(&mut self, proof_text: &str, expected_hash: &str) -> Result<(), String> {
        let sexps = read_sexps(proof_text).map_err(|w| format!("proof sexp error: {w:?}"))?;
        let Some((first, rest)) = sexps.split_first() else {
            return Err(String::from("empty proof"));
        };
        let Sexp::List(header) = first else {
            return Err(String::from("malformed proof header"));
        };
        match header.as_slice() {
            [Sexp::Word("proves"), Sexp::Word(h)] if *h == expected_hash => {}
            _ => return Err(String::from("proof header hash mismatch")),
        }
        let mut step_cmds: Vec<(usize, &Sexp<'_>)> = Vec::new();
        for (idx, cmd) in rest.iter().enumerate() {
            if let Sexp::List(items) = cmd
                && !matches!(items.first(), Some(Sexp::Word("let")))
            {
                step_cmds.push((idx, cmd));
            }
        }
        let mut name_to_pos: BTreeMap<&str, usize> = BTreeMap::new();
        let mut deps_of: Vec<Vec<usize>> = vec![Vec::new(); step_cmds.len()];
        let mut open_scopes: Vec<usize> = Vec::new();
        for (pos, (_, cmd)) in step_cmds.iter().enumerate() {
            let Sexp::List(items) = cmd else {
                return Err(String::from("malformed proof command"));
            };
            match items.as_slice() {
                [Sexp::Word("assume"), Sexp::Word(name), _] => {
                    name_to_pos.insert(name, pos);
                }
                [Sexp::Word("suppose"), Sexp::Word(name), _] => {
                    name_to_pos.insert(name, pos);
                    open_scopes.push(pos);
                }
                [Sexp::Word("discharge"), Sexp::Word(name), Sexp::Word(prem)] => {
                    if let Some(&p) = name_to_pos.get(prem) {
                        deps_of[pos].push(p);
                    }
                    if let Some(sup_pos) = open_scopes.pop() {
                        deps_of[pos].push(sup_pos);
                    }
                    name_to_pos.insert(name, pos);
                }
                [
                    Sexp::Word("step"),
                    Sexp::Word(name),
                    Sexp::Word(_),
                    Sexp::List(prems),
                    Sexp::List(_),
                    ..,
                ] => {
                    for p in prems {
                        if let Sexp::Word(pname) = p
                            && let Some(&pp) = name_to_pos.get(pname)
                        {
                            deps_of[pos].push(pp);
                        }
                    }
                    name_to_pos.insert(name, pos);
                }
                _ => return Err(String::from("unsupported proof command")),
            }
        }
        let mut live_pos: Vec<bool> = vec![false; step_cmds.len()];
        if !step_cmds.is_empty() {
            let mut work = vec![step_cmds.len().saturating_sub(1)];
            while let Some(p) = work.pop() {
                if !live_pos[p] {
                    live_pos[p] = true;
                    for &dep in &deps_of[p] {
                        if !live_pos[dep] {
                            work.push(dep);
                        }
                    }
                }
            }
        }
        let mut live_rest_idx: BTreeSet<usize> = BTreeSet::new();
        for (pos, (rest_idx, _)) in step_cmds.iter().enumerate() {
            if live_pos[pos] {
                live_rest_idx.insert(*rest_idx);
            }
        }

        for (rest_idx, cmd) in rest.iter().enumerate() {
            let Sexp::List(items) = cmd else {
                return Err(String::from("malformed proof command"));
            };
            if let [Sexp::Word("let"), Sexp::Word(name), term_sexp] = items.as_slice() {
                let mut scope = Vec::new();
                let t = self.term(term_sexp, &mut scope)?;
                self.lets.insert((*name).to_string(), t);
                continue;
            }
            if !live_rest_idx.contains(&rest_idx) {
                continue;
            }
            let lean_cmd = match items.as_slice() {
                [Sexp::Word("assume"), Sexp::Word(name), fact_sexp] => {
                    let mut scope = Vec::new();
                    let t = self.term(fact_sexp, &mut scope)?;
                    self.conclude(name)?;
                    format!(".assume {t}")
                }
                [Sexp::Word("suppose"), Sexp::Word(name), fact_sexp] => {
                    let mut scope = Vec::new();
                    let t = self.term(fact_sexp, &mut scope)?;
                    self.scopes.push(Vec::new());
                    self.conclude(name)?;
                    format!(".suppose {t}")
                }
                [Sexp::Word("discharge"), Sexp::Word(name), prem_sexp] => {
                    let p = self.premise(prem_sexp)?;
                    if let Some(closed) = self.scopes.pop() {
                        for item in closed {
                            self.visible.remove(&item);
                        }
                    }
                    self.conclude(name)?;
                    format!(".discharge {p}")
                }
                [
                    Sexp::Word("step"),
                    Sexp::Word(name),
                    Sexp::Word(rule),
                    Sexp::List(prems),
                    Sexp::List(args),
                    stated @ ..,
                ] => {
                    if !self.rule_names.contains(*rule) {
                        return Err(format!("unknown rule {rule}"));
                    }
                    let mut p_ids = Vec::new();
                    for p in prems {
                        p_ids.push(self.premise(p)?);
                    }
                    let mut a_terms = Vec::new();
                    for a in args {
                        a_terms.push(self.argument(a)?);
                    }
                    let stated_lean = match stated {
                        [] => String::from("none"),
                        [s] => {
                            let mut scope = Vec::new();
                            format!("(some {})", self.term(s, &mut scope)?)
                        }
                        _ => return Err(String::from("extra trailing items in step")),
                    };
                    self.conclude(name)?;
                    format!(
                        ".step .{} [{}] [{}] {stated_lean}",
                        camel_rule(rule),
                        p_ids.join(", "),
                        a_terms.join(", ")
                    )
                }
                _ => return Err(String::from("unsupported proof command")),
            };
            self.commands.push(lean_cmd);
        }
        Ok(())
    }
}

fn emit_chunked_commands(lean: &mut String, commands: &[String]) {
    if commands.is_empty() {
        push_line(lean, "def commands : List Command := []");
        return;
    }
    push_line(lean, "def commands : List Command := [");
    for (idx, cmd) in commands.iter().enumerate() {
        let comma = if idx.saturating_add(1) < commands.len() {
            ","
        } else {
            ""
        };
        push_line(lean, &format!("  {cmd}{comma}"));
    }
    push_line(lean, "]");
}

// ---- Verus module VC Lean emission (Checker.Proof + direct stock Lean 4 NLA) ----

/// Renders one or more Verus module verification conditions (`(name, question_smt2, proof_text)`)
/// into a standalone Lean 4 file over `Checker.Proof`. Each query proves
/// `verification_condition_holds : Refuted signature facts` via `decide +kernel` and prints its axioms.
pub fn render_module_lean(queries: &[(String, String, String)]) -> Result<String, String> {
    render_module_lean_with_direct(queries, &[])
}

/// Renders Verus module verification conditions into one standalone Lean 4 file: linear/quantified/datatype
/// VCs through `Checker.Proof` (`decide +kernel`), and any nonlinear arithmetic VCs directly through stock
/// Lean 4's kernel (`int_mul_bounds` / `int_sq_nonneg` + `omega`), every theorem printing `#print axioms`.
pub fn render_module_lean_with_direct(
    queries: &[(String, String, String)],
    direct_vcs: &[DirectLeanVc],
) -> Result<String, String> {
    if queries.is_empty() && direct_vcs.is_empty() {
        return Err(String::from("no verification condition queries to render"));
    }
    let mut lean = String::new();
    push_line(&mut lean, "import Checker.Proof");
    push_blank(&mut lean);
    push_line(&mut lean, "set_option maxRecDepth 1000000");
    push_line(&mut lean, "set_option maxHeartbeats 0");
    push_blank(&mut lean);

    if !direct_vcs.is_empty() {
        push_line(&mut lean, DIRECT_NLA_HELPERS);
        push_blank(&mut lean);
    }

    let mut used_names = BTreeSet::new();
    for (idx, (stem, question_text, proof_text)) in queries.iter().enumerate() {
        let (mut emitter, hash) = ProofEmitter::new(question_text)?;
        emitter.read_proof(proof_text, &hash)?;
        let mut module = lean_module_segment(stem);
        if !used_names.insert(module.clone()) {
            module = format!("{module}_{idx}");
            used_names.insert(module.clone());
        }
        push_line(&mut lean, &format!("namespace Checker.Replay.{module}"));
        push_blank(&mut lean);
        push_line(&mut lean, &emitter.signature_lean());
        push_blank(&mut lean);
        for d in &emitter.defs {
            push_line(&mut lean, d);
        }
        push_line(
            &mut lean,
            &format!("def facts : List Term := [{}]", emitter.facts.join(", ")),
        );
        emit_chunked_commands(&mut lean, &emitter.commands);
        push_blank(&mut lean);
        push_line(
            &mut lean,
            "theorem accepted : accepts signature [] facts commands = true := by",
        );
        push_line(&mut lean, "  decide +kernel");
        push_blank(&mut lean);
        push_line(
            &mut lean,
            "theorem verification_condition_holds : Refuted signature facts :=",
        );
        push_line(
            &mut lean,
            "  accepted_proof_refutes_the_facts (known := []) (by simp) accepted",
        );
        push_blank(&mut lean);
        push_line(&mut lean, "#print axioms verification_condition_holds");
        push_blank(&mut lean);
        push_line(&mut lean, &format!("end Checker.Replay.{module}"));
        push_blank(&mut lean);
    }

    for (idx, vc) in direct_vcs.iter().enumerate() {
        let mut module = lean_module_segment(&vc.name);
        if !used_names.insert(module.clone()) {
            module = format!("{module}_direct_{idx}");
            used_names.insert(module.clone());
        }
        let tactic_lines = synthesize_direct_nla_tactic(&vc.question);
        push_line(&mut lean, &format!("namespace Checker.Direct.{module}"));
        push_blank(&mut lean);
        push_line(
            &mut lean,
            &format!("theorem verification_condition_holds : {} := by", vc.statement),
        );
        for line in tactic_lines {
            push_line(&mut lean, &format!("  {line}"));
        }
        push_blank(&mut lean);
        push_line(&mut lean, "#print axioms verification_condition_holds");
        push_blank(&mut lean);
        push_line(&mut lean, &format!("end Checker.Direct.{module}"));
        push_blank(&mut lean);
    }
    Ok(lean)
}

const DIRECT_NLA_HELPERS: &str = r#"private theorem temper_int_mul_bounds (x y a b c d lo hi : Int)
    (hx1 : a ≤ x) (hx2 : x ≤ b) (hy1 : c ≤ y) (hy2 : y ≤ d)
    (hlo1 : lo ≤ a * c) (hlo2 : lo ≤ a * d) (hlo3 : lo ≤ b * c) (hlo4 : lo ≤ b * d)
    (hhi1 : a * c ≤ hi) (hhi2 : a * d ≤ hi) (hhi3 : b * c ≤ hi) (hhi4 : b * d ≤ hi) :
    lo ≤ x * y ∧ x * y ≤ hi := by
  have ha : (a * y ≤ a * c ∧ a * d ≤ a * y) ∨ (a * c ≤ a * y ∧ a * y ≤ a * d) := by
    by_cases ha0 : 0 ≤ a
    · right; exact ⟨Int.mul_le_mul_of_nonneg_left hy1 ha0, Int.mul_le_mul_of_nonneg_left hy2 ha0⟩
    · left
      have hna : 0 ≤ -a := by omega
      have m1 := Int.mul_le_mul_of_nonneg_left hy1 hna
      have m2 := Int.mul_le_mul_of_nonneg_left hy2 hna
      have eq1 : (-a) * c = -(a * c) := Int.neg_mul a c
      have eq2 : (-a) * y = -(a * y) := Int.neg_mul a y
      have eq3 : (-a) * d = -(a * d) := Int.neg_mul a d
      omega
  have hb : (b * y ≤ b * c ∧ b * d ≤ b * y) ∨ (b * c ≤ b * y ∧ b * y ≤ b * d) := by
    by_cases hb0 : 0 ≤ b
    · right; exact ⟨Int.mul_le_mul_of_nonneg_left hy1 hb0, Int.mul_le_mul_of_nonneg_left hy2 hb0⟩
    · left
      have hnb : 0 ≤ -b := by omega
      have m1 := Int.mul_le_mul_of_nonneg_left hy1 hnb
      have m2 := Int.mul_le_mul_of_nonneg_left hy2 hnb
      have eq1 : (-b) * c = -(b * c) := Int.neg_mul b c
      have eq2 : (-b) * y = -(b * y) := Int.neg_mul b y
      have eq3 : (-b) * d = -(b * d) := Int.neg_mul b d
      omega
  have hx_mul_y : (b * y ≤ x * y ∧ x * y ≤ a * y) ∨ (a * y ≤ x * y ∧ x * y ≤ b * y) := by
    by_cases hy0 : 0 ≤ y
    · right; exact ⟨Int.mul_le_mul_of_nonneg_right hx1 hy0, Int.mul_le_mul_of_nonneg_right hx2 hy0⟩
    · left
      have hny : 0 ≤ -y := by omega
      have m1 := Int.mul_le_mul_of_nonneg_right hx1 hny
      have m2 := Int.mul_le_mul_of_nonneg_right hx2 hny
      have eq1 : a * (-y) = -(a * y) := Int.mul_neg a y
      have eq2 : x * (-y) = -(x * y) := Int.mul_neg x y
      have eq3 : b * (-y) = -(b * y) := Int.mul_neg b y
      omega
  omega

private theorem temper_int_sq_nonneg (x : Int) : 0 ≤ x * x := by
  by_cases hx : 0 ≤ x
  · exact Int.mul_nonneg hx hx
  · have hnx : 0 ≤ -x := by omega
    have h := Int.mul_nonneg hnx hnx
    have eq : (-x) * (-x) = x * x := by rw [Int.neg_mul, Int.mul_neg, Int.neg_neg]
    omega

private theorem temper_ite_bounds {p : Prop} [Decidable p] {a b lo hi : Int}
    (ha : lo ≤ a ∧ a ≤ hi) (hb : lo ≤ b ∧ b ≤ hi) :
    lo ≤ (if p then a else b) ∧ (if p then a else b) ≤ hi := by
  split <;> assumption"#;

/// Untrusted tactic synthesizer for nonlinear integer product/square bounds and deep nested-`ite`
/// range tables in stock Lean 4. Lean's kernel verifies the resulting theorem completely; any wrong
/// hint is refused.
fn synthesize_direct_nla_tactic(question_text: &str) -> Vec<String> {
    let Ok(sexps) = read_sexps(question_text) else {
        return vec![String::from("intros"), String::from("first | omega | grind")];
    };
    let mut int_vars: BTreeSet<String> = BTreeSet::new();
    let mut bounds: BTreeMap<String, (Option<i128>, Option<i128>)> = BTreeMap::new();
    let mut mul_pairs: BTreeSet<(String, String)> = BTreeSet::new();
    let mut has_deep_ite = false;
    for cmd in &sexps {
        let Sexp::List(items) = cmd else { continue };
        match items.as_slice() {
            [Sexp::Word("declare-const"), Sexp::Word(name), Sexp::Word("Int")] => {
                int_vars.insert((*name).to_string());
            }
            [Sexp::Word("assert"), fact] => {
                collect_nla_hints(fact, &int_vars, &mut bounds, &mut mul_pairs);
                if ite_depth(fact) >= 16 {
                    has_deep_ite = true;
                }
            }
            _ => {}
        }
    }
    if has_deep_ite && mul_pairs.is_empty() {
        return vec![
            String::from("intros"),
            String::from("rename_i h_goal"),
            String::from("apply h_goal"),
            String::from("intro h_pre"),
            String::from("rcases h_pre with ⟨hr, _⟩"),
            String::from("subst hr"),
            String::from("repeat (first | (apply temper_ite_bounds; · decide) | decide)"),
        ];
    }
    if !mul_pairs.is_empty() {
        let mut lines = vec![
            String::from("intros"),
            String::from("rename_i h_goal"),
            String::from("apply h_goal"),
            String::from("intro h_pre"),
            String::from("expose_names"),
            String::from("simp only [*] at *"),
        ];
        for (x, y) in &mul_pairs {
            if x == y {
                lines.push(format!("have _ := temper_int_sq_nonneg «{x}»"));
            }
            if let (Some((Some(ax), Some(bx))), Some((Some(ay), Some(by)))) = (bounds.get(x), bounds.get(y)) {
                let p1 = ax.saturating_mul(*ay);
                let p2 = ax.saturating_mul(*by);
                let p3 = bx.saturating_mul(*ay);
                let p4 = bx.saturating_mul(*by);
                let lo = p1.min(p2).min(p3).min(p4);
                let hi = p1.max(p2).max(p3).max(p4);
                lines.push(format!(
                    "have _ := temper_int_mul_bounds «{x}» «{y}» ({ax}) ({bx}) ({ay}) ({by}) ({lo}) ({hi}) \
                     (by omega) (by omega) (by omega) (by omega) \
                     (by decide) (by decide) (by decide) (by decide) \
                     (by decide) (by decide) (by decide) (by decide)"
                ));
            }
        }
        lines.push(String::from("omega"));
        return lines;
    }
    vec![String::from("intros"), String::from("first | omega | grind")]
}

fn ite_depth(sexp: &Sexp<'_>) -> usize {
    let Sexp::List(items) = sexp else { return 0 };
    let extra = usize::from(matches!(items.first(), Some(Sexp::Word("ite"))));
    let child_max = items.iter().map(ite_depth).max().unwrap_or(0);
    extra.saturating_add(child_max)
}

fn eval_const_int(sexp: &Sexp<'_>) -> Option<i128> {
    match sexp {
        Sexp::Word(w) => w.parse::<i128>().ok(),
        Sexp::List(items) => match items.as_slice() {
            [Sexp::Word("-"), a] => eval_const_int(a)?.checked_neg(),
            [Sexp::Word("-" | "Sub"), a, b] => eval_const_int(a)?.checked_sub(eval_const_int(b)?),
            [Sexp::Word("+" | "Add"), a, b] => eval_const_int(a)?.checked_add(eval_const_int(b)?),
            _ => None,
        },
        Sexp::Quoted(_) => None,
    }
}

fn collect_nla_hints(
    sexp: &Sexp<'_>,
    int_vars: &BTreeSet<String>,
    bounds: &mut BTreeMap<String, (Option<i128>, Option<i128>)>,
    mul_pairs: &mut BTreeSet<(String, String)>,
) {
    let Sexp::List(items) = sexp else { return };
    match items.as_slice() {
        [Sexp::Word("<="), lhs, rhs] => {
            if let (Some(c), Sexp::Word(v)) = (eval_const_int(lhs), rhs)
                && int_vars.contains(*v)
            {
                let entry = bounds.entry((*v).to_string()).or_insert((None, None));
                entry.0 = Some(entry.0.map_or(c, |prev| prev.max(c)));
            }
            if let (Sexp::Word(v), Some(c)) = (lhs, eval_const_int(rhs))
                && int_vars.contains(*v)
            {
                let entry = bounds.entry((*v).to_string()).or_insert((None, None));
                entry.1 = Some(entry.1.map_or(c, |prev| prev.min(c)));
            }
        }
        [Sexp::Word("*" | "Mul"), Sexp::Word(a), Sexp::Word(b)] if int_vars.contains(*a) && int_vars.contains(*b) => {
            mul_pairs.insert(((*a).to_string(), (*b).to_string()));
        }
        _ => {}
    }
    for item in items {
        collect_nla_hints(item, int_vars, bounds, mul_pairs);
    }
}

// ---- Single-translator app export over `temper-check::obligation` ----

/// Fast proof-less satisfiability probe for Houdini helper discovery (untrusted; every final
/// obligation is proved by cvc5, verified by Temper's Rust small checker, and re-checked by Lean 4).
fn probe_smt_unsat(tools: &Tools, smt2: &str) -> Result<bool, SolverFailure> {
    let input = format!("(set-logic ALL)\n{smt2}\n(check-sat)\n");
    let work = format!("--rlimit={}", CVC5_WORK.value().0);
    let args = [String::from("--lang=smt2"), work];
    let finished = run_with_input(&tools.cvc5, &args, &input)?;
    let first = finished.output.split_whitespace().next();
    Ok(matches!(first, Some("unsat")))
}

/// Probes all obligations of a single-rule `App`, returning `Ok(None)` when every obligation is `unsat`,
/// or `Ok(Some(label))` naming the first move where cvc5 did not report `unsat`.
fn probe_rule_obligations(tools: &Tools, questions: &[NamedQuestion]) -> Result<Option<String>, SolverFailure> {
    let results = at_once(questions, |q| probe_smt_unsat(tools, &q.question));
    for (q, res) in questions.iter().zip(results) {
        if !res? {
            return Ok(Some(q.label.clone()));
        }
    }
    Ok(None)
}

/// Queries `temper-check::obligation::named_obligations_of` for one synthetic `Rule` on `app`.
fn obligations_for_rule(app: &App, rule: Rule) -> Result<Vec<NamedQuestion>, NoQuestion> {
    let mut single = app.clone();
    single.rules = vec![rule];
    match named_obligations_of(&single).into_iter().next() {
        Some(ob) => ob.questions,
        None => Err(NoQuestion::StepCouldNotRun),
    }
}

/// Substitutes `Expr::This` with `replacement` throughout an IR expression.
fn subst_this(expr: &Expr, replacement: &Expr) -> Expr {
    match expr {
        Expr::This => replacement.clone(),
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_) => expr.clone(),
        Expr::Field { of, record, field } => Expr::Field {
            of: Box::new(subst_this(of, replacement)),
            record: record.clone(),
            field: field.clone(),
        },
        Expr::Stamp { of, which } => Expr::Stamp {
            of: Box::new(subst_this(of, replacement)),
            which: *which,
        },
        Expr::Unary(op, inner) => Expr::Unary(*op, Box::new(subst_this(inner, replacement))),
        Expr::Binary(op, left, right) => Expr::Binary(
            *op,
            Box::new(subst_this(left, replacement)),
            Box::new(subst_this(right, replacement)),
        ),
        Expr::Many(op, items) => Expr::Many(*op, items.iter().map(|e| subst_this(e, replacement)).collect()),
        Expr::If {
            condition,
            then,
            otherwise,
        } => Expr::If {
            condition: Box::new(subst_this(condition, replacement)),
            then: Box::new(subst_this(then, replacement)),
            otherwise: Box::new(subst_this(otherwise, replacement)),
        },
        Expr::MakeRecord(fields) => Expr::MakeRecord(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), subst_this(v, replacement)))
                .collect(),
        ),
        Expr::With { of, field, value } => Expr::With {
            of: Box::new(subst_this(of, replacement)),
            field: field.clone(),
            value: Box::new(subst_this(value, replacement)),
        },
        Expr::MakeMap(entries) => Expr::MakeMap(
            entries
                .iter()
                .map(|(k, v)| (subst_this(k, replacement), subst_this(v, replacement)))
                .collect(),
        ),
        Expr::Put { map, key, value } => Expr::Put {
            map: Box::new(subst_this(map, replacement)),
            key: Box::new(subst_this(key, replacement)),
            value: Box::new(subst_this(value, replacement)),
        },
        Expr::Variant { name, payload } => Expr::Variant {
            name: name.clone(),
            payload: payload.as_ref().map(|p| Box::new(subst_this(p, replacement))),
        },
        Expr::Match { on, arms } => Expr::Match {
            on: Box::new(subst_this(on, replacement)),
            arms: arms
                .iter()
                .map(|arm| MatchArm {
                    variant: arm.variant.clone(),
                    bound: arm.bound.clone(),
                    body: subst_this(&arm.body, replacement),
                })
                .collect(),
        },
        Expr::Bind { op, over, bound, body } => Expr::Bind {
            op: *op,
            over: Box::new(subst_this(over, replacement)),
            bound: bound.clone(),
            body: Box::new(subst_this(body, replacement)),
        },
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => Expr::Fold {
            over: Box::new(subst_this(over, replacement)),
            start: Box::new(subst_this(start, replacement)),
            total: total.clone(),
            bound: bound.clone(),
            body: Box::new(subst_this(body, replacement)),
        },
        Expr::Format { template, values } => Expr::Format {
            template: template.clone(),
            values: values.iter().map(|v| subst_this(v, replacement)).collect(),
        },
        Expr::CronNext { timer, after } => Expr::CronNext {
            timer: timer.clone(),
            after: Box::new(subst_this(after, replacement)),
        },
        Expr::Digest(inner) => Expr::Digest(Box::new(subst_this(inner, replacement))),
        Expr::Calendar { part, of } => Expr::Calendar {
            part: *part,
            of: Box::new(subst_this(of, replacement)),
        },
    }
}

/// Lifts a single-record invariant `inv(This)` into a table-level universal formula
/// `forall k in keys(Table(record)). inv(get(Table(record), k))`, for `CrossRecord` helper facts.
fn lift_to_table_fact(record: &Name, inv: &Expr) -> Expr {
    let key_name = record.clone();
    let row = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(record.clone())),
        Box::new(Expr::Bound(key_name.clone())),
    );
    Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(record.clone())))),
        bound: key_name,
        body: Box::new(subst_this(inv, &row)),
    }
}

/// Builds a `RuleForm::Step` probe testing `(if k ∈ Table(R) then assumed(Table[k]) else true) => cand(NextTable[k])`
/// for every `k ∈ NextTable(R)` through the one canonical `temper-check::obligation` translator.
fn step_preservation_rule(template: &Rule, record: &Name, assumed: &Expr, candidate: &Expr) -> Rule {
    let key_name = record.clone();
    let before_keys = Expr::Unary(UnaryOp::Keys, Box::new(Expr::Table(record.clone())));
    let next_keys = Expr::Unary(UnaryOp::Keys, Box::new(Expr::NextTable(record.clone())));
    let before_row = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::Table(record.clone())),
        Box::new(Expr::Bound(key_name.clone())),
    );
    let next_row = Expr::Binary(
        BinaryOp::Get,
        Box::new(Expr::NextTable(record.clone())),
        Box::new(Expr::Bound(key_name.clone())),
    );
    let existed = Expr::Binary(
        BinaryOp::Contains,
        Box::new(before_keys),
        Box::new(Expr::Bound(key_name.clone())),
    );
    let pre = Expr::If {
        condition: Box::new(existed),
        then: Box::new(subst_this(assumed, &before_row)),
        otherwise: Box::new(Expr::Literal(Value::Bool(true))),
    };
    let post = subst_this(candidate, &next_row);
    let holds = Expr::Bind {
        op: BindOp::ForAll,
        over: Box::new(next_keys),
        bound: key_name,
        body: Box::new(Expr::Binary(BinaryOp::Implies, Box::new(pre), Box::new(post))),
    };
    Rule {
        form: RuleForm::Step {
            record: record.clone(),
            holds,
        },
        helper_facts: template.helper_facts.clone(),
        ..template.clone()
    }
}

fn conjoin_ir(exprs: &[Expr]) -> Expr {
    match exprs {
        [] => Expr::Literal(Value::Bool(true)),
        [only] => only.clone(),
        many => Expr::Many(ManyOp::And, many.to_vec()),
    }
}

/// Collects field names of `record` read on `Expr::This` (or any row of `record`) inside `expr`.
fn referenced_fields_ir(record: &Name, expr: &Expr, out: &mut BTreeSet<Name>) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if let Expr::Field { record: r, field, .. } = cur
            && r == record
        {
            out.insert(field.clone());
        }
        stack.extend(cur.parts());
    }
}

/// Collects record types read inside a `CrossRecord` expression.
fn referenced_records_ir(expr: &Expr, out: &mut BTreeSet<Name>) {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if let Expr::Table(r) | Expr::NextTable(r) = cur {
            out.insert(r.clone());
        }
        stack.extend(cur.parts());
    }
}

/// Candidate status-implication and scalar invariants over `temper_ir::kinds::Expr` for `record`,
/// focused on `focus_fields`. Completely untrusted: every surviving helper is verified by cvc5,
/// Temper's Rust small checker, and Lean 4's kernel.
fn candidate_status_helpers_ir(rec: &Record, focus_fields: &BTreeSet<Name>) -> Vec<Expr> {
    let field_expr = |name: &Name| Expr::Field {
        of: Box::new(Expr::This),
        record: rec.name.clone(),
        field: name.clone(),
    };
    let status_expr = field_expr(&rec.status);
    let statuses: Vec<Name> = rec
        .statuses()
        .map(|variants| variants.iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();

    let mut props: Vec<Expr> = Vec::new();
    let mut int_fields: Vec<Name> = Vec::new();
    for f in &rec.fields {
        if f.name == rec.status || !focus_fields.contains(&f.name) {
            continue;
        }
        match &f.ty {
            Type::Bool => {
                props.push(field_expr(&f.name));
                props.push(Expr::Unary(UnaryOp::Not, Box::new(field_expr(&f.name))));
            }
            Type::Int => {
                int_fields.push(f.name.clone());
                let zero = Expr::Literal(Value::Int(Int::from_i128(0)));
                props.push(Expr::Binary(
                    BinaryOp::GreaterOrEqual,
                    Box::new(field_expr(&f.name)),
                    Box::new(zero.clone()),
                ));
                props.push(Expr::Binary(
                    BinaryOp::Greater,
                    Box::new(field_expr(&f.name)),
                    Box::new(zero.clone()),
                ));
                props.push(Expr::Binary(
                    BinaryOp::Equal,
                    Box::new(field_expr(&f.name)),
                    Box::new(zero),
                ));
            }
            Type::Text => {
                let empty = Expr::Literal(Value::Text(Text::new("")));
                props.push(Expr::Binary(
                    BinaryOp::NotEqual,
                    Box::new(field_expr(&f.name)),
                    Box::new(empty.clone()),
                ));
                props.push(Expr::Binary(
                    BinaryOp::Equal,
                    Box::new(field_expr(&f.name)),
                    Box::new(empty),
                ));
            }
            Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
            | Type::Record(_)
            | Type::Sum(_)
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => {}
        }
    }
    for (i, a) in int_fields.iter().enumerate() {
        for b in int_fields.iter().skip(i.saturating_add(1)) {
            for op in [
                BinaryOp::LessOrEqual,
                BinaryOp::Less,
                BinaryOp::GreaterOrEqual,
                BinaryOp::Greater,
                BinaryOp::Equal,
            ] {
                props.push(Expr::Binary(op, Box::new(field_expr(a)), Box::new(field_expr(b))));
            }
        }
    }

    let mut candidates = Vec::new();
    // Unconditional base properties first, then per-status implications.
    candidates.extend(props.iter().cloned());
    for st in &statuses {
        let is_st = Expr::Binary(
            BinaryOp::Equal,
            Box::new(status_expr.clone()),
            Box::new(Expr::Variant {
                name: st.clone(),
                payload: None,
            }),
        );
        for p in &props {
            candidates.push(Expr::Binary(
                BinaryOp::Implies,
                Box::new(is_st.clone()),
                Box::new(p.clone()),
            ));
        }
    }
    candidates
}

/// Houdini fixpoint over `temper_ir::kinds::Expr` candidates on `record`, evaluated exclusively through
/// `temper-check::obligation::named_obligations_of` (via `step_preservation_rule`).
fn houdini_fixpoint_ir(
    app: &App,
    tools: &Tools,
    template: &Rule,
    record: &Name,
    mut candidates: Vec<(usize, Expr)>,
) -> Result<Vec<(usize, Expr)>, SolverFailure> {
    let max_rounds = candidates.len().saturating_add(1);
    for _ in 0..max_rounds {
        if candidates.is_empty() {
            break;
        }
        let assumed_exprs: Vec<Expr> = candidates.iter().map(|(_, e)| e.clone()).collect();
        let assumed = conjoin_ir(&assumed_exprs);
        let round_results: Vec<Result<bool, SolverFailure>> = at_once(&candidates, |(_, cand)| {
            let probe = step_preservation_rule(template, record, &assumed, cand);
            match obligations_for_rule(app, probe) {
                Ok(qs) => Ok(probe_rule_obligations(tools, &qs)?.is_none()),
                Err(_) => Ok(false),
            }
        });
        let mut next = Vec::new();
        let mut dropped = false;
        for (item, res) in candidates.into_iter().zip(round_results) {
            if res? {
                next.push(item);
            } else {
                dropped = true;
            }
        }
        candidates = next;
        if !dropped {
            break;
        }
    }
    Ok(candidates)
}

/// Greedily drops any helper from `helpers` not required for `SingleRecord { record, holds: And([holds, helpers]) }`
/// to prove `unsat` on every move via `temper-check::obligation::named_obligations_of`.
fn minimize_single_helpers_ir(
    app: &App,
    tools: &Tools,
    base_rule: &Rule,
    record: &Name,
    holds: &Expr,
    mut helpers: Vec<Expr>,
) -> Result<Option<Vec<Expr>>, SolverFailure> {
    let check_set = |set: &[Expr]| -> Result<bool, SolverFailure> {
        let mut all_holds = Vec::with_capacity(set.len().saturating_add(1));
        all_holds.push(holds.clone());
        all_holds.extend(set.iter().cloned());
        let rule = Rule {
            form: RuleForm::SingleRecord {
                record: record.clone(),
                holds: conjoin_ir(&all_holds),
            },
            ..base_rule.clone()
        };
        match obligations_for_rule(app, rule) {
            Ok(qs) => Ok(probe_rule_obligations(tools, &qs)?.is_none()),
            Err(_) => Ok(false),
        }
    };
    if !check_set(&helpers)? {
        return Ok(None);
    }
    let mut idx = 0_usize;
    while idx < helpers.len() {
        let mut without = Vec::with_capacity(helpers.len().saturating_sub(1));
        for (j, h) in helpers.iter().enumerate() {
            if j != idx {
                without.push(h.clone());
            }
        }
        if check_set(&without)? {
            helpers = without;
        } else {
            idx = idx.saturating_add(1);
        }
    }
    Ok(Some(helpers))
}

struct ProvedObligation {
    label: String,
    signature_lean: String,
    defs: Vec<String>,
    facts: Vec<String>,
    commands: Vec<String>,
    proof_bytes: usize,
}

fn prove_obligation_and_emit(tools: &Tools, ob: &NamedQuestion) -> Result<ProvedObligation, EmitError> {
    let mut terms = Terms::new();
    let parsed_q =
        read_question(&mut terms, &ob.question).map_err(|w| EmitError::RustCheckerRefused(format!("{w:?}")))?;
    let hash = parsed_q.obligation.hex();
    let answer = ask_cvc5(tools, &ob.question, CVC5_WORK).map_err(EmitError::Solver)?;
    let Answer::Unsat { proof } = answer else {
        return Err(EmitError::TranslateProof(format!(
            "cvc5 returned {answer:?} on {}",
            ob.label
        )));
    };
    let translated = translate(&proof, &hash).map_err(|w| EmitError::TranslateProof(format!("{w:?}")))?;
    let _accepted =
        check(&ob.question, &translated, &[]).map_err(|r| EmitError::RustCheckerRefused(format!("{r:?}")))?;
    let (mut emitter, em_hash) = ProofEmitter::new(&ob.question).map_err(EmitError::ProofToLean)?;
    emitter
        .read_proof(&translated, &em_hash)
        .map_err(EmitError::ProofToLean)?;
    Ok(ProvedObligation {
        label: ob.label.clone(),
        signature_lean: emitter.signature_lean(),
        defs: emitter.defs,
        facts: emitter.facts,
        commands: emitter.commands,
        proof_bytes: translated.len(),
    })
}

fn emit_rule_certificate(lean: &mut String, rident: &str, obligations: &[ProvedObligation]) {
    push_line(lean, &format!("namespace Cert_{rident}"));
    push_line(lean, "open Checker");
    push_blank(lean);
    for (q_idx, ob) in obligations.iter().enumerate() {
        push_line(lean, &format!("-- Obligation `{}`", ob.label));
        push_line(lean, &format!("namespace Q{q_idx}"));
        push_blank(lean);
        push_line(lean, &ob.signature_lean);
        push_blank(lean);
        for d in &ob.defs {
            push_line(lean, d);
        }
        push_line(lean, &format!("def facts : List Term := [{}]", ob.facts.join(", ")));
        emit_chunked_commands(lean, &ob.commands);
        push_blank(lean);
        push_line(
            lean,
            "theorem accepted : accepts signature [] facts commands = true := by",
        );
        push_line(lean, "  decide +kernel");
        push_blank(lean);
        push_line(lean, "theorem holds : Refuted signature facts :=");
        push_line(
            lean,
            "  accepted_proof_refutes_the_facts (known := []) (by simp) accepted",
        );
        push_blank(lean);
        push_line(lean, &format!("end Q{q_idx}"));
        push_blank(lean);
    }
    push_line(lean, &format!("end Cert_{rident}"));
    push_blank(lean);

    if obligations.is_empty() {
        push_line(lean, &format!("theorem {rident} : True := trivial"));
    } else {
        let props: Vec<String> = (0..obligations.len())
            .map(|i| format!("Checker.Refuted Cert_{rident}.Q{i}.signature Cert_{rident}.Q{i}.facts"))
            .collect();
        let proofs: Vec<String> = (0..obligations.len())
            .map(|i| format!("Cert_{rident}.Q{i}.holds"))
            .collect();
        if obligations.len() == 1 {
            push_line(lean, &format!("theorem {rident} : {} :=", props[0]));
            push_line(lean, &format!("  {}", proofs[0]));
        } else {
            push_line(lean, &format!("theorem {rident} :"));
            push_line(lean, &format!("    {} :=", props.join(" ∧ ")));
            push_line(lean, &format!("  ⟨{}⟩", proofs.join(", ")));
        }
    }
    push_blank(lean);
}

fn rule_kind_label(form: &RuleForm) -> &'static str {
    match form {
        RuleForm::SingleRecord { .. } => "SingleRecord",
        RuleForm::CrossRecord { .. } => "CrossRecord",
        RuleForm::Step { .. } => "Step",
        RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } => "Liveness",
        RuleForm::Policy { .. } => "Policy",
    }
}

/// Automatically compiles any Temper `.qnt` spec into a complete, standalone Lean 4 certificate,
/// verifying every proof with Temper's fast Rust checker along the way.
pub fn emit_quint_to_lean(
    spec_path: &str,
    spec_text: &str,
    module_name: &str,
    tools: &Tools,
) -> Result<AppEmitReport, EmitError> {
    emit_bundle_files_to_lean(
        &[BundleFile {
            path: spec_path.to_string(),
            text: spec_text.to_string(),
        }],
        module_name,
        tools,
    )
}

/// Compiles a full Temper app bundle (`.qnt` spec plus any `.rs` module sources) into a standalone
/// Lean 4 certificate using the same destination-deadline ceiling as production admission.
pub fn emit_bundle_files_to_lean(
    files: &[BundleFile],
    module_name: &str,
    tools: &Tools,
) -> Result<AppEmitReport, EmitError> {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let admitted = load(files, &ceilings).map_err(|e| EmitError::Load(format!("{e:?}")))?;
    emit_app_to_lean(&admitted.ir, module_name, tools)
}

/// Compiles raw Temper bundle bytes (exactly as handed to `temper-admission --bundle`) into a
/// standalone Lean 4 certificate.
pub fn emit_bundle_bytes_to_lean(bundle: &[u8], module_name: &str, tools: &Tools) -> Result<AppEmitReport, EmitError> {
    let admitted = admitted_as_given(bundle).map_err(EmitError::Load)?;
    emit_app_to_lean(&admitted.ir, module_name, tools)
}

/// Compiles a validated `temper_ir::kinds::App` into a complete, standalone Lean 4 certificate
/// directly from `temper-check::obligation`'s single canonical translator.
pub fn emit_app_to_lean(app: &App, module_name: &str, tools: &Tools) -> Result<AppEmitReport, EmitError> {
    let records_map: BTreeMap<Name, &Record> = app.records.iter().map(|r| (r.name.clone(), r)).collect();
    let initial_obs = named_obligations_of(app);

    let mut lean = String::new();
    push_line(&mut lean, "import Checker.Proof");
    push_blank(&mut lean);
    push_line(&mut lean, "/-!");
    push_line(
        &mut lean,
        &format!("# Automatic Lean 4 certificate for `{module_name}`"),
    );
    push_blank(&mut lean);
    push_line(
        &mut lean,
        "Generated automatically by Temper (`proof-gate export-lean`) directly from",
    );
    push_line(
        &mut lean,
        "`temper-check::obligation` (the single canonical translator).",
    );
    push_line(
        &mut lean,
        "Every proof below was produced by cvc5, verified by Temper's Rust small checker,",
    );
    push_line(
        &mut lean,
        "and is re-checked here by Lean's own kernel (`decide +kernel`) with no unproved holes.",
    );
    push_line(&mut lean, "-/");
    push_blank(&mut lean);
    push_line(&mut lean, "set_option maxRecDepth 1000000");
    push_line(&mut lean, "set_option maxHeartbeats 0");
    push_blank(&mut lean);
    push_line(&mut lean, &format!("namespace {module_name}"));
    push_blank(&mut lean);

    let mut rule_reports: Vec<RuleEmitReport> = Vec::new();
    let mut proved_theorem_names: Vec<String> = Vec::new();
    let mut total_obligations_proved = 0_usize;
    let mut total_proof_bytes = 0_usize;
    let mut proven_single_facts: BTreeMap<Name, Vec<Expr>> = BTreeMap::new();

    struct SingleEntry<'a> {
        idx: usize,
        rule: &'a Rule,
        holds: Expr,
        direct_obs: Result<Vec<NamedQuestion>, NoQuestion>,
    }

    let mut single_by_rec: BTreeMap<Name, Vec<SingleEntry<'_>>> = BTreeMap::new();
    let mut other_rules: Vec<(&Rule, Result<Vec<NamedQuestion>, NoQuestion>)> = Vec::new();
    let mut cross_rules: Vec<(&Rule, Result<Vec<NamedQuestion>, NoQuestion>)> = Vec::new();

    for (idx, (rule, ob)) in app.rules.iter().zip(initial_obs).enumerate() {
        match &rule.form {
            RuleForm::SingleRecord { record, holds } => {
                single_by_rec.entry(record.clone()).or_default().push(SingleEntry {
                    idx,
                    rule,
                    holds: holds.clone(),
                    direct_obs: ob.questions,
                });
            }
            RuleForm::CrossRecord { .. } => cross_rules.push((rule, ob.questions)),
            RuleForm::Step { .. }
            | RuleForm::Liveness { .. }
            | RuleForm::RecordLiveness { .. }
            | RuleForm::Policy { .. } => other_rules.push((rule, ob.questions)),
        }
    }

    // Prove SingleRecord rules per record type: direct first, then Houdini mutual induction over
    // peer rules + scalar status-implication helpers, all through `temper-check::obligation`.
    for (rec_name, entries) in single_by_rec {
        struct ReadySingle<'a> {
            rule: &'a Rule,
            holds: Expr,
            obs: Vec<NamedQuestion>,
            used_synth: bool,
            helper_count: usize,
        }

        let mut ready: Vec<ReadySingle<'_>> = Vec::new();
        let mut deferred: Vec<(SingleEntry<'_>, String)> = Vec::new();
        let mut all_pool: Vec<(usize, Expr)> = Vec::new();
        let mut template_rule: Option<&Rule> = None;

        for entry in entries {
            template_rule = Some(entry.rule);
            all_pool.push((entry.idx, entry.holds.clone()));
            match &entry.direct_obs {
                Err(why) => {
                    rule_reports.push(RuleEmitReport {
                        name: entry.rule.name.as_str().to_string(),
                        kind: String::from("SingleRecord"),
                        status: RuleEmitStatus::Unsupported {
                            reason: format!("{why:?}"),
                        },
                    });
                }
                Ok(qs) => match probe_rule_obligations(tools, qs).map_err(EmitError::Solver)? {
                    None => {
                        let base_cnt = entry.rule.helper_facts.len();
                        ready.push(ReadySingle {
                            rule: entry.rule,
                            holds: entry.holds,
                            obs: qs.clone(),
                            used_synth: false,
                            helper_count: base_cnt,
                        });
                    }
                    Some(sat_label) => {
                        deferred.push((entry, sat_label));
                    }
                },
            }
        }

        if !deferred.is_empty()
            && let Some(tmpl) = template_rule
        {
            let surviving_peers =
                houdini_fixpoint_ir(app, tools, tmpl, &rec_name, all_pool).map_err(EmitError::Solver)?;

            for (entry, sat_label) in deferred {
                let mut solved = false;
                if surviving_peers.iter().any(|(id, _)| *id == entry.idx) {
                    let peers: Vec<Expr> = surviving_peers
                        .iter()
                        .filter(|(id, _)| *id != entry.idx)
                        .map(|(_, e)| e.clone())
                        .collect();
                    if let Some(minimal) =
                        minimize_single_helpers_ir(app, tools, entry.rule, &rec_name, &entry.holds, peers)
                            .map_err(EmitError::Solver)?
                    {
                        let mut all_holds = Vec::with_capacity(minimal.len().saturating_add(1));
                        all_holds.push(entry.holds.clone());
                        all_holds.extend(minimal.iter().cloned());
                        let strengthened = conjoin_ir(&all_holds);
                        let synth_rule = Rule {
                            form: RuleForm::SingleRecord {
                                record: rec_name.clone(),
                                holds: strengthened.clone(),
                            },
                            ..entry.rule.clone()
                        };
                        if let Ok(qs) = obligations_for_rule(app, synth_rule) {
                            let cnt = entry.rule.helper_facts.len().saturating_add(minimal.len());
                            ready.push(ReadySingle {
                                rule: entry.rule,
                                holds: strengthened,
                                obs: qs,
                                used_synth: true,
                                helper_count: cnt,
                            });
                            solved = true;
                        }
                    }
                }
                if !solved && let Some(rec) = records_map.get(&rec_name).copied() {
                    let mut focus = BTreeSet::new();
                    referenced_fields_ir(&rec_name, &entry.holds, &mut focus);
                    let mut synth_pool: Vec<(usize, Expr)> = surviving_peers
                        .iter()
                        .filter(|(id, _)| *id != entry.idx)
                        .enumerate()
                        .map(|(i, (_, e))| (i, e.clone()))
                        .collect();
                    let offset = synth_pool.len();
                    for (i, cand) in candidate_status_helpers_ir(rec, &focus).into_iter().enumerate() {
                        synth_pool.push((offset.saturating_add(i), cand));
                    }
                    let surviving_synth = houdini_fixpoint_ir(app, tools, entry.rule, &rec_name, synth_pool)
                        .map_err(EmitError::Solver)?;
                    let helpers: Vec<Expr> = surviving_synth.into_iter().map(|(_, e)| e).collect();
                    if let Some(minimal) =
                        minimize_single_helpers_ir(app, tools, entry.rule, &rec_name, &entry.holds, helpers)
                            .map_err(EmitError::Solver)?
                    {
                        let mut all_holds = Vec::with_capacity(minimal.len().saturating_add(1));
                        all_holds.push(entry.holds.clone());
                        all_holds.extend(minimal.iter().cloned());
                        let strengthened = conjoin_ir(&all_holds);
                        let synth_rule = Rule {
                            form: RuleForm::SingleRecord {
                                record: rec_name.clone(),
                                holds: strengthened.clone(),
                            },
                            ..entry.rule.clone()
                        };
                        if let Ok(qs) = obligations_for_rule(app, synth_rule) {
                            let cnt = entry.rule.helper_facts.len().saturating_add(minimal.len());
                            ready.push(ReadySingle {
                                rule: entry.rule,
                                holds: strengthened,
                                obs: qs,
                                used_synth: true,
                                helper_count: cnt,
                            });
                            solved = true;
                        }
                    }
                }
                if !solved {
                    rule_reports.push(RuleEmitReport {
                        name: entry.rule.name.as_str().to_string(),
                        kind: String::from("SingleRecord"),
                        status: RuleEmitStatus::Counterexample { action: sat_label },
                    });
                }
            }
        }

        for item in ready {
            let rname = item.rule.name.as_str().to_string();
            let rident = lean_ident(&rname);
            let proved_results = at_once(&item.obs, |q| prove_obligation_and_emit(tools, q));
            let mut proved_obs = Vec::with_capacity(item.obs.len());
            let mut fail_status: Option<RuleEmitStatus> = None;
            for (q, res) in item.obs.iter().zip(proved_results) {
                match res {
                    Ok(ob) => proved_obs.push(ob),
                    Err(err) => {
                        fail_status = Some(RuleEmitStatus::SolverDidNotProve {
                            action: q.label.clone(),
                            detail: format!("{err:?}"),
                        });
                        break;
                    }
                }
            }
            if let Some(status) = fail_status {
                rule_reports.push(RuleEmitReport {
                    name: rname,
                    kind: String::from("SingleRecord"),
                    status,
                });
                continue;
            }
            proven_single_facts
                .entry(rec_name.clone())
                .or_default()
                .push(item.holds);
            let ob_count = proved_obs.len();
            let bytes: usize = proved_obs.iter().map(|o| o.proof_bytes).sum();
            total_obligations_proved = total_obligations_proved.saturating_add(ob_count);
            total_proof_bytes = total_proof_bytes.saturating_add(bytes);
            emit_rule_certificate(&mut lean, &rident, &proved_obs);
            proved_theorem_names.push(rident);
            rule_reports.push(RuleEmitReport {
                name: rname,
                kind: String::from("SingleRecord"),
                status: RuleEmitStatus::Proven {
                    obligations: ob_count,
                    used_synthesized_helper: item.used_synth,
                    helper_count: item.helper_count,
                    rust_checked: ob_count,
                },
            });
        }
    }

    // Prove Step, RecordLiveness, Policy, and CrossRecord rules via the same canonical translator.
    let progress_map: BTreeMap<Name, Result<Vec<String>, NoQuestion>> =
        progress_obligations_of(app, Asking::OnePerMove)
            .into_iter()
            .map(|ob| (ob.rule, ob.questions))
            .collect();

    for (rule, obs_res) in other_rules.into_iter().chain(cross_rules) {
        let rname = rule.name.as_str().to_string();
        let rident = lean_ident(&rname);
        let kind_str = String::from(rule_kind_label(&rule.form));

        let mut final_obs = match obs_res {
            Ok(qs) => qs,
            Err(why) => {
                rule_reports.push(RuleEmitReport {
                    name: rname,
                    kind: kind_str,
                    status: RuleEmitStatus::Unsupported {
                        reason: format!("{why:?}"),
                    },
                });
                continue;
            }
        };
        let mut used_synth = false;
        let mut helper_count = rule.helper_facts.len();

        let mut probe_fail = probe_rule_obligations(tools, &final_obs).map_err(EmitError::Solver)?;

        // For RecordLiveness rules that do not hold immediately, try status-timer progress obligations.
        if probe_fail.is_some()
            && matches!(rule.form, RuleForm::RecordLiveness { .. })
            && let Some(Ok(progress_qs)) = progress_map.get(&rule.name)
        {
            let named_progress: Vec<NamedQuestion> = progress_qs
                .iter()
                .enumerate()
                .map(|(i, q)| NamedQuestion {
                    label: format!("progress.{i}"),
                    question: q.clone(),
                })
                .collect();
            if probe_rule_obligations(tools, &named_progress)
                .map_err(EmitError::Solver)?
                .is_none()
            {
                final_obs = named_progress;
                probe_fail = None;
            }
        }

        // For CrossRecord rules that need single-record invariants on referenced tables, lift
        // already-proved SingleRecord facts (and scalar status helpers if needed) into `helper_facts`.
        if probe_fail.is_some()
            && let RuleForm::CrossRecord { holds } = &rule.form
        {
            let mut tables = BTreeSet::new();
            referenced_records_ir(holds, &mut tables);
            let mut lifted: Vec<HelperFact> = rule.helper_facts.clone();
            let mut added = 0_usize;
            for rec in &tables {
                if let Some(invs) = proven_single_facts.get(rec) {
                    for inv in invs {
                        added = added.saturating_add(1);
                        lifted.push(HelperFact {
                            name: rec.clone(),
                            holds: lift_to_table_fact(rec, inv),
                        });
                    }
                }
            }
            if added > 0 {
                let strengthened = Rule {
                    helper_facts: lifted.clone(),
                    ..rule.clone()
                };
                if let Ok(qs) = obligations_for_rule(app, strengthened)
                    && probe_rule_obligations(tools, &qs).map_err(EmitError::Solver)?.is_none()
                {
                    final_obs = qs;
                    probe_fail = None;
                    used_synth = true;
                    helper_count = lifted.len();
                }
            }
        }

        if let Some(sat_label) = probe_fail {
            rule_reports.push(RuleEmitReport {
                name: rname,
                kind: kind_str,
                status: RuleEmitStatus::Counterexample { action: sat_label },
            });
            continue;
        }

        let proved_results = at_once(&final_obs, |q| prove_obligation_and_emit(tools, q));
        let mut proved_obs = Vec::with_capacity(final_obs.len());
        let mut fail_status: Option<RuleEmitStatus> = None;
        for (q, res) in final_obs.iter().zip(proved_results) {
            match res {
                Ok(ob) => proved_obs.push(ob),
                Err(err) => {
                    fail_status = Some(RuleEmitStatus::SolverDidNotProve {
                        action: q.label.clone(),
                        detail: format!("{err:?}"),
                    });
                    break;
                }
            }
        }
        if let Some(status) = fail_status {
            rule_reports.push(RuleEmitReport {
                name: rname,
                kind: kind_str,
                status,
            });
            continue;
        }

        let ob_count = proved_obs.len();
        let bytes: usize = proved_obs.iter().map(|o| o.proof_bytes).sum();
        total_obligations_proved = total_obligations_proved.saturating_add(ob_count);
        total_proof_bytes = total_proof_bytes.saturating_add(bytes);
        emit_rule_certificate(&mut lean, &rident, &proved_obs);
        proved_theorem_names.push(rident);
        rule_reports.push(RuleEmitReport {
            name: rname,
            kind: kind_str,
            status: RuleEmitStatus::Proven {
                obligations: ob_count,
                used_synthesized_helper: used_synth,
                helper_count,
                rust_checked: ob_count,
            },
        });
    }

    rule_reports.sort_by_key(|report| app.rules.iter().position(|rule| rule.name.as_str() == report.name));
    push_line(&mut lean, &format!("end {module_name}"));
    push_blank(&mut lean);
    for thm in &proved_theorem_names {
        push_line(&mut lean, &format!("#print axioms {module_name}.{thm}"));
    }

    Ok(AppEmitReport {
        module_name: module_name.to_string(),
        lean_source: lean,
        rules: rule_reports,
        total_obligations_proved,
        total_proof_bytes,
    })
}
