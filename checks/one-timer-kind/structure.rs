//! `checks/49-one-timer-kind` (S-WORK-01): who touches a timer, as the compiler resolves it. A name can't say which
//! `set_timer` a call reaches, so clippy resolves each call in every target of the crates a timer could live in,
//! whatever it is imported as, under the settings this writes for itself.
//!
//! - The seam's set and cancel: only the lines of the machine's file that follow a commit's own follow-ons, and
//!   the one that puts a row back at the due time its log holds.
//! - The runtime's set and cancel: only the host's one mapping of the seam.
//! - No timer in memory: nothing in these crates sleeps, starts a thread or spawns a task, so nothing can wait for
//!   a time and then dispatch. The machine holds only the fields named here, and the host keeps nothing but the
//!   machine, which its one line here says.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check could not
//! run, as in `reading.rs`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, finish, workspace};

const REFUSED_CALL: &str = "clippy::disallowed_methods";
const SEAM_SET: &str = "temper_kernel::Txn::set_timer";
const SEAM_CANCEL: &str = "temper_kernel::Txn::cancel_timer";
const RUNTIME_SET: &str = "temperd_execution::actor::Ctx::set_timer";
const RUNTIME_CANCEL: &str = "temperd_execution::actor::Ctx::cancel_timer";
/// What keeps a timer in memory: a wait for its time, or a task or thread to do the waiting.
const WAITS: [&str; 6] = [
    "std::thread::sleep",
    "std::thread::spawn",
    "std::thread::Builder::spawn",
    "tokio::time::sleep",
    "tokio::time::sleep_until",
    "tokio::task::spawn",
];
const MACHINE_FILE: &str = "crates/temper-kernel/src/commit.rs";
const HOST_FILE: &str = "crates/temper-host/src/lib.rs";
/// The lines that may set or cancel a seam timer, wherever in that file they stand: the two that write a commit's
/// own timer rows once it is appended, the one that puts a row back at the due time its log holds, and the actor's one
/// wake-up behind pending work (decision 99) with its taking off once none waits (DST findings 187), the wake-up that
/// asks a claim's holder again (decision 101), and the look again at a due timer of an app held (S-EVOLVE-15, task
/// t-v2-unserved-app-holds-timers).
const MACHINE_LINES: [&str; 7] = [
    "txn.set_timer(timer.as_str(), *deadline_ms, &fires, fire_retries())?;",
    "txn.cancel_timer(timer.as_str())?;",
    "return txn.set_timer(&timer.name, deadline_ms, &timer.payload, fire_retries());",
    "Some(deadline_ms) => txn.set_timer(WAKE_TIMER, deadline_ms, &[], fire_retries()),",
    "None => txn.cancel_timer(WAKE_TIMER),",
    "txn.set_timer(&format!(\"claim-{at}\"), deadline_ms, fires, fire_retries())?;",
    "txn.set_timer(&timer.name, deadline_ms, &timer.payload, fire_retries())?;",
];
const HOST_LINES: [&str; 2] = [
    ".set_timer(name, deadline_ms, payload, retries)",
    "self.ctx.cancel_timer(name).map_err(MachineError)",
];
/// How the machine's file starts the machine, and all the machine holds between runs, field by field as that file
/// declares them. Sesh allowed the five after the first two (decision 99, "1 3 4 5 6 - yes"), and Rita the six after those
/// (decision 229, item 9): the index actor's fold of its log, a record actor's fold of its log as of its end, the moves
/// and misses its run told until the host takes them, the limits its node runs under, and whether its app is held. None
/// of them keeps a timer: a fold holds what the log says was armed, a due timer stays a row the seam set, and nothing
/// here waits for one. A further field, or another type for one, fails. A field's type is the kernel's to keep, so what
/// one holds inside is read here only as far as its file says it.
const MACHINE_STRUCT: &str = "pub struct MoveMachine {";
const MACHINE_FIELDS: [&str; 13] = [
    "table: LoadedBundle,",
    "serving: Serving,",
    "authorizer: Option<UnderPolicy>,",
    "watch: Option<Box<dyn MoveWatch>>,",
    "bundle_of: Option<BundleOf>,",
    "read_at_start: Result<ReadAnswer, StartFailure>,",
    "own_name: Option<String>,",
    "index_view: Option<index::IndexView>,",
    "held_fold: FoldSlot,",
    "told: Vec<MoveTold>,",
    "pub(crate) caps: Caps,",
    "missed: Vec<Missed>,",
    "pub(crate) held: bool,",
];
/// All the host keeps of an actor between runs: the machine.
const HOSTED_LINE: &str = "pub struct Hosted<M: temper_kernel::MakesMachine>(M::Machine);";
/// Where a timer could live: what decides, and what runs it.
const CRATES: [&str; 3] = ["temper-step", "temper-kernel", "temper-host"];

fn main() -> ExitCode {
    finish("one-timer-kind", check())
}

/// A call clippy refused.
struct Found {
    path: String,
    file: String,
    line: usize,
}

fn check() -> Result<Vec<String>> {
    let built = env::args().nth(1).ok_or("usage: structure <directory to build in>")?;
    let workspace = workspace()?;
    let found = refused_calls(&workspace.root, Path::new(&built))?;

    let mut broken = Vec::new();
    let mut heard: BTreeMap<&str, usize> = BTreeMap::new();
    for call in &found {
        let text = fs::read_to_string(workspace.root.join(&call.file)).map_err(|e| format!("{}: {e}", call.file))?;
        let line = text.lines().nth(call.line.saturating_sub(1)).unwrap_or_default().trim();
        let at = format!("{}:{}: `{line}` calls {}", call.file, call.line, call.path);
        let allowed = match call.path.as_str() {
            SEAM_SET | SEAM_CANCEL => {
                (call.file == MACHINE_FILE).then(|| MACHINE_LINES.iter().find(|one| **one == line)).flatten()
            }
            RUNTIME_SET | RUNTIME_CANCEL => {
                (call.file == HOST_FILE).then(|| HOST_LINES.iter().find(|one| **one == line)).flatten()
            }
            _ => None,
        };
        if let Some(line) = allowed {
            *heard.entry(line).or_default() += 1;
        } else if WAITS.contains(&call.path.as_str()) {
            broken.push(format!(
                "{at}: a timer lives in its commit and the seam, so nothing here may wait for a time"
            ));
        } else {
            broken.push(format!(
                "{at}: only a move's commit arms, cancels or replaces a timer, so put it in the commit's follow-ons"
            ));
        }
    }
    let machine = fs::read_to_string(workspace.root.join(MACHINE_FILE)).map_err(|e| format!("{MACHINE_FILE}: {e}"))?;
    let fields = machine_fields(&machine);
    if fields != MACHINE_FIELDS {
        broken.push(format!(
            "{MACHINE_FILE}'s `{MACHINE_STRUCT}` holds {fields:?}, not the {} fields named here: a timer lives in no \
             machine, so a field more, or another type for one, is a decision",
            MACHINE_FIELDS.len()
        ));
    }
    let host = fs::read_to_string(workspace.root.join(HOST_FILE)).map_err(|e| format!("{HOST_FILE}: {e}"))?;
    if !host.lines().any(|line| line.trim() == HOSTED_LINE) {
        broken.push(format!(
            "{HOST_FILE} has no `{HOSTED_LINE}`, so the host may keep something of a timer in memory"
        ));
    }
    for line in MACHINE_LINES.iter().chain(&HOST_LINES) {
        if !heard.contains_key(line) {
            broken.push(format!(
                "no call reads `{line}`, so nothing here says how a commit reaches the seam's timers"
            ));
        }
    }
    Ok(broken)
}

/// The fields the machine's file declares, each line as it reads, its comments left out: none if it starts no machine.
fn machine_fields(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    let body = lines.skip_while(|line| *line != MACHINE_STRUCT).skip(1).take_while(|line| *line != "}");
    body.filter(|line| !line.is_empty() && !line.starts_with("//")).collect()
}

/// Every call of the paths above in these crates. A forced level stays whatever a crate says, and every other
/// lint is capped below an error, since what they find is `checks/20-lint`'s. A crate that does not build is
/// no finding.
fn refused_calls(root: &Path, built: &Path) -> Result<Vec<Found>> {
    let paths = [SEAM_SET, SEAM_CANCEL, RUNTIME_SET, RUNTIME_CANCEL].into_iter().chain(WAITS);
    let entries: Vec<String> = paths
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
    for name in CRATES {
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
        .env("CARGO_TARGET_DIR", built.join("clippy"))
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo clippy: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "clippy did not read {CRATES:?}: {}",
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
