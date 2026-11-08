//! Reaching outside the program, and leaving what the compiler reads.
//!
//! These are in the `determinism_strict` group and off by default, so nothing changes for a project
//! that does not ask.

use rustc_hir::CRATE_HIR_ID;
use rustc_lexer::{FrontmatterAllowed, TokenKind};
use rustc_lint::{LateContext, LintContext as _};
use rustc_span::def_id::LOCAL_CRATE;
use rustc_span::{BytePos, Pos as _, Span};

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags a path to files, sockets, processes, threads, the environment, the
    /// operating system or a processor's counters, by where its definition really
    /// is, and flags `asm!`, `global_asm!` and `extern` blocks.
    ///
    /// ### Why this is bad
    /// A run must depend on nothing but its seed. Any of these reads the machine.
    pub NONDETERMINISTIC_WORLD_ACCESS,
    Allow,
    "code that must be deterministic reaches outside the program"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags what a program takes from the OS to be a program: its arguments and
    /// its exit code. A project decides which crates may.
    ///
    /// ### Why this is bad
    /// Anywhere but a program's entry, arguments are one more input from outside,
    /// and an exit ends a run in the middle.
    pub NONDETERMINISTIC_PROGRAM_ENTRY,
    Allow,
    "code that is no program's entry takes its arguments or sets its exit code"
}

rustc_session::declare_lint! {
    /// ### What it does
    /// Flags the words `cfg`, `cfg_attr`, or any `cfg_...`, wherever the crate's
    /// files hold them as a word: rustc's own lexer reads them, so no comment,
    /// string or macro call hides one. A plain name such as a variable called `cfg`
    /// counts too, since a macro can turn the word into an attribute.
    ///
    /// ### Why this is bad
    /// Code a `cfg` leaves out is code no lint reads. `cfg(target_arch = "aarch64")`
    /// is out on this machine, `cfg(not(feature = "x"))` is out when every feature
    /// is on, and a build script's `cfg` can tell a lint's build from the real one.
    pub NONDETERMINISTIC_CONDITIONAL_CODE,
    Allow,
    "code a cfg leaves out is code no lint reads"
}

/// What reaches the world, by where it is defined.
const WORLD: &[&str] = &[
    "std::backtrace",
    "std::env",
    "std::fs",
    "std::io::stdio",
    "std::net",
    "std::os",
    "std::path",
    "std::process",
    "std::random",
    "std::thread",
    "std::time::Instant",
    "std::time::SystemTime",
    "core::core_arch",
    "core::random",
    "std_detect",
];
/// Among [`WORLD`], what only writes a line of output, as `print!` and `eprint!` do.
const OUTPUT: &[&str] = &["std::io::stdio::_print", "std::io::stdio::_eprint"];
/// Among [`WORLD`], what makes a crate a program.
const PROGRAM: &[&str] = &[
    "std::env::Args",
    "std::env::ArgsOs",
    "std::env::args",
    "std::env::args_os",
    "std::process::ExitCode",
    "std::process::Termination",
    "std::process::exit",
];

/// Which lint, if any, a definition at this real path falls under.
pub fn lint_for(real: &str) -> Option<&'static rustc_session::lint::Lint> {
    let within = |list: &[&str]| list.iter().any(|prefix| crate::path::is_within(real, prefix));
    if within(PROGRAM) {
        Some(NONDETERMINISTIC_PROGRAM_ENTRY)
    } else if within(WORLD) && !within(OUTPUT) {
        Some(NONDETERMINISTIC_WORLD_ACCESS)
    } else {
        None
    }
}

/// Reports each `cfg` word in every file this crate compiled. Only rustc's lexer can
/// say where a word is a word, and the source map is what it read.
pub fn check_conditional_code(cx: &LateContext<'_>) {
    let source_map = cx.sess().source_map();
    let files = source_map.files();
    for file in files.iter().filter(|file| file.cnum == LOCAL_CRATE && file.name.is_real()) {
        let Some(source) = file.src.as_deref() else {
            continue;
        };
        let mut at = rustc_lexer::strip_shebang(source).unwrap_or(0);
        for token in rustc_lexer::tokenize(&source[at..], FrontmatterAllowed::Yes) {
            let end = at.saturating_add(token.len as usize);
            let is_word = matches!(token.kind, TokenKind::Ident | TokenKind::RawIdent);
            let word = source[at..end].trim_start_matches("r#");
            if is_word && (word == "cfg" || word.starts_with("cfg_")) {
                let from = file.start_pos + BytePos::from_usize(at);
                let to = file.start_pos + BytePos::from_usize(end);
                let span = Span::with_root_ctxt(from, to);
                cx.tcx.node_span_lint(NONDETERMINISTIC_CONDITIONAL_CODE, CRATE_HIR_ID, span, |diag| {
                    diag.primary_message(format!("`{word}`: code a cfg leaves out is code no lint reads"));
                    diag.note("this crate must compile the same on every target, feature set and toolchain");
                    diag.help("if this is a plain name, call it something else: a macro can make this word an attribute");
                });
            }
            at = end;
        }
    }
}
