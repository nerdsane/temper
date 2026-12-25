//! `checks/49-kernel-generic` (C-05) and `checks/49-no-evolution-in-kernel` (S-EVOLVE-14): what the kernel
//! crates hold, read from the MIR the compiler emits for each of them, after name resolution and macro
//! expansion, and from every file of theirs as tokens, so a comment counts for nothing and a macro hides nothing.
//!
//! `generic`:
//! - No kernel code compares a literal or a constant's text with anything at run time, or makes a `Name` from
//!   one, so nothing can key on a name an app chose. Code that reads the words of a language, a tool or a wire
//!   is a row of `READS_ITS_OWN_WORDS` or `READS_ITS_OWN_TEXT`, with why, and even it compares no literal with
//!   a `Name` or what a `Name` gives. `KNOWS_ITS_OWN_CODEC` scopes each internal codec or slot-reserved name to
//!   the exact `(crate, file, function, literals)` that owns it, so no other code in the kernel may key on any of them.
//! - No name or literal in a kernel crate says a product model v1 special-cased or a capability v2 drops, no
//!   crate is called so, and none depends on a crate that is one. `DROPPED` lists them.
//!
//! `no-evolution`:
//! - No name or literal in a kernel crate says evolution, selector, promotion, legacy, fallback, v1 and the
//!   like. `NO_EVOLUTION` lists them.
//! - Every read a kernel crate makes names its location through what the actor's log and rows are written
//!   with. A read is `Txn::get` or `Txn::list`, or a function that hands its parameter to one, whichever
//!   crate holds it. Its location must come from a constant, a literal or a function of the kernel that a
//!   write in the kernel names too, by its own text: a location only ever read is what v1 left behind. A
//!   location computed some other way, held in a value or read from a request, is refused, as is reading
//!   under nothing at all. So a new kind of row is a function or a constant the code both reads and writes by.
//! - The host goes to the runtime's store only by `Txn`'s own methods, with the key it was handed: nothing
//!   else calls the runtime's `get`, `list`, `list_page`, `with` or `slot`. Each kernel crate depends on the
//!   runtime only through the crates `RUNTIME_CRATES` names, and what the bucket holds is named only from a
//!   scope handle's prefix.
//!
//! What this can't see, which the run in `rename.rs` is for: a name compared by its length, a character at a
//! time or through a hash; a dropped capability under a name that says nothing of it; a v1 format read back
//! from a value the kernel already holds, under a name that does not say so; a location a write names as well
//! as a read. "Holding a call open while a route is built" has no word a program must use, so what stands
//! against it here is only those words, beside `checks/49-no-waits-in-a-step`.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check could
//! not run, as in `reading.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::source::source_files;
use reading::{Crate, Result, Workspace, finish, real_path, scan, string_literals, workspace};

/// Asks for each workspace crate's MIR.
const WITH_MIR: &str = "tools/temper-v2/src/structure/rustc-with-mir";

/// What a word list holds: a run of words, each lower case, as an identifier splits into them.
struct Said {
    words: &'static [&'static str],
    what: &'static str,
}

const fn said(words: &'static [&'static str], what: &'static str) -> Said {
    Said { words, what }
}

/// What v1 special-cased by name and the capabilities G-28 dropped. Words that also mean something v2 keeps
/// are not here: `blob` and `ref` are a value type and a plain word, and generated CSDL is part of the API.
const DROPPED: [Said; 26] = [
    said(&["repository"], "a product model v1 special-cased"),
    said(&["repositories"], "a product model v1 special-cased"),
    said(&["tool", "definition"], "a product model v1 special-cased"),
    said(&["commons"], "a product mode v1 special-cased"),
    said(&["unikon"], "a product"),
    said(&["katagami"], "a product"),
    said(&["toml"], "TOML input"),
    said(&["tla"], "TLA+ ingestion"),
    said(&["tlaplus"], "TLA+ ingestion"),
    said(&["jit"], "jit shadow"),
    said(&["ots"], "OTS session traces"),
    said(&["session", "trace"], "OTS session traces"),
    said(&["session", "format"], "a session format"),
    said(&["redis"], "the Redis store"),
    said(&["repl"], "the kernel's REPL"),
    said(&["local", "sandbox"], "the kernel's local sandbox"),
    said(&["script", "sandbox"], "the kernel's local sandbox"),
    said(&["monty"], "the kernel's local sandbox"),
    said(&["code", "mode"], "code mode, which lives in the one MCP"),
    said(&["agent", "loop"], "an agent loop"),
    said(&["embedding"], "vector search"),
    said(&["vector", "search"], "vector search"),
    said(&["full", "text"], "full-text search"),
    said(&["fulltext"], "full-text search"),
    said(&["hold", "open"], "holding a call open while a route is built"),
    said(&["route", "builder"], "holding a call open while a route is built"),
];

/// Words a kernel crate's own name may not hold, each a crate G-28 dropped or a concept that lives outside. Some
/// are plain words elsewhere: a caller may be an agent.
const NOT_A_CRATE: [&str; 7] = ["agent", "agents", "evolution", "ots", "repl", "sandbox", "session"];

/// Outside crates that are a capability v2 drops, wherever they are linked, however deep.
const DROPPED_CRATES: [&str; 18] = [
    "bb8-redis",
    "deadpool-redis",
    "faiss",
    "fred",
    "hnsw",
    "hnsw_rs",
    "instant-distance",
    "lancedb",
    "monty",
    "qdrant-client",
    "redis",
    "rhai",
    "rquickjs",
    "rustyline",
    "tantivy",
    "toml_edit",
    "usearch",
    "toml",
];

const NO_EVOLUTION: [Said; 18] = [
    said(&["evolution"], "evolution records"),
    said(&["evolve"], "evolution"),
    said(&["evolving"], "evolution"),
    said(&["selector"], "a selector, which chooses what to change"),
    said(&["promotion"], "a promotion step"),
    said(&["promote"], "a promotion step"),
    said(&["legacy"], "a v1 reader or slot"),
    said(&["v1"], "a v1 reader or slot"),
    said(&["fallback"], "a fallback path"),
    said(&["compat"], "v1 compatibility"),
    said(&["compatibility"], "v1 compatibility"),
    said(&["deprecated"], "a dual path"),
    said(&["shim"], "a dual path"),
    said(&["dual"], "a dual path"),
    said(&["migrate"], "migration logic, which is an admitted converter's"),
    said(&["migration"], "migration logic, which is an admitted converter's"),
    said(&["old", "format"], "a v1 reader"),
    said(&["old", "location"], "a v1 reader"),
];

/// The install checks' step that judges a proposed change against the records stored under the version it replaces
/// (S-EVOLVE-02). S-EVOLVE-14 leaves admitting or refusing a change to the kernel, and forbids only logic that chooses
/// what to change, which this step has none of. So its module may be called evolution: its own file by that name, and the
/// word alone where its crate names the module, as `mod evolution` or a path `evolution ::`, and as nothing else there.
/// Any other name that says evolution, such as `evolution_record`, and a selector, a promotion step or any other word of
/// `NO_EVOLUTION`, stays forbidden there too (Sesh, item 27, and decision 164 (y): "Allow the four lines (Recommended)").
const JUDGES_A_CHANGE: (&str, &str, [&str; 2]) = (
    "evolution",
    "crates/temper-check/src/evolution.rs",
    ["crates/temper-check/src/gate.rs", "crates/temper-check/src/lib.rs"],
);

/// What the old reading of the word misread, and what it must still find: a file, its text, and whether a line is due.
/// The word alone in a file that names the module, as anything but the module's name, and the module's name in any other
/// file, each still give one (Sesh, decision 164 (y): "Allow the four lines (Recommended)").
const JUDGES_A_CHANGE_CASES: [(&str, &str, bool); 11] = [
    ("crates/temper-check/src/evolution.rs", "pub fn compared_with() {}", false),
    ("crates/temper-check/src/lib.rs", "pub mod evolution;", false),
    ("crates/temper-check/src/gate.rs", "let found = evolution::compared_with(old, new);", false),
    ("crates/temper-check/src/evolution.rs", "struct EvolutionRecord;", true),
    ("crates/temper-check/src/evolution.rs", "fn promote() {}", true),
    ("crates/temper-check/src/evolution.rs", "fn pick(selector: u8) {}", true),
    ("crates/temper-check/src/gate.rs", "let evolution_step = 1;", true),
    ("crates/temper-kernel/src/evolution.rs", "pub mod evolution;", true),
    ("crates/temper-check/src/gate.rs", "let evolution = 1;", true),
    ("crates/temper-check/src/lib.rs", "fn evolution() {}", true),
    ("crates/temper-load/src/loader.rs", "use crate::evolution::compare;", true),
];

/// Crates that read words of a language or a wire, none an app chose, each with what it reads.
const READS_ITS_OWN_WORDS: [(&str, &str); 13] = [
    ("temper-quint-parser", "the words of the Quint it parses"),
    ("temper-quint", "the library's forms and operators, by the words its skin defines"),
    ("temper-solvers", "what its solvers and tools print, and its pinned tool lock"),
    ("temper-admission", "what its solvers and tools print, and its own command line"),
    ("temper-lean", "the words of SMT-LIB, Lean certificates, Verus VCs, and its own command line"),
    ("temper-bundle", "its own command line"),
    ("temper-egress", "the words of HTTP"),
    ("temper-io", "the operating system's words"),
    ("temper-api", "the words of HTTP and the OData subset"),
    ("temper-policy", "the words of Cedar"),
    ("temper-wasm", "the names a module's interface defines"),
    ("temper-module-engine", "the names of what a module may import"),
    ("temper-serve", "its own command line and settings"),
];

/// Files of other crates that read a language's words, each with what it reads.
const READS_ITS_OWN_TEXT: [(&str, &str); 9] = [
    ("crates/temper-kernel/src/scope.rs", "what a tenant's platform log is called, which an app's actor can't be"),
    ("crates/temper-check/src/checker/", "the proof text the small checker's own grammar defines"),
    ("crates/temper-check/src/evaluator.rs", "the words of the library's operators, by the names its skin defines"),
    ("crates/temper-check/src/obligation/", "the words of SMT-LIB, the solvers' own language, and the library's operators"),
    ("crates/temper-load/src/loader.rs", "what a bundle's files end in, by kind"),
    ("crates/temper-load/src/loader_checks.rs", "a path's `.` and `..`, none of them a name"),
    ("crates/temper-ir/src/verdict_record.rs", "the verdict record's own file form"),
    ("crates/temper-ir/src/kinds/principal.rs", "the library's words for a cause, which an app can't declare"),
    ("crates/temper-step/src/terms.rs", "the words of SMT-LIB, the solvers' own language"),
];

/// Functions of the kernel, by name, that read what the kernel itself calls an actor or a row, each with what it reads.
/// Only that function: the rest of its file reads no text (decisions 99 and 109).
const READS_ITS_OWN_NAME: [(&str, &str); 4] = [
    ("is_control_actor", "what the kernel calls the actor that holds an app's control log"),
    ("state_of", "the same, to say how an app stands by what that actor's start came to"),
    ("tail_from", "the one row the kernel's read model keeps, which no app can name"),
    // Sesh, decision 164 (y): "Allow the four lines (Recommended)".
    (
        "actor_name",
        "the mark the kernel writes in front of a digest in an actor's name, which an id standing for itself must not start with",
    ),
];

/// Whom `READS_ITS_OWN_NAME` lets read its own words: a crate, a function's name, and whether it may. Only that name in
/// the kernel may: the same name in another crate, and the function beside it, still may not.
const READS_ITS_OWN_NAME_CASES: [(&str, &str, bool); 3] = [
    ("temper-kernel", "actor_name", true),
    ("temper-api", "actor_name", false),
    ("temper-kernel", "encoded_actor_name", false),
];

/// Where SMT-LIB's own words mean what they say there: a datatype's selector, a proof rule named dual. No
/// other file may say them.
const SMT_WORDS: ([&str; 2], [&str; 2]) = (["selector", "dual"], ["crates/temper-check/src/checker/", "crates/temper-step/src/terms.rs"]);

/// Names v1 special-cased that are also plain words, so only a literal exactly them counts. A skin reads them
/// no more than any other crate does: none is a word of its language.
const V1_NAMES_EXACTLY: [&str; 3] = ["Deleted", "Owner", "Ref"];

/// One internal codec or slot-reserved check, scoped to the exact `(crate, file, function, literals)` that owns it.
/// Replaces the old global `NO_APP_DECLARES` word list so words like `"change"`, `"blob"`, `"Some"`, `"None"`, and
/// `"ErasedValue"` are never globally exempt across the kernel, and apps remain free to declare them.
struct KnowsItsOwnCodec {
    krate: &'static str,
    file: &'static str,
    function: &'static str,
    literals: &'static [&'static str],
    why: &'static str,
}

const fn codec(
    krate: &'static str,
    file: &'static str,
    function: &'static str,
    literals: &'static [&'static str],
    why: &'static str,
) -> KnowsItsOwnCodec {
    KnowsItsOwnCodec { krate, file, function, literals, why }
}

const KNOWS_ITS_OWN_CODEC: [KnowsItsOwnCodec; 16] = [
    // Library Opt[T] and personal-field ErasedValue codecs (type-directed, never colliding with user sums).
    codec("temper-ir", "crates/temper-ir/src/values.rs", "left_out_value", &["None", "Some"], "exact 2-variant Opt[T] sum"),
    codec("temper-ir", "crates/temper-ir/src/values.rs", "includes_erased_value", &["ErasedValue"], "personal field erasure variant (S-LOG-08)"),
    codec("temper-ir", "crates/temper-ir/src/json.rs", "under_a_typed_key", &["None", "Some"], "type-directed JSON form for Opt[T] fields (S-IR-06)"),
    // Slot-specific loader refusals (Record.name and Record.fields only; apps may use these names in other slots).
    codec("temper-load", "crates/temper-load/src/loader_checks.rs", "check_records", &["kernel_outside_change", "kernel_commit"], "refuses Record.name colliding with kernel log records"),
    codec("temper-load", "crates/temper-load/src/loader_checks.rs", "check_field_marks", &["created", "updated", "kernel_commit"], "refuses Record.fields colliding with stamps or index source metadata"),
    // Private fields and record type of kernel_outside_change log entries (S-LOG-04).
    codec("temper-kernel", "crates/temper-kernel/src/outside.rs", "fields_with_word", &["change"], "private field inside kernel_outside_change log record (S-LOG-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/outside.rs", "to_written", &["blob", "kernel_outside_change"], "private blob field and record type of kernel_outside_change (S-LOG-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/outside.rs", "from_written", &["blob"], "private blob field of kernel_outside_change (S-LOG-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/outside.rs", "journaled_in", &["kernel_outside_change"], "recognizes kernel_outside_change log records (S-LOG-04)"),
    // Kernel-initiated commits and index copy records / stamps (S-READ-04).
    codec("temper-kernel", "crates/temper-kernel/src/commit.rs", "finish_effect", &["kernel_commit"], "action name on kernel-initiated effect outcome commits"),
    codec("temper-kernel", "crates/temper-kernel/src/commit.rs", "kernel_set", &["kernel_commit"], "record set on kernel-initiated commits"),
    codec("temper-kernel", "crates/temper-kernel/src/commit.rs", "kernel_request", &["kernel_commit"], "action name on kernel-initiated requests"),
    codec("temper-kernel", "crates/temper-kernel/src/commit/index.rs", "copied", &["kernel_commit"], "recognizes index copy records (S-READ-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/commit/index.rs", "field", &["kernel_commit"], "FED_FROM source metadata field on index copies (S-READ-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/commit/index.rs", "written_before_facts", &["kernel_commit"], "recognizes index metadata records before facts (S-READ-04)"),
    codec("temper-kernel", "crates/temper-kernel/src/commit/index.rs", "is_indexed", &["created", "updated"], "stamp fields allowed in index queries (S-READ-04)"),
];

/// Self-check that `KNOWS_ITS_OWN_CODEC` stays function- and file-scoped (never globally exempting words).
const KNOWS_ITS_OWN_CODEC_CASES: [(&str, &str, &str, &str, bool); 7] = [
    ("temper-ir", "crates/temper-ir/src/json.rs", "under_a_typed_key", "Some", true),
    ("temper-ir", "crates/temper-ir/src/json.rs", "to_json", "Some", false),
    ("temper-policy", "crates/temper-policy/src/lib.rs", "authorize", "kernel_commit", false),
    ("temper-kernel", "crates/temper-kernel/src/outside.rs", "fields_with_word", "change", true),
    ("temper-kernel", "crates/temper-kernel/src/commit.rs", "ask_policy", "change", false),
    ("temper-kernel", "crates/temper-kernel/src/outside.rs", "to_written", "blob", true),
    ("temper-kernel", "crates/temper-kernel/src/commit.rs", "ask_policy", "blob", false),
];

/// The one function whose rows are written by a closure's parameter, which no reading of the closure can name. That
/// line is the only write of its file, and `checks/49-one-log-schema` holds it word for word (Sesh, decision 104).
const WRITES_WHAT_IT_GIVES: &str = "rows_of";

/// What a call that compares does, by the method's name.
const COMPARING: [&str; 18] = [
    "eq",
    "ne",
    "cmp",
    "partial_cmp",
    "lt",
    "le",
    "gt",
    "ge",
    "starts_with",
    "ends_with",
    "contains",
    "contains_key",
    "strip_prefix",
    "strip_suffix",
    "find",
    "rfind",
    "split_once",
    "get",
];

/// What makes a location from a location, and nothing else of it.
const CONVERSIONS: [&str; 18] = [
    "as_bytes",
    "as_ref",
    "as_slice",
    "as_str",
    "borrow",
    "branch",
    "clone",
    "deref",
    "deref_mut",
    "from",
    "from_output",
    "into",
    "into_bytes",
    "must_use",
    "to_owned",
    "to_string",
    "to_vec",
    "unwrap",
];

/// The runtime's crates a kernel crate may depend on: what runs a handler, and the name of what it holds.
const RUNTIME_CRATES: [&str; 2] = ["temperd-execution", "temperd-ownership"];
/// The serving program, which starts a node on an S3 bucket, and the two crates of the runtime that takes beside
/// those (Sesh, decision 109: "all yes"). Every other kernel crate stays with those two.
const RUNS_A_NODE: (&str, [&str; 2]) = ("temper-serve", ["temperd-runtime", "temperd-s3"]);
/// What of the runtime's handler context reads, and is `Txn`'s to call with the key it was handed.
const RUNTIME_READS: [&str; 2] = ["get", "list_page"];
/// What else of it could read: a read that takes no key from `Txn`, or a way round `Txn` itself.
const RUNTIME_OTHER_WAYS: [&str; 3] = ["list", "slot", "with"];
/// Where the runtime names what it holds in the bucket, and what may be handed to it.
const BUCKET_NAMER: &str = "actor_prefix";
const SCOPE_PREFIXES: [&str; 2] = ["app_key_prefix", "tenant_key_prefix"];
/// Standard types whose methods make no location of the kernel's, whatever else shares their name.
const NOT_THE_KERNELS: [&str; 16] = [
    "Arc",
    "Arguments",
    "BTreeMap",
    "BTreeSet",
    "Box",
    "Cow",
    "Option",
    "Rc",
    "Result",
    "String",
    "Vec",
    "alloc",
    "core",
    "slice",
    "std",
    "str",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, mode] = args.as_slice() else {
        eprintln!("usage: structure generic|no-evolution");
        return ExitCode::from(2);
    };
    match mode.as_str() {
        "generic" => finish("kernel-generic", generic()),
        "no-evolution" => finish("no-evolution-in-kernel", no_evolution()),
        other => {
            eprintln!("no mode {other}");
            ExitCode::from(2)
        }
    }
}

fn kernel_crates(ws: &Workspace) -> Vec<&Crate> {
    ws.crates.iter().filter(|krate| krate.is_kernel()).collect()
}

// ---- generic ----

fn generic() -> Result<Vec<String>> {
    for (krate, function, may) in READS_ITS_OWN_NAME_CASES {
        if reads_its_own_name(krate, function) != may {
            return Err(format!("{function} in {krate} reads its own name: {}, and it may: {may}", !may));
        }
    }
    for (krate, file, function, text, may) in KNOWS_ITS_OWN_CODEC_CASES {
        let files = vec![file.to_string()];
        if knows_its_own_codec(krate, &files, function, text) != may {
            return Err(format!(
                "{function} in {krate} ({file}) knows {text:?}: {}, and it may: {may}",
                !may
            ));
        }
    }
    let ws = workspace()?;
    let kernel = kernel_crates(&ws);
    let mut broken = words_said(&ws, &kernel, &DROPPED)?;
    broken.extend(dropped_crates(&ws, &kernel)?);
    broken.extend(v1_names_exactly(&ws, &kernel));
    for krate in &kernel {
        if words_of(&krate.name).iter().any(|word| NOT_A_CRATE.contains(&word.as_str())) {
            broken.push(format!("the crate {}: this kernel has no such crate", krate.name));
        }
    }
    let program = read_mir(&ws, &kernel)?;
    for mir in &program.mirs {
        broken.extend(keyed_on_a_literal(&program, mir));
    }
    Ok(broken)
}

/// Each comparison with a literal, and each `Name` made from one. Code that reads its own words may compare, and
/// not with a declared name.
fn keyed_on_a_literal(program: &Program, mir: &Mir) -> Vec<String> {
    let whole_crate = READS_ITS_OWN_WORDS.iter().any(|(krate, _)| *krate == mir.krate);
    let mut found = Vec::new();
    for body in &mir.bodies {
        let files = mir.files_of(body);
        let own_text = |file: &String| READS_ITS_OWN_TEXT.iter().any(|(prefix, _)| file.starts_with(prefix));
        let own_name = reads_its_own_name(&mir.krate, &body.short);
        let own_words = whole_crate || own_name || (!files.is_empty() && files.iter().all(own_text));
        for call in &body.calls {
            let makes_a_name = call.qualifier_is("Name") && call.method == "parse";
            if !makes_a_name && !COMPARING.contains(&call.method.as_str()) {
                continue;
            }
            if own_words && !makes_a_name && !compares_a_name(body, call) {
                continue;
            }
            // A skin makes names from what it read, and a literal only for what it made itself.
            if own_words && makes_a_name {
                continue;
            }
            for argument in &call.args {
                for text in literals_of(program, body, argument) {
                    if knows_its_own_codec(&mir.krate, &files, &body.short, &text) {
                        continue;
                    }
                    let what = if makes_a_name { "makes a name from" } else { "compares a value with" };
                    found.push(format!(
                        "{}: {} {what} the literal {text:?} (by {}): the kernel keys only on what an app declares",
                        mir.krate, body.path, call.method
                    ));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Is this exact `(crate, file, function, literal)` an internal codec or slot-reserved check in `KNOWS_ITS_OWN_CODEC`?
fn knows_its_own_codec(krate: &str, files: &[String], function: &str, text: &str) -> bool {
    !files.is_empty()
        && KNOWS_ITS_OWN_CODEC.iter().any(|entry| {
            let _ = entry.why;
            entry.krate == krate
                && entry.function == function
                && files.iter().all(|file| file == entry.file)
                && entry.literals.contains(&text)
        })
}

/// Is this a function of the kernel that `READS_ITS_OWN_NAME` names?
fn reads_its_own_name(krate: &str, function: &str) -> bool {
    krate == "temper-kernel" && READS_ITS_OWN_NAME.iter().any(|(name, _)| *name == function)
}

/// Is one side of this comparison a `Name`, or what a `Name` gave?
fn compares_a_name(body: &Body, call: &Call) -> bool {
    call.printed.starts_with("<Name as")
        || call.printed.starts_with("<&Name as")
        || call.args.iter().any(|argument| body.came_from_a_name(argument, &mut BTreeSet::new()))
}

/// The text of each literal or constant this argument reads.
fn literals_of(program: &Program, body: &Body, argument: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut origins = BTreeSet::new();
    body.origins(argument, false, &mut seen, &mut origins);
    let mut texts = Vec::new();
    for origin in origins {
        match origin {
            Origin::Literal(text) => texts.push(text),
            Origin::Constant(key) => texts.extend(program.text_of_constant(&key)),
            Origin::Made(_) | Origin::Computed(_) | Origin::Parameter(_) | Origin::Held => {}
        }
    }
    texts
}

// ---- no-evolution ----

fn no_evolution() -> Result<Vec<String>> {
    for (shown, text, due) in JUDGES_A_CHANGE_CASES {
        let found = said_in(shown, text, &NO_EVOLUTION);
        if found.is_empty() == due {
            return Err(format!("{shown} holding {text:?} gave {found:?}, and a line is due: {due}"));
        }
    }
    let ws = workspace()?;
    let kernel = kernel_crates(&ws);
    let mut broken = words_said(&ws, &kernel, &NO_EVOLUTION)?;
    broken.extend(ways_into_the_runtime(&ws, &kernel)?);
    let program = read_mir(&ws, &kernel)?;
    let methods = read_and_write_methods(&program.mirs);
    let mut written = locations(&program, &methods.writes);
    written.extend(location_of(&program, &Origin::Made(WRITES_WHAT_IT_GIVES.to_string())));
    if written.is_empty() {
        return Err("no kernel crate writes anywhere, so this read nothing".to_string());
    }
    let mut reads_seen = 0;
    for mir in &program.mirs {
        for body in &mir.bodies {
            for call in &body.calls {
                broken.extend(other_way_to_read(&mir.krate, body, call));
                let Some(method) = methods.reads.iter().find(|method| method.names(call)) else {
                    continue;
                };
                let Some(location) = call.args.get(method.argument) else {
                    continue;
                };
                reads_seen += 1;
                broken.extend(read_outside_the_log(&program, mir, body, call, location, &written));
            }
        }
    }
    if reads_seen == 0 {
        return Err("no kernel crate reads anywhere, so this read nothing".to_string());
    }
    broken.sort();
    broken.dedup();
    Ok(broken)
}

/// A call that takes a location as one of its arguments, with which.
#[derive(Clone, PartialEq, Eq)]
struct StoreMethod {
    qualifier: Option<&'static str>,
    method: String,
    argument: usize,
}

impl StoreMethod {
    fn names(&self, call: &Call) -> bool {
        call.method == self.method && self.qualifier.is_none_or(|qualifier| call.qualifier_is(qualifier))
    }
}

struct StoreMethods {
    reads: Vec<StoreMethod>,
    writes: Vec<StoreMethod>,
}

fn method(qualifier: &'static str, method: &str) -> StoreMethod {
    StoreMethod {
        qualifier: Some(qualifier),
        method: method.to_string(),
        argument: 1,
    }
}

/// The seam's and the runtime's own reads and writes, and every function that hands its parameter to one,
/// however many calls away, by its own name. A method of `Txn` is checked where it is called.
fn read_and_write_methods(mirs: &[Mir]) -> StoreMethods {
    let mut methods = StoreMethods {
        reads: vec![method("Txn", "get"), method("Txn", "list")],
        writes: vec![method("Txn", "put"), method("Txn", "delete"), method("JournalWriter", "at")],
    };
    grow(mirs, &mut methods.reads);
    grow(mirs, &mut methods.writes);
    methods
}

fn grow(mirs: &[Mir], methods: &mut Vec<StoreMethod>) {
    loop {
        let mut found = Vec::new();
        for body in mirs.iter().flat_map(|mir| &mir.bodies) {
            for call in &body.calls {
                let Some(known) = methods.iter().find(|method| method.names(call)) else {
                    continue;
                };
                let Some(location) = call.args.get(known.argument) else {
                    continue;
                };
                let mut seen = BTreeSet::new();
                let mut origins = BTreeSet::new();
                body.origins(location, false, &mut seen, &mut origins);
                for origin in origins {
                    if let Origin::Parameter(local) = origin
                        && !body.is_txn_method
                        && let Some(argument) = local.checked_sub(1)
                    {
                        let hands_it_on = StoreMethod {
                            qualifier: None,
                            method: body.short.clone(),
                            argument,
                        };
                        if !methods.contains(&hands_it_on) && !found.contains(&hands_it_on) {
                            found.push(hands_it_on);
                        }
                    }
                }
            }
        }
        if found.is_empty() {
            return;
        }
        methods.extend(found);
    }
}

/// A location some kernel code writes to, or reads from, as it can be compared with another.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Location {
    /// The name of what makes it, if something does.
    made_by: Option<String>,
    /// What it says.
    texts: BTreeSet<String>,
}

fn locations(program: &Program, methods: &[StoreMethod]) -> Vec<Location> {
    let mut found = Vec::new();
    for mir in &program.mirs {
        for body in &mir.bodies {
            for call in &body.calls {
                let Some(method) = methods.iter().find(|method| method.names(call)) else {
                    continue;
                };
                let Some(location) = call.args.get(method.argument) else {
                    continue;
                };
                let mut seen = BTreeSet::new();
                let mut origins = BTreeSet::new();
                body.origins(location, false, &mut seen, &mut origins);
                found.extend(origins.into_iter().filter_map(|origin| location_of(program, &origin)));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn location_of(program: &Program, origin: &Origin) -> Option<Location> {
    match origin {
        Origin::Literal(text) => Some(Location {
            made_by: None,
            texts: pieces(text),
        }),
        Origin::Constant(key) => Some(Location {
            made_by: Some(key.clone()),
            texts: program.text_of_constant(key).iter().flat_map(|text| pieces(text)).collect(),
        }),
        Origin::Made(function) => {
            let bodies = program.mirs.iter().flat_map(|mir| &mir.bodies).filter(|body| body.short == *function);
            Some(Location {
                made_by: Some(function.clone()),
                texts: bodies.flat_map(|body| texts_of_a_maker(program, body)).collect(),
            })
        }
        Origin::Computed(_) | Origin::Parameter(_) | Origin::Held => None,
    }
}

/// What a function that makes a location makes it of: its literals, and the text of each constant it hands to a call,
/// as `log_key` hands `LOG_PREFIX` to what builds its key (Sesh, decision 104).
fn texts_of_a_maker(program: &Program, body: &Body) -> BTreeSet<String> {
    let mut texts: BTreeSet<String> = body.literals.iter().flat_map(|text| pieces(text)).collect();
    for argument in body.calls.iter().flat_map(|call| &call.args) {
        let mut seen = BTreeSet::new();
        let mut origins = BTreeSet::new();
        body.origins(argument, false, &mut seen, &mut origins);
        for origin in origins {
            if let Origin::Constant(key) = origin {
                texts.extend(program.text_of_constant(&key).iter().flat_map(|text| pieces(text)));
            }
        }
    }
    texts
}

/// The readable runs of a literal. A format string reaches the MIR with bytes of its own between its pieces.
fn pieces(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut piece = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // `\x07`, or `\n` and the like.
            let skip = if chars.peek() == Some(&'x') { 3 } else { 1 };
            for _ in 0..skip {
                chars.next();
            }
            found.insert(std::mem::take(&mut piece));
        } else if c.is_ascii_graphic() {
            piece.push(c);
        } else {
            found.insert(std::mem::take(&mut piece));
        }
    }
    found.insert(piece);
    found.retain(|piece| piece.len() > 1);
    found
}

impl Location {
    /// Do these two say the same place? A prefix read and a whole key written do.
    fn same_place(&self, other: &Location) -> bool {
        if self.made_by.is_some() && self.made_by == other.made_by {
            return true;
        }
        self.texts.iter().any(|mine| {
            other.texts.iter().any(|theirs| mine.starts_with(theirs.as_str()) || theirs.starts_with(mine.as_str()))
        })
    }
}

/// Why this read names a location the kernel has no business reading, if it does.
fn read_outside_the_log(
    program: &Program,
    mir: &Mir,
    body: &Body,
    call: &Call,
    location: &str,
    written: &[Location],
) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut origins = BTreeSet::new();
    body.origins(location, false, &mut seen, &mut origins);
    let at = format!("{}: {} reads by {}", mir.krate, body.path, call.path);
    let mut broken = Vec::new();
    if origins.is_empty() {
        broken.push(format!("{at}: can't tell where it reads from {location}"));
    }
    for origin in &origins {
        let why = match origin {
            Origin::Parameter(_) if body.is_txn_method || !body.is_closure => continue,
            Origin::Parameter(_) => Some("a closure's parameter".to_string()),
            Origin::Held => Some("a location held in a value, which a request or a record could name".to_string()),
            Origin::Computed(callee) => Some(format!(
                "a location computed by {callee}, where a row is named by a function or a constant a write names too"
            )),
            Origin::Literal(_) | Origin::Constant(_) | Origin::Made(_) => {
                let read = location_of(program, origin);
                match read {
                    Some(read) if read.texts.is_empty() && read.made_by.is_none() => {
                        Some("nothing at all, so it reads under no prefix".to_string())
                    }
                    Some(read) if written.iter().any(|place| read.same_place(place)) => None,
                    Some(read) => Some(format!(
                        "{read:?}, which no kernel code writes: a location only ever read is a slot v1 left behind"
                    )),
                    None => Some("what can't be named".to_string()),
                }
            }
        };
        if let Some(why) = why {
            broken.push(format!("{at}, from {why}"));
        }
    }
    broken
}

/// A way past `Txn` to what the runtime holds, or past a scope handle to what the bucket holds.
fn other_way_to_read(krate: &str, body: &Body, call: &Call) -> Vec<String> {
    let mut broken = Vec::new();
    if call.qualifier_is("Ctx") {
        if RUNTIME_OTHER_WAYS.contains(&call.method.as_str()) {
            broken.push(format!(
                "{krate}: {} calls the runtime's {}: a handler reads only through Txn",
                body.path, call.method
            ));
        }
        if RUNTIME_READS.contains(&call.method.as_str()) {
            let mut seen = BTreeSet::new();
            let mut origins = BTreeSet::new();
            if let Some(location) = call.args.get(1) {
                body.origins(location, false, &mut seen, &mut origins);
            }
            let only_its_own = !origins.is_empty()
                && origins.iter().all(|origin| matches!(origin, Origin::Parameter(_)));
            if !body.is_txn_method || !only_its_own {
                broken.push(format!(
                    "{krate}: {} calls the runtime's {} with a key it did not take as Txn's own: {origins:?}",
                    body.path, call.method
                ));
            }
        }
    }
    if call.method == BUCKET_NAMER {
        let mut seen = BTreeSet::new();
        let mut origins = BTreeSet::new();
        if let Some(name) = call.args.first() {
            body.origins(name, false, &mut seen, &mut origins);
        }
        let from_a_handle = !origins.is_empty()
            && origins.iter().all(|origin| matches!(origin, Origin::Made(made) if SCOPE_PREFIXES.contains(&made.as_str())));
        if !from_a_handle {
            broken.push(format!(
                "{krate}: {} names a place in the bucket from {origins:?}, and not from a scope handle's prefix",
                body.path
            ));
        }
    }
    broken
}

/// Each kernel crate's way into the runtime, as the manifest says it, whatever it renames it to.
fn ways_into_the_runtime(ws: &Workspace, kernel: &[&Crate]) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let packages = metadata(ws, true)?;
    for package in packages.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default();
        if !kernel.iter().any(|krate| krate.name == name) {
            continue;
        }
        for dependency in package.get("dependencies").arr() {
            let depends_on = dependency.get("name").str().unwrap_or_default();
            let runs_a_node = name == RUNS_A_NODE.0 && RUNS_A_NODE.1.contains(&depends_on);
            if depends_on.starts_with("temperd") && !RUNTIME_CRATES.contains(&depends_on) && !runs_a_node {
                broken.push(format!(
                    "{name} depends on {depends_on}: a kernel crate reaches what the runtime stores only through a handler"
                ));
            }
        }
    }
    Ok(broken)
}

// ---- names ----

/// An identifier's words: split at `_` and where lower case meets upper, all lower case.
fn words_of(identifier: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut after_lower = false;
    for c in identifier.chars() {
        if !c.is_alphanumeric() {
            words.push(std::mem::take(&mut word));
            after_lower = false;
            continue;
        }
        if c.is_uppercase() && after_lower {
            words.push(std::mem::take(&mut word));
        }
        after_lower = c.is_lowercase() || c.is_ascii_digit();
        word.extend(c.to_lowercase());
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

fn says<'a>(words: &[String], list: &'a [Said]) -> Option<&'a Said> {
    list.iter().find(|said| {
        !said.words.is_empty()
            && words
                .windows(said.words.len())
                .any(|run| run.iter().zip(said.words).all(|(word, wanted)| word == wanted))
    })
}

/// Which crate, file, name or literal says one of these. A literal counts word by word, so a key or a path
/// says what its parts do.
fn words_said(ws: &Workspace, kernel: &[&Crate], list: &[Said]) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let mut files = 0;
    for krate in kernel {
        if let Some(said) = says(&words_of(&krate.name), list) {
            broken.push(format!("the crate {} is {}", krate.name, said.what));
        }
        for path in source_files(&krate.dir, &ws.root) {
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            files += 1;
            let shown = path.strip_prefix(&ws.root).unwrap_or(&path).display().to_string();
            broken.extend(said_in(&shown, &String::from_utf8_lossy(&bytes), list));
        }
    }
    if files == 0 {
        return Err("no kernel crate has a file, so this read nothing".to_string());
    }
    broken.sort();
    broken.dedup();
    Ok(broken)
}

/// The first of these that these words say, as `says` reads it.
fn says_any<'a>(words: &[String], of: &[&'a Said]) -> Option<&'a Said> {
    of.iter().copied().find(|said| {
        !said.words.is_empty()
            && words
                .windows(said.words.len())
                .any(|run| run.iter().zip(said.words).all(|(word, wanted)| word == wanted))
    })
}

/// What a file's path, names and literals say of these. Only the install checks' own step may say evolution, and only
/// as `JUDGES_A_CHANGE` says.
fn said_in(shown: &str, text: &str, list: &[Said]) -> Vec<String> {
    let (word, file, naming) = JUDGES_A_CHANGE;
    let the_word = |said: &&Said| said.words == [word];
    let but_the_word: Vec<&Said> = list.iter().filter(|said| !the_word(said)).collect();
    let all: Vec<&Said> = list.iter().collect();
    let mut broken = Vec::new();
    let path_list = if shown == file { &but_the_word } else { &all };
    if let Some(said) = says_any(&words_of(shown), path_list) {
        broken.push(format!("{shown}: its path says {}", said.what));
    }
    let speaks_smt = SMT_WORDS.1.iter().any(|prefix| shown.starts_with(prefix));
    let is_said = |words: &[String]| {
        let smt_alone = |said: &&Said| speaks_smt && said.words.iter().all(|one| SMT_WORDS.0.contains(one));
        says_any(words, &all).filter(|said| !smt_alone(said)).map(|said| said.what)
    };
    let tokens = scan(text).tokens;
    for (at, token) in tokens.iter().enumerate() {
        let words = words_of(token);
        // Where the crate names the module, the word is its name only as `mod evolution` or `evolution ::`.
        let after_mod = at.checked_sub(1).and_then(|before| tokens.get(before)).is_some_and(|before| before == "mod");
        let names_the_module = token == word && (after_mod || tokens.get(at + 1).is_some_and(|next| next == "::"));
        if (shown == file && words == [word]) || (naming.contains(&shown) && names_the_module) {
            continue;
        }
        if let Some(what) = is_said(&words) {
            broken.push(format!("{shown}: the name {token} says {what}"));
        }
    }
    for literal in string_literals(text) {
        // With a space in it, it says something to a person: a sentence is no name and no place.
        if literal.text.contains(' ') {
            continue;
        }
        if let Some(what) = is_said(&words_of(&literal.text)) {
            broken.push(format!("{shown}: the literal {:?} says {what}", literal.text));
        }
    }
    broken
}

/// Which file holds a literal that is exactly a name v1 special-cased.
fn v1_names_exactly(ws: &Workspace, kernel: &[&Crate]) -> Vec<String> {
    let mut broken = Vec::new();
    for krate in kernel {
        for path in source_files(&krate.dir, &ws.root) {
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let shown = path.strip_prefix(&ws.root).unwrap_or(&path).display().to_string();
            for literal in string_literals(&String::from_utf8_lossy(&bytes)) {
                if V1_NAMES_EXACTLY.contains(&literal.text.as_str()) {
                    broken.push(format!("{shown}: the literal {:?} is a name v1 special-cased", literal.text));
                }
            }
        }
    }
    broken
}

/// Which kernel crate links a crate that is a capability v2 drops, at any depth, as cargo resolved it.
fn dropped_crates(ws: &Workspace, kernel: &[&Crate]) -> Result<Vec<String>> {
    let metadata = metadata(ws, false)?;
    let mut name_of = BTreeMap::new();
    for package in metadata.get("packages").arr() {
        let id = package.get("id").str().unwrap_or_default().to_string();
        name_of.insert(id, package.get("name").str().unwrap_or_default().to_string());
    }
    let mut depends_on: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for node in metadata.get("resolve").get("nodes").arr() {
        let id = node.get("id").str().unwrap_or_default().to_string();
        let on = node.get("dependencies").arr().iter().filter_map(Json::str).map(str::to_string);
        depends_on.insert(id, on.collect());
    }
    if depends_on.is_empty() {
        return Err("cargo resolved no crate, so this read nothing".to_string());
    }
    let mut broken = Vec::new();
    for (id, name) in &name_of {
        if !kernel.iter().any(|krate| krate.name == *name) {
            continue;
        }
        let mut seen = BTreeSet::new();
        let mut waiting = vec![id.clone()];
        while let Some(next) = waiting.pop() {
            if !seen.insert(next.clone()) {
                continue;
            }
            if let Some(found) = name_of.get(&next)
                && DROPPED_CRATES.contains(&found.as_str())
            {
                broken.push(format!("{name} links {found}, a capability v2 drops"));
            }
            waiting.extend(depends_on.get(&next).into_iter().flatten().cloned());
        }
    }
    broken.sort();
    broken.dedup();
    Ok(broken)
}

fn metadata(ws: &Workspace, no_deps: bool) -> Result<Json> {
    let mut command = Command::new("cargo");
    command.args(["metadata", "--locked", "--format-version", "1"]);
    if no_deps {
        command.arg("--no-deps");
    }
    let out = command
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

// ---- the compiler's MIR ----

/// All the kernel crates' MIR.
struct Program {
    mirs: Vec<Mir>,
    /// What each constant holds, by what `constant_key` makes of its name.
    constants: BTreeMap<String, Vec<String>>,
    /// The constants each constant names.
    constant_refs: BTreeMap<String, Vec<String>>,
}

impl Program {
    /// The text a constant holds, or holds through another.
    fn text_of_constant(&self, key: &str) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut waiting = vec![key.to_string()];
        let mut texts = Vec::new();
        while let Some(next) = waiting.pop() {
            if seen.insert(next.clone()) {
                texts.extend(self.constants.get(&next).into_iter().flatten().cloned());
                waiting.extend(self.constant_refs.get(&next).into_iter().flatten().cloned());
            }
        }
        texts
    }
}

/// One target's MIR.
struct Mir {
    krate: String,
    bodies: Vec<Body>,
    /// The files of this crate that define a function of this name.
    defined_in: BTreeMap<String, Vec<String>>,
}

impl Mir {
    /// The file this function is in, or every file it could be in, since the compiler prints a path only as
    /// long as it must to be unique.
    fn files_of(&self, body: &Body) -> Vec<String> {
        if let Some((file, _)) = body.path.split_once("<impl at ").and_then(|(_, rest)| rest.split_once(':')) {
            return vec![file.to_string()];
        }
        self.defined_in.get(&body.short).cloned().unwrap_or_default()
    }
}

/// One function or closure.
#[derive(Default)]
struct Body {
    /// What the compiler calls it.
    path: String,
    /// Its last segment, without generics: `run_move`.
    short: String,
    is_closure: bool,
    /// A method of an `impl Txn for`: the seam itself, which reads what it is told to.
    is_txn_method: bool,
    parameters: BTreeSet<usize>,
    assigned: BTreeMap<usize, Vec<Assigned>>,
    calls: Vec<Call>,
    literals: Vec<String>,
}

enum Assigned {
    Call(Call),
    Plain(String),
}

#[derive(Clone)]
struct Call {
    /// As the compiler printed it.
    printed: String,
    /// Its qualifier and its method, with no generics.
    path: String,
    /// The path before the method, or the trait for `<T as Trait>::method`.
    qualifier: String,
    method: String,
    args: Vec<String>,
}

impl Call {
    fn qualifier_is(&self, name: &str) -> bool {
        self.qualifier.rsplit("::").next() == Some(name)
    }
}

/// Where a value in a function comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    Literal(String),
    /// A named constant or a promoted one, by what `constant_key` makes of its name.
    Constant(String),
    /// A call to a function of the kernel's.
    Made(String),
    /// A call to anything else.
    Computed(String),
    /// The local, a parameter of this function, as it was handed in.
    Parameter(usize),
    /// A field of a parameter, a closure's capture or a future's saved local.
    Held,
}

impl Body {
    /// Everything this operand's value comes from.
    fn origins(&self, operand: &str, through_a_field: bool, seen: &mut BTreeSet<usize>, out: &mut BTreeSet<Origin>) {
        let mut rest = operand;
        while let Some(at) = rest.find("const ") {
            let (constant, after) = constant_at(&rest[at + "const ".len()..]);
            if let Some(origin) = constant {
                out.insert(origin);
            }
            rest = after;
        }
        let through_a_field = through_a_field || reads_a_field(operand);
        for local in locals_in(operand) {
            self.follow(local, through_a_field, seen, out);
        }
    }

    fn follow(&self, local: usize, through_a_field: bool, seen: &mut BTreeSet<usize>, out: &mut BTreeSet<Origin>) {
        if !seen.insert(local) {
            return;
        }
        let Some(assignments) = self.assigned.get(&local) else {
            if self.parameters.contains(&local) {
                out.insert(if through_a_field || self.is_closure { Origin::Held } else { Origin::Parameter(local) });
            }
            return;
        };
        for assigned in assignments {
            match assigned {
                Assigned::Plain(value) => self.origins(value, through_a_field, seen, out),
                Assigned::Call(call) if CONVERSIONS.contains(&call.method.as_str()) => {
                    for argument in &call.args {
                        self.origins(argument, through_a_field, seen, out);
                    }
                }
                Assigned::Call(call) => {
                    let head = call.path.split("::").next().unwrap_or_default();
                    let last = call.qualifier.rsplit("::").next().unwrap_or_default();
                    if NOT_THE_KERNELS.contains(&head) || NOT_THE_KERNELS.contains(&last) || call.path.starts_with('<') {
                        out.insert(Origin::Computed(call.path.clone()));
                    } else {
                        out.insert(Origin::Made(call.method.clone()));
                    }
                }
            }
        }
    }
}

impl Body {
    /// Did this operand's value come through `Name::as_str`, or is it a `Name` a comparison sees through?
    fn came_from_a_name(&self, operand: &str, seen: &mut BTreeSet<usize>) -> bool {
        locals_in(operand).into_iter().any(|local| {
            seen.insert(local)
                && self.assigned.get(&local).into_iter().flatten().any(|assigned| match assigned {
                    Assigned::Plain(value) => self.came_from_a_name(value, seen),
                    Assigned::Call(call) if call.qualifier_is("Name") && call.method == "as_str" => true,
                    Assigned::Call(call) if CONVERSIONS.contains(&call.method.as_str()) => {
                        call.args.iter().any(|argument| self.came_from_a_name(argument, seen))
                    }
                    Assigned::Call(_) => false,
                })
        })
    }
}

/// The constant at the start of this text, and what follows it.
fn constant_at(text: &str) -> (Option<Origin>, &str) {
    let (quoted, past_quote) = match text.strip_prefix("b\"") {
        Some(rest) => (true, rest),
        None => match text.strip_prefix('"') {
            Some(rest) => (true, rest),
            None => (false, text),
        },
    };
    if quoted {
        let end = closing_quote(past_quote);
        return (Some(Origin::Literal(past_quote[..end].to_string())), &past_quote[(end + 1).min(past_quote.len())..]);
    }
    let end = text.find([',', ';', ')', ' ']).unwrap_or(text.len());
    let name = &text[..end];
    // A number, `true`, a unit, or a function item names no text.
    let names_something = name.starts_with(|c: char| c.is_alphabetic() || c == '<')
        && !matches!(name, "true" | "false")
        && !name.contains("::MAX")
        && !name.contains("::MIN");
    let origin = names_something.then(|| Origin::Constant(constant_key(name)));
    (origin, &text[end..])
}

/// Where the string that starts here closes.
fn closing_quote(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return at,
            _ => escaped = false,
        }
    }
    text.len()
}

/// A constant's name as both its definition and its use can say it: the last segment, and for a promoted
/// one the function and any closure it sits in, whose path the two print differently.
fn constant_key(name: &str) -> String {
    let segments: Vec<String> = path_segments(name).into_iter().filter(|segment| !segment.starts_with('<')).collect();
    let last = segments.last().cloned().unwrap_or_default();
    if !last.starts_with("promoted[") {
        return last;
    }
    let is_inner = |segment: &String| segment.starts_with('{') || segment.starts_with("promoted[");
    let function = segments.iter().rposition(|segment| !is_inner(segment)).unwrap_or(0);
    segments[function..].join("::")
}

/// A path's segments at the top level, `<...>` kept whole.
fn path_segments(path: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut segment = String::new();
    let mut depth = 0_usize;
    let chars: Vec<char> = path.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '-' if chars.get(i + 1) == Some(&'>') => {
                segment.push_str("->");
                i += 2;
                continue;
            }
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ':' if depth == 0 && chars.get(i + 1) == Some(&':') => {
                segments.push(std::mem::take(&mut segment));
                i += 2;
                continue;
            }
            _ => {}
        }
        segment.push(c);
        i += 1;
    }
    segments.push(segment);
    segments
}

/// Does this read a field, as `(_5.0: T)` or `((_5 as Continue).0: T)` does?
fn reads_a_field(operand: &str) -> bool {
    let chars: Vec<char> = operand.chars().collect();
    chars.windows(2).any(|pair| pair[0] == '.' && pair[1].is_ascii_digit())
}

/// The locals a piece of MIR names, outside its strings.
fn locals_in(text: &str) -> Vec<usize> {
    let code = text.split('"').step_by(2);
    let words = code.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '_'));
    words.filter_map(|word| word.strip_prefix('_')?.parse().ok()).collect()
}

/// Builds the kernel crates, each with its MIR, and reads what the compiler wrote. The artifact lines say
/// which file is this tree's, since a build directory can be shared.
fn read_mir(ws: &Workspace, kernel: &[&Crate]) -> Result<Program> {
    let mut build = Command::new("cargo");
    build.args(["build", "--locked", "--message-format=json"]);
    for krate in kernel {
        build.args(["-p", &krate.name]);
    }
    let out = build
        .env("RUSTC_WORKSPACE_WRAPPER", ws.root.join(WITH_MIR))
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !out.status.success() {
        return Err(format!("building the kernel crates for their MIR: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut program = Program {
        mirs: Vec::new(),
        constants: BTreeMap::new(),
        constant_refs: BTreeMap::new(),
    };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else {
            continue;
        };
        if message.get("reason").str() != Some("compiler-artifact") {
            continue;
        }
        let manifest = PathBuf::from(message.get("manifest_path").str().unwrap_or_default());
        let dir = real_path(manifest.parent().unwrap_or(Path::new(".")));
        let Some(krate) = kernel.iter().find(|krate| krate.dir == dir) else {
            continue;
        };
        let file = mir_of_artifact(&message)?;
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut mir = parse_mir(&mut program, &ws.root, &krate.name, &text);
        mir.defined_in = functions_defined(ws, krate);
        program.mirs.push(mir);
    }
    if !program.mirs.iter().any(|mir| !mir.bodies.is_empty()) {
        return Err("the compiler's MIR holds no function, so this read nothing".to_string());
    }
    Ok(program)
}

/// Each function name a crate's files define, as tokens, with the files that do.
fn functions_defined(ws: &Workspace, krate: &Crate) -> BTreeMap<String, Vec<String>> {
    let mut defined: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for path in source_files(&krate.dir, &ws.root) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let shown = path.strip_prefix(&ws.root).unwrap_or(&path).display().to_string();
        let tokens = scan(&String::from_utf8_lossy(&bytes)).tokens;
        for pair in tokens.windows(2) {
            if pair[0] == "fn" {
                defined.entry(pair[1].clone()).or_default().push(shown.clone());
            }
        }
    }
    defined
}

/// A library's artifact names its file under `deps/`, with the hash the MIR file shares. A binary's names
/// only the copy above it, which is a hard link to that file.
fn mir_of_artifact(message: &Json) -> Result<PathBuf> {
    let names: Vec<&Path> = message.get("filenames").arr().iter().filter_map(Json::str).map(Path::new).collect();
    let in_deps = names.iter().find(|path| path.parent().is_some_and(|dir| dir.ends_with("deps")));
    let found = match (in_deps, names.first()) {
        (Some(file), _) => with_mir_extension(file),
        (None, Some(binary)) => {
            let inode = fs::metadata(binary).map_err(|e| format!("{}: {e}", binary.display()))?.ino();
            let deps = binary.parent().unwrap_or(Path::new(".")).join("deps");
            let entries = fs::read_dir(&deps).map_err(|e| format!("{}: {e}", deps.display()))?;
            let same_file = entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .find(|path| fs::metadata(path).is_ok_and(|meta| meta.ino() == inode));
            same_file.as_deref().map(with_mir_extension).unwrap_or_default()
        }
        (None, None) => PathBuf::new(),
    };
    if found.is_file() {
        return Ok(found);
    }
    Err(format!("no MIR file was written beside {names:?}"))
}

fn with_mir_extension(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let is_library = matches!(file.extension().and_then(|e| e.to_str()), Some("rlib" | "rmeta" | "so" | "dylib"));
    let stem = if is_library { stem.strip_prefix("lib").unwrap_or(&stem) } else { &stem };
    file.with_file_name(format!("{stem}.mir"))
}

fn parse_mir(program: &mut Program, root: &Path, krate: &str, text: &str) -> Mir {
    let mut mir = Mir {
        krate: krate.to_string(),
        bodies: Vec::new(),
        defined_in: BTreeMap::new(),
    };
    let mut body: Option<Body> = None;
    let mut constant: Option<String> = None;
    for line in text.lines() {
        if let Some(header) = line.strip_prefix("fn ") {
            body = Some(read_header(root, header));
            continue;
        }
        if let Some(header) = line.strip_prefix("const ").or_else(|| line.strip_prefix("static ")) {
            let name_ends = top_level_colon(header).unwrap_or(header.len());
            let key = constant_key(&header[..name_ends]);
            let in_line = header.ends_with(';');
            read_constant_line(program, &key, header.get(name_ends..).unwrap_or_default());
            constant = (!in_line).then_some(key);
            continue;
        }
        if line == "}" {
            mir.bodies.extend(body.take());
            constant = None;
            continue;
        }
        let line = line.trim();
        if let Some(key) = &constant {
            read_constant_line(program, key, line);
        }
        if let Some(body) = body.as_mut() {
            read_statement(body, line);
        }
    }
    mir
}

fn read_constant_line(program: &mut Program, key: &str, line: &str) {
    let mut rest = line;
    while let Some(at) = rest.find("const ") {
        let (constant, after) = constant_at(&rest[at + "const ".len()..]);
        match constant {
            Some(Origin::Literal(text)) => program.constants.entry(key.to_string()).or_default().push(text),
            Some(Origin::Constant(named)) => program.constant_refs.entry(key.to_string()).or_default().push(named),
            _ => {}
        }
        rest = after;
    }
}

/// Where a constant's name ends, past any `<impl at file:1:2: 3:4>` in it.
fn top_level_colon(header: &str) -> Option<usize> {
    let mut depth = 0_usize;
    let bytes = header.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'<' => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            b':' if depth == 0 && bytes.get(at + 1) == Some(&b' ') => return Some(at),
            _ => {}
        }
    }
    None
}

fn read_header(root: &Path, header: &str) -> Body {
    let open = opening_paren(header).unwrap_or(header.len());
    let path = &header[..open];
    let segments = path_segments(path);
    let is_closure = segments.iter().any(|segment| segment.starts_with('{'));
    let short = segments.iter().rev().find(|segment| !segment.starts_with('{') && !segment.starts_with('<'));
    let parameters = header[open..].split(") ->").next().unwrap_or_default();
    let mut body = Body {
        path: path.to_string(),
        short: short.cloned().unwrap_or_default(),
        is_closure,
        is_txn_method: is_txn_method(root, path),
        ..Body::default()
    };
    let mut rest = parameters.trim_start_matches('(');
    while !rest.is_empty() {
        let end = at_top_level(rest).unwrap_or(rest.len());
        if let Some((local, _)) = rest[..end].split_once(": ")
            && let Some(local) = local.strip_prefix('_').and_then(|local| local.parse().ok())
        {
            body.parameters.insert(local);
        }
        rest = rest.get(end + ", ".len()..).unwrap_or_default();
    }
    body
}

/// Is this function, by the source its impl header stands in, a method of `Txn`?
fn is_txn_method(root: &Path, path: &str) -> bool {
    let Some(start) = path.find("<impl at ") else {
        return false;
    };
    let rest = &path[start + "<impl at ".len()..];
    let Some((span, _)) = rest.split_once('>') else {
        return false;
    };
    let mut parts = span.split(':');
    let (Some(file), Some(line)) = (parts.next(), parts.next().and_then(|line| line.parse::<usize>().ok())) else {
        return false;
    };
    let Ok(text) = fs::read_to_string(root.join(file)) else {
        return false;
    };
    text.lines().nth(line.saturating_sub(1)).is_some_and(|header| header.contains(" Txn for "))
}

fn read_statement(body: &mut Body, line: &str) {
    body.literals.extend(literals_in(line));
    if line.starts_with("let ") || line.starts_with("debug ") {
        return;
    }
    let (place, value) = match line.split_once(" = ") {
        Some((place, value)) if !place.contains('"') && !place.contains('(') || place.starts_with('(') => (Some(place), value),
        _ => (None, line),
    };
    let call = read_call(value);
    if let Some(call) = &call {
        body.calls.push(call.clone());
    }
    let Some(target) = place.and_then(|place| locals_in(place).first().copied()) else {
        return;
    };
    let assigned = match call {
        Some(call) => Assigned::Call(call),
        None => Assigned::Plain(value.trim_end_matches(';').to_string()),
    };
    body.assigned.entry(target).or_default().push(assigned);
}

/// The text of each string or byte string in a line of MIR.
fn literals_in(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("const ") {
        rest = &rest[at + "const ".len()..];
        if let (Some(Origin::Literal(text)), after) = constant_at(rest) {
            found.push(text);
            rest = after;
        }
    }
    found
}

/// A call, which alone among what MIR assigns ends by saying where it returns to.
fn read_call(value: &str) -> Option<Call> {
    let close = value.rfind(") -> ")?;
    let returns = &value[close + ") -> ".len()..];
    if !returns.starts_with('[') && !returns.starts_with("unwind") {
        return None;
    }
    let open = opening_paren(value)?;
    let printed = value[..open].trim();
    let segments = path_segments(printed);
    let mut named: Vec<String> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 && segment.starts_with('<') {
            continue;
        }
        named.push(segment.clone());
    }
    let method = named.pop()?;
    let qualifier = match named.first() {
        Some(first) if first.starts_with('<') => first
            .rsplit_once(" as ")
            .map(|(_, trait_name)| trait_name.trim_end_matches('>'))
            .map(|trait_name| trait_name.split('<').next().unwrap_or(trait_name))
            .unwrap_or(first)
            .to_string(),
        _ => named.join("::"),
    };
    let mut args = Vec::new();
    let mut rest = value.get(open + 1..close).unwrap_or_default();
    while !rest.is_empty() {
        let end = at_top_level(rest).unwrap_or(rest.len());
        args.push(rest[..end].to_string());
        rest = rest.get(end + ", ".len()..).unwrap_or_default();
    }
    Some(Call {
        printed: printed.to_string(),
        path: if qualifier.is_empty() { method.clone() } else { format!("{qualifier}::{method}") },
        qualifier,
        method,
        args,
    })
}

/// The first `(` outside any `<...>`.
fn opening_paren(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'-' if bytes.get(at + 1) == Some(&b'>') => {}
            b'>' if at > 0 && bytes[at - 1] == b'-' => {}
            b'<' => depth += 1,
            b'>' => depth = depth.saturating_sub(1),
            b'(' if depth == 0 => return Some(at),
            _ => {}
        }
    }
    None
}

/// The first `, ` outside any bracket or string.
fn at_top_level(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut escaped = false;
    for (at, byte) in bytes.iter().enumerate() {
        if in_string {
            match byte {
                b'\\' if !escaped => escaped = true,
                b'"' if !escaped => in_string = false,
                _ => escaped = false,
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'-' if bytes.get(at + 1) == Some(&b'>') => {}
            b'>' if at > 0 && bytes[at - 1] == b'-' => {}
            b'(' | b'[' | b'{' | b'<' => depth += 1,
            b')' | b']' | b'}' | b'>' => depth = depth.saturating_sub(1),
            b',' if depth == 0 && bytes.get(at + 1) == Some(&b' ') => return Some(at),
            _ => {}
        }
    }
    None
}
