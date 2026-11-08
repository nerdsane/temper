//! Hash collections, whose iteration order varies between runs.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags use of `std::collections::HashMap`.
    ///
    /// ### Why this is bad
    /// Its default hasher is seeded per process, so iteration order differs
    /// between runs. Any output, hash, or comparison derived from iterating one
    /// is not reproducible.
    ///
    /// Note that a `HashMap` which is never iterated is harmless. This rule is
    /// therefore the broadest in the deny-list and the most likely to need an
    /// inline `#[expect(nondeterministic_hash_map_type)]` annotation.
    pub NONDETERMINISTIC_HASH_MAP_TYPE,
    Deny,
    "hash map with nondeterministic iteration order"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags use of `std::collections::HashSet`.
    ///
    /// ### Why this is bad
    /// As for `HashMap`: iteration order differs between runs.
    pub NONDETERMINISTIC_HASH_SET_TYPE,
    Deny,
    "hash set with nondeterministic iteration order"
}
