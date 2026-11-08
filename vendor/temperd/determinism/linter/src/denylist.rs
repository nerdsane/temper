//! The written deny-list: which APIs are nondeterministic, why, and what to
//! use instead.

use rustc_errors::Applicability;
use rustc_session::lint::Lint;

/// What syntactic form the entry matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A function or method call resolving to this path.
    Call,
    /// A type mentioned in a signature, binding, or expression.
    Type,
}

/// A resolved nondeterministic API and its diagnostic or replacement policy.
pub struct Entry {
    /// Whether the entry matches a callable API or a type reference.
    pub form: Form,
    /// Human-facing name for the flagged construct.
    ///
    /// Set this when the resolved definition path is a compiler internal the
    /// user never wrote — `{:p}` resolves to
    /// `core::fmt::rt::Argument::new_pointer`, which would be baffling in a
    /// diagnostic. `None` means the resolved path is the clearest description.
    pub label: Option<&'static str>,
    /// Lint identity and default severity for this API.
    pub lint: &'static Lint,
    /// Definition path, matched against a resolved `DefId` — never source text.
    pub path: &'static [&'static str],
    /// Why this is nondeterministic, shown as the diagnostic note.
    pub reason: &'static str,
    /// Replacement expression and its applicability, when a rewrite target exists.
    pub replacement: Option<(&'static str, Applicability)>,
}
