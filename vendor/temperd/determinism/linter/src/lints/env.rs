//! The ambient environment.

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags reads of environment variables.
    ///
    /// ### Why this is bad
    /// The value comes from outside the program, so behaviour depends on where
    /// it runs. Read configuration once at a boundary and pass it down instead.
    pub NONDETERMINISTIC_ENV_VAR,
    Deny,
    "environment variable read makes behaviour depend on the ambient environment"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags reads of the process id.
    ///
    /// ### Why this is bad
    /// It differs on every run. Process ids reached temporary filenames and log
    /// output often enough to be worth a rule of its own.
    pub NONDETERMINISTIC_PROCESS_ID,
    Deny,
    "process id differs on every run"
}
