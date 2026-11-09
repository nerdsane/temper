//! The only crate that touches the operating system. It moves bytes and decides nothing.

pub mod listen;
pub mod log;
pub mod net;
pub mod shared;

use std::env;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Stdio};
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

fn failed(doing: &'static str) -> impl Fn(io::Error) -> IoFailure {
    move |error| IoFailure {
        doing,
        kind: error.kind(),
    }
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

/// Where the search path finds a program, as a shell would look for it. The search path is the one
/// variable admission reads, and only so that what it finds can be compared with the lock (S-VERIFY-07).
pub fn find_on_path(program: &str) -> Option<String> {
    let path = env::var_os("PATH")?;
    let found = env::split_paths(&path).map(|directory| directory.join(program));
    let mut found = found.filter(|file| file.is_file());
    found.next().map(|file| file.to_string_lossy().into_owned())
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

/// Runs a program with no environment, gives it `input`, and waits for it to finish.
pub fn run_with_input(program: &str, args: &[String], input: &str) -> Result<Finished, IoFailure> {
    let doing = "running a program";
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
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
