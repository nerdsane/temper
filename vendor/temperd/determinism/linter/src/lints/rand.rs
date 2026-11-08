//! Randomness.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a draw from a randomly seeded generator.
    ///
    /// ### Why this is bad
    /// The sequence differs on every run by construction.
    pub NONDETERMINISTIC_RANDOM_VALUE,
    Deny,
    "draw from a nondeterministically seeded random number generator"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags construction of a thread-local generator seeded from the OS.
    pub NONDETERMINISTIC_THREAD_RNG,
    Deny,
    "construction of a nondeterministically seeded random number generator"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags use of the operating system entropy source.
    ///
    /// ### Why this is bad
    /// `OsRng` reads the OS CSPRNG and cannot be seeded, so there is no
    /// deterministic substitute that preserves its security properties. Code
    /// that needs unpredictability — key generation, nonces — is a legitimate
    /// use and should carry an `#[expect]`.
    pub NONDETERMINISTIC_OS_RNG,
    Deny,
    "use of the operating system entropy source"
}
