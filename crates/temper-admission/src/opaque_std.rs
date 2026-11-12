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

/// One function of f64's or f32's a module's source may call, of core's or the standard library's.
struct Core {
    /// How a verdict names it.
    path: &'static str,
    /// The word a source calls it by.
    called: &'static str,
    /// Its float, which a source names when it calls it.
    float: &'static str,
    /// What Verus reads of it: its signature, with no promise.
    proof: &'static str,
}

/// What Verus needs to read a function of core that takes or gives one of core's types Verus has no reading of: the
/// type, as one it reads nothing inside. It comes once, before the first function that needs it.
struct Needs {
    /// The function that needs it, by its path.
    path: &'static str,
    /// What Verus reads first.
    proof: &'static str,
}

/// f64's and f32's own in core, stable and safe.
const CORE: &[Core] = &[
    Core {
        path: "f64::is_nan",
        called: "is_nan",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_nan ](x: f64) -> bool;",
    },
    Core {
        path: "f64::is_infinite",
        called: "is_infinite",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_infinite ](x: f64) -> bool;",
    },
    Core {
        path: "f64::is_finite",
        called: "is_finite",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_finite ](x: f64) -> bool;",
    },
    Core {
        path: "f64::is_subnormal",
        called: "is_subnormal",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_subnormal ](x: f64) -> bool;",
    },
    Core {
        path: "f64::is_normal",
        called: "is_normal",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_normal ](x: f64) -> bool;",
    },
    Core {
        path: "f64::classify",
        called: "classify",
        float: "f64",
        proof: "pub assume_specification[ <f64>::classify ](x: f64) -> core::num::FpCategory;",
    },
    Core {
        path: "f64::is_sign_positive",
        called: "is_sign_positive",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_sign_positive ](x: f64) -> bool;",
    },
    Core {
        path: "f64::is_sign_negative",
        called: "is_sign_negative",
        float: "f64",
        proof: "pub assume_specification[ <f64>::is_sign_negative ](x: f64) -> bool;",
    },
    Core {
        path: "f64::next_up",
        called: "next_up",
        float: "f64",
        proof: "pub assume_specification[ <f64>::next_up ](x: f64) -> f64;",
    },
    Core {
        path: "f64::next_down",
        called: "next_down",
        float: "f64",
        proof: "pub assume_specification[ <f64>::next_down ](x: f64) -> f64;",
    },
    Core {
        path: "f64::recip",
        called: "recip",
        float: "f64",
        proof: "pub assume_specification[ <f64>::recip ](x: f64) -> f64;",
    },
    Core {
        path: "f64::to_degrees",
        called: "to_degrees",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_degrees ](x: f64) -> f64;",
    },
    Core {
        path: "f64::to_radians",
        called: "to_radians",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_radians ](x: f64) -> f64;",
    },
    Core {
        path: "f64::max",
        called: "max",
        float: "f64",
        proof: "pub assume_specification[ <f64>::max ](x: f64, other: f64) -> f64;",
    },
    Core {
        path: "f64::clamp",
        called: "clamp",
        float: "f64",
        proof: "pub assume_specification[ <f64>::clamp ](x: f64, min: f64, max: f64) -> f64;",
    },
    Core {
        path: "f64::min",
        called: "min",
        float: "f64",
        proof: "pub assume_specification[ <f64>::min ](x: f64, other: f64) -> f64;",
    },
    Core {
        path: "f64::midpoint",
        called: "midpoint",
        float: "f64",
        proof: "pub assume_specification[ <f64>::midpoint ](x: f64, other: f64) -> f64;",
    },
    Core {
        path: "f64::to_bits",
        called: "to_bits",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_bits ](x: f64) -> u64;",
    },
    Core {
        path: "f64::from_bits",
        called: "from_bits",
        float: "f64",
        proof: "pub assume_specification[ <f64>::from_bits ](v: u64) -> f64;",
    },
    Core {
        path: "f64::to_be_bytes",
        called: "to_be_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_be_bytes ](x: f64) -> [u8; 8];",
    },
    Core {
        path: "f64::to_le_bytes",
        called: "to_le_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_le_bytes ](x: f64) -> [u8; 8];",
    },
    Core {
        path: "f64::to_ne_bytes",
        called: "to_ne_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::to_ne_bytes ](x: f64) -> [u8; 8];",
    },
    Core {
        path: "f64::from_be_bytes",
        called: "from_be_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::from_be_bytes ](bytes: [u8; 8]) -> f64;",
    },
    Core {
        path: "f64::from_le_bytes",
        called: "from_le_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::from_le_bytes ](bytes: [u8; 8]) -> f64;",
    },
    Core {
        path: "f64::from_ne_bytes",
        called: "from_ne_bytes",
        float: "f64",
        proof: "pub assume_specification[ <f64>::from_ne_bytes ](bytes: [u8; 8]) -> f64;",
    },
    Core {
        path: "f64::total_cmp",
        called: "total_cmp",
        float: "f64",
        proof: "pub assume_specification[ <f64>::total_cmp ](x: &f64, other: &f64) -> core::cmp::Ordering;",
    },
    Core {
        path: "f64::abs",
        called: "abs",
        float: "f64",
        proof: "pub assume_specification[ <f64>::abs ](x: f64) -> f64;",
    },
    Core {
        path: "f64::signum",
        called: "signum",
        float: "f64",
        proof: "pub assume_specification[ <f64>::signum ](x: f64) -> f64;",
    },
    Core {
        path: "f64::copysign",
        called: "copysign",
        float: "f64",
        proof: "pub assume_specification[ <f64>::copysign ](x: f64, sign: f64) -> f64;",
    },
    Core {
        path: "f32::is_nan",
        called: "is_nan",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_nan ](x: f32) -> bool;",
    },
    Core {
        path: "f32::is_infinite",
        called: "is_infinite",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_infinite ](x: f32) -> bool;",
    },
    Core {
        path: "f32::is_finite",
        called: "is_finite",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_finite ](x: f32) -> bool;",
    },
    Core {
        path: "f32::is_subnormal",
        called: "is_subnormal",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_subnormal ](x: f32) -> bool;",
    },
    Core {
        path: "f32::is_normal",
        called: "is_normal",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_normal ](x: f32) -> bool;",
    },
    Core {
        path: "f32::classify",
        called: "classify",
        float: "f32",
        proof: "pub assume_specification[ <f32>::classify ](x: f32) -> core::num::FpCategory;",
    },
    Core {
        path: "f32::is_sign_positive",
        called: "is_sign_positive",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_sign_positive ](x: f32) -> bool;",
    },
    Core {
        path: "f32::is_sign_negative",
        called: "is_sign_negative",
        float: "f32",
        proof: "pub assume_specification[ <f32>::is_sign_negative ](x: f32) -> bool;",
    },
    Core {
        path: "f32::next_up",
        called: "next_up",
        float: "f32",
        proof: "pub assume_specification[ <f32>::next_up ](x: f32) -> f32;",
    },
    Core {
        path: "f32::next_down",
        called: "next_down",
        float: "f32",
        proof: "pub assume_specification[ <f32>::next_down ](x: f32) -> f32;",
    },
    Core {
        path: "f32::recip",
        called: "recip",
        float: "f32",
        proof: "pub assume_specification[ <f32>::recip ](x: f32) -> f32;",
    },
    Core {
        path: "f32::to_degrees",
        called: "to_degrees",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_degrees ](x: f32) -> f32;",
    },
    Core {
        path: "f32::to_radians",
        called: "to_radians",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_radians ](x: f32) -> f32;",
    },
    Core {
        path: "f32::max",
        called: "max",
        float: "f32",
        proof: "pub assume_specification[ <f32>::max ](x: f32, other: f32) -> f32;",
    },
    Core {
        path: "f32::clamp",
        called: "clamp",
        float: "f32",
        proof: "pub assume_specification[ <f32>::clamp ](x: f32, min: f32, max: f32) -> f32;",
    },
    Core {
        path: "f32::min",
        called: "min",
        float: "f32",
        proof: "pub assume_specification[ <f32>::min ](x: f32, other: f32) -> f32;",
    },
    Core {
        path: "f32::midpoint",
        called: "midpoint",
        float: "f32",
        proof: "pub assume_specification[ <f32>::midpoint ](x: f32, other: f32) -> f32;",
    },
    Core {
        path: "f32::to_bits",
        called: "to_bits",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_bits ](x: f32) -> u32;",
    },
    Core {
        path: "f32::from_bits",
        called: "from_bits",
        float: "f32",
        proof: "pub assume_specification[ <f32>::from_bits ](v: u32) -> f32;",
    },
    Core {
        path: "f32::to_be_bytes",
        called: "to_be_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_be_bytes ](x: f32) -> [u8; 4];",
    },
    Core {
        path: "f32::to_le_bytes",
        called: "to_le_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_le_bytes ](x: f32) -> [u8; 4];",
    },
    Core {
        path: "f32::to_ne_bytes",
        called: "to_ne_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::to_ne_bytes ](x: f32) -> [u8; 4];",
    },
    Core {
        path: "f32::from_be_bytes",
        called: "from_be_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::from_be_bytes ](bytes: [u8; 4]) -> f32;",
    },
    Core {
        path: "f32::from_le_bytes",
        called: "from_le_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::from_le_bytes ](bytes: [u8; 4]) -> f32;",
    },
    Core {
        path: "f32::from_ne_bytes",
        called: "from_ne_bytes",
        float: "f32",
        proof: "pub assume_specification[ <f32>::from_ne_bytes ](bytes: [u8; 4]) -> f32;",
    },
    Core {
        path: "f32::total_cmp",
        called: "total_cmp",
        float: "f32",
        proof: "pub assume_specification[ <f32>::total_cmp ](x: &f32, other: &f32) -> core::cmp::Ordering;",
    },
    Core {
        path: "f32::abs",
        called: "abs",
        float: "f32",
        proof: "pub assume_specification[ <f32>::abs ](x: f32) -> f32;",
    },
    Core {
        path: "f32::signum",
        called: "signum",
        float: "f32",
        proof: "pub assume_specification[ <f32>::signum ](x: f32) -> f32;",
    },
    Core {
        path: "f32::copysign",
        called: "copysign",
        float: "f32",
        proof: "pub assume_specification[ <f32>::copysign ](x: f32, sign: f32) -> f32;",
    },
    Core {
        path: "<f64 as FromStr>::from_str",
        called: "from_str",
        float: "f64",
        proof: "pub assume_specification[ <f64 as core::str::FromStr>::from_str ](text: &str) -> Result<f64, core::num::ParseFloatError>;",
    },
    Core {
        path: "<f32 as FromStr>::from_str",
        called: "from_str",
        float: "f32",
        proof: "pub assume_specification[ <f32 as core::str::FromStr>::from_str ](text: &str) -> Result<f32, core::num::ParseFloatError>;",
    },
];

/// What core's reading of text gives when the text is no number, a type Verus reads nothing inside.
const PARSE_FLOAT_ERROR: &str = "#[verifier::external_type_specification]\n#[verifier::external_body]\npub struct ExParseFloatError(core::num::ParseFloatError);";

/// What kind of value `classify` says a float is, a type Verus reads nothing inside.
const FP_CATEGORY: &str = "#[verifier::external_type_specification]\n#[verifier::external_body]\npub struct ExFpCategory(core::num::FpCategory);";

/// What Verus reads before the functions of core that need it.
const NEEDS: &[Needs] = &[
    Needs {
        path: "f64::classify",
        proof: FP_CATEGORY,
    },
    Needs {
        path: "f32::classify",
        proof: FP_CATEGORY,
    },
    Needs {
        path: "<f64 as FromStr>::from_str",
        proof: PARSE_FLOAT_ERROR,
    },
    Needs {
        path: "<f32 as FromStr>::from_str",
        proof: PARSE_FLOAT_ERROR,
    },
];

/// f64's and f32's own in the standard library and not in core, stable, safe and pure.
const STD: &[Core] = &[
    Core {
        path: "f64::floor",
        called: "floor",
        float: "f64",
        proof: "pub assume_specification[ <f64>::floor ](x: f64) -> f64;",
    },
    Core {
        path: "f64::ceil",
        called: "ceil",
        float: "f64",
        proof: "pub assume_specification[ <f64>::ceil ](x: f64) -> f64;",
    },
    Core {
        path: "f64::round",
        called: "round",
        float: "f64",
        proof: "pub assume_specification[ <f64>::round ](x: f64) -> f64;",
    },
    Core {
        path: "f64::round_ties_even",
        called: "round_ties_even",
        float: "f64",
        proof: "pub assume_specification[ <f64>::round_ties_even ](x: f64) -> f64;",
    },
    Core {
        path: "f64::trunc",
        called: "trunc",
        float: "f64",
        proof: "pub assume_specification[ <f64>::trunc ](x: f64) -> f64;",
    },
    Core {
        path: "f64::fract",
        called: "fract",
        float: "f64",
        proof: "pub assume_specification[ <f64>::fract ](x: f64) -> f64;",
    },
    Core {
        path: "f64::sqrt",
        called: "sqrt",
        float: "f64",
        proof: "pub assume_specification[ <f64>::sqrt ](x: f64) -> f64;",
    },
    Core {
        path: "f64::cbrt",
        called: "cbrt",
        float: "f64",
        proof: "pub assume_specification[ <f64>::cbrt ](x: f64) -> f64;",
    },
    Core {
        path: "f64::exp",
        called: "exp",
        float: "f64",
        proof: "pub assume_specification[ <f64>::exp ](x: f64) -> f64;",
    },
    Core {
        path: "f64::exp2",
        called: "exp2",
        float: "f64",
        proof: "pub assume_specification[ <f64>::exp2 ](x: f64) -> f64;",
    },
    Core {
        path: "f64::exp_m1",
        called: "exp_m1",
        float: "f64",
        proof: "pub assume_specification[ <f64>::exp_m1 ](x: f64) -> f64;",
    },
    Core {
        path: "f64::ln",
        called: "ln",
        float: "f64",
        proof: "pub assume_specification[ <f64>::ln ](x: f64) -> f64;",
    },
    Core {
        path: "f64::ln_1p",
        called: "ln_1p",
        float: "f64",
        proof: "pub assume_specification[ <f64>::ln_1p ](x: f64) -> f64;",
    },
    Core {
        path: "f64::log2",
        called: "log2",
        float: "f64",
        proof: "pub assume_specification[ <f64>::log2 ](x: f64) -> f64;",
    },
    Core {
        path: "f64::log10",
        called: "log10",
        float: "f64",
        proof: "pub assume_specification[ <f64>::log10 ](x: f64) -> f64;",
    },
    Core {
        path: "f64::sin",
        called: "sin",
        float: "f64",
        proof: "pub assume_specification[ <f64>::sin ](x: f64) -> f64;",
    },
    Core {
        path: "f64::cos",
        called: "cos",
        float: "f64",
        proof: "pub assume_specification[ <f64>::cos ](x: f64) -> f64;",
    },
    Core {
        path: "f64::tan",
        called: "tan",
        float: "f64",
        proof: "pub assume_specification[ <f64>::tan ](x: f64) -> f64;",
    },
    Core {
        path: "f64::asin",
        called: "asin",
        float: "f64",
        proof: "pub assume_specification[ <f64>::asin ](x: f64) -> f64;",
    },
    Core {
        path: "f64::acos",
        called: "acos",
        float: "f64",
        proof: "pub assume_specification[ <f64>::acos ](x: f64) -> f64;",
    },
    Core {
        path: "f64::atan",
        called: "atan",
        float: "f64",
        proof: "pub assume_specification[ <f64>::atan ](x: f64) -> f64;",
    },
    Core {
        path: "f64::sinh",
        called: "sinh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::sinh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::cosh",
        called: "cosh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::cosh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::tanh",
        called: "tanh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::tanh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::asinh",
        called: "asinh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::asinh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::acosh",
        called: "acosh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::acosh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::atanh",
        called: "atanh",
        float: "f64",
        proof: "pub assume_specification[ <f64>::atanh ](x: f64) -> f64;",
    },
    Core {
        path: "f64::powf",
        called: "powf",
        float: "f64",
        proof: "pub assume_specification[ <f64>::powf ](x: f64, n: f64) -> f64;",
    },
    Core {
        path: "f64::log",
        called: "log",
        float: "f64",
        proof: "pub assume_specification[ <f64>::log ](x: f64, base: f64) -> f64;",
    },
    Core {
        path: "f64::hypot",
        called: "hypot",
        float: "f64",
        proof: "pub assume_specification[ <f64>::hypot ](x: f64, other: f64) -> f64;",
    },
    Core {
        path: "f64::atan2",
        called: "atan2",
        float: "f64",
        proof: "pub assume_specification[ <f64>::atan2 ](x: f64, other: f64) -> f64;",
    },
    Core {
        path: "f64::div_euclid",
        called: "div_euclid",
        float: "f64",
        proof: "pub assume_specification[ <f64>::div_euclid ](x: f64, rhs: f64) -> f64;",
    },
    Core {
        path: "f64::rem_euclid",
        called: "rem_euclid",
        float: "f64",
        proof: "pub assume_specification[ <f64>::rem_euclid ](x: f64, rhs: f64) -> f64;",
    },
    Core {
        path: "f64::powi",
        called: "powi",
        float: "f64",
        proof: "pub assume_specification[ <f64>::powi ](x: f64, n: i32) -> f64;",
    },
    Core {
        path: "f64::mul_add",
        called: "mul_add",
        float: "f64",
        proof: "pub assume_specification[ <f64>::mul_add ](x: f64, a: f64, b: f64) -> f64;",
    },
    Core {
        path: "f64::sin_cos",
        called: "sin_cos",
        float: "f64",
        proof: "pub assume_specification[ <f64>::sin_cos ](x: f64) -> (f64, f64);",
    },
    Core {
        path: "f32::floor",
        called: "floor",
        float: "f32",
        proof: "pub assume_specification[ <f32>::floor ](x: f32) -> f32;",
    },
    Core {
        path: "f32::ceil",
        called: "ceil",
        float: "f32",
        proof: "pub assume_specification[ <f32>::ceil ](x: f32) -> f32;",
    },
    Core {
        path: "f32::round",
        called: "round",
        float: "f32",
        proof: "pub assume_specification[ <f32>::round ](x: f32) -> f32;",
    },
    Core {
        path: "f32::round_ties_even",
        called: "round_ties_even",
        float: "f32",
        proof: "pub assume_specification[ <f32>::round_ties_even ](x: f32) -> f32;",
    },
    Core {
        path: "f32::trunc",
        called: "trunc",
        float: "f32",
        proof: "pub assume_specification[ <f32>::trunc ](x: f32) -> f32;",
    },
    Core {
        path: "f32::fract",
        called: "fract",
        float: "f32",
        proof: "pub assume_specification[ <f32>::fract ](x: f32) -> f32;",
    },
    Core {
        path: "f32::sqrt",
        called: "sqrt",
        float: "f32",
        proof: "pub assume_specification[ <f32>::sqrt ](x: f32) -> f32;",
    },
    Core {
        path: "f32::cbrt",
        called: "cbrt",
        float: "f32",
        proof: "pub assume_specification[ <f32>::cbrt ](x: f32) -> f32;",
    },
    Core {
        path: "f32::exp",
        called: "exp",
        float: "f32",
        proof: "pub assume_specification[ <f32>::exp ](x: f32) -> f32;",
    },
    Core {
        path: "f32::exp2",
        called: "exp2",
        float: "f32",
        proof: "pub assume_specification[ <f32>::exp2 ](x: f32) -> f32;",
    },
    Core {
        path: "f32::exp_m1",
        called: "exp_m1",
        float: "f32",
        proof: "pub assume_specification[ <f32>::exp_m1 ](x: f32) -> f32;",
    },
    Core {
        path: "f32::ln",
        called: "ln",
        float: "f32",
        proof: "pub assume_specification[ <f32>::ln ](x: f32) -> f32;",
    },
    Core {
        path: "f32::ln_1p",
        called: "ln_1p",
        float: "f32",
        proof: "pub assume_specification[ <f32>::ln_1p ](x: f32) -> f32;",
    },
    Core {
        path: "f32::log2",
        called: "log2",
        float: "f32",
        proof: "pub assume_specification[ <f32>::log2 ](x: f32) -> f32;",
    },
    Core {
        path: "f32::log10",
        called: "log10",
        float: "f32",
        proof: "pub assume_specification[ <f32>::log10 ](x: f32) -> f32;",
    },
    Core {
        path: "f32::sin",
        called: "sin",
        float: "f32",
        proof: "pub assume_specification[ <f32>::sin ](x: f32) -> f32;",
    },
    Core {
        path: "f32::cos",
        called: "cos",
        float: "f32",
        proof: "pub assume_specification[ <f32>::cos ](x: f32) -> f32;",
    },
    Core {
        path: "f32::tan",
        called: "tan",
        float: "f32",
        proof: "pub assume_specification[ <f32>::tan ](x: f32) -> f32;",
    },
    Core {
        path: "f32::asin",
        called: "asin",
        float: "f32",
        proof: "pub assume_specification[ <f32>::asin ](x: f32) -> f32;",
    },
    Core {
        path: "f32::acos",
        called: "acos",
        float: "f32",
        proof: "pub assume_specification[ <f32>::acos ](x: f32) -> f32;",
    },
    Core {
        path: "f32::atan",
        called: "atan",
        float: "f32",
        proof: "pub assume_specification[ <f32>::atan ](x: f32) -> f32;",
    },
    Core {
        path: "f32::sinh",
        called: "sinh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::sinh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::cosh",
        called: "cosh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::cosh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::tanh",
        called: "tanh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::tanh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::asinh",
        called: "asinh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::asinh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::acosh",
        called: "acosh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::acosh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::atanh",
        called: "atanh",
        float: "f32",
        proof: "pub assume_specification[ <f32>::atanh ](x: f32) -> f32;",
    },
    Core {
        path: "f32::powf",
        called: "powf",
        float: "f32",
        proof: "pub assume_specification[ <f32>::powf ](x: f32, n: f32) -> f32;",
    },
    Core {
        path: "f32::log",
        called: "log",
        float: "f32",
        proof: "pub assume_specification[ <f32>::log ](x: f32, base: f32) -> f32;",
    },
    Core {
        path: "f32::hypot",
        called: "hypot",
        float: "f32",
        proof: "pub assume_specification[ <f32>::hypot ](x: f32, other: f32) -> f32;",
    },
    Core {
        path: "f32::atan2",
        called: "atan2",
        float: "f32",
        proof: "pub assume_specification[ <f32>::atan2 ](x: f32, other: f32) -> f32;",
    },
    Core {
        path: "f32::div_euclid",
        called: "div_euclid",
        float: "f32",
        proof: "pub assume_specification[ <f32>::div_euclid ](x: f32, rhs: f32) -> f32;",
    },
    Core {
        path: "f32::rem_euclid",
        called: "rem_euclid",
        float: "f32",
        proof: "pub assume_specification[ <f32>::rem_euclid ](x: f32, rhs: f32) -> f32;",
    },
    Core {
        path: "f32::powi",
        called: "powi",
        float: "f32",
        proof: "pub assume_specification[ <f32>::powi ](x: f32, n: i32) -> f32;",
    },
    Core {
        path: "f32::mul_add",
        called: "mul_add",
        float: "f32",
        proof: "pub assume_specification[ <f32>::mul_add ](x: f32, a: f32, b: f32) -> f32;",
    },
    Core {
        path: "f32::sin_cos",
        called: "sin_cos",
        float: "f32",
        proof: "pub assume_specification[ <f32>::sin_cos ](x: f32) -> (f32, f32);",
    },
];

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
    let mut named = Vec::new();
    for (table, home) in [(CORE, Home::Core), (STD, Home::Std)] {
        for one in table {
            if is_called(one.called) && float_named(one.float) {
                named.push(Opaque {
                    path: one.path.to_string(),
                    home,
                    proof: one.proof.to_string(),
                    needs: NEEDS
                        .iter()
                        .find(|needs| needs.path == one.path)
                        .map(|needs| needs.proof),
                });
            }
        }
    }
    named
}

/// Every function of core's and the standard library's floats a module may call, as a source that calls each would
/// have them.
pub fn every_one() -> Vec<Opaque> {
    let mut lexemes: Vec<String> = Vec::new();
    for called in CORE.iter().chain(STD).map(|one| one.called) {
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
