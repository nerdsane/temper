//! Hashers whose seeds vary between processes.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags `RandomState`, the default `BuildHasher` for `HashMap`.
    ///
    /// ### Why this is bad
    /// It seeds from the OS once per process, which is what makes hash
    /// collection iteration order differ between runs.
    pub NONDETERMINISTIC_RANDOM_HASH_STATE,
    Deny,
    "hasher seeded nondeterministically per process"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags `DefaultHasher`.
    ///
    /// ### Why this is bad
    /// Hash values are not guaranteed stable across processes or releases, so
    /// persisting or comparing them across runs is unsound.
    pub NONDETERMINISTIC_DEFAULT_HASHER,
    Deny,
    "hasher whose output is not stable across runs"
}
