//! What proves and builds a module (S-MODULE-08, S-MODULE-03): Verus over the exact source a bundle holds, against a
//! specification generated from its contract, and then the one pinned rustc over that same source, with the generated
//! glue around it and no dependency but the macro that erases what only Verus reads. Each is written here as text around
//! the author's text, so nothing an author writes reaches past [`module_source_refusal`]'s rules, and rustc's own linker
//! makes the component from the interface generated here, so admission holds no compiled module and reads none back.
//!
//! The author writes `pub fn call(input: Input) -> Option<Answer>` with the proofs it needs, and sees `Input`,
//! `Answer`, `String`, `Vec` and `debug_message`, and, as opaque, each function of f64's and f32's its source calls
//! (Sesh, decision 175; [`crate::opaque_std`]) and each function and type of core's and alloc's it calls or uses, by the
//! stand-in the pinned Verus declares for it (Sesh, decision 197 (a); [`crate::opaque_core`]). It is `Input` and `Answer` that come from the contract. The author of a
//! calling module sees `egress_call(request: EgressRequest) -> EgressReply` too, the egress adapter's one call function (S-MODULE-11),
//! whose request names one of the destinations its contract declares as an `EgressDestination`, and whose reply, answered,
//! failed, refused or unknown, Verus takes as any value of its type, so every arm is proved (S-MODULE-08).
//!
//! A module is built with Rust's standard library for `wasm32-unknown-unknown`, inside the engine, with nothing handed in
//! but its one import (Sesh, decision 191 (o): "On modules, yes, so let's do it"), and a calling module the egress adapter's one call
//! function besides: that target's standard library reaches no host, so its clock and its randomness stop the call where
//! they would, and what keeps a module from I/O is that nothing outside it is given, as well as the rules its source is
//! held to.

use std::collections::{BTreeMap, BTreeSet};

use temper_check::gate::{Judged, ModuleStepFailed, ModuleTools, PrecomputedLast, SeedRunner};
use temper_check::obligation::module_spec::{rust_name, verus_spec_of};
use temper_io::{
    ScratchDir, at_once, make_directories, read_bytes, run_verus_driver, run_with_input, write_durably, write_text,
};
use temper_ir::built_from;
use temper_ir::errors::{LimitReached, SeedStepError};
use temper_ir::hash::{Hash, bytes_of_hex, sha256};
use temper_ir::kinds::App;
use temper_ir::kinds::module::{ModuleContract, ModuleForm};
use temper_ir::limits::{
    Count, DepthLeft, MODULE_FLAT_PARAMETERS, MODULE_TOOL_SAID_CHARACTERS, MODULE_VERUS_RUNS, RECURSION,
};
use temper_ir::values::{Name, Type};
use temper_ir::verdict_record::PinnedTool;

use crate::opaque_core::{StandIn, asked_in, stand_ins_text};
use crate::opaque_std::{Opaque, named_by, proof_text};
use crate::solvers::Tools;
use crate::vacuity::vacuity_with;

/// What an author's source may not name, whatever else it does: each is a way to have Verus trust what it did not prove,
/// or to reach past the module's one import. The egress adapter's function and the stand-ins of f64's and
/// f32's functions, and of core's and alloc's, sit in generated text. So is any name that starts `assume_` or `external_`, as `checks/42-no-escapes` holds kernel code.
const TRUST_ESCAPES: &[&str] = &[
    "assume",
    "admit",
    "axiom",
    "external",
    "verifier",
    "verus",
    "unsafe",
    "extern",
    "asm",
    "global_asm",
    "macro_rules",
    "include",
    "include_str",
    "include_bytes",
    "env",
    "option_env",
    "concat_idents",
];

/// What an author's source may not call, each a macro of where it is built: Verus reads a source for the host, in its
/// proof file, and rustc builds it for wasm32, in another file, at another line, under another crate's name, so a branch
/// on one has Verus prove a branch a node need not run (finding 219). As names they are free, a variable may be `line`,
/// but no `use` item may name one, so none is called under another name.
const PLACE_MACROS: [&str; 5] = ["cfg", "line", "column", "file", "module_path"];

/// Each word and each mark of punctuation an author wrote, in order, past its comments and its literals, or why it does
/// not read as Rust's tokens: a word as its name, a raw identifier as its plain one, and a mark as its one character, so
/// `::` is two. A literal and the space between them are none.
fn lexemes_of(source: &str) -> Result<Vec<String>, ModuleStepFailed> {
    let mut words = Vec::new();
    let mut opened: u64 = 0;
    let mut rest = source.as_bytes();
    while let Some(&byte) = rest.first() {
        let length = if rest.starts_with(b"//") {
            rest.iter().position(|one| *one == b'\n').unwrap_or(rest.len())
        } else if rest.starts_with(b"/*") {
            end_of_block_comment(rest)?
        } else if byte == b'"' {
            end_of_string(rest)?
        } else if let Some(length) = raw_string_length(rest) {
            length?
        } else if byte == b'\'' {
            end_of_char_or_lifetime(rest)
        } else if is_word_byte(byte) {
            let name = rest.strip_prefix(b"r#").unwrap_or(rest);
            let length = name.iter().take_while(|one| is_word_byte(**one)).count();
            let word = name.get(..length).unwrap_or_default();
            words.push(String::from_utf8_lossy(word).into_owned());
            rest.len().saturating_sub(name.len()).saturating_add(length)
        } else if byte == b'#' {
            return Err(ModuleStepFailed::Source(
                "it holds an attribute, and generated text alone may",
            ));
        } else {
            if byte.is_ascii_punctuation() {
                words.push(char::from(byte).to_string());
            }
            match byte {
                b'{' | b'(' | b'[' => opened = opened.saturating_add(1),
                b'}' | b')' | b']' => {
                    opened = opened.checked_sub(1).ok_or(ModuleStepFailed::Source(
                        "it closes more than it opens, so it could write past its own place",
                    ))?;
                }
                _ => {}
            }
            1
        };
        rest = rest.get(length..).unwrap_or_default();
    }
    if opened != 0 {
        return Err(ModuleStepFailed::Source(
            "it opens more than it closes, so it could swallow what is generated after it",
        ));
    }
    Ok(words)
}

const fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

/// A block comment's length. They nest.
fn end_of_block_comment(rest: &[u8]) -> Result<usize, ModuleStepFailed> {
    let mut opened: u64 = 0;
    let mut left = rest;
    loop {
        if let Some(after) = left.strip_prefix(b"/*") {
            opened = opened.saturating_add(1);
            left = after;
        } else if let Some(after) = left.strip_prefix(b"*/") {
            opened = opened.saturating_sub(1);
            left = after;
            if opened == 0 {
                return Ok(rest.len().saturating_sub(left.len()));
            }
        } else {
            left = left
                .get(1..)
                .ok_or(ModuleStepFailed::Source("a comment does not end"))?;
        }
    }
}

/// A string's length, from its opening quote.
fn end_of_string(rest: &[u8]) -> Result<usize, ModuleStepFailed> {
    let mut left = rest.get(1..).unwrap_or_default();
    loop {
        if let Some(after) = left.strip_prefix(b"\\") {
            left = after.get(1..).unwrap_or_default();
        } else if let Some(after) = left.strip_prefix(b"\"") {
            return Ok(rest.len().saturating_sub(after.len()));
        } else {
            left = left.get(1..).ok_or(ModuleStepFailed::Source("a string does not end"))?;
        }
    }
}

/// A raw string's length, if one starts here, as `r"`, `r#"`, `br"` or `cr"` and so on.
fn raw_string_length(rest: &[u8]) -> Option<Result<usize, ModuleStepFailed>> {
    let prefix = [b"r".as_slice(), b"br".as_slice(), b"cr".as_slice()]
        .into_iter()
        .find(|one| rest.starts_with(one))?;
    let after = rest.get(prefix.len()..)?;
    let hashes = after.iter().take_while(|one| **one == b'#').count();
    if after.get(hashes) != Some(&b'"') {
        return None;
    }
    let opening = prefix.len().saturating_add(hashes).saturating_add(1);
    let body = rest.get(opening..)?;
    let mut closing = vec![b'"'];
    closing.extend(core::iter::repeat_n(b'#', hashes));
    let found = body.windows(closing.len()).position(|one| one == closing.as_slice());
    Some(match found {
        Some(end) => Ok(opening.saturating_add(end).saturating_add(closing.len())),
        None => Err(ModuleStepFailed::Source("a raw string does not end")),
    })
}

/// How far to skip for a char literal, or just its quote for a lifetime, whose name is then read as a word.
fn end_of_char_or_lifetime(rest: &[u8]) -> usize {
    let after = rest.get(1..).unwrap_or_default();
    if let Some(escaped) = after.strip_prefix(b"\\") {
        // Past what it escapes, which may be a quote, to the quote that ends the literal.
        let tail = escaped.get(1..).unwrap_or_default();
        let closing = tail.iter().position(|one| *one == b'\'').unwrap_or(tail.len());
        let left = tail.get(closing..).unwrap_or_default();
        return rest.len().saturating_sub(left.len()).saturating_add(1);
    }
    let text = core::str::from_utf8(after).unwrap_or_default();
    let closed = text
        .chars()
        .next()
        .filter(|one| text.get(one.len_utf8()..).is_some_and(|tail| tail.starts_with('\'')));
    let closing = closed.and_then(|one| text.get(one.len_utf8()..));
    closing.map_or(1, |tail| rest.len().saturating_sub(tail.len()).saturating_add(1))
}

/// Why this source is refused before anything runs over it, if it is: no assume, admit, external_body or other trust
/// escape in module source (S-MODULE-08).
pub fn module_source_refusal(source: &str) -> Option<ModuleStepFailed> {
    let lexemes = match lexemes_of(source) {
        Ok(lexemes) => lexemes,
        Err(why) => return Some(why),
    };
    // Each word an author wrote, past its comments and its literals, a raw identifier as its plain name, and each mark.
    let words: BTreeSet<&str> = lexemes.iter().map(String::as_str).collect();
    if let Some(escape) = TRUST_ESCAPES.iter().find(|word| words.contains(*word)) {
        return Some(ModuleStepFailed::Names(escape));
    }
    let called = (0..lexemes.len()).find_map(|at| match lexemes.get(at..)? {
        [called, bang, open, ..] if bang == "!" && ["(", "[", "{"].contains(&open.as_str()) => {
            PLACE_MACROS.iter().copied().find(|one| *one == called.as_str())
        }
        _ => None,
    });
    // And under another name: any of them named in a `use` item, from its `use` to its `;` (`use core::line as here;`).
    let renamed = lexemes.split(|one| one == ";").find_map(|item| {
        let from = item.iter().position(|one| one == "use")?;
        let mut named = item.get(from..)?.iter();
        named.find_map(|one| PLACE_MACROS.iter().copied().find(|place| *place == one.as_str()))
    });
    if let Some(called) = called.or(renamed) {
        return Some(ModuleStepFailed::Names(called));
    }
    let starts = TRUST_PREFIXES
        .iter()
        .find(|start| words.iter().any(|word| word.starts_with(**start)))?;
    Some(ModuleStepFailed::Names(starts))
}

/// How a name an author's source may not hold starts: `assume_specification`, `external_body`,
/// `external_type_specification` and the like, each a way to have Verus trust what it did not prove, as a stand-in with
/// an `ensures` a source writes of a function of core's would be (the 197 (a) review).
const TRUST_PREFIXES: &[&str] = &["assume_", "external_"];

/// Each function of f64's and f32's this source calls, each as opaque (decision 175), or why the source is refused
/// before anything runs.
fn opaque_named(source: &str) -> Result<Vec<Opaque>, ModuleStepFailed> {
    if let Some(why) = module_source_refusal(source) {
        return Err(why);
    }
    Ok(named_by(&lexemes_of(source)?))
}

/// What a verdict says this module trusts and does not prove: a line for each function of f64's and f32's its source
/// calls (Sesh, decision 175), and none for a source that is refused or names none.
pub fn trusted_lines(contract: &ModuleContract, source: &str) -> Vec<String> {
    let module = contract.name.as_str();
    let named = opaque_named(source).unwrap_or_default();
    named
        .iter()
        .map(|one| {
            format!(
                "module {module} calls {}, opaque and not proved: {}",
                one.path,
                one.why()
            )
        })
        .collect()
}

// ---- the types a contract declares, as Rust's and as the component's ----

/// One type of a contract as the generated text holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Shape {
    Bool,
    Signed,
    Unsigned,
    Byte,
    Text,
    List(Box<Shape>),
    Pair(Box<Shape>, Box<Shape>),
    Optional(Box<Shape>),
    Record(String),
    Sum(String),
}

/// A record or a sum the generated text declares.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Declared {
    Record {
        name: String,
        fields: Vec<(String, Shape)>,
    },
    Sum {
        name: String,
        cases: Vec<(String, Option<Shape>)>,
    },
}

/// A declared name as a label of the interface: the module host's own table (`temper_wasm::values::label_of`), which this
/// crate can't link.
fn label_of(name: &str) -> String {
    let mut label = String::new();
    let mut after_lower = false;
    for letter in name.chars() {
        if letter == '_' {
            label.push('-');
        } else {
            if after_lower && letter.is_ascii_uppercase() {
                label.push('-');
            }
            label.push(letter.to_ascii_lowercase());
        }
        after_lower = letter.is_ascii_lowercase() || letter.is_ascii_digit();
    }
    label
}

/// The Rust name of what `path` declares: `Input`, `Input_says`.
fn declared_name(path: &[&str]) -> String {
    path.join("_")
}

fn shape_of(
    ty: &Type,
    path: &[&str],
    answer: bool,
    declared: &mut Vec<Declared>,
    depth: DepthLeft,
) -> Result<Shape, ModuleStepFailed> {
    let below = depth.deeper()?;
    let nested = |name: &str| {
        let mut longer = path.to_vec();
        longer.push(name);
        longer.iter().map(ToString::to_string).collect::<Vec<String>>()
    };
    Ok(match ty {
        Type::Bool => Shape::Bool,
        Type::Int | Type::Time => Shape::Signed,
        Type::Milliseconds => Shape::Unsigned,
        Type::Text | Type::Id(_) | Type::ForeignId(_) | Type::User => Shape::Text,
        Type::Bytes => Shape::List(Box::new(Shape::Byte)),
        Type::Blob | Type::Principal if answer => {
            return Err(ModuleStepFailed::NoForm(
                "its answer holds a blob or a principal, which only the kernel makes".to_string(),
            ));
        }
        Type::Blob => {
            let name = "Blob".to_string();
            let fields = vec![
                ("hash".to_string(), Shape::List(Box::new(Shape::Byte))),
                ("size".to_string(), Shape::Unsigned),
            ];
            declare(
                declared,
                Declared::Record {
                    name: name.clone(),
                    fields,
                },
            );
            Shape::Record(name)
        }
        Type::Principal => {
            let name = "Principal".to_string();
            let held = || Shape::Optional(Box::new(Shape::Text));
            let fields = vec![
                ("acting_for".to_string(), held()),
                ("agent_kind".to_string(), held()),
                ("id".to_string(), Shape::Text),
                ("kind".to_string(), Shape::Text),
            ];
            declare(
                declared,
                Declared::Record {
                    name: name.clone(),
                    fields,
                },
            );
            Shape::Record(name)
        }
        Type::Record(fields) => {
            let mut held = Vec::new();
            for (field, field_type) in fields.iter() {
                let within = nested(field.as_str());
                let within: Vec<&str> = within.iter().map(String::as_str).collect();
                held.push((
                    field.as_str().to_string(),
                    shape_of(field_type, &within, answer, declared, below.child())?,
                ));
            }
            let name = declared_name(path);
            declare(
                declared,
                Declared::Record {
                    name: name.clone(),
                    fields: held,
                },
            );
            Shape::Record(name)
        }
        Type::List(item) | Type::Set(item) => {
            let within = nested("item");
            let within: Vec<&str> = within.iter().map(String::as_str).collect();
            Shape::List(Box::new(shape_of(item, &within, answer, declared, below.child())?))
        }
        Type::Map(key, value) => {
            let (of_key, of_value) = (nested("key"), nested("value"));
            let of_key: Vec<&str> = of_key.iter().map(String::as_str).collect();
            let of_value: Vec<&str> = of_value.iter().map(String::as_str).collect();
            Shape::List(Box::new(Shape::Pair(
                Box::new(shape_of(key, &of_key, answer, declared, below.child())?),
                Box::new(shape_of(value, &of_value, answer, declared, below.child())?),
            )))
        }
        Type::Sum(variants) => {
            let mut cases = Vec::new();
            for (variant, payload) in variants.iter() {
                let within = nested(variant.as_str());
                let within: Vec<&str> = within.iter().map(String::as_str).collect();
                let payload = payload
                    .as_ref()
                    .map(|payload| shape_of(payload, &within, answer, declared, below.child()))
                    .transpose()?;
                cases.push((variant.as_str().to_string(), payload));
            }
            let name = declared_name(path);
            declare(
                declared,
                Declared::Sum {
                    name: name.clone(),
                    cases,
                },
            );
            Shape::Sum(name)
        }
    })
}

fn declare(declared: &mut Vec<Declared>, one: Declared) {
    if !declared.contains(&one) {
        declared.push(one);
    }
}

fn rust_of(shape: &Shape, depth: DepthLeft) -> Result<String, LimitReached> {
    let below = depth.deeper()?;
    Ok(match shape {
        Shape::Bool => "bool".to_string(),
        Shape::Signed => "i64".to_string(),
        Shape::Unsigned => "u64".to_string(),
        Shape::Byte => "u8".to_string(),
        Shape::Text => "String".to_string(),
        Shape::List(item) => format!("Vec<{}>", rust_of(item, below.child())?),
        Shape::Pair(one, other) => format!("({}, {})", rust_of(one, below.child())?, rust_of(other, below.child())?),
        Shape::Optional(held) => format!("Option<{}>", rust_of(held, below.child())?),
        Shape::Record(name) | Shape::Sum(name) => name.clone(),
    })
}

/// A whole type of a contract as Rust's: a shape is never deeper than the contract it was read from.
fn rust_type(shape: &Shape) -> Result<String, LimitReached> {
    rust_of(shape, DepthLeft::of(RECURSION))
}

/// A name as the interface language spells any name, even one of its own words.
fn wit_name(name: &str) -> String {
    format!("%{}", label_of(name))
}

fn wit_of(shape: &Shape, depth: DepthLeft) -> Result<String, LimitReached> {
    let below = depth.deeper()?;
    Ok(match shape {
        Shape::Bool => "bool".to_string(),
        Shape::Signed => "s64".to_string(),
        Shape::Unsigned => "u64".to_string(),
        Shape::Byte => "u8".to_string(),
        Shape::Text => "string".to_string(),
        Shape::List(item) => format!("list<{}>", wit_of(item, below.child())?),
        Shape::Pair(one, other) => format!(
            "tuple<{}, {}>",
            wit_of(one, below.child())?,
            wit_of(other, below.child())?
        ),
        Shape::Optional(held) => format!("option<{}>", wit_of(held, below.child())?),
        Shape::Record(name) | Shape::Sum(name) => wit_name(name),
    })
}

/// A whole type of a contract as the interface language's.
fn wit_type(shape: &Shape) -> Result<String, LimitReached> {
    wit_of(shape, DepthLeft::of(RECURSION))
}

/// What the generated text is made from: the contract's two types and all they declare.
#[derive(Debug)]
struct Interface {
    input: Shape,
    answer: Shape,
    declared: Vec<Declared>,
    /// A calling module imports the egress adapter's one call function, whose types `declared` holds.
    calls: bool,
}

/// The egress adapter's one call function's types, the kernel's one form for every calling module with only its destinations
/// taken from its contract, as `temper_wasm::egress` reads them. No contract's own type can be named so, since each is
/// named from `Input` or `Answer`.
fn egress_types(destinations: &[Name]) -> Vec<Declared> {
    let no_payload = |cases: &[&str]| cases.iter().map(|case| (case.to_string(), None)).collect();
    vec![
        Declared::Sum {
            name: "EgressDestination".to_string(),
            cases: destinations
                .iter()
                .map(|one| (one.as_str().to_string(), None))
                .collect(),
        },
        Declared::Sum {
            name: "EgressMethod".to_string(),
            cases: no_payload(&["Get", "Head", "Post", "Put", "Patch", "Delete"]),
        },
        Declared::Record {
            name: "EgressRequest".to_string(),
            fields: vec![
                ("destination".to_string(), Shape::Sum("EgressDestination".to_string())),
                ("method".to_string(), Shape::Sum("EgressMethod".to_string())),
                ("path".to_string(), Shape::Text),
                (
                    "headers".to_string(),
                    Shape::List(Box::new(Shape::Pair(Box::new(Shape::Text), Box::new(Shape::Text)))),
                ),
                ("body".to_string(), Shape::List(Box::new(Shape::Byte))),
            ],
        },
        Declared::Record {
            name: "EgressAnswer".to_string(),
            fields: vec![
                ("status".to_string(), Shape::Unsigned),
                (
                    "headers".to_string(),
                    Shape::List(Box::new(Shape::Pair(Box::new(Shape::Text), Box::new(Shape::Text)))),
                ),
                ("body".to_string(), Shape::List(Box::new(Shape::Byte))),
            ],
        },
        // An answer whose headers and body are longer than a journal holds of one reply: its status and how many bytes.
        Declared::Record {
            name: "EgressTooLarge".to_string(),
            fields: vec![
                ("status".to_string(), Shape::Unsigned),
                ("bytes".to_string(), Shape::Unsigned),
            ],
        },
        // The fifth case comes last, so a module built before it was a case keeps its four where they were, and the host
        // hands it a reply too large as `Failed` (`temper_wasm::egress::ReplyForm`).
        Declared::Sum {
            name: "EgressReply".to_string(),
            cases: vec![
                ("Answered".to_string(), Some(Shape::Record("EgressAnswer".to_string()))),
                ("Failed".to_string(), Some(Shape::Unsigned)),
                ("Refused".to_string(), None),
                ("Unknown".to_string(), None),
                (
                    TOO_LARGE_CASE.to_string(),
                    Some(Shape::Record("EgressTooLarge".to_string())),
                ),
            ],
        },
    ]
}

impl Interface {
    fn of(contract: &ModuleContract) -> Result<Interface, ModuleStepFailed> {
        let mut declared = Vec::new();
        let calls = match &contract.form {
            // Middleware is pure as a module: it calls nothing, and what it makes the kernel sends.
            ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => false,
            ModuleForm::Calling { destinations } => {
                if destinations.is_empty() {
                    return Err(ModuleStepFailed::NoForm(
                        "a calling module declares no destination to call".to_string(),
                    ));
                }
                declared.extend(egress_types(destinations));
                true
            }
        };
        let input = shape_of(
            &contract.input,
            &["Input"],
            false,
            &mut declared,
            DepthLeft::of(RECURSION),
        )?;
        let answer = shape_of(
            &contract.answer,
            &["Answer"],
            true,
            &mut declared,
            DepthLeft::of(RECURSION),
        )?;
        Ok(Interface {
            input,
            answer,
            declared,
            calls,
        })
    }

    /// The Rust declarations, the same in what Verus proves and what rustc builds.
    fn rust_types(&self) -> Result<String, LimitReached> {
        let mut text = String::new();
        for one in &self.declared {
            match one {
                Declared::Record { name, fields } => {
                    text.push_str(&format!("pub struct {name} {{\n"));
                    for (field, shape) in fields {
                        text.push_str(&format!("    pub {}: {},\n", rust_name(field), rust_type(shape)?));
                    }
                    text.push_str("}\n");
                }
                Declared::Sum { name, cases } => {
                    text.push_str(&format!("pub enum {name} {{\n"));
                    for (case, payload) in cases {
                        match payload {
                            Some(shape) => text.push_str(&format!("    {}({}),\n", rust_name(case), rust_type(shape)?)),
                            None => text.push_str(&format!("    {},\n", rust_name(case))),
                        }
                    }
                    text.push_str("}\n");
                }
            }
        }
        for (alias, shape) in [("Input", &self.input), ("Answer", &self.answer)] {
            let declares_it = matches!(shape, Shape::Record(name) | Shape::Sum(name) if name == alias);
            if !declares_it {
                text.push_str(&format!("pub type {alias} = {};\n", rust_type(shape)?));
            }
        }
        Ok(text)
    }

    /// `call: func(input: I) -> option<A>`, as `temper_wasm` calls it, in the language rustc's linker reads.
    fn wit(&self) -> Result<String, LimitReached> {
        let mut text = String::from("package temper:module;\nworld module {\n");
        text.push_str("  import debug-message: func(message: list<u8>) -> bool;\n");
        for one in &self.declared {
            match one {
                Declared::Record { name, fields } => {
                    let mut held = Vec::new();
                    for (field, shape) in fields {
                        held.push(format!("{}: {}", wit_name(field), wit_type(shape)?));
                    }
                    text.push_str(&format!("  record {} {{ {} }}\n", wit_name(name), held.join(", ")));
                }
                Declared::Sum { name, cases } => {
                    let mut held = Vec::new();
                    for (case, payload) in cases {
                        held.push(match payload {
                            Some(shape) => format!("{}({})", wit_name(case), wit_type(shape)?),
                            None => wit_name(case),
                        });
                    }
                    text.push_str(&format!("  variant {} {{ {} }}\n", wit_name(name), held.join(", ")));
                }
            }
        }
        if self.calls {
            text.push_str("  import egress-call: func(request: %egress-request) -> %egress-reply;\n");
        }
        text.push_str(&format!(
            "  export call: func(input: {}) -> option<{}>;\n}}\n",
            wit_type(&self.input)?,
            wit_type(&self.answer)?
        ));
        Ok(text)
    }

    /// Each type's crossing of the component's boundary, in the canonical ABI's layout and flattening.
    fn crossings(&self) -> Result<String, LimitReached> {
        let mut text = String::new();
        for one in &self.declared {
            match one {
                Declared::Record { name, fields } => text.push_str(&record_crossing(name, fields)?),
                Declared::Sum { name, cases } => text.push_str(&sum_crossing(name, cases)?),
            }
        }
        Ok(text)
    }

    /// The function the component's `call` lifts: its input as the ABI hands it, the author's function, and its answer
    /// where the ABI looks for it. An input of more than 16 flat values comes by a pointer.
    fn export(&self) -> Result<String, LimitReached> {
        let input = rust_type(&self.input)?;
        let flat = flat_types(&self.input, &self.declared, DepthLeft::of(RECURSION))?;
        let too_many =
            u64::try_from(flat.len()).map_or(true, |count| MODULE_FLAT_PARAMETERS.within(Count(count)).is_err());
        let (parameters, read) = if too_many {
            ("at: *const u8".to_string(), format!("<{input} as Crosses>::load(at)"))
        } else {
            let parameters: Vec<String> = flat
                .iter()
                .enumerate()
                .map(|(at, one)| format!("a{at}: {one}"))
                .collect();
            let widened: Vec<String> = flat
                .iter()
                .enumerate()
                .map(|(at, one)| match *one {
                    "i32" => format!("a{at} as u32 as u64"),
                    _ => format!("a{at} as u64"),
                })
                .collect();
            (
                parameters.join(", "),
                format!("<{input} as Crosses>::from_flat(&[{}])", widened.join(", ")),
            )
        };
        Ok(format!(
            r#"#[unsafe(export_name = "call")]
pub unsafe extern "C" fn the_call({parameters}) -> *mut u8 {{
    unsafe {{
        let input = {read};
        let answer: Option<Answer> = module_source::call(input);
        let at = take_room(<Option<Answer> as Crosses>::SIZE, <Option<Answer> as Crosses>::ALIGN);
        answer.store(at);
        at
    }}
}}
"#
        ))
    }
}

fn flat_types(shape: &Shape, declared: &[Declared], depth: DepthLeft) -> Result<Vec<&'static str>, LimitReached> {
    let below = depth.deeper()?;
    Ok(match shape {
        Shape::Bool | Shape::Byte => vec!["i32"],
        Shape::Signed | Shape::Unsigned => vec!["i64"],
        Shape::Text | Shape::List(_) => vec!["i32", "i32"],
        Shape::Pair(one, other) => {
            let mut flat = flat_types(one, declared, below.child())?;
            flat.extend(flat_types(other, declared, below.child())?);
            flat
        }
        Shape::Optional(held) => {
            let mut flat = flat_types(held, declared, below.child())?;
            flat.insert(0, "i32");
            flat
        }
        Shape::Record(name) | Shape::Sum(name) => {
            let found = declared.iter().find(|one| match one {
                Declared::Record { name: held, .. } | Declared::Sum { name: held, .. } => held == name,
            });
            match found {
                Some(Declared::Record { fields, .. }) => {
                    let mut flat = Vec::new();
                    for (_, field) in fields {
                        flat.extend(flat_types(field, declared, below.child())?);
                    }
                    flat
                }
                Some(Declared::Sum { cases, .. }) => {
                    let mut joined: Vec<&'static str> = Vec::new();
                    for payload in cases.iter().filter_map(|(_, payload)| payload.as_ref()) {
                        for (at, one) in flat_types(payload, declared, below.child())?.into_iter().enumerate() {
                            match joined.get_mut(at) {
                                Some(held) if *held != one => *held = "i64",
                                Some(_) => {}
                                None => joined.push(one),
                            }
                        }
                    }
                    joined.insert(0, "i32");
                    joined
                }
                None => Vec::new(),
            }
        }
    })
}

/// `Crosses` for a record: its fields in the order the IR's record holds them.
fn record_crossing(name: &str, fields: &[(String, Shape)]) -> Result<String, LimitReached> {
    let mut flat = Vec::new();
    for (_, shape) in fields {
        flat.push(format!("<{} as Crosses>::FLAT", rust_type(shape)?));
    }
    let mut align = "1".to_string();
    let mut size = "0".to_string();
    for (_, shape) in fields {
        let ty = rust_type(shape)?;
        align = format!("largest({align}, <{ty} as Crosses>::ALIGN)");
        size = format!("aligned({size}, <{ty} as Crosses>::ALIGN) + <{ty} as Crosses>::SIZE");
    }
    let mut from_flat = String::from("let mut at = 0;\n");
    let mut load = String::from("let mut offset = 0;\n");
    let mut store = String::from("let mut offset = 0;\n");
    let mut made = Vec::new();
    for (index, (field, shape)) in fields.iter().enumerate() {
        let ty = rust_type(shape)?;
        let field = rust_name(field);
        from_flat.push_str(&format!(
            "let f{index} = <{ty} as Crosses>::from_flat(&flat[at..]); at += <{ty} as Crosses>::FLAT;\n"
        ));
        load.push_str(&format!(
            "offset = aligned(offset, <{ty} as Crosses>::ALIGN); let f{index} = <{ty} as Crosses>::load(from.add(offset)); offset += <{ty} as Crosses>::SIZE;\n"
        ));
        store.push_str(&format!(
            "offset = aligned(offset, <{ty} as Crosses>::ALIGN); self.{field}.store(to.add(offset)); offset += <{ty} as Crosses>::SIZE;\n"
        ));
        made.push(format!("{field}: f{index}"));
    }
    let flat = if flat.is_empty() {
        "0".to_string()
    } else {
        flat.join(" + ")
    };
    let made = made.join(", ");
    Ok(format!(
        r#"impl Crosses for {name} {{
    const FLAT: usize = {flat};
    const ALIGN: usize = {align};
    const SIZE: usize = aligned({size}, Self::ALIGN);
    unsafe fn from_flat(flat: &[u64]) -> Self {{ unsafe {{ {from_flat} let _ = at; Self {{ {made} }} }} }}
    unsafe fn load(from: *const u8) -> Self {{ unsafe {{ {load} let _ = offset; let _ = from; Self {{ {made} }} }} }}
    unsafe fn store(self, to: *mut u8) {{ unsafe {{ {store} let _ = offset; let _ = to; }} }}
}}
"#
    ))
}

/// `Crosses` for a sum: a one-byte case, and the largest payload after it. In flat form its payloads share their places.
fn sum_crossing(name: &str, cases: &[(String, Option<Shape>)]) -> Result<String, LimitReached> {
    let (mut flat, mut align, mut size) = ("0".to_string(), "1".to_string(), "0".to_string());
    for payload in cases.iter().filter_map(|(_, payload)| payload.as_ref()) {
        let ty = rust_type(payload)?;
        flat = format!("largest({flat}, <{ty} as Crosses>::FLAT)");
        align = format!("largest({align}, <{ty} as Crosses>::ALIGN)");
        size = format!("largest({size}, <{ty} as Crosses>::SIZE)");
    }
    let (mut from_flat, mut load, mut store) = (String::new(), String::new(), String::new());
    for (index, (case, payload)) in cases.iter().enumerate() {
        let case = rust_name(case);
        match payload {
            Some(shape) => {
                let ty = rust_type(shape)?;
                from_flat.push_str(&format!(
                    "{index} => Self::{case}(<{ty} as Crosses>::from_flat(&flat[1..])),\n"
                ));
                load.push_str(&format!(
                    "{index} => Self::{case}(<{ty} as Crosses>::load(from.add(Self::PAYLOAD))),\n"
                ));
                store.push_str(&format!(
                    "Self::{case}(held) => {{ *to = {index}; held.store(to.add(Self::PAYLOAD)); }}\n"
                ));
            }
            None => {
                from_flat.push_str(&format!("{index} => Self::{case},\n"));
                load.push_str(&format!("{index} => Self::{case},\n"));
                store.push_str(&format!("Self::{case} => {{ *to = {index}; }}\n"));
            }
        }
    }
    Ok(format!(
        r#"impl {name} {{
    const PAYLOAD: usize = aligned(1, <Self as Crosses>::ALIGN);
}}
impl Crosses for {name} {{
    const FLAT: usize = 1 + {flat};
    const ALIGN: usize = {align};
    const SIZE: usize = aligned(aligned(1, Self::ALIGN) + {size}, Self::ALIGN);
    unsafe fn from_flat(flat: &[u64]) -> Self {{ unsafe {{ match flat[0] as u8 {{ {from_flat} _ => core::arch::wasm32::unreachable() }} }} }}
    unsafe fn load(from: *const u8) -> Self {{ unsafe {{ match *from {{ {load} _ => core::arch::wasm32::unreachable() }} }} }}
    unsafe fn store(self, to: *mut u8) {{ unsafe {{ match self {{ {store} }} }} }}
}}
"#
    ))
}

/// What every built module holds, outside module source (S-MODULE-08): an allocator that only grows, since an instance
/// lives for one call, the ABI's `realloc`, the one import, and how each plain type crosses. The standard library is
/// `wasm32-unknown-unknown`'s, which reaches no host, and a panic ends the call where it is, as `-Cpanic=abort` builds
/// it.
const BUILD_RUNTIME: &str = r#"#![allow(unused, non_camel_case_types, non_snake_case)]
extern crate alloc;
use alloc::string::String;
use alloc::vec::Vec;
use verus_builtin_macros::verus;

const PAGE: usize = 65536;
struct GrowsOnly;
static mut NEXT: usize = 0;
unsafe impl core::alloc::GlobalAlloc for GrowsOnly {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        unsafe {
            if NEXT == 0 { NEXT = core::arch::wasm32::memory_size(0) * PAGE; }
            let at = aligned(NEXT, layout.align());
            let end = at + layout.size();
            let have = core::arch::wasm32::memory_size(0) * PAGE;
            if end > have && core::arch::wasm32::memory_grow(0, (end - have).div_ceil(PAGE)) == usize::MAX {
                return core::ptr::null_mut();
            }
            NEXT = end;
            at as *mut u8
        }
    }
    unsafe fn dealloc(&self, _: *mut u8, _: core::alloc::Layout) {}
}
#[global_allocator]
static ALLOCATOR: GrowsOnly = GrowsOnly;

unsafe fn take_room(size: usize, align: usize) -> *mut u8 {
    unsafe { alloc::alloc::alloc(core::alloc::Layout::from_size_align_unchecked(size.max(1), align)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cabi_realloc(_: *mut u8, _: usize, align: usize, size: usize) -> *mut u8 {
    unsafe { take_room(size, align) }
}

#[link(wasm_import_module = "$root")]
unsafe extern "C" {
    #[link_name = "debug-message"]
    fn the_debug_message(at: *const u8, length: usize) -> i32;
}

/// A debug message, which goes only to telemetry. It says whether the message was kept.
pub fn debug_message(message: &[u8]) -> bool {
    unsafe { the_debug_message(message.as_ptr(), message.len()) != 0 }
}

const fn aligned(at: usize, align: usize) -> usize { (at + align - 1) & !(align - 1) }
const fn largest(one: usize, other: usize) -> usize { if one > other { one } else { other } }

trait Crosses: Sized {
    const FLAT: usize;
    const ALIGN: usize;
    const SIZE: usize;
    unsafe fn from_flat(flat: &[u64]) -> Self;
    unsafe fn load(from: *const u8) -> Self;
    unsafe fn store(self, to: *mut u8);
}
impl Crosses for bool {
    const FLAT: usize = 1; const ALIGN: usize = 1; const SIZE: usize = 1;
    unsafe fn from_flat(flat: &[u64]) -> Self { flat[0] != 0 }
    unsafe fn load(from: *const u8) -> Self { unsafe { *from != 0 } }
    unsafe fn store(self, to: *mut u8) { unsafe { *to = self as u8; } }
}
impl Crosses for u8 {
    const FLAT: usize = 1; const ALIGN: usize = 1; const SIZE: usize = 1;
    unsafe fn from_flat(flat: &[u64]) -> Self { flat[0] as u8 }
    unsafe fn load(from: *const u8) -> Self { unsafe { *from } }
    unsafe fn store(self, to: *mut u8) { unsafe { *to = self; } }
}
impl Crosses for i64 {
    const FLAT: usize = 1; const ALIGN: usize = 8; const SIZE: usize = 8;
    unsafe fn from_flat(flat: &[u64]) -> Self { flat[0] as i64 }
    unsafe fn load(from: *const u8) -> Self { unsafe { (from as *const i64).read() } }
    unsafe fn store(self, to: *mut u8) { unsafe { (to as *mut i64).write(self); } }
}
impl Crosses for u64 {
    const FLAT: usize = 1; const ALIGN: usize = 8; const SIZE: usize = 8;
    unsafe fn from_flat(flat: &[u64]) -> Self { flat[0] }
    unsafe fn load(from: *const u8) -> Self { unsafe { (from as *const u64).read() } }
    unsafe fn store(self, to: *mut u8) { unsafe { (to as *mut u64).write(self); } }
}
impl Crosses for String {
    const FLAT: usize = 2; const ALIGN: usize = 4; const SIZE: usize = 8;
    unsafe fn from_flat(flat: &[u64]) -> Self {
        unsafe { String::from_utf8_unchecked(Vec::from_raw_parts(flat[0] as u32 as *mut u8, flat[1] as usize, flat[1] as usize)) }
    }
    unsafe fn load(from: *const u8) -> Self {
        unsafe {
            let (at, length) = ((from as *const u32).read(), (from.add(4) as *const u32).read());
            String::from_utf8_unchecked(Vec::from_raw_parts(at as *mut u8, length as usize, length as usize))
        }
    }
    unsafe fn store(self, to: *mut u8) {
        unsafe {
            let held = core::mem::ManuallyDrop::new(self);
            (to as *mut u32).write(held.as_ptr() as u32);
            (to.add(4) as *mut u32).write(held.len() as u32);
        }
    }
}
impl<T: Crosses> Crosses for Vec<T> {
    const FLAT: usize = 2; const ALIGN: usize = 4; const SIZE: usize = 8;
    unsafe fn from_flat(flat: &[u64]) -> Self {
        unsafe { load_items(flat[0] as u32 as *const u8, flat[1] as usize) }
    }
    unsafe fn load(from: *const u8) -> Self {
        unsafe { load_items((from as *const u32).read() as *const u8, (from.add(4) as *const u32).read() as usize) }
    }
    unsafe fn store(self, to: *mut u8) {
        unsafe {
            let length = self.len();
            let items = take_room(T::SIZE * length, T::ALIGN);
            for (at, item) in self.into_iter().enumerate() { item.store(items.add(at * T::SIZE)); }
            (to as *mut u32).write(items as u32);
            (to.add(4) as *mut u32).write(length as u32);
        }
    }
}
unsafe fn load_items<T: Crosses>(items: *const u8, length: usize) -> Vec<T> {
    let mut made = Vec::with_capacity(length);
    for at in 0..length { made.push(unsafe { T::load(items.add(at * T::SIZE)) }); }
    made
}
impl<T: Crosses, U: Crosses> Crosses for (T, U) {
    const FLAT: usize = T::FLAT + U::FLAT;
    const ALIGN: usize = largest(T::ALIGN, U::ALIGN);
    const SIZE: usize = aligned(aligned(T::SIZE, U::ALIGN) + U::SIZE, Self::ALIGN);
    unsafe fn from_flat(flat: &[u64]) -> Self { unsafe { (T::from_flat(flat), U::from_flat(&flat[T::FLAT..])) } }
    unsafe fn load(from: *const u8) -> Self { unsafe { (T::load(from), U::load(from.add(aligned(T::SIZE, U::ALIGN)))) } }
    unsafe fn store(self, to: *mut u8) { unsafe { self.0.store(to); self.1.store(to.add(aligned(T::SIZE, U::ALIGN))); } }
}
impl<T: Crosses> Crosses for Option<T> {
    const FLAT: usize = 1 + T::FLAT;
    const ALIGN: usize = T::ALIGN;
    const SIZE: usize = aligned(aligned(1, T::ALIGN) + T::SIZE, T::ALIGN);
    unsafe fn from_flat(flat: &[u64]) -> Self { unsafe { if flat[0] == 0 { None } else { Some(T::from_flat(&flat[1..])) } } }
    unsafe fn load(from: *const u8) -> Self { unsafe { if *from == 0 { None } else { Some(T::load(from.add(aligned(1, T::ALIGN)))) } } }
    unsafe fn store(self, to: *mut u8) {
        unsafe {
            match self {
                None => { *to = 0; }
                Some(held) => { *to = 1; held.store(to.add(aligned(1, T::ALIGN))); }
            }
        }
    }
}
"#;

/// What Verus reads around every module: the one import, held to a bool whatever the message. It has a body and no
/// `ensures`, so Verus proves it and callers learn nothing of its answer, which needs no trust (`--no-cheating` passes).
/// The stand-in of each function of f64's and f32's the source calls follows it.
const PROOF_PRELUDE: &str = r#"pub fn debug_message(message: &[u8]) -> (kept: bool) { false }
"#;

/// What Verus reads around a calling module besides: the egress adapter's one call function, the one trusted spec S-MODULE-08 names
/// beside the trusted list's. It promises nothing of its reply, so what the module does with it is proved for any reply
/// of its type, every arm included.
const EGRESS_PRELUDE: &str = r#"#[verifier::external_body]
pub fn egress_call(request: EgressRequest) -> (reply: EgressReply) { EgressReply::Unknown }
"#;

/// What every built calling module holds besides, outside module source: the egress adapter's one call function, as the canonical
/// ABI lowers its request flat, eight values, and lifts its reply from where the host wrote it. A variant of no payload
/// crosses as its case's byte, and a list, the path's, the headers' and the body's, as where its items are and how many.
const CALLING_RUNTIME: &str = r#"#[link(wasm_import_module = "$root")]
unsafe extern "C" {
    #[link_name = "egress-call"]
    fn the_egress_call(
        destination: i32,
        method: i32,
        path: *const u8,
        path_length: usize,
        headers: *const u8,
        headers_length: usize,
        body: *const u8,
        body_length: usize,
        reply: *mut u8,
    );
}

/// The egress-call function: one outbound request, journaled before it is sent and again when it
/// ends, and its reply as the run's journal holds it.
pub fn egress_call(request: EgressRequest) -> EgressReply {
    unsafe {
        let EgressRequest { destination, method, path, headers, body } = request;
        let case = take_room(2, 1);
        destination.store(case);
        method.store(case.add(1));
        let items = take_room(8, 4);
        headers.store(items);
        let (path, body) = (core::mem::ManuallyDrop::new(path), core::mem::ManuallyDrop::new(body));
        let reply = take_room(<EgressReply as Crosses>::SIZE, <EgressReply as Crosses>::ALIGN);
        the_egress_call(
            *case as i32,
            *case.add(1) as i32,
            path.as_ptr(),
            path.len(),
            (items as *const u32).read() as *const u8,
            (items.add(4) as *const u32).read() as usize,
            body.as_ptr(),
            body.len(),
            reply,
        );
        <EgressReply as Crosses>::load(reply)
    }
}
"#;

/// The source's own place, the same in both files. Verus reads it for the host and rustc builds it for wasm32, so what
/// Verus proved is what rustc builds only where the two read it alike: a source may not call `cfg!` (`PLACE_MACROS`),
/// Verus takes `usize` to be either width unless a source says which, and a source's `global size_of usize == 8`, which
/// Verus takes, stops rustc's build for wasm32.
fn module_source_text(source: &str) -> String {
    format!("pub mod module_source {{\nuse super::*;\n{source}\n}}\n")
}

/// The specification the author can't edit: whatever `call` says of itself, it must come to this. It holds what the
/// contract marks as never failing, and that it returns only the contract's types, which the signature makes rustc's.
fn the_obligation(contract: &ModuleContract) -> Result<String, ModuleStepFailed> {
    let mut ensures = String::new();
    for constraint in contract.constraints.iter().filter(|one| one.must_never_fail) {
        let holds = verus_spec_of(&constraint.holds, DepthLeft::of(RECURSION))?;
        let bound: &Name = &constraint.answer;
        ensures.push_str(&format!(
            "        answer matches Some({}) ==> {holds},\n",
            rust_name(bound.as_str())
        ));
    }
    let ensures = if ensures.is_empty() {
        String::new()
    } else {
        format!("    ensures\n{ensures}")
    };
    Ok(format!(
        "pub fn the_contract_holds(input: Input) -> (answer: Option<Answer>)\n{ensures}{{\n    module_source::call(input)\n}}\n"
    ))
}

/// What Verus reads of this module: the types and the obligation generated from its contract, around its source.
pub fn proof_file(contract: &ModuleContract, source: &str) -> Result<String, ModuleStepFailed> {
    proof_file_given(contract, source, &[])
}

/// What Verus reads of this module with these stand-ins of core's and alloc's besides, each one Verus declared for a call
/// of the source's (decision 197 (a), [`crate::opaque_core`]).
pub fn proof_file_given(
    contract: &ModuleContract,
    source: &str,
    given: &[StandIn],
) -> Result<String, ModuleStepFailed> {
    let named = opaque_named(source)?;
    let interface = Interface::of(contract)?;
    let egress = if interface.calls { EGRESS_PRELUDE } else { "" };
    Ok(format!(
        "#![allow(unused, non_camel_case_types, non_snake_case)]\nuse vstd::prelude::*;\nverus! {{\n{}{PROOF_PRELUDE}{egress}{}{}{}{}}}\n",
        interface.rust_types()?,
        proof_text(&named),
        stand_ins_text(given),
        module_source_text(source),
        the_obligation(contract)?,
    ))
}

/// What rustc reads of this module: the generated glue around the same source. The functions of f64's and f32's it calls
/// are core's and the standard library's own, which rustc builds as it builds any.
pub fn build_file(contract: &ModuleContract, source: &str) -> Result<String, ModuleStepFailed> {
    if let Some(why) = module_source_refusal(source) {
        return Err(why);
    }
    let interface = Interface::of(contract)?;
    let egress = if interface.calls { CALLING_RUNTIME } else { "" };
    Ok(format!(
        "{BUILD_RUNTIME}verus! {{\n{}{}}}\n{}{egress}{}",
        interface.rust_types()?,
        module_source_text(source),
        interface.crossings()?,
        interface.export()?,
    ))
}

/// The interface rustc's linker makes the component from, generated from the contract.
pub fn interface_file(contract: &ModuleContract) -> Result<String, ModuleStepFailed> {
    Ok(Interface::of(contract)?.wit()?)
}

/// Where admission's tools are. Verus's launcher, its driver and its solver, rustc and the module compiler were each
/// compared with the lock (`tool_lock::compare_with_path`). Three things they load are not lock rows, so nothing compared
/// them: the macro that erases what only Verus reads, which ships with Verus and which rustc loads too, Verus's vstd
/// beside it, and the toolchain's libraries beside rustc's `bin`. Each is taken from beside a locked file.
#[derive(Clone, Debug)]
pub struct ModuleToolPaths {
    pub verus: String,
    pub rustc: String,
    /// The macro that erases what only Verus reads.
    pub verus_macros: String,
    /// Verus's driver, which admission runs as the `verus` launcher would, and the solver it was built against.
    pub rust_verify: String,
    pub verus_z3: String,
    /// The pinned toolchain's libraries, which Verus's driver loads: the `lib` beside the locked rustc's `bin`.
    pub toolchain_libraries: String,
    /// What compiles a built module for a node's engine (S-MODULE-03).
    pub module_compile: String,
}

impl ModuleToolPaths {
    /// The paths of the tools beside these, each of Verus and rustc as the search path found it, its file and the
    /// directory that holds it: Verus's macro, driver and solver in its directory, and the toolchain's libraries beside
    /// rustc's `bin`.
    pub fn beside(
        (verus, verus_directory): (&str, &str),
        (rustc, rustc_directory): (&str, &str),
        module_compile: &str,
    ) -> Self {
        Self {
            verus: verus.to_string(),
            rustc: rustc.to_string(),
            verus_macros: macros_beside(verus_directory),
            rust_verify: format!("{verus_directory}/rust_verify"),
            verus_z3: format!("{verus_directory}/z3"),
            toolchain_libraries: format!("{rustc_directory}/../lib"),
            module_compile: module_compile.to_string(),
        }
    }
}

/// The macro in the directory of a Verus.
pub fn macros_beside(verus_directory: &str) -> String {
    format!("{verus_directory}/libverus_builtin_macros.so")
}

/// What a tool's run said, with where it ran taken out, so a verdict says the same at any store (S-VERIFY-07). A
/// proposer reads this to fix its module, and it is cut at what a verdict's line should hold.
fn what_it_said(output: &str, errors: &str, directory: &str) -> String {
    let said = format!("{errors} {output}").replace(directory, "module");
    let lines: Vec<&str> = said.split_whitespace().collect();
    let Count(most) = MODULE_TOOL_SAID_CHARACTERS.value();
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    lines.join(" ").chars().take(most).collect()
}

/// The line Verus ends on when it proved all it was given.
fn verus_proved_all(output: &str) -> bool {
    let results = output
        .lines()
        .find_map(|line| line.strip_prefix("verification results:: "));
    results.is_some_and(|results| results.ends_with(" 0 errors") && !results.starts_with("0 verified"))
}

/// Fixed arguments passed to Verus for every module proof, also included in [`Kept`] keys.
const VERUS_ARGS: [&str; 1] = ["--crate-type=lib"];

/// Verus over a module's generated file. A run that failed, or could not run, or said anything but that it proved all it
/// was given, is a refusal and never a warning: nothing where it proved all it was given, and otherwise its refusal, with
/// all it said.
fn verus_over(
    tools: &ModuleToolPaths,
    file: &str,
    directory: &str,
) -> Result<Option<(ModuleStepFailed, String)>, ModuleStepFailed> {
    let mut args = vec![file.to_string()];
    args.extend(VERUS_ARGS.iter().map(ToString::to_string));
    // Verus's driver, with what the launcher would give it and nothing else (Sesh, decision 120: "yes, let Verus have
    // those two settings"), each from the lock's paths.
    let span = temper_io::telemetry::begin("admission.verus");
    let finished = run_verus_driver(&tools.rust_verify, &args, (&tools.toolchain_libraries, &tools.verus_z3))
        .map_err(|failure| could_not_run("verus", &failure))?;
    drop(span);
    if finished.code == Some(0) && verus_proved_all(&finished.output) {
        return Ok(None);
    }
    let all = format!("{}\n{}", finished.errors, finished.output);
    // The too-large line goes first and counts toward the cut, so the refusal stays within MODULE_TOOL_SAID_CHARACTERS.
    let errors = if too_large_not_handled(&all) {
        format!("{TOO_LARGE_NOT_HANDLED}; {}", finished.errors)
    } else {
        finished.errors.clone()
    };
    let said = what_it_said(&finished.output, &errors, directory);
    let refused = ModuleStepFailed::Refused {
        tool: "verus",
        would_not: "prove it",
        said,
    };
    Ok(Some((refused, all)))
}

/// The egress adapter's reply's case a module built before it was a case has no arm for.
const TOO_LARGE_CASE: &str = "TooLarge";

/// What a refusal says first when a source's match on the egress adapter's reply has no arm for its too-large case, so its author
/// knows the fix from this alone.
const TOO_LARGE_NOT_HANDLED: &str = "egress-reply case too-large not handled: a match on EgressReply needs an arm \
     EgressReply::TooLarge(EgressTooLarge { status, bytes }), for a 2xx whose body is longer than a journal holds of one reply";

/// Whether the compiler said a match on the egress adapter's reply leaves its too-large case out: rustc's non-exhaustive pattern
/// error, which Verus's front end gives as it does, names each case not covered.
fn too_large_not_handled(said: &str) -> bool {
    said.lines().any(|line| {
        line.contains("non-exhaustive patterns") && line.contains(&format!("EgressReply::{TOO_LARGE_CASE}("))
    })
}

fn ensure_scratch<'a>(scratch: &'a mut Option<ScratchDir>, directory: &str) -> Result<&'a str, ModuleStepFailed> {
    if scratch.is_none() {
        *scratch =
            Some(ScratchDir::in_directory(directory, "work").map_err(|failure| could_not_run("admission", &failure))?);
    }
    Ok(scratch.as_ref().map_or("", ScratchDir::path))
}

/// Result of proving one module with Verus: the stand-ins Verus declared and any `Kept` entries to publish once
/// earlier admission steps pass.
type ProvedModule = (Vec<StandIn>, Vec<(String, String)>);

/// Verus over a module's generated file, again with each stand-in of core's and alloc's it declares for a call of the
/// source's, until it proves all it was given (decision 197 (a), [`crate::opaque_core`]): the stand-ins it was given
/// and any `Kept` entries to publish once earlier steps pass, or its refusal. A run that names one admission gives no
/// stand-in for, or that gives no stand-in it was not given before, or the last run `MODULE_VERUS_RUNS` allows, ends
/// in a refusal.
/// What Verus said of a file before, as kept, answers for it; a cache miss writes only to this invocation's private
/// scratch directory so concurrent admissions on one store can never cross-contaminate `proof.rs` and speculative work
/// never writes persistent store entries before rules pass.
fn prove_given(
    contract: &ModuleContract,
    source: &str,
    (tools, scratch_parent, scratch): (&ModuleToolPaths, &str, &mut Option<ScratchDir>),
    kept: Option<(&Kept, &str)>,
) -> Result<ProvedModule, ModuleStepFailed> {
    let mut given: BTreeSet<StandIn> = BTreeSet::new();
    let mut pending_kept: Vec<(String, String)> = Vec::new();
    let runs = MODULE_VERUS_RUNS.value().0;
    for _ in 0..runs {
        let held: Vec<StandIn> = given.iter().cloned().collect();
        let file = proof_file_given(contract, source, &held)?;
        let at = kept.map(|(kept, under)| kept.at(under, "verus", &[&file]));
        let before = given.len();
        let remembered = at.as_deref().and_then(read_kept_text);
        if remembered.as_deref() == Some(PROVED) {
            return Ok((held, pending_kept));
        }
        if let Some(said) = remembered.as_deref().and_then(|text| text.strip_prefix(ASKED)) {
            given.extend(asked_in(said)?);
            if given.len() > before {
                continue;
            }
        }
        let work = ensure_scratch(scratch, scratch_parent)?;
        let proof_at = format!("{work}/proof.rs");
        write_text(&proof_at, &file).map_err(|failure| could_not_run("admission", &failure))?;
        let Some((refused, said)) = verus_over(tools, &proof_at, work)? else {
            if let Some(at) = at {
                pending_kept.push((at, PROVED.to_string()));
            }
            return Ok((held, pending_kept));
        };
        let asked = asked_in(&said)?;
        given.extend(asked);
        if given.len() == before {
            return Err(refused);
        }
        if let Some(at) = at {
            pending_kept.push((at, format!("{ASKED}{said}")));
        }
    }
    Err(ModuleStepFailed::Refused {
        tool: "verus",
        would_not: "prove it",
        said: format!("it was given stand-ins of core's and alloc's {runs} times and still asked for more"),
    })
}

/// A tool that could not be run, or a file of a module's that could not be written, by what was being done.
fn could_not_run(tool: &'static str, failure: &temper_io::IoFailure) -> ModuleStepFailed {
    ModuleStepFailed::CouldNotRun {
        tool,
        doing: failure.doing,
        kind: failure.kind.to_string(),
    }
}

/// The one toolchain over a module's generated file, with no dependency to link and no path from where it ran left in
/// what it writes, so one source and one toolchain give one component, wherever they ran. The target is
/// `wasm32-unknown-unknown`, whose standard library reaches no host (decision 191 (o)), and the toolchain's own
/// `wasm-component-ld`, the linker `wasm32-wasip2` builds with, makes the component from the interface. It optimises at
/// opt-level 3, not for size: a call's fuel counts the WebAssembly instructions it runs against its ceiling, and the
/// fixed loop in `checks/49-module-build` spends half as many built at 3 as at s. Overflow checks are on, so an overflow
/// Verus missed traps, which a call reports as failed, where wasm's wrapping `+`, `-` and `*` would answer a wrong number.
/// Fixed arguments passed to rustc for every module build, also included in [`Kept`] keys.
const RUSTC_ARGS: [&str; 13] = [
    "--edition=2021",
    "--crate-type=cdylib",
    "--crate-name=temper_module",
    "--target=wasm32-unknown-unknown",
    "-Clinker=wasm-component-ld",
    "-Copt-level=3",
    "-Coverflow-checks=on",
    "-Cpanic=abort",
    "-Cdebuginfo=0",
    "-Cstrip=debuginfo",
    "-Ccodegen-units=1",
    "-Cmetadata=temper-module",
    "--cap-lints=allow",
];

fn build(
    tools: &ModuleToolPaths,
    file: &str,
    interface: &str,
    out: &str,
    directory: &str,
) -> Result<(), ModuleStepFailed> {
    let mut args: Vec<String> = RUSTC_ARGS.into_iter().map(ToString::to_string).collect();
    args.push(format!("--remap-path-prefix={directory}=module"));
    args.push(format!("--extern=verus_builtin_macros={}", tools.verus_macros));
    args.push(format!("-Clink-arg=--component-type={interface}"));
    args.push(format!("-o{out}"));
    args.push(file.to_string());
    let span = temper_io::telemetry::begin("admission.rustc");
    let finished = run_with_input(&tools.rustc, &args, "").map_err(|failure| could_not_run("rustc", &failure))?;
    drop(span);
    if finished.code == Some(0) {
        return Ok(());
    }
    Err(ModuleStepFailed::Refused {
        tool: "rustc",
        would_not: "build it",
        said: what_it_said(&finished.output, &finished.errors, directory),
    })
}

/// rustc over a module's generated file and interface, or the component it built of the same two before, as kept.
/// A cache miss compiles into this invocation's private scratch directory using `out_name` (the exact `<source>.wasm`
/// basename of `out`, since rustc/wasm-component-ld embeds the output stem into the compiled component) and returns the
/// bytes alongside the `Kept` path so the caller publishes `Kept` and `out` only after Verus has proved the module.
fn build_given(
    tools: &ModuleToolPaths,
    (built, wit): (&str, &str),
    (out_name, directory, scratch): (&str, &str, &mut Option<ScratchDir>),
    kept: Option<(&Kept, &str)>,
) -> Result<(Vec<u8>, Option<String>), ModuleStepFailed> {
    let at = kept.map(|(kept, under)| format!("{}.wasm", kept.at(under, "rustc", &[built, wit, out_name])));
    if let Some(component) = at.as_deref().and_then(read_kept) {
        return Ok((component, None));
    }
    let work = ensure_scratch(scratch, directory)?;
    let (build_at, interface_at, scratch_out) = (
        format!("{work}/module.rs"),
        format!("{work}/module.wit"),
        format!("{work}/{out_name}"),
    );
    write_text(&build_at, built).map_err(|failure| could_not_run("admission", &failure))?;
    write_text(&interface_at, wit).map_err(|failure| could_not_run("admission", &failure))?;
    build(tools, &build_at, &interface_at, &scratch_out, work)?;
    let component = read_bytes(&scratch_out).map_err(|failure| could_not_run("admission", &failure))?;
    Ok((component, at))
}

/// What Verus and rustc said before of a module's files, kept under the store by everything that decides it: each file's
/// own text, the pinned tools' hashes, and admission's own program, whose hash covers the arguments and preludes it hands
/// them. One file and one toolchain give one answer wherever they ran (S-VERIFY-07), so what is kept is what running
/// again would say. Nothing of a host is in a key, so a store any host reads may hold it. A proof, the stand-ins a run
/// asked for and a build are kept; a refusal is asked again, so a tool that failed once is run again.
#[derive(Clone, Debug)]
pub struct Kept {
    /// Every pinned tool's name, version and hash, and admission's own hash: what every key is made under.
    pub under: String,
}

/// What is kept of a run of Verus's that proved all it was given.
const PROVED: &str = "proved";

/// What opens what is kept of a run of Verus's that asked for stand-ins, before all it said.
const ASKED: &str = "asked\n";

impl Kept {
    /// Builds the cache key prefix from every pinned tool, this build's stamp, and the fixed Verus and rustc arguments.
    /// Every generated prelude line is already inside each cached file's own hashed text.
    pub fn for_tools(pinned: &[PinnedTool]) -> Self {
        let mut lines: Vec<String> = pinned
            .iter()
            .map(|tool| format!("{} {} {}", tool.name, tool.version, tool.sha256))
            .collect();
        lines.push(format!("admission {}", built_from::said()));
        lines.push(format!("verus {}", VERUS_ARGS.join(" ")));
        lines.push(format!("rustc {}", RUSTC_ARGS.join(" ")));
        lines.push("kept-v1".to_string());
        Self {
            under: lines.join("\n"),
        }
    }

    /// Where what `tool` said of these texts is kept, under the directory `under`.
    fn at(&self, under: &str, tool: &str, texts: &[&str]) -> String {
        let mut keyed = format!("{tool}\n{}\n", self.under);
        for text in texts {
            keyed.push_str(&format!("{}\n{text}", text.len()));
        }
        format!("{under}/{}", sha256(keyed.as_bytes()).hex())
    }

    /// Keeps it whole or not at all. A store that can't take it runs the tool again next time.
    fn keep(at: &str, bytes: impl AsRef<[u8]>) {
        let directory = at.rsplit_once('/').map_or(".", |(directory, _)| directory);
        let _kept = make_directories(directory)
            .and_then(|()| write_durably(at, bytes))
            .is_ok();
    }
}

/// Reads one kept entry from the store, if present.
fn read_kept(at: &str) -> Option<Vec<u8>> {
    read_bytes(at).ok()
}

/// Reads one kept UTF-8 text entry from the store, if present.
fn read_kept_text(at: &str) -> Option<String> {
    read_kept(at).and_then(|bytes| String::from_utf8(bytes).ok())
}

/// The file name under a module's directory for this contract's built component: `<source_hash_hex>.wasm`.
fn built_module_file_name(contract: &ModuleContract) -> String {
    let source: String = contract.source_hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{source}.wasm")
}

/// Where a store keeps what it built of one module (S-MODULE-03). A store is its app's, so this is by app and source.
pub fn built_module_path(store: &str, contract: &ModuleContract) -> String {
    format!(
        "{}/{}",
        built_module_directory(store, contract),
        built_module_file_name(contract)
    )
}

/// Where a module's builds are kept under the store, with the files its tools read.
fn built_module_directory(store: &str, contract: &ModuleContract) -> String {
    format!("{store}/modules/{}", contract.name.as_str())
}

/// Verus and the one toolchain, as admission runs them, each module's files kept beside what it builds to under the store.
#[derive(Clone, Debug)]
pub struct ModuleBuilder {
    pub tools: ModuleToolPaths,
    pub store: String,
    /// Where what a node runs of each module goes, by its hash: beside the verdict that names it.
    pub artefacts: String,
    /// The stand-ins of core's and alloc's Verus was given for each module it proved, by where its build goes, which its
    /// verdict names (decision 197 (a)).
    pub given: BTreeMap<String, Vec<StandIn>>,
}

fn on_one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// A pre-compiled module artefact held in memory until `compile_for_a_node` publishes it in module order.
type CompiledArtefact = (String, String, Vec<u8>);

enum AheadLane {
    Vacuity,
    RulesAndProve,
    BuildAndSeed,
}

enum RulesOrProve {
    Rules,
    Prove(usize),
}

enum RulesOrProveDone {
    Rules(Box<Judged>),
    Proved(usize, Result<ProvedModule, ModuleStepFailed>),
}

enum BuiltModule {
    /// Generating `build_file` or `interface_file` failed before tools ran.
    PrepFailed(ModuleStepFailed),
    /// `rustc` (or writing its scratch files) failed; Verus refusal still takes precedence.
    BuildFailed(ModuleStepFailed),
    /// `rustc` succeeded in memory (with optional `Kept` path to publish after Verus) and `module_compile` ran on it.
    Built {
        component: Vec<u8>,
        keep_at: Option<String>,
        compiled: Result<CompiledArtefact, ModuleStepFailed>,
    },
}

/// Verified and compiled module state held strictly in memory after `ahead` until `prove_and_build` runs after
/// `rules` and `over_the_parent` pass.
#[derive(Clone, Debug)]
pub struct PendingPublish {
    given: Vec<StandIn>,
    verus_kept: Vec<(String, String)>,
    component: Vec<u8>,
    rustc_kept: Option<String>,
    compiled: Result<CompiledArtefact, ModuleStepFailed>,
}

enum AheadLaneDone {
    Vacuity(Result<Vec<String>, SeedStepError>),
    RulesAndProved {
        rules: Option<Box<Judged>>,
        proved: Vec<Result<ProvedModule, ModuleStepFailed>>,
    },
    BuiltAndSeeded {
        built: Vec<BuiltModule>,
        seeded: Option<Result<Vec<String>, SeedStepError>>,
    },
}

enum ModuleTask {
    Proved(Result<ProvedModule, ModuleStepFailed>),
    Built(Result<(Vec<u8>, Option<String>), ModuleStepFailed>),
}

/// A [`ModuleBuilder`] that answers from what Verus and rustc said before of the same files, as kept under its store.
#[derive(Clone, Debug)]
pub struct KeptModuleBuilder {
    pub builder: ModuleBuilder,
    /// None where admission could not read its own program, which every key is made under: then nothing is kept.
    pub kept: Option<Kept>,
    /// What each module came to when all were proved and built at once, by its name, with the source it was handed.
    pub ready: BTreeMap<String, (String, Result<(), ModuleStepFailed>)>,
    /// Deferred `Kept`, `out`, and compiled artefact payloads held in memory until `prove_and_build` runs after
    /// `rules` and evolution pass, so a rules refusal writes zero persistent files under `--store`.
    pub pending: BTreeMap<String, PendingPublish>,
    /// The exact component bytes built by this invocation for each module, by name, so `compile_for_a_node` never reads
    /// a shared `out` path that a concurrent admission on the same store could overwrite.
    pub built: BTreeMap<String, Vec<u8>>,
    /// Artefacts pre-compiled in parallel during `ahead`, published to `self.builder.artefacts` only when
    /// `compile_for_a_node` reaches each module in order.
    pub compiled: BTreeMap<String, Result<CompiledArtefact, ModuleStepFailed>>,
    /// Vacuity result computed beside the modules during `ahead`, consumed by the last step if every module passes.
    pub vacuity: Option<Result<Vec<String>, SeedStepError>>,
    /// Seed result computed beside Verus and vacuity once all modules compiled in memory, consumed by the last step only
    /// if every module proof, review, and vacuity check passes.
    pub seeded: Option<Result<Vec<String>, SeedStepError>>,
    /// The solvers the vacuity step asks for inputs of an action past the budget, if admission has them.
    pub solvers: Option<Tools>,
}

/// Runs `rustc` and `module_compile` for one module in private scratch directories under `builder.store` without
/// creating `store/modules/<name>` or writing `Kept`, `out`, or `.artefact`, so the caller publishes them only after
/// rules and Verus have passed.
fn build_and_compile_in_memory(
    builder: &ModuleBuilder,
    kept: Option<&Kept>,
    contract: &ModuleContract,
    source: &str,
) -> BuiltModule {
    let built = match build_file(contract, source) {
        Ok(text) => text,
        Err(why) => return BuiltModule::PrepFailed(why),
    };
    let interface = match interface_file(contract) {
        Ok(text) => text,
        Err(why) => return BuiltModule::PrepFailed(why),
    };
    let directory = built_module_directory(&builder.store, contract);
    let out_name = built_module_file_name(contract);
    let kept = kept.map(|kept| (kept, format!("{directory}/kept")));
    let kept = kept.as_ref().map(|(kept, under)| (*kept, under.as_str()));
    let mut scratch = None;
    let (component, keep_at) = match build_given(
        &builder.tools,
        (&built, &interface),
        (&out_name, &builder.store, &mut scratch),
        kept,
    ) {
        Ok(done) => done,
        Err(why) => return BuiltModule::BuildFailed(why),
    };
    let compiled = builder.compile_wasm_to_memory(contract, Some(&component), &builder.store);
    BuiltModule::Built {
        component,
        keep_at,
        compiled,
    }
}

/// Runs the gate's seed runner on the in-memory compiled artefacts if every declared module compiled cleanly.
fn precompute_seeds(
    app: &App,
    modules: &[(&ModuleContract, &str)],
    built: &[BuiltModule],
    run_seeds: &SeedRunner<'_>,
) -> Option<Result<Vec<String>, SeedStepError>> {
    if modules.len() != app.module_contracts.len() || built.len() != modules.len() {
        return None;
    }
    let mut lines: Vec<(String, &[u8])> = Vec::with_capacity(modules.len());
    for ((contract, _), item) in modules.iter().zip(built.iter()) {
        let BuiltModule::Built {
            compiled: Ok((hash, _, held)),
            ..
        } = item
        else {
            return None;
        };
        lines.push((format!("{} {hash}", contract.name.as_str()), held.as_slice()));
    }
    let refs: Vec<(&str, &[u8])> = lines.iter().map(|(line, bytes)| (line.as_str(), *bytes)).collect();
    run_seeds(app, &refs)
}

impl KeptModuleBuilder {
    /// Runs `rule_step` (when provided), Verus proofs (LPT-ordered, largest source first), `rustc` + `module_compile`
    /// (LPT-ordered, followed immediately by read-only `run_seeds`), and parallel per-set `vacuity_with` concurrently
    /// without shared mutable state (`checks/48-scope`). Zero persistent files (`Kept`, `out`, `.artefact`) are
    /// written during this call.
    fn run_ahead(
        &mut self,
        app: &App,
        modules: &[(&ModuleContract, &str)],
        run_seeds: &SeedRunner<'_>,
        rule_step: Option<&(dyn Fn(&App) -> Judged + Sync)>,
    ) -> Option<Judged> {
        self.builder.given.clear();
        self.ready.clear();
        self.pending.clear();
        self.built.clear();
        self.compiled.clear();
        self.vacuity = None;
        self.seeded = None;

        // Longest-processing-time-first ordering so the largest modules (`deploy`, `box_gate`) start immediately.
        let mut by_size: Vec<usize> = (0..modules.len()).collect();
        by_size.sort_by(|&a, &b| {
            let len_a = modules.get(a).map_or(0, |(_, src)| src.len());
            let len_b = modules.get(b).map_or(0, |(_, src)| src.len());
            len_b.cmp(&len_a).then_with(|| a.cmp(&b))
        });

        let (builder, kept, solvers) = (&self.builder, self.kept.as_ref(), self.solvers.as_ref());
        let lanes = [AheadLane::RulesAndProve, AheadLane::BuildAndSeed, AheadLane::Vacuity];
        let done = at_once(&lanes, |lane| match lane {
            AheadLane::Vacuity => {
                let mut span = temper_io::telemetry::begin("admission.vacuity");
                let result = vacuity_with(app, solvers);
                if result.is_err() {
                    temper_io::telemetry::failed(&mut span);
                }
                drop(span);
                AheadLaneDone::Vacuity(result)
            }
            AheadLane::RulesAndProve => {
                let mut tasks = Vec::with_capacity(modules.len().saturating_add(1));
                if rule_step.is_some() {
                    tasks.push(RulesOrProve::Rules);
                }
                for &idx in &by_size {
                    tasks.push(RulesOrProve::Prove(idx));
                }
                let results = at_once(&tasks, |task| match *task {
                    RulesOrProve::Rules => {
                        let judged =
                            rule_step.map_or_else(|| Judged::past_the_rules(Vec::new(), Vec::new()), |run| run(app));
                        RulesOrProveDone::Rules(Box::new(judged))
                    }
                    RulesOrProve::Prove(idx) => {
                        let Some(&(contract, source)) = modules.get(idx) else {
                            return RulesOrProveDone::Proved(idx, Err(ModuleStepFailed::NoTools));
                        };
                        let directory = built_module_directory(&builder.store, contract);
                        let kept = kept.map(|kept| (kept, format!("{directory}/kept")));
                        let kept = kept.as_ref().map(|(kept, under)| (*kept, under.as_str()));
                        let mut scratch = None;
                        let proved =
                            prove_given(contract, source, (&builder.tools, &builder.store, &mut scratch), kept);
                        RulesOrProveDone::Proved(idx, proved)
                    }
                });
                let mut rules = None;
                let mut slots: Vec<Option<Result<ProvedModule, ModuleStepFailed>>> =
                    (0..modules.len()).map(|_| None).collect();
                for item in results {
                    match item {
                        RulesOrProveDone::Rules(judged) => rules = Some(judged),
                        RulesOrProveDone::Proved(idx, res) => {
                            if let Some(slot) = slots.get_mut(idx) {
                                *slot = Some(res);
                            }
                        }
                    }
                }
                let proved = slots
                    .into_iter()
                    .map(|slot| slot.unwrap_or(Err(ModuleStepFailed::NoTools)))
                    .collect();
                AheadLaneDone::RulesAndProved { rules, proved }
            }
            AheadLane::BuildAndSeed => {
                let built_ordered = at_once(&by_size, |&idx| {
                    let Some(&(contract, source)) = modules.get(idx) else {
                        return (idx, BuiltModule::BuildFailed(ModuleStepFailed::NoTools));
                    };
                    (idx, build_and_compile_in_memory(builder, kept, contract, source))
                });
                let mut slots: Vec<Option<BuiltModule>> = (0..modules.len()).map(|_| None).collect();
                for (idx, item) in built_ordered {
                    if let Some(slot) = slots.get_mut(idx) {
                        *slot = Some(item);
                    }
                }
                let built: Vec<BuiltModule> = slots
                    .into_iter()
                    .map(|slot| slot.unwrap_or(BuiltModule::BuildFailed(ModuleStepFailed::NoTools)))
                    .collect();
                let seeded = precompute_seeds(app, modules, &built, run_seeds);
                AheadLaneDone::BuiltAndSeeded { built, seeded }
            }
        });

        let (mut rules_judged, mut proved_all, mut built_all, mut seeded) = (None, Vec::new(), Vec::new(), None);
        for lane in done {
            match lane {
                AheadLaneDone::Vacuity(result) => self.vacuity = Some(result),
                AheadLaneDone::RulesAndProved { rules, proved } => {
                    rules_judged = rules;
                    proved_all = proved;
                }
                AheadLaneDone::BuiltAndSeeded { built, seeded: s } => {
                    built_all = built;
                    seeded = s;
                }
            }
        }
        let mut all_modules_ok = proved_all.len() == modules.len() && built_all.len() == modules.len();
        for (&(contract, source), (proved, built_item)) in modules.iter().zip(proved_all.into_iter().zip(built_all)) {
            let name = contract.name.as_str().to_string();
            let source = source.to_string();
            match (built_item, proved) {
                (BuiltModule::PrepFailed(why), _) | (_, Err(why)) | (BuiltModule::BuildFailed(why), Ok(_)) => {
                    all_modules_ok = false;
                    self.ready.insert(name, (source, Err(why)));
                }
                (
                    BuiltModule::Built {
                        component,
                        keep_at,
                        compiled,
                    },
                    Ok((given, verus_kept)),
                ) => {
                    if compiled.is_err() {
                        all_modules_ok = false;
                    }
                    self.pending.insert(
                        name.clone(),
                        PendingPublish {
                            given,
                            verus_kept,
                            component,
                            rustc_kept: keep_at,
                            compiled,
                        },
                    );
                    self.ready.insert(name, (source, Ok(())));
                }
            }
        }
        if all_modules_ok {
            self.seeded = seeded;
        }
        rules_judged.map(|judged| *judged)
    }
}

impl ModuleTools for KeptModuleBuilder {
    fn ahead(&mut self, app: &App, modules: &[(&ModuleContract, &str)], run_seeds: &SeedRunner<'_>) {
        self.run_ahead(app, modules, run_seeds, None);
    }

    fn ahead_with_rules(
        &mut self,
        app: &App,
        modules: &[(&ModuleContract, &str)],
        run_seeds: &SeedRunner<'_>,
        rule_step: &(dyn Fn(&App) -> Judged + Sync),
    ) -> Judged {
        self.run_ahead(app, modules, run_seeds, Some(rule_step))
            .unwrap_or_else(|| rule_step(app))
    }

    fn take_precomputed(&mut self) -> PrecomputedLast {
        PrecomputedLast {
            vacuity: self.vacuity.take(),
            seeds: self.seeded.take(),
        }
    }

    fn prove_and_build(&mut self, contract: &ModuleContract, source: &str) -> Result<(), ModuleStepFailed> {
        let name = contract.name.as_str();
        match self.ready.remove(name) {
            Some((ready, came_to)) if ready == source => {
                came_to?;
                if let Some(pending) = self.pending.remove(name) {
                    for (at, text) in pending.verus_kept {
                        Kept::keep(&at, text);
                    }
                    if let Some(at) = pending.rustc_kept {
                        Kept::keep(&at, &pending.component);
                    }
                    let directory = built_module_directory(&self.builder.store, contract);
                    let out = built_module_path(&self.builder.store, contract);
                    make_directories(&directory)
                        .and_then(|()| write_durably(&out, &pending.component))
                        .map_err(|failure| could_not_run("admission", &failure))?;
                    self.builder.given.insert(out, pending.given);
                    self.built.insert(name.to_string(), pending.component);
                    self.compiled.insert(name.to_string(), pending.compiled);
                }
                Ok(())
            }
            _ => {
                let component = self
                    .builder
                    .prove_and_build_kept(contract, source, self.kept.as_ref())?;
                self.built.insert(name.to_string(), component);
                Ok(())
            }
        }
    }

    fn compile_for_a_node(&mut self, contract: &ModuleContract) -> Result<(String, Vec<u8>), ModuleStepFailed> {
        if let Some(precompiled) = self.compiled.remove(contract.name.as_str()) {
            let (hash, hex, held) = precompiled?;
            self.builder.publish_artefact(&hash, &hex)?;
            return Ok((hash, held));
        }
        let wasm = self.built.get(contract.name.as_str()).map(Vec::as_slice);
        self.builder.compile_wasm_for_a_node(contract, wasm)
    }

    fn trusted_calls(&self, contract: &ModuleContract, source: &str) -> Vec<String> {
        self.builder.trusted_calls(contract, source)
    }
}

impl ModuleBuilder {
    fn prove_and_build_kept(
        &mut self,
        contract: &ModuleContract,
        source: &str,
        kept: Option<&Kept>,
    ) -> Result<Vec<u8>, ModuleStepFailed> {
        let _span = temper_io::telemetry::begin("admission.module");
        let tools = &self.tools;
        let built = build_file(contract, source)?;
        let interface = interface_file(contract)?;
        let out = built_module_path(&self.store, contract);
        let out_name = built_module_file_name(contract);
        let directory = built_module_directory(&self.store, contract);
        let kept = kept.map(|kept| (kept, format!("{directory}/kept")));
        let kept = kept.as_ref().map(|(kept, under)| (*kept, under.as_str()));
        // Prove (Verus) and build (rustc) concurrently, each in its own private scratch directory; check Verus's
        // result first so a refused module never writes `Kept` or `out` and reports the exact same refusal.
        let tasks = [0u8, 1u8];
        let results = at_once(&tasks, |&task| {
            let mut scratch = None;
            if task == 0 {
                ModuleTask::Proved(prove_given(contract, source, (tools, &directory, &mut scratch), kept))
            } else {
                ModuleTask::Built(build_given(
                    tools,
                    (&built, &interface),
                    (&out_name, &directory, &mut scratch),
                    kept,
                ))
            }
        });
        let mut proved = None;
        let mut built_wasm = None;
        for result in results {
            match result {
                ModuleTask::Proved(done) => proved = Some(done),
                ModuleTask::Built(done) => built_wasm = Some(done),
            }
        }
        let (given, verus_kept) = proved.unwrap_or(Err(ModuleStepFailed::NoTools))?;
        let (component, keep_at) = built_wasm.unwrap_or(Err(ModuleStepFailed::NoTools))?;
        for (at, text) in verus_kept {
            Kept::keep(&at, text);
        }
        if let Some(at) = keep_at {
            Kept::keep(&at, &component);
        }
        make_directories(&directory).map_err(|failure| could_not_run("admission", &failure))?;
        write_durably(&out, &component).map_err(|failure| could_not_run("admission", &failure))?;
        self.given.insert(out, given);
        Ok(component)
    }

    fn compile_wasm_to_memory(
        &self,
        contract: &ModuleContract,
        wasm: Option<&[u8]>,
        scratch_parent: &str,
    ) -> Result<CompiledArtefact, ModuleStepFailed> {
        let scratch = ScratchDir::in_directory(scratch_parent, "compile")
            .map_err(|failure| could_not_run("admission", &failure))?;
        let built = match wasm {
            Some(bytes) => {
                let at = format!("{}/{}", scratch.path(), built_module_file_name(contract));
                write_durably(&at, bytes).map_err(|failure| could_not_run("admission", &failure))?;
                at
            }
            None => built_module_path(&self.store, contract),
        };
        let (tools, args) = (&self.tools, ["artefact".to_string(), built, scratch.path().to_string()]);
        let span = temper_io::telemetry::begin("admission.module_compile");
        let finished = run_with_input(&tools.module_compile, &args, "")
            .map_err(|failure| could_not_run("the module compiler", &failure))?;
        drop(span);
        let mut printed = finished.output.lines();
        let hash = printed.next().unwrap_or_default().trim().to_string();
        let held = printed.next().map(str::trim).and_then(|hex| {
            let bytes = bytes_of_hex(hex)?;
            (sha256(&bytes).hex() == hash).then_some((hex.to_string(), bytes))
        });
        let refused = |said: String| ModuleStepFailed::Refused {
            tool: "the module compiler",
            would_not: "compile it",
            said,
        };
        if finished.code != Some(0) || Hash::of_hex(&hash).is_none() {
            return Err(refused(on_one_line(&hash)));
        }
        let (hex, held) = held.ok_or_else(|| refused(format!("{hash}, and no artefact of that hash after it")))?;
        Ok((hash, hex, held))
    }

    fn publish_artefact(&self, hash: &str, hex: &str) -> Result<(), ModuleStepFailed> {
        make_directories(&self.artefacts).map_err(|failure| could_not_run("admission", &failure))?;
        let artefact = format!("{}/{hash}.artefact", self.artefacts);
        write_durably(&artefact, hex).map_err(|failure| could_not_run("admission", &failure))
    }

    fn compile_wasm_for_a_node(
        &self,
        contract: &ModuleContract,
        wasm: Option<&[u8]>,
    ) -> Result<(String, Vec<u8>), ModuleStepFailed> {
        let directory = built_module_directory(&self.store, contract);
        let (hash, hex, held) = self.compile_wasm_to_memory(contract, wasm, &directory)?;
        self.publish_artefact(&hash, &hex)?;
        Ok((hash, held))
    }
}

impl ModuleTools for ModuleBuilder {
    fn prove_and_build(&mut self, contract: &ModuleContract, source: &str) -> Result<(), ModuleStepFailed> {
        self.prove_and_build_kept(contract, source, None).map(|_| ())
    }

    /// The pinned compiler over what was built for this contract, for the engine a node runs it on. It writes what a node
    /// runs beside the verdict under its own hash and prints that hash, which the verdict names, then those bytes in hex.
    /// A node loads nothing that does not come to it (C-15), and admission reads no file back (S-VERIFY-07): it takes the
    /// bytes the tool printed, if they are what that hash names, only to pipe them to the seed program
    /// (`crate::vacuity::seeds_of`), so the seeds run the module a node that loads this verdict would.
    fn compile_for_a_node(&mut self, contract: &ModuleContract) -> Result<(String, Vec<u8>), ModuleStepFailed> {
        self.compile_wasm_for_a_node(contract, None)
    }

    fn trusted_calls(&self, contract: &ModuleContract, source: &str) -> Vec<String> {
        let mut lines = trusted_lines(contract, source);
        let module = contract.name.as_str();
        let given = self.given.get(&built_module_path(&self.store, contract));
        for one in given.into_iter().flatten() {
            let (does, what) = if one.is_type {
                ("uses", "the type ")
            } else {
                ("calls", "")
            };
            lines.push(format!(
                "module {module} {does} {what}{}, opaque and not proved: {}",
                one.path,
                one.why()
            ));
        }
        lines
    }
}

/// A built-in module: what ships with the kernel, built from its source by this same step and never taken from a binary
/// (S-MODULE-03). `shipped` is the hash of what is shipped, which a clean rebuild must come to.
#[derive(Clone, Copy)]
pub struct BuiltInModule {
    pub contract: fn() -> ModuleContract,
    pub source: &'static str,
    pub shipped: &'static str,
}

/// The built-in modules. v2 ships none today, and one that joins here is held to its source by `checks/49-module-build`.
pub const BUILT_IN_MODULES: &[BuiltInModule] = &[];
