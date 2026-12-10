//! `checks/49-one-owner` (C-01) and `checks/49-no-waits-in-a-step` (S-WORK-08): what the compiler says of
//! the tree, read from its own dump of each crate after name resolution and macro expansion. So an alias,
//! a glob import or a macro hides nothing from it, and a comment or a string counts for nothing. The pinned
//! toolchain fixes the dump's form, and a run that finds no function is an error, not a pass.
//!
//! `one-owner`, over every target of every crate, each program included:
//! - Only `temper-step`'s `interpret` gives the IR's effects, targets, follow-ons, expressions and
//!   operators their meaning, with the obligation builder, which runs that step over solver terms. The
//!   loader's checks read the effects and expressions, and no operator. `rule_checks` reads which
//!   expressions read a record. A skin and the harness may write these kinds, and may not match on them.
//!   Any other crate names none. To compute a next record from an effect, a program has to name one.
//! - The IR defines these kinds, and in it only their definitions, what the compiler derives for them and
//!   `Expr::parts`, which walks an expression's children, name them.
//! - The step's `transition` and `evaluate` are named only in `temper-step` and the obligation builder, and a
//!   kernel crate's bodies reach them nowhere
//!   else, however the name got there. Anything else that took next records from them, over a side of its
//!   own, would run no rule.
//! - What holds next records and generated checks has no public way in: each program under
//!   `must-not-compile/` must be refused by the compiler for privacy, and for nothing else.
//! - No two blocks of kernel code are one syntax tree once names and literals are set aside, `self` and
//!   `Self` being names, since moving a method to another type or crate changes exactly those. The arms
//!   of a match whose every arm sends a variant to one literal or name are left out of every block they sit
//!   in: all they say is in what is set aside, and naming each variant they keep no order of anyone's.
//! - Only the checking crate depends on a skin among the kernel crates: one loader calls it.
//! - The journal's one store write: among the kernel crates, only `temper-kernel`'s `commit` and `log` modules
//!   name a commit row's key, its prefix or what makes its value. The harness reads the log by them, and
//!   ships in no node. The compiler's dump of each kernel crate's bodies says what every call and every
//!   function taken as a value reaches, whatever it is called and however it is imported:
//!   `MoveMachine::append_commit` holds the one `Txn::put` of a commit's row and `JournalWriter::put` the
//!   one of a typed view's, which sits under a prefix of its own and can't be a commit's; `taken_out_before`
//!   in `commit::index` holds the one `Txn::delete`, the trim of an actor's log and checkpoints before its
//!   latest checkpoint, in the transaction of the commit that checkpoints it (S-LOG-10). No other kernel
//!   code reaches `Txn::put` or `Txn::delete`, but the read models' file may `put`, whose rows S-LOG-04 holds
//!   to what folding the log gives.
//! - Among the kernel crates only `temper-kernel`, which declares it, names `MoveWatch`: a serving node has no
//!   watch on its moves, so a watch that waited on something could only be the simulator's (S-WORK-08).
//! - All of those go by fixed paths and names, and moving one would turn its rule off with nothing found,
//!   even with the old path kept as an alias, which the compiler resolves past. So a run that does not see
//!   `interpret` name each kind, the step's two functions, the journal's names, its two writes and its trim fails.
//!
//! `no-waits`:
//! - `temper-step` depends only on the IR.
//! - The core has no coroutine and names nothing of futures, tasks, pinning, atomics or spinning.
//! - `temper-step` and the IR, the only crates whose types it can take, and `temper-kernel`, the machine that
//!   runs it, hold no trait object and no function pointer, so no handle can be carried in. The program
//!   `step_takes_only_data.rs` holds the type of `step` itself and of all it takes, and a function pointer is
//!   plain data to it, so this is what refuses one.
//! - The trait objects are `dyn MoveWatch`, S-VERIFY-05's way to hear each move in the simulator, and the policy
//!   authorizer, `dyn Authorizer`, only in `commit.rs` and `read.rs` (decision 99). The watch is held to one method,
//!   which returns nothing, so no answer comes back into a move. The one function pointer is `BundleOf`, which
//!   loads the bundle of an actor's app, only in `commit.rs` (decision 99).
//! - `Txn` holds what section 0 says a transaction is and nothing else, so a machine in a move has nothing
//!   to ask the host beyond its own rows. A method with a default body counts: it builds with every host
//!   as it stands, and any host can answer it from outside.
//!
//! What this can't see: a second interpreter that names none of those kinds, which can only read them
//! through their `Debug` text, a block copied with its shape changed, two matches by variant that say the
//! same literals, a macro in the IR that writes a
//! function called what a derive writes, a write that goes round the transaction to the runtime's own,
//! which `checks/49-one-log-schema` refuses, and what a host does behind one of `Txn`'s methods. The script's
//! fixtures and S-VERIFY-05's
//! differential are what catch a meaning that changed.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check
//! could not run, as in `reading.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::source::{Scan, is_plain_name};
use reading::{Crate, Result, Workspace, closer, finish, scan, scans, workspace};

/// The kinds that say what a move does, as they sit in the IR, each followed by its variants.
const OPERATORS: [&str; 5] = [
    "kinds::expr::UnaryOp::",
    "kinds::expr::BinaryOp::",
    "kinds::expr::ManyOp::",
    "kinds::expr::BindOp::",
    "kinds::expr::Context::",
];
const MEANINGS: [&str; 4] = [
    "kinds::action::Effect::",
    "kinds::action::Target::",
    "kinds::action::FollowOn::",
    "kinds::expr::Expr::",
];
/// What the compiler's derives write in an impl of the IR's kinds.
const DERIVED: [&str; 7] = ["clone", "fmt", "eq", "assert_receiver_is_total_eq", "hash", "cmp", "partial_cmp"];
const SKIN: &str = "temper-quint";
/// The code that parses a skin, which only the skin calls, and the one loader crate calls the skin.
const SKIN_PARSER: &str = "temper-quint-parser";
const LOADER: &str = "temper-load";
const CHECKING: &str = "temper-check";
const STEP: &str = "temper-step";
const IR: &str = "temper-ir";
const KERNEL: &str = "temper-kernel";
/// What makes a commit row's key, as it sits in `temper-kernel`.
const LOG_KEYS: [&str; 2] = ["log::log_key", "log::LOG_PREFIX"];
/// What makes a commit row's value, as a run says it.
const LOG_VALUE: &str = "CommitRecord::to_row";
/// What hears each move in the simulator, as it sits in `temper-kernel`, and its one method.
const WATCH: &str = "commit::MoveWatch";
const WATCH_HEARS: &str = "commit::MoveWatch::decided";
/// What asks the app's policy, as it sits in `temper-kernel`, and the two files that may hold one (decision 99).
const AUTHORIZER: &str = "policy::Authorizer";
const AUTHORIZER_FILES: [&str; 2] = ["crates/temper-kernel/src/commit.rs:", "crates/temper-kernel/src/read.rs:"];
/// The one pointer a machine holds, which loads the bundle of the app an actor runs in, and its one file (decision 99).
const BUNDLE_OF: &str = "commit::BundleOf";
const BUNDLE_OF_FILE: &str = "crates/temper-kernel/src/commit.rs:";
/// The step's two functions, as they sit in `temper-step`.
const STEP_FUNCTIONS: [&str; 2] = ["interpret::transition", "interpret::evaluate"];
/// Where the transaction declares what writes to the store, as it sits in `temper-kernel`.
const PUT: &str = "Txn::put";
const DELETE: &str = "Txn::delete";
const SEAM_WRITES: [&str; 2] = [PUT, DELETE];
/// The kernel's two calls of `put`, each by how its function's path starts and ends: a commit's row, and a
/// typed view's.
const THE_WRITES: [(&str, &str); 2] = [("commit::{impl#", "}::append_commit"), ("journal::{impl#", "}::put")];
/// The kernel's one call of `delete`: the trim, which takes out an actor's log and checkpoints before its latest
/// checkpoint in the transaction of the commit that checkpoints it (S-LOG-10).
const THE_TRIM: &str = "commit::index::taken_out_before";
/// The module whose rows are what folding the log gives, which S-LOG-04's check holds them to.
const READ_MODELS: &str = "read_models";
/// The compiler's two dumps: each crate's items once names resolve, and each body once types do, which is
/// the only one that says which function a method call reaches.
const ITEMS: &str = "hir-tree";
const BODIES: &str = "thir-tree";
/// The compiler's codes for what privacy refuses.
const PRIVACY: [&str; 5] = ["E0451", "E0603", "E0616", "E0624", "E0423"];
/// How long a block has to be before two of one shape are a copy. Smaller ones are the same few calls
/// in a row, which small functions over one type come to by themselves. Counted in tokens with literals
/// set aside.
const SHORTEST_COPY: usize = 100;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, mode, built] = args.as_slice() else {
        eprintln!("usage: structure one-owner|no-waits <a directory to build in>");
        return ExitCode::from(2);
    };
    let built = Path::new(built);
    match mode.as_str() {
        "one-owner" => finish("one-owner", one_owner(built)),
        "no-waits" => finish("no-waits", no_waits(built)),
        other => {
            eprintln!("no mode {other}");
            ExitCode::from(2)
        }
    }
}

/// The crates the compiler reads for these rules. The tool holds no kernel code.
fn read_crates(ws: &Workspace) -> impl Iterator<Item = &Crate> {
    ws.crates.iter().filter(|krate| !krate.is_tool())
}

// ---- the compiler's dump ----

/// One line of a crate's dump with what surrounds it.
struct Place<'a> {
    line: &'a str,
    in_pattern: bool,
    /// What in this crate it sits in, past the crate's name: `loader_checks::walk`.
    owner: &'a str,
    /// The last source place the dump named.
    span: &'a str,
}

/// What picks each of a crate's targets for `cargo rustc`: its library, each program and anything else
/// the compiler reads in it. A build script is a target too, and the crate graph's check refuses those.
fn targets_of(ws: &Workspace, krate: &Crate) -> Result<Vec<Vec<String>>> {
    let metadata = metadata(ws)?;
    let mut targets = Vec::new();
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(krate.name.as_str()) {
            continue;
        }
        for target in package.get("targets").arr() {
            let name = target.get("name").str().unwrap_or_default().to_string();
            let kind = target.get("kind").arr().first().and_then(|kind| kind.str()).unwrap_or_default();
            match kind {
                "bin" | "test" | "bench" | "example" => targets.push(vec![format!("--{kind}"), name]),
                "custom-build" => {}
                _ => targets.push(vec!["--lib".to_string()]),
            }
        }
    }
    if targets.is_empty() {
        return Err(format!("cargo metadata names no target of {}", krate.name));
    }
    Ok(targets)
}

/// Runs one of the compiler's dumps of each of a crate's targets and walks it. Returns how many functions
/// it saw.
fn read_dump(
    ws: &Workspace,
    krate: &Crate,
    dump: &str,
    built: &Path,
    visit: &mut dyn FnMut(&Place<'_>),
) -> Result<usize> {
    let mut functions = 0;
    for target in targets_of(ws, krate)? {
        functions += read_target(ws, krate, &target, dump, built, visit)?;
    }
    Ok(functions)
}

/// One target's dump, which for a big crate is far too much to hold.
fn read_target(
    ws: &Workspace,
    krate: &Crate,
    target: &[String],
    dump: &str,
    built: &Path,
    visit: &mut dyn FnMut(&Place<'_>),
) -> Result<usize> {
    // In a file, since a pipe nobody reads while the dump comes out would stop the dump.
    let said = built.join("dump-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .args(target)
        .args(["--", &format!("-Zunpretty={dump}")])
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut opened_patterns: Vec<usize> = Vec::new();
    let mut owner = String::new();
    let mut span = String::new();
    let mut functions = 0;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s dump: {e}", krate.name))?;
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        while opened_patterns.last().is_some_and(|opened| *opened >= indent) {
            opened_patterns.pop();
        }
        if trimmed.starts_with("pat: Pat {") || trimmed.starts_with("Pat {") {
            opened_patterns.push(indent);
        }
        if let Some(place) = trimmed.strip_prefix("span: ").map(|place| place.trim_end_matches(',')) {
            span.clear();
            span.push_str(place);
        }
        // The dump opens each item or body with its path, and only then says what it is called.
        let opens_a_body = trimmed.starts_with("DefId(0:") && trimmed.ends_with("):");
        let opens_an_item = opens_a_body || (trimmed.starts_with("DefId(0:") && trimmed.ends_with("=> OwnerNodes {"));
        if opens_an_item || trimmed.starts_with("hir_id: HirId(DefId(0:") || trimmed.starts_with("owner_id: DefId(0:") {
            if let Some(found) = local_path(trimmed) {
                owner.clear();
                owner.push_str(found);
            }
        }
        if opens_a_body || trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        visit(&Place {
            line: trimmed,
            in_pattern: !opened_patterns.is_empty(),
            owner: &owner,
            span: &span,
        });
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile: {stderr}", krate.name));
    }
    Ok(functions)
}

/// `temper_check::loader_checks::walk` out of `DefId(0:62 ~ temper_check[a6f6]::loader_checks::walk)`, past
/// the crate's name.
fn local_path(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ ")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// The path into a crate this line names, if it names one: `kinds::action::Effect::Set`.
fn into_crate<'a>(line: &'a str, krate: &str) -> Option<&'a str> {
    let (_, after) = line.split_once(&format!(" ~ {krate}["))?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// The function in this crate this line of a body calls or takes as a value, as the compiler resolved it:
/// `Txn::put`. Whatever a function's type goes on to name of its arguments is no part of it.
fn function_in<'a>(line: &'a str, krate: &str) -> Option<&'a str> {
    let (_, named) = line.strip_prefix("ty: FnDef(DefId(")?.split_once(" ~ ")?;
    let (_, path) = named.strip_prefix(krate)?.strip_prefix('[')?.split_once("]::")?;
    path.split(')').next()
}

// ---- one-owner ----

fn one_owner(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let mut broken = Vec::new();
    let mut functions = 0;
    let mut seen = Seen::default();
    for krate in read_crates(&ws) {
        functions += read_dump(&ws, krate, ITEMS, built, &mut |place| {
            seen.read(krate, place);
            let ir = into_crate(place.line, "temper_ir");
            let step = into_crate(place.line, "temper_step");
            let kernel = into_crate(place.line, "temper_kernel");
            let found = ir
                .and_then(|path| Some((path, refused_here(krate, place, path)?)))
                .or_else(|| step.and_then(|path| Some((path, past_the_rules(krate, place, path)?))))
                .or_else(|| kernel.filter(|path| LOG_KEYS.contains(path)).and_then(|path| Some((path, second_log_writer(krate, place)?))))
                .or_else(|| kernel.filter(|path| *path == WATCH).and_then(|path| Some((path, watch_in_a_node(krate)?))));
            if let Some((path, why)) = found {
                let finding = format!("{}: {path}: {why}", place.span);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        if !krate.is_kernel() {
            continue;
        }
        let bodies = read_dump(&ws, krate, BODIES, built, &mut |place| {
            let found = if let Some(path) = function_in(place.line, "temper_kernel") {
                seen.read_body(krate, place, path);
                let why = if is_log_value(path) { second_log_writer(krate, place) } else { second_store_write(place, path) };
                why.map(|why| (path, why))
            } else {
                // A method call names no path in the item dump, and only here says what it reaches.
                function_in(place.line, "temper_step").and_then(|path| Some((path, past_the_rules(krate, place, path)?)))
            };
            if let Some((path, why)) = found {
                let finding = format!("{}: {}: {}: {why}", krate.name, place.owner, path);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        if bodies == 0 {
            return Err(format!("the compiler's dump of {}'s bodies holds none, so this read no call in it", krate.name));
        }
    }
    if functions == 0 {
        return Err("the compiler's dumps hold no function, so this read nothing".to_string());
    }
    broken.extend(seen.missing());
    broken.extend(what_compiled(&ws, built)?);
    broken.extend(copies(&ws));
    broken.extend(the_copy_rule_holds());
    broken.extend(who_calls_the_skin(&ws)?);
    Ok(broken)
}

/// Why a crate may not name this kind here, if it may not.
fn refused_here(krate: &Crate, place: &Place<'_>, path: &str) -> Option<&'static str> {
    let is_operator = OPERATORS.iter().any(|kind| path.starts_with(kind));
    let is_meaning = MEANINGS.iter().any(|kind| path.starts_with(kind));
    if !is_operator && !is_meaning {
        return None;
    }
    match krate.name.as_str() {
        IR if only_defines(place, path) => None,
        IR => Some("the IR defines its kinds, and what they mean is the one step's"),
        STEP if in_module(place, "interpret") => None,
        STEP if in_module(place, "rule_checks") && path.starts_with("kinds::expr::Expr::") => None,
        STEP => Some("the one step's meaning is in its interpret module and nowhere else in its crate"),
        CHECKING if in_module(place, "obligation") => None,
        CHECKING => Some("in the checking crate, only the obligation builder reads what an operator means"),
        LOADER if in_module(place, "expr_walk") => None,
        LOADER if in_module(place, "loader_checks") && !is_operator => None,
        LOADER => Some("in the loader crate, only loader_checks and expr_walk inspect IR kinds"),
        SKIN if !place.in_pattern => None,
        SKIN => Some("a skin writes the IR's kinds and reads none of them"),
        _ if !krate.is_kernel() && !place.in_pattern => None,
        _ if !krate.is_kernel() => Some("the harness may write an app in these kinds, and has no copy of what they mean"),
        _ => Some("only temper-step and the obligation builder interpret the IR's kinds, computing a next record or an obligation from them"),
    }
}

/// Is this place in this module, or in something inside it? A module whose name only starts the same is
/// another module.
fn in_module(place: &Place<'_>, module: &str) -> bool {
    place.owner.strip_prefix(module).is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// Does the IR name this kind only to say what it is: in its definition, in what a derive wrote for it,
/// in `Expr::parts`, which walks an expression's children and gives them no meaning, or in the encoder?
fn only_defines(place: &Place<'_>, path: &str) -> bool {
    let in_a_definition = OPERATORS.iter().chain(&MEANINGS).any(|kind| {
        place.owner.starts_with(kind) || kind.strip_suffix("::") == Some(place.owner)
    });
    // A derive's code sits in a macro's expansion, and code written by hand in context 0.
    let derived = !place.span.ends_with("(#0)")
        && place.owner.rsplit_once("::").is_some_and(|(_, method)| DERIVED.contains(&method));
    let walks = place.owner.starts_with("kinds::expr::{impl#")
        && place.owner.ends_with("}::parts")
        && path.starts_with("kinds::expr::Expr::");
    // The encoder writes each kind's bytes and reads them back, and gives them no meaning: C-01 lists it among
    // what only reads the IR's typed lists.
    let encodes = place.owner.starts_with("encoding::");
    in_a_definition || derived || walks || encodes
}

/// Why a crate may not name this part of the step, if it may not: taking next records from `transition`,
/// or a rule's truth from `evaluate`, is a move no rule checked (S-VERIFY-06).
fn past_the_rules(krate: &Crate, place: &Place<'_>, path: &str) -> Option<&'static str> {
    let is_the_step = STEP_FUNCTIONS.contains(&path);
    let may = krate.name == STEP || (krate.name == CHECKING && in_module(place, "obligation"));
    (is_the_step && !may).then_some("a move goes through temper_step::step, which checks every rule on it")
}

/// Why this place may not name a commit row's form, if it may not: the journal schema has one store write
/// (C-01), and a second one would decide what the log holds for itself. The harness ships in no node, and
/// reads the log by these names.
fn second_log_writer(krate: &Crate, place: &Place<'_>) -> Option<&'static str> {
    let may = !krate.is_kernel() || (krate.name == KERNEL && (in_module(place, "commit") || in_module(place, "log")));
    (!may).then_some("the journal schema has one store write, in temper-kernel's commit and log modules")
}

/// Why this crate may not name the watch, if it may not. The harness holds what hears a move, and a kernel crate
/// that held one would have a serving node's moves run its code.
fn watch_in_a_node(krate: &Crate) -> Option<&'static str> {
    (krate.is_kernel() && krate.name != KERNEL).then_some("a serving node has no watch on its moves, and only the harness makes one")
}

/// Is this function what makes a commit row's value?
fn is_log_value(path: &str) -> bool {
    path.starts_with("commit::{impl#") && path.ends_with("}::to_row")
}

/// Which of the kernel's two calls of `put` is in this function, if one is.
fn the_write_in(owner: &str) -> Option<&'static str> {
    let is_it = |(module, function): &(&str, &str)| owner.starts_with(module) && owner.ends_with(function);
    THE_WRITES.iter().find(|write| is_it(write)).map(|(module, _)| *module)
}

/// Why this kernel code may not reach this function of the transaction, if it is a store write it may not
/// make.
fn second_store_write(place: &Place<'_>, path: &str) -> Option<&'static str> {
    let may = !SEAM_WRITES.contains(&path)
        || (path == PUT && (the_write_in(place.owner).is_some() || in_module(place, READ_MODELS)))
        || (path == DELETE && place.owner == THE_TRIM);
    (!may).then_some("the journal schema has one store write, and this is another call of the transaction's put or delete")
}

/// What the rules go by, as a run reads it where it must be.
#[derive(Default)]
struct Seen {
    names: BTreeSet<&'static str>,
    /// Where each of the kernel's two writes calls `put`.
    puts: BTreeMap<&'static str, BTreeSet<String>>,
    /// Where the trim calls `delete`.
    deletes: BTreeSet<String>,
}

impl Seen {
    fn read(&mut self, krate: &Crate, place: &Place<'_>) {
        match krate.name.as_str() {
            STEP => {
                if let Some(path) = into_crate(place.line, "temper_ir").filter(|_| in_module(place, "interpret")) {
                    let kinds = OPERATORS.into_iter().chain(MEANINGS);
                    self.names.extend(kinds.filter(|kind| path.starts_with(kind)));
                }
                if let Some(path) = into_crate(place.line, "temper_step") {
                    self.names.extend(STEP_FUNCTIONS.into_iter().filter(|function| path == *function));
                }
            }
            KERNEL => {
                if let Some(path) = into_crate(place.line, "temper_kernel") {
                    let names = LOG_KEYS.into_iter().chain(SEAM_WRITES);
                    self.names.extend(names.filter(|name| path == *name));
                }
            }
            _ => {}
        }
    }

    /// What a body of a kernel crate reaches in `temper-kernel`. The dump says a call's function twice, at
    /// one place: the call's type, and the type of what it calls.
    fn read_body(&mut self, krate: &Crate, place: &Place<'_>, path: &str) {
        if krate.name != KERNEL {
            return;
        }
        if is_log_value(path) {
            self.names.insert(LOG_VALUE);
        }
        if path == PUT
            && let Some(write) = the_write_in(place.owner)
        {
            self.puts.entry(write).or_default().insert(place.span.to_string());
        }
        if path == DELETE && place.owner == THE_TRIM {
            self.deletes.insert(place.span.to_string());
        }
    }

    /// Each thing a rule goes by that this run did not see where it must be. A rule can't say a thing is
    /// where it may not be while it looks for it by a path nothing has any more.
    fn missing(&self) -> Vec<String> {
        let unseen = |name: &&'static str| !self.names.contains(name);
        let mut missing = Vec::new();
        for kind in OPERATORS.into_iter().chain(MEANINGS).filter(unseen) {
            missing.push(format!("{STEP}'s interpret names no {kind}, and the rules read the IR's kinds by that path"));
        }
        for function in STEP_FUNCTIONS.into_iter().filter(unseen) {
            missing.push(format!("{STEP} holds no {function}, and the rules read the one step by that path"));
        }
        for name in LOG_KEYS.into_iter().chain(SEAM_WRITES).chain([LOG_VALUE]).filter(unseen) {
            missing.push(format!("{KERNEL} names no {name}, and the rules read the journal's store write by that name"));
        }
        for (module, function) in THE_WRITES {
            let puts = self.puts.get(module).map_or(0, BTreeSet::len);
            if puts != 1 {
                missing.push(format!("{module}...{function} calls put {puts} times, and the journal schema's write is one"));
            }
        }
        if self.deletes.len() != 1 {
            missing.push(format!("{THE_TRIM} calls delete {} times, and the journal's trim is one", self.deletes.len()));
        }
        missing
    }
}

/// Each program under `must-not-compile/` against the crate itself: refused for privacy is a pass, and it
/// builds is a broken rule. Any other refusal means the program is out of date, so the check can't run.
fn what_compiled(ws: &Workspace, built: &Path) -> Result<Vec<String>> {
    let target = built.join("programs");
    let status = Command::new("cargo")
        .args(["build", "-q", "--locked", "-p", STEP, "-p", IR])
        .current_dir(&ws.root)
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("{STEP} did not build"));
    }
    let debug = target.join("debug");
    let programs = ws.root.join("checks/one-step/must-not-compile");
    let mut paths: Vec<_> = std::fs::read_dir(&programs)
        .map_err(|e| format!("{}: {e}", programs.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{} holds no program", programs.display()));
    }
    let mut broken = Vec::new();
    for path in paths {
        let out = Command::new("rustc")
            .args(["--edition", "2024", "--emit=metadata", "--crate-type=lib", "-o"])
            .arg(built.join("program.rmeta"))
            .arg("-L")
            .arg(format!("dependency={}", debug.join("deps").display()))
            .arg("--extern")
            .arg(format!("temper_step={}", debug.join("libtemper_step.rlib").display()))
            .arg("--extern")
            .arg(format!("temper_ir={}", debug.join("libtemper_ir.rlib").display()))
            .arg(&path)
            .output()
            .map_err(|e| format!("rustc: {e}"))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if out.status.success() {
            broken.push(format!(
                "{name} compiled: a crate outside the semantics crate can reach what is private to it"
            ));
            continue;
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let codes: Vec<&str> = said
            .lines()
            .filter_map(|line| line.strip_prefix("error[")?.split(']').next())
            .collect();
        if codes.is_empty() || !codes.iter().all(|code| PRIVACY.contains(code)) {
            return Err(format!("{name} is refused for something other than privacy:\n{said}"));
        }
    }
    Ok(broken)
}

/// Blocks of kernel code that are one tree once names and literals are set aside, which is what a copy
/// that was only renamed looks like. Each pair is said once, at the outermost block that is a copy.
/// `is_keyword` leaves `self` and `Self` out, so a method moved to another type is the same tree.
fn copies(ws: &Workspace) -> Vec<String> {
    let mut files = Vec::new();
    for krate in ws.crates.iter().filter(|krate| krate.is_kernel()) {
        files.extend(scans(&ws.root, &krate.dir));
    }
    copies_among(&files)
}

fn copies_among(files: &[(String, Scan)]) -> Vec<String> {
    let mut seen: BTreeMap<String, Vec<(String, usize, usize)>> = BTreeMap::new();
    for (file, scanned) in files {
        let shapes: Vec<&str> = scanned
            .tokens
            .iter()
            .map(|token| if is_plain_name(token) && !is_keyword(token) { "_" } else { token.as_str() })
            .collect();
        // A table by variant's arms say all they say in their names and literals, which are set aside here, so
        // they are the same tree as any other table's of their length: they are left out, of their own match and
        // of every block around it, and what is left of each block is compared and counted.
        let mut kept = vec![true; shapes.len()];
        for (open, token) in scanned.tokens.iter().enumerate() {
            if token == "{"
                && let Some(close) = closer(&scanned.tokens, open)
                && is_a_table_by_variant(&shapes[open + 1..close])
            {
                kept[open + 1..close].fill(false);
            }
        }
        for (open, token) in scanned.tokens.iter().enumerate() {
            if token != "{" {
                continue;
            }
            let Some(close) = closer(&scanned.tokens, open) else { continue };
            let left: Vec<&str> = (open..=close).filter(|at| kept[*at]).map(|at| shapes[at]).collect();
            if left.len() > SHORTEST_COPY {
                seen.entry(left.join(" ")).or_default().push((file.clone(), open, close));
            }
        }
    }
    let copied: Vec<&Vec<(String, usize, usize)>> = seen.values().filter(|places| places.len() > 1).collect();
    let inside_a_longer_copy = |file: &str, open: usize, close: usize| {
        copied.iter().flat_map(|places| places.iter()).any(|(other, from, to)| {
            other == file && *from < open && close < *to
        })
    };
    let mut broken = Vec::new();
    for places in &copied {
        let said: Vec<&(String, usize, usize)> = places
            .iter()
            .filter(|(file, open, close)| !inside_a_longer_copy(file, *open, *close))
            .collect();
        if said.len() > 1 {
            let shown: Vec<String> = said.iter().map(|(file, open, _)| format!("{file} at token {open}")).collect();
            broken.push(format!(
                "one syntax tree in {} places, so one concern has two implementations: {}",
                said.len(),
                shown.join(", ")
            ));
        }
    }
    broken
}

/// A match's arms, each a variant's path, or several joined by `|`, sent to one literal, a constant or nothing:
/// `Kind::One => "one",`. Its order is nobody's, since each arm names its variant.
fn is_a_table_by_variant(inside: &[&str]) -> bool {
    let arms: Vec<&[&str]> = inside.split(|token| *token == ",").collect();
    let Some((last, all_but_last)) = arms.split_last() else { return false };
    let is_arm = |arm: &&[&str]| {
        let Some(at) = arm.windows(2).position(|pair| pair == ["=", ">"]) else { return false };
        let (path, said) = (&arm[..at], &arm[at + 2..]);
        path.first() == Some(&"_")
            && path.iter().all(|token| matches!(*token, "_" | "::" | "|"))
            && said.len() <= 1
            && said.iter().all(|token| *token == "_")
    };
    !all_but_last.is_empty() && all_but_last.iter().all(is_arm) && (last.is_empty() || is_arm(last))
}

/// The rule above on files of its own: two functions whose only likeness is a match by variant each, giving
/// other words, are no copy; two lists of one enum's variants in one order are; and two functions alike but
/// for the words their matches by variant give are still one.
fn the_copy_rule_holds() -> Vec<String> {
    // 25 variants, as BinaryOp has: one's tag a byte and its word a string, both literals.
    let variants = 'a'..='y';
    let arms = |said: fn(char) -> String| variants.clone().map(|at| format!("Op::{at} => {},", said(at))).collect::<String>();
    let tag = format!("fn tag(op: Op) -> u8 {{ match op {{ {} }} }}", arms(|at| format!("b'{at}'")));
    let word = format!("fn word(op: Op) -> &'static str {{ match op {{ {} }} }}", arms(|at| format!("\"{at}{at}\"")));
    let list = variants.clone().map(|at| format!("Op::{at},")).collect::<String>();
    let of_tag = |name: &str| {
        format!("fn {name}(tag: u8) -> Option<Op> {{ let all = [{list}]; all.as_slice().get(usize::from(tag)).copied() }}")
    };
    let mut broken = Vec::new();
    let found = copies_among(&[("tag.rs".to_string(), scan(&tag)), ("word.rs".to_string(), scan(&word))]);
    if !found.is_empty() {
        broken.push(format!("the copy rule's own fixture: two matches by variant are taken for a copy: {found:?}"));
    }
    let found = copies_among(&[("one.rs".to_string(), scan(&of_tag("one"))), ("two.rs".to_string(), scan(&of_tag("two")))]);
    if found.is_empty() {
        broken.push("the copy rule's own fixture: a second list of the variants in order is no copy to it".to_string());
    }
    let with_a_match = |name: &str, said: fn(char) -> String| {
        format!(
            "fn {name}(op: Op) -> Option<Op> {{ let all = [{list}]; let at = match op {{ {} }}; all.as_slice().get(at).copied() }}",
            arms(said)
        )
    };
    let alike = [("one.rs", with_a_match("one", |at| format!("b'{at}'"))), ("two.rs", with_a_match("two", |at| format!("\"{at}\"")))];
    let found = copies_among(&alike.map(|(file, text)| (file.to_string(), scan(&text))));
    if found.is_empty() {
        broken.push("the copy rule's own fixture: two functions alike but for their matches' words are no copy to it".to_string());
    }
    broken
}

fn is_keyword(token: &str) -> bool {
    const KEYWORDS: [&str; 32] = [
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
        "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
        "static", "struct", "super", "trait", "true", "while",
    ];
    KEYWORDS.contains(&token)
}

fn metadata(ws: &Workspace) -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

fn who_calls_the_skin(ws: &Workspace) -> Result<Vec<String>> {
    let metadata = metadata(ws)?;
    let mut broken = Vec::new();
    for package in metadata.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default();
        let is_kernel = ws.crates.iter().any(|krate| krate.name == name && krate.is_kernel());
        let skin_used = package
            .get("dependencies")
            .arr()
            .iter()
            .filter_map(|dep| dep.get("name").str())
            .find(|dep| *dep == SKIN || *dep == SKIN_PARSER);
        if let Some(skin) = skin_used
            && is_kernel
            && name != LOADER
            && name != SKIN
            && name != SKIN_PARSER
        {
            broken.push(format!("{name} depends on {skin}: only {LOADER} calls a skin"));
        }
    }
    Ok(broken)
}

// ---- no-waits ----

/// What can hold a wait, or wait, as it sits in `core`.
const WAITING_THINGS: [&str; 5] = ["::future::", "::task::", "::pin::", "::sync::atomic::", "::hint::spin_loop"];
/// The transaction as SPEC's section 0 lists it: `now`, `epoch`, get, put, delete, list, send, set timer and
/// cancel timer. And what its own store's last failure came to, by the runtime's type, the one thing more: Sesh, decision
/// 115, "the questions one, two, four, yes", to "let a move ask why its storage failed", whose type goes with it by
/// decision 117.
const TXN_ITEMS: [&str; 10] =
    ["now", "epoch", "get", "put", "delete", "list", "send", "set_timer", "cancel_timer", "store_said"];

fn no_waits(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let mut broken = Vec::new();
    let metadata = metadata(&ws)?;
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(STEP) {
            continue;
        }
        for dep in package.get("dependencies").arr() {
            let name = dep.get("name").str().unwrap_or_default();
            if name != IR {
                broken.push(format!("{STEP} depends on {name}: the step depends on nothing but the IR"));
            }
        }
    }
    let mut step_functions = 0;
    let mut txn_items = BTreeSet::new();
    let mut watch_items = BTreeSet::new();
    for krate in ws.crates.iter().filter(|krate| krate.is_core()) {
        let is_step = krate.name == STEP;
        let is_kernel = krate.name == KERNEL;
        // All the step can take is in these two, since it depends on nothing else, and the machine runs it.
        let can_reach_the_step = is_step || krate.name == IR || is_kernel;
        // A trait object whose trait the dump has not said yet, and whether its next line says it.
        let mut in_an_object = false;
        let mut names_a_trait = false;
        let functions = read_dump(&ws, krate, ITEMS, built, &mut |place| {
            if is_kernel {
                txn_items.extend(item_of(place.line, "Txn").map(str::to_string));
                watch_items.extend(item_of(place.line, WATCH).map(str::to_string));
            }
            let mut found = Vec::new();
            if is_kernel && place.owner == WATCH_HEARS && place.line.starts_with("output: Return(") {
                found.push("a watch that returns something: what hears a move has no answer to bring back into it");
            }
            if place.line.starts_with("kind: Coroutine(") {
                found.push("a coroutine: nothing in the core suspends");
            }
            if WAITING_THINGS.iter().any(|thing| names_in_core(place.line, thing)) {
                found.push("what suspends or spins on another thread: nothing in the core waits");
            }
            // The compiler's own `Debug` for a large type writes a trait object in its `fmt`.
            let in_fmt = place.owner.ends_with("::fmt") || place.owner.contains("::fmt::");
            if can_reach_the_step && !in_fmt && place.line.starts_with("kind: TraitObject(") {
                in_an_object = true;
            }
            if in_an_object && names_a_trait {
                in_an_object = false;
                let named = into_crate(place.line, "temper_kernel");
                let is_authorizer = is_kernel && named == Some(AUTHORIZER) && AUTHORIZER_FILES.iter().any(|file| place.span.starts_with(file));
                if named != Some(WATCH) && !is_authorizer {
                    found.push("a trait object: a handle to the outside can be carried in by one");
                }
            }
            names_a_trait = place.line == "Trait,";
            let the_bundle_of = is_kernel && place.owner == BUNDLE_OF && place.span.starts_with(BUNDLE_OF_FILE);
            if can_reach_the_step && place.line.starts_with("kind: FnPtr(") && !the_bundle_of {
                found.push("a function pointer: a handle to the outside can be carried in by one");
            }
            for what in found {
                let finding = format!("{}: {}: {what}", place.span, krate.name);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        if in_an_object {
            return Err(format!("the compiler's dump of {} holds a trait object of no trait this could read", krate.name));
        }
        if is_step {
            step_functions = functions;
        }
    }
    if step_functions == 0 {
        return Err(format!("the compiler's dump of {STEP} holds no function, so this read nothing"));
    }
    for item in &txn_items {
        if !TXN_ITEMS.contains(&item.as_str()) {
            broken.push(format!(
                "Txn::{item}: SPEC's section 0 lists what a transaction does, and this is more, which a host can answer from outside during a move"
            ));
        }
    }
    for item in TXN_ITEMS {
        if !txn_items.contains(item) {
            broken.push(format!("Txn has no {item}, and this rule holds it to SPEC's section 0 by that name"));
        }
    }
    let the_method = WATCH_HEARS.rsplit("::").next().unwrap_or_default();
    if watch_items.iter().any(|item| item != the_method) || !watch_items.contains(the_method) {
        broken.push(format!("{WATCH} holds {watch_items:?}: what hears a move has the one method {the_method}, which returns nothing"));
    }
    Ok(broken)
}

/// What this line of the item dump opens on this trait, if it opens something: `put` out of
/// `DefId(0:7 ~ temper_kernel[a6f6]::Txn::put) => OwnerNodes {`. Each item of a trait opens as its own, a
/// method, a constant or a type alike. An item inside one of them is part of that one.
fn item_of<'a>(line: &'a str, the_trait: &str) -> Option<&'a str> {
    let path = local_path(line.strip_suffix("=> OwnerNodes {")?)?;
    path.strip_prefix(the_trait)?.strip_prefix("::")?.split("::").next()
}

/// Does this line name something at this path in `core`?
fn names_in_core(line: &str, thing: &str) -> bool {
    line.split_once(" ~ core[")
        .and_then(|(_, after)| after.split_once("]"))
        .is_some_and(|(_, path)| path.contains(thing))
}
