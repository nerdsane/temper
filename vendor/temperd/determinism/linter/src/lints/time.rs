//! Time: wall-clock and monotonic-clock reads.

rustc_session::declare_lint! {
    /// Flags `SystemTime::elapsed`, which reads the real wall clock internally,
    /// even when the receiver was produced by a deterministic clock.
    pub NONDETERMINISTIC_SYSTEM_TIME_ELAPSED,
    Deny,
    "elapsed time measured using the nondeterministic wall clock"
}

rustc_session::declare_lint! {
    /// Flags `std::time::Instant::elapsed`, which reads the real monotonic clock
    /// internally. The SDK's deterministic `Instant::elapsed` remains allowed.
    pub NONDETERMINISTIC_INSTANT_ELAPSED,
    Deny,
    "elapsed time measured using the nondeterministic monotonic clock"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a read of the wall clock.
    ///
    /// ### Why this is bad
    /// The value differs on every run, so anything derived from it — output,
    /// a hash, a filename, a comparison — is not reproducible.
    ///
    /// ### Example
    /// ```rust,ignore
    /// let t = SystemTime::now();
    /// ```
    /// Use instead:
    /// ```rust,ignore
    /// let t = ::temper_sdk::determinism::time::now();
    /// ```
    pub NONDETERMINISTIC_SYSTEM_TIME_NOW,
    Deny,
    "call to a nondeterministic wall clock"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a read of the monotonic clock.
    ///
    /// ### Why this is bad
    /// `Instant::now` measures physical elapsed time, which varies with machine
    /// speed and load. Durations computed from it differ between runs, so any
    /// branch on one is nondeterministic.
    pub NONDETERMINISTIC_INSTANT_NOW,
    Deny,
    "call to a nondeterministic monotonic clock"
}
