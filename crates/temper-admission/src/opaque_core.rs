//! What a module's source may call of Rust's core and alloc (Sesh, decision 197 (a): "what if some new set of app wanna
//! do something ... it won't be able to do it"): any function or type of theirs its source can call without `unsafe` or
//! an unstable feature, as the pinned toolchain has them, each trusted without proof as opaque, with no list of which.
//! The source rules refuse `unsafe` and attributes, so a feature attribute too, and rustc calls no unstable function
//! without one, so what a source can call of them is already only what is safe and stable. core::arch is left out: its
//! target intrinsics reach the instance's own memory (`memory_grow`) and give other bits on other hosts (relaxed SIMD).
//!
//! The pinned Verus says which: where a module calls a function or uses a type of theirs it holds no specification of,
//! it refuses the call, names the item by its home, and declares the stand-in that would take it, from rustc's own
//! signature of it. Admission takes that declaration only where it promises nothing, an `assume_specification` with no
//! `requires` and no `ensures`, so Verus reads the function as returning some value of its type, or a type made opaque,
//! `external_body`, so Verus reads nothing inside it, and gives it to Verus on the next run. Verus checks each stand-in
//! against the function rustc has, so a stand-in that is not the function's own is refused, never trusted. A module that
//! calls one is still held to its whole contract, whatever it returns; where one stops, the call ends failed, as any trap
//! does (S-MODULE-09). What is trusted of each is that it gives the same bits on every node, as WebAssembly gives a
//! module. Floats keep decision 175's terms ([`crate::opaque_std`]).
//!
//! A trait's inherited method, one a type takes from its trait rather than defines, is the one thing the pinned Verus
//! takes no stand-in for ("does not currently support `assume_specification` for a provided method"), and the trait
//! itself is vstd's to declare. So a call of one is refused, naming it, and saying to call the type's own method.

use temper_check::gate::ModuleStepFailed;
use temper_ir::limits::STAND_IN_LINES;

/// Where a function or type a module may call opaque comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoreHome {
    /// Rust's core, as the pinned toolchain builds it.
    Core,
    /// Rust's alloc, as the pinned toolchain builds it.
    Alloc,
}

/// One function or type of core's or alloc's a module calls, with the stand-in Verus declared for it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StandIn {
    /// What Verus reads of it: Verus's own declaration, which promises nothing. First, so stand-ins sort as the proof
    /// file holds them.
    declaration: String,
    /// How a verdict names it: `char::from_u32`, `<std::str::Chars<'a> as std::iter::Iterator>::count`.
    pub path: String,
    /// Where it comes from.
    pub home: CoreHome,
    /// Whether it is a type, which Verus reads nothing inside, and not a function.
    pub is_type: bool,
}

impl StandIn {
    /// What Verus reads of it.
    pub fn declaration(&self) -> &str {
        &self.declaration
    }

    /// What a verdict says of it, after its path.
    pub const fn why(&self) -> &'static str {
        match self.home {
            CoreHome::Core => CORE_WHY,
            CoreHome::Alloc => ALLOC_WHY,
        }
    }
}

const CORE_WHY: &str = "core's own, as the pinned toolchain builds it, by the stand-in the pinned Verus declares for it; \
                        Verus reads it as some value of its type and nothing more, where it stops the module's call ends \
                        failed as any trap does, and it is trusted only to give the same bits on every node, by \
                        WebAssembly (decision 197 (a))";

const ALLOC_WHY: &str = "alloc's own, as the pinned toolchain builds it, by the stand-in the pinned Verus declares for it; \
                         Verus reads it as some value of its type and nothing more, where it stops the module's call ends \
                         failed as any trap does, and it is trusted only to give the same bits on every node, by \
                         WebAssembly (decision 197 (a))";

/// What Verus says before an item it holds no specification of.
const NOT_SUPPORTED: &str = "` is not supported";
/// What Verus says before the stand-in it declares for one.
const DECLARES: &str = "= help: the following declaration may resolve this error:";
/// What Verus says of an item that is a type.
const A_TYPE: &str = "to this type with the `external_type_specification` attribute";
/// What a stand-in may never hold, as a word: a promise, a way to trust what is not proved, or a body.
const NEVER: &[&str] = &[
    "requires",
    "ensures",
    "returns",
    "recommends",
    "decreases",
    "invariant",
    "opens_invariants",
    "no_unwind",
    "assume",
    "admit",
    "axiom",
    "proof",
    "spec",
    "broadcast",
    "external_body",
    "external_fn_specification",
    "unsafe",
    "extern",
    "fn",
    "impl",
    "macro_rules",
];

/// Each function and type of core's or alloc's that Verus, in what it said, holds no specification of, with the
/// stand-in Verus declares for it; or why admission gives Verus none, and so refuses the module: an item of neither,
/// one of core::arch, a trait's inherited method, or one Verus declares no stand-in for, or one that promises
/// something.
pub fn asked_in(said: &str) -> Result<Vec<StandIn>, ModuleStepFailed> {
    let lines: Vec<&str> = said.lines().collect();
    // Each item once, in the order Verus first names it, with a stand-in Verus declares for it where any of its errors
    // declares one: Verus names one item at each place it is used, and declares a stand-in at no more than one.
    let mut named: Vec<(&str, Option<String>, bool)> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((item, note)) = line
            .strip_prefix("error: `")
            .and_then(|rest| rest.split_once(NOT_SUPPORTED))
        else {
            continue;
        };
        let rest = lines.get(at..).unwrap_or_default().get(1..).unwrap_or_default();
        let until = rest
            .iter()
            .position(|line| line.starts_with("error"))
            .unwrap_or(rest.len());
        let declared = rest.get(..until).and_then(declared_in);
        let is_type = note.contains(A_TYPE);
        match named.iter_mut().find(|(seen, ..)| *seen == item) {
            Some((_, held, _)) => {
                if held.is_none() {
                    *held = declared;
                }
            }
            None => named.push((item, declared, is_type)),
        }
    }
    named
        .into_iter()
        .map(|(item, declared, is_type)| stand_in(item, declared, is_type))
        .collect()
}

/// The stand-in Verus declares in what it said of one item, its lines trimmed, up to the `;` that ends it.
fn declared_in(said: &[&str]) -> Option<String> {
    let from = said.iter().position(|line| line.trim_start().starts_with(DECLARES))?;
    let mut held = Vec::new();
    let most = usize::try_from(STAND_IN_LINES.value().0).ok()?;
    for line in said.get(from..)?.get(1..)?.iter().take(most) {
        let text = line.trim();
        if text.is_empty() {
            return None;
        }
        held.push(text);
        if text.ends_with(';') {
            return Some(held.join("\n"));
        }
    }
    None
}

/// The stand-in for one item Verus named, or why there is none. A type Verus declares none for is declared as Verus declares
/// one, by its own path: one with parameters, or under a module of its home's own, rustc refuses, so Verus does not prove
/// the module.
fn stand_in(item: &str, declared: Option<String>, is_type: bool) -> Result<StandIn, ModuleStepFailed> {
    let home = if item.starts_with("core::") {
        CoreHome::Core
    } else if item.starts_with("alloc::") {
        CoreHome::Alloc
    } else {
        return Err(no_stand_in(format!(
            "{item} is neither core's nor alloc's, and only theirs may a module call without proof (decision 197 (a))"
        )));
    };
    // Verus names an item by where it is defined, and core::arch's are defined under core::core_arch.
    if item.starts_with("core::arch::") || item.starts_with("core::core_arch::") {
        return Err(no_stand_in(format!(
            "{item} is core::arch's, whose target intrinsics no module may call (decision 197 (a))"
        )));
    }
    if let Some((owner, method)) = item.split_once("%default%") {
        let module = owner
            .find("impl&")
            .and_then(|at| owner.get(..at))
            .unwrap_or(owner)
            .trim_end_matches(':');
        return Err(no_stand_in(format!(
            "{method}, which a type of {module} inherits from its trait, is a trait's inherited method the pinned Verus \
             can't take a stand-in for (decision 197 (a)): call the type's own method"
        )));
    }
    let declared = match declared {
        Some(declared) => declared,
        None if is_type => format!("#[verifier::external_type_specification]\npub struct Ex({item});"),
        None => return Err(no_stand_in(format!("the pinned Verus declares no stand-in for {item}"))),
    };
    let shaped = if declared.starts_with("pub assume_specification") {
        function_stand_in(&declared)
    } else {
        type_stand_in(&declared)
    };
    let Some((declaration, path, is_type)) = shaped else {
        return Err(no_stand_in(format!(
            "the stand-in the pinned Verus declares for {item} is not one that promises nothing: {}",
            declared.replace('\n', " ")
        )));
    };
    Ok(StandIn {
        declaration,
        path,
        home,
        is_type,
    })
}

/// Admission's refusal to give Verus a stand-in for an item, saying why.
fn no_stand_in(said: String) -> ModuleStepFailed {
    ModuleStepFailed::Refused {
        tool: "admission",
        would_not: "give Verus a stand-in",
        said,
    }
}

/// Whether this text holds none of [`NEVER`] as a word, no mark that opens a body, an attribute, a macro, a comment or a
/// literal, and one `;`, which ends it.
fn promises_nothing(text: &str) -> bool {
    let words = text.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    let marks = ['{', '}', '#', '!', '"', '/', '\\', '$', '@', '`'];
    words.into_iter().all(|word| !NEVER.contains(&word))
        && !text.contains(marks)
        && text.matches(';').count() == 1
        && text.ends_with(';')
}

/// A function's stand-in, `pub assume_specification<..> [path] (..) -> ..;`, as source names it, with the path a verdict
/// names it by.
fn function_stand_in(declared: &str) -> Option<(String, String, bool)> {
    let text = declared.replace('\n', " ");
    let rest = text.strip_prefix("pub assume_specification")?;
    let (generics, from_open) = rest.split_at_checked(rest.find('[')?)?;
    let (path, after) = enclosed(from_open, '[', ']')?;
    let named = as_source_names(path.trim())?;
    let declaration = format!(
        "pub assume_specification{}[{named}]{}",
        from_alloc(generics),
        bound_for_every_lifetime(generics, &from_alloc(after))
    );
    promises_nothing(&declaration).then(|| (declaration, shown(&named), false))
}

/// The where clause of a stand-in with each bound for every lifetime said so again: the pinned Verus writes
/// `str::ends_with`'s `for<'a> P::Searcher<'a>: ReverseSearcher<'a>` without its `for<'a>`, which rustc refuses
/// (E0261). A lifetime a predicate names that the generics do not declare can only be one its binder declared, so
/// each such predicate is bound for those lifetimes again, and one that names only declared lifetimes is kept as is.
fn bound_for_every_lifetime(generics: &str, after: &str) -> String {
    let Some((signature, clause)) = after
        .find(" where ")
        .and_then(|at| at.checked_add(" where ".len()))
        .and_then(|at| after.split_at_checked(at))
    else {
        return after.to_string();
    };
    let declared = lifetimes_in(generics);
    let mut bound = String::from(signature);
    let mut predicate = String::new();
    let mut depth = 0usize;
    let mut previous = ' ';
    for c in clause.chars() {
        match c {
            '<' | '(' | '[' => depth = depth.saturating_add(1),
            '>' if previous != '-' => depth = depth.saturating_sub(1),
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && (c == ',' || c == ';') {
            bound.push_str(&bound_again(&predicate, &declared));
            bound.push(c);
            predicate.clear();
        } else {
            predicate.push(c);
        }
        previous = c;
    }
    bound.push_str(&bound_again(&predicate, &declared));
    bound
}

/// One where predicate, bound for each lifetime it names that `declared` does not hold, unless it is bound already.
fn bound_again(predicate: &str, declared: &[String]) -> String {
    let text = predicate.trim_start();
    let space = predicate.strip_suffix(text).unwrap_or_default();
    let mut free: Vec<String> = Vec::new();
    for lifetime in lifetimes_in(text) {
        if lifetime != "'static" && lifetime != "'_" && !declared.contains(&lifetime) && !free.contains(&lifetime) {
            free.push(lifetime);
        }
    }
    if free.is_empty() || text.starts_with("for<") {
        return predicate.to_string();
    }
    format!("{space}for<{}> {text}", free.join(", "))
}

/// Each lifetime this text names, `'` and the word after it, in order.
fn lifetimes_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('\'') {
        let after = rest.get(at..).and_then(|from| from.get(1..)).unwrap_or_default();
        let word: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        if !word.is_empty() {
            found.push(format!("'{word}"));
        }
        rest = after.get(word.len()..).unwrap_or_default();
    }
    found
}

/// A type's stand-in, its attributes and `pub struct Ex..(path)`, made opaque, `external_body`, so Verus reads nothing
/// inside it, under a name of its own, with the path a verdict names it by.
fn type_stand_in(declared: &str) -> Option<(String, String, bool)> {
    let mut lines = declared.lines();
    let mut attributes = Vec::new();
    let mut struct_line = None;
    for line in lines.by_ref() {
        if line.starts_with("pub struct ") {
            struct_line = Some(line);
            break;
        }
        let recursive = [
            "#[verifier::reject_recursive_types(",
            "#[verifier::accept_recursive_types(",
        ]
        .iter()
        .find_map(|start| line.strip_prefix(start).map(|rest| (*start, rest)));
        match recursive {
            Some((start, rest)) => {
                let parameter = rest.strip_suffix(")]")?;
                if parameter.is_empty() || !parameter.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return None;
                }
                attributes.push(format!("{start}{parameter})]"));
            }
            None if line == "#[verifier::external_type_specification]" => {}
            None => return None,
        }
    }
    let rest: Vec<&str> = lines.collect();
    let struct_text = std::iter::once(struct_line?)
        .chain(rest)
        .collect::<Vec<&str>>()
        .join(" ");
    let after_name = struct_text.strip_prefix("pub struct Ex")?;
    let (named, from_open) = after_name.split_at_checked(after_name.find('(')?)?;
    let (wrapped, tail) = enclosed(from_open, '(', ')')?;
    let wrapped = from_alloc(wrapped.trim());
    let path = wrapped.split('<').next().unwrap_or_default().trim().to_string();
    if path.is_empty() || !path.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':') {
        return None;
    }
    let generics = named.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
    let opaque = format!("TemperOpaque_{}", path.replace("::", "_"));
    let tail = from_alloc(tail);
    let body = format!("pub struct {opaque}{generics}({wrapped}){tail}");
    if !promises_nothing(&body) {
        return None;
    }
    let mut declaration = attributes.join("\n");
    if !declaration.is_empty() {
        declaration.push('\n');
    }
    declaration.push_str("#[verifier::external_type_specification]\n#[verifier::external_body]\n");
    declaration.push_str(&body);
    Some((declaration, path, true))
}

/// What this text holds inside the mark it opens with and the one that closes it, counting what opens again inside it,
/// and what follows that.
fn enclosed(text: &str, opens: char, closes: char) -> Option<(&str, &str)> {
    if !text.starts_with(opens) {
        return None;
    }
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        if c == opens {
            depth = depth.checked_add(1)?;
        } else if c == closes {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                let (inside, after) = text.split_at_checked(at)?;
                return Some((inside.get(opens.len_utf8()..)?, after.get(closes.len_utf8()..)?));
            }
        }
    }
    None
}

/// A function's path as source names it: Verus names an inherent method by where it is defined,
/// `std::char::methods::<impl char>::from_u32`, which is no path a source can write, and source names it by its type,
/// `<char>::from_u32`.
fn as_source_names(path: &str) -> Option<String> {
    let Some(at) = path.find("<impl ") else {
        return Some(from_alloc(path));
    };
    let (_, from_impl) = path.split_at_checked(at)?;
    let (owner, method) = enclosed(from_impl, '<', '>')?;
    let owner = owner.strip_prefix("impl ")?.trim();
    Some(from_alloc(&format!("<{owner}>{method}")))
}

/// What names alloc's, by the path the standard library gives each of its modules, as a module's file names it: a
/// module's file declares no `extern crate alloc`.
fn from_alloc(text: &str) -> String {
    let mut named = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.find("alloc::").and_then(|at| rest.split_at_checked(at)) {
        named.push_str(before);
        let follows_a_word = before
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        named.push_str(if follows_a_word { "alloc::" } else { "std::" });
        rest = after.get("alloc::".len()..).unwrap_or_default();
    }
    named.push_str(rest);
    named
}

/// How a verdict names a function: `char::from_u32` for `<char>::from_u32`, and any other path as it is.
fn shown(path: &str) -> String {
    if let Some((owner, rest)) = enclosed(path, '<', '>')
        && !owner.contains(' ')
    {
        return format!("{owner}{rest}");
    }
    path.to_string()
}

/// What Verus reads of these: each one's stand-in, in order.
pub fn stand_ins_text(given: &[StandIn]) -> String {
    let mut text = String::new();
    for one in given {
        text.push_str(&one.declaration);
        text.push('\n');
    }
    text
}
