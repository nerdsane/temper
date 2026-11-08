//! Concurrency and scheduling.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags blocking sleeps on an OS thread.
    ///
    /// ### Why this is bad
    /// Thread sleep uses real time and blocks the executor, bypassing virtual
    /// time and preventing cooperative timeouts from making progress.
    /// In async code, use an awaited timer such as `tokio::time::sleep`.
    pub NONDETERMINISTIC_THREAD_SLEEP,
    Deny,
    "thread sleep blocks on real time rather than virtual time"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags spawning an OS thread.
    ///
    /// ### Why this is bad
    /// Interleaving is chosen by the scheduler, so the order of observable
    /// effects differs between runs. No drop-in replacement can fix this: it is
    /// a structural property of the program, not of the call.
    pub NONDETERMINISTIC_THREAD_SPAWN,
    Deny,
    "thread spawn introduces nondeterministic scheduling"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags spawning an async task.
    ///
    /// ### Why this is bad
    /// As for threads, the executor chooses the interleaving. A current-thread
    /// runtime with a fixed seed narrows this but does not remove it.
    pub NONDETERMINISTIC_TASK_SPAWN,
    Deny,
    "task spawn introduces nondeterministic scheduling"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a wait that ends on a timeout: on a channel or a condition variable.
    ///
    /// ### Why this is bad
    /// Whether it times out depends on real time, so it is a clock read with no
    /// clock in sight.
    pub NONDETERMINISTIC_TIMED_WAIT,
    Deny,
    "a wait with a timeout ends by real time"
}
