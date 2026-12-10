//! `checks/49-one-log-schema` (S-LOG-04): who writes, as the compiler resolves it. A name can't say which
//! `put` a call reaches, so clippy resolves each call in every target of every core and kernel crate, whatever
//! it is imported as, under the settings this writes for itself.
//!
//! - An actor's rows: the only writes to one are the commit line, in the machine's file, and the read models'
//!   one line, in theirs, which stores what `rows_of` gives a commit and so what folding the log gives, and the
//!   commit line is followed by the call of that line, so every commit stores them. The
//!   journal writer writes a row of its own form, so nothing may call it, and nothing may take the runtime's
//!   transaction whole.
//! - The host's one row writer is the seam's `put` and writes what it is given.
//! - Files: only admission's verdict store, its solvers' scratch and its module step's scratch write through the I/O
//!   crate, each in the one file named below. The I/O crate's own writers are the two it has: every way it has of
//!   writing a file sits in one of those two functions, and each has a caller, so one renamed, or a third beside
//!   them, is found.
//!
//! What this can't see: bytes sent out through the egress adapter's client, which is egress traffic to clippy and
//! reaches whatever store a destination names (S-DOOR-01 holds the egress); a read model that is not in rows; a
//! store a future crate writes by a path these settings don't name; what a name in a pinned line is bound to,
//! so a local `commit` or `rows_of` above one passes; what one of the named files writes; and a path nothing
//! may call that was renamed, since a path that resolves to nothing says nothing, which is why what must have
//! a caller is named below.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check could
//! not run, as in `reading.rs`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, closer, finish, scan, workspace};

const REFUSED_CALL: &str = "clippy::disallowed_methods";
const ROW_WRITE: &str = "temper_kernel::Txn::put";
const JOURNAL_WRITER: &str = "temper_kernel::journal::JournalWriter::at";
const RUNTIME_ROW_WRITE: &str = "temperd_execution::actor::Ctx::put";
const RUNTIME_TRANSACTION: &str = "temperd_execution::actor::Ctx::with";
const DURABLE_FILE: &str = "temper_io::write_durably";
const PLAIN_FILE: &str = "temper_io::write_text";
/// How the I/O crate writes a file, each with how many places may: what `write_text`, `write_durably` and `open`
/// (`Lines::open`) are.
const IO_WRITERS: [(&str, usize); 7] = [
    ("std::fs::write", 1),
    ("std::fs::File::create", 1),
    ("std::fs::rename", 1),
    // `Lines::open` alone: serve's span file, which lines are only ever added to the end of and which the node's
    // collector reads from its checkpoint, so spans added while it is down still go out (S-OBSERVE-03). One place,
    // so a second file opened to add to is refused. Rita via hub, 27 Nov 2026 19:34Z (a Forum post): "allow
    // temper-io's Lines::open (append-only, one place) as the I/O crate's third writer".
    ("std::fs::OpenOptions::open", 1),
    ("std::fs::copy", 0),
    ("std::fs::File::create_new", 0),
    ("std::fs::hard_link", 0),
];
/// The functions of the I/O crate's own file that every call in `IO_WRITERS` must sit in.
const IO_WRITER_FUNCTIONS: [&str; 3] = ["write_text", "write_durably", "open"];
/// `Lines::open`'s whole body, token for token: the file made if it is missing and only ever added to the end of. The
/// exemption above is for this form alone, so a truncate, a `set_len`, a `write(true)` or a second statement in it is
/// refused, wherever in the body it stands (rv-54c65da32e).
const LINES_OPEN: &str = r#"{
    let file = fs::OpenOptions::new().create(true).append(true).open(path);
    Ok(Self(file.map_err(failed("opening a file to add lines to"))?.into()))
}"#;
/// The paths that must have a caller, beside the commit line. A path the settings name and nothing resolves to
/// says nothing, so without this a writer renamed and called from anywhere would pass.
const MUST_BE_FOUND: [&str; 3] = [PLAIN_FILE, DURABLE_FILE, RUNTIME_ROW_WRITE];
const COMMIT_FILE: &str = "crates/temper-kernel/src/commit.rs";
/// The one line that appends to an actor's log, wherever in that file it stands: this commit's row at this
/// commit's position. It takes both from the record, so it can write nothing else.
const COMMIT_LINE: &str = "txn.put(&log_key(position), &commit.to_row()?)?;";
const READ_MODELS_FILE: &str = "crates/temper-kernel/src/read_models.rs";
/// The one line that may store a read model's rows, wherever in that file it stands, right inside
/// [`READ_MODELS_KEYS`]: the rows `rows_of` gives this commit, with the checkpoint its commit folded, if it is due
/// one (S-LOG-10), each key from `keys_of` and its row from `row_at`, as `rows_of` builds them, so it can write
/// nothing else. Changed for t-v2-actor-db-cap: the keys come from the position alone, not from a pair with the
/// checkpoint's row, so 45-app-input sees no text in a key (C-03).
const READ_MODELS_LINE: &str = "txn.put(&key, &row_at(at, &key, kept))?;";
/// The line the store line follows: the keys it stores are `keys_of`'s and no others. Added for t-v2-actor-db-cap.
const READ_MODELS_KEYS: &str = "for key in keys_of(at, usize::from(kept.is_some())) {";
/// What comes next after the commit line, so a commit's read-model rows go in its own transaction and no commit
/// goes without them.
const READ_MODELS_CALL: &str = "store_rows_of(position, checkpoint.as_deref(), txn)?;";
const JOURNAL_FILE: &str = "crates/temper-kernel/src/journal.rs";
const JOURNAL_LINE: &str = "self.txn.put(self.row, &view.encoded())";
const HOST_FILE: &str = "crates/temper-host/src/lib.rs";
const HOST_LINE: &str = "self.ctx.put(key, value).map_err(MachineError)";
const IO_FILE: &str = "crates/temper-io/src/lib.rs";
/// The files that may write a file through the I/O crate.
const FILE_WRITERS: [&str; 3] = [
    "crates/temper-admission/src/store.rs",
    "crates/temper-admission/src/solvers.rs",
    // The module step's scratch, as the solvers' is theirs: under the module's build directory in admission's store,
    // the proof file Verus reads, the module source rustc builds and the `.wit` interface the component linker takes,
    // three files for tools that each take only a path (Sesh, decision 164 (y): "Allow the four lines (Recommended)").
    "crates/temper-admission/src/modules.rs",
];
/// Which files may write a file through the I/O crate, and whether each may: admission's module step may, and another
/// file of admission, one under a directory of the step's name, and one of its name in another crate still may not.
const FILE_WRITERS_CASES: [(&str, bool); 4] = [
    ("crates/temper-admission/src/modules.rs", true),
    ("crates/temper-admission/src/gate.rs", false),
    ("crates/temper-admission/src/modules/work.rs", false),
    ("crates/temper-check/src/modules.rs", false),
];

fn main() -> ExitCode {
    finish("one-log-schema", check())
}

/// A call clippy refused.
struct Found {
    path: String,
    file: String,
    line: usize,
}

fn check() -> Result<Vec<String>> {
    for (file, may) in FILE_WRITERS_CASES {
        if may_write_a_file(file) != may {
            return Err(format!("{file} may write a file through the I/O crate: {}, and it may: {may}", !may));
        }
    }
    let built = env::args().nth(1).ok_or("usage: structure <directory to build in>")?;
    let workspace = workspace()?;
    let kernel = workspace.crates.iter().filter(|member| member.is_kernel());
    let crates: Vec<String> = kernel.map(|member| member.name.clone()).collect();
    let found = refused_calls(&workspace.root, &crates, Path::new(&built))?;

    let mut broken = Vec::new();
    let mut commit_lines = 0;
    let mut read_models_lines = 0;
    let mut io_writes: BTreeMap<&str, usize> = IO_WRITERS.iter().map(|(path, _)| (*path, 0)).collect();
    for call in &found {
        let text = fs::read_to_string(workspace.root.join(&call.file)).map_err(|e| format!("{}: {e}", call.file))?;
        let line = text.lines().nth(call.line.saturating_sub(1)).unwrap_or_default().trim();
        let at = format!("{}:{}: `{line}` calls {}", call.file, call.line, call.path);
        let in_file = |file: &str| call.file == file;
        match call.path.as_str() {
            ROW_WRITE if in_file(COMMIT_FILE) && line == COMMIT_LINE => commit_lines += 1,
            ROW_WRITE if in_file(READ_MODELS_FILE) && line == READ_MODELS_LINE => read_models_lines += 1,
            ROW_WRITE if in_file(JOURNAL_FILE) && line == JOURNAL_LINE => {}
            ROW_WRITE => broken.push(format!(
                "{at}: an actor's rows hold its log and its read models, so this is a second journal: put the fact \
                 in the commit, and derive any row of it in `rows_of` in {READ_MODELS_FILE}, which stores it by \
                 `{READ_MODELS_LINE}` and no other line"
            )),
            RUNTIME_ROW_WRITE if in_file(HOST_FILE) && line == HOST_LINE => {}
            JOURNAL_WRITER | RUNTIME_ROW_WRITE | RUNTIME_TRANSACTION => broken.push(format!(
                "{at}: this writes an actor's rows in a form of its own, beside the commit"
            )),
            DURABLE_FILE | PLAIN_FILE => {
                if !may_write_a_file(&call.file) {
                    broken.push(format!(
                        "{at}: a file is a store outside the logs, and the entry lists the only ones"
                    ));
                }
            }
            path => match io_writes.get_mut(path) {
                Some(count) if in_file(IO_FILE) => {
                    *count += 1;
                    if !in_an_io_writer(&text, call.line) {
                        broken.push(format!(
                            "{at}: this is outside {IO_WRITER_FUNCTIONS:?}, the I/O crate's only writers: another \
                             way to write a file is another store"
                        ));
                    }
                }
                _ => broken.push(format!("{at}: only the I/O crate writes a file")),
            },
        }
    }
    if commit_lines != 1 {
        broken.push(format!(
            "{COMMIT_FILE} has `{COMMIT_LINE}` {commit_lines} times, and one line says what appends to a log"
        ));
    }
    if read_models_lines != 1 {
        broken.push(format!(
            "{READ_MODELS_FILE} has `{READ_MODELS_LINE}` {read_models_lines} times, and one line says what stores a \
             commit's read-model rows"
        ));
    }
    // Added for t-v2-actor-db-cap: the store line takes its keys from `keys_of` alone, so it writes only `rows_of`'s.
    let models_text =
        fs::read_to_string(workspace.root.join(READ_MODELS_FILE)).map_err(|e| format!("{READ_MODELS_FILE}: {e}"))?;
    let mut models_file = models_text.lines().map(str::trim);
    if !models_file.any(|line| line == READ_MODELS_KEYS) || models_file.next() != Some(READ_MODELS_LINE) {
        broken.push(format!(
            "{READ_MODELS_FILE}: `{READ_MODELS_LINE}` does not follow `{READ_MODELS_KEYS}`, so it can store a key \
             `rows_of` does not give"
        ));
    }
    let commit_text = fs::read_to_string(workspace.root.join(COMMIT_FILE)).map_err(|e| format!("{COMMIT_FILE}: {e}"))?;
    let mut commit_file = commit_text.lines().map(str::trim);
    if !commit_file.any(|line| line == COMMIT_LINE) || commit_file.next() != Some(READ_MODELS_CALL) {
        broken.push(format!(
            "{COMMIT_FILE}: `{READ_MODELS_CALL}` does not follow `{COMMIT_LINE}`, so a commit can leave its read-model \
             rows unstored"
        ));
    }
    for path in MUST_BE_FOUND {
        if !found.iter().any(|call| call.path == path) {
            broken.push(format!(
                "nothing calls {path}, so this check no longer sees that writer: under another name, it could be \
                 called from anywhere"
            ));
        }
    }
    for (path, most) in IO_WRITERS {
        let count = io_writes.get(path).copied().unwrap_or_default();
        if count != most {
            broken.push(format!(
                "{IO_FILE}: {path} in {count} places, and the I/O crate's writers take {most}: another way to \
                 write a file is another store"
            ));
        }
    }
    let io_text = fs::read_to_string(workspace.root.join(IO_FILE)).map_err(|e| format!("{IO_FILE}: {e}"))?;
    let tokens = scan(&io_text).tokens;
    let pinned = scan(&format!("fn open() {LINES_OPEN}")).tokens;
    let body = |tokens: &[String]| body_of(tokens, "open").map(|range| tokens[range].to_vec());
    if body(&tokens).is_none() || body(&tokens) != body(&pinned) {
        broken.push(format!(
            "{IO_FILE}: `Lines::open` is not `{LINES_OPEN}`: the I/O crate may open one file to add to, made if it \
             is missing and never cut, and any other form could truncate the span file the collector reads"
        ));
    }
    Ok(broken)
}

/// Whether this file is one `FILE_WRITERS` names.
fn may_write_a_file(file: &str) -> bool {
    FILE_WRITERS.contains(&file)
}

/// Whether this line of the I/O crate's file sits in the body of one of its writers. Clippy says which line a
/// call is on, and the tool's scanner, which no comment or string can fool, says what encloses that line.
fn in_an_io_writer(text: &str, line: usize) -> bool {
    let above: Vec<&str> = text.lines().take(line.saturating_sub(1)).collect();
    let at = scan(&above.join("\n")).tokens.len();
    let tokens = scan(text).tokens;
    let mut bodies = IO_WRITER_FUNCTIONS.iter().filter_map(|function| body_of(&tokens, function));
    bodies.any(|body| body.contains(&at))
}

/// Which tokens are the body of the function of this name.
fn body_of(tokens: &[String], function: &str) -> Option<Range<usize>> {
    let named = tokens.windows(2).position(|pair| pair[0] == "fn" && pair[1] == function)?;
    let open = named + tokens[named..].iter().position(|token| token == "{")?;
    Some(open..closer(tokens, open)?)
}

/// Every call of the paths above in these crates. A forced level stays whatever a crate says, and every other
/// lint is capped below an error, since what they find is `checks/20-lint`'s. A crate that does not build is
/// no finding.
fn refused_calls(root: &Path, crates: &[String], built: &Path) -> Result<Vec<Found>> {
    let mut paths = vec![
        ROW_WRITE,
        JOURNAL_WRITER,
        RUNTIME_ROW_WRITE,
        RUNTIME_TRANSACTION,
        DURABLE_FILE,
        PLAIN_FILE,
    ];
    paths.extend(IO_WRITERS.iter().map(|(path, _)| *path));
    let entries: Vec<String> = paths
        .iter()
        .map(|path| format!("    {{ path = \"{path}\", allow-invalid = true }},\n"))
        .collect();
    let settings = format!("disallowed-methods = [\n{}]\n", entries.concat());
    fs::write(built.join("clippy.toml"), settings).map_err(|e| format!("the settings: {e}"))?;
    let mut lint = Command::new("cargo");
    lint.args([
        "clippy",
        "--quiet",
        "--locked",
        "--all-targets",
        "--message-format=json",
        "--no-deps",
    ]);
    for name in crates {
        lint.args(["-p", name]);
    }
    let out = lint
        .args([
            "--",
            "--cap-lints=warn",
            "-Aclippy::all",
            &format!("--force-warn={REFUSED_CALL}"),
        ])
        .env("CLIPPY_CONF_DIR", built)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo clippy: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "clippy did not read {crates:?}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut found: BTreeMap<(String, usize, String), Found> = BTreeMap::new();
    for line in stdout.lines().filter_map(|line| Json::parse(line).ok()) {
        let message = line.get("message");
        if message.get("code").get("code").str() != Some(REFUSED_CALL) {
            continue;
        }
        let said = message.get("message").str().unwrap_or_default();
        let path = said.split('`').nth(1).ok_or_else(|| format!("clippy said no path: {said}"))?;
        let rendered = message.get("rendered").str().unwrap_or_default();
        let place = rendered.lines().find_map(|l| l.trim_start().strip_prefix("--> "));
        let place = place.ok_or_else(|| format!("clippy said no place: {rendered}"))?;
        let mut parts = place.rsplitn(3, ':');
        let (_, line, file) = (parts.next(), parts.next(), parts.next());
        let line: usize = line.and_then(|line| line.parse().ok()).ok_or_else(|| format!("no line in {place}"))?;
        let file = file.ok_or_else(|| format!("no file in {place}"))?.to_string();
        // A library and a program built from one file report each call once each.
        found.insert(
            (file.clone(), line, path.to_string()),
            Found {
                path: path.to_string(),
                file,
                line,
            },
        );
    }
    Ok(found.into_values().collect())
}
