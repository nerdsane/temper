//! The only crate that touches the operating system. It moves bytes and decides nothing.

pub mod listen;
pub mod log;
pub mod net;
pub mod shared;

use std::env;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::num::NonZero;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// What a program's `main` returns, so a program with no other business with the OS names nothing of it.
pub use std::process::ExitCode;

/// What could not be done, and what the system said of it. It holds no text from what was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoFailure {
    pub doing: &'static str,
    pub kind: ErrorKind,
}

impl IoFailure {
    /// Whether what it was asked for is not there, which for some readers is an answer and no failure.
    pub fn is_not_found(&self) -> bool {
        self.kind == ErrorKind::NotFound
    }
}

/// What could not be done, as an [`IoFailure`] of what it was doing and the kind of failure the system said. A program
/// that runs another crate's I/O maps that crate's failures with this, and reads nothing else of them.
pub fn failed(doing: &'static str) -> impl Fn(io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
}

/// `work` on each of these, on as many threads as this machine offers, each answer in its item's place. So what comes
/// back says nothing of how many threads there were, as long as `work` is a function of its item. A worker that stops
/// gives back nothing, and what it held is worked out again here, on this thread, as one thread would have.
pub fn at_once<T: Sync, A: Send>(items: &[T], work: impl Fn(&T) -> A + Sync) -> Vec<A> {
    let threads = thread::available_parallelism().map_or(1, NonZero::get).min(items.len());
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let mut answers: Vec<(usize, A)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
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
            .collect();
        let mut all = Vec::new();
        // Every worker is joined, so the scope has none left to stop it.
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

/// The program's arguments, after its own name.
pub fn arguments() -> Vec<String> {
    env::args().skip(1).collect()
}

/// A whole file as text.
pub fn read_text(path: &str) -> Result<String, IoFailure> {
    fs::read_to_string(path).map_err(failed("reading a file"))
}

/// Writes a whole file.
pub fn write_text(path: &str, text: &str) -> Result<(), IoFailure> {
    fs::write(path, text).map_err(failed("writing a file"))
}

/// A whole file as bytes.
pub fn read_bytes(path: &str) -> Result<Vec<u8>, IoFailure> {
    fs::read(path).map_err(failed("reading a file"))
}

/// A directory, and those above it, if they are not there yet.
pub fn make_directories(path: &str) -> Result<(), IoFailure> {
    fs::create_dir_all(path).map_err(failed("making a directory"))
}

/// Writes a whole file so that a reader finds all of it or none of it, and a crash after this keeps it.
pub fn write_durably(path: &str, text: &str) -> Result<(), IoFailure> {
    let doing = "writing a file durably";
    let beside = format!("{path}.partial");
    let mut file = File::create(&beside).map_err(failed(doing))?;
    file.write_all(text.as_bytes()).map_err(failed(doing))?;
    file.sync_all().map_err(failed(doing))?;
    fs::rename(&beside, path).map_err(failed(doing))?;
    let directory = Path::new(path).parent().unwrap_or(Path::new("."));
    File::open(directory)
        .and_then(|directory| directory.sync_all())
        .map_err(failed(doing))
}

/// Where the search path finds a program, as a shell would look for it: the directory it is in, and its path. The
/// search path is the one variable admission reads, and only so that what it finds can be compared with the lock
/// (S-VERIFY-07).
pub fn find_on_path(program: &str) -> Option<(String, String)> {
    let path = env::var_os("PATH")?;
    let found = env::split_paths(&path).map(|directory| (directory.join(program), directory));
    let mut found = found.filter(|(file, _)| file.is_file());
    let (file, directory) = found.next()?;
    Some((
        directory.to_string_lossy().into_owned(),
        file.to_string_lossy().into_owned(),
    ))
}

/// The paths of the files in a directory, sorted, so that a listing means one order.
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

/// One line on standard output. A closed output has nothing to tell, so it is not an error here.
pub fn say(line: &str) {
    let mut out = io::stdout().lock();
    let written = out.write_all(line.as_bytes()).and_then(|()| out.write_all(b"\n"));
    drop(written);
}

/// What a finished program left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// Its exit code, which a program killed by a signal does not have.
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
}

/// What alone may be run with any setting at all: Verus's driver, by its file's name.
pub const VERUS_DRIVER: &str = "rust_verify";

/// Runs a program with no environment, gives it `input`, and waits for it to finish.
pub fn run_with_input(program: &str, args: &[String], input: &str) -> Result<Finished, IoFailure> {
    run_under(program, args, input, &[])
}

/// Runs Verus's driver with the two settings it can't start without and nothing else (Sesh, decision 120: "yes, let
/// Verus have those two settings"): where the pinned toolchain's libraries are, and where the solver beside the pinned
/// Verus is. Its caller works each out from the lock's paths, and no setting of this process reaches it. Any program but
/// one called `rust_verify` is refused unrun.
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

fn run_under(program: &str, args: &[String], input: &str, settings: &[(&str, &str)]) -> Result<Finished, IoFailure> {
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
    // Fed from another thread, so a program that answers before it has read all of this can't block on
    // a pipe while this one blocks on the other.
    let stdin = child.stdin.take();
    let input = input.to_string();
    let feeder = thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            // A program may exit without reading, which is what its exit code then says.
            drop(stdin.write_all(input.as_bytes()));
        }
    });
    let finished = child.wait_with_output().map_err(failed(doing))?;
    drop(feeder.join());
    Ok(Finished {
        code: finished.status.code(),
        output: String::from_utf8_lossy(&finished.stdout).into_owned(),
        errors: String::from_utf8_lossy(&finished.stderr).into_owned(),
    })
}
