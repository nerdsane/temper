//! Definition-path matching.
//!
//! Always resolve an expression to a `DefId` and compare *that* against a known
//! path. Never string-match source text: `type Cache = HashMap<K, V>` and
//! re-exports both slip through a textual match, and a mis-resolved type turns
//! an auto-fix into broken code rather than a merely spurious warning.

use rustc_hir::{def::DefKind, def_id::DefId};
use rustc_lint::{LateContext, LintContext as _};
use std::{env, sync::OnceLock};

/// Normalize and compare compiler-rendered definition paths.
pub trait DefinitionPath {
    /// Compare a path while accounting for generics and std re-exports.
    fn matches_def_path(&self, path: &[&str]) -> bool;
    /// Remove balanced generic arguments from a rendered path.
    fn strip_generics(&self) -> String;
}

impl DefinitionPath for str {
    /// True when `def_id` names exactly the item at `path`.
    ///
    /// `clippy_utils::match_def_path` is not usable outside clippy's tree, so this
    /// is a local equivalent built over `tcx.def_path_str`.
    fn matches_def_path(&self, path: &[&str]) -> bool {
        let definition_path = self.strip_generics();
        let mut segments = definition_path
            .split("::")
            .filter(|segment| !segment.is_empty());
        let mut expected_segments = path.iter().copied();
        loop {
            match (segments.next(), expected_segments.next()) {
                (None, None) => return true,
                (Some(actual), Some(expected)) if actual == expected => {}
                // `core` and `alloc` items are re-exported through `std`; accept
                // either spelling so a path written as `std::..` still matches an
                // item rustc reports as living in `core::..`.
                (Some(actual), Some(expected))
                    if is_std_root(actual) && is_std_root(expected) && actual != expected => {}
                _ => return false,
            }
        }
    }
    /// Remove generic argument groups from a rendered definition path.
    ///
    /// `def_path_str` interpolates them as path segments — compiler desugaring
    /// yields paths such as `core::fmt::rt::Argument::<'_>::new_pointer` — which
    /// would otherwise never match a plain segment list. Removing balanced `<..>`
    /// groups also collapses a qualified path such as `<u8 as Display>::fmt` to
    /// `fmt`, which is correct: it cannot then masquerade as a longer path.
    fn strip_generics(&self) -> String {
        let mut out = String::with_capacity(self.len());
        let mut depth: usize = 0;
        for ch in self.chars() {
            match ch {
                '<' => depth = depth.saturating_add(1),
                '>' => depth = depth.saturating_sub(1),
                _ if depth == 0 => out.push(ch),
                _ => {}
            }
        }
        out
    }
}

/// Resolve a public SDK item through the direct, unrenamed dependency.
pub fn runtime_item(cx: &LateContext<'_>, path: &str) -> Option<DefId> {
    if cx.sess().opts.externs.get("temper_sdk").is_none() {
        return None;
    }
    cx.tcx.crates(()).iter().find_map(|&krate| {
        if cx.tcx.crate_name(krate).as_str() != "temper_sdk" {
            return None;
        }
        let mut parent = krate.as_def_id();
        for segment in path.trim_start_matches("::").split("::").skip(1) {
            if !matches!(cx.tcx.def_kind(parent), DefKind::Mod) {
                return None;
            }
            let Some(child) = cx
                .tcx
                .module_children(parent)
                .iter()
                .find(|child| child.ident.name.as_str() == segment && child.vis.is_public())
            else {
                return None;
            };
            let Some(definition) = child.res.opt_def_id() else {
                return None;
            };
            parent = definition;
        }
        Some(parent)
    })
}

/// Whether a definition belongs to a standard-library re-export root.
fn is_std_root(segment: &str) -> bool {
    matches!(segment, "std" | "core" | "alloc")
}

/// The full definition path of `def_id`, for diagnostics.
pub fn def_path_string(cx: &LateContext<'_>, def_id: DefId) -> String {
    cx.tcx.def_path_str(def_id)
}

/// Whether to dump every resolved definition path to stderr.
///
/// Set `DETERMINISM_DEBUG_PATHS=1` when adding a deny-list entry: definition
/// paths are the one thing that cannot be guessed reliably, particularly for
/// APIs reached through compiler desugaring.
pub fn debug_paths_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env::var_os("DETERMINISM_DEBUG_PATHS").is_some())
}

#[cfg(test)]
mod tests {
    use super::DefinitionPath as _;

    #[test]
    fn strips_interpolated_generic_segments() {
        assert_eq!(
            "core::fmt::rt::Argument::<'_>::new_pointer".strip_generics(),
            "core::fmt::rt::Argument::::new_pointer"
        );
        assert_eq!(
            "std::fmt::Arguments::<'a>::new".strip_generics(),
            "std::fmt::Arguments::::new"
        );
    }

    #[test]
    fn leaves_plain_paths_alone() {
        assert_eq!(
            "std::time::SystemTime::now".strip_generics(),
            "std::time::SystemTime::now"
        );
    }

    #[test]
    fn collapses_qualified_paths_rather_than_lengthening_them() {
        // Must not be mistakable for a longer path such as `a::b::fmt`.
        assert_eq!("<u8 as core::fmt::Display>::fmt".strip_generics(), "::fmt");
    }

    #[test]
    fn handles_nested_groups() {
        assert_eq!("a::B::<Vec<u8>>::c".strip_generics(), "a::B::::c");
    }
}
