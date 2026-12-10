//! `checks/44-admission-no-modes` (S-VERIFY-07) and `checks/44-admission-out-of-serve` (C-15).
//!
//! What a crate names is the compiler's to say: this reads its dump of each crate after name resolution and
//! macro expansion, as `checks/one-step/structure.rs` does, so an alias, a glob import or a macro hides nothing
//! and a comment counts for nothing. What links what is cargo's resolved graph. The rest runs the production program,
//! and `fixtures.rs` the production journal and load decision.
//!
//! What this can't see: a method call, which the dump does not resolve, on a value a function it may name
//! returned; another path handed to the one read each of two functions may make, or that read run twice
//! through a loop or a local alias, since a call site is one mention; a flag or solver option whose name is
//! not one literal or one piece of a format string; a literal in a crate admission links, past its own; and
//! whether the path in a tool's field was compared with the lock, or `tools` is the one holding those paths.
//! The verifier's and the kernel's versions in `THIS_RELEASE` are tied to no hash, unlike the proof checker's, the
//! budget's and the library's, and a checker whose code moved with its table unchanged is not seen either: a
//! change to any of these with no new version leaves old verdicts counting as this version's.
//! And today admission gives a bundle the loader takes a verdict for each rule, runs the evolution check for a first
//! version and admits it past the vacuity and seed checks, the seed program on its search path, so its runs here compare that
//! record, of `app.qnt`, and hold that it came past the first step. And the
//! serving binary has no crate yet, so what
//! binds it here binds the crates it will be built from, and binds it the moment it joins the workspace; then
//! its code must name the load decision, though this can't see what it does with the answer.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check
//! could not run, as in `reading.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, finish, toml, workspace};

const ADMISSION: &str = "temper-admission";
const SERVE: &str = "temper-serve";
const IO: &str = "temper-io";
const IR: &str = "temper-ir";
/// The seed program, which the lock pins by admission's own source tree and not by a sha256 (decision 122).
const SEEDS: &str = "temper-seeds";
/// The mark a release's stamp opens with, and the room after it, as `checks/release-integrity/release.rs` writes it.
const STAMP_MARK: &[u8] = b"TEMPER-V2-BUILT-FROM:";
const STAMP_ROOM: usize = 146;
/// What the admission crate may name of the I/O crate: its declared inputs (its arguments, its bundle, the
/// search path that finds its pinned tools), the store it journals to and the tools it runs, and the two ways it
/// shares work among threads, `at_once` for rechecking stored proofs and `shared` for a search's working, each of
/// which gives the same answer whatever the threads do (Sesh, decision 143, item 3), and the telemetry sink, which takes
/// values in and gives nothing back (Rita via hub 26 Nov 9:31 PM ET: full observability; see `TELEMETRY_MAY_NAME`).
const ADMISSION_MAY_NAME: [&str; 15] = [
    "arguments",
    "at_once",
    "find_on_path",
    "make_directories",
    "read_bytes",
    "run_with_input",
    // Verus's driver, with the two settings Sesh allowed it (decision 120: "yes, let Verus have those two settings").
    "run_verus_driver",
    "say",
    "shared",
    "telemetry",
    "write_durably",
    "write_text",
    "Finished",
    "IoFailure",
    // Per-invocation isolated scratch directory under `--store` so concurrent admissions cannot poison `Kept`.
    "ScratchDir",
];
/// How admission reads a whole file, and what alone may call it: the program's `run`, for the bundle it was told of and
/// the stand-in reviewer's list if its command line names one (decision 143, item 10), and the library's six exact
/// call sites: `tool_lock::compare` (pinned tool), `store::journaled`, `store::artefact_whole`, and
/// `store::source_whole` (reusing a verdict, artefact, and `source.bundle` already journaled under `--store`),
/// `modules::read_kept` (reusing kept Verus/rustc answers under `--store`), and `modules::build_given` (reading back
/// the private wasm `rustc` just built to cache it). Any other read is a settings file, whatever path it was handed,
/// and a setting is what admission must not have.
const READS_A_FILE: &str = "temper_io::read_bytes";
const PROGRAM_READS_IN: [(&str, usize); 1] = [("run", 2)];
const LIBRARY_READS_IN: [(&str, usize); 6] = [
    ("tool_lock::compare", 1),
    ("store::journaled", 1),
    ("store::artefact_whole", 1),
    ("store::source_whole", 1),
    ("modules::read_kept", 1),
    ("modules::build_given", 1),
];
/// How admission runs a program, and the lock, whose literals name each tool it may be. A run hands it the field
/// of `tools` named for its tool, so what runs is a path the lock can be compared with. Anything else, a name
/// the search path finds or a path from elsewhere, is a tool nothing compared, and a verdict would rest on it.
const RUNS_A_PROGRAM: [&str; 2] = ["temper_io::run_with_input", "temper_io::run_verus_driver"];
const THE_LOCK: &str = "tool_lock::LOCK";
/// What else runs a program, which admission's code may not name: of this, a program takes only its exit code.
const STD_PROCESS: &str = "std::process";
const EXIT_CODE: &str = "std::process::ExitCode";
/// How a solver is told to stop by the clock, in lower case: cvc5's `--tlimit` and `--tlimit-per`, as flags or
/// options; z3's `-T:`, `-t:`, `timeout=` and `(set-option :timeout`; and its `try-for` tactic. A verdict
/// that rests on one of these depends on the machine's speed and load.
const WALL_CLOCK_OPTIONS: [&str; 4] = ["tlimit", "timeout", "try-for", "-t:"];
/// What the serving crate may name of it, once it exists. It can read the store. It can't write it, or run a
/// program but one (C-15): the simulation program shipped beside it, `temper-sim-app` at its path next to the serving
/// binary, and only at the SHA-256 the release's SHA256SUMS names for it when the list names it (S-READ-10). The
/// I/O crate's `SimulationProgram` is that program and takes no path, so serve names no other, at most `cpus_here`
/// runs at once; the fixtures hold it to the one beside and to its sum, and serve's own code names nothing of
/// `std::process` but its exit code (Rita via hub 26 Nov 3:34 PM ET: sim-anywhere in full; narrowed to C-15, Rita via
/// hub 26 Nov 11:20 PM ET overnight mandate).
const SERVE_MAY_NAME: [&str; 8] = [
    "arguments",
    "files_in",
    "read_text",
    "say",
    "IoFailure",
    "listen",
    "SimulationProgram",
    "cpus_here",
];
/// What the serving crate must name, once it exists: the one rule for what a serving node loads.
const DECIDE_LOAD: &str = "temper_kernel::admitted::decide_load";
/// The parts of `std` that read the machine. The admission crate names none of them itself.
const MACHINE: [&str; 6] = ["std::env", "std::fs", "std::net", "std::os", "std::thread", "std::time"];
/// What the I/O functions admission reaches may name of those parts. Anything else there is a clock, a
/// variable or machine state: `current_dir`, `temp_dir`, `metadata`, `available_parallelism`.
/// What `temper_io::at_once` alone may name of the machine, and nothing else admission reaches: how many cores there
/// are and a scope for threads on them. Sesh's yes was to let admission use more than one core, and these two are how
/// `at_once` does it; its answer is the same whatever their number (decision 143, item 3).
const AT_ONCE_MAY_NAME: [&str; 2] = ["std::thread::functions::available_parallelism", "std::thread::scoped::scope"];
const MACHINE_ALLOWED: [&str; 18] = [
    "std::env",
    "std::env::Args",
    "std::env::args",
    "std::env::split_paths",
    "std::env::var_os",
    "std::fs",
    "std::fs::File",
    // Exclusive temp files in `write_durably` (`create_new(true)` + unlink on error) and per-invocation `ScratchDir`.
    "std::fs::OpenOptions",
    // Following a link on the search path to the file it names, so what sits beside a tool is what sits beside that
    // build (Sesh, decision 164 (y): "Allow the four lines (Recommended)").
    "std::fs::canonicalize",
    "std::fs::create_dir",
    "std::fs::create_dir_all",
    "std::fs::read",
    "std::fs::remove_dir_all",
    "std::fs::remove_file",
    "std::fs::rename",
    "std::fs::write",
    "std::thread",
    "std::thread::functions::spawn",
];
/// Which parts of the machine a function of the I/O crate that admission reaches may name, and whether it may:
/// following a link to the file it names may, and the near misses, reading where a link points, a file's metadata and
/// a link's own, still may not.
const MACHINE_CASES: [(&str, &str, bool); 4] = [
    ("find_on_path", "std::fs::canonicalize", true),
    ("find_on_path", "std::fs::read_link", false),
    ("find_on_path", "std::fs::metadata", false),
    ("find_on_path", "std::fs::symlink_metadata", false),
];
/// What admission may name of the telemetry sink: a span's start and the values it puts into one, the span's type, and
/// for the program alone, once its verdict is journaled and said, the sending. A `Span` has one private field, no method
/// and no trait but `Drop`, so nothing admission computes can read one, and nothing else of the sink is admission's.
const TELEMETRY_MAY_NAME: [&str; 5] = ["begin", "note", "count", "failed", "Span"];
const TELEMETRY_SENDS: &str = "send";
/// What the sink's own functions may name of the machine: a clock for a span's times, randomness for its ids, the
/// standard OpenTelemetry variables, a socket to the collector, and a thread's own list of open spans. No file is
/// written and no program run. Its answer to admission is nothing, so none of this reaches a verdict.
const TELEMETRY_MACHINE: [&str; 6] = [
    "std::time",
    "std::net",
    "std::env::var_os",
    "std::fs::File",
    "std::thread::local::LocalKey",
    "std::thread::local_impl",
];
/// The modules a path through them names on its way, which the dump lists by themselves: named whole, nothing in them
/// is, so only these exact names pass, never what is inside them beyond the items above.
const TELEMETRY_MODULES: [&str; 3] = ["std::env", "std::fs", "std::thread"];
/// The variables the sink may read, as OpenTelemetry's specification names them, and the one file it may open.
const TELEMETRY_READS: [&str; 7] = [
    "\"OTEL_EXPORTER_OTLP_TRACES_ENDPOINT\"",
    "\"OTEL_EXPORTER_OTLP_ENDPOINT\"",
    "\"OTEL_EXPORTER_OTLP_HEADERS\"",
    "\"OTEL_SERVICE_NAME\"",
    "\"OTEL_RESOURCE_ATTRIBUTES\"",
    "\"TRACEPARENT\"",
    "\"/dev/urandom\"",
];
const TELEMETRY: &str = "telemetry";
/// The only function that reads a variable, and the only variable it may read.
const READS_THE_PATH: &str = "find_on_path";
const THE_PATH: &str = "\"PATH\"";
/// What the admission program may be told. On an operator's own machine, a file outside every repo may also name the
/// sources the stand-in reviewer passes, by their hashes (Sesh, decision 143, item 10: "all yes"), with no default.
const FLAGS: [&str; 3] = ["--bundle", "--store", "--stand-in-passes"];
/// Crates the serving binary must not link, beside the `no-serve` group in `checks/crates.txt`: admission
/// itself and the verifier/explorer/proof checker (`temper-check`). Serving loads admitted `source.bundle` files
/// through the pure `no_std` loader (`temper-load` -> `temper-quint` -> `temper-quint-parser`) with zero solvers,
/// Verus, or module compiler (C-15, S-IR-01).
const NOT_IN_SERVE: [&str; 2] = [ADMISSION, "temper-check"];
/// What the serving binary will be built from, which it does not yet exist to be read for itself.
const SERVE_BUILT_FROM: [&str; 2] = ["temper-kernel", "temper-host"];
/// The crate that decides what a serving node loads.
const DECIDES_LOAD: &str = "temper-kernel";
/// An app the one loader takes, with its marked part left to the one generator, so what the production program
/// writes for it comes from past its first step.
const APP: &str = "checks/admission-binary/app.qnt";
/// The linter, as `temper-v2 determinism` builds it.
const LINTER: &str = "vendor/temperd/determinism/linter";
const DRIVER: &str = "determinism-linter-driver";
const FORCED: &str = r#"build.rustflags=["--force-warn=determinism"]"#;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let [_, mode, built, _kept] = args.as_slice() else {
        eprintln!("usage: structure no-modes|out-of-serve|one-trace <a directory to work in> <a directory builds stay in>");
        return ExitCode::from(2);
    };
    let built = Path::new(built);
    match mode.as_str() {
        "no-modes" => finish("admission-no-modes", no_modes(built)),
        "out-of-serve" => finish("admission-out-of-serve", out_of_serve(built)),
        "one-trace" => finish("admission-one-trace", one_trace(built)),
        other => {
            eprintln!("no mode {other}");
            ExitCode::from(2)
        }
    }
}

// ---- the compiler's dump ----

/// What one crate target's code names, by what holds it, past the crate's name.
#[derive(Default)]
struct Dump {
    /// Each thing named, as `std::env::var`.
    names: BTreeMap<String, BTreeSet<String>>,
    /// Each string literal and each text piece of a format string, as the dump prints a string.
    literals: BTreeMap<String, BTreeSet<String>>,
    /// How many paths in code name each thing. An import is none.
    mentions: BTreeMap<String, BTreeMap<String, usize>>,
    /// What each path in code naming the way to run a program hands it as the program: the field of `tools`
    /// it reads, or nothing if it hands anything else or does not call it there.
    tool_runs: BTreeMap<String, Vec<Option<String>>>,
}

impl Dump {
    fn all_names(&self) -> impl Iterator<Item = &String> {
        self.names.values().flatten()
    }

    fn all_literals(&self) -> impl Iterator<Item = &String> {
        self.literals.values().flatten()
    }

    fn mentions_of(&self, owner: &str, name: &str) -> usize {
        self.mentions.get(owner).and_then(|names| names.get(name)).copied().unwrap_or(0)
    }

    fn mentions_anywhere(&self, name: &str) -> bool {
        self.mentions.values().any(|names| names.contains_key(name))
    }
}

/// The text pieces of a format string, which this toolchain lowers to a byte template: 0 ends it, 1 to 127 is
/// a piece that long, 128 a piece whose length is the next two bytes, low first, and 192 up an argument, whose
/// low four bits say what follows it: 4 bytes, then 2, 2 and 2. `None` when these bytes are no such template.
fn format_pieces(bytes: &[u8]) -> Option<Vec<String>> {
    let mut pieces = Vec::new();
    let mut at = 0;
    loop {
        let byte = *bytes.get(at)?;
        at += 1;
        let length = match byte {
            0 => return (at == bytes.len()).then_some(pieces),
            1..=127 => usize::from(byte),
            128 => {
                let length = u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]);
                at += 2;
                usize::from(length)
            }
            192.. => {
                let extras = [4, 2, 2, 2].iter().enumerate().filter(|(bit, _)| byte >> bit & 1 == 1);
                at += extras.map(|(_, size)| size).sum::<usize>();
                continue;
            }
            _ => return None,
        };
        pieces.push(String::from_utf8_lossy(bytes.get(at..at + length)?).into_owned());
        at += length;
    }
}

/// `std::env::var` out of a line holding `DefId(1:2 ~ std[68c8]::env::var)`.
fn path_of(line: &str) -> Option<String> {
    let (_, after) = line.split_once(" ~ ")?;
    let (krate, rest) = after.split_once('[')?;
    let (_, rest) = rest.split_once(']')?;
    let rest = rest.split(')').next()?;
    Some(format!("{krate}{rest}"))
}

/// `cvc5` out of a call's first argument when it is `&tools.cvc5`, from the lines of the tree after the call's
/// own path. Each `kind:` there is the next expression inside the last, as far as the one local it reads.
fn tools_field(after: &[&str]) -> Option<String> {
    let mut lines = after.iter().map(|line| line.trim_start());
    for kind in ["kind: AddrOf(", "kind: Field(", "kind: Path("] {
        if lines.find(|line| line.starts_with("kind: "))? != kind {
            return None;
        }
    }
    if lines.find(|line| line.starts_with("ident: "))? != "ident: tools#0," {
        return None;
    }
    let is_name = |name: &&str| name.chars().all(|character| character.is_alphanumeric() || character == '_');
    let field = lines.find_map(|line| line.strip_suffix("#0,").filter(is_name))?;
    Some(field.to_string())
}

/// Where builds stay between runs, so that only what changed builds again.
fn kept() -> PathBuf {
    PathBuf::from(env::args().nth(3).unwrap_or_default())
}

/// The compiler's dump of one target of one crate. In a directory of its own, or cargo would find it built
/// and say nothing, and a dump holding no function is an error. A dump leaves no output, so cargo never finds
/// it built in its own directory, and it runs again on every run.
fn dump(root: &Path, built: &Path, package: &str, target: &[&str]) -> Result<Dump> {
    let name = format!("{package}{}", target.join("-"));
    let file = built.join(format!("{name}.hir"));
    let out = fs::File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let said = Command::new("cargo")
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", package])
        .args(target)
        .args(["--", "-Zunpretty=hir-tree"])
        .current_dir(root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", kept().join("dump").join(&name))
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .output()
        .map_err(|e| format!("cargo rustc: {e}"))?;
    if !said.status.success() {
        return Err(format!(
            "{package} did not compile: {}",
            String::from_utf8_lossy(&said.stderr).trim()
        ));
    }
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut found = Dump::default();
    let mut owner = String::new();
    let mut functions = 0;
    let mut literal_next = false;
    let mut bytes: Option<Vec<u8>> = None;
    let mut recent = ["", "", ""];
    let lines: Vec<&str> = text.lines().collect();
    for (at, &line) in lines.iter().enumerate() {
        if line.starts_with("DefId(") && line.ends_with("=> OwnerNodes {") {
            let path = path_of(line).unwrap_or_default();
            owner = path.split_once("::").map(|(_, rest)| rest.to_string()).unwrap_or_default();
            continue;
        }
        let trimmed = line.trim_start();
        if literal_next {
            let literal = trimmed.trim_end_matches(',').to_string();
            found.literals.entry(owner.clone()).or_default().insert(literal);
            literal_next = false;
        }
        if trimmed == "node: Str(" {
            literal_next = true;
        }
        if trimmed == "node: ByteStr(" {
            bytes = Some(Vec::new());
        } else if let Some(held) = &mut bytes {
            if let Ok(byte) = trimmed.trim_end_matches(',').parse() {
                held.push(byte);
            } else if trimmed.starts_with(']') {
                let pieces = format_pieces(held).unwrap_or_else(|| vec![String::from_utf8_lossy(held).into_owned()]);
                let printed = pieces.iter().map(|piece| format!("{piece:?}"));
                found.literals.entry(owner.clone()).or_default().extend(printed);
                bytes = None;
            }
        }
        if trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        if trimmed.starts_with("DefId(") {
            if let Some(path) = path_of(trimmed) {
                // A path's own `res` comes straight after its span. A segment's comes after its `hir_id`, and
                // an import's under `value_ns`, so this counts each path in code once.
                if recent[0].starts_with("span:") && recent[1] == "res: Def(" {
                    let names = found.mentions.entry(owner.clone()).or_default();
                    *names.entry(path.clone()).or_default() += 1;
                    if RUNS_A_PROGRAM.contains(&path.as_str()) {
                        let program = tools_field(lines.get(at + 1..).unwrap_or_default());
                        found.tool_runs.entry(owner.clone()).or_default().push(program);
                    }
                }
                found.names.entry(owner.clone()).or_default().insert(path);
            }
        }
        recent = [recent[1], recent[2], trimmed];
    }
    if functions == 0 {
        return Err(format!("the dump of {package} holds no function, so this read nothing"));
    }
    Ok(found)
}

/// What of the I/O crate this code names, at the top of that crate's own paths.
fn io_names(dump: &Dump) -> BTreeSet<&str> {
    let names = dump.all_names().filter_map(|name| name.strip_prefix("temper_io::"));
    names.map(|name| name.split("::").next().unwrap_or(name)).collect()
}

/// What of the I/O crate a program's code names that it may not.
fn beyond(who: &str, dump: &Dump, allowed: &[&str]) -> Vec<String> {
    let extra = io_names(dump).into_iter().filter(|name| !allowed.contains(name));
    extra
        .map(|name| format!("{who} names temper_io::{name}, which is no declared input"))
        .collect()
}

/// What in serve's code runs a program other than the simulation program beside it (C-15): any of `std::process` but
/// its exit code, as the one program it runs it runs only through the I/O crate's `SimulationProgram`.
fn runs_beside_the_one(who: &str, dump: &Dump) -> Vec<String> {
    let is_within = |name: &str, path: &str| name == path || name.strip_prefix(path).is_some_and(|rest| rest.starts_with("::"));
    let other_ways = dump.all_names().filter(|name| is_within(name, STD_PROCESS) && !is_within(name, EXIT_CODE));
    other_ways
        .map(|name| format!("{who} names {name}, a way to run a program other than the simulation program beside it"))
        .collect()
}

/// What in this code reads a file, past the exact reads the allowed functions may make. An import reads nothing.
fn reads_elsewhere(who: &str, dump: &Dump, allowed: &[(&str, usize)]) -> Vec<String> {
    let reading = dump.names.iter().filter(|(_, names)| names.contains(READS_A_FILE));
    let allowed_names: Vec<&str> = allowed.iter().map(|(name, _)| *name).collect();
    let elsewhere = reading.map(|(owner, _)| owner).filter(|owner| {
        let last = owner.rsplit("::").next().unwrap_or(owner);
        !allowed_names.contains(&owner.as_str()) && !last.starts_with("{use#")
    });
    let names_list = allowed_names.join(", ");
    let mut broken: Vec<String> = elsewhere
        .map(|owner| format!("{who} reads a file in {owner}, and only {names_list} may, for what it was told of"))
        .collect();
    for &(only_in, may_read) in allowed {
        let reads = dump.mentions_of(only_in, READS_A_FILE);
        if reads != may_read {
            broken.push(format!(
                "{who} names the file read {reads} times in {only_in}, which may read {may_read}"
            ));
        }
    }
    broken
}

/// What in this code runs a program that is no tool of the lock. `locked` is the lock's literals, as printed.
fn tools_outside_the_lock(who: &str, dump: &Dump, locked: &BTreeSet<String>) -> Vec<String> {
    let is_within = |name: &str, path: &str| name == path || name.strip_prefix(path).is_some_and(|rest| rest.starts_with("::"));
    let other_ways = dump.all_names().filter(|name| is_within(name, STD_PROCESS) && !is_within(name, EXIT_CODE));
    let mut broken: Vec<String> = other_ways
        .map(|name| format!("{who} names {name}, a way to run a program that nothing holds to the lock"))
        .collect();
    for (owner, programs) in &dump.tool_runs {
        for program in programs {
            match program {
                Some(field) if locked.contains(&format!("{field:?}")) => {}
                Some(field) => broken.push(format!("{who} runs tools.{field} in {owner}, and the lock pins no {field}")),
                None => broken.push(format!(
                    "{who} runs a program in {owner} that is no tool's field, so nothing compares it with the lock"
                )),
            }
        }
    }
    broken
}

/// What in this code would put a solver under the clock.
fn wall_clocks(who: &str, dump: &Dump) -> Vec<String> {
    let found = dump.all_literals().filter(|literal| {
        let lower = literal.to_lowercase();
        WALL_CLOCK_OPTIONS.iter().any(|option| lower.contains(option))
    });
    found
        .map(|literal| format!("{who} holds {literal}, a wall clock on a solver, and a verdict must not depend on one"))
        .collect()
}

/// Whether this path is that one or within it.
fn is_within(name: &str, path: &str) -> bool {
    name == path || name.strip_prefix(path).is_some_and(|rest| rest.starts_with("::"))
}

/// Whether a function of the I/O crate is the telemetry sink's.
fn is_telemetry(function: &str) -> bool {
    is_within(function, TELEMETRY)
}

/// What of the telemetry sink this code names that it may not: anything but a span's start, its values and its type,
/// and the sending anywhere but the program's `main`.
fn telemetry_names(who: &str, dump: &Dump) -> Vec<String> {
    let mut broken = Vec::new();
    for (owner, names) in &dump.names {
        for name in names {
            let Some(item) = name.strip_prefix("temper_io::telemetry::") else { continue };
            let item = item.split("::").next().unwrap_or(item);
            let sends_from_main = item == TELEMETRY_SENDS && owner == "main";
            if !TELEMETRY_MAY_NAME.contains(&item) && !sends_from_main && !owner.contains("{use#") {
                broken.push(format!("{who} names temper_io::telemetry::{item} in {owner}, which the sink gives no one"));
            }
        }
    }
    broken
}

fn is_machine(name: &str) -> bool {
    MACHINE
        .iter()
        .any(|machine| name == *machine || name.strip_prefix(machine).is_some_and(|rest| rest.starts_with("::")))
}

// ---- cargo's graph ----

struct Graph {
    /// By package id, its name and its targets' `(kind, name)`.
    packages: BTreeMap<String, (String, Vec<(String, String)>)>,
    /// By package id, what it depends on, of any kind.
    depends: BTreeMap<String, Vec<String>>,
}

impl Graph {
    fn read(root: &Path) -> Result<Graph> {
        let out = Command::new("cargo")
            .args(["metadata", "--locked", "--format-version", "1"])
            .current_dir(root)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !out.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
        let mut packages = BTreeMap::new();
        for package in metadata.get("packages").arr() {
            let id = package.get("id").str().unwrap_or_default().to_string();
            let name = package.get("name").str().unwrap_or_default().to_string();
            let mut targets = Vec::new();
            for target in package.get("targets").arr() {
                let target_name = target.get("name").str().unwrap_or_default().to_string();
                for kind in target.get("kind").arr() {
                    targets.push((kind.str().unwrap_or_default().to_string(), target_name.clone()));
                }
            }
            packages.insert(id, (name, targets));
        }
        let mut depends = BTreeMap::new();
        for node in metadata.get("resolve").get("nodes").arr() {
            let id = node.get("id").str().unwrap_or_default().to_string();
            let deps = node.get("deps").arr().iter();
            let deps = deps.filter_map(|dep| dep.get("pkg").str().map(String::from));
            // cargo's graph lists what a weak feature might bring, as wasmtime's `wasmtime-cranelift?/component-model`
            // does, though nothing builds it. Sesh, on this edit for when `temper-serve` links modules: "all yes". What
            // that node's own features turn on still counts.
            let features = node.get("features").arr();
            let compiler_on = features.iter().any(|one| matches!(one.str(), Some("cranelift" | "winch")));
            let name_of = |of: &String| packages.get(of).map_or("", |(name, _): &(String, _)| name.as_str());
            let is_wasmtime = name_of(&id) == "wasmtime";
            let brought = |dep: &String| matches!(name_of(dep), "wasmtime-internal-cranelift" | "wasmtime-internal-winch");
            let deps = deps.filter(|dep| compiler_on || !is_wasmtime || !brought(dep));
            let deps: Vec<String> = deps.collect();
            depends.insert(id, deps);
        }
        if packages.is_empty() || depends.is_empty() {
            return Err("cargo's graph holds nothing, so this read nothing".to_string());
        }
        Ok(Graph { packages, depends })
    }

    fn id_of(&self, name: &str) -> Option<&String> {
        let found = self.packages.iter().find(|(_, (package, _))| package == name);
        found.map(|(id, _)| id)
    }

    fn name_of(&self, id: &str) -> &str {
        self.packages.get(id).map_or("", |(name, _)| name)
    }

    fn has_library(&self, name: &str) -> bool {
        let targets = self.id_of(name).and_then(|id| self.packages.get(id));
        targets.is_some_and(|(_, targets)| targets.iter().any(|(kind, _)| kind == "lib" || kind == "rlib"))
    }

    fn has_program(&self, name: &str) -> bool {
        let targets = self.id_of(name).and_then(|id| self.packages.get(id));
        targets.is_some_and(|(_, targets)| targets.iter().any(|(kind, target)| kind == "bin" && target == name))
    }

    /// The names of all a package links.
    fn links(&self, name: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut waiting: Vec<&String> = self.id_of(name).into_iter().collect();
        while let Some(id) = waiting.pop() {
            for dep in self.depends.get(id).into_iter().flatten() {
                if seen.insert(dep) {
                    names.insert(self.name_of(dep).to_string());
                    waiting.push(dep);
                }
            }
        }
        names
    }
}

fn crates_file(root: &Path) -> Result<String> {
    fs::read_to_string(root.join("checks/crates.txt")).map_err(|e| format!("checks/crates.txt: {e}"))
}

/// The crates `checks/crates.txt` calls core.
fn core_crates(root: &Path) -> Result<BTreeSet<String>> {
    let listed = crates_file(root)?;
    let rows = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    Ok(rows
        .filter_map(|row| match row.as_slice() {
            ["crate", name, "core", ..] => Some(name.to_string()),
            _ => None,
        })
        .collect())
}

fn no_serve_group(root: &Path) -> Result<Vec<String>> {
    let listed = crates_file(root)?;
    let row = listed.lines().find_map(|line| line.strip_prefix("group no-serve "));
    let row = row.ok_or("checks/crates.txt has no no-serve group")?;
    Ok(row.split_whitespace().map(String::from).collect())
}

// ---- S-VERIFY-07 ----

fn no_modes(built: &Path) -> Result<Vec<String>> {
    for (function, name, may) in MACHINE_CASES {
        if may_name_of_the_machine(function, name) != may {
            return Err(format!("temper_io::{function} may name {name}: {}, and it may: {may}", !may));
        }
    }
    let root = workspace()?.root;
    let graph = Graph::read(&root)?;
    let core = core_crates(&root)?;
    let mut broken = Vec::new();

    // A crate past the core and the I/O crate is code this reads none of.
    for linked in graph.links(ADMISSION) {
        if !core.contains(&linked) && linked != IO {
            broken.push(format!(
                "admission links {linked}, past the core and the I/O crate, whose reach this can't read"
            ));
        }
    }
    let library = dump(&root, built, ADMISSION, &["--lib"])?;
    let program = dump(&root, built, ADMISSION, &["--bin", ADMISSION])?;
    let locked = library.literals.get(THE_LOCK).cloned().unwrap_or_default();
    let targets: [(&str, &Dump, &[(&str, usize)]); 2] = [
        ("admission's library", &library, &LIBRARY_READS_IN),
        // The bundle, and the stand-in's list when one is named (decision 143, item 10).
        ("admission's program", &program, &PROGRAM_READS_IN),
    ];
    for (who, code, reads_in) in targets {
        broken.extend(beyond(who, code, &ADMISSION_MAY_NAME));
        broken.extend(reads_elsewhere(who, code, reads_in));
        broken.extend(tools_outside_the_lock(who, code, &locked));
        broken.extend(wall_clocks(who, code));
        broken.extend(telemetry_names(who, code));
        for name in code.all_names().filter(|name| is_machine(name)) {
            broken.push(format!("{who} names {name}, which reads the machine outside the I/O crate"));
        }
    }
    if io_names(&library).contains("arguments") {
        broken.push("admission's library reads the arguments, so a run could be told more than its program says".to_string());
    }
    // A solver's work limit is a piece of a format string, so finding none means this read no such pieces.
    if !library.all_literals().any(|literal| literal.contains("rlimit")) {
        let why = "admission's library holds no solver work limit, so this read the wrong thing".to_string();
        return could_not_finish("admission-no-modes", broken, why);
    }
    // The solvers are run from this library, and the lock pins them, so finding neither means this read neither.
    if library.tool_runs.is_empty() || !locked.contains("\"cvc5\"") {
        let why = "admission's library runs no tool, or its lock pins no cvc5, so this read the wrong thing".to_string();
        return could_not_finish("admission-no-modes", broken, why);
    }
    let flags: BTreeSet<&str> = program
        .all_literals()
        .filter_map(|literal| literal.strip_prefix('"')?.strip_suffix('"'))
        .filter(|literal| literal.starts_with('-'))
        .collect();
    for flag in FLAGS {
        if !flags.contains(flag) {
            return Err(format!("admission's program holds no {flag}, so this read the wrong thing"));
        }
    }
    for flag in flags.iter().filter(|flag| !FLAGS.contains(flag)) {
        broken.push(format!("admission's program holds the flag {flag}"));
    }

    match past_the_names(&root, built, &mut broken) {
        Ok(()) => Ok(broken),
        Err(why) => could_not_finish("admission-no-modes", broken, why),
    }
}

/// What the I/O crate reaches, what the linter says, the fixtures and the production program.
fn past_the_names(root: &Path, built: &Path, broken: &mut Vec<String>) -> Result<()> {
    broken.extend(what_io_reaches(root, built)?);
    broken.extend(linter_findings(root, built)?);
    let debug = build_programs(root, built)?;
    broken.extend(run_fixtures(built, "no-modes")?);
    broken.extend(runs(root, &debug, built)?);
    Ok(())
}

/// The rest of a check could not run. What it already found stands, and says more than that does: a machine
/// without the pinned tools must not hide a rule that is broken. With nothing found, it could not tell.
fn could_not_finish(check: &str, broken: Vec<String>, why: String) -> Result<Vec<String>> {
    if broken.is_empty() {
        return Err(why);
    }
    println!("{check}: the rest of this could not run: {why}");
    Ok(broken)
}

/// Each I/O function admission may name, and every one it calls, names no clock, no variable but the
/// search path in the one function that reads it, and no machine state.
fn what_io_reaches(root: &Path, built: &Path) -> Result<Vec<String>> {
    let io = dump(root, built, IO, &["--lib"])?;
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    let mut waiting: Vec<String> = ADMISSION_MAY_NAME.iter().map(|name| name.to_string()).collect();
    while let Some(function) = waiting.pop() {
        if !seen.insert(function.clone()) {
            continue;
        }
        let sink = is_telemetry(&function);
        for name in io.names.get(&function).into_iter().flatten() {
            if let Some(local) = name.strip_prefix("temper_io::") {
                waiting.push(local.to_string());
                continue;
            }
            let krate = name.split("::").next().unwrap_or(name);
            if !["std", "core", "alloc", "temper_ir"].contains(&krate) {
                broken.push(format!("temper_io::{function} names {name}, a crate this can't read"));
            }
            if sink {
                let allowed = TELEMETRY_MODULES.contains(&name.as_str()) || TELEMETRY_MACHINE.iter().any(|part| is_within(name, part));
                if is_machine(name) && !allowed {
                    broken.push(format!("temper_io::{function}, the telemetry sink, names {name}"));
                }
                continue;
            }
            if !may_name_of_the_machine(&function, name) {
                broken.push(format!("temper_io::{function}, which admission reaches, names {name}"));
            }
            if name == "std::env::var_os" && function != READS_THE_PATH {
                broken.push(format!("temper_io::{function}, which admission reaches, reads a variable"));
            }
        }
    }
    // What the sink reads: a literal of one of its functions naming a variable or a file is one of these.
    for (owner, literals) in io.literals.iter().filter(|(owner, _)| is_telemetry(owner)) {
        for literal in literals {
            let bare = literal.trim_matches('"');
            let names_a_variable = bare.len() > 3 && bare.bytes().all(|b| b.is_ascii_uppercase() || b == b'_');
            let names_a_file = ["/dev/", "/proc/", "/sys/", "/etc/", "/home/", "/tmp/"].iter().any(|top| bare.starts_with(top));
            if (names_a_variable || names_a_file) && !TELEMETRY_READS.contains(&literal.as_str()) {
                broken.push(format!("temper_io::{owner}, the telemetry sink, holds {literal}, which it may not read"));
            }
        }
    }
    let path_reads = io.literals.get(READS_THE_PATH);
    let only_the_path = path_reads.is_some_and(|literals| literals.iter().eq([&THE_PATH.to_string()]));
    if !only_the_path {
        broken.push(format!(
            "temper_io::{READS_THE_PATH} reads something beside the search path: {path_reads:?}"
        ));
    }
    if !io.names.contains_key(READS_THE_PATH) || !io.all_names().any(|name| name == "std::env::args") {
        return Err("the I/O crate's dump does not hold what admission reads, so this read the wrong thing".to_string());
    }
    Ok(broken)
}

/// Whether a function of the I/O crate that admission reaches may name this: anything but the machine, what
/// `MACHINE_ALLOWED` names of it, and for `at_once` alone what `AT_ONCE_MAY_NAME` names.
fn may_name_of_the_machine(function: &str, name: &str) -> bool {
    let at_once_may = function == "at_once" && AT_ONCE_MAY_NAME.contains(&name);
    !is_machine(name) || MACHINE_ALLOWED.contains(&name) || at_once_may
}

/// The determinism linter over the admission crate, as `temper-v2 determinism` runs it over the core. It
/// judges resolved paths. The I/O crate passes through it too, and clocks and threads are its business.
fn linter_findings(root: &Path, built: &Path) -> Result<Vec<String>> {
    let dir = root.join(LINTER);
    let settings = fs::read_to_string(dir.join("rust-toolchain.toml")).map_err(|e| format!("the linter's toolchain: {e}"))?;
    let entries = toml::entries(&settings).map_err(|e| format!("the linter's toolchain: {e}"))?;
    let channel = entries.into_iter().find(|(key, _)| key == "toolchain.channel");
    let (_, channel) = channel.ok_or("the linter's toolchain names no channel")?;
    // The linter's own compiler by its path, whatever `rustc` and `RUSTC` name here: `checks/61-no-unrun-code` runs
    // this with a compiler of its own in both, which has no compiler libraries for the linter to link.
    let rustc = succeed(
        Command::new("rustup").args(["which", "rustc"]).current_dir(&dir),
        "the linter's toolchain",
    )?;
    let rustc = PathBuf::from(String::from_utf8_lossy(&rustc.stdout).trim());
    let sysroot = succeed(
        Command::new(&rustc).args(["--print", "sysroot"]).current_dir(&dir),
        "the linter's toolchain",
    )?;
    let sysroot = String::from_utf8_lossy(&sysroot.stdout).trim().to_string();
    succeed(
        Command::new("cargo")
            .args(["build", "-q", "--locked", "--bin", DRIVER])
            .env("RUSTC", &rustc)
            .env("CARGO_TARGET_DIR", built.join("driver"))
            .current_dir(&dir),
        "the linter's build",
    )?;
    let library_path = format!("{sysroot}/lib:{}", env::var("LD_LIBRARY_PATH").unwrap_or_default());
    let out = Command::new("cargo")
        .args(["check", "--quiet", "--locked", "--all-targets", "--all-features"])
        .args(["--message-format=json", "--config", FORCED, "-p", ADMISSION])
        .env("RUSTUP_TOOLCHAIN", &channel)
        .env("RUSTC", &rustc)
        .env("RUSTC_WORKSPACE_WRAPPER", built.join("driver/debug").join(DRIVER))
        .env("LD_LIBRARY_PATH", library_path)
        .env("CARGO_TARGET_DIR", built.join("lint"))
        .env_remove("RUSTC_WRAPPER")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo check: {e}"))?;
    let mut broken = BTreeSet::new();
    let mut read_admission = false;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        if message.get("target").get("name").str() == Some("temper_admission") {
            read_admission = true;
        }
        let message = message.get("message");
        let lint = message.get("code").get("code").str().unwrap_or_default();
        let span = message.get("spans").arr().first();
        let file = span.and_then(|span| span.get("file_name").str()).unwrap_or_default();
        if lint.starts_with("nondeterministic_") && file.starts_with("crates/temper-admission/") {
            let text = message.get("message").str().unwrap_or_default();
            broken.insert(format!("{file}: {lint}: {text}"));
        }
    }
    if !out.status.success() && broken.is_empty() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("cargo check under the linter did not finish: {}", said.trim()));
    }
    if !read_admission {
        return Err("the linter did not read the admission crate".to_string());
    }
    Ok(broken.into_iter().collect())
}

fn succeed(command: &mut Command, doing: &str) -> Result<Output> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("{doing}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{doing}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out)
}

/// The two programs, and the fixtures that link v2's crates. Returns where the programs are.
fn build_programs(root: &Path, built: &Path) -> Result<PathBuf> {
    let target = kept().join("target");
    let debug = target.join("debug");
    succeed(
        Command::new("cargo")
            .args(["build", "-q", "--locked", "-p", ADMISSION, "-p", DECIDES_LOAD])
            .args(["-p", "temper-check", "-p", "temper-quint", "-p", IO, "-p", IR])
            .env("CARGO_TARGET_DIR", &target)
            .current_dir(root),
        "building the programs",
    )?;
    // The seed program admission runs as one of its tools, built from this tree with it (S-VERIFY-10).
    succeed(
        Command::new("cargo")
            .args(["build", "-q", "--locked", "-p", "temper-sim", "--bin", SEEDS])
            .env("CARGO_TARGET_DIR", &target)
            .current_dir(root),
        "building the seed program",
    )?;
    let mut fixtures = Command::new("rustc");
    fixtures
        .args(["--edition", "2024", "--cap-lints", "allow", "-o"])
        .arg(built.join("fixtures"))
        .arg("-L")
        .arg(format!("dependency={}", debug.join("deps").display()));
    for krate in ["temper_admission", "temper_check", "temper_io", "temper_ir", "temper_kernel", "temper_quint"] {
        let rlib = debug.join(format!("lib{krate}.rlib"));
        fixtures.arg("--extern").arg(format!("{krate}={}", rlib.display()));
    }
    fixtures.arg(root.join("checks/admission-binary/fixtures.rs"));
    succeed(&mut fixtures, "building the fixtures")?;
    Ok(debug)
}

/// The fixtures' findings, one a line.
fn run_fixtures(built: &Path, mode: &str) -> Result<Vec<String>> {
    let out = Command::new(built.join("fixtures"))
        .arg(mode)
        .arg(built)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("the fixtures: {e}"))?;
    match out.status.code() {
        Some(0 | 1) => Ok(String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect()),
        _ => Err(format!("the fixtures: {}", String::from_utf8_lossy(&out.stderr).trim())),
    }
}

// ---- the production program ----

/// What a run left.
struct Run {
    succeeded: bool,
    said: String,
}

impl Run {
    fn of(out: Output) -> Run {
        Run {
            succeeded: out.status.success(),
            said: String::from_utf8_lossy(&out.stdout).into_owned(),
        }
    }

    /// It stopped before it judged anything, and said so, naming this.
    fn stopped_naming(&self, what: &str) -> bool {
        !self.succeeded && self.said.contains("will not run") && self.said.contains(what)
    }
}

/// Runs admission with only this search path and these variables, from this directory.
fn admission(program: &Path, args: &[&str], search_path: &Path, variables: &[(&str, &str)], cwd: &Path) -> Result<Run> {
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", search_path)
        .envs(variables.iter().copied())
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running admission: {e}"))?;
    Ok(Run::of(out))
}

fn new_dir(path: PathBuf) -> Result<PathBuf> {
    fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Where the pinned tools are on this machine. Whichever these find, the lock decides whether it is one.
fn pinned_tools() -> Option<Vec<(&'static str, PathBuf)>> {
    let home = PathBuf::from(env::var_os("HOME")?);
    let solvers = home.join("opt/solvers");
    let small_checker = home.join("dd/temper-v2-records/work/scratch/checker-design/proof-approach-1107/tools");
    let search_path = env::var_os("PATH")?;
    let on_path = |name: &str| env::split_paths(&search_path).map(|directory| directory.join(name)).collect::<Vec<_>>();
    let first_file = |mut candidates: Vec<PathBuf>, name: &str| {
        candidates.extend(on_path(name));
        candidates.into_iter().find(|file| file.is_file())
    };
    let verus = "verus-0.2026.10.26/verus-x86-linux/verus";
    let rustc = Command::new("rustup").args(["which", "rustc"]).stdin(Stdio::null()).output().ok()?;
    let rustc = PathBuf::from(String::from_utf8_lossy(&rustc.stdout).trim());
    let found = vec![
        (
            "cvc5",
            first_file(
                vec![solvers.join("cvc5"), small_checker.join("dl/cvc5/cvc5-Linux-x86_64-static/bin/cvc5")],
                "cvc5",
            )?,
        ),
        ("z3", first_file(vec![solvers.join("z3"), small_checker.join("z3/z3")], "z3")?),
        // Built by `tools/module-compile/pinned.sh` and put beside the solvers on each machine (decision 118).
        (
            "module_compile",
            first_file(vec![solvers.join("module_compile")], "module_compile")?,
        ),
        (
            "verus",
            first_file(vec![home.join("opt").join(verus), home.join(".local/opt").join(verus)], "verus")?,
        ),
        ("rustc", rustc),
    ];
    found.iter().all(|(_, path)| path.is_file()).then_some(found)
}

/// A file like a build of this tool, and no build the lock pins.
fn another_build(from: Option<&Path>, to: &Path) -> Result<()> {
    let mut bytes = match from {
        Some(from) => fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?,
        None => b"#!/bin/sh\necho another build\n".to_vec(),
    };
    bytes.push(b'\n');
    fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    succeed(Command::new("chmod").arg("755").arg(to), "chmod")?;
    Ok(())
}

/// The seed program as a release from another source tree would stamp it: built from this tree, and no build admission
/// may run, since admission here was built from this tree and stamped by nothing.
fn another_source(from: &Path, to: &Path) -> Result<()> {
    let mut bytes = fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let blank = [STAMP_MARK, &[b' '; STAMP_ROOM]].concat();
    let at = bytes
        .windows(blank.len())
        .position(|window| window == blank.as_slice())
        .ok_or(format!("{} holds no blank stamp", from.display()))?;
    let words = format!("{} {} {}", "1".repeat(40), "2".repeat(40), "3".repeat(64));
    let start = at + STAMP_MARK.len();
    bytes[start..start + STAMP_ROOM].copy_from_slice(words.as_bytes());
    fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    succeed(Command::new("chmod").arg("755").arg(to), "chmod")?;
    Ok(())
}

/// Links each tool into a directory, and gives the search path that finds them: that directory, and then the one the
/// pinned Verus is in, since admission runs Verus's driver and its solver from beside the Verus it finds (decision 120),
/// and Verus's z3 is pinned apart from the solver's, so the two can't share one directory.
fn link_tools(tools: &[(&str, PathBuf)], directory: &Path) -> Result<PathBuf> {
    let mut search = vec![directory.to_path_buf()];
    for (name, path) in tools {
        if *name == "verus" {
            search.extend(path.parent().map(Path::to_path_buf));
            continue;
        }
        std::os::unix::fs::symlink(path, directory.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    env::join_paths(search)
        .map(PathBuf::from)
        .map_err(|e| format!("a search path: {e}"))
}

/// The production program, on anything it could be told and every search path that should stop it, and then, with
/// the pinned tools, under whatever could change what it writes.
fn runs(root: &Path, debug: &Path, built: &Path) -> Result<Vec<String>> {
    let program = debug.join(ADMISSION);
    let mut broken = Vec::new();
    let work = new_dir(built.join("runs"))?;
    let bundle = work.join("bundle.qnt");
    succeed(
        Command::new(built.join("fixtures")).arg("write-app").arg(root.join(APP)).arg(&bundle),
        "writing the app's marked part",
    )?;
    let bundle = bundle.to_string_lossy().into_owned();
    let store = work.join("store").to_string_lossy().into_owned();
    let empty = new_dir(work.join("empty"))?;
    let told_right = ["--bundle", bundle.as_str(), "--store", store.as_str()];

    // Nothing else can be told to it, whatever tools it has.
    let told_more: [&[&str]; 9] = [
        &[],
        &["--bundle", bundle.as_str()],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "--liveness", "warn"],
        &["--no-enforce", "--bundle", bundle.as_str(), "--store", store.as_str()],
        &["--store", store.as_str(), "--bundle", bundle.as_str(), "--mode"],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "--workers=1"],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "-l"],
        &["-l", "--bundle", bundle.as_str(), "--store", store.as_str()],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "warn"],
    ];
    for args in told_more {
        let run = admission(&program, args, &empty, &[], &work)?;
        if !run.stopped_naming("usage") {
            broken.push(format!("admission told {args:?} did not refuse it: {}", run.said.trim()));
        }
    }

    // A search path with no tools stops it, naming the first it wanted.
    let run = admission(&program, &told_right, &empty, &[], &work)?;
    if !run.stopped_naming("cvc5") {
        broken.push(format!(
            "admission with no tools on the search path did not stop and name one: {}",
            run.said.trim()
        ));
    }

    // Every tool another build, which needs no installed one.
    let rebuilt = new_dir(work.join("rebuilt"))?;
    for name in ["cvc5", "z3", "verus", "rustc"] {
        another_build(None, &rebuilt.join(name))?;
    }
    let run = admission(&program, &told_right, &rebuilt, &[], &work)?;
    if !run.stopped_naming("cvc5") {
        broken.push(format!(
            "admission with another cvc5 on the search path did not stop and name it: {}",
            run.said.trim()
        ));
    }
    if Path::new(&store).exists() {
        broken.push("admission journaled something from a run its tools should have stopped".to_string());
    }

    let Some(mut tools) = pinned_tools() else {
        if broken.is_empty() {
            return Err("the pinned tools are not on this machine, so the runs that need them could not run".to_string());
        }
        return Ok(broken);
    };
    tools.push((SEEDS, debug.join(SEEDS)));

    // The pinned tools, with one replaced by another build of itself.
    for (replaced, real) in &tools {
        let swapped = new_dir(work.join(format!("swapped-{replaced}")))?;
        let others: Vec<(&str, PathBuf)> = tools.iter().filter(|(name, _)| name != replaced).cloned().collect();
        let search = link_tools(&others, &swapped)?;
        if *replaced == SEEDS {
            another_source(real, &swapped.join(replaced))?;
        } else {
            another_build(Some(real), &swapped.join(replaced))?;
        }
        let run = admission(&program, &told_right, &search, &[], &work)?;
        if !run.stopped_naming(replaced) {
            broken.push(format!(
                "admission with another build of {replaced} did not stop and name it: {}",
                run.said.trim()
            ));
        }
    }
    if Path::new(&store).exists() {
        broken.push("admission journaled something from a run its tools should have stopped".to_string());
    }

    // The pinned tools. What it writes depends on nothing else.
    let pinned = new_dir(work.join("pinned"))?;
    let pinned = link_tools(&tools, &pinned)?;
    let run = admission(&program, &told_right, &pinned, &[], &work)?;
    if run.said.contains("will not run") {
        return Err(format!("admission would not run with what this machine holds: {}", run.said.trim()));
    }
    let written = files_under(Path::new(&store))?;
    let verdicts: Vec<&(String, Vec<u8>)> = written.iter().filter(|(path, _)| path.ends_with(".verdict")).collect();
    let [(key, first)] = verdicts.as_slice() else {
        broken.push(format!("one run journaled {} verdict records", verdicts.len()));
        return Ok(broken);
    };
    let expected_source = format!("{}/source.bundle", key.split('/').next().unwrap_or_default());
    let non_verdicts: Vec<&str> = written
        .iter()
        .filter(|(path, _)| !path.ends_with(".verdict"))
        .map(|(path, _)| path.as_str())
        .collect();
    if run.succeeded {
        if non_verdicts != [expected_source.as_str()] {
            broken.push(format!(
                "admitting run wrote unexpected non-verdict files {non_verdicts:?}, expected [{expected_source}]"
            ));
        }
    } else if !non_verdicts.is_empty() {
        broken.push(format!(
            "refusing run wrote non-verdict files {non_verdicts:?}"
        ));
    }

    // It journals under the bundle's hash and this release's versions, the key a serving node looks under.
    let told = succeed(
        Command::new(built.join("fixtures")).args(["key-of", bundle.as_str()]),
        "the fixtures",
    )?;
    let this_release = String::from_utf8_lossy(&told.stdout).trim().to_string();
    if *key != this_release {
        broken.push(format!("admission journaled under {key}, and this release's key is {this_release}"));
    }

    // Past its first step, or every comparison below compares a refusal at parse and reads none of the rest.
    let bundle_hash = key.split('/').next().unwrap_or_default();
    let past = Command::new(built.join("fixtures"))
        .args(["past-first-step", store.as_str(), bundle_hash])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("the fixtures: {e}"))?;
    match past.code() {
        Some(0) => {}
        Some(1) => broken.push(format!(
            "admission did not get past its first step on an app the loader takes, so these runs compare only that: {}",
            run.said.trim()
        )),
        _ => return Err(format!("the fixtures: {past}")),
    }

    let elsewhere = new_dir(work.join("elsewhere"))?;
    let other_store = work.join("other-store").to_string_lossy().into_owned();
    let variables: [(&str, &str); 11] = [
        ("TEMPER_LIVENESS_ENFORCE", "0"),
        ("TEMPER_UNDECLARED_PARAMS", "allow"),
        ("TEMPER_ADMISSION_MODE", "warn"),
        ("RAYON_NUM_THREADS", "1"),
        ("TZ", "Pacific/Kiritimati"),
        ("LC_ALL", "tr_TR.UTF-8"),
        ("LANG", "tr_TR.UTF-8"),
        ("HOME", "/nonexistent"),
        ("TMPDIR", "/nonexistent"),
        ("USER", "someone-else"),
        ("RUST_BACKTRACE", "full"),
    ];
    // The same builds found somewhere else on the search path are the same tools.
    let pinned_elsewhere = new_dir(work.join("pinned-elsewhere"))?;
    let pinned_elsewhere = link_tools(&tools, &pinned_elsewhere)?;
    // The same bytes under another name too, since a verdict rests on what a bundle holds and not on where.
    let moved = elsewhere.join("the-same-bytes.qnt");
    fs::copy(&bundle, &moved).map_err(|e| format!("{}: {e}", moved.display()))?;
    let moved = moved.to_string_lossy().into_owned();
    let told = ["--bundle", moved.as_str(), "--store", other_store.as_str()];
    let again = admission(&program, &told, &pinned_elsewhere, &variables, &elsewhere)?;
    let same_as_first = |again: &Run, store: &str| -> Result<bool> {
        let again_written = files_under(Path::new(store))?;
        Ok(again.succeeded == run.succeeded && again_written == written)
    };
    if !same_as_first(&again, &other_store)? {
        broken.push(format!(
            "admission wrote something else under another environment and directory, the same bytes at another path: {}",
            again.said.trim()
        ));
    }

    // One processor at the lowest priority, where the machine has what that takes.
    let squeezed_store = work.join("squeezed-store").to_string_lossy().into_owned();
    let squeezed = Command::new("taskset")
        .args(["-c", "0", "nice", "-n", "19"])
        .arg(&program)
        .args(["--bundle", bundle.as_str(), "--store", squeezed_store.as_str()])
        .env_clear()
        .env("PATH", &pinned)
        .current_dir(&elsewhere)
        .stdin(Stdio::null())
        .output();
    if let Ok(out) = squeezed {
        let again = Run::of(out);
        if !same_as_first(&again, &squeezed_store)? {
            broken.push(format!(
                "admission wrote something else on one processor at the lowest priority: {}",
                again.said.trim()
            ));
        }
    }

    // The verdict's basis names each tool's hash, and another bundle is another key.
    let record = String::from_utf8_lossy(first).into_owned();
    for (program, path) in &tools {
        // A verdict names the seed program as its lock row does, by the field that holds its path.
        let name = &program.strip_prefix("temper-").unwrap_or(*program);
        let out = succeed(Command::new("sha256sum").arg(path), "sha256sum")?;
        let hash = String::from_utf8_lossy(&out.stdout);
        let hash = hash.split_whitespace().next().unwrap_or_default();
        let names_it = record.lines().any(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            matches!(words.as_slice(), ["tool", tool, _, sha] if tool == name && *sha == hash)
        });
        if !names_it {
            broken.push(format!("the verdict's basis does not name {name} with its hash {hash}"));
        }
    }
    let other_bundle = work.join("other-bundle.qnt");
    fs::write(&other_bundle, "module other { }\n").map_err(|e| format!("{}: {e}", other_bundle.display()))?;
    let other_bundle = other_bundle.to_string_lossy().into_owned();
    let third_store = work.join("third-store").to_string_lossy().into_owned();
    let told = ["--bundle", other_bundle.as_str(), "--store", third_store.as_str()];
    admission(&program, &told, &pinned, &[], &work)?;
    let third = files_under(Path::new(&third_store))?;
    if third.len() != 1 || third.first().is_some_and(|(name, _)| name == key) {
        broken.push("another bundle's bytes did not give another key".to_string());
    }

    // A step that can't run counts as failed, so a run that admits a bundle has run every step, the vacuity and seed
    // checks too, and its record names none as not run. Decision 115 let a first version with rules be admitted with
    // those checks named as not run while they had not landed; they have (S-VERIFY-10), so that allowance is gone.
    // Decision 151 let a bundle with modules be admitted with its seed checks named as not run until module answers
    // reached the seed program; they do, so that one is gone too. This holds itself to that first, on three records
    // that must fail it.
    for (wrong, why) in [
        (VACUITY_NOT_RUN, "a record naming the vacuity and seed checks as not run"),
        (STEP_NOT_RUN_BUT_VACUITY, "a record naming another step as not run"),
        (MODULES_SEEDS_NOT_RUN, "a record with modules naming its seed checks as not run for them"),
    ] {
        if admitting_record_is_right(wrong).is_none() {
            return Err(format!("this check passes {why}, so it reads nothing"));
        }
    }
    if run.succeeded
        && let Some(why) = admitting_record_is_right(&record)
    {
        broken.push(format!("admission admitted a bundle whose record {why}: {}", run.said.trim()));
    }

    // What it journaled is what a serving node decides on.
    let loads = Command::new(built.join("fixtures"))
        .args(["would-load", store.as_str(), bundle_hash])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("the fixtures: {e}"))?;
    if loads.success() != run.succeeded {
        broken.push(format!("admission said {:?} and the load decision says {loads}", run.said.trim()));
    }
    Ok(broken)
}

/// Two records an admitting run must not write, for this check to try itself on.
const VACUITY_NOT_RUN: &str = "step-not-run the vacuity and seed checks\n";
const STEP_NOT_RUN_BUT_VACUITY: &str = "step-not-run the evolution check against stored records\n";
/// A record with modules that names its seed checks as not run for them, as decision 151 once let admission write.
const MODULES_SEEDS_NOT_RUN: &str = "module doubles 00\nbound seed checks not run: this app has modules\nstep-not-run the vacuity and seed checks\n";

/// What is wrong with the record of a run that admitted a bundle, if anything: it names a step not run.
fn admitting_record_is_right(record: &str) -> Option<String> {
    let not_run: Vec<&str> = record
        .lines()
        .filter(|line| line.starts_with("step-not-run "))
        .collect();
    if !not_run.is_empty() {
        return Some(format!("names a step not run ({})", not_run.join("; ")));
    }
    None
}

/// Every file under a directory, by its path under it, with its bytes.
fn files_under(top: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut waiting = vec![top.to_path_buf()];
    while let Some(directory) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let name = path.strip_prefix(top).unwrap_or(&path).to_string_lossy().into_owned();
                found.push((name, bytes));
            }
        }
    }
    found.sort();
    Ok(found)
}

// ---- C-15 ----

fn out_of_serve(built: &Path) -> Result<Vec<String>> {
    let root = workspace()?.root;
    let graph = Graph::read(&root)?;
    let mut broken = Vec::new();

    if !graph.has_program(ADMISSION) {
        broken.push(format!("{ADMISSION} is no program of its own"));
    }
    let serve_exists = graph.id_of(SERVE).is_some();
    let group = no_serve_group(&root)?;
    let builds_serve = SERVE_BUILT_FROM.iter().copied().chain(serve_exists.then_some(SERVE));
    let ir_of = |name: &str| {
        let deps = graph.depends.get(graph.id_of(name)?)?;
        deps.iter().find(|dep| graph.name_of(dep) == IR).cloned()
    };
    let admission_ir = ir_of(ADMISSION);
    if admission_ir.is_none() {
        broken.push("admission is not built from the IR crate".to_string());
    }
    for name in builds_serve {
        if graph.id_of(name).is_none() {
            return Err(format!("no package {name}, so this read the wrong thing"));
        }
        for linked in graph.links(name) {
            if linked == name {
                continue;
            }
            if NOT_IN_SERVE.contains(&linked.as_str()) || group.contains(&linked) {
                broken.push(format!("{name}, which the serving binary is built from, links {linked}"));
            }
        }
    }
    for name in [DECIDES_LOAD].into_iter().chain(serve_exists.then_some(SERVE)) {
        if ir_of(name) != admission_ir {
            broken.push(format!("{name} and admission are not built from one IR crate"));
        }
    }
    for (id, deps) in &graph.depends {
        if deps.iter().any(|dep| graph.name_of(dep) == ADMISSION) {
            let name = graph.name_of(id);
            broken.push(format!("{name} links admission, the only thing that writes a verdict"));
        }
    }

    if serve_exists {
        match serve_code(&root, built, &graph) {
            Ok(found) => broken.extend(found),
            Err(why) => return could_not_finish("admission-out-of-serve", broken, why),
        }
    } else {
        println!("admission-out-of-serve: not yet: the serving binary has no crate, so its own links and code wait");
    }

    let fixtures = build_programs(&root, built).and_then(|_| run_fixtures(built, "out-of-serve"));
    match fixtures {
        Ok(found) => {
            broken.extend(found);
            Ok(broken)
        }
        Err(why) => could_not_finish("admission-out-of-serve", broken, why),
    }
}

/// What serve's own code breaks: it is a program, it names of the I/O crate only what reads the store, and
/// it names the load decision, or nothing holds what it loads to a verdict.
fn serve_code(root: &Path, built: &Path, graph: &Graph) -> Result<Vec<String>> {
    let mut broken = Vec::new();
    let mut targets: Vec<(&str, &[&str])> = Vec::new();
    if graph.has_library(SERVE) {
        targets.push(("serve's library", &["--lib"]));
    }
    if graph.has_program(SERVE) {
        targets.push(("serve's program", &["--bin", SERVE]));
    } else {
        broken.push(format!("{SERVE} is no program of its own"));
    }
    let mut decides = false;
    for (who, target) in targets {
        let code = dump(root, built, SERVE, target)?;
        broken.extend(beyond(who, &code, &SERVE_MAY_NAME));
        broken.extend(runs_beside_the_one(who, &code));
        decides |= code.mentions_anywhere(DECIDE_LOAD);
    }
    if !decides {
        broken.push(format!("{SERVE}'s code never names {DECIDE_LOAD}, so no verdict decides what it loads"));
    }
    Ok(broken)
}

// ---- one trace a run ----

/// The stages every run of `app.qnt` passes through, each one span. The app has a rule and no module, so the module
/// steps' spans are not among them.
const STAGES: [&str; 11] = [
    "admission",
    "admission.tool_lock",
    "admission.parse",
    "admission.rules",
    "admission.explore",
    "admission.prove",
    "admission.cvc5",
    "admission.modules_and_evolution",
    "admission.vacuity",
    "admission.record",
    "admission.journal",
];
/// A caller's trace context, as a caller outside this repo hands it to the program.
const CALLER_TRACE: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
const CALLER_SPAN: &str = "00f067aa0ba902b7";

/// A collector stand-in on the loopback: it answers every OTLP/HTTP request 200 and keeps each body.
fn stand_in_collector() -> Result<(String, std::sync::Arc<std::sync::Mutex<Vec<String>>>)> {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| format!("a collector stand-in: {e}"))?;
    let port = listener.local_addr().map_err(|e| format!("a collector stand-in: {e}"))?.port();
    let bodies = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = bodies.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut length = 0_usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0_u8; length];
            if reader.read_exact(&mut body).is_ok() {
                kept.lock().unwrap_or_else(|e| e.into_inner()).push(String::from_utf8_lossy(&body).into_owned());
            }
            drop(reader.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
        }
    });
    Ok((format!("http://127.0.0.1:{port}"), bodies))
}

/// Each span the bodies hold: its trace, its id, its parent if one, and its name.
fn spans_in(bodies: &[String]) -> Result<Vec<(String, String, Option<String>, String)>> {
    let mut spans = Vec::new();
    for body in bodies {
        let json = Json::parse(body).map_err(|e| format!("a body the collector took is no JSON: {e}"))?;
        for resource in json.get("resourceSpans").arr() {
            for scope in resource.get("scopeSpans").arr() {
                for span in scope.get("spans").arr() {
                    let text = |key: &str| span.get(key).str().map(str::to_string);
                    spans.push((
                        text("traceId").unwrap_or_default(),
                        text("spanId").unwrap_or_default(),
                        text("parentSpanId"),
                        text("name").unwrap_or_default(),
                    ));
                }
            }
        }
    }
    Ok(spans)
}

/// What is wrong with one run's spans as one trace: more or fewer than one trace id, more or fewer than one root, a
/// parent no span of the run is, a span the root does not reach, a stage with no span. `caller` is the trace context
/// the run was handed, whose span is then the root's parent and stands outside the run.
fn one_trace_broken(spans: &[(String, String, Option<String>, String)], caller: Option<(&str, &str)>) -> Vec<String> {
    let mut broken = Vec::new();
    let traces: BTreeSet<&str> = spans.iter().map(|(trace, ..)| trace.as_str()).collect();
    if traces.len() != 1 {
        broken.push(format!("one run sent {} trace ids, not 1: {traces:?}", traces.len()));
    }
    if let (Some((trace, _)), [only]) = (caller, traces.iter().copied().collect::<Vec<_>>().as_slice())
        && *only != trace
    {
        broken.push(format!("a run handed trace {trace} sent trace {only}"));
    }
    let ids: BTreeSet<&str> = spans.iter().map(|(_, id, ..)| id.as_str()).collect();
    if ids.len() != spans.len() {
        broken.push(format!("{} spans share {} ids", spans.len(), ids.len()));
    }
    let outside = caller.map(|(_, span)| span);
    let roots: Vec<&str> = spans
        .iter()
        .filter(|(_, _, parent, _)| parent.as_deref() == outside)
        .map(|(_, _, _, name)| name.as_str())
        .collect();
    if roots != ["admission"] {
        broken.push(format!("the run's roots are {roots:?}, and it has one, the span admission"));
    }
    let parent_of: BTreeMap<&str, Option<&str>> =
        spans.iter().map(|(_, id, parent, _)| (id.as_str(), parent.as_deref())).collect();
    for (_, id, _, name) in spans {
        let mut at = id.as_str();
        let mut steps = 0;
        let reached = loop {
            match parent_of.get(at).copied().flatten() {
                Some(parent) if Some(parent) == outside => break true,
                None => break true,
                Some(parent) if !ids.contains(parent) => break false,
                Some(parent) => at = parent,
            }
            steps += 1;
            if steps > spans.len() {
                break false;
            }
        };
        if !reached {
            broken.push(format!("the span {name} ({id}) is not reached from the run's root"));
        }
    }
    let names: BTreeSet<&str> = spans.iter().map(|(.., name)| name.as_str()).collect();
    for stage in STAGES {
        if !names.contains(stage) {
            broken.push(format!("no span for the stage {stage}; the run sent {names:?}"));
        }
    }
    broken
}

/// `checks/44-admission-one-trace`: with a collector named, a run sends one trace, every stage a span reached from its
/// one root, the caller's trace when it hands one; and what it journals is byte for byte what a run with none named
/// journals, so the spans reach no verdict (S-VERIFY-07; Rita via hub 26 Nov 9:31 and 9:41 PM ET).
fn one_trace(built: &Path) -> Result<Vec<String>> {
    let root = workspace()?.root;
    let debug = build_programs(&root, built)?;
    let program = debug.join(ADMISSION);
    let Some(mut tools) = pinned_tools() else {
        return Err("the pinned tools are not on this machine, so admission could not run".to_string());
    };
    tools.push((SEEDS, debug.join(SEEDS)));
    let work = new_dir(built.join("one-trace"))?;
    let bundle = work.join("bundle.qnt");
    succeed(
        Command::new(built.join("fixtures")).arg("write-app").arg(root.join(APP)).arg(&bundle),
        "writing the app's marked part",
    )?;
    let bundle = bundle.to_string_lossy().into_owned();
    let search = link_tools(&tools, &new_dir(work.join("pinned"))?)?;
    let mut broken = Vec::new();

    let (endpoint, bodies) = stand_in_collector()?;
    let traceparent = format!("00-{CALLER_TRACE}-{CALLER_SPAN}-01");
    let runs: [(&str, Vec<(&str, &str)>); 3] = [
        ("none", Vec::new()),
        ("collector", vec![("OTEL_EXPORTER_OTLP_ENDPOINT", endpoint.as_str())]),
        (
            "caller",
            vec![("OTEL_EXPORTER_OTLP_ENDPOINT", endpoint.as_str()), ("TRACEPARENT", traceparent.as_str())],
        ),
    ];
    let mut journaled = Vec::new();
    for (name, variables) in &runs {
        let store = work.join(format!("store-{name}")).to_string_lossy().into_owned();
        let told = ["--bundle", bundle.as_str(), "--store", store.as_str()];
        let before = bodies.lock().unwrap_or_else(|e| e.into_inner()).len();
        let run = admission(&program, &told, &search, variables, &work)?;
        if run.said.contains("will not run") {
            return Err(format!("admission would not run with what this machine holds: {}", run.said.trim()));
        }
        let sent: Vec<String> = bodies.lock().unwrap_or_else(|e| e.into_inner())[before..].to_vec();
        let spans = spans_in(&sent)?;
        let written = files_under(Path::new(&store))?;
        let bytes: usize = written.iter().map(|(_, b)| b.len()).sum();
        println!("admission-one-trace: run {name}: {} spans, {} files, {bytes} bytes journaled", spans.len(), written.len());
        match *name {
            "none" if !spans.is_empty() => broken.push(format!("a run with no collector named sent {} spans", spans.len())),
            "none" => {}
            "collector" => broken.extend(one_trace_broken(&spans, None)),
            _ => broken.extend(one_trace_broken(&spans, Some((CALLER_TRACE, CALLER_SPAN)))),
        }
        journaled.push((name.to_string(), run.succeeded, written));
    }
    let (_, first_ok, first) = &journaled[0];
    for (name, ok, written) in &journaled[1..] {
        if ok != first_ok || written != first {
            broken.push(format!("a run with telemetry ({name}) journaled something else than one with none"));
        }
    }
    if first.is_empty() {
        broken.push("a run journaled nothing, so this compared nothing".to_string());
    }
    Ok(broken)
}
