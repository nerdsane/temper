//! Pure Verus proof-file generation and contract interface lowering for Temper modules (S-MODULE-08).
//!
//! Shared by `temper-admission` (which proves and builds modules) and `temper-lean` (`proof-gate export-module`).

use std::collections::BTreeSet;

use temper_check::gate::ModuleStepFailed;
use temper_check::obligation::module_spec::{rust_name, verus_spec_of};
use temper_ir::errors::LimitReached;
use temper_ir::kinds::module::{ModuleContract, ModuleForm, label_of};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Name, Type};

use crate::opaque_core::{StandIn, stand_ins_text};
use crate::opaque_std::{Opaque, named_by, proof_text};

pub const TOO_LARGE_CASE: &str = "TooLarge";

/// The import admission builds a calling module with.
pub const BUILT_EGRESS_CALL: &str = "egress-call";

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
/// calls (decision 175), and none for a source that is refused or names none.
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
pub enum Shape {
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
pub enum Declared {
    Record {
        name: String,
        fields: Vec<(String, Shape)>,
    },
    Sum {
        name: String,
        cases: Vec<(String, Option<Shape>)>,
    },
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
pub fn rust_type(shape: &Shape) -> Result<String, LimitReached> {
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
pub struct ContractInterface {
    pub input: Shape,
    pub answer: Shape,
    pub declared: Vec<Declared>,
    /// A calling module imports the egress adapter's one call function, whose types `declared` holds.
    pub calls: bool,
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

impl ContractInterface {
    pub fn of(contract: &ModuleContract) -> Result<ContractInterface, ModuleStepFailed> {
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
        Ok(ContractInterface {
            input,
            answer,
            declared,
            calls,
        })
    }

    /// The Rust declarations, the same in what Verus proves and what rustc builds.
    pub fn rust_types(&self) -> Result<String, LimitReached> {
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
    pub fn wit(&self) -> Result<String, LimitReached> {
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
            text.push_str(&format!(
                "  import {BUILT_EGRESS_CALL}: func(request: %egress-request) -> %egress-reply;\n"
            ));
        }
        text.push_str(&format!(
            "  export call: func(input: {}) -> option<{}>;\n}}\n",
            wit_type(&self.input)?,
            wit_type(&self.answer)?
        ));
        Ok(text)
    }

    /// Each type's crossing of the component's boundary, in the canonical ABI's layout and flattening.
    pub fn crossings(&self) -> Result<String, LimitReached> {
        let mut text = String::new();
        for one in &self.declared {
            match one {
                Declared::Record { name, fields } => text.push_str(&record_crossing(name, fields)?),
                Declared::Sum { name, cases } => text.push_str(&sum_crossing(name, cases)?),
            }
        }
        Ok(text)
    }
}

pub fn flat_types(shape: &Shape, declared: &[Declared], depth: DepthLeft) -> Result<Vec<&'static str>, LimitReached> {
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

/// The source's own place, the same in both files. Verus reads it for the host and rustc builds it for wasm32, so what
/// Verus proved is what rustc builds only where the two read it alike: a source may not call `cfg!` (`PLACE_MACROS`),
/// Verus takes `usize` to be either width unless a source says which, and a source's `global size_of usize == 8`, which
/// Verus takes, stops rustc's build for wasm32.
pub fn module_source_text(source: &str) -> String {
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
    let interface = ContractInterface::of(contract)?;
    let egress = if interface.calls {
        EGRESS_PRELUDE.to_owned()
    } else {
        String::new()
    };
    Ok(format!(
        "#![allow(unused, non_camel_case_types, non_snake_case)]\nuse vstd::prelude::*;\nverus! {{\n{}{PROOF_PRELUDE}{egress}{}{}{}{}}}\n",
        interface.rust_types()?,
        proof_text(&named),
        stand_ins_text(given),
        module_source_text(source),
        the_obligation(contract)?,
    ))
}
