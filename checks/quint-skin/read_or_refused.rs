//! `checks/49-quint-skin`, its last part (S-IR-02): a declaration whose meaning nothing reads is refused, so each one
//! the skin takes must change what it reads.
//!
//! The whole-form fixtures together hold every form a declaration may take. For each form of a record or app module, each
//! constructor of the library's marks, integrations, limits and follow-ons, and each literal a form holds, the fixture with
//! that thing gone, or with that literal changed, must read differently or be refused. One that reads the same is a
//! key the reader validates and throws away, and a mark or a form the fixture does not hold is one nothing tries.
//!
//! This reaches as far as what the skin reads: a key stored in the IR and read by nothing at run time passes it. An
//! edit this makes that no longer parses says nothing of the reader, so it stops this with exit 2. The script builds
//! this against v2's crates.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::thread;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_quint::forms::{constructor_of, list_items};
use temper_quint::generate::marked_part;
use temper_quint::library::TEXT as LIBRARY;
use temper_quint::lower_app::{APP_FORMS, RECORD_FORMS};
use temper_quint::program::{Program, TypeDeclared, walk};
use temper_quint::shape::in_marked_part;
use temper_quint::{Reason, Refusal, Reading, Source, SpecRead, builtin_names, builtin_tree, builtins, read_spec, write_generated};
use temper_quint_parser::{DeclarationKind, Definition, Expr, ExprKind, Span, parse};

/// The library's types each of whose constructors is a thing a declaration holds in a list.
const LISTED: [&str; 4] = ["Mark", "IntegrationDecl", "LimitDecl", "Follow"];
/// What an action's move is called apart from its name: its apply, which holds the follow-ons.
const APPLY: &str = "_apply";
/// The one form both kinds of module read.
const WIRE_NAMES: &str = "wire_names";

/// One change to the fixture's text, and what to call it.
struct Edit {
    what: String,
    span: Span,
    with: String,
}

fn main() -> ExitCode {
    let Some(fixtures) = std::env::args().nth(1) else {
        eprintln!("read-or-refused: needs the fixtures");
        return ExitCode::from(2);
    };
    match judge(Path::new(&fixtures)) {
        Ok(broken) if broken.is_empty() => ExitCode::SUCCESS,
        Ok(broken) => {
            for line in &broken {
                println!("read-or-refused: {line}");
            }
            ExitCode::FAILURE
        }
        Err(why) => {
            eprintln!("read-or-refused: {why}");
            ExitCode::from(2)
        }
    }
}

/// The whole-form fixtures, beside the fixtures' folder: the shop, which a frozen scenario runs byte for byte, and the
/// waits of `checks/49-status-timers`, which hold the form the shop has no room for, a timer on a status (decision 191
/// (p) item 4). Every form and constructor must be in one of them, and every change to each must read differently or be
/// refused.
const WHOLE_FORM: [&str; 2] = ["shop/shop.qnt", "../status-timers/waits.qnt"];

fn judge(fixtures: &Path) -> Result<Vec<String>, String> {
    let listed = constructors_listed()?;
    let mut seen = BTreeSet::new();
    let mut broken = Vec::new();
    for file in WHOLE_FORM {
        broken.extend(judge_one(&fixtures.join(file), &listed, &mut seen)?);
    }
    for form in RECORD_FORMS.iter().chain(APP_FORMS.iter()) {
        if !seen.contains(*form) {
            broken.push(format!("no whole-form fixture holds the form {form}, so nothing shows it is read"));
        }
    }
    for constructor in &listed {
        if !seen.contains(constructor) {
            broken.push(format!("no whole-form fixture holds {constructor}, so nothing shows it is read"));
        }
    }
    Ok(broken)
}

/// One whole-form fixture: each of its forms, items and literals changed in turn must read differently or be refused.
/// What it holds is added to `seen`.
fn judge_one(path: &Path, listed: &BTreeSet<String>, seen: &mut BTreeSet<String>) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let shown = path.display();
    let base = read_spec(&text, Reading::Fresh).map_err(|refusal| format!("the whole-form fixture {shown} is refused: {refusal:?}"))?;
    let spec = parse(&text).map_err(|e| format!("the whole-form fixture {shown} does not parse: {e:?}"))?;

    let mut edits = Vec::new();
    for module in &spec.modules {
        let marked = marked_part(&text, module.span).map_err(|refusal| format!("{refusal:?}"))?;
        let forms: &[&str] = if declares(module, "record") { &RECORD_FORMS } else { &APP_FORMS };
        for declaration in &module.declarations {
            let DeclarationKind::Definition(Definition::Operator(definition)) = &declaration.kind else {
                continue;
            };
            let Some(body) = &definition.body else {
                continue;
            };
            let name = definition.name.last().text;
            if in_marked_part(declaration, marked) {
                continue;
            }
            if forms.contains(&name) || name == WIRE_NAMES {
                seen.insert(name.to_string());
                // An empty list says what having no such form says.
                let says_something = list_items(body).is_none_or(|items| !items.is_empty());
                if says_something {
                    edits.push(Edit {
                        what: format!("{}: the form {name}", module.name.last().text),
                        span: declaration.span,
                        with: String::new(),
                    });
                }
                for item in list_items(body).unwrap_or_default() {
                    edits.push(remove_item(&text, module.name.last().text, name, item, listed, seen));
                }
                literals_of(&text, module.name.last().text, name, body, &mut edits)?;
            } else if name.ends_with(APPLY) {
                follow_ons_of(&text, module.name.last().text, name, body, listed, seen, &mut edits)?;
            }
        }
    }
    let mut broken = Vec::new();
    let told = try_every_edit(&text, &base, &edits)?;
    broken.extend(told.same);
    println!(
        "read-or-refused: {} changes to the whole-form fixture {shown}: {} read differently and {} are refused",
        edits.len(),
        told.differ,
        told.refused
    );
    if told.differ == 0 {
        broken.push(format!("no change to the whole-form fixture {shown} changed what it reads, so this read nothing"));
    }
    Ok(broken)
}

fn declares(module: &temper_quint_parser::Module<'_>, name: &str) -> bool {
    module.declarations.iter().any(|declaration| match &declaration.kind {
        DeclarationKind::Definition(Definition::Operator(definition)) => definition.name.last().text == name,
        _ => false,
    })
}

/// Every constructor of the types this holds to the fixture, read from the library that ships.
fn constructors_listed() -> Result<BTreeSet<String>, String> {
    let builtin = builtin_tree().map_err(|refusal| format!("the builtins: {refusal:?}"))?;
    let library = parse(LIBRARY).map_err(|e| format!("the library: {e:?}"))?;
    let names = builtin_names(&builtin);
    let is_builtin = |name: &str| names.contains(name) || builtins::is_builtin_form(name);
    let sources = [
        Source { text: builtins::SIGNATURES, spec: &builtin, is_library: true },
        Source { text: LIBRARY, spec: &library, is_library: true },
    ];
    let program = Program::index(&sources, &is_builtin).map_err(|refusal| format!("the library: {refusal:?}"))?;
    let module = program.module_named("temper").and_then(|index| program.module(index));
    let mut found = BTreeSet::new();
    for of in LISTED {
        let Some(TypeDeclared::Sum { variants, .. }) = module.and_then(|module| module.types.get(of)) else {
            return Err(format!("the library declares no sum {of}"));
        };
        found.extend(variants.iter().map(|variant| variant.label.text.to_string()));
    }
    Ok(found)
}

/// Takes one item out of its list, with the comma after it if it has one.
fn remove_item(
    text: &str,
    module: &str,
    form: &str,
    item: &Expr<'_>,
    listed: &BTreeSet<String>,
    seen: &mut BTreeSet<String>,
) -> Edit {
    let constructor = constructor_of(item).map(|(named, _)| named).filter(|named| listed.contains(*named));
    if let Some(constructor) = constructor {
        seen.insert(constructor.to_string());
    }
    let after = &text[item.span.end..];
    let spaces = after.len() - after.trim_start().len();
    let end = if after[spaces..].starts_with(',') { item.span.end + spaces + 1 } else { item.span.end };
    let shown = text.get(item.span.start..item.span.end).unwrap_or_default();
    Edit {
        what: format!("{module}: {form}: the item {}", shown.lines().next().unwrap_or_default()),
        span: Span { start: item.span.start, end },
        with: String::new(),
    }
}

/// Each literal a form holds, each changed to another of its kind that says something else.
fn literals_of<'a>(
    text: &str,
    module: &str,
    form: &str,
    body: &'a Expr<'a>,
    edits: &mut Vec<Edit>,
) -> Result<(), String> {
    let mut visit = |at: temper_quint::program::At<'_, 'a>| -> Result<(), Refusal> {
        let span = at.expr.span;
        let shown = text.get(span.start..span.end).unwrap_or_default();
        let change = match &at.expr.kind {
            ExprKind::Boolean(value) => Some((span, (!*value).to_string())),
            // No number starts with a zero but zero.
            ExprKind::Integer(_) if shown == "0" => Some((span, "1".to_string())),
            ExprKind::Integer(_) => Some((span, format!("{shown}1"))),
            ExprKind::Text(_) => Some((span, other_text(shown))),
            _ => None,
        };
        if let Some((span, with)) = change {
            edits.push(Edit { what: format!("{module}: {form}: the literal {shown}"), span, with });
        }
        Ok(())
    };
    walk(body, &mut Vec::new(), DepthLeft::of(RECURSION), &mut visit).map_err(|refusal| format!("{refusal:?}"))
}

/// Another literal text: a hash stays a hash, so it is refused for no other reason than being a different hash.
fn other_text(shown: &str) -> String {
    let inner = shown.trim_matches('"');
    let is_hash = inner.len() % 2 == 0 && !inner.is_empty() && inner.chars().all(|digit| digit.is_ascii_digit() || ('a'..='f').contains(&digit));
    if is_hash {
        let swapped = if inner.starts_with('0') { '1' } else { '0' };
        return format!("\"{swapped}{}\"", &inner[1..]);
    }
    format!("\"{inner}x\"")
}

/// Each follow-on an apply lists, taken out.
fn follow_ons_of<'a>(
    text: &str,
    module: &str,
    apply: &str,
    body: &'a Expr<'a>,
    listed: &BTreeSet<String>,
    seen: &mut BTreeSet<String>,
    edits: &mut Vec<Edit>,
) -> Result<(), String> {
    let mut visit = |at: temper_quint::program::At<'_, 'a>| -> Result<(), Refusal> {
        if let ExprKind::List(items) = &at.expr.kind {
            for item in items {
                if constructor_of(item).is_some_and(|(named, _)| listed.contains(named)) {
                    edits.push(remove_item(text, module, apply, item, listed, seen));
                }
            }
        }
        Ok(())
    };
    walk(body, &mut Vec::new(), DepthLeft::of(RECURSION), &mut visit).map_err(|refusal| format!("{refusal:?}"))
}

#[derive(Default)]
struct Told {
    differ: usize,
    refused: usize,
    same: Vec<String>,
}

/// Reads the fixture under each edit, a few at a time, since each reads the library again.
fn try_every_edit(text: &str, base: &SpecRead, edits: &[Edit]) -> Result<Told, String> {
    let jobs = thread::available_parallelism().map_or(1, |count| count.get()).clamp(1, 8);
    let chunk = edits.len().div_ceil(jobs).max(1);
    let answers: Vec<Result<Told, String>> = thread::scope(|scope| {
        let workers: Vec<_> = edits
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    let mut told = Told::default();
                    for edit in part {
                        try_one(text, base, edit, &mut told)?;
                    }
                    Ok(told)
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap_or_else(|_| Err("a worker stopped".to_string())))
            .collect()
    });
    let mut told = Told::default();
    for answer in answers {
        let answer = answer?;
        told.differ += answer.differ;
        told.refused += answer.refused;
        told.same.extend(answer.same);
    }
    Ok(told)
}

fn try_one(text: &str, base: &SpecRead, edit: &Edit, told: &mut Told) -> Result<(), String> {
    let edited = format!("{}{}{}", &text[..edit.span.start], edit.with, &text[edit.span.end..]);
    let refused = |refusal: Refusal, told: &mut Told| -> Result<(), String> {
        if matches!(refusal.reason, Reason::Parse(_)) {
            return Err(format!("{}: this edit no longer parses, so it says nothing: {refusal:?}", edit.what));
        }
        told.refused += 1;
        Ok(())
    };
    let written = match write_generated(&edited) {
        Ok(written) => written,
        Err(refusal) => return refused(refusal, told),
    };
    match read_spec(&written, Reading::Fresh) {
        Ok(read) if read == *base => {
            told.same.push(format!("{}: the fixture reads the same with or without it, so nothing reads it", edit.what));
            Ok(())
        }
        Ok(_) => {
            told.differ += 1;
            Ok(())
        }
        Err(refusal) => refused(refusal, told),
    }
}
