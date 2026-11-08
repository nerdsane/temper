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

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags any value whose type holds a raw pointer or a `NonNull`, however it
    /// was made: `core::ptr::from_ref`, `&raw const`, a coercion from a reference,
    /// or a method such as `as_ptr`.
    ///
    /// ### Why this is bad
    /// Without `unsafe`, all safe code can do with a pointer is read its address:
    /// `addr`, `expose_provenance`, `{:?}`, `core::ptr::hash`, a comparison or a
    /// sort. Stack and heap addresses change on every run, so this is randomness
    /// with no `std`, no `unsafe` and no clock. No list of methods can keep up with
    /// the ways to read one, so the rule is the value itself.
    pub NONDETERMINISTIC_POINTER_VALUE,
    Allow,
    "a raw pointer holds an address, which differs on every run"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags printing or hashing a function pointer, directly, through a type that
    /// holds one, under a generic bound, or as `dyn Debug`.
    ///
    /// ### Why this is bad
    /// A function's address moves with the binary's load address on every run.
    /// Calling and storing a function pointer stay fine: only these read its address.
    pub NONDETERMINISTIC_FUNCTION_ADDRESS,
    Allow,
    "a printed or hashed function pointer differs on every run"
}
