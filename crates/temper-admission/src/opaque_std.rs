//! What a module's source may call of Rust's floats (Sesh, decision 175: "One rule, opaque std"): f64's and f32's own
//! functions, pure, stable and safe, as the pinned toolchain's core and standard library have them, each as opaque.
//! Verus reads each one a source calls as a function of its signature and nothing else, with no `ensures`, so it returns
//! some value of its type and a proof rests on nothing about which: a module that calls one is still held to its whole
//! contract, whatever it returns. The one thing trusted of each is that it gives the same bits on every node, which
//! WebAssembly gives a module and the pinned compiler's NaN canonicalisation finishes. unsafe, extern and I/O stay out of
//! module source (`crate::modules::module_source_refusal`), and a verdict names every one its modules' sources call,
//! after the kernel's trusted base.
//!
//! A module is built with Rust's standard library for `wasm32-unknown-unknown`, with nothing handed in but its one
//! import (Sesh, decision 191 (o): "On modules, yes, so let's do it"), so rustc builds each of these from the toolchain's
//! own code: floor, ceil, trunc, sqrt and abs as WebAssembly's own instructions, the rest as the toolchain's code inside
//! the module. No copy of libm is held here. `clamp` is one of them (Sesh, decision 192 (e)): it stops on crossed or NaN
//! bounds, and a stop in a module ends its call failed, as any trap does (S-MODULE-09), so its stand-in, like every one,
//! has no requires and promises nothing. A cast between a float and an integer is Rust's own `as`, which
//! saturates, and no function: Verus reads it, and rustc builds it as it builds any Rust.

use std::collections::BTreeSet;

/// One of the tables of f64's and f32's own a module's source may call, each function both floats have.
struct Table {
    /// Where its functions come from.
    home: Home,
    /// The type a verdict names one under, with `{f}` for its float; [`path_of`] writes the rest.
    path: &'static str,
    /// The type Verus names one under, the same way.
    target: &'static str,
    /// Each function: the word a source calls it by, and its signature, with `{f}` for its float, `{u}` for the
    /// unsigned integer of the float's width and `{n}` for the float's bytes.
    rows: &'static [(&'static str, &'static str)],
}

/// Each float, with the unsigned integer of its width and its bytes.
const FLOATS: [(&str, &str, &str); 2] = [("f64", "u64", "8"), ("f32", "u32", "4")];

/// The tables in the order a verdict has always named them: core's, core's reading of text, the standard library's;
/// within each, f64's functions and then f32's.
const TABLES: [Table; 3] = [
    Table {
        home: Home::Core,
        path: "{f}",
        target: "<{f}>",
        rows: CORE,
    },
    Table {
        home: Home::Core,
        path: "<{f} as FromStr>",
        target: "<{f} as core::str::FromStr>",
        rows: &[("from_str", "(text: &str) -> Result<{f}, core::num::ParseFloatError>")],
    },
    Table {
        home: Home::Std,
        path: "{f}",
        target: "<{f}>",
        rows: STD,
    },
];

/// f64's and f32's own in core, stable and safe.
const CORE: &[(&str, &str)] = &[
    ("is_nan", "(x: {f}) -> bool"),
    ("is_infinite", "(x: {f}) -> bool"),
    ("is_finite", "(x: {f}) -> bool"),
    ("is_subnormal", "(x: {f}) -> bool"),
    ("is_normal", "(x: {f}) -> bool"),
    ("classify", "(x: {f}) -> core::num::FpCategory"),
    ("is_sign_positive", "(x: {f}) -> bool"),
    ("is_sign_negative", "(x: {f}) -> bool"),
    ("next_up", "(x: {f}) -> {f}"),
    ("next_down", "(x: {f}) -> {f}"),
    ("recip", "(x: {f}) -> {f}"),
    ("to_degrees", "(x: {f}) -> {f}"),
    ("to_radians", "(x: {f}) -> {f}"),
    ("max", "(x: {f}, other: {f}) -> {f}"),
    ("clamp", "(x: {f}, min: {f}, max: {f}) -> {f}"),
    ("min", "(x: {f}, other: {f}) -> {f}"),
    ("midpoint", "(x: {f}, other: {f}) -> {f}"),
    ("to_bits", "(x: {f}) -> {u}"),
    ("from_bits", "(v: {u}) -> {f}"),
    ("to_be_bytes", "(x: {f}) -> [u8; {n}]"),
    ("to_le_bytes", "(x: {f}) -> [u8; {n}]"),
    ("to_ne_bytes", "(x: {f}) -> [u8; {n}]"),
    ("from_be_bytes", "(bytes: [u8; {n}]) -> {f}"),
    ("from_le_bytes", "(bytes: [u8; {n}]) -> {f}"),
    ("from_ne_bytes", "(bytes: [u8; {n}]) -> {f}"),
    ("total_cmp", "(x: &{f}, other: &{f}) -> core::cmp::Ordering"),
    ("abs", "(x: {f}) -> {f}"),
    ("signum", "(x: {f}) -> {f}"),
    ("copysign", "(x: {f}, sign: {f}) -> {f}"),
];

/// f64's and f32's own in the standard library and not in core, stable, safe and pure.
const STD: &[(&str, &str)] = &[
    ("floor", "(x: {f}) -> {f}"),
    ("ceil", "(x: {f}) -> {f}"),
    ("round", "(x: {f}) -> {f}"),
    ("round_ties_even", "(x: {f}) -> {f}"),
    ("trunc", "(x: {f}) -> {f}"),
    ("fract", "(x: {f}) -> {f}"),
    ("sqrt", "(x: {f}) -> {f}"),
    ("cbrt", "(x: {f}) -> {f}"),
    ("exp", "(x: {f}) -> {f}"),
    ("exp2", "(x: {f}) -> {f}"),
    ("exp_m1", "(x: {f}) -> {f}"),
    ("ln", "(x: {f}) -> {f}"),
    ("ln_1p", "(x: {f}) -> {f}"),
    ("log2", "(x: {f}) -> {f}"),
    ("log10", "(x: {f}) -> {f}"),
    ("sin", "(x: {f}) -> {f}"),
    ("cos", "(x: {f}) -> {f}"),
    ("tan", "(x: {f}) -> {f}"),
    ("asin", "(x: {f}) -> {f}"),
    ("acos", "(x: {f}) -> {f}"),
    ("atan", "(x: {f}) -> {f}"),
    ("sinh", "(x: {f}) -> {f}"),
    ("cosh", "(x: {f}) -> {f}"),
    ("tanh", "(x: {f}) -> {f}"),
    ("asinh", "(x: {f}) -> {f}"),
    ("acosh", "(x: {f}) -> {f}"),
    ("atanh", "(x: {f}) -> {f}"),
    ("powf", "(x: {f}, n: {f}) -> {f}"),
    ("log", "(x: {f}, base: {f}) -> {f}"),
    ("hypot", "(x: {f}, other: {f}) -> {f}"),
    ("atan2", "(x: {f}, other: {f}) -> {f}"),
    ("div_euclid", "(x: {f}, rhs: {f}) -> {f}"),
    ("rem_euclid", "(x: {f}, rhs: {f}) -> {f}"),
    ("powi", "(x: {f}, n: i32) -> {f}"),
    ("mul_add", "(x: {f}, a: {f}, b: {f}) -> {f}"),
    ("sin_cos", "(x: {f}) -> ({f}, {f})"),
];

/// What core's reading of text gives when the text is no number, a type Verus reads nothing inside.
const PARSE_FLOAT_ERROR: &str = "#[verifier::external_type_specification]\n#[verifier::external_body]\npub struct ExParseFloatError(core::num::ParseFloatError);";

/// What kind of value `classify` says a float is, a type Verus reads nothing inside.
const FP_CATEGORY: &str = "#[verifier::external_type_specification]\n#[verifier::external_body]\npub struct ExFpCategory(core::num::FpCategory);";

/// The types of core's a function of core may take or give that Verus has no reading of, each with what Verus reads of
/// it first. It comes once, before the first function whose signature names it.
const NEEDS: [(&str, &str); 2] = [
    ("core::num::FpCategory", FP_CATEGORY),
    ("core::num::ParseFloatError", PARSE_FLOAT_ERROR),
];

/// Every function a module's source may call, in [`TABLES`]' order, with the word a source calls it by and its float.
fn stand_ins() -> impl Iterator<Item = (&'static str, &'static str, Opaque)> {
    TABLES.iter().flat_map(|table| {
        FLOATS.iter().flat_map(move |&(float, unsigned, bytes)| {
            table.rows.iter().map(move |&(called, signature)| {
                let fill = |form: &str| {
                    form.replace("{f}", float)
                        .replace("{u}", unsigned)
                        .replace("{n}", bytes)
                };
                let signature = fill(signature);
                let needs = NEEDS
                    .iter()
                    .find(|(named, _)| signature.contains(named))
                    .map(|(_, needs)| *needs);
                let proof = format!(
                    "pub assume_specification[ {} ]{signature};",
                    path_of(&fill(table.target), called)
                );
                let one = Opaque {
                    path: path_of(&fill(table.path), called),
                    home: table.home,
                    proof,
                    needs,
                };
                (called, float, one)
            })
        })
    })
}

/// A function's path, the one place one is written out: the type it is under, then `::`, then its name.
fn path_of(under: &str, called: &str) -> String {
    [under, "::", called].concat()
}

/// Where a function a module may call comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// Rust's core, as the pinned toolchain builds it.
    Core,
    /// Rust's standard library, as the pinned toolchain builds it for `wasm32-unknown-unknown`.
    Std,
}

/// A function of core or the standard library a module's source calls, as admission gives it to Verus and names it in a
/// verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opaque {
    /// How a verdict names it: `f64::max`, `<f64 as FromStr>::from_str`, `f64::floor`.
    pub path: String,
    /// Where it comes from.
    pub home: Home,
    /// What Verus reads of it: its signature, with no promise.
    proof: String,
    /// What Verus reads before it, if anything.
    needs: Option<&'static str>,
}

impl Opaque {
    /// What Verus reads of it.
    pub fn proof(&self) -> &str {
        &self.proof
    }

    /// What a verdict says of it, after its path.
    pub fn why(&self) -> &'static str {
        if STOPS.contains(&self.path.as_str()) {
            return STOPS_WHY;
        }
        match self.home {
            Home::Core => CORE_WHY,
            Home::Std => STD_WHY,
        }
    }
}

/// What a verdict says of a function of core's.
const CORE_WHY: &str = "core's own, as the pinned toolchain builds it; Verus reads it as some value of its type and \
                        nothing more, and it is trusted only to give the same bits on every node, by WebAssembly and \
                        NaN canonicalisation (decision 175)";

/// The functions of core's that stop on some inputs, rather than return: `clamp`, on crossed or NaN bounds.
const STOPS: &[&str] = &["f64::clamp", "f32::clamp"];

/// What a verdict says of one of [`STOPS`]: it is trusted, as every other, only to give the same bits on every node, and
/// where it stops, the module's call ends failed, as any trap does (S-MODULE-09, decision 192 (e)), with nothing answered.
const STOPS_WHY: &str = "core's own, as the pinned toolchain builds it; Verus reads it as some value of its type and \
                         nothing more, though on crossed or NaN bounds it stops, and then the module's call ends failed \
                         as any trap does; it is trusted only to give the same bits on every node, by WebAssembly and \
                         NaN canonicalisation (decisions 175 and 192 (e))";

/// What a verdict says of a function of the standard library's.
const STD_WHY: &str = "the standard library's own, as the pinned toolchain builds it for wasm32-unknown-unknown; Verus \
                       reads it as some value of its type and nothing more, and it is trusted only to give the same \
                       bits on every node, by WebAssembly and NaN canonicalisation (decisions 175 and 191 (o))";

/// Each function of core's and the standard library's floats this source calls, by the words and marks it holds. A
/// function is called as a method, `.<function>(`, or by its type's path, `f64::<function>` or `<..>::<function>`, and
/// only when the source names that function's float: a word holding `f64` or `f32`, as a type, a cast or a literal's
/// suffix does. A word that only shares a function's name, such as a local `exp` or a field `max`, calls nothing. A
/// source holds no attribute and defines no macro, and rustc calls no method on a float whose type nothing names; any
/// other call of one, a library macro's expansion among them, is given no stand-in, so Verus refuses it, and nothing is
/// taken on trust that the verdict does not name.
pub fn named_by(lexemes: &[String]) -> Vec<Opaque> {
    let mut by_path: BTreeSet<&str> = BTreeSet::new();
    let mut by_method: BTreeSet<&str> = BTreeSet::new();
    for rest in (0..lexemes.len()).filter_map(|index| lexemes.get(index..)) {
        if let [mark, called, open, ..] = rest
            && mark == "."
            && open == "("
        {
            by_method.insert(called.as_str());
        }
        let [owner, colon, again, after, ..] = rest else {
            continue;
        };
        if colon == ":" && again == ":" && (owner == "f64" || owner == "f32" || owner == ">") {
            by_path.insert(after.as_str());
        }
    }
    let float_named = |float: &str| lexemes.iter().any(|word| word.contains(float));
    let is_called = |called: &str| by_method.contains(called) || by_path.contains(called);
    stand_ins()
        .filter(|(called, float, _)| is_called(called) && float_named(float))
        .map(|(_, _, one)| one)
        .collect()
}

/// Every function of core's and the standard library's floats a module may call, as a source that calls each would
/// have them.
pub fn every_one() -> Vec<Opaque> {
    let mut lexemes: Vec<String> = Vec::new();
    for (called, _) in TABLES.iter().flat_map(|table| table.rows) {
        lexemes.extend([".", called, "("].map(ToString::to_string));
    }
    lexemes.extend(["f64", "f32"].map(ToString::to_string));
    named_by(&lexemes)
}

/// What Verus reads of these: each one's signature, promising nothing, and once before the first that needs it, what
/// Verus needs to read it.
pub fn proof_text(named: &[Opaque]) -> String {
    let mut text = String::new();
    let mut read: BTreeSet<&str> = BTreeSet::new();
    for one in named {
        if let Some(needs) = one.needs
            && read.insert(needs)
        {
            text.push_str(needs);
            text.push('\n');
        }
        text.push_str(&one.proof);
        text.push('\n');
    }
    text
}
