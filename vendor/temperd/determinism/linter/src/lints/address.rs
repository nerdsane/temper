//! Address- and pointer-derived values.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags formatting a value with `{:p}`.
    ///
    /// ### Why this is bad
    /// The printed address depends on the allocator and on address-space
    /// layout randomisation, so it differs on every run. This is the most
    /// common way an address reaches a log line or a snapshot test.
    ///
    /// Detected by the `Pointer` formatting machinery rather than by parsing
    /// the format string, so it also catches `{:p}` reached through a named or
    /// positional argument.
    pub NONDETERMINISTIC_POINTER_FORMAT,
    Deny,
    "formatted pointer address differs on every run"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags casting a pointer or reference to an integer.
    ///
    /// ### Why this is bad
    /// The resulting integer is an address, which varies between runs. Using
    /// one as a hash, an identifier, or a sort key is a common source of
    /// irreproducible ordering.
    ///
    /// Comparing two pointers, or casting between pointer types, is not
    /// flagged — neither exposes an address as a value.
    pub NONDETERMINISTIC_POINTER_ADDRESS_CAST,
    Deny,
    "pointer address cast to an integer differs on every run"
}
