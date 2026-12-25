pub mod listen;
pub mod log;
pub mod net;
pub mod shared;
pub mod spool;
pub mod telemetry;

use std::collections::hash_map::RandomState;
use std::env;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use temper_ir::hash::sha256;
use temper_ir::limits::{Milliseconds, PROGRAM_EXIT_LOOKED_AT_EVERY};

pub use std::process::ExitCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoFailure {
    pub doing: &'static str,
    pub kind: ErrorKind,
}

impl IoFailure {
    pub fn is_not_found(&self) -> bool {
        self.kind == ErrorKind::NotFound
    }
}

pub(crate) fn failed(doing: &'static str) -> impl Fn(io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
}

/// How many CPUs this host gives the program, at least one.
#[must_use]
pub fn cpus_here() -> u64 {
    u64::try_from(thread::available_parallelism().map_or(1, NonZero::get)).unwrap_or(u64::MAX)
}

pub fn at_once<T: Sync, A: Send>(items: &[T], work: impl Fn(&T) -> A + Sync) -> Vec<A> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(items.len());
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    // Each worker's spans are children of the span open where the work was handed out.
    let carried = telemetry::carried();
    let mut answers: Vec<(usize, A)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    telemetry::within(carried, || {
                        let mut answers = Vec::new();
                        loop {
                            let at = next.fetch_add(1, Ordering::Relaxed);
                            let Some(item) = items.get(at) else {
                                return answers;
                            };
                            answers.push((at, work(item)));
                        }
                    })
                })
            })
            .collect();
        let mut all = Vec::new();
        for worker in workers {
            if let Ok(part) = worker.join() {
                all.extend(part);
            }
        }
        all
    });
    answers.sort_unstable_by_key(|(at, _)| *at);
    let mut answered = answers.into_iter().peekable();
    items
        .iter()
        .enumerate()
        .map(|(at, item)| match answered.next_if(|(had, _)| *had == at) {
            Some((_, answer)) => answer,
            None => work(item),
        })
        .collect()
}

pub fn arguments() -> Vec<String> {
    env::args().skip(1).collect()
}

pub fn read_text(path: &str) -> Result<String, IoFailure> {
    fs::read_to_string(path).map_err(failed("reading a file"))
}

pub fn write_text(path: &str, text: &str) -> Result<(), IoFailure> {
    fs::write(path, text).map_err(failed("writing a file"))
}

pub fn read_bytes(path: &str) -> Result<Vec<u8>, IoFailure> {
    fs::read(path).map_err(failed("reading a file"))
}

pub fn make_directories(path: &str) -> Result<(), IoFailure> {
    fs::create_dir_all(path).map_err(failed("making a directory"))
}

/// A file that lines are only ever added to the end of, made if it is not there, by any number of threads at once.
#[derive(Clone)]
pub struct Lines(std::sync::Arc<File>);

impl Lines {
    pub fn open(path: &str) -> Result<Self, IoFailure> {
        let file = fs::OpenOptions::new().create(true).append(true).open(path);
        Ok(Self(file.map_err(failed("opening a file to add lines to"))?.into()))
    }

    /// Adds this line in one write, so two threads' lines never interleave, and drops it if the file can't take it.
    pub fn add(&self, line: &[u8]) {
        drop((&*self.0).write_all(&[line, b"\n"].concat()));
    }
}

/// An advisory OS lock on a single file in a directory, held until dropped, with no way to write bytes through it.
pub struct ProcessLock {
    _file: File,
}

impl ProcessLock {
    /// Takes an exclusive non-blocking lock on `directory/name`, creating `directory` and the lock file if missing.
    /// Returns `Ok(None)` if another process already holds the lock.
    pub fn lock_one_process(directory: &str, name: &str) -> Result<Option<Self>, IoFailure> {
        fs::create_dir_all(directory).map_err(failed("making the node's data directory"))?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(Path::new(directory).join(name))
            .map_err(failed("opening the node's lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(failure)) => Err(failed("locking the node")(failure)),
        }
    }
}

/// A suffix distinct across threads, processes and hosts sharing a store: process id and 128 bits from the OS entropy
/// `RandomState` seeds each thread with (incremented per call, no process-wide static or wall clock).
pub(crate) fn unique_suffix() -> String {
    let first = RandomState::new().build_hasher().finish();
    let second = RandomState::new().build_hasher().finish();
    format!("{}-{first:016x}{second:016x}", std::process::id())
}

/// A directory created exclusively for one run under a parent directory and removed when dropped.
#[derive(Debug)]
pub struct ScratchDir {
    path: String,
}

impl ScratchDir {
    /// Creates a fresh unique directory `{parent}/{prefix}-<unique>`, retrying if a name collides.
    pub fn in_directory(parent: &str, prefix: &str) -> Result<Self, IoFailure> {
        let doing = "making a scratch directory";
        make_directories(parent)?;
        for _ in 0..64 {
            let path = Path::new(parent).join(format!("{prefix}-{}", unique_suffix()));
            let path = path.to_string_lossy().into_owned();
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(failed(doing)(error)),
            }
        }
        Err(IoFailure {
            doing,
            kind: ErrorKind::AlreadyExists,
        })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// Creates a fresh unique directory under the system temp directory, canonicalized and removed when dropped.
    pub fn in_temp(prefix: &str) -> Result<Self, IoFailure> {
        let base = env::temp_dir();
        let base = fs::canonicalize(&base).unwrap_or(base);
        let mut dir = Self::in_directory(&base.to_string_lossy(), prefix)?;
        let canonical = fs::canonicalize(&dir.path).map_err(failed("canonicalizing a scratch directory"))?;
        dir.path = canonical.to_string_lossy().into_owned();
        Ok(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.path));
    }
}

pub fn write_durably(path: &str, text: impl AsRef<[u8]>) -> Result<(), IoFailure> {
    let doing = "writing a file durably";
    // Each writer opens its own exclusive partial file (`create_new`, unique across hosts and PID namespaces sharing a
    // store), so concurrent writers never truncate each other, and removes it if any step fails before rename.
    let mut opened = None;
    for _ in 0..64 {
        let beside = format!("{path}.partial-{}", unique_suffix());
        match File::create_new(&beside) {
            Ok(file) => {
                opened = Some((beside, file));
                break;
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(failed(doing)(error)),
        }
    }
    let Some((beside, mut file)) = opened else {
        return Err(IoFailure {
            doing,
            kind: ErrorKind::AlreadyExists,
        });
    };
    let written = (|| -> io::Result<()> {
        file.write_all(text.as_ref())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&beside, path)
    })();
    if let Err(error) = written {
        drop(fs::remove_file(&beside));
        return Err(failed(doing)(error));
    }
    let directory = Path::new(path).parent().unwrap_or(Path::new("."));
    File::open(directory)
        .and_then(|directory| directory.sync_all())
        .map_err(failed(doing))
}

/// The first file of this name on the search path, and the directory it is in. A link there is followed to the file it
/// names, so what sits beside a tool is what sits beside that build of it (decision 164 (y)).
pub fn find_on_path(program: &str) -> Option<(String, String)> {
    let path = env::var_os("PATH")?;
    let found = env::split_paths(&path).map(|directory| directory.join(program));
    let first = found.into_iter().find(|file| file.is_file())?;
    let file = fs::canonicalize(first).ok()?;
    let directory = file.parent()?;
    Some((
        directory.to_string_lossy().into_owned(),
        file.to_string_lossy().into_owned(),
    ))
}

/// The simulation program's name, as a release lays it beside the serving program (S-READ-10, C-15).
pub const SIMULATION_PROGRAM: &str = "temper-sim-app";
/// The release's list of its files' SHA-256s, beside its programs, as `sha256sum` writes and checks it.
pub const RELEASE_SUMS: &str = "SHA256SUMS";

/// The one program a serving node runs (C-15): the simulation program at its path beside the program that runs it, as
/// a release lays its programs side by side, and never one the search path or a caller names. When the release's
/// SHA256SUMS beside it names the program, it runs only while its file is at that SHA-256, read before each run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulationProgram {
    path: PathBuf,
    sums: PathBuf,
}

impl SimulationProgram {
    /// The simulation program beside this one, if a file is there.
    #[must_use]
    pub fn beside_this_one() -> Option<Self> {
        let directory = env::current_exe().ok()?.parent()?.to_path_buf();
        let path = directory.join(SIMULATION_PROGRAM);
        path.is_file().then(|| Self {
            path,
            sums: directory.join(RELEASE_SUMS),
        })
    }

    /// What the program wrote on its standard output given this request on its standard input, run as
    /// `temper-sim-app simulate`; none if its file is not at the SHA-256 the release names, or it did not exit 0
    /// within this time, when it is killed.
    #[must_use]
    pub fn run(&self, request: Vec<u8>, within: Duration) -> Option<Vec<u8>> {
        if !self.at_the_release_sum() {
            return None;
        }
        run_bytes_within(&self.path, request, within)
    }

    /// Whether the program's file is at the SHA-256 the release's SHA256SUMS names for it: so with no such list, or
    /// one that names it not, and never when the list or the file can't be read.
    fn at_the_release_sum(&self) -> bool {
        let listed = match fs::read_to_string(&self.sums) {
            Ok(listed) => listed,
            Err(error) => return error.kind() == ErrorKind::NotFound,
        };
        let named = listed.lines().find_map(|line| {
            let (sum, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim_start().trim_start_matches('*');
            (name == SIMULATION_PROGRAM).then_some(sum)
        });
        named.is_none_or(|sum| fs::read(&self.path).is_ok_and(|bytes| sha256(&bytes).hex().eq_ignore_ascii_case(sum)))
    }
}

pub fn files_in(directory: &str) -> Result<Vec<String>, IoFailure> {
    let doing = "listing a directory";
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed(doing))? {
        let path = entry.map_err(failed(doing))?.path();
        if path.is_file() {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    paths.sort();
    Ok(paths)
}

/// The directories in a directory, by path, in order: how a store of verdicts is walked (temper-stores).
pub fn directories_in(directory: &str) -> Result<Vec<String>, IoFailure> {
    let doing = "listing a directory";
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed(doing))? {
        let path = entry.map_err(failed(doing))?.path();
        if path.is_dir() {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn say(line: &str) {
    let mut out = io::stdout().lock();
    let written = out.write_all(line.as_bytes()).and_then(|()| out.write_all(b"\n"));
    drop(written);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
}

pub const VERUS_DRIVER: &str = "rust_verify";

pub fn run_with_input(program: &str, args: &[String], input: &str) -> Result<Finished, IoFailure> {
    run_under(program, args, input, &[])
}

pub fn run_verus_driver(
    driver: &str,
    args: &[String],
    (toolchain_libraries, solver): (&str, &str),
) -> Result<Finished, IoFailure> {
    if Path::new(driver).file_name().and_then(|name| name.to_str()) != Some(VERUS_DRIVER) {
        return Err(IoFailure {
            doing: "running Verus's driver, which this is not",
            kind: ErrorKind::PermissionDenied,
        });
    }
    run_under(
        driver,
        args,
        "",
        &[("LD_LIBRARY_PATH", toolchain_libraries), ("VERUS_Z3_PATH", solver)],
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedBytes {
    pub code: Option<i32>,
    pub output: Vec<u8>,
    pub errors: String,
}

pub fn run_for_bytes(program: &str, args: &[String]) -> Result<FinishedBytes, IoFailure> {
    let (code, output, errors) = ran_under(program, args, "", &[])?;
    Ok(FinishedBytes {
        code,
        output,
        errors: String::from_utf8_lossy(&errors).into_owned(),
    })
}

/// Canonicalizes an existing path on disk. Used only by `proof-gate`.
pub fn canonical_path(path: &str) -> Result<String, IoFailure> {
    let canonical = fs::canonicalize(path).map_err(failed("canonicalizing a path"))?;
    Ok(canonical.to_string_lossy().into_owned())
}

/// Reports whether `path` is an existing directory.
pub fn is_directory(path: &str) -> bool {
    Path::new(path).is_dir()
}

/// Reports whether `path` is an existing regular file.
pub fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

/// Runs `program` with `args` and extra environment variables `settings`, inheriting the rest of the environment.
/// Used only by `proof-gate`.
pub fn run_with_env(program: &str, args: &[String], settings: &[(&str, &str)]) -> Result<Finished, IoFailure> {
    let output = Command::new(program)
        .args(args)
        .envs(settings.iter().copied())
        .output()
        .map_err(failed("running a program"))?;
    Ok(Finished {
        code: output.status.code(),
        output: String::from_utf8_lossy(&output.stdout).into_owned(),
        errors: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Runs `program` inside an OS sandbox (`sandbox-exec` on macOS, `bwrap` on Linux) with read-only access to
/// `toolchain` and system libraries, read-write (when `writable`) or read-only access to `work_dir`, only
/// `allowed_execs` executable on macOS, no network access, and only `settings` in its environment.
/// Fails closed if no supported sandbox is available. Used only by `proof-gate`.
pub fn run_sandboxed_in(
    toolchain: &str,
    work_dir: &str,
    writable: bool,
    allowed_execs: &[&str],
    program: &str,
    args: &[&str],
    settings: &[(&str, &str)],
) -> Result<Finished, String> {
    let macos_sandbox = Path::new("/usr/bin/sandbox-exec");
    if macos_sandbox.exists() {
        if [toolchain, work_dir]
            .iter()
            .chain(allowed_execs.iter())
            .any(|path| path.contains(['"', '\\']))
        {
            return Err(String::from("a path the sandbox profile can't hold"));
        }
        let mut exec_rules = String::new();
        for exec in allowed_execs {
            exec_rules.push_str(&format!(" (literal \"{exec}\")"));
        }
        let write_dir = if writable {
            format!("(allow file-write* (subpath \"{work_dir}\"))\n")
        } else {
            String::new()
        };
        let profile = format!(
            "(version 1)\n(deny default)\n\
             (allow process-exec{exec_rules})\n\
             (allow process-fork)\n\
             (allow file-read* (subpath \"{toolchain}\") (subpath \"{work_dir}\") (subpath \"/usr/lib\") \
             (subpath \"/System\") (literal \"/\") (literal \"/dev/null\") (literal \"/dev/urandom\") \
             (literal \"/dev/random\"))\n\
             (allow file-read-metadata)\n\
             {write_dir}\
             (allow file-write-data (literal \"/dev/null\"))\n\
             (allow sysctl-read)\n"
        );
        let output = Command::new(macos_sandbox)
            .arg("-p")
            .arg(&profile)
            .arg(program)
            .args(args)
            .env_clear()
            .envs(settings.iter().copied())
            .current_dir(work_dir)
            .output()
            .map_err(|failure| format!("could not run {program} in the sandbox: {failure}"))?;
        return Ok(Finished {
            code: output.status.code(),
            output: String::from_utf8_lossy(&output.stdout).into_owned(),
            errors: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    let bwrap = ["/usr/bin/bwrap", "/bin/bwrap", "/usr/local/bin/bwrap"]
        .into_iter()
        .map(String::from)
        .find(|candidate| Path::new(candidate).is_file())
        .or_else(|| find_on_path("bwrap").map(|(_, path)| path));
    let Some(bwrap) = bwrap else {
        return Err(String::from(
            "no sandbox here: requires macOS sandbox-exec or Linux bwrap (bubblewrap)",
        ));
    };
    let mut cmd = Command::new(&bwrap);
    cmd.args([
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--ro-bind-try",
        "/usr/lib",
        "/usr/lib",
        "--ro-bind-try",
        "/usr/lib64",
        "/usr/lib64",
        "--ro-bind-try",
        "/lib",
        "/lib",
        "--ro-bind-try",
        "/lib64",
        "/lib64",
        "--ro-bind-try",
        "/etc/ld.so.cache",
        "/etc/ld.so.cache",
        "--ro-bind-try",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf",
        "--ro-bind-try",
        "/etc/ld.so.conf.d",
        "/etc/ld.so.conf.d",
        "--ro-bind",
        toolchain,
        toolchain,
    ]);
    if writable {
        cmd.args(["--bind", work_dir, work_dir]);
    } else {
        cmd.args(["--ro-bind", work_dir, work_dir]);
    }
    cmd.args(["--remount-ro", "/", "--chdir", work_dir]);
    for (key, value) in settings {
        cmd.args(["--setenv", key, value]);
    }
    cmd.arg("--").arg(program).args(args).env_clear();
    let output = cmd
        .output()
        .map_err(|failure| format!("could not run {program} in bwrap: {failure}"))?;
    Ok(Finished {
        code: output.status.code(),
        output: String::from_utf8_lossy(&output.stdout).into_owned(),
        errors: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// What the simulation program wrote on its standard output given these bytes on its standard input, or none if it did
/// not exit 0 within this time, when it is killed ([`SimulationProgram::run`]).
fn run_bytes_within(program: &Path, input: Vec<u8>, within: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .arg("simulate")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdin = child.stdin.take();
    let feeder = thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            drop(stdin.write_all(&input));
        }
    });
    let answer_pipe = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        if let Some(mut answer_pipe) = answer_pipe {
            drop(io::Read::read_to_end(&mut answer_pipe, &mut output));
        }
        output
    });
    let deadline = Instant::now().checked_add(within)?;
    let Milliseconds(every) = PROGRAM_EXIT_LOOKED_AT_EVERY.value();
    let exited = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(every)),
            Ok(None) | Err(_) => break None,
        }
    };
    if exited.is_none() {
        drop(child.kill());
        drop(child.wait());
    }
    drop(feeder.join());
    let output = reader.join().ok()?;
    exited.filter(std::process::ExitStatus::success).map(|_| output)
}

fn run_under(program: &str, args: &[String], input: &str, settings: &[(&str, &str)]) -> Result<Finished, IoFailure> {
    let (code, output, errors) = ran_under(program, args, input, settings)?;
    Ok(Finished {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    })
}

type Ran = (Option<i32>, Vec<u8>, Vec<u8>);

fn ran_under(program: &str, args: &[String], input: &str, settings: &[(&str, &str)]) -> Result<Ran, IoFailure> {
    let doing = "running a program";
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .envs(settings.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed(doing))?;
    let stdin = child.stdin.take();
    let input = input.to_string();
    let feeder = thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            drop(stdin.write_all(input.as_bytes()));
        }
    });
    let finished = child.wait_with_output().map_err(failed(doing))?;
    drop(feeder.join());
    Ok((finished.status.code(), finished.stdout, finished.stderr))
}
