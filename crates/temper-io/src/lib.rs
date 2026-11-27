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
use std::time::{Duration, Instant};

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

/// A program of this name in the directory this program runs from, as a release puts its programs side by side, or
/// else the first on the search path.
pub fn program_beside_this_one(program: &str) -> Option<String> {
    let beside = env::current_exe().ok()?.parent()?.join(program);
    if beside.is_file() {
        return Some(beside.to_string_lossy().into_owned());
    }
    find_on_path(program).map(|(_, file)| file)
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

/// What a program wrote on its standard output given these bytes on its standard input, or none if it did not exit 0
/// within this time, when it is killed (S-READ-10's simulation program, which runs apart from the node, C-15).
pub fn run_bytes_within(program: &str, args: &[String], input: Vec<u8>, within: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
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
